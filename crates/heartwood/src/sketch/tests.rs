//! Regions against closed forms, against each other, and as solids.

use super::*;
use crate::audit::{Rng, audit_body};
use crate::mass::volume;
use crate::math::{Vec3, sq};
use crate::sweep::extrude;
use crate::sweep::profile::dist;
use crate::topo::check;
use std::f64::consts::{PI, TAU};

const W: Frame = Frame::WORLD;

/// A turn about the origin and a shift.
#[derive(Clone, Copy)]
struct Move {
    x: Vec2,
    o: Vec2,
}

impl Move {
    fn new(angle: f64, o: (f64, f64)) -> Move {
        let (s, c) = sin_cos(angle);
        Move { x: vec2(c, s), o: o.into() }
    }
    fn at(&self, x: f64, y: f64) -> Vec2 {
        self.o + self.x * x + perp(self.x) * y
    }
    fn angle(&self) -> f64 {
        crate::math::atan2(self.x.y, self.x.x)
    }
}

fn moves() -> [Move; 5] {
    [
        Move::new(0.0, (0.0, 0.0)),
        Move::new(0.7, (0.0, 0.0)),
        Move::new(2.9, (13.0, -7.0)),
        Move::new(PI / 2.0, (-3e3, 5e3)),
        Move::new(-1.234, (4e5, 7e5)),
    ]
}

/// Areas of all regions, sorted.
fn areas(r: &Regions) -> Vec<f64> {
    let mut a: Vec<f64> = (0..r.len()).map(|i| r.area(i)).collect();
    a.sort_by(f64::total_cmp);
    a
}

#[track_caller]
fn expect(s: &Sketch, areas_wanted: &[f64], loose: usize, tol: f64) -> Regions {
    let r = s.regions().unwrap();
    let got = areas(&r);
    let mut want = areas_wanted.to_vec();
    want.sort_by(f64::total_cmp);
    assert_eq!(got.len(), want.len(), "{got:?} for {want:?}");
    for (g, w) in got.iter().zip(&want) {
        assert!((g - w).abs() <= tol * w.max(1.0), "{got:?} for {want:?}");
    }
    assert_eq!(r.loose().count(), loose, "loose pieces");
    solid(&r);
    r
}

/// Extrudes every region and lets `check`, the audit and the volume judge it.
#[track_caller]
fn solid(r: &Regions) {
    for i in 0..r.len() {
        let p = r.profile(i).unwrap();
        let a = r.area(i);
        assert!((p.area() - a).abs() <= 1e-9 * a.max(1.0) + 1e-9, "{} for {a}", p.area());
        let body = extrude(&p, Vec3::Z * 2.0).unwrap();
        check(&body, crate::TOL).unwrap();
        let v = volume(&body);
        assert!((v - 2.0 * a).abs() <= 1e-7 * a.max(1.0), "{v} for {}", 2.0 * a);
    }
}

/// Lens of two circles with radii r and s at the distance d.
fn lens(r: f64, s: f64, d: f64) -> f64 {
    let a = |r: f64, s: f64| {
        let k = (d * d + r * r - s * s) / (2.0 * d);
        r * r * libm::acos(k / r) - k * (r * r - k * k).sqrt()
    };
    a(r, s) + a(s, r)
}

#[test]
fn lines_that_run_over_at_the_corners_give_one_rectangle() {
    for m in moves() {
        let mut s = Sketch::on(W);
        s.line(m.at(-1.0, 0.0), m.at(11.0, 0.0));
        s.line(m.at(10.0, -1.0), m.at(10.0, 6.0));
        s.line(m.at(11.0, 5.0), m.at(-1.0, 5.0));
        s.line(m.at(0.0, 6.0), m.at(0.0, -1.0));
        let r = expect(&s, &[50.0], 8, 1e-9);
        assert_eq!(r.at(m.at(1.0, 1.0)), Place::Region(0));
        assert_eq!(r.at(m.at(-0.5, 1.0)), Place::Outside);
        assert!(matches!(r.at(m.at(0.0, 1.0)), Place::Piece(_)));
        assert_eq!(r.profile(0).unwrap().wires().next().unwrap().0.len(), 4);
    }
}

#[test]
fn two_circles_give_a_lens_and_two_moons() {
    let l = lens(3.0, 2.0, 4.0);
    for m in moves() {
        let mut s = Sketch::on(W);
        s.circle(m.at(0.0, 0.0), 3.0);
        s.circle(m.at(4.0, 0.0), 2.0);
        let r = expect(&s, &[l, 9.0 * PI - l, 4.0 * PI - l], 0, 1e-9);
        let all = r.joined().unwrap();
        assert!((all.area() - (13.0 * PI - l)).abs() < 1e-8);
        assert_eq!(all.wires().next().unwrap().0.len(), 2);
    }
}

#[test]
fn circles_that_touch_share_one_point() {
    for m in moves() {
        // From outside, and from inside.
        let mut s = Sketch::on(W);
        s.circle(m.at(0.0, 0.0), 3.0);
        s.circle(m.at(5.0, 0.0), 2.0);
        let r = expect(&s, &[9.0 * PI, 4.0 * PI], 0, 1e-8);
        // Where the first circle starts is where they touch, in two of the places.
        assert!(r.points().len() <= 3);
        let mut s = Sketch::on(W);
        s.circle(m.at(0.0, 0.0), 3.0);
        s.circle(m.at(1.0, 0.0), 2.0);
        let r = expect(&s, &[5.0 * PI, 4.0 * PI], 0, 1e-8);
        let Place::Region(moon) = r.at(m.at(-2.0, 0.0)) else { panic!() };
        // An outer circle and a hole, both whole.
        let p = r.profile(moon).unwrap();
        assert_eq!(
            p.wires().map(|w| (w.0.len(), w.1)).collect::<Vec<_>>(),
            [(1, false), (1, true)]
        );
    }
}

#[test]
fn a_tangent_line_closes_a_corner_of_a_circle() {
    for m in moves() {
        let mut s = Sketch::on(W);
        s.circle(m.at(0.0, 0.0), 1.0);
        s.line(m.at(-2.0, -1.0), m.at(1.0, -1.0));
        s.line(m.at(1.0, -1.0), m.at(1.0, 2.0));
        expect(&s, &[PI, 1.0 - PI / 4.0], 2, 1e-8);
    }
}

#[test]
fn many_lines_through_one_point_have_one_node() {
    for m in moves() {
        let mut s = Sketch::on(W);
        for k in 0..6 {
            let (y, x) = sin_cos(PI * k as f64 / 6.0 + 0.1);
            s.line(m.at(-3.0 * x, -3.0 * y), m.at(3.0 * x, 3.0 * y));
        }
        s.circle(m.at(0.0, 0.0), 2.0);
        let r = expect(&s, &[4.0 * PI / 12.0; 12], 12, 1e-8);
        // The middle, 12 on the circle, its start and the 12 ends.
        assert_eq!(r.points().len(), 26);
    }
}

