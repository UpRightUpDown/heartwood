//! Curves.

use super::nurbs::{Form, NurbsCurve};
use super::section::SectionCurve;
use super::{Mover, Surface, surface::torus_reach};
use crate::math::poly::{self, Params};
use crate::math::{
    Aabb, Frame, Point, Transform, Vec3, asinh, atan2, cosh, exp, ln, sin_cos, sinh, wrap_angle,
};
use smallvec::SmallVec;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    /// `o + t d`, `d` a unit vector.
    Line { o: Point, d: Vec3 },
    /// `o + r (cos t x + sin t y)`
    Circle { f: Frame, r: f64 },
    /// `o + a cos t x + b sin t y`
    Ellipse { f: Frame, a: f64, b: f64 },
    /// `o + t y + t^2 / (4 focal) x`
    Parabola { f: Frame, focal: f64 },
    /// `o + a cosh t x + b sinh t y`
    Hyperbola { f: Frame, a: f64, b: f64 },
    /// The exact intersection of two surfaces.
    Section(Arc<SectionCurve>),
    /// A free-form curve. It must be smooth.
    Nurbs(Arc<NurbsCurve>),
}

impl Curve {
    pub fn line(a: Point, b: Point) -> Curve {
        Curve::Line { o: a, d: (b - a).unit() }
    }
    pub fn circle(f: Frame, r: f64) -> Curve {
        Curve::Circle { f, r }
    }

    #[inline]
    pub fn eval(&self, t: f64) -> Point {
        match self {
            Curve::Line { o, d } => *o + *d * t,
            Curve::Circle { f, r } => {
                let (s, c) = sin_cos(t);
                f.o + (f.x * c + f.y * s) * *r
            }
            Curve::Ellipse { f, a, b } => {
                let (s, c) = sin_cos(t);
                f.o + f.x * (a * c) + f.y * (b * s)
            }
            Curve::Parabola { f, focal } => f.o + f.y * t + f.x * (t * t / (4.0 * focal)),
            Curve::Hyperbola { f, a, b } => f.o + f.x * (a * cosh(t)) + f.y * (b * sinh(t)),
            Curve::Section(s) => s.eval(t),
            Curve::Nurbs(s) => s.eval(t),
        }
    }

    pub fn d1(&self, t: f64) -> (Point, Vec3) {
        match self {
            Curve::Line { o, d } => (*o + *d * t, *d),
            Curve::Circle { f, r } => {
                let (s, c) = sin_cos(t);
                (f.o + (f.x * c + f.y * s) * *r, (f.y * c - f.x * s) * *r)
            }
            Curve::Ellipse { f, a, b } => {
                let (s, c) = sin_cos(t);
                (f.o + f.x * (a * c) + f.y * (b * s), f.y * (b * c) - f.x * (a * s))
            }
            Curve::Parabola { f, focal } => {
                (f.o + f.y * t + f.x * (t * t / (4.0 * focal)), f.y + f.x * (t / (2.0 * focal)))
            }
            Curve::Hyperbola { f, a, b } => {
                let (s, c) = (sinh(t), cosh(t));
                (f.o + f.x * (a * c) + f.y * (b * s), f.x * (a * s) + f.y * (b * c))
            }
            Curve::Section(s) => s.d1(t),
            Curve::Nurbs(s) => s.d1(t),
        }
    }

    /// Second derivative. Differenced for intersection curves, where it only
    /// serves to order near-tangent directions and to place samples.
    pub fn d2(&self, t: f64) -> Vec3 {
        match self {
            Curve::Line { .. } => Vec3::ZERO,
            Curve::Circle { f, .. } | Curve::Ellipse { f, .. } => f.o - self.eval(t),
            Curve::Parabola { f, focal } => f.x / (2.0 * focal),
            Curve::Hyperbola { f, .. } => self.eval(t) - f.o,
            Curve::Nurbs(s) => s.d2(t).2,
            Curve::Section(s) => {
                let (lo, hi) = s.domain();
                let h = (hi - lo) * 1e-5;
                let (a, b) =
                    if s.closed { (t - h, t + h) } else { ((t - h).max(lo), (t + h).min(hi)) };
                (s.d1(b).1 - s.d1(a).1) / (b - a)
            }
        }
    }

