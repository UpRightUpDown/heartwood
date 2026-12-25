use super::*;
use crate::geom::free::{Free, FreeError};
use crate::math::{Frame, HALF_PI, Transform, Vec2, sin_cos};
use std::f64::consts::{PI, TAU};

/// Small deterministic random number generator (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    fn point(&mut self, size: f64) -> Point {
        let mut c = || self.range(-size, size);
        Vec3::new(c(), c(), c())
    }
    /// Random clamped knots on [0, 1], some of them repeated.
    fn knots(&mut self, degree: usize, count: usize) -> Vec<f64> {
        let mut inner: Vec<f64> = Vec::new();
        while inner.len() < count - degree - 1 {
            let t = self.next();
            let times = 1 + (self.next() * self.next() * degree as f64) as usize;
            for _ in 0..times.min(count - degree - 1 - inner.len()) {
                inner.push(t);
            }
        }
        inner.sort_unstable_by(f64::total_cmp);
        let mut k = vec![0.0; degree + 1];
        k.extend(inner);
        k.extend(vec![1.0; degree + 1]);
        k
    }
    fn weights(&mut self, n: usize) -> Option<Vec<f64>> {
        (self.next() < 0.6).then(|| (0..n).map(|_| self.range(0.2, 4.0)).collect())
    }
    fn curve(&mut self, degree: usize, count: usize, size: f64) -> NurbsCurve {
        let points = (0..count).map(|_| self.point(size)).collect();
        let (knots, weights) = (self.knots(degree, count), self.weights(count));
        NurbsCurve::new(degree, knots, points, weights).unwrap()
    }
    /// A bumpy sheet over the square [0, size]^2.
    fn surface(&mut self, p: usize, q: usize, nu: usize, nv: usize, size: f64) -> NurbsSurface {
        let mut points = Vec::new();
        for j in 0..nv {
            for i in 0..nu {
                let at = |i: usize, n: usize| i as f64 / (n - 1) as f64 * size;
                points.push(
                    Vec3::new(at(i, nu), at(j, nv), 0.0)
                        + self.point(0.3 * size / nu.max(nv) as f64)
                        + Vec3::Z * self.range(-0.2, 0.2) * size,
                );
            }
        }
        let (ku, kv) = (self.knots(p, nu), self.knots(q, nv));
        let weights = self.weights(nu * nv);
        NurbsSurface::new(p, q, ku, kv, points, weights).unwrap()
    }
}

fn frame() -> Frame {
    Frame::from_zx(Vec3::new(1.0, -2.0, 0.5), Vec3::new(1.0, 2.0, 3.0), Vec3::X)
}

/// Checks that two curves trace the same points at the same parameters.
fn same_curve(a: &NurbsCurve, b: &NurbsCurve, tol: f64) {
    let (t0, t1) = b.domain();
    for i in 0..=200 {
        let t = t0 + (t1 - t0) * i as f64 / 200.0;
        let d = a.eval(t).dist(b.eval(t));
        assert!(d <= tol, "{d:e} apart at {t}");
    }
}

/// de Boor's recurrence written out from its definition, to check against.
fn reference_eval(c: &NurbsCurve, t: f64) -> Point {
    fn n(i: usize, p: usize, u: &[f64], t: f64) -> f64 {
        if p == 0 {
            return if u[i] <= t && t < u[i + 1] { 1.0 } else { 0.0 };
        }
        let part = |a: f64, b: f64| if b == 0.0 { 0.0 } else { a / b };
        part(t - u[i], u[i + p] - u[i]) * n(i, p - 1, u, t)
            + part(u[i + p + 1] - t, u[i + p + 1] - u[i + 1]) * n(i + 1, p - 1, u, t)
    }
    let mut sum = [0.0; 4];
    for (i, h) in c.control_points().iter().enumerate() {
        let b = n(i, c.degree(), c.knots(), t);
        (0..4).for_each(|l| sum[l] += h[l] * b);
    }
    project(&sum)
}

#[test]
fn a_rational_circle_is_round_at_every_parameter() {
    for (a0, a1) in [(0.0, TAU), (0.3, 1.0), (-2.0, 2.5), (1.0, 1.0 + 1e-3)] {
        let c = NurbsCurve::arc(&Frame::WORLD, 1.0, a0, a1).unwrap();
        for i in 0..=1000 {
            let t = a0 + (a1 - a0) * i as f64 / 1000.0;
            let (p, d) = c.d1(t);
            assert!((p.norm() - 1.0).abs() < 1e-14);
            assert!(p.dot(d).abs() < 1e-14 * (1.0 + 1.0 / (a1 - a0)));
            let (s, co) = sin_cos(t);
            assert!(p.dist(Vec3::new(co, s, 0.0)) < 0.017);
        }
        assert_eq!(c.is_closed(), a1 - a0 == TAU);
    }
}

#[test]
fn conics_are_exact() {
    let f = frame();
    let e = NurbsCurve::ellipse_arc(&f, 3.0, 2.0, 0.2, 5.0).unwrap();
    let h = NurbsCurve::hyperbola_arc(&f, 3.0, 2.0, -1.0, 2.5).unwrap();
    let p = NurbsCurve::parabola_arc(&f, 0.7, -1.0, 3.0).unwrap();
    for i in 0..=100 {
        let x = i as f64 / 100.0;
        let at = |c: &NurbsCurve| f.to_local(c.eval(c.domain().0 * (1.0 - x) + c.domain().1 * x));
        let q = at(&e);
        assert!((q.x * q.x / 9.0 + q.y * q.y / 4.0 - 1.0).abs() < 1e-14);
        let q = at(&h);
        assert!((q.x * q.x / 9.0 - q.y * q.y / 4.0 - 1.0).abs() < 1e-12);
        let (q, t) = (at(&p), -1.0 + 4.0 * x);
        assert!(q.dist(Vec3::new(0.7 * t * t, 1.4 * t, 0.0)) < 1e-14);
    }
}

#[test]
fn evaluation_matches_the_definition_for_all_degrees() {
    let mut rng = Rng(1);
    for degree in 1..=9 {
        for extra in [1, 2, 5, 12] {
            let c = rng.curve(degree, degree + extra, 10.0);
            for _ in 0..40 {
                let t = rng.next();
                let d = c.eval(t).dist(reference_eval(&c, t));
                assert!(d < 1e-12, "degree {degree}: {d:e}");
            }
        }
    }
}

#[test]
fn curve_derivatives_match_central_differences() {
    let mut rng = Rng(2);
    for degree in 1..=9 {
        let c = rng.curve(degree, degree + 4, 1.0);
        for span in c.spans() {
            let t = 0.4 * span.t0 + 0.6 * span.t1;
            let h = 1e-4 * (span.t1 - span.t0);
            let (p, d1, d2) = c.d2(t);
            assert_eq!((p, d1), c.d1(t));
            assert_eq!(p, c.eval(t));
            let (a, b) = (c.d1(t - h), c.d1(t + h));
            let size = 1.0 / (span.t1 - span.t0);
            assert!(
                ((b.0 - a.0) / (2.0 * h)).dist(d1) < 1e-5 * size,
                "degree {degree}"
            );
            assert!(
                ((b.1 - a.1) / (2.0 * h)).dist(d2) < 1e-4 * size * size,
                "degree {degree}"
            );
        }
    }
}

#[test]
fn surface_derivatives_match_central_differences() {
    let mut rng = Rng(3);
    for (p, q) in [
        (1, 1),
        (2, 2),
        (3, 3),
        (3, 1),
        (2, 1),
        (5, 5),
        (2, 4),
        (9, 7),
        (1, 6),
    ] {
        let s = rng.surface(p, q, p + 3, q + 3, 1.0);
        for patch in s.patches() {
            let (u, v) = (
                0.4 * patch.u.0 + 0.6 * patch.u.1,
                0.7 * patch.v.0 + 0.3 * patch.v.1,
            );
            let (lu, lv) = (patch.u.1 - patch.u.0, patch.v.1 - patch.v.0);
            let (hu, hv) = (1e-4 * lu, 1e-4 * lv);
            let d = s.d2(u, v);
            assert_eq!((d.p, d.du, d.dv), s.d1(u, v));
            assert_eq!(d.p, s.eval(u, v));
            let (a, b) = (s.d1(u - hu, v), s.d1(u + hu, v));
            let (e, f) = (s.d1(u, v - hv), s.d1(u, v + hv));
            let near = |x: Vec3, y: Vec3, scale: f64| {
                assert!(x.dist(y) * scale < 1e-3, "({p}, {q}): {x:?} {y:?}");
            };
            near((b.0 - a.0) / (2.0 * hu), d.du, 100.0 * lu);
            near((f.0 - e.0) / (2.0 * hv), d.dv, 100.0 * lv);
            near((b.1 - a.1) / (2.0 * hu), d.duu, lu * lu);
            near((b.2 - a.2) / (2.0 * hu), d.duv, lu * lv);
            near((f.1 - e.1) / (2.0 * hv), d.duv, lu * lv);
            near((f.2 - e.2) / (2.0 * hv), d.dvv, lv * lv);
        }
    }
}

