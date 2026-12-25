//! Polynomials in space along a spline curve.
//!
//! On one piece of a curve `C = X / w` of degree `n`, a polynomial `g` of degree
//! `m` in space becomes `N / w^m`, where `N` is a polynomial of degree `m n` in
//! the parameter. The Bernstein coefficients of `N` follow from the control
//! points. No sample is taken anywhere, so nothing between samples can be
//! missed.
//!
//! The places where `g` turns are the zeros of the numerator of its derivative,
//! another polynomial with known coefficients. Descartes' rule says that a
//! polynomial has no more zeros than its coefficients have changes of sign, and
//! exactly one when they have one. Halving the piece brings the count down to
//! that. So between two neighbouring places that come out of here `g` only rises
//! or only falls, apart from rounding, and is zero at most once.

use super::basis::Place;
use super::curve::NurbsCurve;
use super::knots::{END, START};
use super::{Hom, basis, project};
use crate::math::Point;
use crate::math::poly::{Params, bernstein_roots};
use smallvec::{SmallVec, smallvec};

/// Bernstein coefficients. A ring takes `4 n` and one more for each piece.
type Net = SmallVec<[f64; 32]>;

/// A polynomial in space.
pub(crate) enum Form<'a> {
    /// Any function of degree 1.
    Linear(&'a dyn Fn(Point) -> f64),
    /// Any function of degree 2.
    Square(&'a dyn Fn(Point) -> f64),
    /// `(a^2 - b) * scale` with `a` and `b` of degree 2.
    Ring { a: &'a dyn Fn(Point) -> f64, b: &'a dyn Fn(Point) -> f64, scale: f64 },
}

impl NurbsCurve {
    /// Every parameter between `t0` and `t1` at which `g` can change between
    /// rising and falling along the curve, and the joints between pieces. Turns
    /// that change `g` by less than `noise` in total are left out.
    pub(crate) fn turns(&self, g: &Form, t0: f64, t1: f64, noise: f64, out: &mut Params) {
        let rational = self.is_rational();
        self.pieces_in(t0, t1, |a, b, net| {
            if a > t0 {
                out.push(a);
            }
            let (degree, n) = g.along(net);
            // With `n'` for the steps between coefficients, the derivative of
            // `N / w^m` is `m n (N' w - N w') / w^(m + 1)`.
            let steps = |c: &[f64]| -> Net { c.windows(2).map(|w| w[1] - w[0]).collect() };
            let mut d = steps(&n);
            let mut least = 1.0;
            if rational {
                let w: Net = net.iter().map(|h| h[3]).collect();
                let other = times(&n, &steps(&w));
                d = times(&d, &w);
                d.iter_mut().zip(other).for_each(|(d, o)| *d -= o);
                let low = w.iter().fold(f64::INFINITY, |a, &b| a.min(b));
                least = (0..=degree).fold(1.0, |a, _| a * low);
            }
            // The mean size of the coefficients bounds how far `g` goes up and
            // down in total.
            let total = d.iter().map(|d| d.abs()).sum::<f64>() * (n.len() - 1) as f64;
            if total > noise * least * d.len() as f64 {
                bernstein_roots(&d, &mut |x| out.push(a + (b - a) * x));
            }
        });
    }

    /// Hands out the pieces between `t0` and `t1`, cut to that range: where each
    /// starts and ends, and its control points. On a closed curve the range may
    /// run over the seam.
    fn pieces_in(&self, t0: f64, t1: f64, mut f: impl FnMut(f64, f64, &[Hom])) {
        let (first, last) = self.domain();
        let period = if self.is_closed() { last - first } else { 0.0 };
        let turn = if period > 0.0 { ((t0 - first) / period).floor() * period } else { 0.0 };
        let mut buf = [[0.0; 4]; super::MAX_DEGREE + 1];
        for shift in [turn, turn + period].into_iter().take(if period > 0.0 { 2 } else { 1 }) {
            let from = self.breaks()[1..].partition_point(|b| b + shift <= t0);
            for s in self.spans().skip(from) {
                let (a, b) = (s.t0 + shift, s.t1 + shift);
                if a >= t1 {
                    return;
                }
                let x0 = if t0 <= a { START } else { Place::between(t0, a, b) };
                let x1 = if t1 >= b { END } else { Place::between(t1, a, b) };
                if !(x0.from_start < x1.from_start) {
                    continue;
                }
                if (x0, x1) == (START, END) {
                    f(a, b, s.points);
                    continue;
                }
                let m = s.points.len();
                buf[..m].copy_from_slice(s.points);
                basis::clip(&mut buf[..m], 0, 1, m - 1, x0, x1);
                f(a.max(t0), b.min(t1), &buf[..m]);
            }
        }
    }
}

impl Form<'_> {
    /// The degree, and the coefficients of `N` on the piece with these control
    /// points.
    fn along(&self, net: &[Hom]) -> (usize, Net) {
        match self {
            Form::Linear(g) => (1, net.iter().map(|h| h[3] * g(project(h))).collect()),
            Form::Square(g) => (2, square(net, g)),
            Form::Ring { a, b, scale } => {
                let (a, b, w) = (square(net, a), square(net, b), square(net, &|_| 1.0));
                let mut n = times(&a, &a);
                n.iter_mut().zip(times(&b, &w)).for_each(|(n, b)| *n = (*n - b) * scale);
                (4, n)
            }
        }
    }
}