    pub fn tangent(&self, t: f64) -> Vec3 {
        self.d1(t).1.unit()
    }

    /// The axis and the half angle of a cone that holds all tangents between `t0` and
    /// `t1`. `None` when they are not known to stay within a right angle of an axis.
    pub(crate) fn tangent_cone(&self, t0: f64, t1: f64) -> Option<(Vec3, f64)> {
        let (axis, half) = match self {
            Curve::Line { d, .. } => (*d, 0.0),
            Curve::Section(s) => return s.tangent_cone(t0, t1),
            Curve::Nurbs(s) => return s.tangent_cone(t0, t1),
            // Conics always turn to the same side, so an end is farthest from the middle.
            _ => {
                let round = matches!(self, Curve::Circle { .. } | Curve::Ellipse { .. });
                if round && t1 - t0 >= PI {
                    return None;
                }
                let axis = self.tangent(0.5 * (t0 + t1));
                let half = [t0, t1].map(|t| self.tangent(t).angle(axis));
                (axis, half[0].max(half[1]) + 1e-12)
            }
        };
        (half < 0.5 * PI).then_some((axis, half))
    }

    /// Period of the parametrisation, for curves that close on themselves.
    pub fn period(&self) -> Option<f64> {
        match self {
            Curve::Circle { .. } | Curve::Ellipse { .. } => Some(TAU),
            Curve::Section(s) if s.closed => Some(s.domain().1),
            Curve::Nurbs(s) if s.is_closed() => Some(s.domain().1 - s.domain().0),
            _ => None,
        }
    }

    /// Parameters over which the curve exists.
    pub fn domain(&self) -> (f64, f64) {
        match self {
            Curve::Circle { .. } | Curve::Ellipse { .. } => (0.0, TAU),
            Curve::Section(s) => s.domain(),
            Curve::Nurbs(s) => s.domain(),
            _ => (f64::NEG_INFINITY, f64::INFINITY),
        }
    }

    /// Parameter of the closest point of the whole curve. For a periodic curve
    /// the result lies within one period starting at `lo`.
    pub fn project(&self, p: Point, lo: f64) -> f64 {
        match self {
            Curve::Line { o, d } => (p - *o).dot(*d),
            Curve::Circle { f, .. } => {
                let q = p - f.o;
                wrap_angle(atan2(q.dot(f.y), q.dot(f.x)), lo)
            }
            Curve::Ellipse { f, a, b } => {
                let q = p - f.o;
                let (x, y) = (q.dot(f.x), q.dot(f.y));
                let t = ellipse_angle(x, y, *a, *b);
                // The angle is off by the rounding of a number times the square of
                // `a / b`. On a long ellipse, that is far along the curve.
                let long = a.max(*b) > 100.0 * a.min(*b);
                wrap_angle(if long { self.newton_project(p, t) } else { t }, lo)
            }
            Curve::Parabola { f, focal } => {
                let q = p - f.o;
                let (x, y) = (q.dot(f.x), q.dot(f.y));
                self.newton_project(
                    p,
                    if x > 0.0 { (4.0 * focal * x).sqrt().copysign(y) } else { y },
                )
            }
            Curve::Hyperbola { f, b, .. } => {
                let q = p - f.o;
                self.newton_project(p, asinh(q.dot(f.y) / b))
            }
            Curve::Section(s) => {
                let mut best = (f64::INFINITY, 0.0);
                for w in s.nodes.windows(2) {
                    let e = w[1].p - w[0].p;
                    let k = ((p - w[0].p).dot(e) / e.norm2().max(1e-300)).clamp(0.0, 1.0);
                    let d = (w[0].p + e * k).dist2(p);
                    if d < best.0 {
                        best = (d, w[0].t + k * (w[1].t - w[0].t));
                    }
                }
                let t = self.newton_project(p, best.1);
                if s.closed {
                    poly_wrap(t, lo, s.domain().1)
                } else {
                    t.clamp(s.domain().0, s.domain().1)
                }
            }
            Curve::Nurbs(s) => {
                let (a, b) = s.domain();
                let t = s.project(p, None, (a, b));
                if s.is_closed() { poly_wrap(t, lo, b - a) } else { t }
            }
        }
    }

