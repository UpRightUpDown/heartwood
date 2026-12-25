//! Free-form segments: drawing them, checking them, and sweeping them.

use super::*;
use crate::geom::Curve;
use crate::geom::nurbs::{NurbsCurve, NurbsError};

fn id(segment: u32) -> SegmentId {
    SegmentId { wire: 0, segment }
}

fn on() -> Draw {
    Profile::on(W)
}

fn curve(
    degree: usize,
    knots: &[f64],
    points: &[(f64, f64)],
    weights: Option<&[f64]>,
) -> NurbsCurve {
    let points = points.iter().map(|p| vec3(p.0, p.1, 0.0)).collect();
    NurbsCurve::new(degree, knots.to_vec(), points, weights.map(|w| w.to_vec())).unwrap()
}

/// The integrals of `x dy`, `x^2 dy`, `ds` and `2 x ds` along a segment, by Simpson's
/// rule on its points.
pub(super) fn integrals(s: &Segment) -> [f64; 4] {
    let (c, t0, t1) = section::Cut::square(W).curve(s);
    let mut cuts = vec![t0];
    if let Curve::Nurbs(c) = &c {
        cuts.extend(c.breaks_in(t0, t1));
    }
    cuts.push(t1);
    let mut out = [0.0; 4];
    for w in cuts.windows(2) {
        let terms = |x: f64| {
            let (p, d) = c.d1((w[0] + x).min(w[1]));
            [p.x * d.y, p.x * p.x * d.y, d.norm(), 2.0 * p.x * d.norm()]
        };
        for (k, o) in out.iter_mut().enumerate() {
            *o += integral(|x| terms(x)[k], w[1] - w[0]);
        }
    }
    out
}

/// Area of a profile, the integral of `x^2 dy` around it, and its length.
fn quadrature(p: &Profile) -> [f64; 3] {
    let mut out = [0.0; 3];
    for s in p.wires().flat_map(|w| w.0) {
        let i = integrals(s);
        (0..3).for_each(|k| out[k] += i[k]);
    }
    out
}

/// A pear shape, a leaf with two corners and a wavy ring, each of them smooth
/// but for the corners it is named for.
fn pear(d: &mut Draw) {
    d.closed_spline(&[
        (2.0, 0.0),
        (0.8, 1.6),
        (-0.9, 1.0),
        (-1.4, -0.2),
        (-0.6, -1.3),
        (1.0, -1.1),
    ]);
}

fn leaf(d: &mut Draw) {
    d.move_to((-2.0, 0.0)).bezier_to(&[(-1.0, -1.8), (1.0, -1.0), (2.0, 0.0)]);
    d.bezier_to(&[(0.7, 0.9), (-0.8, 1.9), (-2.0, 0.0)]).close();
}

fn built(draw: impl Fn(&mut Draw)) -> Profile {
    let mut d = on();
    draw(&mut d);
    d.build().unwrap()
}

#[test]
fn areas_of_free_form_profiles() {
    // Three control points: a third of the area below the hat is missing.
    let p = built(|d| {
        d.move_to((0.0, 0.0)).line_to((2.0, 0.0)).bezier_to(&[(1.0, 3.0), (0.0, 0.0)]).close();
    });
    near(p.area(), 2.0, "area under a parabola");
    let kinds: Vec<_> = p.wires().map(|w| w.0.len()).collect();
    assert_eq!(kinds, [2]);
    for draw in [pear, leaf] {
        let p = built(draw);
        close(p.area(), quadrature(&p)[0], "area");
        // Drawn on another frame or the other way round, it is the same.
        let mut d = Profile::on(tilted());
        draw(&mut d);
        near(d.build().unwrap().area(), p.area(), "area on another frame");
    }
    // A rational curve that is no circle.
    let c = curve(
        2,
        &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        &[(0.0, 0.0), (1.0, -2.0), (3.0, 0.0)],
        Some(&[1.0, 2.5, 0.7]),
    );
    let p = built(|d| {
        d.move_to((0.0, 0.0)).curve_to(&c).close();
    });
    close(p.area(), quadrature(&p)[0], "area of a conic");
}