#[test]
fn a_grid_gives_the_same_bits_as_single_points() {
    let mut rng = Rng(4);
    for (p, q) in [(3, 3), (2, 2), (4, 3), (1, 1)] {
        let s = rng.surface(p, q, 9, 8, 5.0);
        let ts: Vec<f64> = (0..=23).map(|i| i as f64 / 23.0).collect();
        let mut points = vec![Point::ZERO; 24 * 5];
        let mut first = vec![(Point::ZERO, Vec3::ZERO, Vec3::ZERO); 24 * 5];
        s.eval_grid(&ts, &ts[3..8], &mut points);
        let mut second = vec![SurfaceD2::default(); 24 * 5];
        s.d1_grid(&ts, &ts[3..8], &mut first);
        s.d2_grid(&ts, &ts[3..8], &mut second);
        for j in 0..5 {
            for i in 0..24 {
                assert_eq!(points[i + 24 * j], s.eval(ts[i], ts[3 + j]));
                assert_eq!(first[i + 24 * j], s.d1(ts[i], ts[3 + j]));
                let (d, e) = (&second[i + 24 * j], s.d2(ts[i], ts[3 + j]));
                assert_eq!((d.p, d.du, d.dv), (e.p, e.du, e.dv));
                assert_eq!((d.duu, d.duv, d.dvv), (e.duu, e.duv, e.dvv));
            }
        }
    }
}

#[test]
fn editing_a_curve_does_not_change_its_shape() {
    let mut rng = Rng(5);
    for degree in 1..=7 {
        for _ in 0..6 {
            let c = rng.curve(degree, degree + 6, 1.0);
            let t = rng.range(0.05, 0.95);
            let more = c.insert_knot(t, degree + 3).unwrap();
            assert!(more.knots().iter().filter(|&&k| k == t).count() == degree);
            same_curve(&c, &more, 1e-13);
            let up = c.elevate_degree(2).unwrap();
            assert_eq!(up.degree(), degree + 2);
            same_curve(&c, &up, 1e-12);
            // Elevation keeps the smoothness, so it adds one knot per break.
            let breaks = c.spans().len() + 1;
            assert_eq!(up.knots().len(), c.knots().len() + 2 * breaks);
            let (a, b) = c.split(t).unwrap();
            assert_eq!((a.domain(), b.domain()), ((0.0, t), (t, 1.0)));
            same_curve(&c, &a, 1e-13);
            same_curve(&c, &b, 1e-13);
            let back = c.reversed();
            for i in 0..=50 {
                let t = i as f64 / 50.0;
                assert!(back.eval(1.0 - t).dist(c.eval(t)) < 1e-12);
            }
        }
    }
}

#[test]
fn closed_curves_wrap_round_and_trim_over_the_seam() {
    let c = NurbsCurve::arc(&frame(), 2.0, 0.0, TAU).unwrap();
    assert!(c.is_closed());
    assert!(c.eval(0.5).dist(c.eval(0.5 + 3.0 * TAU)) < 1e-14);
    let part = c.trimmed(5.0, 7.5).unwrap();
    assert_eq!(part.domain(), (5.0, 7.5));
    same_curve(&c, &part, 1e-13);
    let part = c.trimmed(TAU, TAU + 1.0).unwrap();
    same_curve(&c, &part, 1e-13);
    assert!(c.trimmed(0.0, 7.0).is_err());
    // A projection over the seam answers in the range it was given.
    let p = c.eval(0.4) * 1.0;
    let t = c.project(p, None, (5.0, 7.5));
    assert!((t - (0.4 + TAU)).abs() < 1e-12, "{t}");
    let half = c.trimmed(0.0, PI).unwrap();
    assert!(!half.is_closed());
}

#[test]
fn unclamped_knots_are_clamped() {
    // A uniform periodic cubic through its unclamped form.
    let ring: Vec<Point> = (0..8)
        .map(|i| {
            let (s, c) = sin_cos(i as f64 * TAU / 8.0);
            Vec3::new(c, s, 0.1 * c * s)
        })
        .collect();
    let points: Vec<Point> = (0..11).map(|i| ring[i % 8]).collect();
    let knots: Vec<f64> = (0..15).map(|i| i as f64).collect();
    let c = NurbsCurve::new(3, knots, points, None).unwrap();
    assert_eq!(c.domain(), (3.0, 11.0));
    assert!(c.is_closed());
    // At a uniform knot the cubic is (a + 4 b + c) / 6.
    for i in 0..=8 {
        let want = (ring[i % 8] + ring[(i + 1) % 8] * 4.0 + ring[(i + 2) % 8]) / 6.0;
        assert!(c.eval(3.0 + i as f64).dist(want) < 1e-14);
    }
}

#[test]
fn bad_input_is_an_error() {
    let pts = |n: usize| {
        (0..n)
            .map(|i| Vec3::new(i as f64, 0.0, 0.0))
            .collect::<Vec<_>>()
    };
    let new =
        |d, k: &[f64], n, w: Option<Vec<f64>>| NurbsCurve::new(d, k.to_vec(), pts(n), w).err();
    let k4 = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    assert_eq!(new(3, &k4, 4, None), None);
    assert_eq!(new(0, &k4, 4, None), Some(NurbsError::Degree(0)));
    assert_eq!(new(99, &k4, 4, None), Some(NurbsError::Degree(99)));
    assert_eq!(
        new(3, &k4, 3, None),
        Some(NurbsError::PointCount { needed: 4, got: 3 })
    );
    assert_eq!(
        new(3, &k4, 5, None),
        Some(NurbsError::KnotCount { needed: 9, got: 8 })
    );
    assert_eq!(
        new(1, &[0.0, 1.0, 0.5, 2.0], 2, None),
        Some(NurbsError::Knots)
    );
    assert_eq!(
        new(1, &[0.0, f64::NAN, 0.5, 2.0], 2, None),
        Some(NurbsError::Knots)
    );
    assert_eq!(new(1, &[1.0; 4], 2, None), Some(NurbsError::EmptyDomain));
    assert_eq!(
        new(1, &[0.0; 0], 0, None),
        Some(NurbsError::PointCount { needed: 2, got: 0 })
    );
    let jump = [0.0, 0.0, 0.5, 0.5, 1.0, 1.0];
    assert_eq!(
        new(1, &jump, 4, None),
        Some(NurbsError::Discontinuous { knot: 0.5 })
    );
    for w in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            new(3, &k4, 4, Some(vec![1.0, 1.0, w, 1.0])),
            Some(NurbsError::Weight)
        );
    }
    assert!(
        NurbsCurve::new(
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![Vec3::splat(f64::NAN); 2],
            None
        )
        .is_err()
    );
    assert!(NurbsSurface::new(1, 1, vec![], vec![], vec![], None).is_err());
    assert!(
        NurbsSurface::new(1, 1, vec![0.0, 0.0, 1.0, 1.0], vec![0.0, 1.0], pts(4), None).is_err()
    );
    assert!(NurbsCurve::arc(&Frame::WORLD, -1.0, 0.0, 1.0).is_err());
    assert!(NurbsCurve::arc(&Frame::WORLD, 1.0, 0.0, 7.0).is_err());
    assert!(NurbsCurve::arc(&Frame::WORLD, f64::NAN, 0.0, 1.0).is_err());
    assert!(NurbsCurve::interpolate(&[Vec3::X; 5], 3, Spacing::Chord, (None, None)).is_err());
    assert!(NurbsCurve::interpolate(&[], 3, Spacing::Chord, (None, None)).is_err());
    let c = NurbsCurve::arc(&Frame::WORLD, 1.0, 0.0, 1.0).unwrap();
    assert!(c.split(0.0).is_err() && c.trimmed(-1.0, 0.5).is_err() && c.trimmed(0.5, 0.5).is_err());
    assert!(c.elevate_degree(20).is_err());
    // Odd queries still give an answer.
    assert_eq!(c.project(Vec3::X, None, (f64::NAN, f64::NAN)), 0.0);
    assert!(
        c.project(Vec3::splat(f64::NAN), None, (0.0, 1.0))
            .is_finite()
    );
    assert!(c.project(Vec3::splat(1e300), None, (0.0, 1.0)).is_finite());
    assert!(c.eval(f64::INFINITY).is_finite());
}

