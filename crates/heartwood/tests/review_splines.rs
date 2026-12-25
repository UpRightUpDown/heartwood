//! What a review of the splines and free-form surfaces found, as tests from the
//! outside. docs/research/review-splines.md says where each of them comes from.

use heartwood::TOL;
use heartwood::boolean::{Op, boolean};
use heartwood::geom::{Free, FreeError};
use heartwood::geom::nurbs::{Hom, NurbsCurve, NurbsError, NurbsSurface, Spacing};
use heartwood::mass::mass;
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Point, Transform, Vec3, poly, powf, powi, sin_cos};
use heartwood::sweep::{SweepError, extrude_surface};
use heartwood::topo::check::check;
use std::f64::consts::TAU;

/// Random numbers with a fixed seed (xorshift).
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.unit() * n as f64) as usize
    }
    fn decades(&mut self, a: f64, b: f64) -> f64 {
        powf(10.0, self.range(a, b))
    }
    fn point(&mut self, size: f64) -> Point {
        let mut c = || self.range(-size, size);
        vec3(c(), c(), c())
    }
}

/// Knots from 0 to `end` with the given ones between.
fn knots(degree: usize, inner: &[f64], end: f64) -> Vec<f64> {
    [vec![0.0; degree + 1], inner.to_vec(), vec![end; degree + 1]].concat()
}

/// A straight wall over the plane curve with these points `(x, z)`, 20 deep in `y`.
fn roof(degree: usize, knots: Vec<f64>, row: &[(f64, f64)]) -> NurbsSurface {
    let line = |y: f64| row.iter().map(move |&(x, z)| vec3(x, y, z));
    let points = line(0.0).chain(line(20.0)).collect();
    NurbsSurface::new(degree, 1, knots, vec![0.0, 0.0, 20.0, 20.0], points, None).unwrap()
}

fn circle(z: f64, r: f64, end: f64) -> NurbsCurve {
    NurbsCurve::arc(&Frame::WORLD.at(Vec3::Z * z), r, 0.0, end).unwrap()
}

// Wrong solids.

#[test]
fn a_crease_behind_a_short_piece_is_a_crease() {
    // A gable roof. The first side takes up 1e-10 of the parameters and 11 mm of space.
    let s = roof(1, vec![0.0, 0.0, 1e-10, 1.0, 1.0], &[(0.0, 0.0), (10.0, 5.0), (20.0, 0.0)]);
    assert_eq!(s.creases(false).collect::<Vec<_>>(), [1e-10]);
    assert_eq!(s.iso_v(0.0).corners(), [1e-10]);
    let Ok(b) = extrude_surface(&s, Vec3::Z * -10.0) else { return };
    check(&b, TOL).unwrap();
    assert!((mass(&b).volume - 4000.0).abs() < 1e-3, "{}", mass(&b).volume);
}

/// A curved sheet whose far border is `20 (1 + a u (1 - u) (1/2 - u))`, so that all
/// sheets have the same corners and the same middle of that border.
fn sheet(a: f64) -> NurbsSurface {
    let bulge = [0.0, a / 6.0, -a / 6.0, 0.0];
    let height = [0.0, 0.0, 5.0 / 3.0, 5.0];
    let at = |i: usize, y: f64| vec3(40.0 * i as f64 / 3.0, y * (1.0 + bulge[i]), height[i]);
    let points = [0.0, 20.0].iter().flat_map(|&y| (0..4).map(move |i| at(i, y))).collect();
    NurbsSurface::new(3, 1, knots(3, &[], 1.0), knots(1, &[], 1.0), points, None).unwrap()
}

#[test]
fn surfaces_with_different_borders_do_not_end_together() {
    let [a, b] = [0.0, 1.0].map(|a| Free::new(&sheet(a)).unwrap());
    assert!(!a.ends_with(&b, TOL));
    // The same control points with other weights are another surface.
    let points: Vec<Point> = (0..9).map(|k| vec3((k % 3) as f64, (k / 3) as f64, 0.0)).collect();
    let weighed = |w: f64| {
        let weights = (0..9).map(|k| if k == 1 { w } else { 1.0 }).collect();
        Free::new(&patch(2, 2, points.clone(), Some(weights))).unwrap()
    };
    assert!(!weighed(1.0).ends_with(&weighed(1.001), TOL));
    assert!(weighed(1.0).ends_with(&weighed(1.0 + 1e-9), TOL));
}