#[test]
fn lines_and_arcs_drawn_as_curves_are_found_out() {
    let shape = |d: &Draw| {
        let p = d.build().unwrap();
        let s: Vec<Shape> = p.wires().flat_map(|w| w.0.to_vec()).map(|s| s.shape).collect();
        s
    };
    // A square out of Bézier curves of degree three, with control points at any
    // distance, is a square.
    let mut d = on();
    d.move_to((0.0, 0.0)).bezier_to(&[(0.1, 0.0), (1.7, 0.0), (2.0, 0.0)]);
    d.spline_to(&[(2.0, 1.0), (2.0, 1.1), (2.0, 2.0)]).bezier_to(&[(0.0, 2.0)]).close();
    assert_eq!(shape(&d), vec![Shape::Line; 4]);
    // A polyline as one curve of degree one is three lines of one number.
    let mut d = on();
    let steps = [0.0, 0.0, 1.0, 2.0, 3.0, 3.0];
    let c = curve(1, &steps, &[(0.0, 0.0), (3.0, 0.0), (3.0, 1.0), (0.0, 1.0)], None);
    let p = d.move_to((0.0, 0.0)).curve_to(&c).close().build().unwrap();
    let ids: Vec<u32> = p.wires().flat_map(|w| w.0).map(|s| s.id.segment).collect();
    assert_eq!(ids, [0, 0, 0, 1]);
    // A circle in four rational pieces.
    let c = NurbsCurve::arc(&W.at(vec3(1.0, 2.0, 0.0)), 3.0, 0.4, 0.4 + TAU).unwrap();
    let from = c.eval(0.4);
    let mut d = on();
    d.move_to((from.x, from.y)).curve_to(&c).close();
    let [Shape::Arc { c, r, sweep }] = shape(&d)[..] else { panic!("{:?}", shape(&d)) };
    assert!((c - vec2(1.0, 2.0)).norm() < 1e-14 && (r - 3.0).abs() < 1e-14 && sweep == TAU);
    // Less than a circle and more than half of it, the other way round.
    let c = NurbsCurve::arc(&W.flipped(), 2.0, 0.0, 4.0).unwrap();
    let mut d = on();
    d.move_to((2.0, 0.0)).curve_to(&c).close();
    let Shape::Arc { sweep, .. } = shape(&d)[1] else { panic!("{:?}", shape(&d)) };
    near(sweep, 4.0, "sweep");
    // The same poles with other weights are no circle.
    let k = 0.5f64.sqrt() * 1.001;
    let arch = [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let c = curve(2, &knots, &arch, Some(&[1.0, k, 1.0]));
    let mut d = on();
    d.move_to((1.0, 0.0)).curve_to(&c).line_to((0.0, 0.0)).close();
    assert!(shape(&d).iter().any(|s| matches!(s, Shape::Spline(_))));
}

#[test]
fn curves_are_split_where_they_have_corners() {
    // Cubics with a corner in the middle.
    let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0];
    let c = [(0.0, 0.0), (1.0, -1.0), (2.0, -1.0), (3.0, 0.0), (3.0, 1.0), (1.0, 2.0), (0.0, 2.0)];
    let p = built(|d| {
        d.move_to((0.0, 0.0)).curve_to(&curve(3, &knots, &c, None)).close();
    });
    let segs: Vec<_> = p.wires().flat_map(|w| w.0).map(|s| (s.is_line(), s.id.segment)).collect();
    assert_eq!(segs, [(false, 0), (false, 0), (true, 1)]);
    let b = extrude(&p, Vec3::Z).unwrap();
    sound(&b, [5, 9, 6]);
    // A drop: one curve that closes at an angle needs a second corner.
    let p = built(|d| {
        d.move_to((0.0, 0.0)).bezier_to(&[(4.0, -2.0), (4.0, 2.0), (0.0, 0.0)]).close();
    });
    assert_eq!(p.wires().next().unwrap().0.len(), 2);
    let b = extrude(&p, Vec3::Z).unwrap();
    sound(&b, [4, 6, 4]);
    close(mass::volume(&b), quadrature(&p)[0], "volume of a drop");
}