#[test]
fn curve_projection_finds_the_global_minimum() {
    let mut rng = Rng(6);
    for round in 0..150 {
        let degree = 1 + round % 7;
        let c = rng.curve(degree, degree + 1 + round % 9, 1.0);
        for far in [0.5, 2.0, 1e4] {
            let p = rng.point(far);
            let (a, b) = (rng.range(0.0, 0.3), rng.range(0.6, 1.0));
            let range = if round % 2 == 0 { (0.0, 1.0) } else { (a, b) };
            let t = c.project(p, None, range);
            assert!(t >= range.0 && t <= range.1);
            let found = c.eval(t).dist(p);
            for i in 0..=600 {
                let s = range.0 + (range.1 - range.0) * i as f64 / 600.0;
                let d = c.eval(s).dist(p);
                assert!(
                    found <= d * (1.0 + 1e-13),
                    "{found} at {t}, {d} at {s}, round {round}"
                );
            }
        }
        // A point on the curve is found again.
        let p = c.eval(rng.next());
        assert!(c.eval(c.project(p, None, (0.0, 1.0))).dist(p) < 1e-13);
    }
}

#[test]
fn surface_projection_finds_the_global_minimum() {
    let mut rng = Rng(7);
    for round in 0..60 {
        let (p, q) = (1 + round % 4, 1 + (round / 4) % 4);
        let s = rng.surface(p, q, p + 1 + round % 4, q + 1 + round % 3, 1.0);
        let ts: Vec<f64> = (0..=60).map(|i| i as f64 / 60.0).collect();
        let mut grid = vec![Point::ZERO; 61 * 61];
        s.eval_grid(&ts, &ts, &mut grid);
        for far in [0.4, 2.0, 1e4] {
            let t = Vec3::new(0.5, 0.5, 0.0) + rng.point(far);
            let uv = s.project(t, None);
            let found = s.eval(uv.x, uv.y).dist(t);
            let sampled = grid.iter().map(|g| g.dist(t)).fold(f64::INFINITY, f64::min);
            assert!(
                found <= sampled * (1.0 + 1e-13),
                "round {round}: {found} {sampled}"
            );
        }
        let on = s.eval(rng.next(), rng.next());
        let uv = s.project(on, None);
        assert!(s.eval(uv.x, uv.y).dist(on) < 1e-12);
    }
}

#[test]
fn projection_copes_with_points_at_the_same_distance_from_everything() {
    let f = frame();
    let c = NurbsCurve::arc(&f, 2.0, 0.0, TAU).unwrap();
    for h in [0.0, 1.0, 100.0] {
        let p = f.to_world(Vec3::new(0.0, 0.0, h));
        let t = c.project(p, None, (0.0, TAU));
        assert!((c.eval(t).dist(p) - (4.0 + h * h).sqrt()).abs() < 1e-13 * (1.0 + h));
    }
    let v = (-HALF_PI, HALF_PI);
    let ball = NurbsSurface::sphere_patch(&f, 2.0, (0.0, TAU), v).unwrap();
    let uv = ball.project(f.o, None);
    assert!((ball.eval(uv.x, uv.y).dist(f.o) - 2.0).abs() < 1e-14);
    // The axis of a cone is a line of equal distances at each height.
    let cone = NurbsSurface::cone_patch(&f, 1.0, 0.4, (0.0, TAU), (0.0, 5.0)).unwrap();
    let p = f.to_world(Vec3::new(0.0, 0.0, 4.0));
    let uv = cone.project(p, None);
    let (tan, cos) = (0.4f64.tan(), sin_cos(0.4).1);
    let want = (1.0 + 4.0 * tan) * cos;
    assert!((cone.eval(uv.x, uv.y).dist(p) - want).abs() < 1e-13);
}

#[test]
fn projection_finds_points_on_sheets_with_uneven_knots() {
    // Steep and flat parts next to each other make many places on the sheet
    // that are closer than all others around them.
    let mut rng = Rng(9);
    for round in 0..40 {
        let degree = 2 + round % 4;
        let mut knots = || {
            let mut at = 0.0;
            let mut k = vec![0.0; degree + 1];
            for i in 0..6 {
                at += 10f64.powf(rng.range(-5.0, 0.0));
                k.extend(vec![at; if i < 5 { 1 } else { degree + 1 }]);
            }
            k
        };
        let (ku, kv) = (knots(), knots());
        let (n, end) = (degree + 6, [ku[degree + 6], kv[degree + 6]]);
        let place = |k: &[f64], i: usize| k[i + 1..=i + degree].iter().sum::<f64>() / degree as f64;
        let points = (0..n * n)
            .map(|i| {
                let (x, y) = (place(&ku, i % n) / end[0], place(&kv, i / n) / end[1]);
                Vec3::new(20.0 * x, 20.0 * y, rng.range(-4.0, 4.0))
            })
            .collect();
        let s = NurbsSurface::new(degree, degree, ku, kv, points, None).unwrap();
        let (u, v) = s.breaks();
        for i in 0..36 {
            let (a, b) = (rng.next(), rng.next());
            let at = |t: &[f64], i: usize, k: f64| t[i] + (t[i + 1] - t[i]) * k;
            let p = s.eval(at(u, i % 6, a), at(v, i / 6, b));
            let uv = s.project(p, None);
            let off = s.eval(uv.x, uv.y).dist(p);
            assert!(off < 1e-10, "round {round}, patch {i}: {off:e} from a point on the sheet");
        }
    }
}

#[test]
fn projection_works_at_all_sizes() {
    for size in [1e-9, 1e-3, 1.0, 1e6] {
        let mut rng = Rng(8);
        let c = rng.curve(3, 9, size);
        let s = rng.surface(3, 3, 6, 6, size);
        for _ in 0..20 {
            let p = rng.point(size);
            let t = c.project(p, None, (0.0, 1.0));
            let (q, d) = c.d1(t);
            if t > 0.0 && t < 1.0 && !c.knots().contains(&t) {
                assert!(
                    (q - p).dot(d).abs() < 1e-10 * d.norm() * size,
                    "size {size}"
                );
            }
            let on = s.eval(rng.next(), rng.next());
            let uv = s.project(on, None);
            assert!(s.eval(uv.x, uv.y).dist(on) < 1e-12 * size, "size {size}");
        }
    }
}

#[test]
fn projection_follows_a_hint_and_wraps_round() {
    let f = frame();
    let torus = NurbsSurface::torus_patch(&f, 3.0, 1.0, (0.0, TAU), (0.0, TAU)).unwrap();
    assert!(torus.closed_u() && torus.closed_v());
    let mut rng = Rng(9);
    for _ in 0..200 {
        let (u, v) = (rng.range(0.0, TAU), rng.range(0.0, TAU));
        let p = torus.eval(u, v) + torus.normal(u, v) * rng.range(-0.3, 0.3);
        let global = torus.project(p, None);
        assert!(torus.eval(global.x, global.y).dist(torus.eval(u, v)) < 1e-12);
        let near = Vec2::new(u + rng.range(-0.05, 0.05), v + rng.range(-0.05, 0.05));
        let local = torus.project_local(p, near);
        assert!(torus.eval(local.x, local.y).dist(torus.eval(u, v)) < 1e-12);
    }
    // Two shapes of hint at a pole.
    let half = (-HALF_PI, HALF_PI);
    let ball = NurbsSurface::sphere_patch(&f, 1.0, (0.0, TAU), half).unwrap();
    for u in [0.0, 2.0, 5.0] {
        let p = ball.eval(2.5, 1.4);
        let uv = ball.project(p, Some(Vec2::new(u, HALF_PI)));
        assert!(
            ball.eval(uv.x, uv.y).dist(p) < 1e-12,
            "{}",
            ball.eval(uv.x, uv.y).dist(p)
        );
    }
}

#[test]
fn very_different_weights_are_handled() {
    let mut rng = Rng(10);
    for _ in 0..40 {
        let weights: Vec<f64> = (0..8).map(|i| [1e-6, 1.0, 1e6][(i * 5 + 1) % 3]).collect();
        let points: Vec<Point> = (0..8).map(|_| rng.point(1.0)).collect();
        let c = NurbsCurve::new(3, rng.knots(3, 8), points, Some(weights)).unwrap();
        let p = rng.point(1.0);
        let t = c.project(p, None, (0.0, 1.0));
        let found = c.eval(t).dist(p);
        for i in 0..=5000 {
            let d = c.eval(i as f64 / 5000.0).dist(p);
            assert!(found <= d * (1.0 + 1e-10), "{found} {d}");
        }
    }
}

#[test]
fn boxes_hold_their_part_of_the_shape() {
    let mut rng = Rng(11);
    for round in 0..40 {
        let c = rng.curve(1 + round % 5, 9, 1.0);
        let s = rng.surface(1 + round % 3, 2, 6, 5, 1.0);
        let (a, b) = (rng.range(0.0, 0.5), rng.range(0.5, 1.0));
        let (cb, sb) = (
            c.bbox(a, b).grow(1e-14),
            s.bbox((a, b), (0.2, a + 0.3)).grow(1e-14),
        );
        for i in 0..=100 {
            let x = i as f64 / 100.0;
            assert!(cb.contains(c.eval(a + (b - a) * x)));
            assert!(sb.contains(s.eval(a + (b - a) * x, 0.2 + (a + 0.1) * (x * 7.0).fract())));
        }
    }
    let c = NurbsCurve::arc(&Frame::WORLD, 1.0, 0.0, TAU).unwrap();
    let b = c.bbox(6.0, 6.5);
    assert!(b.contains(c.eval(0.0)) && b.diagonal() < 0.6);
}