#[test]
fn a_surface_ends_with_itself_drawn_in_another_way() {
    let row = [(0.0, 0.0), (3.0, 4.0), (9.0, 5.0), (12.0, 1.0)].map(|(x, z)| vec3(x, 0.0, z));
    let weights = Some(vec![1.0, 2.0, 1.5, 1.0]);
    let c = NurbsCurve::new(3, knots(3, &[], 1.0), row.to_vec(), weights).unwrap();
    let wall = |c: &NurbsCurve| NurbsSurface::extrude(c, Vec3::Y, 0.0, 7.0).unwrap();
    let plain = wall(&c);
    let ways = [
        plain.swapped(),
        plain.reversed_u(),
        plain.reversed_v().swapped(),
        plain.reversed_u().reversed_v(),
        wall(&c.insert_knot(0.3, 1).unwrap().insert_knot(0.7, 2).unwrap()),
        wall(&c.elevate_degree(2).unwrap()),
    ];
    let own = Free::new(&plain).unwrap();
    for (k, s) in ways.iter().enumerate() {
        let other = Free::new(s).unwrap();
        assert!(own.ends_with(&other, TOL) && other.ends_with(&own, TOL), "{k}");
        let shifted = Free::new(&s.transformed(&Transform::translate(Vec3::Z * 1e-6))).unwrap();
        assert!(!own.ends_with(&shifted, TOL), "{k}");
    }
    let shorter = Free::new(&plain.trimmed((0.0, 1.0), (0.0, 0.99)).unwrap()).unwrap();
    assert!(!own.ends_with(&shorter, TOL));
}

#[test]
fn a_union_keeps_what_only_one_of_two_sheets_has() {
    let [a, b] = [0.0, 1.0].map(|a| extrude_surface(&sheet(a), Vec3::Z * -10.0).unwrap());
    // The bulge is the integral of 800 u (1 - u) (1/2 - u) from 0 to 1/2, times 10.
    for (a, b) in [(&a, &b), (&b, &a)] {
        let c = boolean(a, b, Op::Union).unwrap();
        check(&c, TOL).unwrap();
        assert!((mass(&c).volume - 8125.0).abs() < 1e-6, "{}", mass(&c).volume);
    }
}

#[test]
fn a_corner_from_equal_control_points_is_a_corner() {
    // The same roof with simple knots. The derivative is zero at the ridge.
    let row = [
        (0.0, 0.0),
        (3.0, 1.5),
        (6.0, 3.0),
        (10.0, 5.0),
        (10.0, 5.0),
        (10.0, 5.0),
        (14.0, 3.0),
        (17.0, 1.5),
        (20.0, 0.0),
    ];
    let s = roof(3, knots(3, &[1.0, 2.0, 3.0, 4.0, 5.0], 6.0), &row);
    let c = s.iso_v(0.0);
    let turn = c.d1(3.0 - 1e-6).1.angle(c.d1(3.0 + 1e-6).1);
    assert!(turn > 0.9, "{turn}");
    assert_eq!(c.corners(), [3.0]);
    assert_eq!(s.creases(false).collect::<Vec<_>>(), [3.0]);
    assert!(Free::new(&s).is_err());
}

#[test]
fn a_corner_behind_a_step_that_moves_nothing_is_a_corner() {
    // Both sides of the ridge end in a level step of the length `a`. The shape
    // turns from it within a^2 / 10 mm.
    let ridge = |a: f64| {
        let row = [(0.0, 0.0), (10.0 - a, 5.0), (10.0, 5.0), (10.0 + a, 5.0), (20.0, 0.0)];
        roof(2, knots(2, &[1.0, 1.0], 2.0), &row)
    };
    assert_eq!(ridge(1e-4).iso_v(0.0).corners(), [1.0]);
    assert_eq!(ridge(1e-4).creases(false).collect::<Vec<_>>(), [1.0]);
    assert_eq!(ridge(1e-2).iso_v(0.0).corners(), [0.0; 0]);
    assert_eq!(ridge(1e-2).creases(false).next(), None);
}

#[test]
fn making_curves_compatible_does_not_move_them() {
    let ends = |first: Option<f64>| {
        let mut points = vec![vec3(0.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), vec3(3.0, 0.0, 0.0)];
        points.extend(first.map(|_| vec3(4.0, 1.0, 0.0)));
        let inner: Vec<f64> = first.into_iter().collect();
        NurbsCurve::new(2, knots(2, &inner, 1.0), points, None).unwrap()
    };
    for second in [Some(5e-13), Some(4.5e-13), None] {
        let curves = [ends(Some(5e-13)), ends(second)];
        let same = NurbsCurve::make_compatible(&curves).unwrap();
        for (a, b) in curves.iter().zip(&same) {
            for t in [0.0, 1e-6, 0.3, 1.0] {
                assert!(a.eval(t).dist(b.eval(t)) < TOL, "{second:?} at {t}");
            }
        }
    }
    // Over the domain of the first curve the knot is the start itself, and that
    // would drop a control point.
    let row = [vec3(0.0, 0.0, 5.0), vec3(1.0, 0.0, 5.0), vec3(3.0, 0.0, 5.0)];
    let k = knots(2, &[], 1.0).iter().map(|k| k + 1e6).collect();
    let far = NurbsCurve::new(2, k, row.to_vec(), None).unwrap();
    let both = NurbsCurve::make_compatible(&[far, ends(Some(1e-12))]);
    assert!(matches!(both, Err(NurbsError::Discontinuous { knot: 1e6 })), "{both:?}");
}

