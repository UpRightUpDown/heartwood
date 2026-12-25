//! What a boolean takes over from its operands has to be what it would work out.

use heartwood::Body;
use heartwood::boolean::{intersect, subtract, subtract_all, union, union_all};
use heartwood::mass::volume;
use heartwood::math::{Frame, Transform, vec::vec3};
use heartwood::primitives::{block, cylinder};
use heartwood::topo::check;
use std::f64::consts::PI;

/// At the origin, turned, and turned far away.
fn places() -> [Transform; 3] {
    let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(0.3, -0.5, 0.8), 0.83);
    [Transform::IDENTITY, turn, Transform::translate(vec3(4e5, -3e5, 1e5)).after(&turn)]
}

/// A row of pins with radius `r`, `n` by `n` of them, and `h` high.
fn pins(n: usize, r: f64, z: f64, h: f64, t: &Transform) -> Vec<Body> {
    let at = |i: usize| vec3(10.0 * (i / n) as f64 + 5.0, 10.0 * (i % n) as f64 + 5.0, z);
    (0..n * n).map(|i| cylinder(&Frame::WORLD.at(at(i)), r, h).transformed(t)).collect()
}

fn plate(n: usize, t: &Transform) -> Body {
    block(&Frame::WORLD, vec3(10.0 * n as f64, 10.0 * n as f64, 5.0)).transformed(t)
}

/// A moved copy knows nothing about its faces yet, and this one has not moved.
fn boxes_are_right(b: &Body) {
    let fresh = b.transformed(&Transform::IDENTITY);
    for (f, _) in b.faces() {
        assert_eq!(b.face_bbox(f), fresh.face_bbox(f), "face {}", f.0);
    }
    assert_eq!(b.bbox(), fresh.bbox());
}

#[test]
fn the_box_of_a_face_is_right_after_every_cut() {
    for t in places() {
        let mut b = plate(3, &t);
        // Holes, then slots that cut the border and the holes, then a boss.
        for p in pins(3, 3.0, -1.0, 7.0, &t) {
            b = subtract(&b, &p).unwrap();
            boxes_are_right(&b);
        }
        for (x, y) in [(-1.0, 4.0), (25.0, 12.0), (12.0, 25.0)] {
            let slot =
                block(&Frame::WORLD.at(vec3(x, y, 3.0)), vec3(8.0, 2.0, 4.0)).transformed(&t);
            b = subtract(&b, &slot).unwrap();
            boxes_are_right(&b);
        }
        let boss = cylinder(&Frame::WORLD.at(vec3(10.0, 10.0, 5.0)), 0.5, 2.0).transformed(&t);
        for both in [union(&b, &boss).unwrap(), union(&boss, &b).unwrap()] {
            boxes_are_right(&both);
            check(&both, 1e-6).unwrap();
        }
        boxes_are_right(&intersect(&b, &plate(2, &t)).unwrap());
    }
}

/// Every ring of a plug runs along a ring of its hole, and each has to find its own.
#[test]
fn plugs_fill_the_holes_they_came_from() {
    for t in places() {
        let n = 6;
        let whole = plate(n, &t);
        let drilled = subtract_all(&whole, &pins(n, 3.0, -1.0, 7.0, &t)).unwrap();
        let volume_of = |r: f64| 5.0 * (100.0 - PI * r * r) * (n * n) as f64;
        assert!((volume(&drilled) / volume_of(3.0) - 1.0).abs() < 1e-9);
        let plugs = union_all(&pins(n, 3.0, 0.0, 5.0, &t)).unwrap();
        for full in [union(&drilled, &plugs).unwrap(), union(&plugs, &drilled).unwrap()] {
            assert_eq!(full.face_count(), 6);
            assert!((volume(&full) / volume_of(0.0) - 1.0).abs() < 1e-9);
        }
        // Tubes leave a hole in each, with one ring beside another.
        let bores = subtract_all(&plugs, &pins(n, 2.0, -1.0, 7.0, &t)).unwrap();
        for part in [union(&drilled, &bores).unwrap(), union(&bores, &drilled).unwrap()] {
            check(&part, 1e-6).unwrap();
            assert_eq!(part.face_count(), 6 + n * n);
            assert!((volume(&part) / volume_of(2.0) - 1.0).abs() < 1e-9);
        }
    }
}