#[test]
fn overlaps_become_one_piece_with_several_sources() {
    for m in moves() {
        let mut s = Sketch::on(W);
        // Two rectangles with a common side, one of them longer.
        for r in [[0.0, 0.0, 4.0, 3.0], [4.0, 1.0, 6.0, 5.0]] {
            let c = [m.at(r[0], r[1]), m.at(r[2], r[1]), m.at(r[2], r[3]), m.at(r[0], r[3])];
            for i in 0..4 {
                s.line(c[i], c[(i + 1) % 4]);
            }
        }
        let r = expect(&s, &[12.0, 8.0], 0, 1e-9);
        assert_eq!(r.pieces().filter(|p| p.from.len() == 2).count(), 1);
        assert!((r.joined().unwrap().area() - 20.0).abs() < 1e-8);
        // One circle three times, in part as arcs.
        let mut s = Sketch::on(W);
        s.circle(m.at(0.0, 0.0), 2.0);
        s.arc_around(m.at(0.0, 0.0), m.at(2.0, 0.0), m.at(0.0, 2.0), Turn::Left);
        s.arc_around(m.at(0.0, 0.0), m.at(0.0, 2.0), m.at(0.0, -2.0), Turn::Left);
        s.arc_around(m.at(0.0, 0.0), m.at(0.0, 2.0), m.at(2.0, 0.0), Turn::Right);
        let r = expect(&s, &[4.0 * PI], 0, 1e-8);
        assert_eq!(r.profile(0).unwrap().wires().next().unwrap().0.len(), 1);
    }
}

#[test]
fn a_spline_and_a_part_of_it_are_one_curve() {
    for m in moves() {
        let pts = [m.at(0.0, 0.0), m.at(2.0, 1.5), m.at(4.0, 0.5), m.at(6.0, 2.0)];
        let mut s = Sketch::on(W);
        s.spline(&pts);
        let c = {
            let crate::sweep::Shape::Spline(c) = &s.segs[0].shape else { panic!() };
            c.clone()
        };
        let (a, b) = c.domain();
        s.curve(&c.trimmed(a + 0.3 * (b - a), a + 0.8 * (b - a)).unwrap().reversed());
        s.line(pts[0], m.at(3.0, -4.0));
        s.line(m.at(3.0, -4.0), pts[3]);
        let r = s.regions().unwrap();
        assert_eq!(r.pieces().filter(|p| p.from.len() == 2).count(), 1, "one shared piece");
        assert!(r.pieces().any(|p| p.from.len() == 2 && p.from[0].forward != p.from[1].forward));
        solid(&r);
    }
}

#[test]
fn ends_within_the_tolerance_are_joined_and_others_are_gaps() {
    for m in &moves()[..4] {
        for (miss, regions, gaps) in [
            (0.9e-7, 1, 0),
            (-0.9e-7, 1, 0),
            (1.2e-7, 0, 1),
            (-1.2e-7, 1, 0),
            (1e-3, 0, 1),
            (0.02, 0, 0),
        ] {
            let mut s = Sketch::on(W);
            s.line(m.at(0.0, 0.0), m.at(4.0, 0.0));
            // Short of the first line by `miss`.
            s.line(m.at(3.0, 2.0), m.at(3.0, miss));
            s.line(m.at(3.0, 2.0), m.at(0.0, 0.0));
            let r = s.regions().unwrap();
            assert_eq!((r.len(), r.gaps().len()), (regions, gaps), "missed by {miss}");
            if let [g] = r.gaps() {
                assert!((g.size - miss).abs() < 1e-9 && !g.closed && !g.at_start);
                assert_eq!((g.curve, g.other, g.other_end), (1, 0, None));
                assert!(g.from.lerp(m.at(3.0, miss), 1.0).norm() > 0.0);
                let shut = s.regions_with(&Options { report: 0.01, close: 0.01 }).unwrap();
                assert_eq!((shut.len(), shut.gaps().len()), (1, 1));
                assert!(shut.gaps()[0].closed && (shut.area(0) - 3.0).abs() < 1e-7);
                solid(&shut);
            }
        }
    }
}

#[test]
fn a_loose_corner_is_closed_in_the_middle() {
    let mut s = Sketch::on(W);
    s.line((0.0, 0.0), (4.0, 0.0));
    s.arc_around((4.0, 1.0), (4.0, 0.0), (4.0, 2.0), Turn::Left);
    s.line((4.0, 2.001), (0.0, 0.0005));
    let r = s.regions_with(&Options { report: 0.01, close: 0.002 }).unwrap();
    assert_eq!(r.gaps().iter().filter(|g| g.closed).count(), 2);
    assert!((r.area(0) - (4.0 + PI / 2.0)).abs() < 5e-3, "{}", r.area(0));
    solid(&r);
}

#[test]
fn curves_that_cross_themselves_are_cut_there() {
    for m in moves() {
        // A loop whose control points are symmetric.
        let mut s = Sketch::on(W);
        s.bezier(&[m.at(0.0, 0.0), m.at(6.0, 4.0), m.at(-2.0, 4.0), m.at(4.0, 0.0)]);
        let r = s.regions().unwrap();
        assert_eq!((r.len(), r.loose().count()), (1, 2));
        // With s = 2t - 1 the curve is x = 2 - 1.5 s + 3.5 s^3 and y = 3 (1 - s^2). It
        // is at x = 2 for s^2 = 3/7, and the area is the integral of (x - 2) dy.
        let k = (3.0f64 / 7.0).sqrt();
        let want = 6.0 * k * k * k - 8.4 * k * k * k * k * k;
        assert!((r.area(0) - want).abs() < 1e-8, "{} {want}", r.area(0));
        solid(&r);
    }
}

#[test]
fn ellipses_cross_in_four_points() {
    for m in moves() {
        let mut s = Sketch::on(W);
        s.ellipse(m.at(0.0, 0.0), (3.0, 1.0), m.angle());
        s.ellipse(m.at(0.0, 0.0), (1.0, 3.0), m.angle());
        // The part common to both: four times the area under both arcs.
        let common = 4.0 * 3.0 * libm::atan(1.0 / 3.0);
        let tip = (3.0 * PI - common) / 2.0;
        expect(&s, &[common, tip, tip, tip, tip], 0, 1e-8);
    }
}

#[test]
fn holes_and_islands_nest() {
    for m in moves() {
        let mut s = Sketch::on(W);
        for r in [1.0, 2.0, 3.0] {
            s.circle(m.at(0.0, 0.0), r);
        }
        s.circle(m.at(2.5, 0.0), 0.2);
        s.line(m.at(-1.8, 0.0), m.at(-1.2, 0.0));
        let small = PI * sq(0.2);
        let r = expect(&s, &[PI, 3.0 * PI, 5.0 * PI - small, small], 1, 1e-8);
        let Place::Region(k) = r.at(m.at(-2.5, 0.0)) else { panic!() };
        assert_eq!(r.profile(k).unwrap().wires().count(), 3);
    }
}

#[test]
fn a_tiny_loop_is_a_region_and_one_below_the_tolerance_is_none() {
    for (size, regions) in [(1e-5, 1), (5e-7, 1), (5e-8, 0)] {
        let mut s = Sketch::on(W);
        s.line((-1.0, 0.0), (1.0, 0.0));
        s.line((-1.0, -1.0), (1.0, 1.0));
        s.line((size, -1.0), (size, 1.0));
        let r = s.regions().unwrap();
        assert_eq!(r.len(), regions, "{size}");
        if regions == 1 {
            assert!((r.area(0) - 0.5 * size * size).abs() < 0.01 * size * size);
        }
    }
}