    fn newton_project(&self, p: Point, mut t: f64) -> f64 {
        for _ in 0..12 {
            let (c, d) = self.d1(t);
            let r = c - p;
            // Gauss-Newton with the curvature term when it helps convergence.
            let mut den = d.norm2();
            let full = den + r.dot(self.d2(t));
            if full > 0.25 * den {
                den = full;
            }
            let step = r.dot(d) / den.max(1e-300);
            t -= step;
            if step.abs() * d.norm() < 1e-15 * (1.0 + c.norm()) {
                break;
            }
        }
        t
    }

    pub fn transformed(&self, tr: &Transform) -> Curve {
        self.moved(&mut Mover::new(tr))
    }

    /// The same, sharing free-form surfaces with everything else that goes
    /// through this mover.
    pub(crate) fn moved(&self, m: &mut Mover) -> Curve {
        let tr = m.t;
        // The frame of a mirrored conic turns over, which keeps the parameter.
        let fr = |f: &Frame| {
            let (x, y) = (tr.dir(f.x), tr.dir(f.y));
            Frame { o: tr.point(f.o), x, y, z: x.cross(y) }
        };
        let s = tr.scale;
        match self {
            Curve::Line { o, d } => Curve::Line { o: tr.point(*o), d: tr.dir(*d) },
            Curve::Circle { f, r } => Curve::Circle { f: fr(f), r: r * s },
            Curve::Ellipse { f, a, b } => Curve::Ellipse { f: fr(f), a: a * s, b: b * s },
            Curve::Parabola { f, focal } => Curve::Parabola { f: fr(f), focal: focal * s },
            Curve::Hyperbola { f, a, b } => Curve::Hyperbola { f: fr(f), a: a * s, b: b * s },
            Curve::Section(c) => Curve::Section(m.sections.find(c).unwrap_or_else(|| {
                let new = c.moved(m);
                m.sections.keep(c, new)
            })),
            Curve::Nurbs(c) => Curve::Nurbs(
                m.curves.find(c).unwrap_or_else(|| m.curves.keep(c, c.transformed(tr))),
            ),
        }
    }

    /// Factor by which parameters of this curve grow under a scale.
    pub fn param_scale(&self, scale: f64) -> f64 {
        match self {
            Curve::Line { .. } | Curve::Parabola { .. } | Curve::Section(_) => scale,
            _ => 1.0,
        }
    }

    pub fn bbox(&self, t0: f64, t1: f64) -> Aabb {
        let mut b = Aabb::from_points([self.eval(t0), self.eval(t1)]);
        let mut conic = |f: &Frame, a: f64, c: f64| {
            for i in 0..3 {
                let t = wrap_angle(atan2(c * f.y[i], a * f.x[i]), t0);
                for t in [t, wrap_angle(t + std::f64::consts::PI, t0)] {
                    if t < t1 {
                        b.add(self.eval(t));
                    }
                }
            }
        };
        match self {
            Curve::Line { .. } => {}
            Curve::Circle { f, r } => conic(f, *r, *r),
            Curve::Ellipse { f, a, b } => conic(f, *a, *b),
            Curve::Parabola { f, focal } => {
                for i in 0..3 {
                    let t = -2.0 * focal * f.y[i] / f.x[i];
                    if t > t0 && t < t1 {
                        b.add(self.eval(t));
                    }
                }
            }
            Curve::Hyperbola { f, a, b: hb } => {
                for i in 0..3 {
                    let k = -hb * f.y[i] / (a * f.x[i]);
                    if k.abs() < 1.0 {
                        let t = 0.5 * libm::log((1.0 + k) / (1.0 - k));
                        if t > t0 && t < t1 {
                            b.add(self.eval(t));
                        }
                    }
                }
            }
            Curve::Section(s) => b = s.bbox(t0, t1),
            Curve::Nurbs(s) => b = s.bbox(t0, t1),
        }
        b
    }

