//! What a review of the direct edits found. Each test asks for the right answer,
//! and failed when it was written. The one that is ignored waits for a repair
//! in another part of the kernel. The report is in `docs/research/review-direct.md`.
//!
//! The volumes come from formulas. Where a refusal would do as well, the test
//! says so.

use heartwood::audit::{Rng, audit_body};
use heartwood::blend::{Chamfer, chamfer, fillet};
use heartwood::boolean::{intersect, subtract, union};
use heartwood::direct::*;
use heartwood::geom::Surface;
use heartwood::mass::volume;
use heartwood::math::poly::{Params, turning_points_of, zeros};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Point, Transform, Vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, closest_point, contains};
use heartwood::sweep::{Profile, revolve};
use heartwood::topo::{Body, Edge, Face, FaceId, Loc, check};
use std::f64::consts::PI;

const BALL: f64 = 4.0 / 3.0 * PI * 1000.0;

fn boxed(p: [f64; 3], s: [f64; 3]) -> Body {
    block_between(vec3(p[0], p[1], p[2]), vec3(p[0] + s[0], p[1] + s[1], p[2] + s[2]))
}

fn rod(x: f64, y: f64, z: f64, r: f64, h: f64) -> Body {
    cylinder(&Frame::WORLD.at(vec3(x, y, z)), r, h)
}

fn ball(x: f64, y: f64, z: f64, r: f64) -> Body {
    sphere(&Frame::WORLD.at(vec3(x, y, z)), r)
}

fn face_at(b: &Body, x: f64, y: f64, z: f64) -> FaceId {
    let p = vec3(x, y, z);
    b.faces()
        .find(|(id, f)| f.surface.dist(p).abs() < 1e-6 && b.chart(*id).locate(p, 1e-6) != Loc::Out)
        .expect("a face at the point")
        .0
}

fn flat(b: &Body) -> FaceId {
    b.faces().find(|f| f.1.surface.is_plane()).expect("a flat face").0
}

fn wall(b: &Body) -> FaceId {
    let round = |s: &Surface| matches!(s, Surface::Cylinder { .. } | Surface::Cone { .. });
    b.faces().find(|f| round(&f.1.surface)).expect("a round wall").0
}

/// The result has to be sound and to have this volume.
#[track_caller]
fn right(r: Result<Body, DirectError>, want: f64) {
    let b = r.unwrap_or_else(|e| panic!("refused: {e}"));
    let v = volume(&b);
    assert!((v - want).abs() < 1e-6 * want.abs(), "volume {v}, expected {want}");
    check(&b, 1e-6).unwrap();
    audit_body(&b).unwrap();
}

/// The same, or an error.
#[track_caller]
fn right_or_refused(r: Result<Body, DirectError>, want: f64) {
    if r.is_ok() {
        right(r, want);
    }
}

// Wrong solids without an error.

fn ring(at: [f64; 3], axis: Vec3, major: f64, minor: f64) -> Body {
    torus(&Frame::from_z(vec3(at[0], at[1], at[2]), axis), major, minor)
}

/// The face of a body that lies on the only face of another one of this kind.
fn face_on(b: &Body, on: impl Fn(&Surface) -> bool) -> Option<FaceId> {
    b.faces().find(|f| on(&f.1.surface)).map(|f| f.0)
}

fn is_ball(s: &Surface) -> bool {
    matches!(s, Surface::Sphere { .. })
}

// The edge between a ring and another surface can split in two while the surface
// moves. Each half then runs once around the ring or its tube and bounds nothing.

#[test]
fn a_ball_shrinks_past_a_ring_groove() {
    let groove = ring([-5.0, 7.5, -1.5], Vec3::Y, 2.5, 2.0);
    let part = |r: f64| subtract(&ball(0.0, 0.0, 0.0, r), &groove).unwrap();
    let b = part(10.0);
    right_or_refused(
        offset_faces(&b, &[(face_on(&b, is_ball).unwrap(), -0.5)]),
        volume(&part(9.5)),
    );
}

#[test]
fn a_ball_grows_into_a_ring() {
    let handle = ring([-8.5, 6.5, 1.0], Vec3::X, 3.5, 3.0);
    let part = |r: f64| union(&ball(0.0, 0.0, 0.0, r), &handle).unwrap();
    let b = part(10.0);
    right_or_refused(
        offset_faces(&b, &[(face_on(&b, is_ball).unwrap(), 0.5)]),
        volume(&part(10.5)),
    );
}

#[test]
fn a_flat_side_moves_along_a_ring() {
    let whole = ring([-7.0, 0.5, 5.5], Vec3::Z, 4.5, 2.0);
    let part = |x: f64| {
        let room = block_between(vec3(x, -10.0, -10.0), vec3(10.0, 10.0, 10.0));
        intersect(&room, &whole).unwrap()
    };
    let b = part(-10.0);
    let side = face_on(&b, |s| s.is_plane() && s.dist(vec3(-10.0, 0.0, 0.0)).abs() < 1e-9);
    right_or_refused(offset_faces(&b, &[(side.unwrap(), -1.0)]), volume(&part(-9.0)));
}

#[test]
fn the_top_of_a_rounded_rod_with_a_flat_goes() {
    let b = rod(0.0, 0.0, -8.0, 10.0, 16.0);
    let rim = b.edges().find(|e| (e.1.geom.mid().z - 8.0).abs() < 1e-9).unwrap().0;
    let b = fillet(&b, &[(rim, 2.75)]).unwrap();
    let b = subtract(&b, &boxed([5.5, -20.0, -20.0], [20.0, 40.0, 40.0])).unwrap();
    let top = face_on(&b, |s| s.is_plane() && s.dist(vec3(0.0, 0.0, 8.0)).abs() < 1e-9);
    if let Ok(c) = delete_faces(&b, &[top.unwrap()]) {
        check(&c, 1e-6).unwrap();
        audit_body(&c).unwrap();
    }
}

// A side that moves right past a hole or a boss, and stops where it touches it. The one
// point where they touch is in the face, and all others are not.

#[test]
fn a_side_stops_at_the_far_side_of_a_hole() {
    // The side starts clear of the hole, and ends on the line of its wall.
    let hole = |z: Vec3| cylinder(&Frame::from_z(vec3(-9.0, 0.0, 0.0) - z * 20.0, z), 0.5, 40.0);
    for z in [Vec3::Y, Vec3::Z] {
        let b = subtract(&boxed([-10.0; 3], [20.0; 3]), &hole(z)).unwrap();
        let side = face_at(&b, -10.0, 7.0, 3.0);
        for (d, want) in [(-1.5, 18.5 * 400.0), (-2.0, 18.0 * 400.0)] {
            right_or_refused(offset_faces(&b, &[(side, d)]), want);
        }
        let b = union(&boxed([-10.0; 3], [20.0; 3]), &hole(z)).unwrap();
        let side = face_at(&b, -10.0, 7.0, 3.0);
        for d in [-1.5, -2.0] {
            // Whatever is left of the boss is beside the block, so there is no answer.
            assert!(offset_faces(&b, &[(side, d)]).is_err(), "{d}");
        }
    }
}

#[test]
fn the_end_of_a_rod_stops_at_the_far_side_of_a_hole() {
    let hole = cylinder(&Frame::from_z(vec3(-20.0, 0.0, 7.0), Vec3::X), 0.5, 40.0);
    let b = subtract(&rod(0.0, 0.0, -8.0, 10.0, 16.0), &hole).unwrap();
    let end = face_at(&b, 0.0, 0.0, 8.0);
    for (d, h) in [(-1.5, 14.5), (-2.0, 14.0)] {
        right_or_refused(offset_faces(&b, &[(end, d)]), PI * 100.0 * h);
    }
}

#[test]
fn a_side_stops_at_the_far_side_of_a_ring() {
    let block = |x: f64| block_between(vec3(x, -10.0, -10.0), vec3(10.0, 10.0, 10.0));
    let groove = ring([-9.5, -8.0, -6.0], Vec3::X, 2.0, 0.5);
    let b = subtract(&block(-10.0), &groove).unwrap();
    let side = face_at(&b, -10.0, 7.0, 3.0);
    right_or_refused(offset_faces(&b, &[(side, -1.0)]), 7600.0);
    for (y, z, major) in [(8.0, 4.0, 2.0), (-9.5, -1.0, 1.5)] {
        let b = union(&block(-10.0), &ring([-9.5, y, z], Vec3::X, major, 0.5)).unwrap();
        let side = face_at(&b, -10.0, 3.0, -7.0);
        assert!(offset_faces(&b, &[(side, -1.0)]).is_err());
    }
}

/// The two loops of a handle meet and become one while the rod moves. Neither of them can
/// shrink away, since each goes once around the tube.
#[test]
fn a_handle_does_not_disappear() {
    let part = |r: f64, how: usize, at: [f64; 3], axis: Vec3, major: f64, minor: f64| {
        let (a, b) = (rod(0.0, 0.0, -8.0, r, 16.0), ring(at, axis, major, minor));
        [union, subtract, intersect][how](&a, &b).unwrap()
    };
    for (how, d, at, axis, major, minor) in [
        (0, -0.5, [6.0, -9.0, -1.0], Vec3::X, 4.5, 2.5),
        (0, -0.5, [-3.0, -9.0, 2.5], Vec3::Y, 3.5, 1.0),
        (1, 1.0, [4.5, 6.0, 4.5], Vec3::Z, 3.0, 0.5),
        (2, 1.0, [-9.5, 2.5, 5.5], Vec3::X, 2.0, 1.0),
        (2, -1.0, [0.0, -10.0, -5.0], Vec3::Y, 2.0, 1.0),
    ] {
        let b = part(10.0, how, at, axis, major, minor);
        let want = volume(&part(10.0 + d, how, at, axis, major, minor));
        right_or_refused(offset_faces(&b, &[(wall(&b), d)]), want);
    }
}