/// Inputs that random sketches found, each cut down to the numbers that matter.
#[test]
fn faults_of_the_past_stay_repaired() {
    // Three points a little farther apart than the tolerance, each within it of the
    // line through the other two. Every line was sent around the third point again
    // and again.
    let mut s = Sketch::on(W);
    s.line((9.847876215239607, -7.25321020635206), (7.905959783363507, -6.774711571607329));
    s.line((8.145209217409766, -5.803753451211519), (7.666710533878762, -7.745669782460332));
    s.line((7.905959845563986, -6.774711437149884), (5.978004291461231, -10.419294839984389));
    assert_eq!(s.regions().unwrap().len(), 0);
    // Two circles that are together on one side and 1.7e-7 apart on the other. The
    // order around their common point was taken where they are together.
    let mut s = Sketch::on(W);
    s.circle((-0.6442177706967781, 0.7648421631358959), 1.9999999900628636);
    s.circle((-0.6442176886689882, 0.7648421425034271), 1.99999990834726);
    assert!(s.regions().is_ok());
    // A line touches a hairpin with a radius of a few thousandths, beside its tip.
    let mut s = Sketch::on(W);
    s.line((0.0, 1.0), (-4.0, 1.0));
    s.bezier(&[(-4.0, 5.0), (-1.0, 1.0), (0.0, 0.0), (-2.0, 2.0)]);
    s.line((-2.0, 4.0), (-2.0, 1.0));
    euler(&s.regions().unwrap());
    // The leftmost point of the triangle is at the height of the lowest point of the
    // ellipse, where a line cuts it. The triangle counted as a hole in the ellipse.
    let mut s = Sketch::on(W);
    s.ellipse((0.0, 5.0), (1.0, 3.0), 0.0);
    s.line((0.0, 5.0), (0.0, 0.0));
    s.line((1.0, 2.0), (3.0, 2.5));
    s.line((3.0, 2.5), (3.0, 4.0));
    s.line((3.0, 4.0), (1.0, 2.0));
    let r = expect(&s, &[3.0 * PI, 1.5], 2, 1e-9);
    assert!((0..2).all(|i| r.profile(i).unwrap().wires().count() == 1));
    // A small triangle that shrinks by more than it has room for, with one side that
    // is an arc. Lines were cut where they cross although all of it fits into the
    // disc and two corners.
    let p = Profile::on(W)
        .move_to((1.3474830502029524, 1.555846513821868))
        .line_to((-3.0745209435486256, -1.5302229581248805))
        .line_to((2.3410424600150384, -1.3761642345128053))
        .arc_to(
            (4.91956561100205, 1.1319574048251109),
            (1.3474830502029524, 1.555846513821868),
            Turn::Right,
        )
        .close()
        .build()
        .unwrap();
    assert!(offset(&p, -1.553078306800448).unwrap().is_none());
}

/// Euler's formula in the form that holds for any drawing: V - E + F = 1 + C.
#[track_caller]
fn euler(r: &Regions) {
    let n = r.points().len();
    let mut up: Vec<u32> = (0..n as u32).collect();
    let mut used = vec![false; n];
    for p in r.pieces() {
        nodes::unite(&mut up, p.ends[0], p.ends[1]);
        p.ends.iter().for_each(|&v| used[v as usize] = true);
    }
    let v = used.iter().filter(|&&u| u).count();
    let c = (0..n as u32).filter(|&i| used[i as usize] && nodes::find(&mut up, i) == i).count();
    assert_eq!(v + r.len() + 1, 1 + c + r.pieces().len(), "V + F = 1 + C + E");
}

/// Something that draws one curve.
type Drawn = Box<dyn Fn(&mut Sketch)>;

fn random(rng: &mut Rng, n: usize, m: &Move, kinds: u64) -> Vec<Drawn> {
    let mut out: Vec<Drawn> = Vec::new();
    let p = |rng: &mut Rng| (rng.unit() * 10.0, rng.unit() * 10.0);
    for _ in 0..n {
        let (a, b, c, d) = (p(rng), p(rng), p(rng), p(rng));
        let (r, t, u) = (0.2 + 3.0 * rng.unit(), rng.unit() * TAU, 0.2 + 2.0 * rng.unit());
        let m = *m;
        let at = move |p: (f64, f64)| m.at(p.0, p.1);
        out.push(match rng.next_u64() % kinds {
            0 => Box::new(move |s| {
                s.line(at(a), at(b));
            }),
            1 => Box::new(move |s| {
                s.arc_through(at(a), at(b), at(c));
            }),
            2 => Box::new(move |s| {
                s.circle(at(a), r);
            }),
            3 => Box::new(move |s| {
                s.ellipse(at(a), (r, u), t + m.angle());
            }),
            4 => Box::new(move |s| {
                s.ellipse_arc(at(a), (r, u), t + m.angle(), (t, t + 0.7 * TAU));
            }),
            5 => Box::new(move |s| {
                s.bezier(&[at(a), at(b), at(c), at(d)]);
            }),
            _ => Box::new(move |s| {
                s.closed_spline(&[at(a), at(b), at(c), at(d)]);
            }),
        });
    }
    out
}

#[test]
fn random_sketches_keep_eulers_formula_and_do_not_depend_on_the_order() {
    let mut rng = Rng::new(20);
    for round in 0..60 {
        let n = 3 + round % 14;
        let kinds = [1, 3, 5, 7][round % 4];
        let seed = rng.next_u64();
        let mut first: Option<Vec<f64>> = None;
        for m in moves() {
            let mut curves = random(&mut Rng::new(seed), n, &m, kinds);
            let mut s = Sketch::on(W);
            curves.iter().for_each(|c| c(&mut s));
            let r = s.regions().unwrap_or_else(|e| panic!("round {round}: {e}"));
            euler(&r);
            let a = areas(&r);
            // The sum of all regions against their union.
            if !r.is_empty() {
                let sum: f64 = a.iter().sum();
                assert!((r.joined().unwrap().area() - sum).abs() < 1e-7 * sum.max(1.0));
            }
            // In another order.
            for i in (1..curves.len()).rev() {
                curves.swap(i, (rng.next_u64() % (i as u64 + 1)) as usize);
            }
            let mut s = Sketch::on(W);
            curves.iter().for_each(|c| c(&mut s));
            let b = areas(&s.regions().unwrap());
            for other in [&b, first.get_or_insert(a.clone())] {
                assert_eq!(a.len(), other.len(), "round {round}");
                for (x, y) in a.iter().zip(other) {
                    assert!((x - y).abs() < 1e-6, "round {round}: {x} {y}");
                }
            }
        }
    }
}

#[test]
fn random_regions_make_good_solids() {
    let mut rng = Rng::new(21);
    for round in 0..40 {
        let kinds = [1, 3, 5, 7][round % 4];
        let m = moves()[round % 3];
        let mut s = Sketch::on(W);
        random(&mut rng, 6, &m, kinds).iter().for_each(|c| c(&mut s));
        let r = s.regions().unwrap();
        solid(&r);
        if !r.is_empty() {
            let body = extrude(&r.joined().unwrap(), Vec3::Z).unwrap();
            audit_body(&body).unwrap();
        }
    }
}

/// Curves with ends, centres and radii on a coarse grid, so that nearly every
/// sketch has overlaps, touches and many curves through one point. Each number is
/// moved by up to `blur`.
fn on_a_grid(rng: &mut Rng, n: usize, m: &Move, blur: f64, kinds: u64) -> Sketch {
    let mut s = Sketch::on(W);
    let near =
        |rng: &mut Rng, size: u64| (rng.next_u64() % size) as f64 + blur * (2.0 * rng.unit() - 1.0);
    while s.len() < n {
        let mut p = || {
            let (x, y) = (near(rng, 7), near(rng, 7));
            m.at(x, y)
        };
        let (a, b, c, d) = (p(), p(), p(), p());
        let r = 1.0 + near(rng, 3);
        let q = 1.0 + near(rng, 3);
        let kind = rng.next_u64() % kinds;
        let same = |p: Vec2, q: Vec2| (p - q).norm() < 0.5;
        if same(a, b) || same(b, c) || same(a, c) || same(c, d) {
            continue;
        }
        match kind {
            0 | 1 => s.line(a, b),
            2 => s.circle(a, r),
            3 => {
                let area = (b - a).cross(c - a);
                if area.abs() < 0.5 {
                    continue;
                }
                s.arc_through(a, b, c)
            }
            4 => s.ellipse(a, (r, q), m.angle()),
            5 => s.bezier(&[a, b, c]),
            _ => s.bezier(&[a, b, c, d]),
        };
        if matches!(s.error, Some(SketchError::Curve(_, Fault::Cusp))) {
            // Some control points on the grid give a cusp.
            s.error = None;
            s.curves -= 1;
        }
    }
    s
}

