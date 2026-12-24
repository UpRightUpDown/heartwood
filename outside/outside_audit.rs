//! Inputs from an outside audit. Each test states the right answer.
use heartwood::TOL;
use heartwood::audit::{audit_body, audit_boolean};
use heartwood::boolean::{Op, attempt, boolean, intersect, union};
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use heartwood::math::poly::bernstein_roots;
use heartwood::math::{Aabb, Frame, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, contains};
use heartwood::topo::chart::Loc;
use heartwood::topo::{Body, EdgeGeom, Face, Fin, check};
use std::sync::Arc;

fn at(o: Vec3) -> Frame { Frame::from_z(o, Vec3::Z) }
fn ball(o: Vec3, r: f64) -> Body { sphere(&at(o), r) }
fn judges(a: &Body, b: &Body, c: &Body, op: Op) -> String {
    format!("faces {}, check {}, audit_body {}, audit_boolean {}", c.face_count(),
        check(c, 1e-6).is_ok(), audit_body(c).is_ok(),
        audit_boolean(a, b, c, |x, y| op.keeps(x, y), 100, 1).is_ok())
}
fn bez(n: usize) -> Vec<f64> { [vec![0.0; n + 1], vec![1.0; n + 1]].concat() }
fn binom(n: usize, k: usize) -> f64 { (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64) }
fn to_bern(a: &[f64]) -> Vec<f64> {
    let n = a.len() - 1;
    (0..=n).map(|j| (0..=j).map(|i| binom(j, i) / binom(n, i) * a[i]).sum()).collect()
}
fn plane_patch(x: (f64, f64), y: (f64, f64)) -> Surface {
    let p = vec![vec3(x.0, y.0, 0.0), vec3(x.1, y.0, 0.0), vec3(x.0, y.1, 0.0), vec3(x.1, y.1, 0.0)];
    Surface::nurbs(&NurbsSurface::new(1, 1, bez(1), bez(1), p, None).unwrap()).unwrap()
}

#[test]
fn a1_shallow_cone() {
    let p = vec3(9.5, 0.0, 10.0);
    let mut bad = vec![];
    for dr in [1.0, 0.1, 0.02, 0.01, 0.005, 0.002, 0.0002] {
        let (a, b) = (cone(&at(Vec3::ZERO), 10.0, 10.0 + dr, 20.0), ball(vec3(10.0, 0.0, 10.0), 1.0));
        for (x, y, n) in [(&a, &b, "ab"), (&b, &a, "ba")] {
            match intersect(x, y) {
                Ok(c) => {
                    let s = contains(&c, p, 0.0);
                    println!("A1 dr {dr} {n}: {s:?} {}", judges(x, y, &c, Op::Intersect));
                    if s != Side::In { bad.push((dr, n)); }
                }
                Err(e) => println!("A1 dr {dr} {n}: refused {e}"),
            }
        }
    }
    assert!(bad.is_empty(), "wrong solids {bad:?}");
}

#[test]
fn a2_big_and_small_sphere() {
    let mut bad = vec![];
    for (big, small) in [(1e6, 1e-3), (1e5, 1e-3), (1e4, 1e-3), (1e3, 1e-3), (1e6, 1e-2), (1e6, 0.1), (1e5, 1e-2), (1e6, 1.0)] {
        let (a, b) = (ball(Vec3::ZERO, big), ball(vec3(big, 0.0, 0.0), small));
        let p = vec3(big - 0.5 * small, 0.0, 0.0);
        for (x, y, n) in [(&a, &b, "ab"), (&b, &a, "ba")] {
            match intersect(x, y) {
                Ok(c) => {
                    let s = contains(&c, p, 0.0);
                    println!("A2 {big:e} {small:e} {n}: {s:?} {}", judges(x, y, &c, Op::Intersect));
                    if s != Side::In { bad.push((big, small, n)); }
                }
                Err(e) => println!("A2 {big:e} {small:e} {n}: refused {e}"),
            }
        }
    }
    assert!(bad.is_empty(), "wrong solids {bad:?}");
}

#[test]
fn a3_retry_loses_a_feature() {
    let t = TOL;
    let two = |x: f64, y: f64| union(&ball(vec3(x, 0.0, 0.0), 10.0), &ball(vec3(y, 50.0, 0.0), 10.0)).unwrap();
    let (a, b) = (two(0.0, 0.0), two(20.0 - 1.05 * t, 20.0 - 8.0 * t));
    for k in [1.0, 10.0, 0.1, 100.0] {
        println!("A3 {k}T: {:?}", attempt(&a, &b, Op::Intersect, k * t).map(|c| c.face_count()));
    }
    let alone = intersect(&ball(vec3(0.0, 50.0, 0.0), 10.0), &ball(vec3(20.0 - 8.0 * t, 50.0, 0.0), 10.0)).unwrap();
    println!("A3 second pair alone: {} faces", alone.face_count());
    if let Ok(c) = intersect(&a, &b) {
        println!("A3 {}", judges(&a, &b, &c, Op::Intersect));
        assert_eq!(contains(&c, vec3(10.0 - 4.0 * t, 50.0, 0.0), 0.0), Side::In);
    }
}