/// A block, rod or ball with a ring added, cut away or kept. One face of it moves, and
/// the result is compared with the same part built from the moved shape.
#[test]
fn parts_with_rings_change_as_if_built_that_way() {
    let (mut made, mut wrong) = (0, Vec::new());
    for seed in 0..1500u64 {
        let mut r = Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x7015);
        let mut below = |n: u64| (r.next_u64() % n) as f64;
        let kind = below(3) as usize;
        let shape = |d: f64| match kind {
            0 => block_between(vec3(-10.0 - d, -10.0, -10.0), vec3(10.0, 10.0, 10.0)),
            1 => rod(0.0, 0.0, -8.0, 10.0 + d, 16.0),
            _ => ball(0.0, 0.0, 0.0, 10.0 + d),
        };
        let mut at = [0.0; 3];
        for x in &mut at {
            *x = 0.5 * below(41) - 10.0;
        }
        let axis = [Vec3::X, Vec3::Y, Vec3::Z][below(3) as usize];
        let minor = 0.5 + 0.5 * below(6);
        let other = ring(at, axis, minor + 0.5 + 0.5 * below(6), minor);
        let how = below(3) as usize;
        let d = [-1.0, -0.5, 0.5, 1.0][below(4) as usize];
        let build = |d: f64| match how {
            0 => union(&shape(d), &other),
            1 => subtract(&shape(d), &other),
            _ => intersect(&shape(d), &other),
        };
        let (Ok(a), Ok(want)) = (build(0.0), build(d)) else { continue };
        let moves = |s: &Surface| match s {
            Surface::Plane(_) => kind == 0 && s.dist(vec3(-10.0, 3.0, 4.0)).abs() < 1e-9,
            Surface::Cylinder { .. } => kind == 1,
            Surface::Sphere { .. } => kind == 2,
            _ => false,
        };
        let Some(f) = face_on(&a, moves) else { continue };
        if a.faces().filter(|f| moves(&f.1.surface)).count() != 1 {
            continue;
        }
        let Ok(b) = offset_faces(&a, &[(f, d)]) else { continue };
        if want.face_count() > a.face_count() {
            // The moved shape meets the ring in a new place, with a face that the part did
            // not have. An edit moves the faces that are there, and leaves that place alone.
            check(&b, 1e-6).unwrap();
            audit_body(&b).unwrap();
            continue;
        }
        made += 1;
        let (v, w) = (volume(&b), volume(&want));
        if (v - w).abs() > 1e-6 * (1.0 + w) {
            wrong.push(format!("seed {seed}: kind {kind}, how {how}, by {d}: {v}, built {w}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {made} are wrong:\n{}", wrong.len(), wrong.join("\n"));
    assert!(made > 200, "only {made} edits were made");
}

/// Two rings side by side have one lump in common, with a neck in the middle. When the neck
/// pinches off there are two lumps, and none of them may be left out.
#[test]
fn a_neck_that_pinches_off_does_not_take_half_along() {
    let other = torus(&Frame::WORLD.at(vec3(0.0, 2.8, -0.8)), 2.8, 0.8);
    let part = |minor: f64| {
        intersect(&torus(&Frame::WORLD.at(vec3(3.0, 0.0, -1.0)), 3.0, minor), &other).unwrap()
    };
    // The first one touches in the middle of the neck, and the second does not.
    for (minor, by) in [(1.0, &[-0.05, -0.1, -0.15, -0.2, -0.3][..]), (0.95, &[-0.05, -0.1])] {
        let b = part(minor);
        let thick = |f: &(FaceId, &Face)| matches!(f.1.surface, Surface::Torus { minor: m, .. } if m == minor);
        for &d in by {
            let faces: Vec<_> = b.faces().filter(thick).map(|f| (f.0, d)).collect();
            right_or_refused(offset_faces(&b, &faces), volume(&part(minor + d)));
        }
    }
}

/// The wall of a hole touches the wall of its rod along the way, and both edges of the hole
/// run between the same two corners there.
#[test]
fn a_hole_that_touches_the_wall_does_not_disappear() {
    let part = |by: Vec3| {
        let a = cylinder(&Frame::from_z(vec3(-7.0, 0.0, -3.0), Vec3::X), 3.0, 14.0);
        let hole = Frame::from_z(vec3(0.0, -7.0, -2.0) + by, Vec3::Y);
        subtract(&a, &cylinder(&hole, 2.0, 14.0)).unwrap()
    };
    let b = part(Vec3::ZERO);
    let wall = |f: &(FaceId, &Face)| matches!(f.1.surface, Surface::Cylinder { r, .. } if (r - 2.0).abs() < 1e-9);
    let faces: Vec<FaceId> = b.faces().filter(wall).map(|f| f.0).collect();
    for by in [vec3(0.1, 0.0, 0.0001), vec3(0.5, 0.0, 0.01), vec3(1.0, 0.0, 0.01)] {
        let c = move_faces(&b, &faces, &Transform::translate(by));
        right_or_refused(c, volume(&part(by)));
    }
}

/// All faces of a box inside of another body move, and pass the side that they stand on.
#[test]
fn a_boss_goes_through_its_side_and_becomes_a_pocket() {
    let cube = || boxed([0.0; 3], [10.0; 3]);
    let inner = |b: &Body| -> Vec<FaceId> {
        let deep = |f: &(FaceId, &Face)| {
            let c = some_place(b, f.0);
            c.x > 1.0
                && c.x < 9.0
                && c.y > 1.0
                && c.y < 9.0
                && c.z > 7.5
                && (c.z - 10.0).abs() > 1e-6
        };
        b.faces().filter(deep).map(|f| f.0).collect()
    };
    let boss = union(&cube(), &boxed([3.0, 3.0, 9.0], [3.0, 4.0, 2.0])).unwrap();
    let pocket = subtract(&cube(), &boxed([3.0, 3.0, 8.0], [3.0, 4.0, 3.0])).unwrap();
    for (b, by, want) in [
        (&boss, -0.5, 1006.0),
        (&boss, -1.5, 994.0),
        (&boss, -2.0, 988.0),
        (&boss, -5.0, 952.0),
        (&pocket, 1.0, 988.0),
        (&pocket, 3.0, 1012.0),
        (&pocket, 5.0, 1036.0),
    ] {
        let faces = inner(b);
        assert_eq!(faces.len(), 5);
        right(move_faces(b, &faces, &Transform::translate(vec3(0.0, 0.0, by))), want);
    }
}

/// Just before the end the side of the boss is as high as the shortest edge. When the boss
/// also moves aside, the steps are so small that the side turns over there, as if the boss
/// went on, and closes one step later.
#[test]
fn a_round_boss_or_pocket_ends_flush() {
    let block = boxed([-10.0, -10.0, -10.0], [20.0, 20.0, 10.0]);
    for h in [0.5, -0.5, 1.0, -1.0, 0.25, 2.0] {
        for (x, y, r, aside) in [(0.0, 0.0, 1.0, 0.0), (1.3, -2.1, 2.7, 2.0)] {
            let b = if h > 0.0 {
                union(&block, &rod(x, y, -1.0, r, 1.0 + h)).unwrap()
            } else {
                subtract(&block, &rod(x, y, h, r, 1.0 - h)).unwrap()
            };
            let is_part = |f: &(FaceId, &Face)| {
                matches!(f.1.surface, Surface::Cylinder { .. })
                    || (some_place(&b, f.0).z - h).abs() < 1e-9
            };
            let faces: Vec<FaceId> = b.faces().filter(is_part).map(|f| f.0).collect();
            assert_eq!(faces.len(), 2);
            right(move_faces(&b, &faces, &Transform::translate(vec3(aside, 0.0, -h))), 4000.0);
        }
    }
}

/// A place in the middle of the edges of a face.
fn some_place(b: &Body, f: FaceId) -> Point {
    let mids: Vec<Point> = b.face(f).fins().map(|x| b.edge(x.edge).geom.mid()).collect();
    mids.iter().fold(Vec3::ZERO, |a, &p| a + p) / mids.len() as f64
}

/// One of the arcs around the ball ends before the others, because the middle of the ball
/// is in the plane of a side.
#[test]
fn a_ball_that_leaves_a_corner_does_not_disappear() {
    let cube = boxed([0.0; 3], [10.0; 3]);
    let part = |at: Vec3| union(&cube, &sphere(&Frame::WORLD.at(at), 3.0)).unwrap();
    for (at, by) in [
        (vec3(10.0, 10.0, 0.0), vec3(5.0, 5.0, 0.0)),
        (vec3(11.0, 11.0, 0.0), vec3(3.0, 3.0, 0.0)),
        (vec3(11.0, 12.0, 0.0), vec3(3.0, 3.0, 0.0)),
        (vec3(11.0, 11.5, 0.0), vec3(3.0, 4.0, 0.0)),
        (vec3(10.0, 10.0, 0.5), vec3(5.0, 5.0, 0.0)),
        (vec3(10.0, 10.0, 0.0), vec3(0.5, 0.25, 0.0)),
    ] {
        let b = part(at);
        let f = face_on(&b, is_ball).unwrap();
        right_or_refused(move_faces(&b, &[f], &Transform::translate(by)), volume(&part(at + by)));
    }
}

/// The ring and the side have two circles in common, and still do after the move.
#[test]
fn a_ring_slides_along_a_plate() {
    let plate = block_between(vec3(-20.0, -20.0, 0.0), vec3(20.0, 20.0, 5.0));
    for op in [union, subtract] {
        let b = op(&plate, &ring([0.0, 0.0, 5.2], Vec3::Z, 3.0, 1.0)).unwrap();
        let faces: Vec<FaceId> = ring_faces(&b, 0.0).iter().map(|f| f.0).collect();
        let moved = |by: Vec3| move_faces(&b, &faces, &Transform::translate(by));
        right(moved(vec3(0.6, 0.8, 0.0)), volume(&b));
        right(moved(vec3(0.9, 1.2, 0.0)), volume(&b));
        // After a longer way a place on one circle is closer to the other one.
        right_or_refused(moved(vec3(6.0, 8.0, 0.0)), volume(&b));
    }
}

/// The ring sinks or leans while it slides, and a place on one circle comes closer to the
/// other circle on the way.
#[test]
fn a_ring_that_slides_and_sinks_stays() {
    let plate = block_between(vec3(-20.0, -20.0, -10.0), vec3(20.0, 20.0, 0.0));
    let cube = block_between(vec3(-10.0, -10.0, -5.0), vec3(10.0, 10.0, 5.0));
    let side = vec3(10.0, 0.0, 0.0);
    let lean = Transform::rotate(side, Vec3::Y, 0.02);
    let far = Transform::translate(vec3(700.0, -500.0, 510.0)).after(&Transform::rotate(
        Vec3::ZERO,
        vec3(1.0, 2.0, 3.0).unit(),
        0.7,
    ));
    for (base, at, axis, [major, minor], by) in [
        (&plate, vec3(0.0, 0.0, 0.25), Vec3::Z, [2.0, 1.0], vec3(-2.0, -1.75, -0.25)),
        (&plate, vec3(0.0, 0.0, 0.25), Vec3::Z, [2.5, 0.8], vec3(-1.6, 0.0, -1.0)),
        (&plate, vec3(0.0, 0.0, -0.25), Vec3::Z, [2.5, 0.8], vec3(-1.6, 0.0, 1.0)),
        (&cube, side, Vec3::X, [1.5, 0.75], vec3(0.0, 0.5, 2.0)),
    ] {
        let turn = if at == side { lean } else { Transform::IDENTITY };
        let by = Transform::translate(by).after(&turn);
        for op in [union, subtract] {
            for place in [Transform::IDENTITY, far] {
                let tool = torus(&Frame::from_z(at, axis), major, minor);
                let part = |t: &Transform| op(base, &tool.transformed(t)).unwrap();
                let (b, want) = (part(&Transform::IDENTITY), volume(&part(&by)));
                let b = b.transformed(&place);
                let faces: Vec<FaceId> = ring_faces(&b, 0.0).iter().map(|f| f.0).collect();
                right(move_faces(&b, &faces, &place.after(&by).after(&place.inverse())), want);
            }
        }
    }
}

/// The upper face comes down to the lower one. Neither end of the edge between them moves
/// at first, because each of them lies on the wall of a hole.
#[test]
fn a_step_between_two_holes_goes() {
    let plate = |top: f64| block_between(vec3(-20.0, -20.0, 0.0), vec3(20.0, 20.0, top));
    let holes = |b: &Body| {
        let b = subtract(b, &rod(-5.0, 9.0, -5.0, 2.0, 30.0)).unwrap();
        subtract(&b, &rod(-0.3, 9.4, -5.0, 2.8, 30.0)).unwrap()
    };
    for x in [1.0, 2.0] {
        let low = block_between(vec3(-30.0, -30.0, 8.5), vec3(x, 30.0, 20.0));
        let b = holes(&subtract(&plate(10.0), &low).unwrap());
        let top = face_at(&b, 15.0, -15.0, 10.0);
        right(offset_faces(&b, &[(top, -1.5)]), volume(&holes(&plate(8.5))));
    }
}

/// The ring and the small ball leave the large ball together. They still hold on to each
/// other, so there would be two solids.
#[test]
fn what_hangs_on_a_ring_does_not_disappear() {
    for by in [0.5, 1.0, 1.5] {
        let part = |x: f64| {
            let b = union(&ball(0.0, 0.0, 0.0, 10.0), &ring([x, 0.0, 0.0], Vec3::Z, 4.0, 1.5));
            union(&b.unwrap(), &ball(14.5, 0.0, 0.0, 3.0)).unwrap()
        };
        let b = part(14.5);
        let faces: Vec<FaceId> = ring_faces(&b, 0.0).iter().map(|f| f.0).collect();
        let moved = move_faces(&b, &faces, &Transform::translate(vec3(by, 0.0, 0.0)));
        right_or_refused(moved, volume(&part(14.5 + by)));
    }
}

/// The ring lets go of the ball inside of it at one place, and the two circles between them
/// become one. Then it leaves the base. There is a lot left of the ring all the time.
#[test]
fn a_ring_that_lets_go_twice_does_not_disappear() {
    let plate = block_between(vec3(-25.0, -25.0, -20.0), vec3(25.0, 25.0, 0.0));
    let round = rod(0.0, 0.0, -20.0, 8.0, 40.0);
    let big = ball(0.0, 0.0, 0.0, 10.0);
    let wide = ring([0.0; 3], Vec3::Z, 12.0, 5.0);
    let leaning = ring([20.0, 0.0, 0.0], vec3(-0.27659, 0.35471, 0.89312).unit(), 2.25, 1.8);
    let axis = vec3(-0.53994, -0.79524, 0.27577).unit();
    for (base, at, axis, [major, minor], hung, by) in [
        (&plate, vec3(0.0, 0.0, 4.0), Vec3::Y, [3.0, 2.0], ball(0.0, 0.0, 4.0, 2.0), 2.0),
        (&plate, vec3(0.0, 0.0, 4.0), Vec3::Y, [3.5, 2.5], ball(0.0, 0.0, 4.0, 3.0), 2.5),
        (&round, vec3(12.0, 0.0, 0.0), Vec3::Y, [3.0, 1.5], ball(12.0, 0.0, 0.0, 2.0), 1.0),
        (&big, vec3(13.0, 0.0, 0.0), Vec3::Z, [3.0, 1.5], ball(13.0, 0.0, 0.0, 2.5), 1.5),
        (&wide, vec3(20.0, 0.0, 0.0), axis, [3.5, 1.75], leaning, 2.0),
    ] {
        let by = at.unit() * by;
        for op in [union, subtract] {
            let part = |at: Vec3| {
                let tool = torus(&Frame::from_z(at, axis), major, minor);
                op(&op(base, &tool).unwrap(), &hung).unwrap()
            };
            let b = part(at);
            let moves = |s: &Surface| matches!(s, Surface::Torus { major: r, .. } if *r == major);
            let faces: Vec<FaceId> =
                b.faces().filter(|f| moves(&f.1.surface)).map(|f| f.0).collect();
            let moved = move_faces(&b, &faces, &Transform::translate(by));
            right_or_refused(moved, volume(&part(at + by)));
        }
    }
}

/// Half of the ball or the ring is in the plate until nothing is left of either half.
#[test]
fn half_a_ball_and_half_a_ring_shrink_away() {
    let plate = block_between(vec3(-20.0, -20.0, -20.0), vec3(20.0, 20.0, 0.0));
    for (tool, radius) in
        [(ball(0.0, 0.0, 0.0, 2.0), 2.0), (ring([0.0; 3], Vec3::Z, 3.0, 1.0), 1.0)]
    {
        for op in [union, subtract] {
            let b = op(&plate, &tool).unwrap();
            let round = |f: &Face| !f.surface.is_plane();
            for by in [1.0, 1.2, 2.0] {
                let off = |f: &Face| if f.sense { -by * radius } else { by * radius };
                let faces: Vec<_> =
                    b.faces().filter(|f| round(f.1)).map(|f| (f.0, off(f.1))).collect();
                right(offset_faces(&b, &faces), 32000.0);
            }
        }
    }
}

/// A ring that is half in a block slides past its side. The part of the top in its hole closes
/// at a place where the ring touches the side. The edge that is left goes along the lower half
/// of the ring. When the ring lies a little lower than the top, that is hard to tell, and the
/// edit may be refused. The last two rings are thick and have a small hole.
#[test]
fn a_sunk_ring_slides_past_the_side_of_a_block() {
    let block = block_between(vec3(-30.0, -30.0, -30.0), vec3(0.0, 30.0, 0.0));
    let tube = |f: &(FaceId, &Face)| matches!(f.1.surface, Surface::Torus { .. });
    for (at, way, major, minor) in [
        ([1e-9, -8.0, 0.0], [2.597012325176511, -1.41299906695456], 4.0, 2.0),
        ([1e-9, -8.0, -1e-9], [2.597012325176511, -1.41299906695456], 4.0, 2.0),
        ([1e-9, -8.0, -1e-3], [2.597012325176511, -1.41299906695456], 4.0, 2.0),
        ([-0.3, 0.0, -1e-3], [3.9, 4.3], 5.0, 4.5),
        ([-0.1, 0.0, -1e-6], [5.1, -3.3], 5.3, 5.1),
    ] {
        let part = |s: f64| {
            let at = [at[0] + way[0] * s, at[1] + way[1] * s, at[2]];
            union(&block, &ring(at, Vec3::Z, major, minor)).unwrap()
        };
        let b = part(0.0);
        let faces: Vec<_> = b.faces().filter(tube).map(|f| f.0).collect();
        for s in [0.5, 0.9, 1.0] {
            let moved =
                move_faces(&b, &faces, &Transform::translate(vec3(way[0], way[1], 0.0) * s));
            let judge = if at[2] == 0.0 { right } else { right_or_refused };
            judge(moved, volume(&part(s)));
        }
    }
}

/// A rod lies in a ring and touches its top at two places. Right after it gets thinner, two
/// edges of the ring are in the same place. The ring may not go with them.
#[test]
fn a_rod_in_a_ring_gets_thinner() {
    let turn = 2.3713056525459555_f64;
    let along = vec3(turn.cos(), turn.sin(), 0.0);
    let ring = ring([2.5, 0.0, -1.5], Vec3::Z, 2.5, 1.5);
    let part = |by: f64| {
        let foot = Frame::from_z(along * -7.0 + vec3(0.0, 0.0, -3.0), along);
        union(&ring, &cylinder(&foot, 3.0 + by, 14.0)).unwrap()
    };
    let b = part(0.0);
    let wall = |f: &(FaceId, &Face)| matches!(f.1.surface, Surface::Cylinder { .. });
    for by in [-1e-4, -0.01, -0.05, -0.1, -0.2, -0.4] {
        let faces: Vec<_> = b.faces().filter(wall).map(|f| (f.0, by)).collect();
        right_or_refused(offset_faces(&b, &faces), volume(&part(by)));
    }
}

/// A ring that was cut to fit into a rod touches the wall from inside at one place. When the
/// tube gets thinner, the two outlines of the wall become one. The wall may not go with them.
#[test]
fn a_ring_cut_by_a_rod_gets_thinner() {
    let part = |by: f64| {
        let tube = ring([2.5, 8.0, 4.0], Vec3::Y, 2.5, 2.0 + by);
        intersect(&rod(0.0, 0.0, -8.0, 10.0, 16.0), &tube).unwrap()
    };
    let b = part(0.0);
    let tube = |f: &(FaceId, &Face)| matches!(f.1.surface, Surface::Torus { .. });
    for by in [-1e-4, -0.001, -0.05, -0.3, 0.001, 0.05] {
        let faces: Vec<_> = b.faces().filter(tube).map(|f| (f.0, by)).collect();
        right_or_refused(offset_faces(&b, &faces), volume(&part(by)));
    }
}

/// The hole of a ring touches the side of a block, so two edges share one corner there. The
/// ring slides along the side, and the edges move apart. One corner cannot stand for both.
#[test]
fn a_ring_that_touches_a_side_with_its_hole_slides_along_it() {
    let block = block_between(vec3(-60.0, -60.0, -30.0), vec3(0.0, 60.0, 0.0));
    let (major, minor) = (2.420319078890477, 1.981841585512042);
    let part = |s: f64| {
        let at = [-0.43847750944207475 - 0.0109 * s, 0.3 + 5.975 * s, 1e-6];
        union(&block, &ring(at, Vec3::Z, major, minor)).unwrap()
    };
    let b = part(0.0);
    let tube = |f: &(FaceId, &Face)| matches!(f.1.surface, Surface::Torus { .. });
    let faces: Vec<_> = b.faces().filter(tube).map(|f| f.0).collect();
    for s in [0.005, 0.05, 0.15, 0.25, 0.5] {
        let by = Transform::translate(vec3(-0.0109, 5.975, 0.0) * s);
        right_or_refused(move_faces(&b, &faces, &by), volume(&part(s)));
    }
}

/// A round pocket has a floor that leans a little, and the floor goes out through the top. The
/// last bit of the rim is a short edge with a sign of its own. The wall of the pocket may not
/// become a pointed cone or a ball on the top, or a pit when it is a boss. The walls here are
/// steep and very flat. The floor starts under the top, or goes through the middle of the rim.
#[test]
fn a_leaning_floor_goes_out_through_the_top() {
    let plate = block_between(vec3(-15.0, -15.0, -5.0), vec3(15.0, 15.0, 0.0));
    let steep = cone(&Frame::WORLD.at(vec3(0.0, 0.0, -1.0)), 1.0, 3.0, 2.0);
    let flat = cone(&Frame::WORLD.at(vec3(0.0, 0.0, -0.2)), 2.0, 10.0, 0.32);
    let dish = ball(0.0, 0.0, (125.0_f64 * 125.0 - 25.0).sqrt(), 125.0);
    for (mould, deep) in [(&steep, 0.9), (&flat, 0.15), (&dish, 0.09)] {
        // The other way up, the wall gets narrower to the top as that of a boss does.
        for turned in [false, true] {
            for boss in [false, true] {
                for (lean, low) in [(0.002, 0.5), (0.01, 0.5), (0.002, 0.0), (0.01, 0.0)] {
                    let up = if boss { -1.0 } else { 1.0 };
                    let over = Transform::rotate(Vec3::ZERO, Vec3::X, PI);
                    let mould = if turned { mould.transformed(&over) } else { mould.clone() };
                    let op = if boss { union } else { subtract };
                    // The part of the mould that is less than twice `deep` over the floor.
                    let floor = |by: f64| {
                        Frame::from_z(vec3(0.0, 0.0, up * (by - low * deep)), vec3(lean, 0.0, up))
                    };
                    let part = |by: f64| {
                        let floor = floor(by);
                        let side = floor.at(floor.to_world(vec3(-50.0, -50.0, 0.0)));
                        let room = block(&side, vec3(100.0, 100.0, 2.0 * deep));
                        op(&plate, &intersect(&mould, &room).unwrap()).unwrap()
                    };
                    let (b, f) = (part(0.0), floor(0.0));
                    let on = |x: &(FaceId, &Face)| {
                        let s = &x.1.surface;
                        s.is_plane()
                            && s.dist(f.o).abs() < 1e-9
                            && s.normal(f.o).cross(f.z).norm() < 1e-9
                    };
                    let by = deep / f.z.z.abs();
                    let faces: Vec<_> = b.faces().filter(on).map(|x| (x.0, up * deep)).collect();
                    assert_eq!(faces.len(), 1);
                    right_or_refused(offset_faces(&b, &faces), volume(&part(by)));
                }
            }
        }
    }
}

/// The wall of a pocket gets narrower to the top. Its floor goes out through the rim, and on
/// past the place where the wall ends in a point. The rim may not become the only outline of
/// the wall then, with the rest of the ball or the cone in the block.
#[test]
fn a_floor_goes_past_the_end_of_a_wall() {
    let plate = block_between(vec3(-15.0, -15.0, -20.0), vec3(15.0, 15.0, 0.0));
    let round = ball(0.0, 0.0, -3.0, 5.0);
    let pointed = cone(&Frame::WORLD.at(vec3(0.0, 0.0, -8.0)), 5.0, 0.0, 10.0);
    // The ball and the cone end 2 above the top.
    for mould in [&round, &pointed] {
        for boss in [false, true] {
            let up = if boss { -1.0 } else { 1.0 };
            let over = Transform::rotate(Vec3::ZERO, Vec3::X, PI);
            let mould = if boss { mould.transformed(&over) } else { mould.clone() };
            let op = if boss { union } else { subtract };
            for lean in [0.0, 0.001, 0.02] {
                let floor = Frame::from_z(vec3(0.0, 0.0, -6.0 * up), vec3(lean, 0.0, up));
                let side = floor.at(floor.to_world(vec3(-50.0, -50.0, 0.0)));
                let room = block(&side, vec3(100.0, 100.0, 50.0));
                let b = op(&plate, &intersect(&mould, &room).unwrap()).unwrap();
                let on = |x: &(FaceId, &Face)| {
                    let s = &x.1.surface;
                    s.is_plane()
                        && s.dist(floor.o).abs() < 1e-9
                        && s.normal(floor.o).cross(floor.z).norm() < 1e-9
                };
                let f = b.faces().find(on).unwrap().0;
                // Past the rim the pocket is a boss, as high as the wall goes on.
                for by in [6.1, 7.0, 7.9] {
                    let end = floor.at(floor.to_world(vec3(-50.0, -50.0, by - 50.0)));
                    let rest = intersect(&mould, &block(&end, vec3(100.0, 100.0, 50.0))).unwrap();
                    let far = if boss { -30.0 } else { 0.0 };
                    let out = block_between(vec3(-20.0, -20.0, far), vec3(20.0, 20.0, far + 30.0));
                    let more = volume(&intersect(&rest, &out).unwrap());
                    right_or_refused(offset_faces(&b, &[(f, up * by)]), 18000.0 + up * more);
                }
                for by in [8.1, 8.5, 9.0, 12.0] {
                    assert!(offset_faces(&b, &[(f, up * by)]).is_err());
                }
            }
        }
    }
}

/// The same with a wall from a ring that leans. The wall has two or three outlines.
#[test]
fn a_floor_goes_past_the_end_of_a_ring() {
    let plate = block_between(vec3(-15.0, -15.0, -20.0), vec3(15.0, 15.0, 0.0));
    let wide = ring([0.0, 0.0, -0.046], vec3(0.06, -0.3, 0.952), 1.99, 0.56);
    let thick = ring([0.0, 0.0, -0.333], vec3(-0.249, 0.034, 0.968), 0.8726, 0.6025);
    for (mould, deep, by) in [(&wide, 0.448, 1.633), (&thick, 1.072, 2.556)] {
        let over = Transform::rotate(Vec3::ZERO, Vec3::X, PI);
        let room = |z: f64| block_between(vec3(-15.0, -15.0, z), vec3(15.0, 15.0, z + 20.0));
        let pocket = subtract(&plate, &intersect(mould, &room(-deep)).unwrap()).unwrap();
        let low = intersect(&mould.transformed(&over), &room(deep - 20.0)).unwrap();
        for (b, up) in [(pocket, 1.0), (union(&plate, &low).unwrap(), -1.0)] {
            let on = |x: &(FaceId, &Face)| {
                x.1.surface.is_plane()
                    && x.1.surface.dist(vec3(0.0, 0.0, -deep * up)).abs() < 1e-9
                    && x.1.surface.dist(vec3(1.0, 1.0, -deep * up)).abs() < 1e-9
            };
            let f = b.faces().find(on).unwrap().0;
            assert!(offset_faces(&b, &[(f, up * by)]).is_err());
        }
    }
}

/// The same with a wall that has holes in it, or a rim of several edges.
#[test]
fn a_floor_goes_past_the_end_of_a_cut_wall() {
    let plate = block_between(vec3(-15.0, -15.0, -20.0), vec3(15.0, 15.0, 0.0));
    let room = block_between(vec3(-20.0, -20.0, -6.0), vec3(20.0, 20.0, 20.0));
    let pocket = intersect(&ball(0.0, 0.0, -3.0, 5.0), &room).unwrap();
    let plain = subtract(&plate, &pocket).unwrap();
    let with_holes = |n: usize, r: f64| {
        (0..n).fold(plain.clone(), |b, i| {
            let (y, x) = (2.0 * PI * i as f64 / n as f64).sin_cos();
            let hole = cylinder(&Frame::from_z(vec3(0.0, 0.0, -3.0), vec3(x, y, 0.0)), r, 30.0);
            subtract(&b, &hole).unwrap()
        })
    };
    // The rim goes over the ridge of a roof here.
    let side = |up: f64| {
        let f = Frame::from_z(Vec3::ZERO, vec3(0.0, up, 1.0));
        block(&f.at(f.to_world(vec3(-30.0, -30.0, 0.0))), vec3(60.0, 60.0, 30.0))
    };
    let roof = [0.1, -0.1].iter().fold(plate.clone(), |b, &up| subtract(&b, &side(up)).unwrap());
    let slot = block_between(vec3(-20.0, -0.5, -0.5), vec3(20.0, 0.5, 5.0));
    let parts = [
        with_holes(1, 0.01),
        with_holes(1, 0.8),
        with_holes(9, 0.4),
        subtract(&roof, &pocket).unwrap(),
        subtract(&plain, &slot).unwrap(),
    ];
    for b in &parts {
        let f = face_at(b, 0.0, 0.0, -6.0);
        for by in [8.1, 9.0] {
            assert!(offset_faces(b, &[(f, by)]).is_err());
        }
    }
}

/// Two balls make one pocket. When the floor goes up, it falls apart into two, and the one in
/// the lower ball closes before the floor is at the rim.
#[test]
fn a_floor_loses_the_lower_part_of_a_pocket() {
    let plate = block_between(vec3(-15.0, -15.0, -20.0), vec3(15.0, 15.0, 0.0));
    let mould = union(&ball(0.0, 0.0, -3.0, 5.0), &ball(5.0, 0.0, -4.0, 3.0)).unwrap();
    let over = Transform::rotate(Vec3::ZERO, Vec3::X, PI);
    let part = |z: f64, boss: bool| {
        let room = block_between(vec3(-20.0, -20.0, z), vec3(20.0, 20.0, 20.0));
        let tool = intersect(&mould, &room).unwrap();
        if boss { union(&plate, &tool.transformed(&over)) } else { subtract(&plate, &tool) }
            .unwrap()
    };
    for (boss, up) in [(false, 1.0), (true, -1.0)] {
        let b = part(-6.0, boss);
        let f = face_at(&b, 0.0, 0.0, -6.0 * up);
        for by in [4.5, 5.2, 5.9] {
            right(offset_faces(&b, &[(f, up * by)]), volume(&part(by - 6.0, boss)));
        }
    }
}

/// A shelf in a round pocket gets thicker. The wall under it falls apart from the wall over
/// it, and closes later. The two pieces never passed each other.
#[test]
fn a_shelf_fills_the_lower_part_of_a_pocket() {
    let pocket = |low: f64| {
        let plate = block_between(vec3(-9.0, -9.0, -9.0), vec3(9.0, 9.0, 3.0));
        let shelf = block_between(vec3(-3.0, -20.0, low), vec3(20.0, 20.0, 0.0));
        subtract(&plate, &subtract(&ball(0.0, 0.0, 0.0, 5.0), &shelf).unwrap()).unwrap()
    };
    let b = pocket(-1.0);
    let f = face_at(&b, 0.0, 0.0, -1.0);
    for by in [1.0, 2.5, 4.5, 6.0] {
        right(offset_faces(&b, &[(f, by)]), volume(&pocket(-1.0 - by)));
    }
}

/// A boss reaches over the edge of a part that gets narrower to the top. Its underside goes,
/// and the two walls meet instead. An inward and an outward edge become one there.
#[test]
fn the_underside_of_a_boss_goes() {
    let at = |x: f64, y: f64, z: f64| Frame::WORLD.at(vec3(x, y, z));
    let part = cone(&Frame::WORLD, 9.0, 6.0, 5.0);
    let boss = cone(&at(-1.0, -4.0, 4.5), 2.5, 0.8, 2.0);
    let b = union(&part, &boss).unwrap();
    let under = |f: &(FaceId, &Face)| {
        f.1.surface.is_plane() && f.1.surface.dist(vec3(-1.0, -6.4, 4.5)).abs() < 1e-9
    };
    let faces: Vec<_> = b.faces().filter(under).map(|f| f.0).collect();
    assert_eq!(faces.len(), 1);
    // The boss gets wider faster than the part, so the walls meet above the underside: the
    // wall of the part goes on upwards and cuts the boss off.
    let taller = cone(&Frame::WORLD, 9.0, 4.8, 7.0);
    let want = union(&part, &intersect(&boss, &taller).unwrap()).unwrap();
    right(delete_faces(&b, &faces), volume(&want));
}

/// A low step has a long strip of a ball or a ring around it. The strip is small, though
/// it goes around most of the ball.
#[test]
fn a_low_step_with_a_round_wall_goes() {
    let plate = block_between(vec3(-20.0, -20.0, -20.0), vec3(20.0, 20.0, 0.0));
    let ring = ring([0.0; 3], Vec3::Z, 4.0, 2.0);
    for (tool, is_ring) in [(ball(0.0, 0.0, 0.0, 5.0), false), (ring, true)] {
        for (cut, h) in [(-4.0, 0.1), (-3.0, 0.1), (-2.0, 0.1), (-2.0, 1.0), (-1.0, 0.1)] {
            for deep in [false, true] {
                let (lo, hi) = if deep { (-h, 1.0) } else { (-1.0, h) };
                let slab = block_between(vec3(cut, -20.0, lo), vec3(20.0, 20.0, hi));
                let step = intersect(&tool, &slab).unwrap();
                let b = if deep { subtract(&plate, &step) } else { union(&plate, &step) };
                let (b, z) = (b.unwrap(), if deep { -h } else { h });
                let on = |f: &(FaceId, &Face)| {
                    f.1.surface.is_plane()
                        && f.1.surface.dist(vec3(0.0, 0.0, z)).abs() < 1e-9
                        && f.1.surface.dist(vec3(9.0, 7.0, z)).abs() < 1e-9
                };
                let faces: Vec<_> = b.faces().filter(on).map(|f| (f.0, -z)).collect();
                let gone = offset_faces(&b, &faces);
                // The hole of the ring is whole at these cuts, and that may be refused.
                if is_ring && cut < -1.0 {
                    right_or_refused(gone, 32000.0);
                } else {
                    right(gone, 32000.0);
                }
            }
        }
    }
}

/// The chamfer is far smaller than the way that its face goes.
#[test]
fn a_small_chamfer_goes_in_a_long_edit() {
    for (size, by) in [(0.005, 1e3), (0.005, 1e4), (0.05, 1e4), (0.5, 1e4)] {
        let cube = boxed([0.0; 3], [10.0; 3]);
        let edge = cube.edges().next().unwrap().0;
        let b = chamfer(&cube, &[(edge, Chamfer::Equal(size))]).unwrap();
        let axis = |x: f64| x.abs() < 1e-6 || (x.abs() - 1.0).abs() < 1e-6;
        let slope = |s: &Surface| {
            let z = s.frame().z;
            !(axis(z.x) && axis(z.y) && axis(z.z))
        };
        let f = face_on(&b, slope).unwrap();
        right(offset_faces(&b, &[(f, by)]), 1000.0);
    }
}

/// Deletes the faces that `on` picks. There is an answer or an error, and no answer that
/// one of the judges refuses.
fn deleted(what: &str, b: &Body, on: impl Fn(&Surface) -> bool) {
    let faces: Vec<FaceId> = b.faces().filter(|f| on(&f.1.surface)).map(|f| f.0).collect();
    if let Ok(c) = delete_faces(b, &faces) {
        check(&c, 1e-6).unwrap_or_else(|e| panic!("{what}, {} of {faces:?}: {e}", volume(&c)));
        audit_body(&c).unwrap_or_else(|e| panic!("{what}, {} of {faces:?}: {e}", volume(&c)));
    }
}

fn is_wall(s: &Surface, radius: f64) -> bool {
    matches!(s, Surface::Cylinder { r, .. } if (r - radius).abs() < 1e-9)
}

#[test]
fn a_ball_and_a_hole_that_meet_go_together() {
    let plate = block_between(vec3(-8.0, -8.0, 0.0), vec3(8.0, 8.0, 5.0));
    let b = subtract(&plate, &rod(1.0, -1.0, 2.0, 0.5, 9.0)).unwrap();
    let b = union(&b, &ball(1.0, -3.0, 5.0, 2.5)).unwrap();
    deleted("a ball and a hole", &b, |s| is_ball(s) || is_wall(s, 0.5));
}

/// Without its wall a rod with holes has only these holes left on its ends, and they bound
/// nothing.
#[test]
fn holes_do_not_bound_an_end_without_a_wall() {
    let mut b = rod(0.0, 0.0, 0.0, 7.0, 5.0);
    for (x, y, r) in [(3.0, 3.0, 2.0), (-2.0, 2.0, 0.5)] {
        b = subtract(&b, &rod(x, y, -1.0, r, 9.0)).unwrap();
    }
    for angle in [0.0, 0.7, 1.9] {
        let t = Transform::rotate(Vec3::ZERO, vec3(1.0, 2.0, 3.0).unit(), angle);
        deleted("the wall of a rod", &b.transformed(&t), |s| is_wall(s, 7.0));
    }
}

/// Plates and rods with holes, pockets, bosses and blended edges. Each face goes, and each
/// pair of neighbours.
#[test]
fn random_faces_go_or_stay() {
    let mut made = 0;
    for seed in seeds(120) {
        let mut r = Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xde1);
        let mut below = |n: u64| (r.next_u64() % n) as f64;
        let mut b = match below(4) as u32 {
            0 | 1 => block_between(vec3(-8.0, -8.0, 0.0), vec3(8.0, 8.0, 5.0)),
            2 => rod(0.0, 0.0, 0.0, 7.0, 5.0),
            _ => cone(&Frame::WORLD, 9.0, 6.0, 5.0),
        };
        for _ in 0..1 + below(3) as usize {
            let (x, y) = (below(9) - 4.0, below(9) - 4.0);
            let (size, kind, deep) = (0.5 + 0.5 * below(5), below(9) as u32, 1.0 + below(3));
            let at = |z: f64| Frame::WORLD.at(vec3(x, y, z));
            let c = match kind {
                0 => subtract(&b, &rod(x, y, -1.0, size, 9.0)),
                1 => subtract(&b, &rod(x, y, 5.0 - deep, size, 9.0)),
                2 => union(&b, &rod(x, y, 4.0, size, 1.0 + deep)),
                3 => subtract(&b, &cone(&at(5.0 - deep), 0.3 * size, size + 0.5, deep)),
                4 => union(&b, &cone(&at(4.5), size + 0.5, 0.4 * size, deep)),
                5 => subtract(&b, &ball(x, y, 5.0, size)),
                6 => union(&b, &ball(x, y, 5.0, size)),
                7 => subtract(&b, &torus(&at(5.0), size + 0.7, 0.6)),
                _ => {
                    let low = vec3(x - size, y - 1.0, 5.0 - deep);
                    subtract(&b, &block_between(low, vec3(x + size, y + 1.0, 6.0)))
                }
            };
            b = c.unwrap_or(b);
        }
        for _ in 0..below(3) as usize {
            let edges: Vec<_> = b.edges().map(|e| e.0).collect();
            let e = edges[below(edges.len() as u64) as usize];
            let d = 0.1 + 0.2 * below(3);
            let round = below(2) == 0.0;
            let c =
                if round { fillet(&b, &[(e, d)]) } else { chamfer(&b, &[(e, Chamfer::Equal(d))]) };
            b = c.unwrap_or(b);
        }
        if seed % 3 == 0 {
            let turn = Transform::rotate(Vec3::ZERO, vec3(1.0, 2.0, 3.0).unit(), 0.7);
            b = b.transformed(&Transform::translate(vec3(300.0, 20.0, -50.0)).after(&turn));
        }
        let mut sets: Vec<Vec<FaceId>> = b.faces().map(|f| vec![f.0]).collect();
        sets.extend(b.edges().map(|e| vec![e.1.mate(true).face, e.1.mate(false).face]));
        for set in sets.into_iter().filter(|s| s.len() < b.face_count() && s.first() != s.get(1)) {
            let Ok(c) = delete_faces(&b, &set) else { continue };
            made += 1;
            check(&c, 1e-6).unwrap_or_else(|e| panic!("seed {seed}, {set:?}: {e}"));
            audit_body(&c).unwrap_or_else(|e| panic!("seed {seed}, {set:?}: {e}"));
        }
    }
    assert!(made > 100, "only {made} edits were made");
}

/// The edge between a turned spline and a ball is run through the other way when the ball
/// moves. The places that it keeps on the spline have to turn round with it.
#[test]
fn a_ball_in_a_turned_spline_moves() {
    let side = Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Z, z: -Vec3::Y };
    let mut d = Profile::on(side);
    d.closed_spline(&[(7.0, 0.0), (5.2, 2.08), (2.88, 0.3), (4.6, -2.0)]);
    let ring = revolve(&d.build().unwrap(), Vec3::ZERO, Vec3::Z, 2.79).unwrap();
    for r in [2.2, 2.4] {
        let b = subtract(&ring, &ball(1.55, 0.41, 1.01, r)).unwrap();
        for f in b.faces().map(|f| f.0) {
            let by = Transform::translate(vec3(0.19, -0.056, -0.025));
            if let Ok(c) = move_faces(&b, &[f], &by) {
                check(&c, 1e-6).unwrap_or_else(|e| panic!("{r}, {f:?}: {e}"));
                audit_body(&c).unwrap_or_else(|e| panic!("{r}, {f:?}: {e}"));
            }
        }
    }
}