/// What is wrong with the regions of a sketch, as one word and the whole story.
fn fault_of(s: &Sketch) -> Option<(String, String)> {
    let r = match s.regions() {
        // Four points on the grid can give a cusp on the way.
        Err(SketchError::Curve(_, Fault::Cusp)) => return None,
        Err(e) => {
            let name = format!("{e:?}");
            return Some((name.split('(').next().unwrap().into(), e.to_string()));
        }
        Ok(r) => r,
    };
    euler(&r);
    for i in 0..r.len() {
        match r.profile(i) {
            Err(e) => return Some(("Profile".into(), format!("region {i}: {e}"))),
            Ok(p) if (p.area() - r.area(i)).abs() > 1e-6 => {
                return Some(("Area".into(), format!("region {i}: {} {}", p.area(), r.area(i))));
            }
            Ok(_) => {}
        }
    }
    None
}

/// Takes away curves as long as the fault stays.
fn reduced(s: &Sketch, fault: &str) -> Sketch {
    let mut s = s.clone();
    let mut k = 0;
    while k < s.segs.len() {
        let mut t = s.clone();
        t.segs.remove(k);
        if fault_of(&t).is_some_and(|f| f.0 == fault) { s = t } else { k += 1 }
    }
    s
}

#[test]
fn sketches_on_a_grid_survive_overlaps_and_touches() {
    let number = |name: &str, or: u64| std::env::var(name).map_or(or, |x| x.parse().unwrap());
    let count = number("SKETCH_ROUNDS", 400) as usize;
    let tell = number("SKETCH_TELL", 0) as usize;
    let mut rng = Rng::new(number("SKETCH_SEED", 22));
    let mut refused = std::collections::BTreeMap::<String, usize>::new();
    for round in 0..count {
        let kinds = [2, 4, 5, 7][round % 4];
        let blur = [0.0, 1e-12, 1e-9, 1e-8, 5e-8, 1e-7, 1e-6, 1e-4][round / 4 % 8];
        let m = moves()[round / 32 % 4];
        let n = 4 + (rng.next_u64() % 12) as usize;
        let s = on_a_grid(&mut rng, n, &m, blur, kinds);
        let Some((name, story)) = fault_of(&s) else { continue };
        let seen = refused.entry(format!("{name} {blur:e} {kinds}")).or_default();
        *seen += 1;
        if *seen <= tell {
            let small = reduced(&s, &name);
            println!("{round} {name} kinds {kinds} blur {blur:e}: {story}");
            println!("    now: {:?}", fault_of(&small).map(|f| f.1));
            for x in &small.segs {
                match &x.shape {
                    crate::sweep::Shape::Spline(c) => {
                        println!(
                            "    {:?}",
                            c.control_points().iter().map(|h| (h[0], h[1])).collect::<Vec<_>>()
                        )
                    }
                    shape => println!("    {:?} {:?} {shape:?}", (x.a.x, x.a.y), (x.b.x, x.b.y)),
                }
            }
        }
    }
    println!("{refused:#?}");
    assert!(refused.values().sum::<usize>() * 100 <= count, "{refused:#?}");
}

// -------------------------------------------------------------------- offsets

/// Distance of a point from a profile, negative inside, straight from the segments.
fn signed(p: &Profile, x: Vec2) -> f64 {
    let mut d = f64::INFINITY;
    let mut inside = false;
    for s in &p.segs {
        d = d.min((curve::closest(s, x).1 - x).norm());
        crate::sweep::contact::cross(s, x, false, |_, _| inside = !inside);
    }
    if inside { -d } else { d }
}

/// Compares an offset with the distances of random points, and its boundary with the
/// old one.
#[track_caller]
fn judge(p: &Profile, d: f64, q: &Option<Profile>, sharp: bool, tol: f64, rng: &mut Rng) {
    let mut b = tree::Rect::EMPTY;
    p.segs.iter().for_each(|s| b = b.with(&arrange::rect(s)));
    let b = b.grow(d.max(0.0) * 1.2 + 0.1);
    let size = b.hi - b.lo;
    for _ in 0..300 {
        let x = b.lo + vec2(rng.unit() * size.x, rng.unit() * size.y);
        let old = signed(p, x);
        if (old - d).abs() < 1e-6 + 2.0 * tol {
            continue;
        }
        let new = q.as_ref().map_or(1.0, |q| signed(q, x));
        // Sharp corners add to a profile that grows, and take away from the inside.
        if !sharp || (old < d) == (d > 0.0) {
            assert_eq!(new < 0.0, old < d, "{x:?} at {old} for {d}");
        }
    }
    for s in q.iter().flat_map(|q| &q.segs) {
        for k in [0.0, 0.31, 0.5, 0.77] {
            let x = s.point_at(k);
            let off = p.segs.iter().map(|o| (curve::closest(o, x).1 - x).norm());
            let off = off.fold(f64::INFINITY, f64::min);
            assert!(off >= d.abs() - 2e-7 - tol, "{off} for {d} at {x:?} on {s:?}");
            assert!(sharp || off <= d.abs() + 2e-7 + tol, "{off} for {d} at {x:?} on {s:?}");
        }
    }
    if let Some(q) = q {
        let body = extrude(q, Vec3::Z).unwrap_or_else(|e| panic!("{e}"));
        check(&body, TOL).unwrap();
        assert!((volume(&body) - q.area()).abs() < 1e-7 * q.area().max(1.0));
    }
}

const SHARP: OffsetOptions =
    OffsetOptions { corners: Corners::Sharp { limit: f64::INFINITY }, tolerance: 1e-8 };

#[test]
fn a_rectangle_moves_out_with_round_and_sharp_corners_and_in_until_it_is_gone() {
    let mut rng = Rng::new(1);
    for m in moves() {
        let c = [m.at(0.0, 0.0), m.at(6.0, 0.0), m.at(6.0, 4.0), m.at(0.0, 4.0)];
        let p = Profile::on(W).polygon(&c).build().unwrap();
        let q = offset(&p, 0.5).unwrap();
        assert!((q.as_ref().unwrap().area() - (24.0 + 10.0 + PI / 4.0)).abs() < 1e-7);
        assert_eq!(q.as_ref().unwrap().segs.len(), 8);
        judge(&p, 0.5, &q, false, 0.0, &mut rng);
        let q = offset_with(&p, 0.5, &SHARP).unwrap();
        assert!((q.as_ref().unwrap().area() - 35.0).abs() < 1e-7);
        assert_eq!(q.as_ref().unwrap().segs.len(), 4);
        judge(&p, 0.5, &q, true, 0.0, &mut rng);
        for d in [0.3, 1.0, 1.9, 1.999] {
            let q = offset(&p, -d).unwrap();
            assert!((q.as_ref().unwrap().area() - (6.0 - 2.0 * d) * (4.0 - 2.0 * d)).abs() < 1e-7);
            assert_eq!(q.as_ref().unwrap().segs.len(), 4);
        }
        for d in [2.001, 2.5, 3.5, 7.0, 40.0] {
            assert!(offset(&p, -d).unwrap().is_none(), "{d}");
            assert!(offset_with(&p, -d, &SHARP).unwrap().is_none(), "{d}");
        }
    }
}

