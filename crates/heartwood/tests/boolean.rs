//! Booleans on simple solids, with volumes known from formulas.

use heartwood::boolean::{Op, boolean, intersect, point_in_body, subtract, union, union_all};
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use heartwood::topo::{Body, check};
use std::f64::consts::PI;

/// Volume by counting points of a fine grid along lines. Good to about 1%.
fn rough_volume(b: &Body, n: usize) -> f64 {
    use heartwood::geom::Curve;
    use heartwood::intersect::curve_surface;
    let bb = b.bbox();
    let s = bb.size();
    let (dx, dy) = (s.x / n as f64, s.y / n as f64);
    let mut v = 0.0;
    for i in 0..n {
        for j in 0..n {
            let o = vec3(
                bb.min.x + (i as f64 + 0.4837) * dx,
                bb.min.y + (j as f64 + 0.5129) * dy,
                bb.min.z - 1.0,
            );
            let ray = Curve::Line { o, d: Vec3::Z };
            for (id, f) in b.faces() {
                let fb = b.face_bbox(id);
                if o.x < fb.min.x || o.x > fb.max.x || o.y < fb.min.y || o.y > fb.max.y {
                    continue;
                }
                for z in curve_surface(&ray, 0.0, s.z + 2.0, &f.surface, 1e-9).points() {
                    let q = o + Vec3::Z * z.t;
                    if b.chart(id).contains(q) {
                        v += z.t * f.normal(q).z.signum() * dx * dy;
                    }
                }
            }
        }
    }
    v
}

#[track_caller]
fn expect(b: &Body, faces: usize, edges: usize, volume: f64) {
    if let Err(e) = check(b, 1e-6) {
        panic!("invalid result: {e}");
    }
    let v = if b.is_empty() { 0.0 } else { rough_volume(b, 150) };
    assert!((v - volume).abs() <= 0.012 * volume.abs() + 1e-9, "volume {v}, expected {volume}");
    assert_eq!((b.face_count(), b.edge_count()), (faces, edges), "faces and edges");
}

fn boxed(x: [f64; 3], s: [f64; 3]) -> Body {
    block_between(vec3(x[0], x[1], x[2]), vec3(x[0] + s[0], x[1] + s[1], x[2] + s[2]))
}
fn rod(x: f64, y: f64, z: f64, r: f64, h: f64) -> Body {
    cylinder(&Frame::WORLD.at(vec3(x, y, z)), r, h)
}

#[test]
fn overlapping_boxes() {
    let a = boxed([0.0; 3], [2.0; 3]);
    let b = boxed([1.0; 3], [2.0; 3]);
    expect(&union(&a, &b).unwrap(), 12, 30, 15.0);
    expect(&subtract(&a, &b).unwrap(), 9, 21, 7.0);
    expect(&intersect(&a, &b).unwrap(), 6, 12, 1.0);
}

#[test]
fn apart_and_within() {
    let a = boxed([0.0; 3], [3.0; 3]);
    let far = boxed([5.0; 3], [1.0; 3]);
    let small = boxed([1.0; 3], [1.0; 3]);
    expect(&union(&a, &far).unwrap(), 12, 24, 28.0);
    expect(&subtract(&a, &far).unwrap(), 6, 12, 27.0);
    assert!(intersect(&a, &far).unwrap().is_empty());
    expect(&union(&a, &small).unwrap(), 6, 12, 27.0);
    expect(&subtract(&a, &small).unwrap(), 12, 24, 26.0);
    expect(&intersect(&a, &small).unwrap(), 6, 12, 1.0);
    assert!(subtract(&small, &a).unwrap().is_empty());
}

