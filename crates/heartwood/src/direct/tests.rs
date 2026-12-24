//! Edits on simple parts, with volumes and counts known from formulas.

use super::*;
use crate::audit::audit_body;
use crate::boolean::{subtract, union};
use crate::math::vec::{vec2, vec3};
use crate::math::{Frame, Vec3, sin_cos};
use crate::primitives::*;
use crate::topo::check;
use std::f64::consts::PI;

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
    Transform::translate(vec3(31.7, -12.9, 4.3))
        .after(&Transform::rotate(Vec3::ZERO, vec3(0.3, -0.7, 0.55).unit(), 1.234))
}

/// Runs a test on a body as it is, turned, scaled and mirrored. Lengths given
/// to the edit have to be multiplied by the number passed along.
fn everywhere(b: &Body, f: impl Fn(&Body, f64, &Transform)) {
    let big = Transform::scale(vec3(1.0, 2.0, 3.0), 25.0);
    let small = Transform::scale(Vec3::ZERO, 0.04);
    let mirror = Transform::mirror(vec3(0.4, 0.1, 0.0), vec3(1.0, 2.0, -0.5).unit());
    f(b, 1.0, &Transform::IDENTITY);
    for (t, k) in [
        (askew(), 1.0),
        (askew().after(&big), 25.0),
        (small.after(&askew()), 0.04),
        (mirror, 1.0),
    ] {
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
        .find(|(id, f)| {
            f.surface.dist(p).abs() < 1e-6 && b.chart(*id).locate(p, 1e-6) != crate::topo::Loc::Out
        })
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
    // The roof may not cut through the floor.
    let f = Frame::from_z(vec3(5.0, 5.0, 3.0), vec3(1.0, 0.0, 1.0));
    replace_surfaces(&b, &[(top, Surface::Plane(f))]).unwrap_err();
}