#[test]
fn free_form_drawing_errors() {
    use ProfileError::*;
    let err = |d: &mut Draw| d.build().unwrap_err();
    let mut d = on();
    d.move_to((0.0, 0.0)).bezier_to::<(f64, f64)>(&[]).close();
    assert!(matches!(err(&mut d), BadCurve(i, NurbsError::Degree(0)) if i == id(0)));
    let mut d = on();
    d.move_to((0.0, 0.0)).line_to((1.0, 0.0)).bezier_to(&[(1.0, f64::NAN), (0.0, 1.0)]).close();
    assert!(matches!(err(&mut d), BadCurve(i, _) if i == id(1)), "{}", err(&mut d));
    let mut d = on();
    d.move_to((0.0, 0.0)).spline_to(&[(1.0, 0.0), (1.0, f64::INFINITY), (0.0, 1.0)]).close();
    assert!(matches!(err(&mut d), BadCurve(..)));
    let mut d = on();
    d.move_to((0.0, 0.0)).spline_to(&[(0.0, 0.0), (0.0, 0.0)]).close();
    assert!(matches!(err(&mut d), BadCurve(..)));
    let mut d = on();
    d.move_to((0.0, 0.0)).spline_with_directions(&[(1.0, 0.0)], Some(Vec2::default()), None);
    assert!(matches!(err(d.close()), BadCurve(..)));
    assert!(matches!(err(on().closed_spline(&[(0.0, 0.0), (1.0, 0.0)])), BadCurve(..)));
    assert_eq!(err(on().closed_spline::<(f64, f64)>(&[])), Empty);
    assert_eq!(err(on().bezier_to(&[(1.0, 0.0)])), NoStart(id(0)));
    // Curves elsewhere: off the current point, and out of the plane.
    let c = curve(1, &[0.0, 0.0, 1.0, 1.0], &[(0.0, 0.0), (1.0, 0.0)], None);
    assert_eq!(err(on().move_to((0.0, 1e-3)).curve_to(&c)), Misplaced(id(0)));
    let up = c.transformed(&Transform::translate(Vec3::Z * 1e-3));
    assert_eq!(err(on().move_to((0.0, 0.0)).curve_to(&up)), Misplaced(id(0)));
    // A curve that starts from a standstill, and one that stops on its way.
    let mut d = on();
    d.move_to((0.0, 0.0)).bezier_to(&[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)]).close();
    assert_eq!(err(&mut d), Cusp(id(0)));
    let mut d = on();
    d.move_to((0.0, 0.0)).bezier_to(&[(2.0, 2.0), (0.0, 2.0), (2.0, 0.0)]).close();
    assert_eq!(err(&mut d), Cusp(id(0)));
    assert_eq!(err(&mut d).to_string(), "segment 0 of wire 0 stops or turns back on the spot");
    // A loop.
    let mut d = on();
    d.move_to((0.0, 0.0)).bezier_to(&[(3.0, 2.0), (-1.0, 2.0), (2.0, 0.0)]).close();
    assert_eq!(err(&mut d), Contact(id(0), id(0)));
    assert_eq!(err(&mut d).to_string(), "segment 0 of wire 0 runs into itself");
    // A figure of eight.
    let eight =
        [(0.0, 0.0), (2.0, 1.0), (3.0, 0.0), (2.0, -1.0), (0.0, 0.1), (-2.0, 1.0), (-2.0, -1.0)];
    assert_eq!(err(on().closed_spline(&eight)), Contact(id(0), id(0)));
    // Around twice.
    let twice: Vec<(f64, f64)> = (0..16)
        .map(|i| {
            let (s, c) = sin_cos(i as f64 * TAU / 8.0);
            let r = 2.0 + 0.3 * sin_cos(i as f64 * TAU / 16.0).0;
            (r * c, r * s)
        })
        .collect();
    assert_eq!(err(on().closed_spline(&twice)), Contact(id(0), id(0)));
    // There and back.
    let mut d = on();
    let arch = [(1.0, 1.0), (2.0, 0.0)];
    d.move_to((0.0, 0.0)).bezier_to(&arch).bezier_to(&[(1.0, 1.0), (0.0, 0.0)]).close();
    assert_eq!(err(&mut d), NoArea(0));
    let mut d = on();
    d.move_to((0.0, 0.0))
        .bezier_to(&[(1e-9, 0.0), (0.0, 1e-9)])
        .line_to((1.0, 0.0))
        .line_to((0.0, 1.0));
    assert_eq!(err(d.close()), ZeroLength(id(0)));
}

