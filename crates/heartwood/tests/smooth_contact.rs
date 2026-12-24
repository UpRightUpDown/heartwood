//! Solids whose free-form faces run smoothly into faces of the other solid, or
//! that are pieces of one free-form surface.

use heartwood::audit::{Rng, audit_body, audit_boolean};
use heartwood::boolean::{Op, boolean};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::mass::mass;
use heartwood::math::{Point, Transform, Vec3, vec::vec3};
use heartwood::primitives::block_between;
use heartwood::sweep::extrude_surface;
use heartwood::topo::{Body, check::check};

/// A slab, 20 thick, below a surface that has the given Bezier curves in `x`
/// and `z` at its two ends in `y`.
fn slab(ends: [&[(f64, f64)]; 2], y: (f64, f64)) -> Body {
    let n = ends[0].len() - 1;
    let mut knots = vec![0.0; n + 1];
    knots.extend(vec![1.0; n + 1]);
    let row = |p: &[(f64, f64)], y: f64| -> Vec<Point> {
        p.iter().map(|q| vec3(q.0, y, q.1)).collect()
    };
    let points = [row(ends[0], y.0), row(ends[1], y.1)].concat();
    let line = vec![0.0, 0.0, 1.0, 1.0];
    let s = NurbsSurface::new(n, 1, knots, line, points, None).unwrap();
    extrude_surface(&s, vec3(0.0, 0.0, -20.0)).unwrap()
}

fn block(a: [f64; 3], b: [f64; 3]) -> Body {
    block_between(vec3(a[0], a[1], a[2]), vec3(b[0], b[1], b[2]))
}

/// Every operation on two solids that share the volume `both`, in a few
/// positions.
fn all_right(name: &str, a: &Body, b: &Body, both: f64) {
    let turn = Transform::rotate(Vec3::ZERO, vec3(1.0, 2.0, 3.0), 1.4);
    let far = Transform::translate(vec3(900.0, -500.0, 300.0));
    let (va, vb) = (mass(a).volume, mass(b).volume);
    let places: [(&str, &[Transform]); 3] =
        [("at home", &[]), ("turned", &[turn]), ("moved", &[turn, far])];
    for (place, moves) in places {
        let go = |b: &Body| moves.iter().fold(b.clone(), |b, t| b.transformed(t));
        let (a, b) = (go(a), go(b));
        for (x, y, op, want) in [
            (&a, &b, Op::Union, va + vb - both),
            (&b, &a, Op::Union, va + vb - both),
            (&a, &b, Op::Subtract, va - both),
            (&b, &a, Op::Subtract, vb - both),
            (&a, &b, Op::Intersect, both),
            (&b, &a, Op::Intersect, both),
        ] {
            let what = format!("{name}, {place}, {op:?}");
            let r = boolean(x, y, op).unwrap_or_else(|e| panic!("{what}: {e}"));
            check(&r, 1e-7).unwrap_or_else(|e| panic!("{what}: {e:?}"));
            let v = mass(&r).volume;
            assert!((v - want).abs() < 2e-5, "{what}: {v} and not {want}");
            audit_body(&r).unwrap_or_else(|e| panic!("{what}: {e}"));
            audit_boolean(x, y, &r, |p, q| op.keeps(p, q), 100, 1)
                .unwrap_or_else(|e| panic!("{what}: {e}"));
        }
    }
}

#[test]
fn a_ramp_runs_smoothly_into_a_flat_face() {
    for (name, p) in [
        ("tangent", [(0.0, 0.0), (10.0, 0.0), (20.0, 3.0), (30.0, 10.0)]),
        ("curvature", [(0.0, 0.0), (10.0, 0.0), (20.0, 0.0), (30.0, 10.0)]),
    ] {
        let ramp = slab([&p, &p], (0.0, 20.0));
        // Side by side, once with the same width and once with a wider block.
        all_right(name, &ramp, &block([-20.0, 0.0, -20.0], [0.0, 20.0, 0.0]), 0.0);
        all_right(name, &ramp, &block([-20.0, -5.0, -20.0], [0.0, 25.0, 0.0]), 0.0);
        // The block goes on under the start of the ramp.
        all_right(name, &ramp, &block([-20.0, 5.0, -10.0], [2.0, 15.0, 0.0]), 200.0);
    }
}