    /// Plane that holds the whole curve, as a point and unit normal. A line
    /// has none, because it has many.
    pub fn plane(&self) -> Option<(Point, Vec3)> {
        match self {
            Curve::Circle { f, .. }
            | Curve::Ellipse { f, .. }
            | Curve::Parabola { f, .. }
            | Curve::Hyperbola { f, .. } => Some((f.o, f.z)),
            _ => None,
        }
    }

    /// `t0`, the places up to `t1` between which the curve is smooth and does
    /// not turn far, and `t1`.
    pub fn smooth_cuts(&self, t0: f64, t1: f64, out: &mut SmallVec<[f64; 32]>) {
        out.push(t0);
        let pad = 1e-9 * (t1 - t0);
        let mut add = |t: f64| {
            if t > out[out.len() - 1] + pad && t < t1 - pad {
                out.push(t);
            }
        };
        let mut even = |n: usize| (1..n).for_each(|k| add(t0 + (t1 - t0) * k as f64 / n as f64));
        match self {
            Curve::Line { .. } => {}
            Curve::Circle { .. } | Curve::Ellipse { .. } => {
                even(((t1 - t0) / 0.8).ceil().max(1.0) as usize)
            }
            Curve::Parabola { .. } | Curve::Hyperbola { .. } => even(4),
            Curve::Section(s) => {
                let len = s.domain().1;
                for turn in 0..if s.closed { 2 } else { 1 } {
                    s.nodes.iter().for_each(|n| add(n.t + turn as f64 * len));
                }
            }
            Curve::Nurbs(s) => s.breaks_in(t0, t1).for_each(add),
        }
        out.push(t1);
    }

    /// Turning points of `g(curve(t))` on `[t0, t1]`, where `g` is a
    /// polynomial of degree `deg` in space, with some places more.
    ///
    /// For lines and conics `g` along the curve is a polynomial in a parameter
    /// of its own, and for splines of degree 1 and 2 of `g` also. Then the rule
    /// of Descartes finds every turning point. Section curves have no such form,
    /// and there it is a search between their points.
    pub fn turning_params(
        &self,
        g: impl Fn(Point) -> f64,
        deg: usize,
        t0: f64,
        t1: f64,
        noise: f64,
    ) -> Params {
        let mut out = Params::new();
        let mut vals = [0.0; poly::MAX_DEGREE + 1];
        match self {
            Curve::Line { .. } => {
                if deg < 2 {
                    return out;
                }
                let xs = poly::nodes(deg);
                for i in 0..=deg {
                    vals[i] = g(self.eval(t0 + (t1 - t0) * xs[i]));
                }
                poly::turning_points(&vals[..=deg], noise, |x| out.push(t0 + (t1 - t0) * x));
            }
            Curve::Circle { .. } | Curve::Ellipse { .. } => {
                if deg == 1 {
                    // a cos t + b sin t + c has closed form turning points.
                    let (p0, p1, p2) =
                        (self.eval(0.0), self.eval(TAU * 0.25), self.eval(TAU * 0.5));
                    let (g0, g1, g2) = (g(p0), g(p1), g(p2));
                    let c = 0.5 * (g0 + g2);
                    let (a, b) = (0.5 * (g0 - g2), g1 - c);
                    if a.abs() + b.abs() > noise {
                        let t = atan2(b, a);
                        let mut k = wrap_angle(t, t0);
                        if k - std::f64::consts::PI > t0 {
                            k -= std::f64::consts::PI;
                        }
                        while k < t1 {
                            out.push(k);
                            k += std::f64::consts::PI;
                        }
                    }
                    return out;
                }
                trig_turning_params(|t| g(self.eval(t)), deg, t0, t1, noise, &mut out);
            }
            Curve::Parabola { .. } => {
                let n = 2 * deg;
                let xs = poly::nodes(n);
                for i in 0..=n {
                    vals[i] = g(self.eval(t0 + (t1 - t0) * xs[i]));
                }
                poly::turning_points(&vals[..=n], noise, |x| out.push(t0 + (t1 - t0) * x));
            }
            Curve::Hyperbola { f, a, b } if deg == 1 => {
                // a cosh t + b sinh t + c turns where tanh t = -b / a.
                let c = g(f.o);
                let (x, y) = (g(f.o + f.x * *a) - c, g(f.o + f.y * *b) - c);
                if y.abs() < x.abs() {
                    let k = y / x;
                    let t = 0.5 * libm::log((1.0 - k) / (1.0 + k));
                    if t > t0 && t < t1 {
                        out.push(t);
                    }
                }
            }
            Curve::Hyperbola { .. } => {
                hyperbola_turns(|t| g(self.eval(t)), deg, t0, t1, noise, &mut out)
            }
            Curve::Nurbs(s) if deg == 1 => s.turns(&Form::Linear(&g), t0, t1, noise, &mut out),
            Curve::Nurbs(s) if deg == 2 => s.turns(&Form::Square(&g), t0, t1, noise, &mut out),
            Curve::Section(_) | Curve::Nurbs(_) => {
                // The model is fitted between the places where the curve is less smooth.
                let noise = fitted(noise);
                let f = |t: f64| g(self.eval(t));
                let mut cuts = SmallVec::new();
                self.smooth_cuts(t0, t1, &mut cuts);
                for w in cuts.windows(2) {
                    if w[0] > t0 {
                        out.push(w[0]);
                    }
                    poly::turning_points_of(&f, w[0], w[1], noise, &mut out);
                }
            }
        }
        out
    }

