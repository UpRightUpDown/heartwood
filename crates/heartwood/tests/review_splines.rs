//! What a review of the splines and free-form surfaces found. Each ignored test
//! shows one fault, and docs/research/review-splines.md says where it comes from.
//! The other tests hold what the review could not break.

use heartwood::TOL;
use heartwood::boolean::{Op, boolean};
use heartwood::geom::Free;
use heartwood::geom::nurbs::{Hom, NurbsCurve, NurbsSurface, Spacing};
use heartwood::mass::mass;
use heartwood::math::{Frame, Point, Vec3, poly, powf, sin_cos, vec::vec2, vec::vec3};
use heartwood::sweep::extrude_surface;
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
#[ignore = "a crease behind a piece with a short range of parameters is passed over, and the solid has 3000 for 4000 mm3"]
fn a_crease_behind_a_short_piece_is_a_crease() {
    // A gable roof. The first side takes up 1e-10 of the parameters and 11 mm of space.
    let s = roof(1, vec![0.0, 0.0, 1e-10, 1.0, 1.0], &[(0.0, 0.0), (10.0, 5.0), (20.0, 0.0)]);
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
#[ignore = "borders that are 0.96 mm apart count as the same, because only nine points are compared"]
fn surfaces_with_different_borders_do_not_end_together() {
    let [a, b] = [0.0, 1.0].map(|a| Free::new(&sheet(a)).unwrap());
    assert!(!a.ends_with(&b, TOL));
}

#[test]
#[ignore = "the union of two solids on one surface loses 19 of 8125 mm3 and does not pass the check"]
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
#[ignore = "a corner made with three equal control points is not found, and a mesh of the solid takes minutes and gigabytes"]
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
#[ignore = "curves are brought to one set of knots by moving their starts by 1 mm"]
fn making_curves_compatible_does_not_move_them() {
    let ends = |first: Option<f64>| {
        let mut points = vec![vec3(0.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), vec3(3.0, 0.0, 0.0)];
        points.extend(first.map(|_| vec3(4.0, 1.0, 0.0)));
        let inner: Vec<f64> = first.into_iter().collect();
        NurbsCurve::new(2, knots(2, &inner, 1.0), points, None).unwrap()
    };
    let curves = [ends(Some(5e-13)), ends(Some(5e-13))];
    let Ok(same) = NurbsCurve::make_compatible(&curves) else { return };
    for (a, b) in curves.iter().zip(&same) {
        assert!(a.eval(0.0).dist(b.eval(0.0)) < TOL);
    }
}

#[test]
#[ignore = "the size of the shape decides what is closed: a gap of 2e-4 mm is, and one of 5e-8 mm is not"]
fn ends_meet_when_they_are_closer_than_the_tolerance() {
    let large = circle(0.0, 1e5, TAU - 2e-9);
    let gap = |c: &NurbsCurve| c.eval(c.domain().0).dist(c.eval(c.domain().1));
    assert!(gap(&large) > 1000.0 * TOL && !large.is_closed());
    let small = circle(0.0, 1.0, TAU - 5e-8);
    assert!(gap(&small) < TOL && small.is_closed());
}

#[test]
#[ignore = "the size of the surface decides what is a pole: a side of 1e-5 mm is, and one of 1e-8 mm is not"]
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
#[ignore = "index out of bounds"]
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
#[ignore = "panics in f64::clamp, where the same call on a curve is an error"]
fn a_surface_over_an_empty_domain() {
    let s = roof(1, vec![0.0, 0.0, 0.5, 1.0, 1.0], &[(0.0, 0.0), (10.0, 5.0), (20.0, 0.0)]);
    let _ = s.with_domain((1.0, 0.0), (0.0, 1.0));
}

#[test]
#[ignore = "panics above degree 16, and loses a root when the product of two coefficients is too small for a number"]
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
#[ignore = "the search stops after 80 steps without saying so: 1.18e-7 for a root at 1.83e-7"]
fn a_root_is_found_to_the_last_digits() {
    // -1e-13 (1 - t)^3 + 3 t^2 (1 - t) + t^3, with 60 digits.
    let root = 1.8257414694617503e-7;
    let mut out = Vec::new();
    poly::bernstein_roots(&[-1e-13, 0.0, 1.0, 1.0], &mut |t| out.push(t));
    assert_eq!(out.len(), 1);
    assert!((out[0] - root).abs() < 1e-15, "{:e}", out[0]);
}

#[test]
#[ignore = "solved without a check of the result: at degree 15 some curves miss their points by millimetres"]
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
#[ignore = "the distance from the end is taken as one minus the other one when a net is cut"]
fn a_box_holds_its_point_with_uneven_weights() {
    let points = vec![Vec3::ZERO, vec3(1.0, 2.0, 0.0), vec3(3.0, -1.0, 0.0), vec3(4.0, 0.0, 1.0)];
    let k = vec![0.1, 0.1, 0.1, 0.1, 0.7, 0.7, 0.7, 0.7];
    let c = NurbsCurve::new(3, k, points, Some(vec![1e9, 1e9, 1e9, 1.0])).unwrap();
    for i in 1..200 {
        let t = 0.7 - 1.8e-12 * i as f64;
        assert!(c.bbox(t, t).grow(1e-12).contains(c.eval(t)), "at {t}");
    }
}

#[test]
#[ignore = "a range over the seam is cut off at the end of the domain, and the box misses points by 6.9 mm"]
fn a_box_of_a_range_over_the_seam_holds_it() {
    let s = NurbsSurface::cylinder_patch(&Frame::WORLD, 10.0, (0.0, TAU), (0.0, 20.0)).unwrap();
    let f = Free::new(&s).unwrap();
    let b = f.bbox_of((6.0, 7.0), (0.0, 5.0)).grow(1e-9);
    for i in 0..=20 {
        assert!(b.contains(f.eval(vec2(6.0 + 0.05 * i as f64, 1.0))));
    }
}

#[test]
#[ignore = "next to a pole the normal is extrapolated from places far away: 0.27 rad off"]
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
}