#[test]
fn an_offset_splits_joins_and_closes() {
    let mut rng = Rng::new(2);
    for m in moves() {
        // Two rooms with a passage of width 1 between them.
        let c = [
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 1.5),
            (6.0, 1.5),
            (6.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (6.0, 4.0),
            (6.0, 2.5),
            (4.0, 2.5),
            (4.0, 4.0),
            (0.0, 4.0),
        ]
        .map(|(x, y)| m.at(x, y));
        let p = Profile::on(W).polygon(&c).build().unwrap();
        let q = offset(&p, -0.6).unwrap();
        assert_eq!(q.as_ref().unwrap().wires.len(), 2);
        judge(&p, -0.6, &q, false, 0.0, &mut rng);
        let q = offset_with(&p, -0.6, &SHARP).unwrap();
        assert!((q.as_ref().unwrap().area() - 2.0 * 2.8 * 2.8).abs() < 1e-7);
        // A letter C whose mouth closes, which leaves a hole.
        let c = [
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 2.5),
            (5.0, 2.5),
            (5.0, 1.0),
            (1.0, 1.0),
            (1.0, 5.0),
            (5.0, 5.0),
            (5.0, 3.5),
            (6.0, 3.5),
            (6.0, 6.0),
            (0.0, 6.0),
        ]
        .map(|(x, y)| m.at(x, y));
        let p = Profile::on(W).polygon(&c).build().unwrap();
        for d in [0.4, 0.6, 1.0, 1.9, 2.1] {
            let q = offset(&p, d).unwrap();
            let wires = if d > 0.5 && d < 2.0 { 2 } else { 1 };
            assert_eq!(q.as_ref().unwrap().wires.len(), wires, "{d}");
            judge(&p, d, &q, false, 0.0, &mut rng);
        }
        // Holes shrink and vanish, and grow into each other and the outside.
        let mut draw = Profile::on(W);
        draw.polygon(&[m.at(0.0, 0.0), m.at(10.0, 0.0), m.at(10.0, 5.0), m.at(0.0, 5.0)]);
        draw.circle(m.at(3.0, 2.5), 1.0).circle(m.at(6.0, 2.5), 0.5);
        let p = draw.build().unwrap();
        for d in [0.4, 0.7, 1.2, -0.3, -0.6, -0.8, -1.2, -1.6, -2.4, -2.6] {
            let q = offset(&p, d).unwrap();
            judge(&p, d, &q, false, 0.0, &mut rng);
        }
        assert_eq!(offset(&p, 0.7).unwrap().unwrap().wires.len(), 2);
        assert_eq!(offset(&p, 1.2).unwrap().unwrap().wires.len(), 1);
    }
}

#[test]
fn arcs_stay_arcs_and_splines_keep_the_tolerance() {
    let mut rng = Rng::new(3);
    for m in moves() {
        let mut draw = Profile::on(W);
        draw.move_to(m.at(0.0, 0.0)).line_to(m.at(8.0, 0.0));
        draw.tangent_arc_to(m.at(8.0, 4.0)).line_to(m.at(5.0, 4.0));
        draw.arc_through(m.at(4.0, 3.0), m.at(3.0, 4.0)).line_to(m.at(0.0, 4.0)).close();
        let p = draw.build().unwrap();
        for d in [0.5, 0.99, 1.0, 1.5, 3.0, -0.5, -0.9, -1.3, -1.8, -2.2] {
            for options in [OffsetOptions::default(), SHARP] {
                let q = offset_with(&p, d, &options).unwrap();
                assert!(q.iter().flat_map(|q| &q.segs).all(|s| !s.is_spline()));
                judge(&p, d, &q, options == SHARP, 0.0, &mut rng);
            }
        }
        // An ellipse and a spline with a tight bend.
        let e = Profile::on(W).ellipse(m.at(0.0, 0.0), (4.0, 2.0), m.angle()).build().unwrap();
        let s = Profile::on(W)
            .move_to(m.at(0.0, 0.0))
            .spline_to(&[m.at(1.0, 2.0), m.at(4.0, 5.0), m.at(7.0, 2.0), m.at(8.0, 0.0)])
            .line_to(m.at(4.0, -2.0))
            .close()
            .build()
            .unwrap();
        for d in [0.3, 1.0, 3.0, -0.3, -0.9, -1.1, -1.5, -1.9, -2.5] {
            for p in [&e, &s] {
                let q = offset(p, d).unwrap();
                judge(p, d, &q, false, 1e-8, &mut rng);
            }
        }
        // Outwards, Steiner's formula with the length of the ellipse.
        let l = 19.376896441095354;
        let q = offset(&e, 1.0).unwrap().unwrap();
        let far = (m.o.x.abs() + m.o.y.abs()) * 1e-12;
        assert!((q.area() - (8.0 * PI + l + PI)).abs() < 1e-6 + far, "{}", q.area());
    }
}

/// A closed wire of lines, arcs and splines that does not cross itself: a star with
/// random radii.
fn star(rng: &mut Rng, n: usize, m: &Move, c: (f64, f64), r: f64, kinds: u64) -> sweep_draw::Draw {
    use crate::sweep::Draw;
    let mut at = |k: usize| {
        let a = TAU * (k as f64 + 0.6 * rng.unit()) / n as f64;
        let l = r * (0.35 + 0.65 * rng.unit());
        let (s, k) = sin_cos(a);
        m.at(c.0 + l * k, c.1 + l * s)
    };
    let p: Vec<Vec2> = (0..n).map(&mut at).collect();
    let mut d: Draw = Profile::on(W);
    d.move_to(p[0]);
    for k in 1..=n {
        let (a, b) = (p[k - 1], p[k % n]);
        let mid = a.lerp(b, 0.5) + perp(b - a) * (0.4 * (rng.unit() - 0.5));
        match rng.next_u64() % kinds {
            0 | 1 => d.line_to(b),
            2 => d.arc_through(mid, b),
            _ => d.spline_to(&[mid, b]),
        };
    }
    d.close();
    d
}
use crate::sweep::draw as sweep_draw;

#[test]
fn random_offsets_agree_with_the_distance() {
    let number = |name: &str, or: u64| std::env::var(name).map_or(or, |x| x.parse().unwrap());
    let mut rng = Rng::new(number("SKETCH_SEED", 30));
    let (mut made, mut refused) = (0, Vec::new());
    for round in 0..number("SKETCH_ROUNDS", 150) as usize {
        let m = moves()[round % 5];
        let kinds = [2, 3, 4][round / 5 % 3];
        let n = 3 + (rng.next_u64() % 9) as usize;
        let mut d = star(&mut rng, n, &m, (0.0, 0.0), 5.0, kinds);
        if round % 2 == 0 {
            d.circle(m.at(0.0, 0.0), 0.3 + 0.7 * rng.unit());
        }
        let Ok(p) = d.build() else { continue };
        made += 1;
        for d in [0.05, 0.4, 1.3, 4.0, 11.0, -0.02, -0.1, -0.4, -0.9, -1.4, -2.0, -6.0] {
            let d = d * (0.7 + 0.6 * rng.unit());
            for options in [OffsetOptions::default(), SHARP] {
                if let Some(only) = std::env::var("SKETCH_AT").ok().filter(|x| x != "all") {
                    if only != format!("{d:.5}") {
                        continue;
                    }
                    for s in &p.segs {
                        println!("{:?} {:?} {:?}", s.a - m.o, s.b - m.o, s.shape);
                    }
                    for s in offset_with(&p, d, &options).unwrap().unwrap().segs {
                        println!("  new {:?} {:?} {:?}", s.a - m.o, s.b - m.o, s.shape);
                    }
                }
                if std::env::var("SKETCH_AT").is_ok_and(|x| x == "all") {
                    println!("round {round} d {d:.5} {:?} {:?}", options.corners, m.o);
                }
                match offset_with(&p, d, &options) {
                    Ok(q) => judge(&p, d, &q, options == SHARP, 1e-8, &mut Rng::new(round as u64)),
                    Err(e) => refused.push((round, d, e)),
                }
            }
        }
    }
    println!("{made} profiles, refused: {refused:#?}");
    assert!(made > 40 && refused.is_empty(), "{refused:?}");
}