/// A round or chamfer at the mouth of a hole or the foot of a boss goes, and the sharp
/// edge is back.
#[test]
fn rounds_at_the_mouth_of_a_hole_go() {
    let plate = || block_between(vec3(-10.0, -10.0, 0.0), vec3(10.0, 10.0, 5.0));
    let through = subtract(&plate(), &rod(1.0, 2.0, -1.0, 3.0, 8.0)).unwrap();
    let blind = subtract(&plate(), &rod(1.0, 2.0, 2.0, 3.0, 8.0)).unwrap();
    let boss = union(&plate(), &rod(1.0, 2.0, 4.0, 3.0, 8.0)).unwrap();
    let funnel = subtract(&plate(), &cone(&Frame::WORLD.at(vec3(1.0, 2.0, -1.0)), 1.0, 3.0, 8.0));
    for (name, b) in
        [("hole", through), ("blind", blind), ("boss", boss), ("cone", funnel.unwrap())]
    {
        let on_top = |p: Point| (p.z - 5.0).abs() < 1e-9 && (p - vec3(1.0, 2.0, 5.0)).norm() < 4.0;
        let mouth = b.edges().find(|e| on_top(e.1.geom.mid())).unwrap().0;
        for turn in [
            Transform::IDENTITY,
            Transform::rotate(vec3(3.0, 1.0, 2.0), vec3(1.0, 2.0, 3.0).unit(), 0.7),
        ] {
            let old = |c: &Body| c.faces().map(|f| f.0).collect::<Vec<_>>();
            for (kind, c) in [
                ("round", fillet(&b, &[(mouth, 0.8)])),
                ("chamfer", chamfer(&b, &[(mouth, Chamfer::Equal(0.8))])),
            ] {
                let c = c.unwrap_or_else(|e| panic!("{name}, {kind}: {e}")).transformed(&turn);
                let new: Vec<FaceId> =
                    c.faces().map(|f| f.0).filter(|f| !old(&b).contains(f)).collect();
                assert_eq!(new.len(), 1, "{name}, {kind}");
                right(delete_faces(&c, &new), volume(&b));
            }
        }
    }
}