#[test]
fn a4_ball_in_a_tube() {
    let a = torus(&at(Vec3::ZERO), 10.0, 1.0);
    let mut bad = vec![];
    for h in [1e-6, 1e-5, 1e-4, 4e-4, 1e-3] {
        let b = ball(vec3(10.0, 0.0, h), 1.0);
        let p = vec3(10.0, 0.0, 1.0 + 0.5 * h);
        for (op, want) in [(Op::Intersect, Side::Out), (Op::Union, Side::In)] {
            match boolean(&a, &b, op) {
                Ok(c) => {
                    let s = contains(&c, p, 0.0);
                    println!("A4 h {h:e} {op:?}: {s:?} {}", judges(&a, &b, &c, op));
                    if s != want { bad.push((h, op)); }
                }
                Err(e) => println!("A4 h {h:e} {op:?}: refused {e}"),
            }
        }
    }
    assert!(bad.is_empty(), "wrong solids {bad:?}");
}

#[test]
fn a5_flat_patch_is_not_the_plane() {
    let mono = |c: [f64; 3]| { let mut a = vec![0.0; 11]; a[8..].copy_from_slice(&c); to_bern(&a) };
    let (sq, one) = (mono([0.81, -1.8, 1.0]), mono([1.0, 0.0, 0.0]));
    let mut pts = vec![];
    for j in 0..=10 {
        for i in 0..=10 {
            let z = 0.001 * (sq[i] * one[j] + one[i] * sq[j] - 0.0025 * one[i] * one[j]);
            pts.push(vec3(i as f64 / 10.0, j as f64 / 10.0, z));
        }
    }
    let n = NurbsSurface::new(10, 10, bez(10), bez(10), pts, None).unwrap();
    println!("A5 z at the centre {:e}, at (.99,.9) {:e}, at the corner {:e}", n.eval(0.9, 0.9).z, n.eval(0.99, 0.9).z, n.eval(1.0, 1.0).z);
    let s = Surface::nurbs(&n).unwrap();
    let region = Aabb::from_points([vec3(0.0, 0.0, -1.0), vec3(1.0, 1.0, 1.0)]);
    let r = intersect_surfaces(&s, &Surface::plane(Vec3::ZERO, Vec3::Z), &region, TOL);
    match &r {
        SurfacePair::Meets { curves, singular } => println!("A5 {} curves, {} singular", curves.len(), singular.len()),
        SurfacePair::Coincident(x) => println!("A5 coincident {x}"),
        SurfacePair::Unknown => println!("A5 unknown"),
    }
    assert!(!matches!(r, SurfacePair::Coincident(_)));
}

#[test]
fn a6_curve_through_a_free_plane() {
    // 0.01 - t^2 (1 - t)^2
    let z = to_bern(&[0.01, 0.0, -1.0, 2.0, -1.0]);
    let pts = (0..5).map(|i| vec3(i as f64 / 4.0, 0.0, z[i])).collect();
    let c = Curve::Nurbs(Arc::new(NurbsCurve::new(4, bez(4), pts, None).unwrap()));
    let exact = curve_surface(&c, 0.0, 1.0, &Surface::plane(Vec3::ZERO, Vec3::Z), TOL);
    let free = curve_surface(&c, 0.0, 1.0, &plane_patch((-1.0, 2.0), (-1.0, 1.0)), TOL);
    println!("A6 z in the middle {:e}; plane {exact:?}; free {free:?}", c.eval(0.5).z);
    assert_eq!(exact.points().len(), 2);
    assert_eq!(free.points().len(), 2);
}