/// The coefficients of `w^2 g(X / w)` for a `g` of degree 2.
///
/// Such a `g` comes from a function `G(p, q)` that is linear in both points and
/// gives `g` where they are the same. The value of `g` in the middle between two
/// points tells `G` of them.
fn square(net: &[Hom], g: &dyn Fn(Point) -> f64) -> Net {
    let n = net.len() - 1;
    let points = net.iter().map(project);
    let at: SmallVec<[(Point, f64); 16]> = points.map(|p| (p, g(p))).collect();
    let (one, two) = (choose(n), choose(2 * n));
    let mut out: Net = smallvec![0.0; 2 * n + 1];
    for i in 0..=n {
        let (p, gp) = at[i];
        let f = one[i] * net[i][3];
        out[2 * i] += f * f * gp;
        for j in i + 1..=n {
            let (q, gq) = at[j];
            let both = 2.0 * g((p + q) * 0.5) - 0.5 * (gp + gq);
            out[i + j] += 2.0 * f * one[j] * net[j][3] * both;
        }
    }
    out.iter_mut().zip(two).for_each(|(c, k)| *c /= k);
    out
}

/// The product of two polynomials in Bernstein form.
fn times(a: &[f64], b: &[f64]) -> Net {
    let (n, m) = (a.len() - 1, b.len() - 1);
    let (ka, kb, k) = (choose(n), choose(m), choose(n + m));
    let mut out: Net = smallvec![0.0; n + m + 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] += (ka[i] * x) * (kb[j] * y);
        }
    }
    out.iter_mut().zip(k).for_each(|(c, k)| *c /= k);
    out
}

/// The binomial numbers of `n`.
fn choose(n: usize) -> Net {
    let mut k = 1.0;
    (0..=n)
        .map(|i| {
            let now = k;
            k = k * (n - i) as f64 / (i + 1) as f64;
            now
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Curve, Surface};
    use crate::math::{Frame, Vec3, vec::vec3};
    use std::sync::Arc;

    fn surfaces() -> [Surface; 5] {
        let f = Frame::from_z(vec3(0.1, -0.2, 0.05), vec3(0.3, 0.5, 1.0).unit());
        let (sin, cos) = (0.6, 0.8);
        [
            Surface::Plane(f),
            Surface::Cylinder { f, r: 0.5 },
            Surface::Cone { f, r: 0.4, sin, cos },
            Surface::Sphere { f, r: 0.7 },
            Surface::Torus { f, major: 0.8, minor: 0.3 },
        ]
    }

    /// Between two neighbouring places the equation of the surface only rises or
    /// only falls.
    fn turns_are_found(c: &NurbsCurve, s: &Surface, t0: f64, t1: f64, name: &str) {
        let curve = Curve::Nurbs(Arc::new(c.clone()));
        let mut ts = curve.turning_params_on(s, t0, t1, 1e-13);
        assert!(ts.iter().all(|&t| t >= t0 && t <= t1), "{name}");
        ts.extend([t0, t1]);
        ts.sort_unstable_by(f64::total_cmp);
        let g = |t: f64| s.implicit(c.eval(t));
        for w in ts.windows(2) {
            let up = g(w[1]) - g(w[0]);
            let mut last = g(w[0]);
            for k in 1..=40 {
                let v = g(w[0] + (w[1] - w[0]) * k as f64 / 40.0);
                assert!((v - last) * up.signum() > -1e-12, "{name}: {:e} at {w:?}", v - last);
                last = v;
            }
        }
    }

    #[test]
    fn every_turn_of_a_spline_is_found() {
        // Waves of nearly the highest number that the degree allows, and weights
        // that differ up to 20 times.
        for case in 0..240u32 {
            let part = |k: u32| {
                let x = libm::sin((case * 31 + k) as f64 * 12.9898) * 43758.5453;
                x - x.floor()
            };
            let degree = 1 + case as usize % 15;
            let spans = 1 + case as usize / 15 % 3;
            let n = degree * spans + 1;
            let points = (0..n as u32)
                .map(|k| {
                    vec3(part(3 * k) - 0.5, part(3 * k + 1) - 0.5, part(3 * k + 2) - 0.5) * 2.0
                })
                .collect();
            let weights =
                (case % 2 == 1).then(|| (0..n as u32).map(|k| 0.2 + 3.8 * part(100 + k)).collect());
            let mut knots = vec![0.0; degree + 1];
            for k in 1..spans {
                knots.extend(vec![k as f64 / spans as f64; degree]);
            }
            knots.extend(vec![1.0; degree + 1]);
            let c = NurbsCurve::new(degree, knots, points, weights).unwrap();
            for (k, s) in surfaces().iter().enumerate() {
                turns_are_found(&c, s, 0.0, 1.0, &format!("case {case} surface {k}"));
                turns_are_found(&c, s, 0.13, 0.71, &format!("part of case {case} surface {k}"));
            }
        }
    }

    #[test]
    fn a_range_may_run_over_the_seam() {
        let f = Frame::from_z(Vec3::ZERO, vec3(0.1, 0.2, 1.0).unit());
        let c = NurbsCurve::arc(&f, 0.9, 0.0, std::f64::consts::TAU).unwrap();
        assert!(c.is_closed());
        let (a, b) = c.domain();
        for (k, s) in surfaces().iter().enumerate() {
            for from in [-1.3, -0.2, 0.0, 0.4, 0.9] {
                let t0 = a + from * (b - a);
                turns_are_found(&c, s, t0, t0 + 0.8 * (b - a), &format!("surface {k} from {from}"));
            }
        }
    }
}