/// The ring faces of a part, each moved by the same distance.
fn ring_faces(b: &Body, d: f64) -> Vec<(FaceId, f64)> {
    b.faces().filter(|f| matches!(f.1.surface, Surface::Torus { .. })).map(|f| (f.0, d)).collect()
}

/// A ring that touches the wall of a rod from the inside has two faces outside of it, or
/// one with a waist of no width. No part of it goes when the tube becomes thinner.
#[test]
fn a_ring_that_touches_the_wall_keeps_its_faces() {
    for (keep, at, axis, major, minor, by) in [
        (false, [8.0, -2.0, 2.0], Vec3::X, 3.5, 2.0, &[-0.05, -0.3, -1.0][..]),
        (false, [-1.5, 7.5, 1.0], Vec3::Y, 5.5, 2.5, &[-0.05, -0.5, -1.3]),
        (false, [1.0, 7.0, 2.0], Vec3::Y, 5.5, 3.0, &[-0.05, -0.3, -0.6]),
        (true, [-4.0, -6.5, 3.5], Vec3::Y, 6.0, 3.5, &[-0.05, -0.3]),
    ] {
        let part = |minor: f64| {
            let (a, b) = (rod(0.0, 0.0, -8.0, 10.0, 16.0), ring(at, axis, major, minor));
            if keep { intersect(&a, &b) } else { union(&a, &b) }.unwrap()
        };
        let b = part(minor);
        for &d in by {
            right_or_refused(offset_faces(&b, &ring_faces(&b, d)), volume(&part(minor + d)));
        }
    }
}