#[test]
fn a6b_curve_that_fools_the_samples() {
    // A polynomial of degree 12 that is almost nought at the points looked at.
    let nodes = heartwood::math::poly::nodes(8).to_vec();
    let zeros: Vec<f64> = nodes.iter().copied().chain([0.0903, 0.4371, 0.8237]).collect();
    let mut a = vec![1.0];
    for r in &zeros {
        let mut b = vec![0.0; a.len() + 1];
        for (i, c) in a.iter().enumerate() { b[i + 1] += c; b[i] -= r * c; }
        a = b;
    }
    a.iter_mut().for_each(|c| *c *= 100.0);
    a[0] += 1e-6;
    let z = to_bern(&a);
    let n = z.len() - 1;
    let pts = (0..=n).map(|i| vec3(i as f64 / n as f64, 0.0, z[i])).collect();
    let c = Curve::Nurbs(Arc::new(NurbsCurve::new(n, bez(n), pts, None).unwrap()));
    let (mut changes, mut low, mut last) = (0, 0.0f64, c.eval(0.0).z);
    for k in 1..=2000 {
        let v = c.eval(k as f64 / 2000.0).z;
        if v * last < 0.0 { changes += 1; }
        low = low.min(v);
        last = v;
    }
    let got = curve_surface(&c, 0.0, 1.0, &Surface::plane(Vec3::ZERO, Vec3::Z), TOL);
    println!("A6b degree {n}, {changes} sign changes seen, lowest {low:e}, found {}", got.points().len());
    assert!(got.points().len() >= changes);
}

#[test]
fn a7_points_of_a_section_are_on_both_surfaces() {
    let a = Surface::Cylinder { f: at(Vec3::ZERO), r: 1.0 };
    let b = Surface::Cylinder { f: Frame::from_z(Vec3::ZERO, vec3(1e-6, 0.0, 1.0).unit()), r: 2.0 };
    let region = Aabb::from_points([vec3(-1.0, -1.0, -4e6), vec3(1.0, 1.0, 4e6)]);
    let SurfacePair::Meets { curves, .. } = intersect_surfaces(&a, &b, &region, TOL) else { println!("A7 refused"); return };
    let mut worst = 0.0f64;
    for c in &curves {
        let off = |t: f64| { let p = c.curve.eval(t); a.dist(p).abs().max(b.dist(p).abs()) };
        let inner = (1..200).map(|k| off(c.t0 + (c.t1 - c.t0) * k as f64 / 200.0)).fold(0.0, f64::max);
        println!("A7 closed {}, start off {:e}, end off {:e}, inside off {inner:e}", c.closed, off(c.t0), off(c.t1));
        worst = worst.max(off(c.t0)).max(off(c.t1)).max(inner);
    }
    assert!(!curves.is_empty() && worst < TOL, "off by {worst:e}");
}

#[test]
fn a8_root_on_the_cut() {
    let mut r = vec![];
    bernstein_roots(&[-0.9742, 0.5129, 0.0], &mut |t| r.push(t));
    println!("A8 roots {r:?}");
    assert!(r.iter().any(|t| (t - 0.4871).abs() < 1e-9));
}

#[test]
fn a8b_cone_of_normals() {
    let row = |y: f64| [vec3(0.0, y, 0.0), vec3(500.0, y, 3e-6), vec3(1000.0, y, 0.0)];
    let s = NurbsSurface::new(2, 1, bez(2), bez(1), [row(0.0), row(10.0)].concat(), None).unwrap();
    let c = s.patch(0, 0).normal_cone();
    let n = s.normal(0.0, 0.5);
    let off = n.cross(c.axis).norm();
    println!("A8b half angle {:e}, true angle {off:e}", c.half_angle);
    assert!(off <= c.half_angle);
}

fn ring_face(w: f64) -> (Body, Surface, heartwood::topo::body::FaceId) {
    let s = Surface::Torus { f: at(Vec3::ZERO), major: 300.0, minor: 100.0 };
    let mut b = Body::new();
    let mut loops = vec![];
    for (v, fwd) in [(-w, false), (w, true)] {
        let c = Curve::circle(at(vec3(0.0, 0.0, 100.0 * v.sin())), 300.0 + 100.0 * v.cos());
        let g = EdgeGeom::new(c, 0.0, std::f64::consts::TAU);
        let x = b.add_vertex(g.start());
        let edge = b.add_edge(Arc::new(g), [x, x]);
        loops.push(vec![Fin { edge, fwd }]);
    }
    let f = b.add_face(Face::new(s.clone(), true, loops));
    (b, s, f)
}

#[test]
fn a9_torus_without_a_narrow_belt() {
    let mut bad = vec![];
    for w in [1e-2, 1e-4, 1e-5, 1e-6, 2e-7] {
        let (b, s, f) = ring_face(w);
        for v in [0.25, 1.5, -1.5, 3.0] {
            let p = s.eval(heartwood::math::vec::vec2(0.7, v));
            let l = b.chart(f).locate(p, TOL);
            println!("A9 half width {w:e} v {v}: {l:?}");
            if l != Loc::In { bad.push((w, v)); }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
