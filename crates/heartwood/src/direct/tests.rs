//! Edits on simple parts, with volumes and counts known from formulas.

use super::*;
use crate::audit::audit_body;
use crate::boolean::{intersect, subtract, subtract_all, union};
use crate::geom::Curve;
use crate::math::vec::{vec2, vec3};
use crate::primitives::*;
use crate::topo::check;
use crate::topo::{EdgeGeom, EdgeId, Fin, Loc, VertId};
use std::f64::consts::PI;
use std::sync::Arc;

#[track_caller]
fn sound(b: &Body) {
    check(b, 1e-7).unwrap_or_else(|e| panic!("invalid: {e}"));
    audit_body(b).unwrap_or_else(|e| panic!("unsound: {e}"));
}

fn counts(b: &Body) -> [usize; 3] {
    [b.face_count(), b.edge_count(), b.vertex_count()]
}

#[track_caller]
fn expect(b: &Body, n: [usize; 3], volume: f64) {
    sound(b);
    let v = crate::mass::volume(b);
    assert!((v - volume).abs() < 1e-7 * (1.0 + volume.abs()), "volume {v}, expected {volume}");
    assert_eq!(counts(b), n, "faces, edges, vertices");
}

/// Turned and moved, so that nothing lines up with the axes.
fn askew() -> Transform {
    Transform::translate(vec3(31.7, -12.9, 4.3)).after(&Transform::rotate(
        Vec3::ZERO,
        vec3(0.3, -0.7, 0.55).unit(),
        1.234,
    ))
}

/// Runs a test on a body as it is, turned, scaled and mirrored. Lengths given
/// to the edit have to be multiplied by the number passed along.
fn everywhere(b: &Body, f: impl Fn(&Body, f64, &Transform)) {
    let big = Transform::scale(vec3(1.0, 2.0, 3.0), 25.0);
    let small = Transform::scale(Vec3::ZERO, 0.04);
    let mirror = Transform::mirror(vec3(0.4, 0.1, 0.0), vec3(1.0, 2.0, -0.5).unit());
    f(b, 1.0, &Transform::IDENTITY);
    for (t, k) in
        [(askew(), 1.0), (askew().after(&big), 25.0), (small.after(&askew()), 0.04), (mirror, 1.0)]
    {
        f(&b.transformed(&t), k, &t);
    }
}

fn boxed(x: [f64; 3], s: [f64; 3]) -> Body {
    block_between(vec3(x[0], x[1], x[2]), vec3(x[0] + s[0], x[1] + s[1], x[2] + s[2]))
}
fn rod(x: f64, y: f64, z: f64, r: f64, h: f64) -> Body {
    cylinder(&Frame::WORLD.at(vec3(x, y, z)), r, h)
}

/// The face whose surface contains `p`, with `p` inside its box.
#[track_caller]
fn face_at(b: &Body, p: Point) -> FaceId {
    b.faces()
        .find(|(id, f)| f.surface.dist(p).abs() < 1e-6 && b.chart(*id).locate(p, 1e-6) != Loc::Out)
        .expect("a face at the point")
        .0
}

/// A 40 x 30 x 10 plate with a hole of radius 5 at (10, 15) and a boss of
/// radius 4 and height 6 at (28, 15).
fn plate() -> Body {
    let b = subtract(&boxed([0.0; 3], [40.0, 30.0, 10.0]), &rod(10.0, 15.0, -1.0, 5.0, 12.0));
    union(&b.unwrap(), &rod(28.0, 15.0, 9.0, 4.0, 7.0)).unwrap()
}

/// An L of 30 x 20 x 10 with arms 8 thick.
fn bracket() -> Body {
    let p = [(0.0, 0.0), (30.0, 0.0), (30.0, 8.0), (8.0, 8.0), (8.0, 20.0), (0.0, 20.0)];
    prism(&Frame::WORLD, &p.map(|p| vec2(p.0, p.1)), 10.0)
}

/// Adds a face bounded by one chain of edges, with its outside where `n` points.
fn patch(b: &mut Body, s: Surface, n: Vec3, edges: &[EdgeId]) {
    let mut rest = edges.to_vec();
    let mut fins = vec![Fin { edge: rest.remove(0), fwd: true }];
    while !rest.is_empty() {
        let last = fins[fins.len() - 1];
        let v = b.edge(last.edge).v[last.fwd as usize];
        let i = rest.iter().position(|&e| b.edge(e).v.contains(&v)).expect("a closed chain");
        let e = rest.remove(i);
        fins.push(Fin { edge: e, fwd: b.edge(e).v[0] == v });
    }
    let mut around = Vec3::ZERO;
    for f in &fins {
        let g = &b.edge(f.edge).geom;
        let (p, q) = if f.fwd { (g.start(), g.end()) } else { (g.end(), g.start()) };
        around += p.cross(g.mid()) + g.mid().cross(q);
    }
    if around.dot(n) < 0.0 {
        fins.reverse();
        fins.iter_mut().for_each(|f| f.fwd ^= true);
    }
    let sense = s.normal(b.edge(fins[0].edge).geom.mid()).dot(n) > 0.0;
    b.add_face(Face::new(s, sense, [fins]));
}

fn arc(b: &mut Body, o: Point, p: VertId, q: VertId) -> EdgeId {
    let (x, y) = (b.vertex(p).p - o, b.vertex(q).p - o);
    let f = Frame::from_zx(o, x.cross(y), x);
    let g = EdgeGeom::new(Curve::circle(f, x.norm()), 0.0, x.angle(y));
    b.add_edge(Arc::new(g), [p, q])
}

/// A box with every edge and corner rounded.
fn pebble(size: [f64; 3], r: f64) -> Body {
    let mut b = Body::new();
    let ax = [Vec3::X, Vec3::Y, Vec3::Z];
    let up = |c: usize, a: usize| if c >> a & 1 == 1 { 1.0 } else { -1.0 };
    let centre = |c: usize| {
        (0..3).fold(Vec3::ZERO, |p, a| p + ax[a] * if up(c, a) > 0.0 { size[a] - r } else { r })
    };
    let mut v = [[VertId::NONE; 3]; 8];
    for c in 0..8 {
        for a in 0..3 {
            v[c][a] = b.add_vertex(centre(c) + ax[a] * (r * up(c, a)));
        }
    }
    // Lines by corner, direction and side; arcs by corner and the axis that
    // they go around.
    let mut line = std::collections::HashMap::new();
    let mut bow = [[EdgeId::NONE; 3]; 8];
    for c in 0..8 {
        for d in 0..3 {
            let (x, y) = ((d + 1) % 3, (d + 2) % 3);
            bow[c][d] = arc(&mut b, centre(c), v[c][x], v[c][y]);
            if c >> d & 1 == 0 {
                for a in [x, y] {
                    line.insert((c, d, a), b.add_line(v[c][a], v[c | 1 << d][a]));
                }
            }
        }
    }
    for c in 0..8 {
        let n = ax[0] * up(c, 0) + ax[1] * up(c, 1) + ax[2] * up(c, 2);
        let s = Surface::Sphere { f: Frame::WORLD.at(centre(c)), r };
        patch(&mut b, s, n, &bow[c]);
        for d in (0..3).filter(|d| c >> d & 1 == 0) {
            let (x, y) = ((d + 1) % 3, (d + 2) % 3);
            let n = ax[x] * up(c, x) + ax[y] * up(c, y);
            let s = Surface::Cylinder { f: Frame::from_z(centre(c), ax[d]), r };
            let far = bow[c | 1 << d][d];
            patch(&mut b, s, n, &[bow[c][d], line[&(c, d, x)], far, line[&(c, d, y)]]);
        }
    }
    for a in 0..3 {
        for side in 0..2 {
            let (x, y) = ((a + 1) % 3, (a + 2) % 3);
            let c = side << a;
            let n = ax[a] * up(c, a);
            let s = Surface::Plane(Frame::from_z(centre(c) + n * r, n));
            let e = [
                line[&(c, x, a)],
                line[&(c | 1 << x, y, a)],
                line[&(c | 1 << y, x, a)],
                line[&(c, y, a)],
            ];
            patch(&mut b, s, n, &e);
        }
    }
    b
}