/// The tube of the ring in a part becomes thinner or thicker, and the result is compared
/// with the same part built from the other ring.
#[test]
fn rings_in_parts_change_as_if_built_that_way() {
    let (mut made, mut wrong) = (0, Vec::new());
    for seed in seeds(1500) {
        let mut r = Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x7016);
        let mut below = |n: u64| (r.next_u64() % n) as f64;
        let kind = below(3) as usize;
        let shape = match kind {
            0 => block_between(Vec3::splat(-10.0), Vec3::splat(10.0)),
            1 => rod(0.0, 0.0, -8.0, 10.0, 16.0),
            _ => ball(0.0, 0.0, 0.0, 10.0),
        };
        let at = [0; 3].map(|_| 0.5 * below(41) - 10.0);
        let axis = [Vec3::X, Vec3::Y, Vec3::Z][below(3) as usize];
        let minor = 0.5 + 0.5 * below(6);
        let major = minor + 0.5 + 0.5 * below(6);
        let how = below(3) as usize;
        let d = [-1.0, -0.5, -0.3, -0.05, 0.05, 0.4][below(6) as usize];
        // A face of a groove moves away from the part when the tube becomes thinner.
        let build = |d: f64| {
            let tube = minor + if how == 1 { -d } else { d };
            (tube > 0.0 && tube < major)
                .then(|| [union, subtract, intersect][how](&shape, &ring(at, axis, major, tube)))
        };
        let (Some(Ok(a)), Some(Ok(want))) = (build(0.0), build(d)) else { continue };
        let faces = ring_faces(&a, d);
        if faces.is_empty() {
            continue;
        }
        let Ok(b) = offset_faces(&a, &faces) else { continue };
        // A ring that grows out of a flat end that it did not meet before has a new face
        // there. The part had no face of the ring at that place, so the edit has none.
        let ends = |b: &Body| {
            let kinds =
                |e: &Edge| [true, false].map(|side| b.face(e.mate(side).face).surface.is_plane());
            b.edges().filter(|e| kinds(e.1).contains(&true)).count()
        };
        // The same goes for a wall that was not a face of the part, even when an end goes.
        let walls = |b: &Body| b.faces().any(|f| matches!(f.1.surface, Surface::Cylinder { .. }));
        if want.face_count() > a.face_count()
            || ends(&want) > ends(&a)
            || walls(&want) && !walls(&a)
        {
            check(&b, 1e-6).unwrap();
            audit_body(&b).unwrap();
            continue;
        }
        made += 1;
        let (v, w) = (volume(&b), volume(&want));
        if (v - w).abs() > 1e-6 * (1.0 + w) {
            wrong.push(format!(
                "seed {seed}: kind {kind}, how {how}, at {at:?}, axis {axis:?}, {major}/{minor} by {d}: {v}, built {w}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{} of {made} are wrong:\n{}", wrong.len(), wrong.join("\n"));
    assert!(made > 200, "only {made} edits were made");
}

#[test]
fn a_sliver_does_not_become_a_ball() {
    // Just before the ball face closes, its area is smaller than the error of
    // its corners, and the sign of that area says nothing.
    let b = intersect(&ball(0.0, 0.0, 0.0, 10.0), &rod(10.5, 0.0, 0.0, 2.0, 20.0)).unwrap();
    for d in [-0.9, -1.5] {
        if let Ok(c) = offset_body(&b, d) {
            assert!(volume(&c) < volume(&b), "{} became {}", volume(&b), volume(&c));
        }
    }
}

/// A ball of radius 10 with a pocket that leaves it at the side and below.
fn pocketed() -> Body {
    let tool = cone(&Frame::WORLD.at(vec3(-6.0, 0.0, -6.4)), 1.8, 2.34, 1.8);
    subtract(&ball(0.0, 0.0, 0.0, 10.0), &tool).unwrap()
}

#[test]
fn the_ball_stays_when_the_end_of_a_pocket_goes() {
    // The first way to heal fails, and the second closes the end face. The volume
    // is the one that OpenCASCADE gives as well.
    let b = pocketed();
    right(delete_faces(&b, &[flat(&b)]), 4153.36309);
}

#[test]
fn turning_the_part_does_not_change_the_result() {
    let tool = cone(&Frame::WORLD.at(vec3(-4.0, 4.5, -6.4)), 1.83, 1.83 * 1.2885, 1.83);
    let b = subtract(&ball(0.0, 0.0, 0.0, 10.0), &tool).unwrap();
    let results: Vec<Option<f64>> = (0..12)
        .map(|i| {
            let t = Transform::rotate(Vec3::ZERO, Vec3::Z, 0.5 * i as f64);
            let c = b.transformed(&t);
            delete_faces(&c, &[flat(&c)]).ok().map(|x| volume(&x))
        })
        .collect();
    let first = results[0].unwrap_or(0.0);
    assert!(
        results.iter().all(|v| (v.unwrap_or(0.0) - first).abs() < 1e-6 * first.abs()),
        "{results:?}"
    );
}

#[test]
fn a_hollow_does_not_outlive_its_part() {
    // Nothing is touched in the result. A shell is gone, that is all.
    let b = subtract(&boxed([0.0; 3], [10.0; 3]), &ball(5.0, 5.0, 5.0, 1.0)).unwrap();
    let outer: Vec<FaceId> = b.faces().filter(|f| f.1.surface.is_plane()).map(|f| f.0).collect();
    if let Ok(c) = delete_faces(&b, &outer) {
        assert!(volume(&c) > 0.0, "volume {}", volume(&c));
    }
}

#[test]
fn a_hollow_ball_keeps_its_outside() {
    let hollow = subtract(&ball(0.0, 0.0, 0.0, 10.0), &rod(0.0, 0.0, 0.0, 1.0, 2.0)).unwrap();
    let b = subtract(&hollow, &rod(10.5, 0.0, 0.0, 1.0, 20.0)).unwrap();
    let floor = b
        .faces()
        .find(|f| f.1.surface.is_plane() && b.face_bbox(f.0).max.x > 5.0)
        .expect("the floor of the notch")
        .0;
    // The floor rises past the place where the notch leaves the ball.
    right(offset_faces(&b, &[(floor, 4.0)]), BALL - 2.0 * PI);
}

#[test]
fn a_cavity_stays_inside() {
    // Only two faces move, and at the end the cavity touches nothing. It went
    // through the top on the way.
    let b = subtract(&boxed([0.0; 3], [10.0; 3]), &boxed([4.0; 3], [2.0; 3])).unwrap();
    let (top, floor) = (face_at(&b, 1.0, 1.0, 10.0), face_at(&b, 5.0, 5.0, 4.0));
    right_or_refused(offset_faces(&b, &[(top, -7.0), (floor, 0.5)]), 300.0);
}

#[test]
fn a_ring_does_not_pass_through_itself() {
    // With a minor radius past the major one the volume would count the lens in
    // the middle twice.
    let b = torus(&Frame::WORLD, 10.0, 3.0);
    for d in [7.1, 8.0, 20.0] {
        assert!(offset_body(&b, d).is_err(), "offset by {d}");
        assert!(shell(&b, -d, &[]).is_err(), "shell of {d}");
    }
}

#[test]
fn a_knob_does_not_come_loose() {
    // The point is 0.9 away from the outside of the old body, and an offset by
    // 0.5 takes it away. The two surfaces no longer meet, so a refusal is right.
    let b = union(&boxed([0.0; 3], [10.0, 10.0, 5.0]), &ball(5.0, 5.0, 5.5, 1.0)).unwrap();
    let p: Point = vec3(5.0, 5.0, 4.75);
    assert!(closest_point(&b, p).unwrap().dist > 0.9);
    if let Ok(c) = offset_body(&b, -0.5) {
        assert_eq!(c.shells().len(), 1);
        assert_eq!(contains(&c, p, 1e-7), Side::In);
    }
}

// Panics.

#[test]
fn a_dimple_fills_up() {
    // The rest of the ball is a hollow of its own after its rim closed, and
    // shrinks away before the end of the edit.
    let b = subtract(&boxed([0.0; 3], [10.0, 10.0, 5.0]), &ball(5.0, 5.0, 5.5, 1.0)).unwrap();
    right_or_refused(offset_body(&b, 1.1), 12.2 * 12.2 * 7.2);
}

#[test]
fn a_knob_shrinks_away() {
    let b = union(&boxed([0.0; 3], [10.0, 10.0, 5.0]), &ball(5.0, 5.0, 5.5, 1.0)).unwrap();
    right_or_refused(offset_body(&b, -1.1), 7.8 * 7.8 * 2.8);
}

#[test]
#[ignore = "panics in a debug build: a ring and a rod of radius 3e-6 cannot be intersected"]
fn a_hole_through_a_ring_closes() {
    let b = subtract(&torus(&Frame::WORLD, 10.0, 3.0), &rod(10.0, 0.0, -20.0, 1.0, 40.0)).unwrap();
    right(offset_faces(&b, &[(wall(&b), 1.1)]), 2.0 * PI * PI * 90.0);
}

// Refusals of ordinary inputs.

#[test]
fn a_pocket_at_the_side_of_a_ball_closes() {
    let whole = ball(0.0, 0.0, 0.0, 10.0);
    let b = subtract(&whole, &rod(10.5, 0.0, 0.0, 1.0, 20.0)).unwrap();
    right(offset_faces(&b, &[(flat(&b), 4.0)]), BALL);
}

#[test]
fn a_groove_at_the_side_of_a_ball_closes() {
    let whole = ball(0.0, 0.0, 0.0, 10.0);
    let b = subtract(&whole, &rod(10.5, 0.0, -20.0, 1.0, 40.0)).unwrap();
    right(offset_faces(&b, &[(wall(&b), 0.6)]), BALL);
}

#[test]
fn a_thick_outer_shell_fills_a_narrow_hole() {
    // The hole of the inner skin has no partner in the outer one, and the top
    // of the post that fills it is a rim of its own.
    let part = |hole: &Body| subtract(&boxed([0.0; 3], [10.0, 10.0, 5.0]), hole).unwrap();
    for (hole, v) in [
        (rod(5.0, 5.0, 2.0, 0.5, 9.0), 0.75 * PI),
        (rod(5.0, 5.0, -2.0, 0.5, 9.0), 1.25 * PI),
        (boxed([4.5, 4.5, 2.0], [1.0, 1.0, 9.0]), 3.0),
    ] {
        let b = part(&hole);
        let top = face_at(&b, 1.0, 1.0, 5.0);
        right(shell(&b, -1.0, &[top]), 12.0 * 12.0 * 6.0 - (500.0 - v));
    }
}

#[test]
fn a_side_with_five_edges_goes() {
    // In the only way to split the corner, two sides would meet within 30 times
    // the length of the new edge. That is no reason to refuse it.
    let mut b = boxed([0.0; 3], [10.0; 3]);
    for (p, n) in [((1.0, 1.0, 1.0), (-1.0, -1.0, -1.0)), ((0.0, 1.0, 2.0), (0.0, -1.0, -2.0))] {
        let f = Frame::from_z(vec3(p.0, p.1, p.2), vec3(n.0, n.1, n.2).unit());
        let f = f.at(f.to_world(vec3(-50.0, -50.0, 0.0)));
        b = subtract(&b, &block(&f, vec3(100.0, 100.0, 100.0))).unwrap();
    }
    let side = face_at(&b, 5.0, 0.0, 9.0);
    right(delete_faces(&b, &[side]), 4244.0 / 3.0);
}

#[test]
fn a_face_turns_the_same_way_everywhere() {
    // A turn about the origin would lead a part far from it a long way around.
    let f = Frame::from_z(vec3(9.0, 5.0, 10.0), vec3(1.0, 0.0, 1.0).unit());
    let f = f.at(f.to_world(vec3(-20.0, -20.0, 0.0)));
    let b = subtract(&boxed([0.0; 3], [10.0; 3]), &block(&f, vec3(40.0, 40.0, 40.0))).unwrap();
    let top = face_at(&b, 2.0, 5.0, 10.0);
    let turned = |far: Vec3| {
        let t = Transform::rotate(vec3(0.0, 5.0, 10.0) + far, Vec3::Y, 0.4);
        move_faces(&b.transformed(&Transform::translate(far)), &[top], &t)
    };
    let near = volume(&turned(Vec3::ZERO).unwrap());
    right(turned(vec3(1e6, 7e5, 0.0)), near);
}

// Inputs that should be turned down.

#[test]
fn bodies_stay_within_ten_kilometres() {
    let b = boxed([0.0; 3], [10.0; 3]);
    assert!(offset_body(&b, 1e8).is_err());
    assert!(offset_faces(&b, &[(flat(&b), 1e300)]).is_err());
}

#[test]
fn a_plane_needs_a_unit_normal() {
    let b = boxed([0.0; 3], [10.0; 3]);
    let top = face_at(&b, 1.0, 1.0, 10.0);
    let long = Frame { z: vec3(0.0, 0.0, 2.0), ..Frame::WORLD.at(vec3(0.0, 0.0, 14.0)) };
    right_or_refused(replace_surfaces(&b, &[(top, Surface::Plane(long))]), 1400.0);
}

// The change in math/poly.rs.

#[test]
fn waves_larger_than_the_error_are_found() {
    // boolean/arrange.rs passes the tolerance as the error. These waves are 500
    // tolerances high.
    let (tol, high) = (1e-7, 5e-5);
    let g = |t: f64| high * libm::sin(150.0 * t + 0.3);
    let mut turning = Params::new();
    turning_points_of(&g, 0.0, 1.0, tol, &mut turning);
    // 150.3 / pi, rounded down.
    assert_eq!(zeros(g, 0.0, 1.0, &turning, tol).points().len(), 47);
}

// Laws that held already and had no test.

/// Volume of a prism over a regular polygon with `n` sides around a circle of
/// radius `r`, whose sides lean inwards by `angle` over the height `h`.
fn drafted(n: usize, r: f64, h: f64, angle: f64) -> f64 {
    let area = |r: f64| n as f64 * libm::tan(PI / n as f64) * r * r;
    let end = r - h * libm::tan(angle);
    h / 3.0 * (area(r) + area(end) + (area(r) * area(end)).sqrt())
}

#[test]
fn prisms_take_drafts_and_lose_sides() {
    for n in 5..9 {
        let corner = |i: usize| {
            let a = 2.0 * PI * i as f64 / n as f64 + 0.1;
            vec2(10.0 * libm::cos(a), 10.0 * libm::sin(a))
        };
        let b = prism(&Frame::WORLD, &(0..n).map(corner).collect::<Vec<_>>(), 8.0);
        let sides: Vec<FaceId> = b.faces().skip(2).map(|f| f.0).collect();
        let r = 10.0 * libm::cos(PI / n as f64);
        for angle in [0.05, -0.05, 0.6] {
            let c = draft(&b, &sides, &Frame::WORLD, Vec3::Z, angle);
            right(c, drafted(n, r, 8.0, angle));
        }
        // Without one side its neighbours meet in a corner above it.
        let turn = 2.0 * PI / n as f64;
        let half = 10.0 * libm::sin(0.5 * turn);
        let v = volume(&b) + 8.0 * half * half * libm::tan(turn);
        right(delete_faces(&b, &sides[..1]), v);
    }
}

#[test]
fn small_steps_beside_an_event_stay() {
    // Steps below the distance at which things come together in an event.
    for s in [1e-3, 9e-5, 1e-5] {
        let l =
            [(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (10.0 - s, 5.0), (10.0 - s, 8.0), (0.0, 8.0)];
        let part = prism(&Frame::WORLD, &l.map(|p| vec2(p.0, p.1)), 4.0);
        let b = subtract(&part, &rod(3.0, 3.0, -1.0, 1.0, 6.0)).unwrap();
        let c = offset_faces(&b, &[(wall(&b), 2.0)]).unwrap();
        assert_eq!(c.face_count(), 8);
        right(Ok(c), 4.0 * (50.0 + 3.0 * (10.0 - s)));
    }
}

// Random tests. `REVIEW_SEEDS=5000` runs more of them.

struct Dice(Rng);

impl Dice {
    fn new(seed: u64) -> Dice {
        Dice(Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5EED_1234))
    }
    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.0.unit()
    }
    /// A length with an even chance for every decade from `10^a` to `10^b`.
    fn decades(&mut self, a: f64, b: f64) -> f64 {
        libm::pow(10.0, self.between(a, b))
    }
    fn below(&mut self, n: usize) -> usize {
        (self.0.next_u64() % n as u64) as usize
    }
    fn direction(&mut self) -> Vec3 {
        loop {
            let mut side = || self.between(-1.0, 1.0);
            let v = vec3(side(), side(), side());
            if v.norm() > 0.1 && v.norm() < 1.0 {
                return v.unit();
            }
        }
    }
    /// Where a body can be: as built, turned, turned and far away, or mirrored.
    fn place(&mut self) -> (Transform, f64) {
        let turn = Transform::rotate(Vec3::ZERO, self.direction(), self.between(0.0, 6.0));
        match self.below(4) {
            0 => (Transform::IDENTITY, 0.0),
            1 => (turn, 0.0),
            2 => {
                let v = self.direction() * self.decades(1.0, 6.0);
                (Transform::translate(v).after(&turn), v.norm())
            }
            _ => (Transform::mirror(self.direction(), self.direction()).after(&turn), 0.0),
        }
    }
}

fn seeds(or: u64) -> std::ops::Range<u64> {
    0..std::env::var("REVIEW_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(or)
}

/// All points `p` with `n . p <= d`.
#[derive(Clone, Copy, Debug)]
struct Half {
    n: Vec3,
    d: f64,
}

/// Volume of what half spaces have in common, from the corners that three
/// planes make. It shares no code with the kernel. `None` when it has no end.
fn common_volume(all: &[Half], size: f64) -> Option<f64> {
    let mut corners: Vec<Vec<Vec3>> = vec![Vec::new(); all.len()];
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            for k in j + 1..all.len() {
                let [a, b, c] = [i, j, k].map(|i| all[i]);
                let det = a.n.dot(b.n.cross(c.n));
                if det.abs() < 1e-9 {
                    continue;
                }
                let p = (b.n.cross(c.n) * a.d + c.n.cross(a.n) * b.d + a.n.cross(b.n) * c.d) / det;
                if all.iter().all(|h| h.n.dot(p) <= h.d + 1e-11 * size / det.abs()) {
                    [i, j, k].into_iter().for_each(|i| corners[i].push(p));
                }
            }
        }
    }
    let (mut volume, mut sum, mut total) = (0.0, Vec3::ZERO, 0.0);
    for (h, p) in all.iter().zip(&corners).filter(|x| x.1.len() > 2) {
        let middle = p.iter().fold(Vec3::ZERO, |a, &b| a + b) / p.len() as f64;
        let f = Frame::from_z(middle, h.n);
        let mut flat: Vec<Vec3> = p.iter().map(|&p| f.to_local(p)).collect();
        flat.sort_by(|a, b| libm::atan2(a.y, a.x).total_cmp(&libm::atan2(b.y, b.x)));
        let next = flat.iter().cycle().skip(1);
        let area: f64 = flat.iter().zip(next).map(|(a, b)| 0.5 * (a.x * b.y - a.y * b.x)).sum();
        volume += area * h.d / 3.0;
        sum += h.n * area;
        total += area;
    }
    // The faces of a body without holes cancel out.
    (sum.norm() <= 1e-7 * total).then_some(volume)
}