#[test]
fn a_trough_touches_a_flat_face_along_a_line() {
    let p = [(-15.0, 11.25), (0.0, -11.25), (15.0, 11.25)];
    let trough = slab([&p, &p], (0.0, 20.0));
    // The height is 0.05 x^2, so this much lies between x = -5 and x = 5.
    let under = 10.0 * 0.05 * 2.0 * 125.0 / 3.0;
    all_right("above", &trough, &block([-5.0, 5.0, 0.0], [5.0, 15.0, 30.0]), under);
    all_right("below", &trough, &block([-5.0, 5.0, -30.0], [5.0, 15.0, 0.0]), 2000.0 - under);
}

/// The slope at the start of this ramp goes from up to down. So the surface
/// leaves the flat face in a line that starts in the middle of the edge, where
/// the angle between the two is zero.
#[test]
fn a_crossing_that_starts_at_an_angle_of_zero() {
    let up = [(0.0, 0.0), (15.0, 1.0), (30.0, 10.0)];
    let down = [(0.0, 0.0), (15.0, -1.0), (30.0, 10.0)];
    let ramp = slab([&up, &down], (0.0, 20.0));
    // The part of the ramp below zero, from its cuts at a fixed `y`.
    let cut = |k: f64| {
        let t = 2.0 * k / (10.0 + 2.0 * k);
        30.0 * (k * (t * t - 2.0 * t * t * t / 3.0) - 10.0 * t * t * t / 3.0)
    };
    let n = 2000;
    let sum: f64 = (0..=n)
        .map(|i| {
            let weight = if i == 0 || i == n { 1.0 } else { 2.0 + 2.0 * (i % 2) as f64 };
            weight * cut(0.5 * i as f64 / n as f64)
        })
        .sum();
    let low = 10.0 * sum * 0.5 / n as f64 / 3.0;
    let b = block([-5.0, 5.0, -30.0], [35.0, 15.0, 0.0]);
    all_right("ramp", &ramp, &b, 6000.0 - 1000.0 - low);
}

/// A surface of 5 by 5 patches over a square with sides of 40.
fn grid() -> NurbsSurface {
    let mut rng = Rng::new(1);
    let knots = [0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0];
    let at = [0.0, 8.0 / 3.0, 8.0, 16.0, 24.0, 32.0, 112.0 / 3.0, 40.0];
    let points = (0..64).map(|k| vec3(at[k % 8], at[k / 8], 10.0 + 6.0 * (rng.unit() - 0.5)));
    NurbsSurface::new(3, 3, knots.to_vec(), knots.to_vec(), points.collect(), None).unwrap()
}

#[test]
fn pieces_of_one_surface() {
    let g = grid();
    let piece = |a: f64, b: f64| {
        extrude_surface(&g.trimmed((a, b), (0.0, 40.0)).unwrap(), vec3(0.0, 0.0, -20.0)).unwrap()
    };
    // Cut between two patches, and within one.
    all_right("next", &piece(0.0, 16.0), &piece(16.0, 40.0), 0.0);
    all_right("next, odd", &piece(0.0, 13.0), &piece(13.0, 40.0), 0.0);
    all_right("over", &piece(0.0, 24.0), &piece(16.0, 40.0), 6400.0);
    all_right("over, odd", &piece(0.0, 21.0), &piece(13.0, 40.0), 6400.0);
    all_right("over, narrow", &piece(0.0, 13.001), &piece(13.0, 40.0), 0.8);
    all_right("inside", &piece(0.0, 40.0), &piece(13.0, 21.0), 6400.0);
}
