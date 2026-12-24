//! Edits on simple parts, with volumes and counts known from formulas.

use super::*;
use crate::audit::audit_body;
use crate::boolean::{subtract, union};
use crate::math::vec::{vec2, vec3};
use crate::primitives::*;
use crate::topo::check;
use crate::topo::Loc;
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
            f.surface.dist(p).abs() < 1e-6 && b.chart(*id).locate(p, 1e-6) != Loc::Out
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