#[test]
fn profiles_are_joined_subtracted_and_intersected() {
    let mut rng = Rng::new(31);
    for round in 0..60 {
        let m = moves()[round % 5];
        let kinds = [2, 3, 4][round / 5 % 3];
        let mut d = star(&mut rng, 7, &m, (0.0, 0.0), 5.0, kinds);
        d.circle(m.at(0.0, 0.0), 0.9);
        let e = star(&mut rng, 5, &m, (2.0, 1.0), 4.0, kinds);
        let (Ok(a), Ok(b)) = (d.build(), e.build()) else { continue };
        let of = |how| {
            combine(&a, &b, how)
                .unwrap_or_else(|e| panic!("{round} {how:?}: {e} {:#?} {:#?}", a.segs, b.segs))
        };
        let area = |p: &Option<Profile>| p.as_ref().map_or(0.0, |p| p.area());
        let (u, s, i) = (of(Combine::Union), of(Combine::Subtract), of(Combine::Intersect));
        assert!((area(&u) + area(&i) - a.area() - b.area()).abs() < 1e-6);
        assert!((area(&s) + area(&i) - a.area()).abs() < 1e-6);
        for _ in 0..200 {
            let x = m.at(12.0 * rng.unit() - 6.0, 12.0 * rng.unit() - 6.0);
            let (p, q) = (signed(&a, x), signed(&b, x));
            if p.abs().min(q.abs()) < 1e-6 {
                continue;
            }
            let (p, q) = (p < 0.0, q < 0.0);
            let is = |r: &Option<Profile>| r.as_ref().is_some_and(|r| signed(r, x) < 0.0);
            assert_eq!([is(&u), is(&s), is(&i)], [p || q, p && !q, p && q]);
        }
        for r in [&u, &s, &i].into_iter().flatten() {
            let body = extrude(r, Vec3::Z).unwrap();
            check(&body, TOL).unwrap();
        }
        // The same plane, seen from behind and from elsewhere.
        let f = Frame::from_zx(m_up(m.at(3.0, 4.0)), -Vec3::Z, Vec3::new(0.6, 0.8, 0.0));
        let same = a.placed(W);
        let mirror = Profile { frame: f, ..seen(&b, &f) };
        let v = combine(&same, &mirror, Combine::Union).unwrap();
        assert!((area(&v) - area(&u)).abs() < 1e-6);
        let off = Profile { frame: f.at(f.o + Vec3::Z * 1e-6), ..mirror };
        assert_eq!(combine(&a, &off, Combine::Union).err(), Some(SketchError::Planes));
    }
}

fn m_up(p: Vec2) -> Vec3 {
    Vec3::new(p.x, p.y, 0.0)
}

/// The profile as drawn on a frame that looks at the same plane from behind.
fn seen(p: &Profile, f: &Frame) -> Profile {
    let flat = |v: Vec3| vec2(v.x, v.y);
    let (o, x, y) = (flat(f.o), flat(f.x), flat(f.y));
    let turn = |s: &Segment| s.seen_from(o, x, -y).mirrored();
    Profile { segs: p.segs.iter().map(turn).collect(), ..p.clone() }
}

/// A closed shape: a circle, an ellipse, or a turned rectangle.
#[derive(Clone, Copy)]
enum Closed {
    Round(Vec2, f64, f64, f64),
    Box(Vec2, f64, f64, f64),
}

impl Closed {
    fn draw(&self, s: &mut Sketch) {
        match *self {
            Closed::Round(c, a, b, _) if a == b => {
                s.circle(c, a);
            }
            Closed::Round(c, a, b, t) => {
                s.ellipse(c, (a, b), t);
            }
            Closed::Box(c, a, b, t) => {
                let (sn, cs) = sin_cos(t);
                let u = vec2(cs, sn);
                let p = [(a, b), (-a, b), (-a, -b), (a, -b)].map(|(x, y)| c + u * x + perp(u) * y);
                (0..4).for_each(|i| {
                    s.line(p[i], p[(i + 1) % 4]);
                });
            }
        }
    }
    fn area(&self) -> f64 {
        match *self {
            Closed::Round(_, a, b, _) => PI * a * b,
            Closed::Box(_, a, b, _) => 4.0 * a * b,
        }
    }
    fn has(&self, p: Vec2) -> bool {
        let (Closed::Round(c, a, b, t) | Closed::Box(c, a, b, t)) = *self;
        let (sn, cs) = sin_cos(t);
        let d = p - c;
        let (x, y) = (d.dot(vec2(cs, sn)) / a, d.dot(vec2(-sn, cs)) / b);
        match self {
            Closed::Round(..) => x * x + y * y < 1.0,
            Closed::Box(..) => x.abs().max(y.abs()) < 1.0,
        }
    }
}

#[test]
fn regions_counted_by_how_many_shapes_cover_them_add_up_to_the_shapes() {
    let mut rng = Rng::new(40);
    for round in 0..120 {
        let m = moves()[round % 5];
        let shapes: Vec<Closed> = (0..2 + round % 30)
            .map(|_| {
                let c = m.at(rng.unit() * 10.0, rng.unit() * 10.0);
                let (a, b, t) = (0.3 + 2.5 * rng.unit(), 0.3 + 2.5 * rng.unit(), rng.unit() * TAU);
                match rng.next_u64() % 3 {
                    0 => Closed::Round(c, a, a, 0.0),
                    1 => Closed::Round(c, a, b, t),
                    _ => Closed::Box(c, a, b, t),
                }
            })
            .collect();
        let mut s = Sketch::on(W);
        shapes.iter().for_each(|x| x.draw(&mut s));
        let r = s.regions().unwrap();
        euler(&r);
        let pieces: Vec<Piece> = r.pieces().collect();
        let mut sum = 0.0;
        for i in 0..r.len() {
            // A point just inside, next to the middle of the longest piece.
            let long = |x: &(usize, bool)| pieces[x.0].segment.length();
            let around = r.boundary(i);
            let (e, left) = *around.iter().max_by(|a, b| long(a).total_cmp(&long(b))).unwrap();
            let s = pieces[e].segment;
            let ahead = s.point_at(0.501) - s.point_at(0.499);
            let side = perp(ahead) * (if left { 1e-6 } else { -1e-6 } / ahead.norm());
            let p = s.point_at(0.5) + side;
            let cover = shapes.iter().filter(|x| x.has(p)).count();
            // A tiny region may end before this point. Its area does not matter then.
            assert!(r.at(p) == Place::Region(i) || r.area(i) < 1e-5);
            sum += cover as f64 * r.area(i);
        }
        let want: f64 = shapes.iter().map(|x| x.area()).sum();
        assert!((sum - want).abs() < 1e-6 * want, "{round}: {sum} {want}");
    }
}