#[test]
fn ends_meet_when_they_are_closer_than_the_tolerance() {
    let large = circle(0.0, 1e5, TAU - 2e-9);
    let gap = |c: &NurbsCurve| c.eval(c.domain().0).dist(c.eval(c.domain().1));
    assert!(gap(&large) > 1000.0 * TOL && !large.is_closed());
    let small = circle(0.0, 1.0, TAU - 5e-8);
    assert!(gap(&small) < TOL && small.is_closed());
    // A straight line has two ends, however short it is.
    let line = NurbsCurve::line(Vec3::ZERO, Vec3::X * 5e-8, 0.0, 1.0).unwrap();
    assert!(!line.is_closed());
}

#[test]
fn a_pole_is_a_side_shorter_than_the_tolerance() {
    let fan = |size: f64, side: f64| {
        let at = |k: usize| {
            let (x, y) = ((k % 4) as f64 / 3.0, (k / 4) as f64 / 3.0);
            let wide = if y == 0.0 { side } else { y * size };
            vec3((x - 0.5) * wide, y * size, 0.1 * x * y * y * size)
        };
        let k = || knots(3, &[], 1.0);
        NurbsSurface::new(3, 3, k(), k(), (0..16).map(at).collect(), None).unwrap()
    };
    assert_eq!(Free::new(&fan(1.0, 1e-8)).unwrap().poles().len(), 1);
    assert_eq!(Free::new(&fan(1e5, 1e-5)).unwrap().poles().len(), 0);
}

// Panics.

#[test]
fn a_loft_through_a_section_with_a_knot_near_its_start() {
    let section = |z: f64, first: Option<f64>| {
        let mut points = vec![vec3(0.0, 0.0, z), vec3(1.0, 2.0, z), vec3(3.0, 0.0, z)];
        points.extend(first.map(|_| vec3(4.0, 1.0, z)));
        let inner: Vec<f64> = first.into_iter().collect();
        NurbsCurve::new(2, knots(2, &inner, 1.0), points, None).unwrap()
    };
    let sections = [section(0.0, Some(5e-13)), section(1.0, None), section(2.0, None)];
    // A loft or an error are both fine.
    let _ = NurbsSurface::loft(&sections, 2);
}

#[test]
fn a_surface_over_an_empty_domain() {
    let s = roof(1, vec![0.0, 0.0, 0.5, 1.0, 1.0], &[(0.0, 0.0), (10.0, 5.0), (20.0, 0.0)]);
    for bad in [(1.0, 0.0), (1.0, 1.0), (0.0, f64::INFINITY), (f64::NAN, 1.0)] {
        assert!(s.with_domain(bad, (0.0, 1.0)).is_err(), "{bad:?}");
        assert!(s.with_domain((0.0, 1.0), bad).is_err(), "{bad:?}");
    }
    let t = s.with_domain((3.0, 5.0), (-1.0, 1.0)).unwrap();
    assert!(t.eval(3.5, 0.0).dist(s.eval(0.25, 10.0)) < 1e-14);
}

#[test]
fn roots_of_odd_polynomials() {
    let roots = |c: &[f64]| {
        let mut out = Vec::new();
        poly::bernstein_roots(c, &mut |t| out.push(t));
        out
    };
    assert_eq!(roots(&[1e-170, -1e-170]), [0.5]);
    let mut c = [1.0; 18];
    c[0] = -1.0;
    assert_eq!(roots(&c).len(), 1);
}

// Results that are off.

#[test]
fn a_root_is_found_to_the_last_digits() {
    // -1e-13 (1 - t)^3 + 3 t^2 (1 - t) + t^3, with 60 digits.
    let root = 1.8257414694617503e-7;
    let mut out = Vec::new();
    poly::bernstein_roots(&[-1e-13, 0.0, 1.0, 1.0], &mut |t| out.push(t));
    assert_eq!(out.len(), 1);
    assert!((out[0] - root).abs() < 1e-15, "{:e}", out[0]);
}

#[test]
fn an_interpolation_passes_through_its_points_or_refuses() {
    let mut rng = Rng(0x5151);
    for degree in [3, 5, 9, 11, 15] {
        for _ in 0..200 {
            let mut x = 0.0;
            let mut next = || {
                x += rng.decades(-3.0, 0.0);
                vec3(x, sin_cos(3.0 * x).0, 0.0)
            };
            let points: Vec<Point> = (0..24).map(|_| next()).collect();
            let free = (None, None);
            let Ok(c) = NurbsCurve::interpolate(&points, degree, Spacing::Chord, free) else {
                continue;
            };
            let mut t = 0.0;
            for (i, p) in points.iter().enumerate() {
                t += if i > 0 { p.dist(points[i - 1]) } else { 0.0 };
                let off = c.eval(t).dist(*p);
                assert!(off < TOL, "degree {degree}: {off:e}");
            }
        }
    }
}

