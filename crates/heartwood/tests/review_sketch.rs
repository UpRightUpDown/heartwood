//! Findings of the review of sketches, offsets in the plane and booleans of profiles.
//!
//! Each test that fails is marked with what is wrong. `docs/research/review-sketch.md`
//! has the causes and the proposed repairs.

use heartwood::math::Frame;
use heartwood::sketch::*;
use heartwood::sweep::{Profile, Shape};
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

/// How far the arcs of a profile are from the circle around the origin with this radius.
fn off_circle(p: &Profile, radius: f64) -> f64 {
    let mut worst = 0.0f64;
    for s in p.wires().flat_map(|w| w.0) {
        if let Shape::Arc { c, r, .. } = s.shape {
            worst = worst.max(c.norm() + (r - radius).abs());
        }
    }
    worst
}

#[test]
#[ignore = "two arcs of one circle are joined with a centre that is 0.0002 mm away"]
fn a_circle_stays_in_place_when_a_corner_pokes_into_it() {
    // The corner of a triangle reaches 1.3e-7 into a circle with a radius of 500.
    let mut s = Sketch::on(W);
    s.circle((0.0, 0.0), 500.0);
    let (sn, cs) = (0.6, 0.8);
    let at = |x: f64, y: f64| (x * cs - y * sn, x * sn + y * cs);
    let c = [at(500.0 - 1.3e-7, 0.0), at(1000.0, 700.0), at(1000.0, -700.0)];
    for i in 0..3 {
        s.line(c[i], c[(i + 1) % 3]);
    }
    let off = off_circle(&s.regions().unwrap().joined().unwrap(), 500.0);
    assert!(off < 1e-6, "{off}");
}

#[test]
#[ignore = "an ellipse vanishes, because a piece of 2e-7 mm of it counts as all of it"]
fn an_ellipse_beside_the_corner_of_a_rectangle_stays() {
    let a = Profile::on(W).ellipse((0.0, 0.0), (3.0, 4.0), 0.0).build().unwrap();
    let c = [(3.0, 2e-7), (9.0, 2e-7), (9.0, 1.0), (3.0, 1.0)];
    let b = Profile::on(W).polygon(&c).build().unwrap();
    let both = combine(&a, &b, Combine::Union).unwrap().unwrap();
    close(&[both.area()], &[12.0 * PI + 6.0], 1e-5);
}

#[test]
#[ignore = "a line that touches an ellipse comes back bent by a millimetre"]
fn a_line_that_touches_an_ellipse_stays_straight() {
    let mut s = Sketch::on(W);
    s.ellipse((0.0, 0.0), (5.0, 2.0), 0.0);
    s.line((-5.0, 2.0 - 3.4693912955952766e-8), (5.0, 2.0 + 3.821519145165343e-8));
    let r = s.regions().unwrap();
    for p in r.pieces().filter(|p| p.from.iter().any(|f| f.curve == 1)) {
        for q in [p.segment.a, p.segment.b] {
            assert!((q.y - 2.0).abs() < 1e-6, "{q:?}");
        }
    }
}

#[test]
#[ignore = "two circles that differ by 1e-7 mm give a profile with a negative area"]
fn a_hole_is_not_put_between_two_circles_that_are_nearly_one() {
    // Circles whose centres are 1.3e-7 apart. The hole lies in both. A place just left
    // of it is in the sliver between them, if the two are ordered by where they are.
    let mut d = Profile::on(W);
    d.circle((0.0, 0.0), 4500.000000043256).circle((0.0, 0.0), 2250.0);
    let a = d.build().unwrap();
    let b = Profile::on(W).circle((-1.3e-7, 0.0), 4499.9999999566935).build().unwrap();
    let left = combine(&a, &b, Combine::Subtract).unwrap().map_or(0.0, |p| p.area());
    assert!((0.0..0.01).contains(&left), "{left}");
}

#[test]
#[ignore = "a profile that grows vanishes when an arc in it gets a radius of 1e-7"]
fn a_profile_that_grows_does_not_vanish() {
    let mut d = Profile::on(W);
    d.move_to((0.0, 0.0)).line_to((-3.0, 0.0)).line_to((-3.0, -2.0));
    d.arc_to((-2.0, -2.0), (-1.0, -2.0), heartwood::sweep::Turn::Right).close();
    let p = d.build().unwrap();
    assert!(offset(&p, 1.0 - 0.8e-7).unwrap().is_some());
}