    /// Turning points on `[t0, t1]` of the equation of a surface along the curve.
    ///
    /// Far from a ring its equation grows with the fourth power of the distance. On a
    /// piece that is much longer than the ring the rounding of those values hides the
    /// turns inside of it, so the piece is halved. The halves that are clear of the
    /// ring do not cross it, and are left out.
    pub fn turning_params_on(&self, s: &Surface, t0: f64, t1: f64, noise: f64) -> Params {
        /// How many times as long as the ring a piece may be. The fourth power of this
        /// times the rounding of a number is a billionth of the size of the ring.
        const LONG: f64 = 50.0;
        let Surface::Torus { f, major, minor } = s else {
            return self.turning_params(|p| s.implicit(p), s.implicit_degree(), t0, t1, noise);
        };
        let reach = torus_reach(*major, *minor);
        // Twice the reach leaves more room than any tolerance needs.
        let around = Aabb::from_points([f.o]).grow(2.0 * reach);
        let size = match self {
            Curve::Circle { r, .. } => *r,
            Curve::Ellipse { a, b, .. } => a.max(*b),
            _ => 0.0,
        };
        let mut out = Params::new();
        let mut todo: SmallVec<[(f64, f64); 32]> = SmallVec::new();
        todo.push((t0, t1));
        while let Some((a, b)) = todo.pop() {
            if a > t0 {
                out.push(a);
            }
            let region = self.bbox(a, b);
            if (a, b) != (t0, t1) && !region.overlaps(&around) {
                continue;
            }
            let mid = 0.5 * (a + b);
            if region.diagonal() > LONG * reach && a < mid && mid < b {
                todo.extend([(mid, b), (a, mid)]);
            } else if size > LONG * reach {
                // The search for them on a circle takes values from all around it, and
                // the far ones are as large as before. This one stays on the arc.
                let g = |t: f64| s.implicit(self.eval(t));
                poly::turning_points_of(&g, a, b, fitted(noise), &mut out);
            } else {
                self.turns_on_ring((f, *major, *minor), a, b, noise, &mut out);
            }
        }
        out
    }