#[test]
fn the_number_of_threads_changes_no_bit() {
    let mut rng = Rng::new(41);
    let mut s = Sketch::on(W);
    random(&mut rng, 400, &moves()[1], 7).iter().for_each(|c| c(&mut s));
    let run = || {
        let r = s.regions().unwrap();
        let mut bits: Vec<u64> =
            r.points().iter().flat_map(|p| [p.x, p.y]).map(f64::to_bits).collect();
        for i in 0..r.len() {
            bits.push(r.area(i).to_bits());
            bits.extend(r.profile(i).unwrap().segs.iter().map(|s| s.length().to_bits()));
        }
        bits
    };
    let with =
        |n: usize| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(run);
    let one = with(1);
    assert!(one.len() > 1000);
    assert_eq!(one, with(4));
    assert_eq!(one, with(3));
}

#[test]
fn offsets_at_the_very_moment_when_something_vanishes() {
    let mut rng = Rng::new(50);
    for m in moves() {
        let ring = |p: &[(f64, f64)]| {
            let p: Vec<Vec2> = p.iter().map(|p| m.at(p.0, p.1)).collect();
            Profile::on(W).polygon(&p).build().unwrap()
        };
        let long = ring(&[(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0)]);
        let square = ring(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        for e in [0.0, 1e-9, -1e-9, 1e-8, -1e-8, 4e-8] {
            // Two sides fall together, or all four in one point.
            assert!(offset(&long, -2.0 + e).unwrap().is_none(), "{e}");
            assert!(offset(&square, -2.0 + e).unwrap().is_none(), "{e}");
        }
        assert!((offset(&long, -2.0 + 1e-6).unwrap().unwrap().area() - 4e-6).abs() < 1e-9);
        // A passage of width 1 that closes just now, and a slot that does.
        let rooms = ring(&[
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 1.5),
            (6.0, 1.5),
            (6.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (6.0, 4.0),
            (6.0, 2.5),
            (4.0, 2.5),
            (4.0, 4.0),
            (0.0, 4.0),
        ]);
        for e in [0.0, 1e-9, -1e-9, 3e-8, -3e-8] {
            let q = offset(&rooms, -0.5 + e).unwrap().unwrap();
            assert_eq!(q.wires.len(), 2, "{e}");
            // Around the corners of the passage the rooms reach into it.
            assert!((q.area() - 2.0 * (9.5 - PI / 8.0)).abs() < 1e-5);
        }
        let slot = ring(&[
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 4.0),
            (3.5, 4.0),
            (3.5, 1.0),
            (2.5, 1.0),
            (2.5, 4.0),
            (0.0, 4.0),
        ]);
        for d in [0.5, 0.5 + 1e-9, 0.5 - 1e-9, 0.49, 0.51] {
            let q = offset(&slot, d).unwrap();
            judge(&slot, d, &q, false, 0.0, &mut rng);
        }
        // A circle as deep as its radius, with others beside it.
        let mut d = Profile::on(W);
        d.circle(m.at(0.0, 0.0), 5.0).circle(m.at(2.0, 0.0), 1.0).circle(m.at(-2.0, 0.0), 2.0);
        let p = d.build().unwrap();
        for d in [1.0, 2.0, -1.0, -0.5, -0.4999, 1.0 - 1e-9, 1.0 + 1e-9] {
            judge(&p, d, &offset(&p, d).unwrap(), false, 0.0, &mut rng);
        }
    }
}

#[test]
fn regions_of_sketches_can_be_offset() {
    let number = |name: &str, or: u64| std::env::var(name).map_or(or, |x| x.parse().unwrap());
    let mut rng = Rng::new(number("SKETCH_SEED", 60));
    let (mut made, mut refused) = (0, Vec::new());
    let rounds = number("SKETCH_ROUNDS", 60) as usize;
    let only = std::env::var("SKETCH_AT").ok();
    for round in 0..rounds {
        let m = moves()[round % 4];
        let kinds = [2, 4, 5, 7][round / 4 % 4];
        let s = if round % 2 == 0 {
            on_a_grid(&mut rng, 6, &m, 0.0, kinds)
        } else {
            let mut s = Sketch::on(W);
            random(&mut rng, 6, &m, kinds).iter().for_each(|c| c(&mut s));
            s
        };
        let Ok(r) = s.regions() else { continue };
        for i in 0..r.len().min(4) {
            let p = r.profile(i).unwrap();
            for d in [0.3, 1.0, 3.0, -0.03, -0.2, -0.5, -1.0] {
                for options in [OffsetOptions::default(), SHARP] {
                    let name = format!("{round} {i} {d} {}", options == SHARP);
                    if only.as_ref().is_some_and(|o| *o != name) {
                        continue;
                    }
                    if std::env::var("SKETCH_NAME").is_ok() {
                        println!("{name}");
                    }
                    if only.is_some() {
                        p.segs.iter().for_each(|s| println!("{:?} {:?} {:?}", s.a, s.b, s.shape));
                    }
                    made += 1;
                    match offset_with(&p, d, &options) {
                        Ok(q) => judge(&p, d, &q, options == SHARP, 1e-8, &mut Rng::new(1)),
                        Err(e) => refused.push((name, e.to_string())),
                    }
                }
            }
        }
    }
    println!("{made} offsets, refused {}: {refused:#?}", refused.len());
    assert!(made > rounds && refused.len() * 200 <= made, "{refused:#?}");
}

/// Pieces that are lines between places, and a source for each.
fn lines_between(at: &[(f64, f64)], ends: &[[u32; 2]]) -> arrange::Pieces {
    let at: Vec<Vec2> = at.iter().map(|&p| p.into()).collect();
    let edges = ends
        .iter()
        .enumerate()
        .map(|(i, &e)| arrange::Edge {
            ends: e,
            seg: Segment::line(
                at[e[0] as usize],
                at[e[1] as usize],
                SegmentId { wire: i as u32, segment: 0 },
            ),
            from: smallvec::smallvec![Source { curve: i as u32, forward: true }],
            root: (i as u32, 0.0, 1.0),
        })
        .collect();
    arrange::Pieces { at, edges }
}