#[test]
fn contacts_are_found_to_the_last_digit() {
    use ProfileError::Contact;
    // The top of the arch is at 1, and the lid has its lower side `gap` above it.
    let lid = |gap: f64| {
        let mut d = on();
        d.move_to((0.0, 0.0)).line_to((2.0, 0.0)).bezier_to(&[(1.0, 2.0), (0.0, 0.0)]).close();
        d.rectangle((-1.0, 1.0 + gap), (3.0, 4.0));
        d.build()
    };
    let hit = |d: Result<Profile, ProfileError>| match d {
        Ok(_) => false,
        Err(Contact(..)) => true,
        Err(e) => panic!("{e}"),
    };
    for gap in [-1.0, -1e-3, -1e-7, 0.0, 0.9e-7] {
        assert!(hit(lid(gap)), "{gap}");
    }
    for gap in [1.1e-7, 1e-6, 1e-3] {
        assert!(!hit(lid(gap)), "{gap}");
    }
    // The same with two curves side by side, which is all of their length.
    let strip = |gap: f64| {
        let mut d = on();
        d.move_to((0.0, 0.0))
            .bezier_to(&[(1.0, 2.0), (2.0, 0.0)])
            .line_to((2.0, 5.0))
            .line_to((0.0, 5.0))
            .close();
        d.move_to((0.0, -gap))
            .bezier_to(&[(1.0, 2.0 - gap), (2.0, -gap)])
            .line_to((2.0, -5.0))
            .line_to((0.0, -5.0))
            .close();
        d.build()
    };
    for gap in [-1.0, -1e-3, 0.0, 0.9e-7] {
        assert!(hit(strip(gap)), "{gap}");
    }
    for gap in [1.2e-6, 1e-5, 1e-3] {
        assert!(!hit(strip(gap)), "{gap}");
    }
    // A bow whose ends almost meet.
    for (gap, want) in [(1e-3, false), (1e-6, false), (0.5e-7, true)] {
        let mut d = on();
        d.move_to((gap, 0.0)).bezier_to(&[
            (3.0, 0.0),
            (3.0, 4.0),
            (-3.0, 4.0),
            (-3.0, 0.0),
            (-gap, 0.0),
        ]);
        d.line_to((-0.5, 1.0)).line_to((0.5, 1.0)).close();
        assert_eq!(hit(d.build()), want, "{gap}");
    }
}

#[test]
fn curves_go_on_smoothly_from_their_neighbours() {
    // Lines, arcs and curves that meet with one direction, or with a corner
    // that has no angle.
    let p = built(|d| {
        d.move_to((-4.0, 0.0)).line_to((0.0, 0.0));
        d.spline_with_directions(
            &[(2.0, 0.5), (4.0, 2.0)],
            Some(vec2(1.0, 0.0)),
            Some(vec2(0.0, 1.0)),
        );
        d.arc_to((3.0, 2.0), (2.0, 2.0), Turn::Left).line_to((-4.0, 2.0)).close();
    });
    let b = extrude(&p, Vec3::Z * 0.7).unwrap();
    sound(&b, [7, 15, 10]);
    close(mass::volume(&b), 0.7 * quadrature(&p)[0], "volume");
    let horn = built(|d| {
        // The curve and the arc leave the corner side by side.
        d.move_to((0.0, 0.0)).arc_to((0.0, 3.0), (3.0, 3.0), Turn::Left);
        d.line_to((2.0, 3.0)).bezier_to(&[(2.0, 0.9), (1.0, 0.0), (0.0, 0.0)]).close();
    });
    let b = extrude(&horn, Vec3::Z).unwrap();
    sound(&b, [5, 9, 6]);
    close(mass::volume(&b), quadrature(&horn)[0], "volume of a horn");
}