#[test]
fn surfaces_of_revolution_are_exact_with_normals_outwards() {
    let f = frame();
    let mut rng = Rng(12);
    let (full, half) = ((0.0, TAU), (-HALF_PI, HALF_PI));
    let cylinder = NurbsSurface::cylinder_patch(&f, 2.0, full, (-1.0, 3.0)).unwrap();
    let cone = NurbsSurface::cone_patch(&f, 2.0, 0.3, (0.5, 4.0), (0.0, 3.0)).unwrap();
    let ball = NurbsSurface::sphere_patch(&f, 2.0, full, half).unwrap();
    let torus = NurbsSurface::torus_patch(&f, 3.0, 1.0, full, full).unwrap();
    let (tan, cos) = (0.3f64.tan(), sin_cos(0.3).1);
    assert!(cylinder.closed_u() && !cylinder.closed_v() && ball.closed_u() && !ball.closed_v());
    assert!(!cone.closed_u());
    for _ in 0..200 {
        let (x, y) = (rng.next(), rng.next());
        let at = |s: &NurbsSurface| {
            let ((u0, u1), (v0, v1)) = s.domain();
            let (u, v) = (u0 + (u1 - u0) * x, v0 + (v1 - v0) * y);
            let q = f.to_local(s.eval(u, v));
            (q, f.dir_to_local(s.normal(u, v)), Vec3::new(q.x, q.y, 0.0))
        };
        let (_, n, r) = at(&cylinder);
        assert!((r.norm() - 2.0).abs() < 1e-14 && n.dist(r / 2.0) < 1e-12);
        let (q, n, r) = at(&cone);
        assert!((r.norm() - 2.0 - q.z * tan).abs() < 1e-14);
        assert!((n.dot(r.unit()) - cos).abs() < 1e-12);
        let (q, n, _) = at(&ball);
        assert!((q.norm() - 2.0).abs() < 1e-14 && n.dist(q / 2.0) < 1e-9);
        let (q, n, r) = at(&torus);
        let middle = r.unit() * 3.0;
        assert!((q.dist(middle) - 1.0).abs() < 1e-14 && n.dist(q - middle) < 1e-12);
    }
}

#[test]
fn normals_have_the_right_limit_where_the_surface_is_degenerate() {
    let f = frame();
    let half = (-HALF_PI, HALF_PI);
    let ball = NurbsSurface::sphere_patch(&f, 2.0, (0.0, TAU), half).unwrap();
    for k in 0..20 {
        let u = k as f64 * 0.3;
        assert!(ball.normal(u, HALF_PI).dist(f.z) < 1e-12);
        assert!(ball.normal(u, -HALF_PI).dist(-f.z) < 1e-12);
        assert!(ball.normal(u, HALF_PI - 1e-9).dist(f.z) < 1e-7);
    }
    // The tip of a cone keeps the normal of the line that arrives there.
    let cone = NurbsSurface::cone_patch(&f, 0.0, 0.5, (0.0, TAU), (0.0, 2.0)).unwrap();
    for u in [0.0, 1.0, 2.0, 6.0] {
        assert!(cone.normal(u, 0.0).dist(cone.normal(u, 1.0)) < 1e-12);
    }
    // A flat square with one side drawn together, and one with a double corner.
    let kn = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let flat = |g: &dyn Fn(f64, f64) -> (f64, f64)| {
        let pts = (0..9)
            .map(|k| {
                let (x, y) = g((k % 3) as f64, (k / 3) as f64);
                Vec3::new(x, y, 0.0)
            })
            .collect();
        NurbsSurface::new(2, 2, kn.clone(), kn.clone(), pts, None).unwrap()
    };
    let fan = flat(&|i, j| (i * j, 3.0 * j));
    let slow = flat(&|i, j| (i * i * (i - 1.0), j * j * (j - 1.0)));
    for (u, v) in [
        (0.0, 0.0),
        (0.5, 0.0),
        (1.0, 0.0),
        (0.5, 0.5),
        (1.0, 1.0),
        (0.0, 1.0),
    ] {
        assert!(
            fan.normal(u, v).dist(Vec3::Z) < 1e-9,
            "{u} {v} {:?}",
            fan.normal(u, v)
        );
        assert!(
            slow.normal(u, v).dist(Vec3::Z) < 1e-9,
            "{u} {v} {:?}",
            slow.normal(u, v)
        );
    }
}

#[test]
fn normal_cones_hold_all_normals() {
    let mut rng = Rng(13);
    let f = frame();
    let half = (-HALF_PI, HALF_PI);
    let mut shapes = vec![
        NurbsSurface::sphere_patch(&f, 2.0, (0.0, TAU), half).unwrap(),
        NurbsSurface::torus_patch(&f, 3.0, 1.0, (0.0, TAU), (0.0, TAU)).unwrap(),
        NurbsSurface::plane_patch(&f, (0.0, 1.0), (0.0, 2.0)).unwrap(),
    ];
    for k in 0..20 {
        shapes.push(rng.surface(1 + k % 4, 3, 5 + k % 5, 8, 1.0));
    }
    let wave = |u: f64, v: f64| Vec3::new(u, v, 0.3 * sin_cos(2.0 * u).0 * sin_cos(2.0 * v).0);
    let (gentle, _) = NurbsSurface::approximate(wave, (0.0, 3.0), (0.0, 3.0), 3, 1e-5).unwrap();
    // Small patches of a gentle surface must get narrow cones.
    let widest = gentle
        .patches()
        .map(|p| p.normal_cone().half_angle)
        .fold(0.0, f64::max);
    assert!(widest < 0.6, "{widest}");
    shapes.push(gentle);
    for s in &shapes {
        for patch in s.patches() {
            let cone = patch.normal_cone();
            for k in 0..60 {
                let (x, y) = ((k % 8) as f64 / 7.0, (k / 8) as f64 / 7.0);
                let inside = |r: (f64, f64), x: f64| r.0 + (r.1 - r.0) * (0.001 + 0.998 * x);
                let n = s.normal(inside(patch.u, x), inside(patch.v, y));
                assert!(n.angle(cone.axis) <= cone.half_angle + 1e-9);
            }
        }
    }
    assert!(shapes[2].patches().next().unwrap().normal_cone().half_angle < 1e-6);
}

#[test]
fn normal_cones_narrow_with_the_patch_for_any_weights() {
    // Every normal of this square is z, whatever the weights.
    let k = || vec![0.0, 0.0, 1.0, 1.0];
    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    let pts = corners.map(|(x, y)| Vec3::new(x, y, 0.0)).to_vec();
    let square = NurbsSurface::new(1, 1, k(), k(), pts, Some(vec![1.0, 1.0, 1.0, 1.001])).unwrap();
    assert!(square.patch(0, 0).normal_cone().half_angle < 1e-3);
    // A bent sheet with weights that are not a product of one factor per row
    // and one per column.
    let mut rng = Rng(29);
    for k in 0..60 {
        let (p, q) = (1 + k % 5, 1 + k % 7);
        let (mut pts, mut weights) = (Vec::new(), Vec::new());
        for j in 0..=q {
            for i in 0..=p {
                let (x, y) = (i as f64 / p as f64, j as f64 / q as f64);
                pts.push(Vec3::new(x, y, 0.2 * (x * x - x * y)) + rng.point(0.02));
                weights.push(rng.range(0.7, 1.4));
            }
        }
        let ends = |p: usize| [vec![0.0; p + 1], vec![1.0; p + 1]].concat();
        let s = NurbsSurface::new(p, q, ends(p), ends(q), pts, Some(weights)).unwrap();
        for size in [1.0, 0.125] {
            let (a, b) = ((1.0 - size) * rng.next(), (1.0 - size) * rng.next());
            let part = s.trimmed((a, a + size), (b, b + size)).unwrap();
            let cone = part.patch(0, 0).normal_cone();
            assert!(size == 1.0 || cone.half_angle < 0.3, "{p} by {q}: {}", cone.half_angle);
            for k in 0..49 {
                let at = |a: f64, k: usize| a + size * k as f64 / 6.0;
                let n = s.normal(at(a, k % 7), at(b, k / 7));
                assert!(n.angle(cone.axis) <= cone.half_angle + 1e-9);
            }
        }
    }
}