#[test]
fn a_box_holds_its_point_with_uneven_weights() {
    let points = vec![Vec3::ZERO, vec3(1.0, 2.0, 0.0), vec3(3.0, -1.0, 0.0), vec3(4.0, 0.0, 1.0)];
    let k = vec![0.1, 0.1, 0.1, 0.1, 0.7, 0.7, 0.7, 0.7];
    let c = NurbsCurve::new(3, k, points, Some(vec![1e9, 1e9, 1e9, 1.0])).unwrap();
    for i in 1..200 {
        let t = 0.7 - 1.8e-12 * i as f64;
        for (a, b) in [(t, t), (t, 0.7), (0.1, t)] {
            assert!(c.bbox(a, b).grow(1e-12).contains(c.eval(t)), "{t} in {a} to {b}");
        }
    }
}

#[test]
fn a_box_of_a_range_over_the_seam_holds_it() {
    let s = NurbsSurface::cylinder_patch(&Frame::WORLD, 10.0, (0.0, TAU), (0.0, 20.0)).unwrap();
    let f = Free::new(&s).unwrap();
    let b = f.bbox_of((6.0, 7.0), (0.0, 5.0)).grow(1e-9);
    for i in 0..=20 {
        assert!(b.contains(f.eval(vec2(6.0 + 0.05 * i as f64, 1.0))));
    }
}

#[test]
fn a_normal_beside_a_pole_is_that_of_the_derivatives() {
    let far = (0..3).map(|i| vec3(i as f64, 1000.0, (i * i) as f64));
    let points = std::iter::repeat_n(Vec3::ZERO, 3).chain(far).collect();
    let weights = vec![100.0, 1.0, 1.0, 1.0, 0.01, 100.0];
    let k = |p: usize| knots(p, &[], 1.0);
    let s = NurbsSurface::new(2, 1, k(2), k(1), points, Some(weights)).unwrap();
    // The surface is a cone over the far border. All normals on the ruling at
    // u = 0 are the same.
    let want = vec3(-1.0, 0.0, 1.0).unit();
    for v in [0.5, 1e-2, 1e-4, 1e-6, 0.0] {
        let off = s.normal(0.0, v).angle(want);
        assert!(off < 1e-2, "{off} at v = {v}");
    }
    // Far from the origin the derivatives next to a pole are mostly rounding.
    for far in [0.0, 1e3, 1e6] {
        let f = Frame::WORLD.at(vec3(far, -far, far));
        let half = 0.25 * TAU;
        let ball = NurbsSurface::sphere_patch(&f, 1.0, (0.0, TAU), (-half, half)).unwrap();
        for i in 0..=40 {
            let v = half - powf(10.0, -0.25 * i as f64);
            let (p, n) = (ball.eval(0.7, v), ball.normal(0.7, v));
            let off = n.dist((p - f.o).unit());
            assert!(off < 1e-7 + 3e-7 * far.sqrt(), "{off:e} at {i}, {far:e} away");
        }
    }
}

#[test]
fn the_gap_of_a_closest_point_is_near_rounding() {
    let at = |k: usize| vec3((k % 3) as f64, (k / 3) as f64, 0.1 * ((k % 3) * (k / 3)) as f64);
    let k = || knots(2, &[], 1.0);
    let points = (0..9).map(|k| at(k) * 1e5).collect();
    let s = NurbsSurface::new(2, 2, k(), k(), points, None).unwrap();
    let p = s.eval(0.3, 0.4) + s.normal(0.3, 0.4) * 0.01;
    // The comment says 1e-14 of the distance to the farthest point, so 3e-9.
    let (_, gap) = s.closest(p);
    assert!(gap < 1e-7, "{gap:e}");
}

#[test]
fn a_closest_point_is_found_where_both_derivatives_are_almost_parallel() {
    // A strip of 1000 mm by 1 um whose sides are 1e-6 rad apart.
    let corners = [(0.0, 0.0), (1e3, 0.0), (1e3, 1e-3), (2e3, 1e-3)];
    let s = patch(1, 1, corners.map(|(x, y)| vec3(x, y, 0.0)).to_vec(), None);
    for (u, v) in [(0.3, 0.6), (0.8, 0.1), (0.5, 0.95)] {
        let p = s.eval(u, v);
        let uv = s.project(p + Vec3::Z * 0.01, Some(vec2(0.5, 0.5)));
        let off = s.eval(uv.x, uv.y).dist(p);
        assert!(off < TOL, "{off:e} at {u}, {v}");
    }
}

