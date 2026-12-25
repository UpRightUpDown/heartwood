//! Bends, straight pipes and balls that share a tube: their faces touch along a
//! whole circle, and pass through each other where the pieces overlap.

use heartwood::boolean::{intersect, subtract, union};
use heartwood::mass::volume;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::{block_between, cylinder, sphere, torus};
use heartwood::topo::{Body, check};
use std::f64::consts::PI;

const BEND: f64 = 2.0 * PI * PI;

/// A quarter of a ring, from the direction of `x` to that of `y`.
fn bend() -> Body {
    let quarter = block_between(vec3(0.0, 0.0, -3.0), vec3(9.0, 9.0, 3.0));
    intersect(&torus(&Frame::WORLD, 4.0, 1.0), &quarter).unwrap()
}

#[track_caller]
fn expect(b: &Body, faces: usize, v: f64) {
    check(b, 1e-6).unwrap();
    assert!((volume(b) - v).abs() < 1e-8, "volume {}, expected {v}", volume(b));
    assert_eq!(b.face_count(), faces, "faces");
}

#[test]
fn a_bend_and_a_straight_pipe() {
    let e = bend();
    let pipe = |h: f64| cylinder(&Frame::from_z(vec3(4.0, -5.0, 0.0), Vec3::Y), 1.0, h);
    expect(&e, 3, BEND);
    // End to end.
    expect(&union(&e, &pipe(5.0)).unwrap(), 4, BEND + 5.0 * PI);
    expect(&union(&pipe(5.0), &e).unwrap(), 4, BEND + 5.0 * PI);
    // The pipe reaches into the bend.
    for h in [5.2, 6.0, 7.5] {
        let p = pipe(h);
        let both = volume(&intersect(&e, &p).unwrap());
        assert!(both > 0.0 && both < (h - 5.0) * PI);
        expect(&intersect(&e, &p).unwrap(), 4, both);
        expect(&union(&e, &p).unwrap(), 5, BEND + h * PI - both);
        expect(&subtract(&e, &p).unwrap(), 4, BEND - both);
        expect(&subtract(&p, &e).unwrap(), 6, h * PI - both);
    }
}

#[test]
fn two_bends() {
    let e = bend();
    let before = block_between(vec3(-20.0, -20.0, -20.0), vec3(20.0, 0.0, 20.0));
    let r = 8f64.sqrt();
    let turned = [
        // Left then right, then twice out of the plane.
        Frame::WORLD.at(vec3(8.0, 0.0, 0.0)),
        Frame::from_z(vec3(4.0, 0.0, 4.0), Vec3::X),
        Frame::from_z(vec3(4.0 + r, 0.0, r), vec3(1.0, 0.0, -1.0)),
    ];
    for f in turned {
        let ring = torus(&f, 4.0, 1.0);
        let next = intersect(&ring, &before).unwrap();
        expect(&union(&e, &next).unwrap(), 4, BEND + volume(&next));
        // The rest of the ring reaches back through the first bend.
        let both = intersect(&e, &ring).unwrap();
        expect(&both, 3, volume(&both));
        expect(&union(&e, &ring).unwrap(), 3, 5.0 * BEND - volume(&both));
    }
    let ring = torus(&Frame::WORLD, 4.0, 1.0);
    expect(&union(&e, &ring).unwrap(), 1, 4.0 * BEND);
}

#[test]
fn a_ball_at_the_end() {
    let e = bend();
    let ball = sphere(&Frame::WORLD.at(vec3(4.0, 0.0, 0.0)), 1.0);
    expect(&union(&e, &ball).unwrap(), 3, BEND + 2.0 / 3.0 * PI);
    expect(&intersect(&e, &ball).unwrap(), 2, 2.0 / 3.0 * PI);
}