#[test]
fn editing_a_surface_does_not_change_its_shape() {
    let mut rng = Rng(14);
    let t = Transform::rotate(Vec3::X, Vec3::new(1.0, 1.0, 0.3), 0.8)
        .after(&Transform::scale(Vec3::Y, 2.5));
    for round in 0..20 {
        let s = rng.surface(1 + round % 4, 2 + round % 3, 7, 6, 1.0);
        let cut = s.trimmed((0.2, 0.7), (0.4, 1.0)).unwrap();
        assert_eq!(cut.domain(), ((0.2, 0.7), (0.4, 1.0)));
        let (moved, back, back_v, turned) = (
            s.transformed(&t),
            s.reversed_u(),
            s.reversed_v(),
            s.swapped(),
        );
        for _ in 0..30 {
            let (u, v) = (rng.range(0.2, 0.7), rng.range(0.4, 1.0));
            let p = s.eval(u, v);
            assert!(cut.eval(u, v).dist(p) < 1e-13);
            assert!(moved.eval(u, v).dist(t.point(p)) < 1e-13);
            assert!(back.eval(1.0 - u, v).dist(p) < 1e-13);
            assert!(back_v.eval(u, 1.0 - v).dist(p) < 1e-13);
            assert!(turned.eval(v, u).dist(p) < 1e-13);
            assert!(s.iso_u(u).eval(v).dist(p) < 1e-13);
            assert!(s.iso_v(v).eval(u).dist(p) < 1e-13);
        }
    }
    let ball = NurbsSurface::sphere_patch(&frame(), 1.0, (0.0, TAU), (-1.0, 1.0)).unwrap();
    let over = ball.trimmed((5.0, 8.0), (-0.5, 0.5)).unwrap();
    for u in [5.0, 6.0, TAU, 7.0, 8.0] {
        assert!(over.eval(u, 0.1).dist(ball.eval(u, 0.1)) < 1e-14);
    }
}

#[test]
fn swept_surfaces_contain_their_curves() {
    let mut rng = Rng(15);
    let c = rng.curve(3, 7, 1.0);
    let d = rng.curve(2, 6, 1.0);
    let swept = NurbsSurface::extrude(&c, Vec3::new(0.0, 1.0, 2.0), 1.0, 3.0).unwrap();
    let ruled = NurbsSurface::ruled(&c, &d).unwrap();
    let turned = NurbsSurface::revolve(&c, Vec3::Y, Vec3::X, 0.0, 2.0).unwrap();
    let quarter = Transform::rotate(Vec3::Y, Vec3::X, 2.0);
    let sections: Vec<NurbsCurve> = (0..5)
        .map(|k| {
            let c = rng.curve(2 + k % 2, 6, 0.3);
            c.transformed(&Transform::translate(Vec3::Z * k as f64))
        })
        .collect();
    let plain: Vec<NurbsCurve> = sections
        .iter()
        .map(|c| {
            let pts = c.control_points().iter().map(project).collect();
            NurbsCurve::new(c.degree(), c.knots().to_vec(), pts, None).unwrap()
        })
        .collect();
    let loft = NurbsSurface::loft(&plain, 3).unwrap();
    assert_eq!(loft.degrees(), (3, 3));
    for i in 0..=50 {
        let u = i as f64 / 50.0;
        assert!(
            swept
                .eval(u, 1.5)
                .dist(c.eval(u) + Vec3::new(0.0, 1.5, 3.0))
                < 1e-13
        );
        assert!(ruled.eval(u, 0.0).dist(c.eval(u)) < 1e-12);
        assert!(ruled.eval(u, 1.0).dist(d.eval(u)) < 1e-12);
        assert!(turned.eval(0.0, u).dist(c.eval(u)) < 1e-13);
        assert!(turned.eval(2.0, u).dist(quarter.point(c.eval(u))) < 1e-13);
        // Every section lies on the loft at one constant v.
        for (k, s) in plain.iter().enumerate() {
            let p = s.eval(u);
            let uv = loft.project(p, None);
            assert!(loft.eval(uv.x, uv.y).dist(p) < 1e-12, "section {k}");
        }
    }
    // Circles with equal weights stay exact circles.
    let rings: Vec<NurbsCurve> = (0..4)
        .map(|k| {
            let z = k as f64;
            let f = Frame::WORLD.at(Vec3::Z * z);
            NurbsCurve::arc(&f, 1.0 + z * z, 0.0, TAU).unwrap()
        })
        .collect();
    let horn = NurbsSurface::loft(&rings, 3).unwrap();
    assert!(horn.closed_u());
    assert!(horn.eval(0.0, 0.0).dist(Vec3::X) < 1e-14);
    assert!(horn.eval(0.0, 1.0).dist(Vec3::new(10.0, 0.0, 3.0)) < 1e-13);
    for i in 0..100 {
        let p = horn.eval(i as f64 * 0.06, i as f64 / 100.0);
        let q = horn.eval(0.0, i as f64 / 100.0);
        assert!((Vec3::new(p.x, p.y, 0.0).norm() - q.x).abs() < 1e-13);
    }
}

#[test]
fn interpolation_passes_through_its_points() {
    let mut rng = Rng(16);
    let points: Vec<Point> = (0..30)
        .map(|i| rng.point(1.0) + Vec3::X * i as f64)
        .collect();
    for spacing in [Spacing::Chord, Spacing::Centripetal] {
        for degree in 1..=7 {
            let c = NurbsCurve::interpolate(&points, degree, spacing, (None, None)).unwrap();
            for &p in &points {
                let t = c.project(p, None, c.domain());
                assert!(c.eval(t).dist(p) < 1e-11, "degree {degree}");
            }
        }
        let ends = (Some(Vec3::Y * 5.0), Some(Vec3::Z));
        let c = NurbsCurve::interpolate(&points, 3, spacing, ends).unwrap();
        let (a, b) = c.domain();
        assert!(c.d1(a).1.dist(Vec3::Y) < 1e-10 && c.d1(b).1.dist(Vec3::Z) < 1e-10);
        for &p in &points {
            assert!(c.eval(c.project(p, None, c.domain())).dist(p) < 1e-11);
        }
    }
    // Two points give a line whatever the degree, and repeats do no harm.
    let c = NurbsCurve::interpolate(
        &[Vec3::ZERO, Vec3::X, Vec3::X],
        3,
        Spacing::Chord,
        (None, None),
    );
    assert_eq!(c.unwrap().degree(), 1);
    let grid: Vec<Point> = (0..63)
        .map(|k| Vec3::new((k % 9) as f64, (k / 9) as f64, 0.0) + rng.point(0.3))
        .collect();
    let s = NurbsSurface::interpolate_grid(&grid, 9, 3, 2).unwrap();
    for &p in &grid {
        let uv = s.project(p, None);
        assert!(s.eval(uv.x, uv.y).dist(p) < 1e-11);
    }
}

#[test]
fn fitting_reaches_its_tolerance() {
    let f = |t: f64| Vec3::new(t, sin_cos(3.0 * t).0, 0.2 * sin_cos(7.0 * t).1);
    let points: Vec<Point> = (0..=2000).map(|i| f(i as f64 * 0.002)).collect();
    let mut last = 0;
    for tol in [1e-2, 1e-4, 1e-6] {
        let (c, report) = NurbsCurve::fit(&points, 3, tol).unwrap();
        assert!(report.max_error <= tol && report.rms_error <= report.max_error);
        for &p in &points {
            assert!(c.eval(c.project(p, None, c.domain())).dist(p) <= tol);
        }
        let n = c.control_points().len();
        assert!(n >= last && n < 300, "{n} points for {tol}");
        last = n;
    }
    let (c, report) = NurbsCurve::approximate(f, (0.0, 4.0), 5, 1e-9).unwrap();
    assert!(report.max_error <= 1e-9);
    for i in 0..=1000 {
        let t = 4.0 * i as f64 / 1000.0;
        assert!(c.eval(t).dist(f(t)) < 2e-9);
    }
    let g = |u: f64, v: f64| Vec3::new(u, v, sin_cos(3.0 * u).0 * sin_cos(2.0 * v).1);
    let (s, report) = NurbsSurface::approximate(g, (0.0, 2.0), (0.0, 1.0), 3, 1e-6).unwrap();
    assert!(report.max_error <= 1e-6);
    for i in 0..=1000 {
        let (u, v) = ((i % 37) as f64 / 18.0, (i / 37) as f64 / 28.0);
        assert!(s.eval(u, v).dist(g(u, v)) < 2e-6);
    }
    // A jump cannot be met and must be reported, not returned.
    let step = |t: f64| Vec3::new(t, if t < 0.3 { 0.0 } else { 1.0 }, 0.0);
    assert!(matches!(
        NurbsCurve::approximate(step, (0.0, 1.0), 3, 1e-6),
        Err(NurbsError::Tolerance { .. })
    ));
}