/// An upright prism over a polygon whose corners are rounded with their own
/// radii, 0 for a sharp one. Corners may be concave.
fn slab(pts: &[(f64, f64, f64)], h: f64) -> Body {
    let n = pts.len();
    let at = |i: usize| vec3(pts[i % n].0, pts[i % n].1, 0.0);
    let mut b = Body::new();
    let up = Vec3::Z * h;
    let (mut lo, mut hi, mut walls) = (Vec::new(), Vec::new(), Vec::new());
    // For every corner where its arc starts and ends, below and above.
    let mut ends = Vec::new();
    for i in 0..n {
        let (p, r) = (at(i), pts[i].2);
        let (u, w) = ((p - at(i + n - 1)).unit(), (at(i + 1) - p).unit());
        if r == 0.0 {
            let v = [b.add_vertex(p), b.add_vertex(p + up)];
            ends.push((v, v, b.add_line(v[0], v[1]), None));
            continue;
        }
        let turn = u.cross(w).z;
        let back = r * (u.angle(w) * 0.5).tan();
        let o = p - u * back + Vec3::Z.cross(u) * (r * turn.signum());
        let (s, e) = (p - u * back, p + w * back);
        let v = [b.add_vertex(s), b.add_vertex(s + up)];
        let q = [b.add_vertex(e), b.add_vertex(e + up)];
        let (x, y) = (b.add_line(v[0], v[1]), b.add_line(q[0], q[1]));
        let (a, c) = (arc(&mut b, o, v[0], q[0]), arc(&mut b, o + up, v[1], q[1]));
        lo.push(a);
        hi.push(c);
        let s = Surface::Cylinder { f: Frame::WORLD.at(o), r };
        walls.push((s, (p - o) * turn.signum(), [x, a, y, c]));
        ends.push((v, q, x, Some(y)));
    }
    for i in 0..n {
        let (a, z) = (&ends[i], &ends[(i + 1) % n]);
        let (x, y) = (b.add_line(a.1[0], z.0[0]), b.add_line(a.1[1], z.0[1]));
        lo.push(x);
        hi.push(y);
        let out = (at(i + 1) - at(i)).cross(Vec3::Z);
        let s = Surface::Plane(Frame::from_z(at(i), out));
        walls.push((s, out, [a.3.unwrap_or(a.2), x, z.2, y]));
    }
    for (s, n, e) in walls {
        patch(&mut b, s, n, &e);
    }
    patch(&mut b, Surface::Plane(Frame::WORLD.flipped()), -Vec3::Z, &lo);
    patch(&mut b, Surface::Plane(Frame::WORLD.at(up)), Vec3::Z, &hi);
    b
}

#[test]
fn a_box_grows_and_shrinks() {
    everywhere(&boxed([0.0; 3], [40.0, 30.0, 20.0]), |b, k, _| {
        for d in [1.0, 7.25, -2.0, -9.9] {
            let v = (40.0 + 2.0 * d) * (30.0 + 2.0 * d) * (20.0 + 2.0 * d) * k * k * k;
            expect(&offset_body(b, d * k).unwrap(), [6, 12, 8], v);
        }
    });
}

#[test]
fn round_bodies_grow_and_shrink() {
    everywhere(&rod(1.0, 2.0, 3.0, 5.0, 12.0), |b, k, _| {
        for d in [1.0, -2.0] {
            let v = PI * (5.0 + d) * (5.0 + d) * (12.0 + 2.0 * d) * k * k * k;
            expect(&offset_body(b, d * k).unwrap(), [3, 2, 0], v);
        }
    });
    everywhere(&sphere(&Frame::WORLD, 5.0), |b, k, _| {
        let v = 4.0 / 3.0 * PI * 27.0 * k * k * k;
        expect(&offset_body(b, -2.0 * k).unwrap(), [1, 0, 0], v);
    });
    everywhere(&torus(&Frame::WORLD, 10.0, 3.0), |b, k, _| {
        let v = 2.0 * PI * PI * 10.0 * 16.0 * k * k * k;
        expect(&offset_body(b, 1.0 * k).unwrap(), [1, 0, 0], v);
    });
    // A frustum: the radii change by d (1 / cos a -+ tan a).
    everywhere(&cone(&Frame::WORLD, 10.0, 6.0, 8.0), |b, k, _| {
        for d in [1.0, -1.5] {
            let (t, c) = (0.5, 1.0 / 1.25f64.sqrt());
            let (a, z) = (10.0 + d / c + d * t, 6.0 + d / c - d * t);
            let v = PI / 3.0 * (8.0 + 2.0 * d) * (a * a + a * z + z * z) * k * k * k;
            expect(&offset_body(b, d * k).unwrap(), [3, 2, 0], v);
        }
    });
    // A pointed cone stays pointed.
    everywhere(&cone(&Frame::WORLD, 6.0, 0.0, 8.0), |b, k, _| {
        for d in [1.0, -1.5] {
            // Similar to the old one, about the centre of the inscribed ball,
            // which has radius 3.
            let s = (3.0 + d) / 3.0;
            let v = PI / 3.0 * 36.0 * 8.0 * s * s * s * k * k * k;
            expect(&offset_body(b, d * k).unwrap(), [2, 1, 0], v);
        }
    });
}

#[test]
fn a_bracket_and_a_plate_grow_and_shrink() {
    everywhere(&bracket(), |b, k, _| {
        for d in [1.0, -2.0] {
            let area = (30.0 + 2.0 * d) * (8.0 + 2.0 * d) + (8.0 + 2.0 * d) * 12.0;
            let v = area * (10.0 + 2.0 * d) * k * k * k;
            expect(&offset_body(b, d * k).unwrap(), [8, 18, 12], v);
        }
    });
    everywhere(&plate(), |b, k, _| {
        for d in [1.0, -1.5] {
            let v = ((40.0 + 2.0 * d) * (30.0 + 2.0 * d) - PI * (5.0 - d) * (5.0 - d))
                * (10.0 + 2.0 * d)
                + PI * (4.0 + d) * (4.0 + d) * 6.0;
            expect(&offset_body(b, d * k).unwrap(), [9, 16, 8], v * k * k * k);
        }
    });
}

#[test]
fn single_faces_move() {
    everywhere(&plate(), |b, k, t| {
        let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
        let v0 = crate::mass::volume(b);
        let k3 = k * k * k;
        // The hole, the top of the boss, the side of the boss, an outer wall.
        let hole = at(5.0, 15.0, 5.0);
        let v = v0 - PI * (36.0 - 25.0) * 10.0 * k3;
        expect(&offset_faces(b, &[(hole, -k)]).unwrap(), [9, 16, 8], v);
        let top = at(28.0, 15.0, 16.0);
        let c = offset_faces(b, &[(top, 2.0 * k)]).unwrap();
        expect(&c, [9, 16, 8], v0 + PI * 32.0 * k3);
        let side = at(24.0, 15.0, 13.0);
        let c = offset_faces(b, &[(side, -k), (top, k)]).unwrap();
        expect(&c, [9, 16, 8], v0 + (PI * 9.0 * 7.0 - PI * 16.0 * 6.0) * k3);
        let wall = at(40.0, 3.0, 4.0);
        let c = offset_faces(b, &[(wall, 3.0 * k)]).unwrap();
        expect(&c, [9, 16, 8], v0 + 3.0 * 300.0 * k3);
        // Only the edges of the wall and of its neighbours are new.
        assert_eq!(c.faces().count(), 9);
        assert!(std::ptr::eq(c.face(hole), b.face(hole)));
        // The hole moves along as a whole.
        let go = |x, y, z| Transform::translate(t.point(vec3(x, y, z)) - t.point(Vec3::ZERO));
        let c = move_faces(b, &[hole], &go(2.0, -6.0, 0.0)).unwrap();
        expect(&c, [9, 16, 8], v0);
        // The hole may not leave the plate, or meet the boss.
        for m in [go(-6.0, 0.0, 0.0), go(12.0, 0.0, 0.0), go(40.0, 0.0, 0.0)] {
            let r = move_faces(b, &[hole], &m);
            assert!(r.is_err(), "{m:?}");
        }
        move_faces(b, &[side, top], &go(0.0, 20.0, 0.0)).unwrap_err();
        let c = move_faces(b, &[side, top], &go(3.0, 5.0, 1.0)).unwrap();
        expect(&c, [9, 16, 8], v0 + PI * 16.0 * k3);
    });
}