#[test]
fn a_curve_and_its_wall_bend_at_the_same_places() {
    for (angle, bent) in [(1.2e-6, false), (1.6e-6, true)] {
        let row = [(0.0, 0.0), (1.0, 0.0), (2.0, angle)];
        let s = roof(1, vec![0.0, 0.0, 1.0, 2.0, 2.0], &row);
        assert_eq!(s.iso_v(0.0).corners().len(), bent as usize, "{angle}");
        assert_eq!(s.creases(false).count(), bent as usize, "{angle}");
    }
}

#[test]
fn a_curve_starts_at_its_first_control_point_or_is_refused() {
    let points = vec![Vec3::ZERO, vec3(0.0, 50.0, 0.0), vec3(10.0, 0.0, 0.0), vec3(20.0, 0.0, 0.0)];
    if let Ok(c) = NurbsCurve::new(2, knots(2, &[1e-15], 1.0), points, None) {
        assert!(c.eval(0.0).norm() < TOL, "{:?}", c.eval(0.0));
    }
}

// An ordinary input that is refused.

#[test]
fn a_loft_does_not_depend_on_a_common_factor_of_weights() {
    let ring = |k: usize, factor: f64| {
        let c = circle(5.0 * k as f64, [5.0, 8.0][k % 2], TAU);
        let points: Vec<Hom> = c.control_points().iter().map(|h| h.map(|x| x * factor)).collect();
        NurbsCurve::from_homogeneous(2, c.knots().to_vec(), points).unwrap()
    };
    let plain = NurbsSurface::loft(&[0, 1, 2, 3].map(|k| ring(k, 1.0)), 3).unwrap();
    let other = NurbsSurface::loft(&[ring(0, 1.0), ring(1, 4.0), ring(2, 1.0), ring(3, 1.0)], 3);
    let other = other.unwrap();
    let ruled = |f: f64| NurbsSurface::ruled(&ring(0, 1.0), &ring(1, f)).unwrap();
    assert!(ruled(1.0).eval(1.0, 0.3).dist(ruled(4.0).eval(1.0, 0.3)) < 1e-14);
    for i in 0..=10 {
        let p = other.eval(1.0, 0.1 * i as f64);
        let uv = plain.project(p, None);
        assert!(plain.eval(uv.x, uv.y).dist(p) < 1e-9);
    }
}

// What the tests of the kernel did not notice when it was taken out.

/// A patch of one degree each way over the unit square.
fn patch(p: usize, q: usize, points: Vec<Point>, weights: Option<Vec<f64>>) -> NurbsSurface {
    NurbsSurface::new(p, q, knots(p, &[], 1.0), knots(q, &[], 1.0), points, weights).unwrap()
}

#[test]
fn a_cone_of_normals_allows_for_rounding_far_from_the_origin() {
    // A flat patch of 1 um, 1 km up. Its homogeneous points are exact and all
    // normals are z, but the points themselves are off by 1e-10 mm.
    let mut rng = Rng(0xC0DE);
    for k in 0..200 {
        let weights: [f64; 4] = if k % 2 == 0 {
            // One factor per row and one per column.
            let [a, b, c, d] = [0; 4].map(|_| (1 + rng.pick(30)) as f64);
            [a * c, b * c, a * d, b * d]
        } else {
            [0; 4].map(|_| (1 + rng.pick(900)) as f64)
        };
        let at = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
        let step = 2f64.powi(-10);
        let points = at.iter().zip(weights).map(|(&(x, y), w)| {
            [x * step * w, y * step * w, 1e6 * w, w]
        });
        let ends = || knots(1, &[], 1.0);
        let s = NurbsSurface::from_homogeneous(1, 1, ends(), ends(), points.collect()).unwrap();
        let cone = s.patch(0, 0).normal_cone();
        let off = Vec3::Z.angle(cone.axis);
        assert!(off <= cone.half_angle, "{weights:?}: {off:e}");
        assert!(k % 2 == 1 || cone.half_angle < 1e-4, "{weights:?}: {}", cone.half_angle);
    }
}