#[test]
fn nothing_panics_on_random_input() {
    let mut rng = Rng(17);
    let odd = [
        0.0,
        -1.0,
        1e-300,
        1e300,
        f64::NAN,
        f64::INFINITY,
        0.5 + 1e-16,
        1e-9,
        1e6,
        3.0,
    ];
    let mut made = 0;
    for round in 0..4000 {
        let bad = if round % 3 == 0 { 0.1 } else { 0.0 };
        let mut any = |odds: f64| {
            if rng.next() < odds {
                odd[(rng.next() * odd.len() as f64) as usize]
            } else {
                rng.range(-1.0, 3.0)
            }
        };
        let (degree, n) = (round % 6, (any(0.0) * 3.0).abs() as usize);
        let mut knots: Vec<f64> = (0..n + degree + 1)
            .map(|i| {
                if i % 2 == 0 {
                    any(0.0).floor()
                } else {
                    any(bad)
                }
            })
            .collect();
        if round % 20 != 0 {
            knots.sort_by(f64::total_cmp);
        }
        let points: Vec<Point> = (0..n)
            .map(|_| Vec3::new(any(bad), any(bad), any(bad)))
            .collect();
        let weights = (round % 2 == 0).then(|| (0..n).map(|_| any(bad).abs()).collect());
        let ends = (Some(Vec3::new(any(bad), 0.0, 1.0)), None);
        let _ = NurbsCurve::interpolate(&points, degree, Spacing::Centripetal, ends);
        let _ = NurbsCurve::fit(&points, degree, 1e-2);
        let _ = NurbsSurface::interpolate_grid(&points, degree, 2, 3);
        let Ok(c) = NurbsCurve::new(degree, knots, points, weights) else {
            continue;
        };
        made += 1;
        let (a, b) = c.domain();
        let q = Vec3::new(any(bad), any(bad), 0.0);
        let (s, t) = (any(0.3), any(0.3));
        let _ = (
            c.d2(s),
            c.bbox(s, t),
            c.split(s),
            c.trimmed(s, t),
            c.insert_knot(s, 9),
        );
        let _ = (c.elevate_degree(3), c.with_domain(s, t));
        let _ = (
            c.project(q, None, (a, b)),
            c.project(q, None, (s, t)),
            c.project(q, Some(s), (t, b)),
        );
        let _ = NurbsSurface::revolve(&c, q, Vec3::new(s, 0.0, 1.0), 0.0, t);
        let up = c.reversed().transformed(&Transform::translate(Vec3::Z));
        let Ok(r) = NurbsSurface::ruled(&c, &up) else {
            continue;
        };
        let _ = (
            r.d2(s, t),
            r.normal(s, t),
            r.bbox((s, t), (t, s)),
            r.iso_u(s),
            r.iso_v(t),
        );
        let _ = (r.project(q, None), r.project_local(q, Vec2::new(s, t)));
        let _ = (
            r.trimmed((s, t), (0.1, 0.9)),
            r.patches().map(|p| p.normal_cone()).last(),
        );
    }
    assert!(made > 500, "only {made} valid curves");
}

#[test]
fn projection_onto_a_nearly_round_surface_ends_and_is_right() {
    // From the centre every point is almost, but not quite, equally far.
    let round = |u: f64, v: f64| {
        let ((s, c), (t, d)) = (sin_cos(u), sin_cos(v));
        Vec3::new(c * d, s * d, t)
    };
    for tol in [1e-3, 1e-6] {
        let (s, _) = NurbsSurface::approximate(round, (0.0, 6.0), (-1.2, 1.2), 3, tol).unwrap();
        let uv = s.project(Vec3::ZERO, None);
        let found = s.eval(uv.x, uv.y).norm();
        for k in 0..10000 {
            let (u, v) = (
                6.0 * (k % 100) as f64 / 99.0,
                -1.2 + 2.4 * (k / 100) as f64 / 99.0,
            );
            assert!(found <= s.eval(u, v).norm() * (1.0 + 1e-13));
        }
    }
}

#[test]
fn editing_is_accurate_with_very_uneven_knots() {
    let mut rng = Rng(18);
    for degree in 1..=9 {
        let inner = [1e-7, 1.1e-7, 1e-4, 2e-3, 0.5, 0.9];
        let ends = |t: f64| vec![t; degree + 1];
        let knots = [ends(0.0), inner.to_vec(), ends(1.0)].concat();
        let n = degree + 7;
        let points = (0..n).map(|_| rng.point(1.0)).collect();
        let c = NurbsCurve::new(degree, knots, points, rng.weights(n)).unwrap();
        let shapes = [
            c.elevate_degree(2).unwrap(),
            c.insert_knot(3e-6, degree).unwrap(),
            c.trimmed(5e-8, 0.7).unwrap(),
        ];
        for shape in &shapes {
            for t in [6e-8, 1e-7, 1.05e-7, 4e-6, 1e-3, 0.3, 0.6] {
                assert!(
                    shape.eval(t).dist(c.eval(t)) < 1e-13,
                    "degree {degree} at {t}"
                );
            }
        }
    }
}

/// A sheet along x with a quarter turn of radius `r` between two straight parts,
/// as one spline over the length.
fn bent_sheet(long: f64, r: f64) -> NurbsSurface {
    let arc = r * HALF_PI;
    let (a, b, c) = (long, long + arc, 2.0 * long + arc);
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let row = [
        (0.0, 0.0, 1.0),
        (0.5 * long, 0.0, 1.0),
        (long, 0.0, 1.0),
        (long + r, 0.0, w),
        (long + r, r, 1.0),
        (long + r, r + 0.5 * long, 1.0),
        (long + r, r + long, 1.0),
    ];
    let points = |y: f64| row.map(|(x, z, _)| Vec3::new(x, y, z));
    let points = [points(0.0), points(100.0)].concat();
    let weights = [row.map(|x| x.2); 2].concat();
    let knots = vec![0.0, 0.0, 0.0, a, a, b, b, c, c, c];
    NurbsSurface::new(2, 1, knots, vec![0.0, 0.0, 100.0, 100.0], points, Some(weights)).unwrap()
}

/// Flat for `u` below 0. Above it rises by `u` times the cubic in `v` with the
/// given Bernstein coefficients.
fn hinged_sheet(rise: [f64; 4]) -> NurbsSurface {
    let at = |u: f64, j: usize| Vec3::new(u, j as f64 / 3.0, rise[j] * u.max(0.0));
    let row = |j: usize| [-1.0, 0.0, 1.0].map(|u| at(u, j));
    let points = (0..4).flat_map(row).collect();
    let ends = [[0.0; 4], [1.0; 4]].concat();
    NurbsSurface::new(1, 3, vec![-1.0, -1.0, 0.0, 1.0, 1.0], ends, points, None).unwrap()
}

#[test]
fn tight_bends_are_smooth_and_creases_are_found() {
    let kind = |s: &NurbsSurface| Free::new(s).err();
    for (long, r) in [(100.0, 0.1), (1000.0, 0.5), (3000.0, 0.1)] {
        let s = bent_sheet(long, r);
        assert_eq!(kind(&s), None, "radius {r}");
        assert_eq!(kind(&s.swapped()), None, "radius {r}, swapped");
        let far = Transform::translate(Vec3::new(2e6, -1e6, 3e5));
        assert_eq!(kind(&s.transformed(&far)), None, "radius {r}, far away");
    }
    let crease = |s: &NurbsSurface| matches!(kind(s), Some(FreeError::Crease { at: 0.0, .. }));
    // The angle is (v - 0.13)(v - 0.52)(v - 0.91), so it is zero at three places.
    let (a, b, c) = (0.13, 0.52, 0.91);
    let (e1, e2, e3) = ((a + b + c) / 3.0, (a * b + a * c + b * c) / 3.0, a * b * c);
    let rise = [-e3, e2 - e3, 2.0 * e2 - e1 - e3, 1.0 - 3.0 * e1 + 3.0 * e2 - e3];
    // Zero at both ends and small all along.
    let bump = [0.0, 1e-5, 1e-5, 0.0];
    for rise in [rise, rise.map(|x| 1e-3 * x), bump, [0.0, 0.0, 1e-5, 0.0]] {
        assert!(crease(&hinged_sheet(rise)), "{rise:?}");
    }
    assert!(!crease(&hinged_sheet([0.0; 4])));
    assert!(!crease(&hinged_sheet([1e-8; 4])));
    // A sheet that folds back on itself has the same tangent plane on both sides.
    let points = [0.0, 1.0, 0.5].map(|x| Vec3::new(x, 0.0, 0.0));
    let points = [points, points.map(|p| p + Vec3::Y)].concat();
    let knots = vec![-1.0, -1.0, 0.0, 1.0, 1.0];
    let back = NurbsSurface::new(1, 1, knots, vec![0.0, 0.0, 1.0, 1.0], points, None).unwrap();
    assert!(crease(&back));
}