/// A block of about the size `k` around the origin with some corners cut off.
fn convex(r: &mut Dice, k: f64) -> Body {
    let s = [0; 3].map(|_| k * r.between(0.3, 1.0));
    let mut b = boxed(s.map(|x| -x), s.map(|x| 2.0 * x));
    for _ in 0..2 + r.below(6) {
        let n = r.direction();
        let reach = n.x.abs() * s[0] + n.y.abs() * s[1] + n.z.abs() * s[2];
        let f = Frame::from_z(n * (reach * r.between(0.55, 0.98)), n);
        let f = f.at(f.to_world(vec3(-10.0 * k, -10.0 * k, 0.0)));
        b = subtract(&b, &block(&f, Vec3::splat(20.0 * k))).unwrap();
    }
    b
}

/// Convex bodies of all sizes. Whatever faces an edit leaves, the result is what
/// their half spaces have in common.
#[test]
fn convex_bodies_are_what_their_faces_have_in_common() {
    let mut done = 0;
    for seed in seeds(150) {
        let mut r = Dice::new(seed);
        let k = r.decades(-1.0, 3.0);
        let b = convex(&mut r, k);
        let (place, far) = r.place();
        let (b, middle) = (b.transformed(&place), place.point(Vec3::ZERO));
        let ids: Vec<FaceId> = b.faces().map(|f| f.0).collect();
        let half = |f: FaceId| {
            let face = b.face(f);
            let o = face.surface.frame().o;
            let n = face.normal(o);
            Half { n, d: n.dot(o - middle) }
        };
        for round in 0..4 {
            let each: Vec<(FaceId, f64)> = match round {
                0 | 1 => {
                    let d = r.between(-0.3, 0.4) * k;
                    ids.iter().map(|&f| (f, d)).collect()
                }
                _ => ids.iter().map(|&f| (f, r.between(-0.3, 0.3) * k)).collect(),
            };
            let Ok(c) = offset_faces(&b, &each) else { continue };
            let left: Vec<Half> = each
                .iter()
                .filter(|x| c.get_face(x.0).is_some())
                .map(|&(f, d)| Half { d: half(f).d + d, ..half(f) })
                .collect();
            let want = common_volume(&left, k).expect("a bounded result");
            let room = 1e-6 * want + (4e-6 + 4e-14 * far) * k * k;
            let v = volume(&c);
            assert!((v - want).abs() < room, "seed {seed}: volume {v}, expected {want}");
            check(&c, 1e-6).unwrap();
            done += 1;
        }
    }
    assert!(done > 300, "only {done} edits were carried out");
}