#[test]
fn a_cone_of_normals_holds_them_for_weights_that_are_almost_a_product() {
    let mut rng = Rng(0xBEEF);
    for _ in 0..4000 {
        let (p, q) = (1 + rng.pick(3), 1 + rng.pick(3));
        let row: Vec<f64> = (0..8).map(|_| rng.decades(-0.5, 0.5)).collect();
        let (mut points, mut weights) = (Vec::new(), Vec::new());
        for j in 0..=q {
            for i in 0..=p {
                let flat = vec3(i as f64 / p as f64, j as f64 / q as f64, 0.0);
                points.push(flat + rng.point(1e-4));
                weights.push(row[i] * row[4 + j] * (1.0 + rng.range(-2.4e-4, 2.4e-4)));
            }
        }
        let s = patch(p, q, points, Some(weights));
        let cone = s.patch(0, 0).normal_cone();
        for k in 0..100 {
            let n = s.normal((k % 10) as f64 / 9.0, (k / 10) as f64 / 9.0);
            assert!(n.angle(cone.axis) <= cone.half_angle + 1e-12);
        }
    }
    // A bent sheet with a little sag the other way, where steps within the rows
    // and columns alone give a cone that is too narrow by up to 1e-8.
    for _ in 0..500 {
        let (rise, sag) = (rng.range(0.1, 0.9), rng.decades(-4.5, -3.0));
        let factor = [0; 6].map(|_| rng.decades(-0.3, 0.3));
        let (mut points, mut weights) = (Vec::new(), Vec::new());
        for (i, j) in (0..9).map(|k| (k % 3, k / 3)) {
            let z = if i == 1 { rise } else { 0.0 } + if j == 1 { sag } else { 0.0 };
            points.push(vec3(i as f64, j as f64, z));
            weights.push(factor[i] * factor[3 + j] * [1.0 - 2.4e-4, 1.0 + 2.4e-4][rng.pick(2)]);
        }
        let s = patch(2, 2, points, Some(weights));
        let cone = s.patch(0, 0).normal_cone();
        for k in 0..26 {
            let n = s.normal((k % 2) as f64, (k / 2) as f64 / 12.0);
            assert!(n.angle(cone.axis) <= cone.half_angle + 1e-12);
        }
    }
}

#[test]
fn a_flat_sheet_is_not_pushed_along_itself() {
    // Rounding turns such a sheet a little to either side of the motion.
    let mut rng = Rng(0xF1A7);
    for _ in 0..500 {
        let (o, a, b) = (rng.point(100.0), rng.point(10.0), rng.point(10.0));
        let s = patch(1, 1, vec![o, o + a, o + b, o + a + b], None);
        let by = a * rng.range(-1.0, 1.0) + b * rng.range(-1.0, 1.0);
        assert_eq!(extrude_surface(&s, by).err(), Some(SweepError::Flat));
    }
}

#[test]
fn a_margin_does_not_fold_between_the_places_that_are_compared() {
    // The first step from the border at u = 0 is long at v = 0, 1/2 and 1, and
    // short at 0.21.
    let first = [1.0, -2.395, 4.395, 1.0];
    let row = |j: usize| [0.0, first[j], 2.0, 3.0].map(|x| vec3(x, j as f64, 0.0));
    let f = Free::new(&patch(3, 3, (0..4).flat_map(row).collect(), None)).unwrap();
    let ((u0, _), (v0, v1)) = f.surface().domain();
    assert!(u0 < f.border().0.0);
    for i in 0..=1000 {
        let (_, du, dv) = f.surface().d1(u0, v0 + (v1 - v0) * i as f64 / 1000.0);
        assert!(du.cross(dv).z > 0.0, "folded at {i}");
    }
}

#[test]
fn a_kink_among_several_knots_close_together_is_found_once() {
    // The ridge of the roof has two double knots, with a piece of 1e-9 mm between.
    let ridge = |bend: f64| {
        let (a, b) = (vec3(10.0, 0.0, 5.0), vec3(10.0 + 1e-9, 0.0, 5.0));
        let end = vec3(20.0, 0.0, 10.0 - bend);
        let points = vec![Vec3::ZERO, a * 0.5, a, a.lerp(b, 0.5), b, b.lerp(end, 0.5), end];
        NurbsCurve::new(2, knots(2, &[0.4, 0.4, 0.6, 0.6], 1.0), points, None).unwrap()
    };
    assert_eq!(ridge(10.0).corners(), [0.4]);
    assert_eq!(ridge(1e-3).corners(), [0.4]);
    // The short piece itself points 0.46 rad away from its neighbours.
    assert_eq!(ridge(0.0).corners(), [0.0; 0]);
    let wall = |c: &NurbsCurve| NurbsSurface::extrude(c, Vec3::Y, 0.0, 20.0).unwrap();
    assert_eq!(wall(&ridge(10.0)).creases(false).collect::<Vec<_>>(), [0.4]);
    assert_eq!(wall(&ridge(0.0)).creases(false).next(), None);
    assert!(Free::new(&wall(&ridge(10.0))).is_err() && Free::new(&wall(&ridge(0.0))).is_ok());
}