#[test]
fn nested_free_form_wires() {
    let ring = |d: &mut Draw, k: f64, x: f64| {
        let c = [(2.0, 0.0), (0.8, 1.6), (-0.9, 1.0), (-1.4, -0.2), (-0.6, -1.3), (1.0, -1.1)];
        d.closed_spline(&c.map(|p| (p.0 * k + x, p.1 * k)));
    };
    let p = built(|d| {
        ring(d, 0.2, 0.0);
        ring(d, 1.0, 0.0);
        ring(d, 0.5, 0.1);
        d.circle((0.05, 0.0), 0.05);
        ring(d, 0.5, 9.0);
    });
    let kinds: Vec<_> = p.wires().map(|w| (w.0[0].id.wire, w.1)).collect();
    assert_eq!(kinds, [(0, false), (3, true), (1, false), (2, true), (4, false)]);
    let b = extrude(&p, Vec3::Z).unwrap();
    assert_eq!(b.shells().len(), 3);
    sound(&b, [5 + 6, 10, 0]);
    close(mass::volume(&b), quadrature(&p)[0], "volume");
}

/// Smallest distance between points of a wire that are far apart along it, or
/// zero when it crosses itself, from very many samples.
fn closest_pass(p: &[Segment], samples: usize) -> f64 {
    let steps = samples / p.len();
    let at = |s: &Segment, k: usize| s.point_at(k as f64 / steps as f64);
    let points: Vec<Vec2> = p.iter().flat_map(|s| (0..steps).map(move |k| at(s, k))).collect();
    let n = points.len();
    let at = |i: usize| points[i % n];
    let long = |i: usize| (at(i + 1) - at(i)).norm();
    let total: f64 = (0..n).map(long).sum();
    let mut along = vec![0.0; n];
    for i in 1..n {
        along[i] = along[i - 1] + long(i - 1);
    }
    let mut best = f64::INFINITY;
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (a, b, c, d) = (at(i), at(i + 1), at(j), at(j + 1));
            let side = |p: Vec2, q: Vec2, x: Vec2| (q - p).cross(x - p);
            if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
                return 0.0;
            }
            let way = (along[j] - along[i]).min(total - along[j] + along[i]);
            let gap = (a - c).norm();
            if gap < 0.3 * way {
                best = best.min(gap);
            }
        }
    }
    best
}

fn random_curves(seed: u64) {
    let mut rng = Rng::new(seed);
    let (mut fine, mut met) = (0, 0);
    for i in 0..30 {
        let size = any_size(&mut rng);
        let n = 3 + i % 6;
        let wild = 0.2 + 1.2 * rng.unit();
        let c: Vec<Vec2> = (0..n)
            .map(|k| {
                let (s, c) = sin_cos(TAU * (k as f64 + 0.6 * rng.unit()) / n as f64);
                vec2(c, s) * (size * (1.0 + wild * (rng.unit() - 0.5)))
            })
            .collect();
        let mut d = Profile::on(any_frame(&mut rng, size));
        match i % 3 {
            0 => _ = d.closed_spline(&c),
            1 => _ = d.move_to(c[0]).spline_to(&c[1..]).close(),
            _ => _ = d.move_to(c[0]).bezier_to(&c[1..]).close(),
        }
        match d.build() {
            Ok(p) => {
                // Coarse samples can cross where the curves only come close.
                let segs = p.wires().next().unwrap().0;
                let gap =
                    [400, 6000].map(|n| (n, closest_pass(segs, n))).into_iter().find(|g| g.1 > 0.0);
                assert!(gap.is_some(), "{seed} {i}: accepted, though it crosses itself: {segs:#?}");
                fine += 1;
                close(p.area(), quadrature(&p)[0], "area");
                let h = size * (0.1 + rng.unit());
                let b = extrude(&p, p.frame().z * h).unwrap();
                sound(&b, [b.face_count(), b.edge_count(), b.vertex_count()]);
                close(mass::volume(&b), h * p.area(), "volume");
            }
            Err(ProfileError::Contact(..) | ProfileError::Cusp(_)) => {
                met += 1;
                let segs = d.segments();
                let gap = closest_pass(segs, 400);
                assert!(
                    gap < 0.02 * size,
                    "{seed} {i}: {} with a gap of {gap}: {segs:#?}",
                    d.build().unwrap_err()
                );
            }
            Err(e) => panic!("{seed} {i}: {e}"),
        }
    }
    assert!(fine >= 15, "{fine} fine, {met} that meet themselves");
}