/// Drafts and turns of convex bodies. A face can shrink to nothing on the way and
/// have a place again at the end. Then the edit is refused. Otherwise the result
/// is what the half spaces of all faces have in common, also of those that went.
#[test]
fn no_face_goes_that_is_needed_at_the_end() {
    let (mut done, mut returns, mut refused) = (0, 0, 0);
    for seed in seeds(300) {
        let mut r = Dice::new(seed ^ 0xD0AF);
        let k = r.decades(-0.5, 2.0);
        let b = convex(&mut r, k);
        let ids: Vec<FaceId> = b.faces().map(|f| f.0).collect();
        let half = |f: FaceId| {
            let (o, n) =
                (b.face(f).surface.frame().o, b.face(f).normal(b.face(f).surface.frame().o));
            (o, n)
        };
        for round in 0..4 {
            let pull = r.direction();
            let neutral = Frame::from_z(r.direction() * (0.5 * k * r.between(0.0, 1.0)), pull);
            let angle = r.between(-0.5, 0.5);
            let some: Vec<FaceId> = ids.iter().copied().filter(|_| r.below(3) > 0).collect();
            let turn = Transform::rotate(neutral.o, pull, angle);
            // Where the plane of a drafted face meets the neutral plane it stays.
            let drafted = |(o, n): (Vec3, Vec3)| {
                let side = n.reject(pull).unit();
                let down = pull.reject(n);
                let o = o + down * ((neutral.o - o).dot(pull) / down.dot(pull));
                (o, side * libm::cos(angle) + pull * libm::sin(angle))
            };
            let (result, moves): (_, Vec<FaceId>) = if round < 2 {
                let steep = |f: &FaceId| half(*f).1.reject(pull).norm() > 0.2;
                let some: Vec<FaceId> = some.into_iter().filter(steep).collect();
                (draft(&b, &some, &neutral, pull, angle), some)
            } else {
                (move_faces(&b, &some, &turn), some)
            };
            let c = match result {
                Ok(c) => c,
                Err(DirectError::Returns(_)) => {
                    returns += 1;
                    continue;
                }
                Err(_) => {
                    refused += 1;
                    continue;
                }
            };
            let all: Vec<Half> = ids
                .iter()
                .map(|&f| {
                    let (o, n) = match half(f) {
                        x if !moves.contains(&f) => x,
                        x if round < 2 => drafted(x),
                        (o, n) => (turn.point(o), turn.dir(n)),
                    };
                    Half { n, d: n.dot(o) }
                })
                .collect();
            let v = volume(&c);
            let want = common_volume(&all, k).unwrap_or(f64::INFINITY);
            assert!(
                (v - want).abs() < 1e-6 * want + 1e-5 * k * k,
                "seed {seed}, round {round}: volume {v}, expected {want}, faces {moves:?}"
            );
            done += 1;
        }
    }
    println!("{done} edits done, {returns} would lose a face, {refused} refused for other reasons");
    assert!(done > returns && returns > 0);
}