/// The sheet from 0 to 1 in both directions with the profile
/// `(b (u - a)^2 + c u, d (u - a)^3 + e u)` over the straight `v`.
fn swept_cubic([a, b, c, d, e]: [f64; 5]) -> NurbsSurface {
    // The control points of a polynomial are its values for three parameters of
    // their own, of which the last few are one.
    let at = |k: usize| {
        let t = [0, 1, 2].map(|i| if i + k >= 3 { 1.0 } else { 0.0 });
        let [x, y, z] = t.map(|t| t - a);
        let u = k as f64 / 3.0;
        (b * (x * y + y * z + z * x) / 3.0 + c * u, d * x * y * z + e * u)
    };
    let row = |v: f64| (0..4).map(move |k| Vec3::new(at(k).0, v, at(k).1));
    let ends = [[0.0; 4], [1.0; 4]].concat();
    let points = row(0.0).chain(row(1.0)).collect();
    NurbsSurface::new(3, 1, ends, vec![0.0, 0.0, 1.0, 1.0], points, None).unwrap()
}

#[test]
fn folds_are_found_wherever_they_are() {
    let turn = Transform::rotate(Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0).unit(), 0.7);
    let folded = |s: &NurbsSurface| {
        let all = [1e-2, 1.0, 300.0].map(|size| {
            let far = Transform::translate(Vec3::new(2e3, -1e4, 3e2) * size);
            let s = s.transformed(&Transform::scale(Vec3::ZERO, size)).transformed(&turn);
            [s.clone(), s.swapped(), s.transformed(&far)].map(|s| Free::new(&s).err())
        });
        let first = all[0][0];
        assert!(all.iter().flatten().all(|e| *e == first), "{all:?}");
        assert!(first.is_none() || first == Some(FreeError::Folded), "{first:?}");
        first.is_some()
    };
    // A quarter is exactly on the side of a piece that is halved twice.
    for a in [0.31, 0.25, 0.77] {
        // A cusp, and a sheet that lies back on itself.
        assert!(folded(&swept_cubic([a, 1.0, 0.0, 1.0, 0.0])), "cusp at {a}");
        assert!(folded(&swept_cubic([a, 1.0, 0.0, 0.0, 0.0])), "double at {a}");
        // A tight bend instead of the cusp.
        assert!(!folded(&swept_cubic([a, 1.0, 0.0, 1.0, 0.01])), "bend at {a}");
        // The points stand still for a moment and go on the same way.
        assert!(!folded(&swept_cubic([a, 0.0, 0.0, 1.0, 0.0])), "stop at {a}");
    }
    // All on one line.
    let line = (0..4).map(|k| Vec3::new(k as f64, 2.0 * k as f64, 0.0)).collect();
    let ends = vec![0.0, 0.0, 1.0, 1.0];
    let line = NurbsSurface::new(1, 1, ends.clone(), ends, line, None).unwrap();
    assert!(folded(&line));
}

#[test]
fn a_disc_made_of_one_patch_is_no_fold() {
    // In its corners the two edges run the same way.
    let r = 0.5f64.sqrt();
    let points = [(-r, -r), (0.0, -2.0 * r), (r, -r), (-2.0 * r, 0.0), (0.0, 0.0), (2.0 * r, 0.0)];
    let points = points.into_iter().chain([(-r, r), (0.0, 2.0 * r), (r, r)]);
    let points = points.map(|(x, y)| Vec3::new(x, y, 0.0)).collect();
    let weights = vec![1.0, r, 1.0, r, 1.0, r, 1.0, r, 1.0];
    let ends = [[0.0; 3], [1.0; 3]].concat();
    let disc = NurbsSurface::new(2, 2, ends.clone(), ends, points, Some(weights)).unwrap();
    let rim = disc.eval(0.3, 0.0);
    assert!((rim.norm() - 1.0).abs() < 1e-15);
    for size in [1e-2, 1.0, 300.0] {
        let far = Transform::translate(Vec3::new(2e3, -1e4, 3e2) * size);
        let disc = disc.transformed(&Transform::scale(Vec3::ZERO, size));
        for s in [disc.transformed(&far), disc] {
            assert!(Free::new(&s).is_ok(), "size {size}");
        }
    }
}

#[test]
fn a_surface_does_not_fold_beyond_its_border() {
    // In three rows of control points the first step from the border is short.
    let sheet = |spans: usize, row: usize, short: f64| {
        let n = spans as f64;
        let mut knots = vec![0.0; 3];
        knots.extend((0..=spans).map(|i| i as f64));
        knots.extend([n; 3]);
        let rows = spans + 3;
        let points = (0..rows).flat_map(|j| {
            let mean = knots[j + 1..=j + 3].iter().sum::<f64>() / 3.0;
            let first = if j.abs_diff(row) <= 1 { short } else { 1.0 };
            let at = |(i, x): (usize, f64)| Vec3::new(x, mean, 0.002 * (i * i) as f64);
            [0.0, first, 2.0, 3.0].into_iter().enumerate().map(at).collect::<Vec<_>>()
        });
        let points = points.collect();
        let ends = [[0.0; 4], [3.0; 4]].concat();
        NurbsSurface::new(3, 3, ends, knots.clone(), points, None).unwrap()
    };
    for row in 0..43 {
        for short in [0.05, 0.02] {
            let f = Free::new(&sheet(40, row, short)).unwrap();
            let (((a, _), _), ((u0, u1), (v0, v1))) = (f.border(), f.surface().domain());
            assert!(u0 < a, "row {row}: no margin");
            for k in 0..=800 {
                let v = v0 + (v1 - v0) * k as f64 / 800.0;
                let area = |u: f64| {
                    let (_, du, dv) = f.surface().d1(u, v);
                    du.cross(dv).z
                };
                let ratio = area(u0) / area(a);
                assert!(ratio > 0.3 && area(u1) > 0.0, "row {row}, first step {short}: {ratio}");
            }
        }
    }
}

#[test]
fn knots_that_differ_by_rounding_can_hide_a_jump() {
    let curve = |inner: [f64; 4], end: f64| {
        let knots = [vec![0.0; 4], inner.to_vec(), vec![end; 4]].concat();
        let points = (0..8).map(|i| Vec3::new(i as f64, (i % 3) as f64, 0.0)).collect();
        NurbsCurve::new(3, knots, points, None)
    };
    for size in [1.0, 1e3] {
        for gap in [0.0, 3e-16, 1e-15, 1e-14] {
            let knots = [0.0, 0.3, 0.6, 1.0].map(|x| (1.0 + x * gap) * size);
            let got = curve(knots, 2.0 * size).err();
            assert!(matches!(got, Some(NurbsError::Discontinuous { .. })), "{gap:e}: {got:?}");
        }
        for gap in [1e-12, 1e-9] {
            let knots = [0.0, 0.3, 0.6, 1.0].map(|x| (1.0 + x * gap) * size);
            let c = curve(knots, 2.0 * size).unwrap();
            for t in [0.5, 1.0 + 0.5 * gap, 1.5] {
                assert!(c.eval(t * size).dist(reference_eval(&c, t * size)) < 1e-13);
            }
        }
    }
    // Next to an end such knots are the end, as equal ones are. The control points
    // that this drops have to be at the new end.
    for first in [0.0, 2e-17] {
        let knots = |a: f64, b: f64| [vec![a; 4], vec![first, 0.5, 1.0, 1.5], vec![b; 4]].concat();
        let points: Vec<Point> =
            (0..8).map(|i| Vec3::new(i as f64, (i % 3) as f64, 0.0)).collect();
        let got = NurbsCurve::new(3, knots(0.0, 2.0), points.clone(), None).err();
        assert_eq!(got, Some(NurbsError::Discontinuous { knot: 0.0 }));
        let mut twice = points.clone();
        twice[0] = twice[1];
        let c = NurbsCurve::new(3, knots(0.0, 2.0), twice.clone(), None).unwrap();
        assert_eq!((c.eval(0.0), c.control_points().len()), (twice[1], 7));
        // The same at the other end.
        let mirrored = |k: Vec<f64>| k.iter().rev().map(|k| 2.0 - k).collect::<Vec<_>>();
        let turned = |p: &[Point]| p.iter().rev().copied().collect::<Vec<_>>();
        let k = mirrored([vec![0.0; 5], vec![0.5, 1.0, 1.5], vec![2.0; 4]].concat());
        let got = NurbsCurve::new(3, k.clone(), turned(&points), None).err();
        assert_eq!(got, Some(NurbsError::Discontinuous { knot: 2.0 }));
        let c = NurbsCurve::new(3, k, turned(&twice), None).unwrap();
        assert_eq!((c.eval(2.0), c.control_points().len()), (twice[1], 7));
    }
}

#[test]
fn the_way_down_leads_round_a_pole() {
    let f = Frame::from_z(Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0).unit());
    let half = 0.5 * PI;
    let ball = NurbsSurface::sphere_patch(&f, 2.0, (0.0, TAU), (-half, half)).unwrap();
    for s in [ball.clone(), ball.swapped()] {
        let ((u0, u1), (v0, v1)) = s.domain();
        let mut rng = Rng(7);
        let mut seen = 0;
        while seen < 3000 {
            let from = Vec2::new(rng.range(u0, u1), rng.range(v0, v1));
            let start = s.eval(from.x, from.y);
            let way = Vec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
            // The start is next to a pole and within 60 degrees of the answer.
            if start.dot(f.z).abs() < 1.8 || way.unit().dot(start.unit()) < 0.5 {
                continue;
            }
            seen += 1;
            for r in [1.0, 2.1, 4.0] {
                let p = way.unit() * r;
                let at = s.project(p, Some(from));
                let far = s.eval(at.x, at.y).dist(p);
                assert!((far - (r - 2.0).abs()).abs() < 1e-7, "{far} from {p:?}, from {from:?}");
            }
        }
    }
}