#[test]
#[ignore = "pieces of 1e-7 are sorted wrongly around their node, and two corners go missing"]
fn two_offsets_give_the_same_as_one() {
    // An L whose upper arm is 20 wide and closes when it shrinks by 10.
    let (sn, cs) = (0.644217687237691, 0.7648421872844885);
    let c = [(0.0, 6.0), (1.0, 6.0), (1.0, 0.0), (7.0, 0.0), (7.0, 8.0), (0.0, 8.0)];
    let c = c.map(|(x, y): (f64, f64)| (10.0 * (x * cs - y * sn), 10.0 * (x * sn + y * cs)));
    let p = Profile::on(W).polygon(&c).build().unwrap();
    let half = offset(&p, -5.000000025).unwrap().unwrap();
    let twice = offset(&half, -5.000000025).unwrap().unwrap().area();
    let once = offset(&p, -10.00000005).unwrap().unwrap().area();
    close(&[twice], &[once], 1e-3);
}

/// Short lines that end over a long one, each within the tolerance of the piece that
/// the ends before it have bent.
fn whiskers(s: &mut Sketch, count: usize) {
    let (mut p, mut q) = ((0.0f64, 0.0f64), (100.0f64, 0.0f64));
    for _ in 0..count {
        let m = (0.5 * (p.0 + q.0), 0.5 * (p.1 + q.1) + 0.95e-7);
        *(if p.1 < q.1 { &mut p } else { &mut q }) = m;
        s.line(m, (m.0, 5.0));
    }
}

#[test]
#[ignore = "twelve ends near a line are refused, and the error names a line far away"]
fn every_end_near_a_line_may_need_a_round() {
    let mut s = Sketch::on(W);
    let other = s.line((0.0, -50.0), (1.0, -50.0));
    s.line((0.0, 0.0), (100.0, 0.0));
    whiskers(&mut s, 12);
    let error = s.regions().err();
    assert_ne!(error, Some(SketchError::Unsettled(other)));
    assert_eq!(error, None);
}

#[test]
#[ignore = "an ellipse that is thin and shrinks to nothing is refused"]
fn a_thin_ellipse_vanishes() {
    let p = Profile::on(W).ellipse((0.0, 0.0), (500.0, 5.0), 0.0).build().unwrap();
    assert!(offset(&p, -400.0).unwrap().is_none());
}

#[test]
#[ignore = "errors of an offset count the pieces of the moved path, not the segments"]
fn errors_of_an_offset_name_a_segment_of_the_profile() {
    let (l, r) = (9_999_990.0, 9_999_999.0);
    let p = Profile::on(W).polygon(&[(l, 10.0), (l, 0.0), (r, 0.0), (r, 10.0)]).build().unwrap();
    // The side on the right, segment 2, comes to lie too far out, and so do its corners.
    let Err(SketchError::Curve(k, Fault::TooFar)) = offset(&p, 2.0) else { panic!() };
    assert!(k == 1 || k == 2, "{k}");
}

#[test]
#[ignore = "segments of both profiles have the same names after a boolean"]
fn a_boolean_tells_the_segments_of_both_profiles_apart() {
    let square = |x: f64| Profile::on(W).rectangle((x, x), (x + 4.0, x + 4.0)).build().unwrap();
    let both = combine(&square(0.0), &square(2.0), Combine::Union).unwrap().unwrap();
    let mut names: Vec<_> =
        both.wires().flat_map(|w| w.0).map(|s| (s.id.wire, s.id.segment)).collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    // Two sides of each square are whole, and two are cut to one piece each.
    assert_eq!((count, names.len()), (8, 8));
}