/// Each of these is the only thing that stops the input of its test.
#[test]
fn the_safety_nets_hold() {
    // All pairs of five places. No drawing of that in the plane is without crossings, so
    // the numbers of nodes, pieces and loops cannot be right.
    let five: Vec<(f64, f64)> =
        (0..5).map(|k| sin_cos(k as f64 * TAU / 5.0)).map(|(s, c)| (c, s)).collect();
    let all: Vec<[u32; 2]> =
        (0..5).flat_map(|i| (i + 1..5).map(move |j| [i as u32, j as u32])).collect();
    let e = map::Map::new(lines_between(&five, &all)).err();
    assert!(matches!(e, Some(SketchError::Tangled(..))), "{e:?}");

    // Six places with crossings between the lines. One loop has a negative area, as on the
    // outside of a good map, none passes a node twice, and no piece is loose. Only the sum
    // is wrong: 6 - 9 + 3 = 0.
    let six = [(7.0, 4.0), (1.0, 4.0), (5.0, 8.0), (6.0, 5.0), (2.0, 2.0), (7.0, 0.0)];
    let nine = [[0, 5], [1, 4], [2, 5], [4, 5], [2, 3], [1, 2], [0, 1], [3, 4], [0, 3]];
    let e = map::Map::new(lines_between(&six, &nine)).err();
    assert!(matches!(e, Some(SketchError::Tangled(..))), "{e:?}");

    // Two rings with one common place. Around it the second one is beside the triangle, and
    // the numbers are right, but the far end of it lies within.
    let two = [(0.0, 0.0), (10.0, -5.0), (10.0, 5.0), (1.0, 3.0), (9.0, 0.0), (1.0, 4.0)];
    let ends = [[0, 1], [1, 2], [2, 0], [0, 3], [3, 4], [4, 5], [5, 0]];
    let e = map::Map::new(lines_between(&two, &ends)).err();
    assert!(matches!(e, Some(SketchError::Tangled(..))), "{e:?}");

    // A square with one side drawn the wrong way around is not one closed path.
    let square = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let good = map::Map::new(lines_between(&square, &[[0, 1], [1, 2], [2, 3], [3, 0]])).unwrap();
    assert!(closed::closed(&good, |_| 7).is_ok());
    let bad = map::Map::new(lines_between(&square, &[[0, 1], [1, 2], [3, 2], [3, 0]])).unwrap();
    assert!(closed::closed(&bad, |_| 7).is_err());
    // Two halves of it are not closed when they are two paths.
    assert!(closed::closed(&good, |i| i / 2).is_err());

    // Counts that depend on the way to a face.
    let mut steps = 0;
    let e = good.choose(&mut steps, |s: &mut i32, _| *s += 1, |s| *s % 4 == 1);
    assert!(matches!(e, Err(SketchError::Tangled(..))), "{e:?}");

    // Points that follow each other at less than the tolerance, over a long way.
    let row = |n: usize| -> Vec<Vec2> { (0..n).map(|k| vec2(0.9e-7 * k as f64, 0.0)).collect() };
    assert_eq!(nodes::group(&row(4), &[], |i| i).unwrap().at.len(), 1);
    let e = nodes::group(&row(12), &[], |i| i).err();
    assert!(matches!(e, Some(SketchError::Crowded(..))), "{e:?}");
}

#[test]
fn a_shared_piece_has_the_name_of_the_first_curve_along_it() {
    let mut s = Sketch::on(W);
    for (a, b) in [
        ((0.0, 0.0), (4.0, 0.0)),
        ((4.0, 0.0), (4.0, 3.0)),
        ((4.0, 3.0), (0.0, 3.0)),
        ((0.0, 3.0), (0.0, 0.0)),
        // The first and the third once more, one of them the other way.
        ((4.0, 0.0), (0.0, 0.0)),
        ((4.0, 3.0), (0.0, 3.0)),
    ] {
        s.line(a, b);
    }
    let p = s.regions().unwrap().profile(0).unwrap();
    let mut names: Vec<u32> = p.wires().flat_map(|w| w.0).map(|s| s.id.wire).collect();
    names.sort_unstable();
    assert_eq!(names, [0, 1, 2, 3]);
}

#[test]
fn windings_do_not_depend_on_what_the_point_is_level_with() {
    let ring = |s: &Sketch| {
        let edges = s.segs.iter().enumerate().map(|(i, seg)| {
            let n = s.segs.len() as u32;
            let (i, from) = (i as u32, Source { curve: i as u32, forward: true });
            let ends = [i, (i + 1) % n];
            arrange::Edge {
                ends,
                seg: seg.clone(),
                from: smallvec::smallvec![from],
                root: (i, 0.0, 1.0),
            }
        });
        let pieces =
            arrange::Pieces { at: s.segs.iter().map(|s| s.a).collect(), edges: edges.collect() };
        map::Map::new(pieces).unwrap()
    };
    // Half a disc, whose chord, corners and round side are at the heights of the points.
    let mut s = Sketch::on(W);
    s.arc_around((0.0, 0.0), (2.0, 0.0), (-2.0, 0.0), Turn::Left);
    s.arc_around((0.0, 0.0), (-2.0, 0.0), (2.0, 0.0), Turn::Left);
    let disc = ring(&s);
    for (p, want) in [
        ((0.0, 0.0), 1),
        ((1.0, 0.0), 1),
        ((-1.0, 0.0), 1),
        ((3.0, 0.0), 0),
        ((-3.0, 0.0), 0),
        ((3.0, 2.0), 0),
        ((3.0, -2.0), 0),
        ((1.9, 1.9), 0),
    ] {
        assert_eq!(wind::winding(&disc, &[0, 2], p.into()), Some(want), "{p:?}");
        assert_eq!(wind::winding(&disc, &[3, 1], p.into()), Some(-want), "{p:?}");
    }
    let mut s = Sketch::on(W);
    s.bezier(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
    s.line((0.0, 4.0), (0.0, 0.0));
    let nose = ring(&s);
    for (p, want) in
        [((1.0, 0.0), 0), ((1.0, 1.0), 1), ((2.9, 2.0), 1), ((3.1, 2.0), 0), ((-1.0, 4.0), 0)]
    {
        assert_eq!(wind::winding(&nose, &[0, 2], p.into()), Some(want), "{p:?}");
    }
}

#[test]
fn the_offset_of_a_free_curve_keeps_its_bound() {
    // Thin ellipses and a tight bend, moved by up to a thousand times their size.
    for (radii, d) in [((3.0, 2.0), 1.0), ((100.0, 1.0), 1000.0), ((500.0, 5.0), 400.0)] {
        for turn in [0.0, 0.7] {
            let p = Profile::on(W).ellipse((0.0, 0.0), radii, turn).build().unwrap();
            let grown = offset(&p, d).unwrap().unwrap();
            for s in grown.wires().flat_map(|w| w.0) {
                for k in 0..200 {
                    let q = s.point_at(k as f64 / 200.0);
                    let far = dist(curve::closest(&p.segs[0], q).1, q);
                    assert!((far - d).abs() <= 1.1e-8 + 1e-12 * d, "{radii:?} {d}: {far}");
                }
            }
            // The area within the distance is that of a strip and a disc.
            let around = if radii.0 > 50.0 { None } else { Some(TAU * d * d / 2.0) };
            if let Some(disc) = around {
                let more = grown.area() - p.area() - disc;
                assert!(more > 0.0 && more < TAU * radii.0 * d, "{more}");
            }
            assert!(offset(&p, -d - radii.1).unwrap().is_none());
        }
    }
}

#[test]
fn distances_that_no_number_can_hold_are_errors_or_nothing() {
    let p = Profile::on(W).rectangle((0.0, 0.0), (4.0, 3.0)).build().unwrap();
    assert!(offset(&p, -1e15).unwrap().is_none());
    assert!(matches!(offset(&p, 1e15), Err(SketchError::Curve(_, Fault::TooFar))));
    assert!(matches!(offset(&p, f64::NAN), Err(SketchError::BadNumber)));
}

#[test]
fn many_curves_through_one_point_have_one_node_there() {
    let mut s = Sketch::on(W);
    for k in 0..300 {
        let (y, x) = sin_cos(0.1 + PI * k as f64 / 300.0);
        s.line((3.7 - 9.0 * x, 1.3 - 9.0 * y), (3.7 + 9.0 * x, 1.3 + 9.0 * y));
    }
    let r = s.regions().unwrap();
    assert_eq!((r.points().len(), r.len()), (601, 0));
    let mut s = Sketch::on(W);
    for k in 0..60 {
        let (y, x) = sin_cos(0.1 + TAU * k as f64 / 60.0);
        let r = 5.0 + 0.25 * (k % 11) as f64;
        s.circle((3.7 + r * x, 1.3 + r * y), r);
    }
    euler(&s.regions().unwrap());
}