#[test]
fn faces_get_other_surfaces() {
    let b = boxed([0.0; 3], [10.0; 3]);
    let top = face_at(&b, vec3(5.0, 5.0, 10.0));
    // A sloping roof, given with either orientation.
    let (s, c) = sin_cos(0.3);
    let f = Frame::from_z(vec3(5.0, 5.0, 12.0), vec3(s, 0.0, c));
    for f in [f, f.flipped()] {
        let r = replace_surfaces(&b, &[(top, Surface::Plane(f))]).unwrap();
        expect(&r, [6, 12, 8], 1200.0);
    }
    // A domed roof: a ball over the box, cut by its walls.
    let ball = |o: Point, r: f64| Surface::Sphere { f: Frame::WORLD.at(o), r };
    let r = replace_surfaces(&b, &[(top, ball(vec3(5.0, 5.0, 0.0), 12.0))]).unwrap();
    sound(&r);
    assert_eq!(counts(&r), [6, 12, 8]);
    // And a dent: the ball lies above, and the outside is within it.
    let r = replace_surfaces(&b, &[(top, ball(vec3(5.0, 5.0, 20.0), 12.0))]).unwrap();
    sound(&r);
    assert!(crate::mass::volume(&r) < 1000.0);
    // A roof that runs into the floor makes a wedge, without the far wall.
    let f = Frame::from_z(vec3(5.0, 5.0, 3.0), vec3(1.0, 0.0, 1.0));
    expect(&replace_surfaces(&b, &[(top, Surface::Plane(f))]).unwrap(), [5, 9, 6], 320.0);
    let under = Surface::Plane(Frame::WORLD.at(vec3(0.0, 0.0, -1.0)));
    replace_surfaces(&b, &[(top, under)]).unwrap_err();
}

#[test]
fn drafts_on_boxes_and_cylinders() {
    let b = boxed([0.0; 3], [20.0, 20.0, 10.0]);
    let (sn, cs) = sin_cos(0.1);
    everywhere(&b, |b, k, t| {
        let k3 = k * k * k;
        let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
        let sides = [at(0.0, 9.0, 4.0), at(20.0, 9.0, 4.0), at(9.0, 0.0, 4.0), at(9.0, 20.0, 4.0)];
        let up = t.dir(Vec3::Z);
        let base = Frame::from_z(t.point(vec3(3.0, 4.0, 0.0)), up);
        // A frustum of a pyramid.
        let a = 20.0 - 20.0 * sn / cs;
        let v = 10.0 / 3.0 * (400.0 + a * a + 20.0 * a) * k3;
        let c = draft(b, &sides, &base, up, 0.1).unwrap();
        expect(&c, [6, 12, 8], v);
        // Back to the box.
        expect(&draft(&c, &sides, &base, up, 0.0).unwrap(), [6, 12, 8], 4000.0 * k3);
        // One wall, about the middle: as much is added as goes.
        let mid = Frame::from_z(t.point(vec3(3.0, 4.0, 5.0)), up);
        expect(&draft(b, &sides[..1], &mid, up, -0.2).unwrap(), [6, 12, 8], 4000.0 * k3);
        // The top cannot take a draft.
        draft(b, &[at(5.0, 5.0, 10.0)], &mid, up, 0.1).unwrap_err();
    });
    everywhere(&plate(), |b, k, t| {
        let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
        let up = t.dir(Vec3::Z);
        let v0 = crate::mass::volume(b);
        // The boss gets narrower upwards, the hole wider.
        let base = Frame::from_z(t.point(vec3(0.0, 0.0, 10.0)), up);
        let r = 4.0 - 6.0 * sn / cs;
        let boss = PI / 3.0 * 6.0 * (16.0 + r * r + 4.0 * r) - PI * 16.0 * 6.0;
        let q = 5.0 - 10.0 * sn / cs;
        let hole = PI * 250.0 - PI / 3.0 * 10.0 * (25.0 + q * q + 5.0 * q);
        let list = [at(24.0, 15.0, 13.0), at(5.0, 15.0, 4.0)];
        let c = draft(b, &list, &base, up, 0.1).unwrap();
        expect(&c, [9, 16, 8], v0 + (boss + hole) * k * k * k);
        let c = draft(&c, &list, &base, up, 0.0).unwrap();
        expect(&c, [9, 16, 8], v0);
    });
}

#[test]
fn features_can_be_deleted() {
    everywhere(&plate(), |b, k, t| {
        let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
        let v0 = 12000.0 * k * k * k;
        let hole = at(5.0, 15.0, 5.0);
        let (side, top) = (at(24.0, 15.0, 13.0), at(28.0, 15.0, 16.0));
        let boss = PI * 16.0 * 6.0 * k * k * k;
        expect(&delete_faces(b, &[hole]).unwrap(), [8, 14, 8], v0 + boss);
        expect(&delete_faces(b, &[hole, top, side]).unwrap(), [6, 12, 8], v0);
        // Without its top the boss has no end.
        delete_faces(b, &[top]).unwrap_err();
        delete_faces(b, &[side]).unwrap_err();
    });
    // A pocket and a slot.
    let b = boxed([0.0; 3], [40.0, 30.0, 10.0]);
    let pocket = subtract(&b, &boxed([5.0, 5.0, 6.0], [10.0, 8.0, 10.0])).unwrap();
    let slot = subtract(&pocket, &boxed([22.0, -1.0, 4.0], [7.0, 40.0, 10.0])).unwrap();
    everywhere(&slot, |b, k, t| {
        let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
        let k3 = k * k * k;
        let pocket = [
            at(8.0, 7.0, 6.0),
            at(5.0, 7.0, 8.0),
            at(15.0, 7.0, 8.0),
            at(8.0, 5.0, 8.0),
            at(8.0, 13.0, 8.0),
        ];
        let slot = [at(22.0, 7.0, 8.0), at(29.0, 7.0, 8.0), at(25.0, 7.0, 4.0)];
        let (vp, vs) = (320.0, 7.0 * 6.0 * 30.0);
        expect(&delete_faces(b, &pocket).unwrap(), [10, 24, 16], (12000.0 - vs) * k3);
        expect(&delete_faces(b, &slot).unwrap(), [11, 24, 16], (12000.0 - vp) * k3);
        let both: Vec<_> = pocket.into_iter().chain(slot).collect();
        expect(&delete_faces(b, &both).unwrap(), [6, 12, 8], 12000.0 * k3);
    });
}

/// A 20 x 10 x 8 box with one long top edge cut off, 3 wide and 2 high.
fn chamfered() -> Body {
    let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (7.0, 8.0), (0.0, 8.0)];
    prism(&Frame::WORLD, &p.map(|p| vec2(p.0, p.1)), 20.0)
}

#[test]
fn chamfers_can_be_deleted() {
    everywhere(&chamfered(), |b, k, t| {
        let cut = face_at(b, t.point(vec3(8.5, 7.0, 4.0)));
        expect(&delete_faces(b, &[cut]).unwrap(), [6, 12, 8], 1600.0 * k * k * k);
    });
    // Around a cylinder.
    let f = Frame::WORLD;
    let b = union(&cylinder(&f, 5.0, 8.0), &cone(&f.at(vec3(0.0, 0.0, 8.0)), 5.0, 4.0, 1.0));
    everywhere(&b.unwrap(), |b, k, t| {
        let cut = face_at(b, t.point(vec3(4.5, 0.0, 8.5)));
        let k3 = k * k * k;
        expect(&delete_faces(b, &[cut]).unwrap(), [3, 2, 0], PI * 25.0 * 9.0 * k3);
        // Without its flat end the cone runs into a point.
        let top = face_at(b, t.point(vec3(0.0, 0.0, 9.0)));
        let c = delete_faces(b, &[top]).unwrap();
        expect(&c, [3, 2, 0], (PI * 25.0 * 8.0 + PI * 25.0 * 5.0 / 3.0) * k3);
    });
}

#[test]
fn faces_that_shrink_away_are_taken_out() {
    everywhere(&chamfered(), |b, k, t| {
        // The chamfer is gone when the walls next to it have moved far enough.
        let cut = face_at(b, t.point(vec3(8.5, 7.0, 4.0)));
        let c = offset_faces(b, &[(cut, 4.0 * k)]).unwrap();
        expect(&c, [6, 12, 8], 1600.0 * k * k * k);
        // The top gets narrower until the chamfer meets the far wall.
        let top = face_at(b, t.point(vec3(3.0, 8.0, 4.0)));
        let c = offset_faces(b, &[(top, 5.0 * k)]).unwrap();
        let v = 60.0 + 0.5 * 10.0 * 10.0 / 1.5;
        expect(&c, [6, 12, 8], v * 20.0 * k * k * k);
    });
}

/// The top of the cone runs out of a side of the block, and one edge of the top
/// shrinks to nothing on the way. There the plane of the top only just cuts into
/// the cone, so that the next corner can lie on either side.
#[test]
fn a_cone_grows_past_the_side_of_a_block() {
    let part = |h: f64| {
        let block = boxed([-6.0, -8.0, 0.0], [8.0, 8.0, 15.7]);
        union(&cone(&Frame::WORLD, 11.0, 11.0 - 0.4 * h, h), &block).unwrap()
    };
    everywhere(&part(10.0), |b, k, t| {
        let volume = |h: f64| crate::mass::volume(&part(h)) * k.powi(3);
        let top = face_at(b, t.point(vec3(2.5, 1.0, 10.0)));
        let up = offset_faces(b, &[(top, 4.8 * k)]).unwrap();
        expect(&up, counts(&part(14.8)), volume(14.8));
        let back = offset_faces(&up, &[(top, -4.8 * k)]).unwrap();
        expect(&back, counts(b), volume(10.0));
    });
}