    /// Turning points on `[t0, t1]` of the equation of a ring along the curve.
    fn turns_on_ring(
        &self,
        (f, major, minor): (&Frame, f64, f64),
        t0: f64,
        t1: f64,
        noise: f64,
        out: &mut Params,
    ) {
        let Curve::Nurbs(c) = self else {
            let ring = Surface::Torus { f: *f, major, minor };
            out.extend(self.turning_params(|p| ring.implicit(p), 4, t0, t1, noise));
            return;
        };
        // The same equation as in `implicit`, in two parts of degree 2.
        let four = 4.0 * major * major;
        let a = |p: Point| (p - f.o).norm2() + major * major - minor * minor;
        let b = |p: Point| four * (p - f.o).reject(f.z).norm2();
        let ring = Form::Ring { a: &a, b: &b, scale: 0.5 / (four * minor) };
        c.turns(&ring, t0, t1, noise, out);
    }
}

/// How far a model that is fitted to a function may be off. A model that is off by a
/// small part of the tolerance shows the turns that matter.
fn fitted(noise: f64) -> f64 {
    noise.max(1e-17) * 1e4
}

/// Turning points on `[t0, t1]` of a polynomial of degree `deg` in `cosh t` and
/// `sinh t`.
///
/// With `x = e^t` it is `P(x) / x^deg` for a polynomial `P` of twice the degree.
/// So it turns where `x P'(x) - deg P(x)` is zero, another polynomial.
fn hyperbola_turns(
    f: impl Fn(f64) -> f64,
    deg: usize,
    t0: f64,
    t1: f64,
    noise: f64,
    out: &mut Params,
) {
    // Longer pieces would mix values of very different size.
    let pieces = (0.5 * (t1 - t0)).ceil().max(1.0) as usize;
    let n = 2 * deg;
    let xs = poly::nodes(n);
    let at = |k: usize| t0 + (t1 - t0) * k as f64 / pieces as f64;
    for k in 0..pieces {
        // Counted from the middle of the piece, `x` stays near one.
        let mid = 0.5 * (at(k) + at(k + 1));
        let (a, b) = (exp(at(k) - mid), exp(at(k + 1) - mid));
        if k > 0 {
            out.push(at(k));
        }
        let mut p = [0.0; poly::MAX_DEGREE + 1];
        for i in 0..=n {
            let x = a + (b - a) * xs[i];
            p[i] = f(mid + ln(x)) * powi(x, deg as u32);
        }
        let p = poly::coefficients(&p[..=n]);
        let mut d = [0.0; poly::MAX_DEGREE + 1];
        for i in 0..=n {
            let up = if i < n { (n - i) as f64 * a * (p[i + 1] - p[i]) } else { 0.0 };
            let down = if i > 0 { i as f64 * b * (p[i] - p[i - 1]) } else { 0.0 };
            d[i] = (up + down) / (b - a) - deg as f64 * p[i];
        }
        // The mean size of these bounds how far the function goes up and down.
        let total = d[..=n].iter().map(|d| d.abs()).sum::<f64>() * (b - a) / (n + 1) as f64;
        if total > noise * powi(a, deg as u32 + 1) {
            poly::bernstein_roots(&d[..=n], &mut |x| out.push(mid + ln(a + (b - a) * x)));
        }
    }
}