#[test]
fn random_curves_1() {
    random_curves(11);
}

#[test]
fn random_curves_2() {
    random_curves(12);
}

#[test]
fn random_curves_3() {
    random_curves(13);
}

#[test]
fn random_curves_4() {
    random_curves(14);
}

// ----------------------------------------------------------------- revolutions

/// A vase with a foot, a pear standing on the axis, and an egg.
fn vase(d: &mut Draw) {
    d.move_to((0.0, 0.0)).line_to((2.0, 0.0));
    d.spline_with_directions(&[(1.0, 2.0), (2.5, 4.0), (1.5, 6.0)], Some(vec2(0.0, 1.0)), None);
    d.line_to((0.0, 6.0)).close();
}

fn egg(d: &mut Draw) {
    d.move_to((0.0, -2.0)).bezier_to(&[(2.4, -2.0), (1.9, 3.0), (0.0, 3.0)]).close();
}

/// A drop: smooth at its foot and pointed at its top.
fn drop(d: &mut Draw) {
    d.move_to((0.0, -2.0)).bezier_to(&[(3.4, -2.0), (1.0, 1.0), (0.0, 3.0)]).close();
}

fn oval_ring(d: &mut Draw) {
    d.ellipse((4.0, 1.0), (2.0, 1.0), 0.7);
}

fn pear_ring(d: &mut Draw) {
    let c = [(2.0, 0.0), (0.8, 1.6), (-0.9, 1.0), (-1.4, -0.2), (-0.6, -1.3), (1.0, -1.1)];
    d.closed_spline(&c.map(|p| (p.0 + 3.0, p.1)));
}

#[test]
fn turned_curves() {
    let go = |draw: &dyn Fn(&mut Draw), whole, part, half| {
        let (v, a) = pappus(&built(draw));
        turns(draw, whole, part, half, v, (a, 5e-6));
    };
    go(&vase, [3, 2, 0], [5, 9, 6], [4, 6, 4]);
    go(&egg, [1, 0, 0], [3, 3, 2], [2, 2, 2]);
    go(&drop, [1, 0, 0], [3, 3, 2], [2, 2, 2]);
    go(&oval_ring, [1, 0, 0], [3, 2, 0], [3, 2, 0]);
    go(&pear_ring, [1, 0, 0], [3, 2, 0], [3, 2, 0]);
}

#[test]
fn booleans_of_turned_vases() {
    turned_and_combined(&built(|d| {
        d.move_to((0.0, -2.0)).line_to((2.0, -2.0));
        d.spline_with_directions(&[(1.0, 0.0), (2.5, 1.5)], Some(vec2(0.0, 1.0)), None);
        d.line_to((0.0, 1.5)).close();
    }));
}

#[test]
fn booleans_of_turned_eggs() {
    turned_and_combined(&built(egg));
}

#[test]
fn booleans_of_turned_drops() {
    turned_and_combined(&built(drop));
}

#[test]
fn booleans_of_turned_ovals() {
    turned_and_combined(&built(oval_ring));
}

#[test]
fn booleans_of_turned_pears() {
    turned_and_combined(&built(pear_ring));
}

