//! Regions against closed forms, against each other, and as solids.

use super::*;
use crate::audit::{Rng, audit_body};
use crate::mass::volume;
use crate::math::{Vec3, sq};
use crate::sweep::extrude;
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

fn random(rng: &mut Rng, n: usize, m: &Move, kinds: u64) -> Vec<Box<dyn Fn(&mut Sketch)>> {
    let mut out: Vec<Box<dyn Fn(&mut Sketch)>> = Vec::new();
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
    let near = |rng: &mut Rng, size: u64| {
        (rng.next_u64() % size) as f64 + blur * (2.0 * rng.unit() - 1.0)
    };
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
                        println!("    {:?}", c.control_points().iter().map(|h| (h[0], h[1])).collect::<Vec<_>>())
                    }
                    shape => println!("    {:?} {:?} {shape:?}", (x.a.x, x.a.y), (x.b.x, x.b.y)),
                }
            }
        }
    }
    println!("{refused:#?}");
    assert!(refused.values().sum::<usize>() * 100 <= count, "{refused:#?}");
}

#[test]
fn trace_one() {
    let mut s = Sketch::on(W);
    match std::env::var("CASE").as_deref() {
        Ok("0") => {
            s.line((-3000.0, 5001.0), (-3004.0, 5001.0));
            s.bezier(&[(-3004.0, 5005.0), (-3001.0, 5001.0), (-3000.0, 5000.0), (-3002.0, 5002.0)]);
            s.line((-3002.0, 5004.0), (-3002.0, 5001.0));
        }
        Ok("1") => {
            s.arc_around((-3004.000000008158, 5000.999999997849), (-3001.9999995226394, 5000.999999997849), (-3001.9999995226394, 5000.999999997849), Turn::Left);
            s.ellipse((-3003.9999994450964, 5001.000000703316), (2.0000006095724796, 1.9999991338619374), PI / 2.0);
        }
        Ok("2") => {
            s.line((10.340335702812432, -9.43437589724436), (9.847876155779867, -7.253210077700568));
            s.bezier(&[(6.709713305380945, -11.629502305989888), (13.000000084343881, -6.999999993782241), (10.340335713411639, -9.434375748213554)]);
            s.line((12.521501407119471, -8.941916289317248), (9.608626889689573, -8.22416839752577));
        }
        Ok("3") => {
            s.ellipse((6.709645247324156, -11.629406508781312), (0.9999502768288878, 1.0000881339088874), crate::math::atan2(0.23924932921398243, -0.9709581651495905));
            s.arc_around((8.763002779584289, -9.186127207433405), (10.087093082990659, -6.282150285445031), (10.832798073661515, -11.615580754145427), Turn::Left);
            s.circle((6.709596370279482, -11.629560894622063), 1.0000546963133452);
        }
        Ok("4") => {
            s.ellipse((5.000000001623247, 1.9999999800570374), (1.9999999884913298, 1.9999999362646732), 0.0);
            s.circle((4.99999991964979, 3.0000000080604408), 3.0000000170118817);
            s.circle((3.9999999656018557, -8.323407711739852e-8), 1.0000000331035763);
        }
        Ok("5") => {
            s.circle((-3001.999999951029, 5002.000000035637), 0.9999999848560037);
            s.circle((-3004.000000018793, 5000.999999931913), 1.9999999893657332);
            s.line((-3001.9999999325064, 5000.999999957142), (-2999.9999999876027, 5001.999999959175));
        }
        _ => {}
    }
    println!("{:?}", fault_of(&s));
}