/// Turning points on `[t0, t1]` of a trigonometric polynomial of degree `deg`.
pub fn trig_turning_params(
    f: impl Fn(f64) -> f64,
    deg: usize,
    t0: f64,
    t1: f64,
    noise: f64,
    out: &mut Params,
) {
    // On an arc, a trigonometric polynomial times a power of (1 + x^2) is an
    // ordinary polynomial in the tangent x of the half angle. The derivative is
    // again a trigonometric polynomial, so its roots come out the same way.
    let n = 2 * deg;
    let pieces = ((t1 - t0) / (TAU / 4.0 + 0.01)).ceil().max(1.0) as usize;
    let xs = poly::nodes(n);
    let mut vals = [0.0; poly::MAX_DEGREE + 1];
    for k in 0..pieces {
        let a = t0 + (t1 - t0) * k as f64 / pieces as f64;
        let b = t0 + (t1 - t0) * (k + 1) as f64 / pieces as f64;
        let mid = 0.5 * (a + b);
        let w = libm::tan(0.25 * (b - a));
        if k > 0 {
            out.push(a);
        }
        for i in 0..=n {
            let x = (2.0 * xs[i] - 1.0) * w;
            let t = mid + 2.0 * libm::atan(x);
            vals[i] = trig_derivative(&f, t, deg) * powi(1.0 + x * x, deg as u32);
        }
        poly::roots_from_values(&vals[..=n], noise, |x| {
            out.push(mid + 2.0 * libm::atan((2.0 * x - 1.0) * w))
        });
    }
}

fn powi(x: f64, n: u32) -> f64 {
    (0..n).fold(1.0, |a, _| a * x)
}

fn poly_wrap(t: f64, lo: f64, period: f64) -> f64 {
    t - ((t - lo) / period).floor() * period
}

/// Largest angle step on a circle of radius `r` that keeps the chord height.
pub fn arc_step(r: f64, chord: f64, angle: f64) -> f64 {
    // The angle from its sine, since its cosine is too close to one to tell small
    // steps apart.
    let by_chord = 4.0 * crate::math::asin((0.5 * chord / r).min(1.0).sqrt());
    by_chord.min(angle).max(1e-4)
}

/// Derivative at `t` of a trigonometric polynomial of degree `n`, exact, from
/// `2n` samples (M. Riesz's interpolation formula).
fn trig_derivative(f: impl Fn(f64) -> f64, t: f64, n: usize) -> f64 {
    let m = 2 * n;
    let mut sum = 0.0;
    for k in 1..=m {
        let a = (2 * k - 1) as f64 * std::f64::consts::PI / m as f64;
        let s = libm::sin(0.5 * a);
        let term = f(t + a) / (s * s);
        sum += if k % 2 == 1 { term } else { -term };
    }
    sum / (4.0 * n as f64)
}