#[test]
fn flush_boxes() {
    let a = boxed([0.0; 3], [2.0; 3]);
    // Side by side with equal faces: one longer box.
    expect(&union(&a, &boxed([2.0, 0.0, 0.0], [1.0, 2.0, 2.0])).unwrap(), 6, 12, 12.0);
    // Flush top and side, sticking out of one side.
    expect(&union(&a, &boxed([2.0, 0.0, 1.0], [1.0, 1.0, 1.0])).unwrap(), 9, 21, 9.0);
    // On top, smaller.
    expect(&union(&a, &boxed([0.5, 0.5, 2.0], [1.0; 3])).unwrap(), 11, 24, 9.0);
    // Only touching.
    let touch = boxed([2.0, 0.0, 0.0], [1.0; 3]);
    expect(&subtract(&a, &touch).unwrap(), 6, 12, 8.0);
    assert!(intersect(&a, &touch).unwrap().is_empty());
    // A corner notch with flush faces.
    let notch = boxed([1.0; 3], [1.0; 3]);
    expect(&subtract(&a, &notch).unwrap(), 9, 21, 7.0);
    let cut = subtract(&a, &notch).unwrap();
    // Filling the notch gives the box back.
    expect(&union(&cut, &notch).unwrap(), 6, 12, 8.0);
    expect(&union(&a, &a).unwrap(), 6, 12, 8.0);
    expect(&intersect(&a, &a).unwrap(), 6, 12, 8.0);
    assert!(subtract(&a, &a).unwrap().is_empty());
}

#[test]
fn holes() {
    let a = boxed([0.0; 3], [4.0, 4.0, 1.0]);
    let through = subtract(&a, &rod(2.0, 2.0, -1.0, 1.0, 3.0)).unwrap();
    expect(&through, 7, 14, 16.0 - PI);
    // Flush at both ends.
    expect(&subtract(&a, &rod(2.0, 2.0, 0.0, 1.0, 1.0)).unwrap(), 7, 14, 16.0 - PI);
    // Blind.
    expect(&subtract(&a, &rod(2.0, 2.0, 0.5, 1.0, 1.0)).unwrap(), 8, 14, 16.0 - PI * 0.5);
    // Plugged again.
    expect(&union(&through, &rod(2.0, 2.0, 0.0, 1.0, 1.0)).unwrap(), 6, 12, 16.0);
    // Boss.
    expect(&union(&a, &rod(2.0, 2.0, 0.5, 1.0, 1.0)).unwrap(), 8, 14, 16.0 + PI * 0.5);
    // Half over the edge.
    expect(&subtract(&a, &rod(0.0, 2.0, -1.0, 1.0, 3.0)).unwrap(), 8, 18, 16.0 - PI * 0.5);
    // At a corner.
    expect(&subtract(&a, &rod(0.0, 0.0, -1.0, 1.0, 3.0)).unwrap(), 7, 15, 16.0 - PI * 0.25);
}

/// The wall of the hole touches the corner of a notch, so that four faces meet
/// along one line, two of them in the same direction.
#[test]
fn a_hole_that_touches_an_inner_corner() {
    let u = [(0, 0), (19, 0), (19, 16), (13, 16), (13, 12), (6, 12), (6, 16), (0, 16)];
    let corners = u.map(|(x, y)| vec2(x as f64, y as f64));
    let b = prism(&Frame::WORLD, &corners, 19.0);
    let hole = rod(6.0, 9.0, 5.0, 3.0, 15.0);
    let v = (19.0 * 16.0 - 7.0 * 4.0) * 19.0;
    let common = 9.0 * PI * 14.0;
    expect(&subtract(&b, &hole).unwrap(), 12, 28, v - common);
    expect(&union(&b, &hole).unwrap(), 12, 26, v + 9.0 * PI);
}

#[test]
fn crossing_rods() {
    let a = cylinder(&Frame::from_z(vec3(0.0, 0.0, -2.0), Vec3::Z), 1.0, 4.0);
    let b = cylinder(&Frame::from_z(vec3(-2.0, 0.0, 0.0), Vec3::X), 1.0, 4.0);
    let steinmetz = 16.0 / 3.0;
    let i = intersect(&a, &b).unwrap();
    expect(&i, 4, 4, steinmetz);
    let u = union(&a, &b).unwrap();
    expect(&u, 8, 8, 8.0 * PI - steinmetz);
    let c = cylinder(&Frame::from_z(vec3(-2.0, 0.0, 0.0), Vec3::X), 0.5, 4.0);
    let u = union(&a, &c).unwrap();
    assert_eq!(u.face_count(), 7);
    check(&u, 1e-6).unwrap();
}