/// Two steps on one block that slide past each other. The convex edge between
/// them shrinks to nothing and comes back as a concave one.
#[test]
fn steps_slide_past_each_other() {
    let part = |a: f64, b: f64| {
        let low = boxed([0.0; 3], [30.0, 10.0, 10.0]);
        let left = boxed([0.0, 0.0, 0.0], [a, 20.0, 10.0]);
        let right = boxed([b, 0.0, 0.0], [30.0 - b, 10.0, 20.0]);
        union(&union(&low, &left).unwrap(), &right).unwrap()
    };
    everywhere(&part(12.0, 18.0), |b, k, t| {
        let left = face_at(b, t.point(vec3(12.0, 15.0, 5.0)));
        let past = offset_faces(b, &[(left, 11.0 * k)]).unwrap();
        // 30 x 10 x 10, and on it 23 x 10 x 10 and 12 x 10 x 10.
        expect(&past, counts(&part(23.0, 18.0)), 6500.0 * k.powi(3));
        let back = offset_faces(&past, &[(left, -11.0 * k)]).unwrap();
        expect(&back, counts(b), 5400.0 * k.powi(3));
    });
}

#[test]
fn rounds_shrink_to_sharp_edges() {
    let b = slab(&[(0.0, 0.0, 2.0), (30.0, 0.0, 3.0), (30.0, 20.0, 3.0), (0.0, 20.0, 0.0)], 12.0);
    everywhere(&b, |b, k, _| {
        let k3 = k * k * k;
        let lost = |r: f64| (1.0 - PI / 4.0) * r * r;
        for (d, n) in [
            (1.0, [9, 21, 14]),
            (-1.0, [9, 21, 14]),
            (-2.0, [8, 18, 12]),
            (-2.5, [8, 18, 12]),
            (-3.0, [6, 12, 8]),
            (-4.0, [6, 12, 8]),
        ] {
            let left = |r: f64| lost((r + d).max(0.0));
            let a = (30.0 + 2.0 * d) * (20.0 + 2.0 * d) - left(2.0) - 2.0 * left(3.0);
            expect(&offset_body(b, d * k).unwrap(), n, a * (12.0 + 2.0 * d) * k3);
        }
    });
    let ball = |r: f64| 4.0 / 3.0 * PI * r * r * r;
    everywhere(&pebble([20.0, 16.0, 12.0], 2.0), |b, k, _| {
        for (d, n) in
            [(1.5, [26, 48, 24]), (-1.0, [26, 48, 24]), (-2.0, [6, 12, 8]), (-3.5, [6, 12, 8])]
        {
            let r = f64::max(2.0 + d, 0.0);
            let [x, y, z] = [16.0, 12.0, 8.0].map(|a| a + 2.0 * (2.0 + d - r));
            let v =
                x * y * z + 2.0 * r * (x * y + y * z + z * x) + PI * r * r * (x + y + z) + ball(r);
            expect(&offset_body(b, d * k).unwrap(), n, v * k * k * k);
        }
    });
}

#[test]
fn holes_and_bosses_close_up() {
    everywhere(&plate(), |b, k, _| {
        let c = offset_body(b, 6.0 * k).unwrap();
        let v = 52.0 * 42.0 * 22.0 + PI * 100.0 * 6.0;
        expect(&c, [8, 14, 8], v * k * k * k);
    });
    let b = union(&boxed([0.0; 3], [40.0, 40.0, 30.0]), &rod(20.0, 20.0, 29.0, 4.0, 11.0));
    everywhere(&b.unwrap(), |b, k, _| {
        let c = offset_body(b, -5.0 * k).unwrap();
        expect(&c, [6, 12, 8], 30.0 * 30.0 * 20.0 * k * k * k);
    });
}

#[test]
fn many_holes_close_one_by_one() {
    let n = 18;
    let side = 10.0 * n as f64;
    let holes: Vec<Body> = (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as f64, (i / n) as f64);
            rod(10.0 * x + 5.0, 10.0 * y + 5.0, -1.0, 1.0 + 0.006 * i as f64, 12.0)
        })
        .collect();
    let b = subtract_all(&boxed([0.0; 3], [side, side, 10.0]), &holes).unwrap();
    assert_eq!(b.face_count(), 6 + n * n);
    let c = offset_body(&b, 3.0).unwrap();
    expect(&c, [6, 12, 8], (side + 6.0) * (side + 6.0) * 16.0);
}

#[test]
fn parts_that_touch_in_a_corner_come_apart() {
    // Two hollows inside a block that meet in one point.
    let hollows = [boxed([2.0; 3], [3.0; 3]), boxed([5.0; 3], [4.0; 3])];
    let b = subtract_all(&boxed([0.0; 3], [12.0; 3]), &hollows).unwrap();
    assert_eq!(counts(&b), [18, 36, 23]);
    everywhere(&b, |b, k, _| {
        // Both shrink when the body grows.
        let c = offset_body(b, 0.5 * k).unwrap();
        expect(&c, [18, 36, 24], (13.0 * 13.0 * 13.0 - 8.0 - 27.0) * k * k * k);
        // Growing, they would run into each other.
        assert!(offset_body(b, -0.5 * k).is_err());
        // One of them goes, and the other keeps its corner.
        let one = b.shells().into_iter().find(|s| {
            let v: f64 = s.iter().map(|&f| crate::mass::face_mass(b, f).area).sum();
            (v - 6.0 * 9.0 * k * k).abs() < 1e-6 * k * k
        });
        let one = one.unwrap();
        let c = delete_faces(b, &one).unwrap();
        expect(&c, [12, 24, 16], (12.0 * 12.0 * 12.0 - 64.0) * k * k * k);
        let list: Vec<(FaceId, f64)> = one.iter().map(|&f| (f, 0.5 * k)).collect();
        let c = offset_faces(b, &list).unwrap();
        expect(&c, [18, 36, 24], (12.0 * 12.0 * 12.0 - 8.0 - 64.0) * k * k * k);
    });
}

#[test]
fn a_side_does_not_pass_a_boss() {
    // The bottom goes up past the root of a boss on the front.
    let f = Frame::from_z(vec3(13.0, 2.0, 3.0), -Vec3::Y);
    for tool in [cylinder(&f, 1.2, 6.0), cone(&f, 1.2, 1.0, 6.0)] {
        let b = union(&boxed([0.0; 3], [40.0, 30.0, 16.0]), &tool).unwrap();
        everywhere(&b, |b, k, t| {
            let f = face_at(b, t.point(vec3(1.0, 1.0, 0.0)));
            for d in [1.9, 2.5, 3.0, 4.1] {
                let c = offset_faces(b, &[(f, -d * k)]);
                assert!(matches!(c, Err(DirectError::Torn(_))), "{d}: {:?}", c.map(|c| counts(&c)));
            }
        });
    }
}

#[test]
fn ribs_and_flanges_close_up() {
    let k3 = |k: f64| k * k * k;
    // A rib on a block, away from its sides, and one that runs up to them.
    let base = boxed([0.0; 3], [40.0, 30.0, 20.0]);
    for (x, w) in [(5.0, 30.0), (0.0, 40.0)] {
        let b = union(&base, &boxed([x, 10.0, 19.0], [w, 3.0, 9.0])).unwrap();
        everywhere(&b, |b, k, _| {
            let c = offset_body(b, -2.0 * k).unwrap();
            expect(&c, [6, 12, 8], 36.0 * 26.0 * 16.0 * k3(k));
            let c = offset_body(b, -k).unwrap();
            let rib = (w - 2.0) * 1.0 * 8.0;
            sound(&c);
            let v = crate::mass::volume(&c);
            assert!((v - (38.0 * 28.0 * 18.0 + rib) * k3(k)).abs() < 1e-7 * v, "{v}");
        });
    }
    // The thin arm of an L is gone, the thick one stays.
    let p = [(0.0, 0.0), (30.0, 0.0), (30.0, 3.0), (12.0, 3.0), (12.0, 20.0), (0.0, 20.0)];
    let b = prism(&Frame::WORLD, &p.map(|p| vec2(p.0, p.1)), 10.0);
    everywhere(&b, |b, k, _| {
        let c = offset_body(b, -2.0 * k).unwrap();
        expect(&c, [6, 12, 8], 8.0 * 16.0 * 6.0 * k3(k));
    });
    // Slots and grooves close when the part grows.
    let slot = subtract(&base, &boxed([-1.0, 10.0, 12.0], [50.0, 3.0, 9.0])).unwrap();
    let groove = subtract(&base, &boxed([5.0, 10.0, 12.0], [30.0, 3.0, 9.0])).unwrap();
    for b in [slot, groove] {
        everywhere(&b, |b, k, _| {
            let c = offset_body(b, 2.0 * k).unwrap();
            expect(&c, [6, 12, 8], 44.0 * 34.0 * 24.0 * k3(k));
        });
    }
}