/// A generator of its own, so that nothing here depends on the audit.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// A multiple of one half below `n` halves.
    fn half(&mut self, n: u64) -> f64 {
        (self.next() % n) as f64 * 0.5
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
#[ignore = "of 20,000 drawings of rectangles, circles and rings on a grid, 70 have wrong areas"]
fn rectangles_and_rings_on_a_grid_cover_what_they_should() {
    // Every region lies in some of the shapes. Its area counted as often adds up to the
    // areas of the shapes.
    let mut wrong = Vec::new();
    for seed in 0..20_000 {
        let mut dice = Dice(seed << 32);
        let mut s = Sketch::on(W);
        // Half sizes for a box, or a radius and zero.
        let mut shapes: Vec<(f64, f64, f64, f64)> = Vec::new();
        for _ in 0..2 + dice.next() % 5 {
            let (x, y) = (dice.half(31), dice.half(31));
            let (a, b) = (0.5 + dice.half(8), 0.5 + dice.half(8));
            match dice.next() % 3 {
                0 => {
                    rectangle(&mut s, (x - a, y - b), (x + a, y + b));
                    shapes.push((x, y, a, b));
                }
                1 => {
                    s.circle((x, y), a);
                    shapes.push((x, y, a, 0.0));
                }
                _ => {
                    s.circle((x, y), a);
                    s.circle((x, y), 0.5 * a);
                    shapes.extend([(x, y, a, 0.0), (x, y, 0.5 * a, 0.0)]);
                }
            }
        }
        let r = s.regions().unwrap();
        let pieces: Vec<Piece> = r.pieces().collect();
        let mut sum = 0.0;
        for i in 0..r.len() {
            // A place beside the middle of the longest straight or round side.
            let long = |k: usize| match pieces[k].segment.shape {
                Shape::Arc { r, sweep, .. } => r * sweep.abs(),
                _ => (pieces[k].segment.a - pieces[k].segment.b).norm(),
            };
            let around = r.boundary(i);
            let &(k, left) = around.iter().max_by(|a, b| long(a.0).total_cmp(&long(b.0))).unwrap();
            let g = pieces[k].segment;
            let side = if left { 1e-6 } else { -1e-6 };
            let (x, y) = match g.shape {
                Shape::Arc { c, sweep, .. } => {
                    let (sn, cs) = (0.5 * sweep).sin_cos();
                    let d = g.a - c;
                    let k = 1.0 - side * sweep.signum() / d.norm();
                    (c.x + (d.x * cs - d.y * sn) * k, c.y + (d.x * sn + d.y * cs) * k)
                }
                _ => {
                    let (m, d) = (g.a.lerp(g.b, 0.5), g.b - g.a);
                    (m.x - d.y * side / d.norm(), m.y + d.x * side / d.norm())
                }
            };
            let cover = shapes.iter().filter(|s| {
                let (u, v) = (x - s.0, y - s.1);
                if s.3 == 0.0 { u.hypot(v) < s.2 } else { u.abs() < s.2 && v.abs() < s.3 }
            });
            sum += cover.count() as f64 * r.area(i);
        }
        let area =
            |s: &(f64, f64, f64, f64)| if s.3 == 0.0 { PI * s.2 * s.2 } else { 4.0 * s.2 * s.3 };
        let want: f64 = shapes.iter().map(area).sum();
        if (sum - want).abs() > 1e-3 {
            wrong.push((seed, sum, want));
        }
    }
    assert!(wrong.is_empty(), "{} are wrong, the first {:?}", wrong.len(), wrong[0]);
}

/// Growing in two steps gives the same as growing in one, and so does shrinking. No
/// other program is needed to say so.
#[test]
fn two_steps_go_as_far_as_one() {
    let mut dice = Dice(20);
    let mut count = 0;
    for round in 0..400 {
        // A star of lines and arcs, turned by any angle.
        let n = 3 + (dice.next() % 9) as usize;
        let corner: Vec<(f64, f64)> = (0..n)
            .map(|k| {
                let (sn, cs) = ((k as f64 + 0.7 * dice.unit()) * 2.0 * PI / n as f64).sin_cos();
                let r = 1.0 + 4.0 * dice.unit();
                (r * cs, r * sn)
            })
            .collect();
        let mut d = Profile::on(W);
        d.move_to(corner[0]);
        for k in 1..=n {
            let (a, b) = (corner[k - 1], corner[k % n]);
            let h = 0.4 * (dice.unit() - 0.5);
            let m = (0.5 * (a.0 + b.0) - (b.1 - a.1) * h, 0.5 * (a.1 + b.1) + (b.0 - a.0) * h);
            if dice.next() % 2 == 0 {
                d.line_to(b)
            } else {
                d.arc_through(m, b)
            };
        }
        let Ok(p) = d.close().build() else { continue };
        for way in [3.0 * dice.unit(), -1.5 * dice.unit()] {
            let first = way * (0.1 + 0.8 * dice.unit());
            let area = |p: Option<Profile>| p.map_or(0.0, |p| p.area());
            let once = area(offset(&p, way).unwrap());
            let half = offset(&p, first).unwrap();
            let twice = area(half.and_then(|q| offset(&q, way - first).unwrap()));
            assert!((once - twice).abs() < 1e-4, "{round} by {way}: {once} {twice}");
            count += 1;
        }
    }
    assert!(count > 500, "{count}");
}