#[test]
#[ignore = "the promised gap is as large as the distance itself on a surface of 100 m"]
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
#[ignore = "corners and creases have two limits, 1e-6 and 1.414e-6"]
fn a_curve_and_its_wall_bend_at_the_same_places() {
    let row = [(0.0, 0.0), (1.0, 0.0), (2.0, 1.2e-6)];
    let s = roof(1, vec![0.0, 0.0, 1.0, 2.0, 2.0], &row);
    assert_eq!(s.iso_v(0.0).corners(), s.creases(false).collect::<Vec<_>>());
}

#[test]
#[ignore = "one control point is dropped without a word, and the curve starts 50 mm away"]
fn a_curve_starts_at_its_first_control_point_or_is_refused() {
    let points = vec![Vec3::ZERO, vec3(0.0, 50.0, 0.0), vec3(10.0, 0.0, 0.0), vec3(20.0, 0.0, 0.0)];
    if let Ok(c) = NurbsCurve::new(2, knots(2, &[1e-15], 1.0), points, None) {
        assert!(c.eval(0.0).norm() < TOL, "{:?}", c.eval(0.0));
    }
}

// An ordinary input that is refused.

#[test]
#[ignore = "refused, because the common factor of the weights of a section is not taken out"]
fn a_loft_does_not_depend_on_a_common_factor_of_weights() {
    let ring = |k: usize, factor: f64| {
        let c = circle(5.0 * k as f64, [5.0, 8.0][k % 2], TAU);
        let points: Vec<Hom> = c.control_points().iter().map(|h| h.map(|x| x * factor)).collect();
        NurbsCurve::from_homogeneous(2, c.knots().to_vec(), points).unwrap()
    };
    let plain = NurbsSurface::loft(&[0, 1, 2, 3].map(|k| ring(k, 1.0)), 3).unwrap();
    let other = NurbsSurface::loft(&[ring(0, 1.0), ring(1, 4.0), ring(2, 1.0), ring(3, 1.0)], 3);
    let other = other.unwrap();
    for i in 0..=10 {
        let p = other.eval(1.0, 0.1 * i as f64);
        let uv = plain.project(p, None);
        assert!(plain.eval(uv.x, uv.y).dist(p) < 1e-9);
    }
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