#[test]
fn steps_and_bosses_can_be_pushed_through() {
    let base = boxed([0.0; 3], [40.0, 30.0, 20.0]);
    let round = union(&base, &rod(20.0, 15.0, 19.0, 5.0, 4.0)).unwrap();
    let square = union(&base, &boxed([10.0, 10.0, 19.0], [8.0, 9.0, 4.0])).unwrap();
    let step = union(&base, &boxed([0.0, 0.0, 19.0], [15.0, 30.0, 4.0])).unwrap();
    for (b, p, a, n, flat) in [
        (round, vec3(20.0, 15.0, 23.0), PI * 25.0, [8, 14, 8], [6, 12, 8]),
        (square, vec3(12.0, 12.0, 23.0), 72.0, [11, 24, 16], [6, 12, 8]),
        (step, vec3(3.0, 9.0, 23.0), 450.0, [8, 18, 12], [6, 12, 8]),
    ] {
        everywhere(&b, |b, k, t| {
            let top = face_at(b, t.point(p));
            let k3 = k * k * k;
            let c = offset_faces(b, &[(top, 2.0 * k)]).unwrap();
            expect(&c, n, (24000.0 + 5.0 * a) * k3);
            let c = offset_faces(b, &[(top, -3.0 * k)]).unwrap();
            expect(&c, flat, 24000.0 * k3);
            let c = offset_faces(b, &[(top, -7.0 * k)]).unwrap();
            expect(&c, n, (24000.0 - 4.0 * a) * k3);
            // Beyond the bottom there is nothing left under the step.
            if a == 450.0 {
                let c = offset_faces(b, &[(top, -25.0 * k)]).unwrap();
                expect(&c, flat, 15000.0 * k3);
            }
        });
    }
}

#[test]
fn steep_drafts_close_the_top() {
    for (x, y) in [(20.0, 20.0), (20.0, 14.0)] {
        everywhere(&boxed([0.0; 3], [x, y, 30.0]), |b, k, t| {
            let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
            let sides = [at(0.0, 9.0, 4.0), at(x, 9.0, 4.0), at(9.0, 0.0, 4.0), at(9.0, y, 4.0)];
            let up = t.dir(Vec3::Z);
            let base = Frame::from_z(t.point(Vec3::ZERO), up);
            // At 45 degrees the walls meet over the middle of the short side.
            let c = draft(b, &sides, &base, up, PI / 4.0).unwrap();
            let h = 0.5 * y;
            let v = y * y * y / 6.0 + (x - y) * y * h / 2.0;
            let n = if x == y { [5, 8, 5] } else { [5, 9, 6] };
            expect(&c, n, v * k * k * k);
        });
    }
}

#[test]
fn boxes_become_shells() {
    everywhere(&boxed([0.0; 3], [40.0, 30.0, 20.0]), |b, k, t| {
        let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
        let k3 = k * k * k;
        let (top, floor) = (at(9.0, 9.0, 20.0), at(9.0, 9.0, 0.0));
        let (left, right) = (at(0.0, 9.0, 9.0), at(40.0, 9.0, 9.0));
        let (front, back) = (at(9.0, 0.0, 9.0), at(9.0, 30.0, 9.0));
        // The case the benchmarks use.
        let c = shell(b, 2.0 * k, &[top]).unwrap();
        expect(&c, [11, 24, 16], 7152.0 * k3);
        let area: f64 = c.faces().map(|f| crate::mass::face_mass(&c, f.0).area).sum();
        assert!((area - 7432.0 * k * k).abs() < 1e-6 * k * k);
        // A closed void.
        let hollow = |x, y, z| (24000.0 - x * y * z) * k3;
        expect(&shell(b, 2.0 * k, &[]).unwrap(), [12, 24, 16], hollow(36.0, 26.0, 16.0));
        // Open at two ends, at two faces next to each other, and at a corner.
        let c = shell(b, 2.0 * k, &[left, right]).unwrap();
        expect(&c, [10, 24, 16], hollow(40.0, 26.0, 16.0));
        let c = shell(b, 2.0 * k, &[top, left]).unwrap();
        expect(&c, [10, 24, 16], hollow(38.0, 26.0, 18.0));
        let c = shell(b, 2.0 * k, &[top, left, front]).unwrap();
        expect(&c, [9, 21, 14], hollow(38.0, 28.0, 18.0));
        // A channel, an L of two plates, and one plate.
        let c = shell(b, 2.0 * k, &[top, left, right]).unwrap();
        expect(&c, [10, 24, 16], hollow(40.0, 26.0, 18.0));
        let c = shell(b, 2.0 * k, &[top, left, right, back]).unwrap();
        expect(&c, [8, 18, 12], hollow(40.0, 28.0, 18.0));
        let c = shell(b, 2.0 * k, &[top, left, right, back, front]).unwrap();
        expect(&c, [6, 12, 8], hollow(40.0, 30.0, 18.0));
        shell(b, 2.0 * k, &[top, left, right, back, front, floor]).unwrap_err();
        // Every wall with a thickness of its own.
        let own = [(floor, 5.0 * k), (left, 1.0 * k), (back, 3.0 * k)];
        let c = shell_with(b, 2.0 * k, &own, &[top]).unwrap();
        expect(&c, [11, 24, 16], hollow(37.0, 25.0, 15.0));
        // Outwards.
        let grown = |x: f64, y: f64, z: f64| (x * y * z - 24000.0) * k3;
        let c = shell(b, -2.0 * k, &[top]).unwrap();
        expect(&c, [11, 24, 16], grown(44.0, 34.0, 22.0));
        let c = shell(b, -2.0 * k, &[]).unwrap();
        expect(&c, [12, 24, 16], grown(44.0, 34.0, 24.0));
        let c = shell(b, -2.0 * k, &[top, left]).unwrap();
        expect(&c, [10, 24, 16], grown(42.0, 34.0, 22.0));
        // One wall inwards and the others outwards.
        let c = shell_with(b, -2.0 * k, &[(floor, 3.0 * k)], &[top]).unwrap();
        expect(&c, [11, 24, 16], (44.0 * 34.0 * 20.0 - 40.0 * 30.0 * 17.0) * k3);
        // Too thick.
        shell(b, 10.0 * k, &[]).unwrap_err();
        shell(b, 16.0 * k, &[top]).unwrap_err();
        shell(b, 0.0, &[top]).unwrap_err();
    });
}

#[test]
fn round_bodies_become_shells() {
    everywhere(&rod(1.0, 2.0, 0.0, 10.0, 20.0), |b, k, t| {
        let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
        let (top, floor, side) = (at(1.0, 2.0, 20.0), at(1.0, 2.0, 0.0), at(11.0, 2.0, 9.0));
        let v = |r: f64, h: f64| PI * r * r * h * k * k * k;
        let c = shell(b, 2.0 * k, &[top]).unwrap();
        expect(&c, [5, 4, 0], v(10.0, 20.0) - v(8.0, 18.0));
        let c = shell(b, 2.0 * k, &[top, floor]).unwrap();
        expect(&c, [4, 4, 0], v(10.0, 20.0) - v(8.0, 20.0));
        let c = shell(b, 2.0 * k, &[]).unwrap();
        expect(&c, [6, 4, 0], v(10.0, 20.0) - v(8.0, 16.0));
        // With the side open only two discs are left, which are two lumps.
        let c = shell(b, 2.0 * k, &[side]).unwrap();
        expect(&c, [6, 4, 0], v(10.0, 4.0));
        let c = shell(b, 2.0 * k, &[side, top]).unwrap();
        expect(&c, [3, 2, 0], v(10.0, 2.0));
        let c = shell(b, -3.0 * k, &[top]).unwrap();
        expect(&c, [5, 4, 0], v(13.0, 23.0) - v(10.0, 20.0));
        shell(b, 10.0 * k, &[top]).unwrap_err();
    });
    everywhere(&cone(&Frame::WORLD, 6.0, 0.0, 8.0), |b, k, t| {
        let floor = face_at(b, t.point(Vec3::ZERO));
        // The inner cone is lower by t / sin of the half angle.
        let k3 = k * k * k;
        let c = shell(b, 0.6 * k, &[floor]).unwrap();
        let v = |h: f64| PI / 3.0 * (0.75 * h) * (0.75 * h) * h * k3;
        expect(&c, [3, 2, 0], v(8.0) - v(7.0));
        let c = shell(b, 0.6 * k, &[]).unwrap();
        expect(&c, [4, 2, 0], v(8.0) - v(6.4));
        let c = shell(b, -0.6 * k, &[floor]).unwrap();
        expect(&c, [3, 2, 0], v(9.0) - v(8.0));
    });
    everywhere(&sphere(&Frame::WORLD, 5.0), |b, k, _| {
        let v = 4.0 / 3.0 * PI * (125.0 - 64.0) * k * k * k;
        expect(&shell(b, 1.0 * k, &[]).unwrap(), [2, 0, 0], v);
        shell(b, 5.0 * k, &[]).unwrap_err();
    });
    everywhere(&torus(&Frame::WORLD, 10.0, 3.0), |b, k, _| {
        let v = 2.0 * PI * PI * 10.0 * (9.0 - 4.0) * k * k * k;
        expect(&shell(b, 1.0 * k, &[]).unwrap(), [2, 0, 0], v);
    });
}