#[test]
fn the_closest_point_is_as_close_as_promised() {
    // Seen from the centre, a sphere with ripples of equal depth, one of which
    // is a little deeper.
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let nodes: Vec<f64> = (0..16).map(|i| -sin_cos(PI * (0.5 - i as f64 / 15.0)).0).collect();
    let wave = |x: f64| sin_cos(12.0 * crate::math::acos(x)).1;
    for (height, deeper) in [(1e-7, 1e-3), (1e-7, 1e-2), (1e-5, 1e-3)] {
        for _ in 0..2 {
            let (x0, y0) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
            let at = |x: f64, y: f64| {
                let bowl = (x - x0) * (x - x0) + (y - y0) * (y - y0);
                let r = 1.0 + height * (wave(x) * wave(y) + deeper * bowl);
                let ((s, c), (t, d)) = (sin_cos(0.3 * x), sin_cos(0.3 * y));
                Vec3::new(s * d, t, c * d) * r
            };
            let all = (0..256).map(|k| at(nodes[k % 16], nodes[k / 16]));
            let points: Vec<Point> = all.collect();
            let s = NurbsSurface::interpolate_grid_at(&nodes, &nodes, &points, 15, 15).unwrap();
            let far = |uv: Vec2| s.eval(uv.x, uv.y).norm();
            let (uv, gap) = s.closest(Vec3::ZERO);
            let found = far(uv);
            let mut seeds: Vec<Vec2> = (0..49 * 49)
                .map(|k| Vec2::new((k % 49) as f64 / 24.0 - 1.0, (k / 49) as f64 / 24.0 - 1.0))
                .collect();
            seeds.sort_by(|a, b| far(*a).total_cmp(&far(*b)));
            let best = |uv: &Vec2| far(s.project(Vec3::ZERO, Some(*uv)));
            let best = seeds[..60].iter().map(best).fold(f64::INFINITY, f64::min);
            assert!(found - best <= gap, "{:e} too far, promised {gap:e}", found - best);
            assert!(gap < 1e-13, "{gap:e}");
        }
    }
}

#[test]
fn the_closest_point_is_found_next_to_very_uneven_knots() {
    // The shortest pieces of the line have about 1e-7 of the length of the longest
    // ones, and those of the sheet 1e-5. A sheet with shorter ones in both directions
    // stands so steep that its parameters cannot tell its points apart.
    let mut rng = Rng(77);
    let knots = |rng: &mut Rng, most: f64| {
        let mut out = vec![0.0; 4];
        for _ in 0..5 {
            out.push(out[out.len() - 1] + crate::math::powf(10.0, -most * rng.next()));
        }
        out.extend([out[out.len() - 1]; 3]);
        out
    };
    for case in 0..30 {
        let (u, v, w) = (knots(&mut rng, 5.0), knots(&mut rng, 5.0), knots(&mut rng, 7.0));
        let at = |t: &[f64], i: usize| 20.0 * (t[i + 1] + t[i + 2] + t[i + 3]) / (3.0 * t[11]);
        let height = |rng: &mut Rng| rng.range(-4.0, 4.0);
        let points: Vec<Point> = (0..64)
            .map(|k| Vec3::new(at(&u, k % 8), at(&v, k / 8), height(&mut rng)))
            .collect();
        let sheet = NurbsSurface::new(3, 3, u.clone(), v.clone(), points, None).unwrap();
        let points = (0..8).map(|k| Vec3::new(at(&w, k), 0.0, height(&mut rng))).collect();
        let line = NurbsCurve::new(3, w.clone(), points, None).unwrap();
        for k in 0..25 {
            let place = |t: &[f64], i: usize, x: f64| t[3 + i] * (1.0 - x) + t[4 + i] * x;
            let (s, t) = (place(&u, k % 5, rng.next()), place(&v, k / 5, rng.next()));
            let p = sheet.eval(s, t);
            let (uv, gap) = sheet.closest(p);
            let off = sheet.eval(uv.x, uv.y).dist(p);
            // A parameter can be off by one rounding, which counts where the sheet
            // is steep.
            let (_, du, dv) = sheet.d1(uv.x, uv.y);
            let most = 1e-12 + 1e-15 * (du.norm() * u[11] + dv.norm() * v[11]);
            assert!(off < most && gap < most, "case {case}: {off:e} from the sheet, {gap:e}");
            let p = line.eval(place(&w, k % 5, rng.next()));
            let near = line.project(p, None, line.domain());
            let off = line.eval(near).dist(p);
            let most = 1e-12 + 1e-15 * line.d1(near).1.norm() * w[11];
            assert!(off < most, "case {case}: {off:e} from the line");
        }
    }
}

#[test]
fn the_margin_of_the_closest_point_is_part_of_the_promise() {
    // A sphere that is rough by 3e-14, seen from its centre. That is about the
    // rounding in the search, so it may settle for a place that is not the closest.
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let nodes: Vec<f64> = (0..16).map(|i| -sin_cos(PI * (0.5 - i as f64 / 15.0)).0).collect();
    let mut most = 0.0f64;
    for _ in 0..12 {
        let at = |k: usize| {
            let ((s, c), (t, d)) = (sin_cos(0.3 * nodes[k % 16]), sin_cos(0.3 * nodes[k / 16]));
            Vec3::new(s * d, t, c * d)
        };
        let points: Vec<Point> =
            (0..256).map(|k| at(k) * (1.0 + rng.range(-1.5e-14, 1.5e-14))).collect();
        let s = NurbsSurface::interpolate_grid_at(&nodes, &nodes, &points, 15, 15).unwrap();
        let (uv, gap) = s.closest(Vec3::ZERO);
        let found = s.eval(uv.x, uv.y).norm();
        let place = |k: usize| (k % 41) as f64 / 20.0 - 1.0;
        for k in 0..41 * 41 {
            let far = s.eval(place(k), place(k / 41)).norm();
            assert!(found - far <= gap, "{:e} too far, promised {gap:e}", found - far);
            most = most.max(found - far);
        }
        assert!(gap < 1e-13);
    }
    // Without the margins the promise would be 9e-16.
    assert!(most > 1e-15, "{most:e}");
}

#[test]
fn the_cone_of_an_almost_flat_patch_holds_its_normals() {
    for (z, away) in [(1e-9, 0.0), (1.4e-8, 0.0), (3e-8, 1e3), (1e-7, 1e6)] {
        let at = |x: f64, y: f64, z: f64| Vec3::new(x + away, y - away, z + away);
        let pts = vec![at(0.0, 0.0, 0.0), at(1.0, 0.0, 0.0), at(0.0, 1.0, 0.0), at(1.0, 1.0, z)];
        // The height that is left after rounding.
        let z = pts[3].z - away;
        let k = || vec![0.0, 0.0, 1.0, 1.0];
        let s = NurbsSurface::new(1, 1, k(), k(), pts, None).unwrap();
        let cone = s.patch(0, 0).normal_cone();
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let n = Vec3::new(-z * y, -z * x, 1.0);
            assert!(n.angle(cone.axis) <= cone.half_angle, "{z:e} at {away:e}");
        }
        assert!(cone.half_angle < 2.0 * z + 1e-14 * away + 1e-11);
    }
}

#[test]
fn evaluation_is_as_exact_before_a_knot_as_after_it() {
    let mut rng = Rng(31);
    for degree in [2, 3, 5, 9, 15] {
        for _ in 0..20 {
            let mut knots = vec![0.0; degree + 1];
            for _ in 0..6 {
                let gap = crate::math::powf(10.0, -6.0 * rng.next());
                knots.push(knots[knots.len() - 1] + gap);
            }
            let end = knots[knots.len() - 1] + 1.0;
            knots.extend(vec![end; degree + 1]);
            let n = knots.len() - degree - 1;
            let points = (0..n).map(|_| rng.point(1.0)).collect();
            let weights = (0..n).map(|_| crate::math::powf(10.0, 6.0 * rng.next() - 3.0)).collect();
            let c = NurbsCurve::new(degree, knots, points, Some(weights)).unwrap();
            for &k in &c.breaks()[1..] {
                for h in [1e-15, 1e-12, 1e-9] {
                    let t = k - h * end;
                    let off = c.eval(t).dist(reference_eval(&c, t));
                    assert!(off < 1e-13, "degree {degree}, {h:e} before {k}: {off:e}");
                }
            }
        }
    }
}