/// Balls, rods, cones and blocks, put together at random. An inward offset
/// makes a body smaller, nothing has a negative volume, and moving the input
/// moves the output.
#[test]
fn round_bodies_keep_to_the_laws() {
    let mut wrong = Vec::new();
    for seed in seeds(400) {
        let part = || {
            let mut r = Dice::new(seed);
            let mut b = match r.below(3) {
                0 => ball(0.0, 0.0, 0.0, 10.0),
                1 => rod(0.0, 0.0, -8.0, 10.0, 16.0),
                _ => boxed([-10.0; 3], [20.0; 3]),
            };
            for _ in 0..1 + r.below(2) {
                let o = vec3(r.between(-9.0, 9.0), r.between(-9.0, 9.0), r.between(-9.0, 9.0));
                let f = Frame::from_z(o, [Vec3::X, Vec3::Y, Vec3::Z][r.below(3)]);
                let (s, h) = (r.decades(-0.5, 0.9), r.between(0.5, 3.0));
                let t = match r.below(3) {
                    0 => cylinder(&f, s, s * h),
                    1 => cone(&f, s, s * r.between(0.3, 1.5), s * h),
                    _ => sphere(&f, s),
                };
                let made = match r.below(3) {
                    0 => union(&b, &t),
                    1 => subtract(&b, &t),
                    _ => intersect(&b, &t),
                };
                match made {
                    Ok(c) if !c.is_empty() && check(&c, 1e-6).is_ok() => b = c,
                    _ => {}
                }
            }
            (b, r)
        };
        let (b, mut r) = part();
        // Turned, but close by: far away is a matter of rounding as well.
        let t = Transform::rotate(Vec3::ZERO, r.direction(), r.between(0.0, 6.0));
        let (v, moved) = (volume(&b), b.transformed(&t));
        let nth = r.below(b.face_count());
        let d = -r.between(0.0, 3.0);
        let run = |b: &Body| {
            let f = b.faces().nth(nth).unwrap().0;
            [offset_body(b, d), delete_faces(b, &[f])].map(|x| x.ok().map(|c| volume(&c)))
        };
        let both = std::panic::catch_unwind(|| (run(&b), run(&moved)));
        let why = match both {
            Err(_) => "panics".to_string(),
            Ok(([a, p], [c, q])) => {
                let small = [a, c].into_iter().flatten().any(|x| x > v * (1.0 + 1e-9));
                let sign = [a, c, p, q].into_iter().flatten().any(|x| x <= 0.0);
                let same = [(a, c), (p, q)].into_iter().all(|x| match x {
                    (Some(x), Some(y)) => (x - y).abs() < 1e-6 * (v + x.abs()),
                    _ => true,
                });
                if !small && !sign && same {
                    continue;
                }
                format!(
                    "volume {v}, offset by {d}: {a:?} and {c:?}, face {nth} gone: {p:?} and {q:?}"
                )
            }
        };
        wrong.push(format!("seed {seed}: {why}"));
    }
    assert!(wrong.is_empty(), "{} parts are wrong:\n{}", wrong.len(), wrong.join("\n"));
}