#[test]
fn parts_become_shells() {
    everywhere(&bracket(), |b, k, t| {
        let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
        let k3 = k * k * k;
        let area = |d: f64| (30.0 - 2.0 * d) * (8.0 - 2.0 * d) + (8.0 - 2.0 * d) * 12.0;
        let top = at(3.0, 3.0, 10.0);
        let c = shell(b, 1.0 * k, &[top]).unwrap();
        expect(&c, [15, 36, 24], (area(0.0) * 10.0 - area(1.0) * 9.0) * k3);
        // Open at the end of one arm, and inside the corner.
        let c = shell(b, 1.0 * k, &[at(30.0, 3.0, 5.0)]).unwrap();
        let inner = area(1.0) + 6.0;
        expect(&c, [15, 36, 24], (area(0.0) * 10.0 - inner * 8.0) * k3);
        let c = shell(b, 1.0 * k, &[at(20.0, 8.0, 5.0)]).unwrap();
        sound(&c);
        let inner = 28.0 * 7.0 + 6.0 * 12.0 - 6.0;
        let v = crate::mass::volume(&c);
        assert!((v - (area(0.0) * 10.0 - inner * 8.0) * k3).abs() < 1e-7 * v, "{}", v / k3);
    });
    everywhere(&plate(), |b, k, t| {
        let at = |x, y, z| face_at(b, t.point(vec3(x, y, z)));
        let k3 = k * k * k;
        let v0 = 12000.0 - PI * 250.0 + PI * 96.0;
        // The hollow goes around the hole and up into the boss.
        let c = shell(b, 1.0 * k, &[]).unwrap();
        let v1 = 38.0 * 28.0 * 8.0 - PI * 36.0 * 8.0 + PI * 9.0 * 6.0;
        expect(&c, [18, 32, 16], (v0 - v1) * k3);
        let c = shell(b, 1.0 * k, &[at(1.0, 1.0, 0.0)]).unwrap();
        let v1 = 38.0 * 28.0 * 9.0 - PI * 36.0 * 9.0 + PI * 9.0 * 6.0;
        expect(&c, [18, 32, 16], (v0 - v1) * k3);
        let c = shell(b, 1.0 * k, &[at(28.0, 15.0, 16.0)]).unwrap();
        let v1 = 38.0 * 28.0 * 8.0 - PI * 36.0 * 8.0 + PI * 9.0 * 7.0;
        expect(&c, [17, 32, 16], (v0 - v1) * k3);
    });
}

#[test]
fn walls_thicker_than_a_round_get_sharp_corners() {
    let b = slab(&[(0.0, 0.0, 2.0), (30.0, 0.0, 3.0), (30.0, 20.0, 3.0), (0.0, 20.0, 0.0)], 12.0);
    everywhere(&b, |b, k, t| {
        let top = face_at(b, t.point(vec3(9.0, 9.0, 12.0)));
        let lost = |r: f64| (1.0 - PI / 4.0) * r * r;
        let outer = 600.0 - lost(2.0) - 2.0 * lost(3.0);
        for (d, n) in [(1.0, [17, 42, 28]), (2.5, [16, 39, 26]), (4.0, [14, 33, 22])] {
            let left = |r: f64| lost((r - d).max(0.0));
            let a = (30.0 - 2.0 * d) * (20.0 - 2.0 * d) - left(2.0) - 2.0 * left(3.0);
            let c = shell(b, d * k, &[top]).unwrap();
            expect(&c, n, (outer * 12.0 - a * (12.0 - d)) * k * k * k);
        }
    });
    everywhere(&pebble([20.0, 16.0, 12.0], 2.0), |b, k, _| {
        let c = shell(b, 3.0 * k, &[]).unwrap();
        let v = 16.0 * 12.0 * 8.0
            + 4.0 * (16.0 * 12.0 + 12.0 * 8.0 + 8.0 * 16.0)
            + PI * 4.0 * 36.0
            + 32.0 / 3.0 * PI;
        expect(&c, [32, 60, 32], (v - 14.0 * 10.0 * 6.0) * k * k * k);
    });
}

/// A flat on a disc that moves in past a hole leaves the hole behind.
#[test]
fn a_flat_does_not_pass_a_hole() {
    let disc = |x: f64| {
        let round = subtract(&rod(0.0, 0.0, 0.0, 20.0, 10.0), &rod(10.0, 0.0, -1.0, 2.0, 12.0));
        subtract(&round.unwrap(), &boxed([x, -25.0, -1.0], [30.0, 50.0, 12.0])).unwrap()
    };
    everywhere(&disc(18.0), |b, k, t| {
        let flat = face_at(b, t.point(vec3(18.0, 0.0, 5.0)));
        let near = offset_faces(b, &[(flat, -5.0 * k)]).unwrap();
        expect(&near, counts(b), crate::mass::volume(&disc(13.0)) * k.powi(3));
        for d in [6.5, 9.0, 12.0] {
            offset_faces(b, &[(flat, -d * k)]).expect_err("the hole has no place");
        }
    });
}

/// A cavity stays where it is, so the part around it has to stay as well.
#[test]
fn a_cavity_does_not_stay_behind() {
    let b = subtract(&bracket(), &sphere(&Frame::WORLD.at(vec3(24.0, 4.0, 5.0)), 2.0)).unwrap();
    everywhere(&b, |b, k, t| {
        let end = face_at(b, t.point(vec3(30.0, 4.0, 5.0)));
        for d in [5.0, 7.0, 10.0, 16.0, 21.0, 24.0] {
            offset_faces(b, &[(end, -d * k)]).expect_err("the cavity has no place");
        }
    });
}

/// The roof of a pocket cannot get thinner than nothing.
#[test]
fn a_roof_does_not_sink_through_its_pocket() {
    let b = subtract(
        &boxed([0.0; 3], [40.0, 30.0, 20.0]),
        &boxed([10.0, -1.0, 14.0], [20.0, 16.0, 4.0]),
    );
    everywhere(&b.unwrap(), |b, k, t| {
        let top = face_at(b, t.point(vec3(5.0, 5.0, 20.0)));
        let low = offset_faces(b, &[(top, -1.5 * k)]).unwrap();
        expect(&low, counts(b), (40.0 * 30.0 * 18.5 - 20.0 * 15.0 * 4.0) * k.powi(3));
        offset_faces(b, &[(top, -3.0 * k)]).expect_err("the pocket would be open");
    });
}

/// Both walls of a slot vanish when they meet, also when a pocket in one of
/// them closed before.
#[test]
fn a_slot_with_a_pocket_in_its_wall_closes() {
    let b = subtract_all(
        &boxed([0.0; 3], [40.0, 30.0, 20.0]),
        &[boxed([20.0, -1.0, -1.0], [6.0, 16.0, 22.0]), boxed([12.0, 4.0, 8.0], [9.0, 3.0, 20.0])],
    );
    everywhere(&b.unwrap(), |b, k, _| {
        let full = |d: f64| (40.0 + 2.0 * d) * (30.0 + 2.0 * d) * (20.0 + 2.0 * d) * k.powi(3);
        let slot = 2.0 * 15.0 * 24.0;
        expect(&offset_body(b, 2.0 * k).unwrap(), [10, 24, 16], full(2.0) - slot * k.powi(3));
        expect(&offset_body(b, 4.0 * k).unwrap(), [6, 12, 8], full(4.0));
    });
}