/// Angle parameter of the closest point of an ellipse to `(x, y)`.
fn ellipse_angle(x: f64, y: f64, a: f64, b: f64) -> f64 {
    // Robust iteration on the evolute, in the first quadrant.
    let (px, py) = (x.abs(), y.abs());
    let (mut c, mut s) = (std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2);
    for _ in 0..60 {
        let (ex, ey) = ((a * a - b * b) * c * c * c / a, (b * b - a * a) * s * s * s / b);
        let (rx, ry) = (a * c - ex, b * s - ey);
        let (qx, qy) = (px - ex, py - ey);
        let r = (rx * rx + ry * ry).sqrt();
        let q = (qx * qx + qy * qy).sqrt().max(1e-300);
        let nc = ((qx * r / q + ex) / a).clamp(0.0, 1.0);
        let ns = ((qy * r / q + ey) / b).clamp(0.0, 1.0);
        let l = (nc * nc + ns * ns).sqrt().max(1e-300);
        let (nc, ns) = (nc / l, ns / l);
        let done = (nc - c).abs() + (ns - s).abs() < 1e-16;
        (c, s) = (nc, ns);
        if done {
            break;
        }
    }
    atan2(s.copysign(y), c.copysign(x))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Surface;
    use crate::math::poly::zeros;
    use crate::math::vec::vec3;

    /// A plane cuts a cone with a far apex in such ellipses.
    #[test]
    fn points_on_a_long_ellipse_are_found_where_they_are() {
        let f = Frame::from_z(vec3(1.0, 2.0, 3.0), vec3(1.0, 1.0, 0.3));
        for a in [5e2, 1e4, 1.3e5, 1e6] {
            for c in [Curve::Ellipse { f, a, b: 4.0 }, Curve::Ellipse { f, a: 4.0, b: a }] {
                for i in 0..500 {
                    let p = c.eval(0.0126 * f64::from(i));
                    let d = c.eval(c.project(p, 0.0)).dist(p);
                    assert!(d < 1e-14 * a + 1e-12, "{a}, {i}: {d:e}");
                }
            }
        }
    }

    #[test]
    fn projection_finds_the_closest_point() {
        let f = Frame::from_z(vec3(1.0, 2.0, 3.0), vec3(1.0, 1.0, 0.3));
        let curves = [
            Curve::Circle { f, r: 2.0 },
            Curve::Ellipse { f, a: 5.0, b: 1.0 },
            Curve::Parabola { f, focal: 0.7 },
            Curve::Hyperbola { f, a: 1.0, b: 2.0 },
        ];
        for c in &curves {
            for q in [vec3(3.0, 1.0, 0.5), vec3(-2.0, 0.1, 7.0), vec3(1.3, 2.2, 3.1)] {
                let t = c.project(q, 0.0);
                let d = c.eval(t).dist(q);
                let best = (0..20000)
                    .map(|i| c.eval(-10.0 + i as f64 * 1e-3).dist(q))
                    .fold(f64::INFINITY, f64::min);
                assert!(d <= best + 1e-9, "{c:?} {q:?}: {d} vs {best}");
            }
        }
    }

    #[test]
    fn a_circle_against_a_torus_finds_all_eight_crossings() {
        let torus = Surface::Torus { f: Frame::WORLD, major: 5.0, minor: 1.0 };
        let c = Curve::Circle {
            f: Frame::from_zx(vec3(0.0, 0.0, 0.4), vec3(0.05, 0.02, 1.0), Vec3::X)
                .at(vec3(3.2, 0.0, 0.0)),
            r: 4.5,
        };
        let (t0, t1) = (0.3, 0.3 + TAU);
        let turn = c.turning_params(|p| torus.implicit(p), 4, t0, t1, 1e-13);
        let g = |t: f64| torus.dist(c.eval(t));
        let z = zeros(g, t0, t1, &turn, 1e-9);
        // Count sign changes by brute force.
        let n = 200_000;
        let brute = (0..n)
            .filter(|i| {
                let a = t0 + TAU * *i as f64 / n as f64;
                (g(a) > 0.0) != (g(a + TAU / n as f64) > 0.0)
            })
            .count();
        assert_eq!(z.points().iter().filter(|z| z.crosses()).count(), brute);
        for z in z.points() {
            assert!(g(z.t).abs() < 1e-12);
        }
    }

    #[test]
    fn an_intersection_curve_lies_on_both_surfaces_and_its_derivative_is_exact() {
        // Two crossed cylinders: x^2 + y^2 = 1 and y^2 + z^2 = 4.
        let a = Surface::Cylinder { f: Frame::WORLD, r: 1.0 };
        let b = Surface::Cylinder { f: Frame::from_z(Vec3::ZERO, Vec3::X), r: 2.0 };
        let pts: Vec<Point> = (0..=16)
            .map(|i| {
                let (s, c) = sin_cos(TAU * (i % 16) as f64 / 16.0);
                vec3(c, s, (4.0 - s * s).sqrt())
            })
            .collect();
        let c = Curve::Section(Arc::new(SectionCurve::new(a.clone(), b.clone(), &pts, true)));
        let len = c.period().unwrap();
        for i in 0..100 {
            let t = len * (i as f64 + 0.37) / 100.0;
            let (p, d) = c.d1(t);
            assert!(a.dist(p).abs() < 1e-13 && b.dist(p).abs() < 1e-13);
            let h = 1e-6;
            let fd = (c.eval(t + h) - c.eval(t - h)) / (2.0 * h);
            assert!((fd - d).norm() < 1e-7, "{fd:?} {d:?}");
        }
        let q = vec3(0.6, 0.9, 1.7);
        let t = c.project(q, 0.0);
        let best = (0..20000).map(|i| c.eval(len * i as f64 / 2e4).dist(q)).fold(9.0, f64::min);
        assert!(c.eval(t).dist(q) <= best + 1e-9);
    }
}
