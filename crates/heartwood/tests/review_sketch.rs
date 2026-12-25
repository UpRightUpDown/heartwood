//! Findings of the review of sketches, offsets in the plane and booleans of profiles.
//!
//! Each test that fails is marked with what is wrong. `docs/research/review-sketch.md`
//! has the causes and the proposed repairs.

use heartwood::math::Frame;
use heartwood::sketch::*;
use heartwood::sweep::Profile;
use std::f64::consts::PI;

const W: Frame = Frame::WORLD;

fn rectangle(s: &mut Sketch, a: (f64, f64), b: (f64, f64)) {
    s.line(a, (b.0, a.1));
    s.line((b.0, a.1), b);
    s.line(b, (a.0, b.1));
    s.line((a.0, b.1), a);
}

fn areas(r: &Regions) -> Vec<f64> {
    let mut a: Vec<f64> = (0..r.len()).map(|i| r.area(i)).collect();
    a.sort_by(f64::total_cmp);
    a
}

#[track_caller]
fn close(got: &[f64], want: &[f64], tolerance: f64) {
    let same = got.len() == want.len();
    assert!(
        same && got.iter().zip(want).all(|(g, w)| (g - w).abs() <= tolerance),
        "{got:?} for {want:?}"
    );
}

#[test]
#[ignore = "a ring that touches the side of a block loses its hole, without an error"]
fn a_ring_beside_a_block_keeps_its_hole() {
    let mut s = Sketch::on(W);
    rectangle(&mut s, (-5.0, 0.0), (0.0, 10.0));
    s.circle((1.0, 3.0), 1.0);
    s.circle((1.0, 3.0), 0.5);
    let r = s.regions().unwrap();
    close(&areas(&r), &[0.25 * PI, 0.75 * PI, 50.0], 1e-9);
}

#[test]
#[ignore = "the middle of a circle that touches a line on its left is said to be outside"]
fn the_middle_of_a_circle_beside_a_block_is_inside() {
    let mut s = Sketch::on(W);
    rectangle(&mut s, (-5.0, 0.0), (0.0, 10.0));
    s.circle((1.0, 3.0), 1.0);
    let r = s.regions().unwrap();
    assert_eq!(r.at((1.0, 3.0)), r.at((1.0, 3.01)));
}

#[test]
#[ignore = "a point beside a triangle, level with a thin corner of it, is said to be inside"]
fn a_point_level_with_a_thin_corner_is_outside() {
    let mut s = Sketch::on(W);
    let c = [(13.2, -7.18), (13.115, -7.3), (13.16, -7.255)];
    for i in 0..3 {
        s.line(c[i], c[(i + 1) % 3]);
    }
    assert_eq!(s.regions().unwrap().at((13.3, -7.3)), Place::Outside);
}

#[test]
#[ignore = "an offset loses one of its two parts, 78 percent of the area, without an error"]
fn an_offset_that_splits_keeps_both_parts() {
    let c = [(0.0, 0.0), (6.0, 0.0), (6.0, 1.0), (12.0, 1.0), (15.0, 9.0), (8.0, 4.0), (4.0, 4.0)];
    let area = |x: f64, y: f64| {
        let c = c.map(|p| (p.0 + x, p.1 + y));
        offset(&Profile::on(W).polygon(&c).build().unwrap(), -1.5).unwrap().unwrap().area()
    };
    close(&[area(1000.0, 1000.0)], &[area(0.0, 0.0)], 1e-6);
}

#[test]
#[ignore = "an arc of radius 1e-7 is left out, the path stays open, and nothing is left of a profile"]
fn an_arc_that_nearly_vanishes_does_not_take_the_profile_with_it() {
    // A half circle of radius 1 on a block that is 3 wide. All points of the block more
    // than 1 from its boundary are left, whether the arc is a little larger or not.
    let mut d = Profile::on(W);
    d.move_to((0.0, 0.0)).arc_to((0.0, 1.0), (0.0, 2.0), heartwood::sweep::Turn::Left);
    d.line_to((-8.0, 4.0)).line_to((-8.0, -2.0)).close();
    let p = d.build().unwrap();
    let area = |d: f64| offset(&p, d).unwrap().map_or(0.0, |q| q.area());
    close(&[area(-1.0 + 0.8e-7)], &[area(-1.0 + 3e-7)], 1e-5);
}
