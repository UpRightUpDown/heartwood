//! Solids with free-form faces.

mod common;

use common::{any_move, parts};
use heartwood::audit::{Rng, audit_body};
use heartwood::boolean::{Op, boolean};
use heartwood::convert::{to_nurbs, to_nurbs_where};
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::curve_surface;
use heartwood::mass::mass;
use heartwood::math::poly::Zeros;
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::contains;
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
    let points: Vec<Point> =
        (0..8).flat_map(|j| (0..8).map(move |i| (i, j))).map(|(i, j)| vec3(at[i], at[j], heights[i][j]) + shift).collect();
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
                let p = s.center() + vec3(d.x * (rng.unit() - 0.5), d.y * (rng.unit() - 0.5), d.z * (rng.unit() - 0.5));
                let p = f.surface.closest(p);
                if g.surface.dist(p).abs() < 1e-9 {
                    assert_eq!(a.chart(id).contains(p), b.chart(id).contains(p), "{name} {id:?} {p:?}");
                }
            }
        }
        for _ in 0..200 {
            let s = bb.size();
            let p = bb.center() + vec3(s.x * (rng.unit() - 0.5), s.y * (rng.unit() - 0.5), s.z * (rng.unit() - 0.5));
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
    for (dip, weight) in [(-0.6, 1.0), (-2.0, 1.0), (-8.0, 1.0), (-0.6, 5.0), (-8.0, 0.4)] {
        let heights = [0.3, 0.3, dip, 0.3, 0.3];
        let points = (0..5).map(|i| vec3(i as f64, 2.0, heights[i])).collect();
        let knots = [[0.0; 5], [1.0; 5]].concat();
        let c = NurbsCurve::new(4, knots, points, Some(vec![1.0, 1.0, weight, 1.0, 1.0])).unwrap();
        let c = Curve::Nurbs(Arc::new(c));
        let (want, got) = (curve_surface(&c, 0.0, 1.0, &plane, 1e-7), curve_surface(&c, 0.0, 1.0, &sheet, 1e-7));
        assert_eq!((want.points().len(), got.points().len()), (2, 2), "dip {dip}: {want:?} {got:?}");
        for (x, y) in want.points().iter().zip(got.points()) {
            assert!((x.t - y.t).abs() < 1e-9 && (x.before, x.after) == (y.before, y.after));
        }
    }
}

/// The volumes come from an independent integral over the parameter plane.
#[test]
fn slabs_are_cut_by_a_box() {
    let (a, b) = (slab(1, Vec3::ZERO), block_between(vec3(10.0, 10.0, 5.0), vec3(30.0, 30.0, 40.0)));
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
    for (op, v) in [
        (Op::Subtract, 32000.0 - common),
        (Op::Union, 64000.0 - common),
        (Op::Intersect, common),
    ] {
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
            let (p, q) =
                if k % 2 == 0 { (to_nurbs(a).unwrap(), b.clone()) } else { (a.clone(), to_nurbs(&b).unwrap()) };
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
                        same_result(p, q, op, &want).unwrap_or_else(|e| panic!("{seed} {x} {op:?} {y}: {e}"));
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
        for (how, p, q) in
            [("both", &na, &nb), ("first", &na, &b), ("second", &a, &nb), ("swapped", &b, &na), ("below", &below, &b)]
        {
            for (p, q) in [(p.clone(), q.clone()), (p.transformed(&turned), q.transformed(&turned))] {
                let r = boolean(&p, &q, Op::Union).unwrap_or_else(|e| panic!("{what}, {how}: {e}"));
                check(&r, 1e-6).unwrap_or_else(|e| panic!("{what}, {how}: {e}"));
                audit_body(&r).unwrap_or_else(|e| panic!("{what}, {how}: {e}"));
                let v = mass(&r).volume;
                assert!((v - volume).abs() < 1e-6, "{what}, {how}: {v}");
            }
        }
    }
}