#[test]
fn spheres() {
    let a = sphere(&Frame::WORLD, 1.0);
    let b = sphere(&Frame::WORLD.at(vec3(1.0, 0.0, 0.0)), 1.0);
    let lens = 5.0 * PI / 12.0;
    let whole = 4.0 * PI / 3.0;
    expect(&intersect(&a, &b).unwrap(), 2, 1, lens);
    expect(&union(&a, &b).unwrap(), 2, 1, 2.0 * whole - lens);
    expect(&subtract(&a, &b).unwrap(), 2, 1, whole - lens);
    expect(&union(&a, &a).unwrap(), 1, 0, whole);
    let c = boxed([0.0, -2.0, -2.0], [2.0, 4.0, 4.0]);
    let half = subtract(&a, &c).unwrap();
    expect(&half, 2, 1, whole / 2.0);
    let other = intersect(&a, &c).unwrap();
    expect(&union(&half, &other).unwrap(), 1, 0, whole);
    let octant = intersect(&a, &boxed([0.0; 3], [2.0; 3])).unwrap();
    expect(&octant, 4, 6, whole / 8.0);
}

#[test]
fn cones_and_tori() {
    let c = cone(&Frame::WORLD, 1.0, 0.0, 2.0);
    let v = 2.0 * PI / 3.0;
    let half = subtract(&c, &boxed([0.0, -2.0, -1.0], [2.0, 4.0, 4.0])).unwrap();
    expect(&half, 3, 4, v / 2.0);
    let t = torus(&Frame::WORLD, 2.0, 0.5);
    let tv = 2.0 * PI * PI * 2.0 * 0.25;
    expect(&subtract(&t, &boxed([-4.0, -4.0, 0.0], [8.0, 8.0, 2.0])).unwrap(), 2, 2, tv / 2.0);
    expect(&subtract(&t, &boxed([0.0, -4.0, -2.0], [8.0, 8.0, 4.0])).unwrap(), 3, 2, tv / 2.0);
    expect(&intersect(&t, &boxed([0.0, 0.0, 0.0], [4.0; 3])).unwrap(), 4, 6, tv / 8.0);
}

#[test]
fn points() {
    let a = boxed([0.0; 3], [4.0, 4.0, 1.0]);
    let b = subtract(&a, &rod(2.0, 2.0, -1.0, 1.0, 3.0)).unwrap();
    let at = |x, y, z| point_in_body(&b, vec3(x, y, z), 1e-7);
    assert_eq!(at(0.5, 0.5, 0.5), Some(true));
    assert_eq!(at(2.0, 2.0, 0.5), Some(false));
    assert_eq!(at(2.0, 2.0, 5.0), Some(false));
}

#[test]
fn tilted_boxes_in_all_ways() {
    // A body and its copy, turned in many ways. Volumes have to add up.
    let a = boxed([-1.0; 3], [2.0; 3]);
    for i in 0..40 {
        let k = i as f64;
        let t =
            Transform::translate(vec3(0.3 * (k * 1.7).sin(), 0.4 * (k * 2.3).cos(), 0.2 * k.sin()))
                .after(&Transform::rotate(
                    Point::ZERO,
                    vec3(k.sin(), 1.0, (2.0 * k).cos()),
                    k * 0.37,
                ));
        let b = a.transformed(&t);
        let v = |op| {
            let r = boolean(&a, &b, op).unwrap_or_else(|e| panic!("case {i} {op:?}: {e}"));
            check(&r, 1e-6).unwrap_or_else(|e| panic!("case {i} {op:?}: {e}"));
            rough_volume(&r, 60)
        };
        let (u, n, d) = (v(Op::Union), v(Op::Intersect), v(Op::Subtract));
        assert!((u + n - 16.0).abs() < 0.4, "case {i}: {u} + {n}");
        assert!((d + n - 8.0).abs() < 0.3, "case {i}: {d} + {n}");
    }
}