// ----------------------------------------------------------------------- pipes

#[test]
fn curved_profiles_along_paths() {
    // Mitred corners, bends, and both ways of closing.
    let square =
        [vec3(0.0, 0.0, 0.0), vec3(20.0, 0.0, 0.0), vec3(20.0, 20.0, 0.0), vec3(0.0, 20.0, 0.0)];
    // It starts in the middle of a line.
    let mut ring = Path::start(vec3(10.0, 0.0, 0.0));
    ring.line_to(square[1]).line_to(square[2]).line_to(square[3]).line_to(square[0]).close();
    let slanted = Path::rounded(&[Vec3::ZERO, vec3(0.0, 0.0, 9.0), vec3(5.0, 6.0, 14.0)], 0.0);
    let bent = Path::rounded(&[Vec3::ZERO, vec3(0.0, 0.0, 9.0), vec3(5.0, 6.0, 14.0)], 4.0);
    for draw in [&pear as &dyn Fn(&mut Draw), &leaf, &|d: &mut Draw| {
        _ = d.ellipse((0.2, 0.1), (1.0, 0.6), 0.3)
    }] {
        for path in [&ring, &slanted, &bent] {
            let mut d = Profile::on(path.start_frame());
            draw(&mut d);
            let p = d.build().unwrap();
            let b = pipe(&p, path).unwrap();
            sound(&b, [b.face_count(), b.edge_count(), b.vertex_count()]);
            // Every section moves on by the path of its centroid.
            let [area, ..] = quadrature(&p);
            let v = mass::volume(&b);
            assert!((v / (area * path.length()) - 1.0).abs() < 0.2, "{v}");
        }
    }
}

#[test]
fn booleans_of_free_form_pipes() {
    let mut d = Profile::on(bent().start_frame());
    d.closed_spline(&[
        (1.0, 0.0),
        (0.4, 0.8),
        (-0.5, 0.5),
        (-0.7, -0.1),
        (-0.3, -0.6),
        (0.5, -0.5),
    ]);
    combine_with_everything(&pipe(&d.build().unwrap(), &bent()).unwrap());
}

#[test]
fn booleans_of_free_form_extrusions() {
    let f = Frame { o: vec3(0.0, 0.0, -1.3), ..W };
    for draw in [pear, leaf] {
        let mut d = Profile::on(f);
        draw(&mut d);
        let b = extrude(&d.build().unwrap(), vec3(0.3, 0.1, 2.7)).unwrap();
        combine_with_everything(&b);
    }
}

/// Two curves that stay just a little farther than the tolerance from each other for a long
/// way. It takes more steps than there may be to show that.
#[test]
fn curves_that_are_almost_too_close_are_not_accepted() {
    let two = |gap: f64| {
        let arc = |y: f64, ends: [f64; 2]| {
            let middle = vec3(0.0, y - 2e-3, 0.0);
            let points = [vec3(ends[0], y + 2e-3, 0.0), middle, vec3(ends[1], y + 2e-3, 0.0)];
            let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            NurbsCurve::new(2, knots, points.to_vec(), None).unwrap()
        };
        let mut d = Profile::on(Frame::WORLD);
        d.move_to((-2.0, -1.0)).line_to((2.0, -1.0)).line_to((2.0, 2e-3));
        d.curve_to(&arc(0.0, [2.0, -2.0])).close();
        d.move_to((-2.0, gap + 2e-3)).curve_to(&arc(gap, [-2.0, 2.0]));
        d.line_to((2.0, 1.0)).line_to((-2.0, 1.0)).close();
        d.build().map(|_| ())
    };
    assert_eq!(two(1.5 * crate::TOL), Ok(()));
    let close = two(crate::TOL * (1.0 + 2.5e-6));
    assert!(matches!(close, Err(ProfileError::NotProved(..))), "{close:?}");
    let touch = two(0.5 * crate::TOL);
    assert!(matches!(touch, Err(ProfileError::Contact(..))), "{touch:?}");
}