#[test]
fn a_short_piece_of_a_tight_arc_is_no_kink() {
    // Two joints that are 5e-8 mm apart on an arc with a radius of 0.02 mm. The
    // pieces before and after differ by 2.5e-6 rad, which is what the arc bends.
    let c = NurbsCurve::arc(&Frame::WORLD, 0.02, 0.0, 1.0).unwrap();
    let c = c.insert_knot(0.5, 2).unwrap().insert_knot(0.5 + 2.5e-6, 2).unwrap();
    assert_eq!(c.breaks().len(), 4);
    assert_eq!(c.corners(), [0.0; 0]);
    // Pieces of one to a hundred times the tolerance. The chord of such a piece is
    // not its tangent.
    for r in [0.05, 0.3, 2.0, 100.0] {
        for k in 0..=20 {
            let length = powf(10.0, -7.0 + 0.1 * k as f64);
            let c = NurbsCurve::arc(&Frame::WORLD, r, 0.0, 1.0).unwrap();
            let c = c.insert_knot(0.5, 2).unwrap().insert_knot(0.5 + length / r, 2).unwrap();
            assert_eq!(c.corners(), [0.0; 0], "radius {r}, piece of {length:e}");
            let wall = NurbsSurface::extrude(&c, Vec3::Z, 0.0, 1.0).unwrap();
            assert_eq!(wall.creases(false).next(), None, "radius {r}, piece of {length:e}");
        }
    }
    // A rod that is little thicker than the tolerance.
    let rod = NurbsSurface::cylinder_patch(&Frame::WORLD, 1.000001e-7, (0.0, TAU), (0.0, 7.5));
    assert_eq!(rod.unwrap().creases(false).next(), None);
}

#[test]
fn a_surface_that_is_drawn_together_in_the_middle_is_creased_there() {
    // Two cones that touch with their tips, as one surface.
    let line = |z: f64| vec3(z, 0.0, z);
    let k = vec![0.0, 0.0, 1.0, 2.0, 2.0];
    let c = NurbsCurve::new(1, k, vec![line(-1.0), line(0.0), line(1.0)], None).unwrap();
    let s = NurbsSurface::revolve(&c, Vec3::ZERO, Vec3::Z, 0.0, TAU).unwrap();
    assert_eq!(s.creases(true).collect::<Vec<_>>(), [1.0]);
}

#[test]
fn a_part_over_the_seam_keeps_its_shape_when_the_ends_have_other_weights() {
    // The weights of one quarter of a circle grow by a factor. That moves the
    // parameters and not the shape, and the last weight is 9 times the first one.
    let c = circle(0.0, 5.0, TAU);
    let mut points = c.control_points().to_vec();
    let n = points.len();
    for (k, f) in [(n - 2, 3.0), (n - 1, 9.0)] {
        points[k] = points[k].map(|x| x * f);
    }
    let c = NurbsCurve::from_homogeneous(2, c.knots().to_vec(), points).unwrap();
    assert!(c.is_closed());
    let (from, to) = (5.0, 5.0 + 0.5 * TAU);
    let part = c.trimmed(from, to).unwrap();
    for i in 0..=100 {
        let t = from + (to - from) * i as f64 / 100.0;
        assert!(part.eval(t).dist(c.eval(t)) < 1e-13, "at {t}");
        assert!((part.eval(t).norm() - 5.0).abs() < 1e-13);
    }
}

#[test]
fn the_normal_at_a_point_where_two_rows_meet_is_that_of_the_ruling() {
    // The surface is v^2 times a curve, so du, dv and their change are all zero
    // at v = 0.
    let far = [vec3(0.0, 1.0, 0.0), vec3(1.0, 1.0, 1.0), vec3(2.0, 1.0, 0.5)];
    let points = [vec![Vec3::ZERO; 6], far.to_vec()].concat();
    let s = patch(2, 2, points, None);
    for i in 0..=10 {
        let u = 0.1 * i as f64;
        let off = s.normal(u, 0.0).dist(s.normal(u, 1.0));
        assert!(off < 1e-6, "{off:e} at {u}");
    }
}

#[test]
fn roots_of_high_multiplicity_are_reported() {
    // Bernstein coefficients of (t - r)^n: all products of n factors -r or 1 - r.
    for (r, n) in [(0.3, 3), (0.62, 3), (0.3, 5), (0.71, 7), (0.5, 2), (0.5, 4)] {
        let c: Vec<f64> =
            (0..=n).map(|i| powi(1.0 - r, i as u32) * powi(-r, (n - i) as u32)).collect();
        let mut out = Vec::new();
        poly::bernstein_roots(&c, &mut |t| out.push(t));
        // Rounding of 1e-16 in the value moves such a root by its n-th root.
        let off = powf(1e-15, 1.0 / n as f64);
        assert!(!out.is_empty() && out.iter().all(|t| (t - r).abs() < off), "{r}^{n}: {out:?}");
    }
}