#[test]
fn many_bodies_at_once() {
    // A net of bars in all three directions: every crossing is a cube that three
    // bars share.
    const N: usize = 5;
    let mut bars = Vec::new();
    for i in 0..N {
        for j in 0..N {
            let (a, b) = (3.0 * i as f64, 3.0 * j as f64);
            let long = 3.0 * N as f64;
            bars.push(boxed([-1.0, a, b], [long, 1.0, 1.0]));
            bars.push(boxed([a, -1.0, b], [1.0, long, 1.0]));
            bars.push(boxed([a, b, -1.0], [1.0, 1.0, long]));
        }
    }
    let c = union_all(&bars).unwrap();
    check(&c, 1e-7).unwrap();
    let n = N as f64;
    let want = 3.0 * n * n * 3.0 * n - 2.0 * n * n * n;
    assert!((heartwood::mass::volume(&c) - want).abs() < 1e-9 * want);
    // The flat faces of bars that lie in one plane have grown together.
    let one = bars.iter().try_fold(Body::new(), |a, b| union(&a, b)).unwrap();
    assert_eq!(c.face_count(), one.face_count());
    assert!(union_all(&[]).unwrap().is_empty());
    assert_eq!(union_all(&bars[..1]).unwrap().face_count(), 6);
    // Side by side without contact.
    let apart: Vec<Body> = (0..40).map(|i| rod(5.0 * i as f64, 0.0, 0.0, 1.0, 2.0)).collect();
    let c = union_all(&apart).unwrap();
    assert_eq!((c.face_count(), c.shells().len()), (120, 40));
}

#[test]
fn pegs_in_a_row_in_any_order() {
    // The outer pegs touch the middle one along a line, so its rims are cut
    // there first and joined again later.
    let peg = |i: usize| rod(10.0 * i as f64, 0.0, 0.0, 5.0, 10.0);
    for [i, j, k] in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let b = union(&union(&peg(i), &peg(j)).unwrap(), &peg(k)).unwrap();
        if let Err(e) = check(&b, 1e-6) {
            panic!("{i} {j} {k}: {e}");
        }
        let used: std::collections::BTreeSet<_> =
            b.edges().flat_map(|(_, e)| e.v).filter(|v| v.is_some()).collect();
        assert_eq!(b.vertices().count(), used.len(), "{i} {j} {k}: vertices without an edge");
    }
}

#[test]
fn plates_that_share_one_edge() {
    // Two plates meet in an upright edge only, so that edge is there twice.
    // The barrel then fills one of the corners beside it.
    let barrel = Frame::from_zx(vec3(0.0, 0.0, 6.0), Vec3::Y, Vec3::X);
    let parts = [
        boxed([0.0, 0.0, 0.0], [7.0, 15.0, 4.0]),
        boxed([-7.0, 15.0, 0.0], [7.0, 15.0, 4.0]),
        cylinder(&barrel, 6.0, 15.0),
    ];
    for [i, j, k] in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let b = union(&union(&parts[i], &parts[j]).unwrap(), &parts[k]).unwrap();
        expect(&b, 12, 26, 2288.953804);
    }
}

#[test]
fn far_from_the_origin() {
    // Up to ten kilometres the digits suffice, and beyond that the answer is no.
    for (far, ok) in [(1e4, true), (1e6, true), (9.9e6, true), (1.1e7, false), (1e12, false)] {
        let a = boxed([far, -far, far], [10.0; 3]);
        let b = rod(far + 5.0, -far + 5.0, far - 1.0, 2.0, 12.0);
        for (op, v) in [
            (Op::Subtract, 1000.0 - 40.0 * PI),
            (Op::Intersect, 40.0 * PI),
            (Op::Union, 1000.0 + 8.0 * PI),
        ] {
            match boolean(&a, &b, op) {
                Ok(c) => {
                    assert!(ok);
                    check(&c, 1e-7).unwrap();
                    let off = (heartwood::mass::volume(&c) - v).abs();
                    assert!(off < 1e-12 * far * v.max(1.0) + 1e-9, "{far} {op:?}: {off}");
                }
                Err(e) => {
                    assert!(!ok && e == heartwood::boolean::BooleanError::TooFar, "{far} {e}")
                }
            }
        }
    }
}