/// A trough in the bottom of a block touches one side in a point, where the
/// opening of a shell around the block has no width.
#[test]
fn a_shell_can_have_a_pinched_opening() {
    let trough = cone(&Frame::from_z(vec3(10.0, 4.0, 0.0), Vec3::X), 4.0, 3.0, 15.0);
    let b = subtract(&boxed([0.0; 3], [40.0, 20.0, 15.0]), &trough).unwrap();
    // Half of a cone from one radius to another.
    let half = |a: f64, b: f64, h: f64| PI / 6.0 * h * (a * a + a * b + b * b);
    everywhere(&b, |b, k, t| {
        let bottom = face_at(b, t.point(vec3(2.0, 2.0, 0.0)));
        let s = shell(b, -k, &[bottom]).unwrap();
        // The trough gets thinner by 1 all around, and shorter at both ends.
        let r = |x: f64| 4.0 - (x - 10.0) / 15.0 - (1.0 + 1.0 / 225.0f64).sqrt();
        let outer = 42.0 * 22.0 * 16.0 - half(r(11.0), r(24.0), 13.0);
        let inner = 40.0 * 20.0 * 15.0 - half(4.0, 3.0, 15.0);
        expect(&s, [17, 37, 24], (outer - inner) * k.powi(3));
    });
}

/// The corner of a block passes the rim of the disc it stands on, on the way in
/// and on the way out. A little later the block is off the disc altogether. It
/// does not come back from there, because the way back starts in the middle of
/// an edge, where no corner is.
#[test]
fn a_corner_passes_a_rim_and_comes_back() {
    let part = |y: f64| {
        let post = boxed([-5.0, -14.0, 1.0], [5.6, 14.0 + y, 12.0]);
        union(&cone(&Frame::WORLD, 16.0, 8.5, 9.0), &post).unwrap()
    };
    everywhere(&part(-5.6), |b, k, t| {
        let volume = |y: f64| crate::mass::volume(&part(y)) * k.powi(3);
        let end = face_at(b, t.point(vec3(-2.0, -5.6, 11.0)));
        for d in [2.885, 2.95, 3.9] {
            let c = offset_faces(b, &[(end, -d * k)]).unwrap();
            expect(&c, counts(&part(-5.6 - d)), volume(-5.6 - d));
            match offset_faces(&c, &[(end, d * k)]) {
                Ok(back) => expect(&back, counts(b), volume(-5.6)),
                Err(e) => assert!(d > 2.9, "{d}: {e:?}"),
            }
        }
    });
}

/// The bottom of a cone rises past the end of a groove that breaks out through
/// the side. The sharp edge between the groove and the side dips below the new
/// bottom in its middle, where no corner is.
#[test]
fn an_edge_does_not_stick_out_through_a_face() {
    let part = |z: f64| {
        let body = cone(&Frame::WORLD.at(vec3(0.0, 0.0, z)), 13.65 + 0.09 * z, 15.0, 15.0 - z);
        subtract(&body, &cylinder(&Frame::from_z(vec3(-1.34, 11.7, 0.83), Vec3::X), 2.776, 14.0))
            .unwrap()
    };
    everywhere(&part(0.0), |b, k, t| {
        let bottom = face_at(b, t.point(Vec3::ZERO));
        for z in [1.0, 2.0, 2.5, 3.155, 3.5] {
            if let Ok(c) = offset_faces(b, &[(bottom, -z * k)]) {
                expect(&c, counts(&part(z)), crate::mass::volume(&part(z)) * k.powi(3));
            } else {
                assert!(z > 2.5, "nothing happens before {z}");
            }
        }
    });
}

/// Two blocks that touch in a corner share nothing else, so an edit of one
/// leaves the other alone.
#[test]
fn a_block_moves_away_from_the_one_it_touches() {
    let b = union(&boxed([0.0; 3], [10.0; 3]), &boxed([10.0; 3], [6.0; 3])).unwrap();
    everywhere(&b, |b, k, t| {
        let far = face_at(b, t.point(vec3(16.0, 12.0, 12.0)));
        let near = face_at(b, t.point(vec3(10.0, 5.0, 5.0)));
        let longer = offset_faces(b, &[(far, 2.0 * k)]).unwrap();
        expect(&longer, counts(b), (1000.0 + 8.0 * 36.0) * k.powi(3));
        let shorter = offset_faces(b, &[(near, -2.0 * k)]).unwrap();
        expect(&shorter, [12, 24, 16], (800.0 + 216.0) * k.powi(3));
    });
}

/// A disc shrinks until its rim meets the outline of a hump on its top.
#[test]
fn a_rim_does_not_cross_a_hump() {
    let part = |r: f64, y: f64| {
        let hump = cylinder(&Frame::from_z(vec3(-11.96, y, 14.6), Vec3::X), 4.9, 17.0);
        union(&cylinder(&Frame::WORLD, r, 19.0), &hump).unwrap()
    };
    for y in [-2.531, -2.0, 0.0, 1.3] {
        everywhere(&part(15.0, y), |b, k, t| {
            let side = face_at(b, t.point(vec3(0.0, 15.0, 9.0)));
            let c = offset_faces(b, &[(side, -0.7 * k)]).unwrap();
            expect(&c, counts(b), crate::mass::volume(&part(14.3, y)) * k.powi(3));
            for d in [3.2, 4.0, 5.886, 7.0] {
                assert_eq!(
                    offset_faces(b, &[(side, -d * k)]).err(),
                    Some(DirectError::Torn(FaceId(2)))
                );
            }
        });
    }
}

/// A bore across a rod gets wider until it breaks out through the side. Its two
/// rims join there, which is not followed, and the bore must not go away.
#[test]
fn a_bore_does_not_close_when_its_rims_join() {
    let part = |r: f64, q: f64| {
        let bore = cylinder(&Frame::from_z(vec3(9.0, -30.0, 7.0), Vec3::Y), q, 60.0);
        subtract(&cylinder(&Frame::WORLD, r, 40.0), &bore).unwrap()
    };
    everywhere(&part(15.0, 4.0), |b, k, t| {
        let (rod, bore) =
            (face_at(b, t.point(vec3(-15.0, 0.0, 9.0))), face_at(b, t.point(vec3(9.0, 0.0, 11.0))));
        let c = offset_faces(b, &[(rod, -0.7 * k), (bore, -0.7 * k)]).unwrap();
        expect(&c, counts(b), crate::mass::volume(&part(14.3, 4.7)) * k.powi(3));
        for d in [1.1, 1.8, 2.5, 6.0] {
            for list in [&[(rod, -d * k), (bore, -d * k)][..], &[(bore, -2.0 * d * k)]] {
                assert!(offset_faces(b, list).is_err(), "{list:?}");
            }
        }
    });
}

/// A flat wall between two round ones. While all walls of the block move in, it
/// gets shorter, is gone for a while, and would be there again at the end. A
/// face that is gone does not come back, so the way in one go and the way in
/// steps lead to one body.
#[test]
fn a_wall_that_is_gone_does_not_come_back() {
    // The round walls: radius, and the height of the axis over the flat one.
    let ((r, y), (q, z), far) = ((66.528, 53.305), (89.035, 74.247), 57.878);
    let root = |x: f64| x.sqrt();
    // What the round walls take away from the flat one after a move by `d`.
    let taken =
        |d: f64| root(r * r - y * y - 2.0 * d * (r - y)) + root(q * q - z * z + 2.0 * d * (q + z));
    let long = taken(far) + 0.02;
    assert!(taken(54.87) > long && taken(50.0) < long);
    let left = -root(r * r - y * y);
    let right = long - taken(0.0) + root(q * q - z * z);
    let wall = |x: [f64; 2], y: f64| boxed([x[0], y, 0.0], [x[1] - x[0], 300.0 - y, 10.0]);
    let solid = union(&wall([-300.0, left], y - r), &wall([left - 100.0, right], 0.0)).unwrap();
    let solid = union(&solid, &rod(left, y, 0.0, r, 10.0)).unwrap();
    let b = subtract(&solid, &rod(right, z, -1.0, q, 12.0)).unwrap();
    everywhere(&b, |b, k, t| {
        let up = t.dir(Vec3::Z);
        let inwards = |b: &Body, d: f64| {
            let side = |f: &Face| f.surface.is_plane() == (f.surface.frame().z.dot(up).abs() < 0.5);
            let list: Vec<_> = b.faces().filter(|f| side(f.1)).map(|f| (f.0, -d * k)).collect();
            offset_faces(b, &list).unwrap()
        };
        assert_eq!(inwards(b, 50.0).face_count(), 9);
        let once = inwards(b, far);
        for stop in [20.0, 50.0, 52.0, 54.87, 57.85] {
            let twice = inwards(&inwards(b, stop), far - stop);
            expect(&once, counts(&twice), crate::mass::volume(&twice));
        }
        assert_eq!(once.face_count(), 8);
    });
}

