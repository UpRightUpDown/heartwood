//! Solids with free-form faces.

mod common;

use common::{any_move, parts};
use heartwood::audit::{Rng, audit_body};
use heartwood::boolean::{Op, boolean};
use heartwood::convert::{to_nurbs, to_nurbs_where};
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use heartwood::mass::mass;
use heartwood::math::poly::Zeros;
use heartwood::math::{Aabb, Frame, Point, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, contains, contains_many};
use heartwood::sweep::extrude_surface;
use heartwood::topo::{Body, check::check};
use std::f64::consts::TAU;
use std::sync::Arc;

fn grid(seed: u64, shift: Vec3) -> NurbsSurface {
    let mut rng = Rng::new(seed);
    let knots = [0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0];
    let at = [0.0, 8.0 / 3.0, 8.0, 16.0, 24.0, 32.0, 112.0 / 3.0, 40.0];
    let mut heights = [[0.0; 8]; 8];
    for row in &mut heights {
        for z in row {
            *z = 10.0 + 6.0 * (rng.unit() - 0.5);
        }
    }
    // Control points run along u first.
    let points: Vec<Point> = (0..8)
        .flat_map(|j| (0..8).map(move |i| (i, j)))
        .map(|(i, j)| vec3(at[i], at[j], heights[i][j]) + shift)
        .collect();
    NurbsSurface::new(3, 3, knots.to_vec(), knots.to_vec(), points, None).unwrap()
}

fn slab(seed: u64, shift: Vec3) -> Body {
    extrude_surface(&grid(seed, shift), vec3(0.0, 0.0, -20.0)).unwrap()
}

#[test]
fn a_slab_has_its_exact_volume() {
    let b = slab(1, Vec3::ZERO);
    check(&b, 1e-7).unwrap();
    let m = mass(&b);
    assert!((m.volume - 32000.0).abs() < 1e-8, "{}", m.volume);
    audit_body(&b).unwrap();
}

#[test]
fn faces_measure_the_same_as_nurbs() {
    for (name, a) in parts() {
        let b = to_nurbs(&a).unwrap_or_else(|e| panic!("{name}: {e}"));
        check(&b, 1e-7).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let (m, n) = (mass(&a), mass(&b));
        assert!((m.volume - n.volume).abs() < 1e-10, "{name}: {} {}", m.volume, n.volume);
        assert!((m.area - n.area).abs() < 1e-9, "{name}: {} {}", m.area, n.area);
        assert!(m.centroid.dist(n.centroid) < 1e-10, "{name}");
    }
}

#[test]
fn points_are_inside_or_outside_alike() {
    let mut rng = Rng::new(3);
    for (name, a) in parts() {
        let b = to_nurbs(&a).unwrap();
        let bb = a.bbox();
        for (id, f) in a.faces() {
            let g = b.face(id);
            for _ in 0..100 {
                let s = a.face_bbox(id);
                let d = s.size();
                let p = s.center()
                    + vec3(
                        d.x * (rng.unit() - 0.5),
                        d.y * (rng.unit() - 0.5),
                        d.z * (rng.unit() - 0.5),
                    );
                let p = f.surface.closest(p);
                if g.surface.dist(p).abs() < 1e-9 {
                    assert_eq!(
                        a.chart(id).contains(p),
                        b.chart(id).contains(p),
                        "{name} {id:?} {p:?}"
                    );
                }
            }
        }
        for _ in 0..200 {
            let s = bb.size();
            let p = bb.center()
                + vec3(
                    s.x * (rng.unit() - 0.5),
                    s.y * (rng.unit() - 0.5),
                    s.z * (rng.unit() - 0.5),
                );
            assert_eq!(contains(&a, p, 1e-7), contains(&b, p, 1e-7), "{name} at {p:?}");
        }
    }
}