#[test]
fn knots_far_out_have_the_digits_for_the_shape_or_are_refused() {
    // A smooth bend of 8 mm between two straight parts, on a range of 1e-12 of the
    // parameters. The numbers there are 1e-3 mm apart.
    let wave = |h: f64| {
        let row = [(0, 0), (2, 0), (5, 0), (10, 0), (10, 5), (10, 7), (10, 20)];
        let row = row.map(|(x, z)| (x as f64, z as f64));
        roof(2, knots(2, &[0.5, 0.5, 0.5 + h, 0.5 + h], 1.0), &row)
    };
    let kind = |s: &NurbsSurface| Free::new(s).err();
    assert!(matches!(kind(&wave(1e-12)), Some(FreeError::Uneven { along_v: false, .. })));
    assert_eq!(kind(&wave(1e-3)), None);
}

// What held.

#[test]
fn grids_give_the_bits_of_single_points_for_all_degrees() {
    let mut rng = Rng(77);
    for p in 1..=15 {
        for q in 1..=15 {
            let n = (p + 1) * (q + 1);
            let points = (0..n).map(|_| rng.point(1.0)).collect();
            let weights = (p % 3 > 0).then(|| (0..n).map(|_| rng.decades(-2.0, 2.0)).collect());
            let (k, l) = (knots(p, &[], 0.7), knots(q, &[], 0.3));
            let s = NurbsSurface::new(p, q, k, l, points, weights).unwrap();
            let us = [0.0, 0.1, 0.35, 0.69, 0.7];
            let vs = [0.0, 0.07, 0.3];
            let mut out = vec![Default::default(); 15];
            s.d2_grid(&us, &vs, &mut out);
            for (k, d) in out.iter().enumerate() {
                assert_eq!(*d, s.d2(us[k % 5], vs[k / 5]), "{p} by {q}");
            }
        }
    }
}

/// A sheet over the unit square times `size`, folded by `angle` along `u` = 1.
fn folded(rng: &mut Rng, (p, q): (usize, usize), angle: f64, size: f64, far: f64) -> NurbsSurface {
    let o = rng.point(far);
    let (s, c) = sin_cos(angle);
    let mut points = Vec::new();
    for j in 0..=q {
        for i in 0..=2 * p {
            let x = i as f64 / p as f64 - 1.0;
            let (x, z) = if x > 0.0 { (x * c, x * s) } else { (x, 0.0) };
            points.push(o + vec3(x, j as f64 / q as f64, z) * size);
        }
    }
    let weights = (0..points.len()).map(|_| rng.decades(-1.0, 1.0)).collect();
    let k = [vec![0.0; p + 1], vec![1.0; p], vec![2.0; p + 1]].concat();
    NurbsSurface::new(p, q, k, knots(q, &[], 1.0), points, Some(weights)).unwrap()
}

#[test]
fn creases_are_found_and_smooth_joints_are_not_creases() {
    let mut rng = Rng(0xABCDEF);
    for _ in 0..1500 {
        let degrees = (1 + rng.pick(6), 1 + rng.pick(6));
        let (size, far) = (rng.decades(-1.0, 4.0), [0.0, 1e4, 1e6][rng.pick(3)]);
        let flat = folded(&mut rng, degrees, 0.0, size, far);
        assert_eq!(flat.creases(false).next(), None, "{degrees:?} {size} {far}");
        // Rounding of the points hides smaller angles far away.
        let least = 1e-5 + 1e-11 * (far / size);
        let angle = (least * rng.decades(0.0, 5.0)).min(3.0);
        let bent = folded(&mut rng, degrees, angle, size, far);
        assert_eq!(bent.creases(false).next(), Some(1.0), "{degrees:?} {angle} {size} {far}");
    }
}

#[test]
fn an_extruded_sheet_never_turns_over() {
    // Steep sheets of which about one in five folds. Those have to be refused.
    let mut rng = Rng(0x5EED);
    let (mut made, mut refused) = (0, 0);
    for _ in 0..300 {
        let (p, q) = (1 + rng.pick(4), 1 + rng.pick(4));
        let steep = rng.decades(-1.0, 1.0);
        let flat =
            |k: usize| vec3((k % (p + 1)) as f64 / p as f64, (k / (p + 1)) as f64 / q as f64, 0.0);
        let points = (0..(p + 1) * (q + 1)).map(|k| flat(k) * 10.0 + rng.point(steep)).collect();
        let s =
            NurbsSurface::new(p, q, knots(p, &[], 1.0), knots(q, &[], 1.0), points, None).unwrap();
        let turned = (0..2500).any(|k| {
            let (_, a, b) = s.d1((k % 50) as f64 / 49.0, (k / 50) as f64 / 49.0);
            a.cross(b).z <= 0.0
        });
        match extrude_surface(&s, Vec3::Z * 5.0) {
            Ok(_) => {
                made += 1;
                assert!(!turned);
            }
            Err(_) => refused += 1,
        }
    }
    assert!(made > 100 && refused > 20, "{made} {refused}");
}