/// A disc between two flat sides, cut off by a round wall. It grows until its
/// rim just comes through the far side of that wall, on a short piece.
#[test]
fn a_rim_does_not_come_through_a_wall_by_a_hair() {
    // Half the width of the round wall at both rims, and the axis of the disc.
    let (half, y) = (8.0, 1.0);
    for i in 0..12 {
        let x = -1.0 - 0.25 * i as f64;
        let part = |r: f64| {
            let pipe = Frame::from_z(vec3(x, 0.0, 2.0), Vec3::X);
            let round = cylinder(&pipe, (half * half + 4.0f64).sqrt(), 30.0);
            intersect(&rod(0.0, y, 0.0, r, 4.0), &round).unwrap()
        };
        let b = part(half + y - 0.5);
        let side = face_at(&b, vec3(half + y - 0.5, y, 2.0));
        let c = offset_faces(&b, &[(side, 0.499)]).unwrap();
        expect(&c, counts(&b), crate::mass::volume(&part(half + y - 0.001)));
        for d in [0.501, 0.503, 0.506] {
            let c = offset_faces(&b, &[(side, d)]).map(|_| ());
            assert!(matches!(c, Err(DirectError::Collision(..))), "{x} {d}: {c:?}");
        }
    }
}

#[test]
fn free_form_faces_are_refused_or_followed() {
    use crate::convert::to_nurbs_where;
    let b = boxed([0.0; 3], [10.0; 3]);
    let first = b.faces().next().unwrap().0;
    let one = to_nurbs_where(&b, |f| f == first).unwrap();
    let is_free = |s: &Surface| matches!(s, Surface::Nurbs(_));
    let free = one.faces().find(|f| is_free(&f.1.surface)).unwrap().0;
    let refused = Err(DirectError::FreeForm(free));
    assert_eq!(offset_faces(&one, &[(free, 1.0)]).map(|_| ()), refused);
    assert_eq!(offset_body(&one, -1.0).map(|_| ()), refused);
    assert_eq!(shell(&one, 1.0, &[]).map(|_| ()), refused);
    // Whatever comes back when its neighbours move has the right size.
    for (f, _) in one.faces().filter(|f| f.0 != free) {
        for d in [-1.0, 1.0] {
            if let Ok(b) = offset_faces(&one, &[(f, d)]) {
                expect(&b, [6, 12, 8], 1000.0 + 100.0 * d);
            }
        }
    }
}

#[test]
fn parts_shrink_to_nothing() {
    let gone = |b: &Body, d: f64| assert_eq!(offset_body(b, d).unwrap_err(), DirectError::Vanishes);
    let can = rod(0.0, 0.0, 0.0, 5.0, 4.0);
    let top = face_at(&can, vec3(0.0, 0.0, 4.0));
    let crate_ = boxed([0.0; 3], [9.0, 8.0, 4.0]);
    let lid = face_at(&crate_, vec3(1.0, 1.0, 4.0));
    for d in [-4.0, -5.0] {
        assert_eq!(offset_faces(&can, &[(top, d)]).unwrap_err(), DirectError::Vanishes);
        assert_eq!(offset_faces(&crate_, &[(lid, d)]).unwrap_err(), DirectError::Vanishes);
        gone(&can, 0.5 * d);
        gone(&crate_, 0.5 * d);
    }
    let ball = |x: f64| sphere(&Frame::WORLD.at(vec3(x, 0.0, 0.0)), 5.0);
    let lens = intersect(&ball(0.0), &ball(6.0)).unwrap();
    for d in [-2.0, -2.5, -4.9, -6.0] {
        gone(&lens, d);
    }
    gone(&cone(&Frame::WORLD, 5.0, 0.0, 6.0), -3.0);
}

#[test]
fn a_pocket_does_not_move_into_another() {
    // The small pocket would hang in the empty space of the large one and touch
    // nothing. Only its rim, a hole within a hole, says that this is wrong.
    let b = subtract_all(
        &boxed([0.0; 3], [40.0, 20.0, 12.0]),
        &[rod(12.0, 10.0, 2.0, 8.0, 20.0), rod(30.0, 10.0, 9.0, 2.0, 20.0)],
    )
    .unwrap();
    let small = [face_at(&b, vec3(32.0, 10.0, 10.0)), face_at(&b, vec3(30.0, 10.0, 9.0))];
    let to = |x: f64| move_faces(&b, &small, &Transform::translate(vec3(x, 0.0, 0.0)));
    expect(&to(-7.0).unwrap(), counts(&b), 9600.0 - 640.0 * PI - 12.0 * PI);
    assert!(to(-10.0).is_err(), "the rims cross");
    assert!(to(-18.0).is_err(), "one rim is in the other");
}

#[test]
fn rings_out_of_centre_have_a_narrow_side() {
    let plane = Surface::Plane(Frame::WORLD);
    let ring = |x: f64, r: f64| {
        EdgeGeom::new(Curve::circle(Frame::WORLD.at(vec3(x, 0.0, 0.0)), r), 0.0, 2.0 * PI)
    };
    let gap = |x: f64, r: f64| {
        verify::band(&plane, true, (&ring(0.0, 10.0), true), (&ring(x, r), false)).unwrap()
    };
    assert!((gap(0.0, 3.0) - 7.0).abs() < 1e-12);
    assert!((gap(5.0, 3.0) - 2.0).abs() < 1e-12);
    assert!((gap(8.0, 3.0) + 1.0).abs() < 1e-12);
    // The washer breaks open at the side, long before the hole is as large as it.
    let hole = rod(5.0, 0.0, -1.0, 3.0, 6.0);
    let b = subtract(&rod(0.0, 0.0, 0.0, 10.0, 4.0), &hole).unwrap();
    let wall = face_at(&b, vec3(8.0, 0.0, 1.0));
    expect(&offset_faces(&b, &[(wall, -1.9)]).unwrap(), [4, 4, 0], 4.0 * PI * (100.0 - 4.9 * 4.9));
    assert!(offset_faces(&b, &[(wall, -2.1)]).is_err());
}

#[test]
fn a_round_wall_closes_to_a_point_on_the_way() {
    // The top closes at an angle of atan(3 / 10), and the end is at more.
    everywhere(&rod(0.0, 0.0, 0.0, 3.0, 10.0), |b, k, t| {
        let wall = face_at(b, t.point(vec3(3.0, 0.0, 5.0)));
        let up = t.dir(Vec3::Z);
        let base = Frame::from_z(t.point(Vec3::ZERO), up);
        for h in [9.0, 4.0] {
            let c = draft(b, &[wall], &base, up, crate::math::atan2(3.0, h)).unwrap();
            expect(&c, [2, 1, 0], 3.0 * PI * h * k * k * k);
        }
    });
}

/// A bar with `n` teeth of different widths, 2.5 apart.
fn comb(n: usize) -> Body {
    let mut p = vec![vec2(2.5 * n as f64, 0.0), vec2(2.5 * n as f64, 5.0)];
    for i in (0..n).rev() {
        let (x, w) = (2.5 * i as f64 + 0.25, 1.0 + 0.5 * (i * 7 % n) as f64 / n as f64);
        p.extend([vec2(x + w, 5.0), vec2(x + w, 8.0), vec2(x, 8.0), vec2(x, 5.0)]);
    }
    p.extend([vec2(0.0, 5.0), vec2(0.0, 0.0)]);
    prism(&Frame::WORLD, &p, 6.0)
}

#[test]
fn teeth_vanish_one_by_one() {
    // The lids have so many sides that an event does not look at all of them.
    for n in [3, 4, 12, 40] {
        let b = comb(n);
        let bar = |d: f64| (2.5 * n as f64 - 2.0 * d) * (5.0 - 2.0 * d) * (6.0 - 2.0 * d);
        expect(&offset_body(&b, -0.9).unwrap(), [6, 12, 8], bar(0.9));
        // Half of them are left.
        let width = |i: usize| 1.0 + 0.5 * (i * 7 % n) as f64 / n as f64;
        let left: Vec<f64> = (0..n).map(|i| width(i) - 1.25).filter(|&w| w > 0.0).collect();
        let v = bar(0.625) + left.iter().sum::<f64>() * 3.0 * (6.0 - 1.25);
        let k = left.len();
        expect(&offset_body(&b, -0.625).unwrap(), [6 + 4 * k, 12 + 12 * k, 8 + 8 * k], v);
    }
}
