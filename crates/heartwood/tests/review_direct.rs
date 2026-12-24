//! What a review of the direct edits found. Each test asks for the right answer
//! and fails today, so each is ignored with the fault as the reason. Run them
//! with `cargo test -p heartwood --test review_direct -- --ignored`. The report
//! is in `docs/research/review-direct.md`.
//!
//! The volumes come from formulas. Where a refusal would do as well, the test
//! says so.

use heartwood::audit::audit_body;
use heartwood::boolean::{intersect, subtract, union};
use heartwood::direct::*;
use heartwood::geom::Surface;
use heartwood::mass::volume;
use heartwood::math::poly::{Params, turning_points_of, zeros};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Point, Transform, Vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, closest_point, contains};
use heartwood::topo::{Body, FaceId, Loc, check};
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

#[test]
#[ignore = "a sliver of 13 mm3 becomes a ball of 3157 mm3 when it is offset inwards"]
fn a_sliver_does_not_become_a_ball() {
    // `Web::is_small` in events.rs reads the side of the face from the sign of
    // an area that is smaller than the error of its corners.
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
#[ignore = "deleting the lower end of a pocket takes the whole ball away and leaves the pocket inside out"]
fn the_ball_stays_when_the_end_of_a_pocket_goes() {
    // After the first way to heal fails, the second closes the end face, and
    // then `close_faces` in heal.rs takes the ball for a face without width.
    // The volume is the one that OpenCASCADE gives as well.
    let b = pocketed();
    right(delete_faces(&b, &[flat(&b)]), 4153.363_09);
}

#[test]
#[ignore = "the same edit gives the right solid in some directions and an inside out one in others"]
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
#[ignore = "deleting the outside of a hollow part returns the hollow as a solid with a negative volume"]
fn a_hollow_does_not_outlive_its_part() {
    // Nothing is touched in the result, so `verify` looks at nothing.
    let b = subtract(&boxed([0.0; 3], [10.0; 3]), &ball(5.0, 5.0, 5.0, 1.0)).unwrap();
    let outer: Vec<FaceId> = b.faces().filter(|f| f.1.surface.is_plane()).map(|f| f.0).collect();
    if let Ok(c) = delete_faces(&b, &outer) {
        assert!(volume(&c) > 0.0, "volume {}", volume(&c));
    }
}

#[test]
#[ignore = "a hollow is left alone, inside out, when the ball around it is lost in an event"]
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
#[ignore = "a cavity ends up above the part when the top and the floor of the cavity move together"]
fn a_cavity_stays_inside() {
    // `shells_stay` in verify.rs takes a shell with moved and unmoved faces for
    // safe, because it "would have run into something". At the end it does not.
    let b = subtract(&boxed([0.0; 3], [10.0; 3]), &boxed([4.0; 3], [2.0; 3])).unwrap();
    let (top, floor) = (face_at(&b, 1.0, 1.0, 10.0), face_at(&b, 5.0, 5.0, 4.0));
    right_or_refused(offset_faces(&b, &[(top, -7.0), (floor, 0.5)]), 300.0);
}

#[test]
#[ignore = "a ring thicker than its hole passes through itself, and check and audit accept it"]
fn a_ring_does_not_pass_through_itself() {
    // `offset_surface` in change.rs lets the minor radius grow past the major
    // one. The volume then counts the lens in the middle twice.
    let b = torus(&Frame::WORLD, 10.0, 3.0);
    for d in [7.1, 8.0, 20.0] {
        assert!(offset_body(&b, d).is_err(), "offset by {d}");
        assert!(shell(&b, -d, &[]).is_err(), "shell of {d}");
    }
}

#[test]
#[ignore = "a knob comes loose as a ball that floats above the plate"]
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
#[ignore = "panics with `a live face has a surface` when a round dimple fills up"]
fn a_dimple_fills_up() {
    // The rest of the ball stays as a hollow of its own after its rim closed.
    // Nobody looks whether it shrinks away before the end of the edit.
    let b = subtract(&boxed([0.0; 3], [10.0, 10.0, 5.0]), &ball(5.0, 5.0, 5.5, 1.0)).unwrap();
    right_or_refused(offset_body(&b, 1.1), 12.2 * 12.2 * 7.2);
}

#[test]
#[ignore = "panics with `a live face has a surface` when a knob shrinks away"]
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
#[ignore = "refused as `nothing would be left` although the whole ball is left"]
fn a_pocket_at_the_side_of_a_ball_closes() {
    let whole = ball(0.0, 0.0, 0.0, 10.0);
    let b = subtract(&whole, &rod(10.5, 0.0, 0.0, 1.0, 20.0)).unwrap();
    right(offset_faces(&b, &[(flat(&b), 4.0)]), BALL);
}

#[test]
#[ignore = "refused as `come apart` when a groove along the side of a ball leaves it"]
fn a_groove_at_the_side_of_a_ball_closes() {
    let whole = ball(0.0, 0.0, 0.0, 10.0);
    let b = subtract(&whole, &rod(10.5, 0.0, -20.0, 1.0, 40.0)).unwrap();
    right(offset_faces(&b, &[(wall(&b), 0.6)]), BALL);
}

#[test]
#[ignore = "refused as `Torn`: an outer wall that fills a narrow hole, with the top open"]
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
#[ignore = "refused far from the origin, because the way of a turn leads around the origin"]
fn a_face_turns_the_same_way_everywhere() {
    // `Motion::at` in change.rs. The repair of the turning line of drafts has to
    // reach `move_faces` as well.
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
#[ignore = "faces go out to 1e300 mm, although bodies have to lie within 10 km"]
fn bodies_stay_within_ten_kilometres() {
    let b = boxed([0.0; 3], [10.0; 3]);
    assert!(offset_body(&b, 1e8).is_err());
    assert!(offset_faces(&b, &[(flat(&b), 1e300)]).is_err());
}

#[test]
#[ignore = "a frame whose z axis is not a unit vector gives an unsound body"]
fn a_plane_needs_a_unit_normal() {
    let b = boxed([0.0; 3], [10.0; 3]);
    let top = face_at(&b, 1.0, 1.0, 10.0);
    let long = Frame { z: vec3(0.0, 0.0, 2.0), ..Frame::WORLD.at(vec3(0.0, 0.0, 14.0)) };
    right_or_refused(replace_surfaces(&b, &[(top, Surface::Plane(long))]), 1400.0);
}

// The change in math/poly.rs.

#[test]
#[ignore = "waves up to ten thousand times the allowed error count as rounding"]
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

// Laws that hold today and had no test. They are not ignored.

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