#[test]
fn the_audit_agrees_on_free_form_faces() {
    for (name, a) in parts() {
        audit_body(&to_nurbs(&a).unwrap()).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

/// The free-form surfaces of a body, each counted once for every copy of it.
fn copies(b: &Body) -> usize {
    let on_edge = |e: &Curve| match e {
        Curve::Section(c) => vec![c.a.clone(), c.b.clone()],
        _ => vec![],
    };
    let mut all: Vec<_> = b.faces().map(|f| f.1.surface.clone()).collect();
    all.extend(b.edges().flat_map(|e| on_edge(&e.1.geom.curve)));
    let place = |s: &Surface| match s {
        Surface::Nurbs(s) => Some(std::sync::Arc::as_ptr(s)),
        _ => None,
    };
    all.iter().filter_map(place).collect::<std::collections::HashSet<_>>().len()
}

#[test]
fn a_moved_body_keeps_its_numbers_and_shares_its_surfaces() {
    let mut b = slab(2, Vec3::ZERO);
    for i in 0..9 {
        let at = vec3(8.0 + 12.0 * (i % 3) as f64, 8.0 + 12.0 * (i / 3) as f64, -20.0);
        b = boolean(&b, &cylinder(&Frame::WORLD.at(at), 2.0, 60.0), Op::Subtract).unwrap();
    }
    let mut rng = Rng::new(5);
    let flip = Transform::mirror(Vec3::ZERO, vec3(0.3, 0.2, 1.0).unit());
    for t in [any_move(&mut rng), flip] {
        let m = b.transformed(&t);
        check(&m, 1e-7).unwrap();
        assert_eq!(copies(&m), copies(&b));
        assert!((mass(&m).volume - mass(&b).volume).abs() < 1e-8);
        for (id, f) in b.faces() {
            let p = b.chart(id).interior_point().unwrap();
            assert!(m.face(id).surface.dist(t.point(p)).abs() < 1e-10);
            assert!(m.face(id).normal(t.point(p)).dot(t.dir(f.normal(p))) > 0.999);
        }
        for (id, v) in b.vertices() {
            assert!(m.vertex(id).p.dist(t.point(v.p)) < 1e-12);
        }
    }
}

/// Curves of every kind that pass near a point, some of them touching the
/// surface there.
fn curves(rng: &mut Rng, p: Point, n: Vec3) -> Vec<(Curve, f64, f64)> {
    let mut dir = || loop {
        let d = vec3(rng.unit() - 0.5, rng.unit() - 0.5, rng.unit() - 0.5);
        if d.norm() > 0.1 && d.norm() < 0.5 {
            return d.unit();
        }
    };
    let d = dir();
    let along = d.reject(n).unit();
    let f = Frame::from_zx(p - d * 0.7, dir().cross(d).unit(), d);
    let touch = Frame::from_zx(p + n * 0.4, along.cross(n), -n);
    vec![
        (Curve::Line { o: p, d }, -3.0, 3.3),
        (Curve::Line { o: p, d: along }, -0.8, 0.9),
        (Curve::Circle { f, r: 0.7 }, -1.0, TAU - 1.0),
        (Curve::Circle { f: touch, r: 0.4 }, -1.0, TAU - 1.0),
        (Curve::Ellipse { f, a: 0.7, b: 0.3 }, 0.4, 5.0),
        (Curve::Parabola { f: touch, focal: 0.3 }, -1.5, 1.2),
    ]
}

#[test]
fn curves_meet_nurbs_where_they_meet_the_same_analytic_surface() {
    let mut rng = Rng::new(11);
    let mut seen = [0; 2];
    for (name, a) in parts().into_iter().take(5) {
        let b = to_nurbs(&a).unwrap();
        for (id, f) in a.faces() {
            let (s, t) = (&f.surface, &b.face(id).surface);
            let near = a.face_bbox(id);
            for _ in 0..60 {
                let w = near.size();
                let p = near.min + vec3(w.x * rng.unit(), w.y * rng.unit(), w.z * rng.unit());
                let p = s.closest(p);
                for (c, t0, t1) in curves(&mut rng, p, s.normal(p)) {
                    let all = curve_surface(&c, t0, t1, s, 1e-7);
                    let free = curve_surface(&c, t0, t1, t, 1e-7);
                    if all == Zeros::Everywhere {
                        // The patch may end before the curve does.
                        assert!(free == Zeros::Everywhere || free.points().len() == 1);
                        continue;
                    }
                    // Only where both surfaces go on.
                    let want: Vec<_> = all
                        .points()
                        .iter()
                        .copied()
                        .filter(|z| near.contains(c.eval(z.t)))
                        .collect();
                    let same = f.sense == b.face(id).sense;
                    let got: Vec<_> = free
                        .points()
                        .iter()
                        .copied()
                        .filter(|z| near.contains(c.eval(z.t)))
                        .collect();
                    let all = format!("{name} {s:?}\n{c:?} {t0} {t1}\nwant {want:?}\ngot {got:?}");
                    assert_eq!(want.len(), got.len(), "{all}");
                    for (x, y) in want.iter().zip(&got) {
                        let k = if same { 1 } else { -1 };
                        assert!((x.before, x.after) == (k * y.before, k * y.after), "{all}");
                        let off = c.eval(x.t).dist(c.eval(y.t));
                        assert!(off < if x.crosses() { 1e-6 } else { 2e-3 }, "{all}\noff {off:e}");
                        seen[!x.crosses() as usize] += 1;
                    }
                }
            }
        }
    }
    assert!(seen[0] > 2000 && seen[1] > 500, "{seen:?}");
}

/// The curve runs level at both ends and in the middle, and dips through the
/// sheet between them.
#[test]
fn a_curve_that_dips_through_a_sheet_meets_it_twice() {
    let f = Frame::from_z(Point::ZERO, Vec3::Z);
    let plane = Surface::Plane(f);
    let patch = NurbsSurface::plane_patch(&f, (-9.0, 9.0), (-9.0, 9.0)).unwrap();
    let sheet = Surface::nurbs(&patch).unwrap();
    let dips = [(-0.6, 1.0), (-2.0, 1.0), (-8.0, 1.0), (-0.6, 5.0), (-8.0, 0.4)];
    // Another one is much lower than long.
    let low = (0.01, 0.01 - 1.0 / 6.0, 1.0);
    for (end, dip, weight) in dips.map(|(d, w)| (0.3, d, w)).into_iter().chain([low]) {
        let heights = [end, end, dip, end, end];
        let points = (0..5).map(|i| vec3(i as f64, 2.0, heights[i])).collect();
        let knots = [[0.0; 5], [1.0; 5]].concat();
        let c = NurbsCurve::new(4, knots, points, Some(vec![1.0, 1.0, weight, 1.0, 1.0])).unwrap();
        let c = Curve::Nurbs(Arc::new(c));
        let (want, got) =
            (curve_surface(&c, 0.0, 1.0, &plane, 1e-7), curve_surface(&c, 0.0, 1.0, &sheet, 1e-7));
        assert_eq!(
            (want.points().len(), got.points().len()),
            (2, 2),
            "dip {dip}: {want:?} {got:?}"
        );
        for (x, y) in want.points().iter().zip(got.points()) {
            assert!((x.t - y.t).abs() < 1e-9 && (x.before, x.after) == (y.before, y.after));
        }
    }
}

/// The control values between 0 and 1 of the polynomial with these factors for
/// 1, x, x^2 and so on.
fn control_values(a: &[f64]) -> Vec<f64> {
    let n = a.len() - 1;
    let choose = |n: usize, k: usize| (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64);
    (0..=n).map(|i| (0..=i).map(|k| choose(i, k) / choose(n, k) * a[k]).sum()).collect()
}

fn one_piece(degree: usize) -> Vec<f64> {
    [vec![0.0; degree + 1], vec![1.0; degree + 1]].concat()
}

/// A search that fits a polynomial of degree 8 to the height and compares it at
/// three more places sees a height of nearly nothing at all of them. Between
/// them the curve goes through the surface at least ten times.
#[test]
fn a_curve_may_wave_between_the_places_that_a_search_looks_at() {
    let looked_at: Vec<f64> = [heartwood::math::poly::nodes(8), &[0.0903, 0.4371, 0.8237]].concat();
    let mut a = vec![100.0];
    for x in &looked_at {
        let mut b = vec![0.0; a.len() + 1];
        for (i, c) in a.iter().enumerate() {
            b[i + 1] += c;
            b[i] -= x * c;
        }
        a = b;
    }
    a[0] += 1e-6;
    let heights = control_values(&a);
    let n = heights.len() - 1;
    let f = Frame::from_z(Point::ZERO, Vec3::Z);
    // The curve runs along `at(x, height)`, and the height is one over the slope
    // of the distance there.
    let straight = |x: f64, z: f64| vec3(x, 0.0, z);
    let crossings = |s: &Surface, at: &dyn Fn(f64, f64) -> Point, weights: Option<Vec<f64>>| {
        let points = (0..=n).map(|i| at(i as f64 / n as f64, heights[i])).collect();
        let c = NurbsCurve::new(n, one_piece(n), points, weights).unwrap();
        let c = Curve::Nurbs(Arc::new(c));
        let sides: Vec<bool> =
            (0..=4000).map(|k| s.dist(c.eval(k as f64 / 4000.0)) > 0.0).collect();
        let seen = sides.windows(2).filter(|w| w[0] != w[1]).count();
        let found = curve_surface(&c, 0.0, 1.0, s, 1e-7);
        assert_eq!(found.points().iter().filter(|z| z.crosses()).count(), seen, "{s:?}");
        seen
    };
    assert!(crossings(&Surface::Plane(f), &straight, None) >= 10);
    let weights = (0..=n).map(|i| 1.0 + 0.1 * (i % 3) as f64).collect();
    assert!(crossings(&Surface::Plane(f), &straight, Some(weights)) > 0);
    // Straight lines on the other surfaces.
    let beside = |x: f64, z: f64| vec3(2.0 + z, 0.0, x);
    assert!(crossings(&Surface::Cylinder { f, r: 2.0 }, &beside, None) >= 10);
    let (sin, cos) = (0.6, 0.8);
    let up =
        |x: f64, z: f64| vec3(2.0, 0.0, 0.0) + vec3(sin, 0.0, cos) * x + vec3(cos, 0.0, -sin) * z;
    assert!(crossings(&Surface::Cone { f, r: 2.0, sin, cos }, &up, None) >= 10);
}

/// The patch is flatter than the tolerance nearly everywhere. Around one point
/// it goes through the plane, along a circle.
#[test]
fn a_patch_that_is_flat_except_in_a_corner_is_not_the_plane() {
    let powers = |c: [f64; 3]| control_values(&[&[0.0; 8], c.as_slice()].concat());
    let (square, one) = (powers([0.81, -1.8, 1.0]), powers([1.0, 0.0, 0.0]));
    // 0.001 x^8 y^8 ((x - 0.9)^2 + (y - 0.9)^2 - 0.05^2)
    let mut points = Vec::new();
    for j in 0..=10 {
        for i in 0..=10 {
            let z = square[i] * one[j] + one[i] * square[j] - 0.0025 * one[i] * one[j];
            points.push(vec3(i as f64 / 10.0, j as f64 / 10.0, 0.001 * z));
        }
    }
    let patch = NurbsSurface::new(10, 10, one_piece(10), one_piece(10), points, None).unwrap();
    let patch = Surface::nurbs(&patch).unwrap();
    let plane = Surface::Plane(Frame::from_z(Point::ZERO, Vec3::Z));
    let region = Aabb { min: vec3(0.0, 0.0, -1.0), max: vec3(1.0, 1.0, 1.0) };
    for (a, b) in [(&patch, &plane), (&plane, &patch)] {
        let SurfacePair::Meets { curves, .. } = intersect_surfaces(a, b, &region, 1e-7) else {
            panic!("no curves");
        };
        for k in 0..100 {
            let t = TAU * k as f64 / 100.0;
            let p = vec3(0.9 + 0.05 * libm::cos(t), 0.9 + 0.05 * libm::sin(t), 0.0);
            let off = curves.iter().map(|c| {
                let t = c.curve.project(p, c.t0).clamp(c.t0, c.t1);
                c.curve.eval(t).dist(p)
            });
            let off = off.fold(f64::INFINITY, f64::min);
            // The height over the plane grows by 2e-5 mm for each mm to the side.
            assert!(off < 5e-3, "{off:e} from {p:?}");
        }
    }
}

/// The volumes come from an independent integral over the parameter plane.
#[test]
fn slabs_are_cut_by_a_box() {
    let (a, b) =
        (slab(1, Vec3::ZERO), block_between(vec3(10.0, 10.0, 5.0), vec3(30.0, 30.0, 40.0)));
    let common = 2051.471027522;
    for (op, v) in [(Op::Subtract, 32000.0 - common), (Op::Intersect, common)] {
        let c = boolean(&a, &b, op).unwrap();
        check(&c, 1e-7).unwrap();
        audit_body(&c).unwrap();
        assert!((mass(&c).volume - v).abs() < 1e-8, "{op:?} {}", mass(&c).volume);
    }
}

#[test]
fn slabs_are_cut_by_each_other() {
    let (a, b) = (slab(1, Vec3::ZERO), slab(2, vec3(15.0, 12.0, 22.0)));
    let common = 72.6232471;
    for (op, v) in
        [(Op::Subtract, 32000.0 - common), (Op::Union, 64000.0 - common), (Op::Intersect, common)]
    {
        let c = boolean(&a, &b, op).unwrap();
        check(&c, 1e-7).unwrap();
        audit_body(&c).unwrap();
        assert!((mass(&c).volume - v).abs() < 1e-6, "{op:?} {}", mass(&c).volume);
    }
}

/// Volume, area and topology have to come out as they do with analytic faces.
fn same_result(p: &Body, q: &Body, op: Op, want: &Body) -> Result<(), String> {
    let c = boolean(p, q, op).map_err(|e| format!("{e:?}"))?;
    check(&c, 1e-7).map_err(|e| format!("{e:?}"))?;
    let (m, n) = (mass(want), mass(&c));
    if (m.volume - n.volume).abs() > 1e-9 || (m.area - n.area).abs() > 1e-8 {
        return Err(format!("{} {}, {} {}", m.volume, n.volume, m.area, n.area));
    }
    Ok(())
}

/// Every pair of parts once, with one or the other in NURBS form.
#[test]
fn booleans_come_out_the_same_with_nurbs() {
    let all = parts();
    let mut rng = Rng::new(5);
    let mut bad = Vec::new();
    let mut k = 0;
    for (i, (x, a)) in all.iter().enumerate() {
        for (y, b) in &all[i..] {
            let b = b.transformed(&any_move(&mut rng));
            let op = [Op::Union, Op::Subtract, Op::Intersect][k % 3];
            let (p, q) = if k % 2 == 0 {
                (to_nurbs(a).unwrap(), b.clone())
            } else {
                (a.clone(), to_nurbs(&b).unwrap())
            };
            k += 1;
            if let Err(e) = same_result(&p, &q, op, &boolean(a, &b, op).unwrap()) {
                bad.push(format!("{x} {op:?} {y}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} of {k}\n{}", bad.len(), bad.join("\n"));
}

/// Pairs that random tests found: a thin lens between two cuts, whose two sides
/// were taken for one region, and boundaries that run through a pole.
#[test]
fn hard_pairs_come_out_the_same_with_nurbs() {
    let all = parts();
    for (seed, x, y) in [
        (13, "block with a dent", "cut torus"),
        (102, "cone", "notched sphere"),
        (104, "cone", "notched sphere"),
        (13, "sphere", "drilled torus"),
    ] {
        let mut rng = Rng::new(seed);
        for (i, a) in all.iter().enumerate() {
            for b in &all[i..] {
                let t = any_move(&mut rng);
                if (a.0, b.0) != (x, y) {
                    continue;
                }
                let (a, b) = (&a.1, b.1.transformed(&t));
                let (p, q) = (to_nurbs(a).unwrap(), to_nurbs(&b).unwrap());
                for op in [Op::Union, Op::Subtract, Op::Intersect] {
                    let want = boolean(a, &b, op).unwrap();
                    for (p, q) in [(&p, &b), (a, &q)] {
                        same_result(p, q, op, &want)
                            .unwrap_or_else(|e| panic!("{seed} {x} {op:?} {y}: {e}"));
                    }
                }
            }
        }
    }
}

/// The faces below are flush and become one region. A free-form face ends at
/// the border of its surface, so it cannot carry the whole of it.
#[test]
fn a_union_with_flush_faces_reaches_beyond_the_free_form_one() {
    let a = block_between(Vec3::ZERO, vec3(10.0, 10.0, 5.0));
    let turned = Transform::rotate(Vec3::ZERO, Vec3::Z, 0.5);
    for (what, b, volume) in [
        ("around", block_between(vec3(-2.0, -2.0, 0.0), vec3(12.0, 12.0, 2.0)), 692.0),
        ("beside", block_between(vec3(5.0, 2.0, 0.0), vec3(15.0, 8.0, 5.0)), 650.0),
        ("beside and higher", block_between(vec3(5.0, 2.0, 0.0), vec3(15.0, 8.0, 7.0)), 770.0),
        ("over a corner", block_between(vec3(5.0, 5.0, 0.0), vec3(15.0, 15.0, 7.0)), 1075.0),
        ("within", block_between(vec3(2.0, 2.0, 0.0), vec3(8.0, 8.0, 7.0)), 572.0),
        ("touching", block_between(vec3(10.0, 0.0, 0.0), vec3(20.0, 10.0, 5.0)), 1000.0),
    ] {
        let below = to_nurbs_where(&a, |f| a.face_bbox(f).max.z < 1.0).unwrap();
        let (na, nb) = (to_nurbs(&a).unwrap(), to_nurbs(&b).unwrap());
        for (how, p, q) in [
            ("both", &na, &nb),
            ("first", &na, &b),
            ("second", &a, &nb),
            ("swapped", &b, &na),
            ("below", &below, &b),
        ] {
            for (p, q) in [(p.clone(), q.clone()), (p.transformed(&turned), q.transformed(&turned))]
            {
                let r = boolean(&p, &q, Op::Union).unwrap_or_else(|e| panic!("{what}, {how}: {e}"));
                check(&r, 1e-6).unwrap_or_else(|e| panic!("{what}, {how}: {e}"));
                audit_body(&r).unwrap_or_else(|e| panic!("{what}, {how}: {e}"));
                let v = mass(&r).volume;
                assert!((v - volume).abs() < 1e-6, "{what}, {how}: {v}");
            }
        }
    }
}

/// A curve in the plane y = 0 turned about the z axis, on which it ends.
fn tip(points: [(f64, f64); 4]) -> Surface {
    let points = points.map(|(x, z)| vec3(x, 0.0, z)).to_vec();
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let c = NurbsCurve::new(3, knots, points, None).unwrap();
    Surface::nurbs(&NurbsSurface::revolve(&c, Point::ZERO, Vec3::Z, 0.0, TAU).unwrap()).unwrap()
}

/// The parameters that Newton's method follows run away from a pole. A line that
/// passes below a tip goes through two pieces of the surface that meet there, and each
/// of them leads to the place on the other one.
#[test]
fn a_line_that_passes_a_tip_meets_every_side_of_it() {
    // Both are convex with the floor z = 0, so a line from a point inside leaves once
    // at each end, through the floor or through the surface.
    let nose = tip([(10.0, 0.0), (10.0, 12.5), (6.0, 20.5), (0.0, 25.0)]);
    let dome = tip([(10.0, 0.0), (10.0, 5.5), (5.5, 10.0), (0.0, 10.0)]);
    let turn = Transform::rotate(vec3(1.0, 2.0, 0.5), vec3(0.3, -0.5, 0.8), 0.777);
    let far = Transform::translate(vec3(2e3, -3e3, 1e3)).after(&turn);
    let mut wrong = Vec::new();
    for (name, s, top) in [("nose", nose, 25.0), ("dome", dome, 10.0)] {
        for (place, t) in [("origin", Transform::IDENTITY), ("turned", turn), ("far", far)] {
            let s = s.transformed(&t).0;
            for below in [0.5, 0.1, 0.01, 1e-3, 1e-4, 1e-5, 1e-6] {
                let mut rng = Rng::new(5);
                let mut any = |r: f64| r * (2.0 * rng.unit() - 1.0);
                let mut bad = 0;
                for _ in 0..500 {
                    let p = vec3(any(0.5 * below), any(0.5 * below), top - below);
                    let Some(d) = vec3(any(1.0), any(1.0), any(1.0)).try_unit() else { continue };
                    // Closer than the tolerance the line may as well meet the tip.
                    if (vec3(0.0, 0.0, top) - p).cross(d).norm() < 1e-7 {
                        continue;
                    }
                    let through = |d: Vec3| {
                        let q = p - d * (p.z / d.z);
                        d.z < 0.0 && q.x * q.x + q.y * q.y < 100.0
                    };
                    let floor = [d, -d].iter().filter(|d| through(**d)).count();
                    // The surface ends at the floor, so the line does too.
                    let end = |d: Vec3| if d.z < 0.0 { (p.z / -d.z).min(60.0) } else { 60.0 };
                    let line = Curve::Line { o: t.point(p), d: t.dir(d) };
                    let got = curve_surface(&line, -end(-d), end(d), &s, 1e-7);
                    let good = got.points().iter().all(|z| z.before * z.after == -1);
                    bad += (!good || got.points().len() != 2 - floor) as usize;
                }
                if bad > 0 {
                    wrong.push(format!("{name}, {place}, {below} below the tip: {bad} of 500"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The side of a point comes from a ray, or from cells that rays have built. So the
/// answer must not depend on what was asked before.
#[test]
fn points_beside_a_tip_are_on_the_right_side() {
    let f = Frame::WORLD;
    for (name, b, inside) in [
        (
            "cone",
            cone(&f, 10.0, 0.0, 10.0),
            (|p| 10.0 - p.z - heartwood::math::hypot(p.x, p.y)) as fn(Point) -> f64,
        ),
        ("ball", sphere(&f, 10.0), |p| 10.0 - p.norm()),
    ] {
        let b = to_nurbs(&b).unwrap();
        for below in [0.1, 1e-3] {
            let step = 0.3 * below;
            let at = |i: i32, j: i32| vec3(step * i as f64, step * j as f64, 10.0 - below);
            let points: Vec<Point> = (0..1681).map(|k| at(k / 41 - 20, k % 41 - 20)).collect();
            let points: Vec<Point> =
                points.into_iter().filter(|p| inside(*p).abs() > 0.05 * below).collect();
            let count = |sides: Vec<Side>| {
                let right = |(p, s): (&Point, &Side)| (*s == Side::In) == (inside(*p) > 0.0);
                points.iter().zip(&sides).filter(|x| !right(*x)).count()
            };
            let one = count(points.iter().map(|&p| contains(&b, p, 1e-7)).collect());
            let many = count(contains_many(&b, &points, 1e-7));
            assert_eq!((one, many), (0, 0), "{name}, {below} below the tip, of {}", points.len());
        }
        audit_body(&b).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// Newton's method can stop a hair past a pole, where the derivatives point the other way.
#[test]
fn a_line_through_the_pole_of_a_ball_far_away_goes_in_and_out() {
    for r in [0.01, 0.1, 1.0] {
        for i in 0..60 {
            let (a, b) = (0.7 * f64::from(i), 0.3 + 0.045 * f64::from(i));
            let z = vec3(a.cos() * b.sin(), a.sin() * b.sin(), b.cos());
            let o = vec3(b.cos(), -a.sin(), a.cos()).unit() * 100.0;
            let ball = to_nurbs(&sphere(&Frame::from_z(o, z), r)).unwrap();
            if let Err(e) = audit_body(&ball) {
                panic!("{i}, radius {r}: {e:?}");
            }
            let line = Curve::Line { o: o - z * (3.0 * r), d: z };
            let face = &ball.faces().next().unwrap().1.surface;
            let found = curve_surface(&line, 0.0, 6.0 * r, face, 1e-7);
            let ways: Vec<_> = found.points().iter().map(|z| (z.before, z.after)).collect();
            assert_eq!(ways, [(1, -1), (-1, 1)], "{i}, radius {r}: {found:?}");
        }
    }
}

/// Of rays that are nearly square to the axis and pass just below the tip of a ball,
/// about 1 in 1,500 loses a place. This one goes in and does not come out.
#[test]
#[ignore = "the search next to a pole gives up before it finds the second place"]
fn a_ray_just_below_the_tip_of_a_ball_goes_in_and_out() {
    let ball = to_nurbs(&sphere(&Frame::WORLD, 1.0)).unwrap();
    let face = &ball.faces().next().unwrap().1.surface;
    let (turn, side) = (1.599086022387795_f64, 0.0002609924867252691);
    let d = vec3(turn.cos(), turn.sin(), 0.0007178636795792296).unit();
    let o = vec3(-turn.sin() * side, turn.cos() * side, 0.9999998784926805) - d * 2.0;
    let found = curve_surface(&Curve::Line { o, d }, 0.0, 4.0, face, 1e-7);
    let ways: Vec<_> = found.points().iter().map(|z| (z.before, z.after)).collect();
    assert_eq!(ways, [(1, -1), (-1, 1)], "{found:?}");
}
