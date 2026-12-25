//! Exact forms of the surfaces and curves with formulas.
//!
//! A surface is taken as its numbers in doubles say. Only directions are made
//! unit vectors, since that is what they stand for.

use crate::big::*;
use crate::search::{Rng, limits, parts};
use heartwood::geom::{Curve, Surface};
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Vec3};

pub struct Exact {
    pub kind: usize,
    pub o: V,
    pub x: V,
    pub y: V,
    pub z: V,
    /// Radius, or that of the tube.
    pub r: Q,
    pub major: Q,
    pub sin: Q,
    pub cos: Q,
}

pub const NAMES: [&str; 5] = ["plane", "cylinder", "cone", "sphere", "torus"];

impl Exact {
    pub fn new(s: &Surface) -> Exact {
        let f = s.frame();
        let z = v(f.z).unit();
        let x = v(f.x);
        let x = x.minus(&z.times(&x.dot(&z))).unit();
        let y = z.cross(&x);
        let (zero, one) = (q(0.0), q(1.0));
        let (kind, r, major, sin, cos) = match s {
            Surface::Plane(_) => (0, zero.clone(), zero.clone(), zero, one),
            Surface::Cylinder { r, .. } => (1, q(*r), zero.clone(), zero, one),
            Surface::Cone { r, sin, cos, .. } => {
                let l = (q(*sin).sq() + q(*cos).sq()).sqrt();
                (2, q(*r), zero, q(*sin) / &l, q(*cos) / &l)
            }
            Surface::Sphere { r, .. } => (3, q(*r), zero.clone(), zero, one),
            Surface::Torus { major, minor, .. } => (4, q(*minor), q(*major), zero, one),
            Surface::Nurbs(_) => unreachable!(),
        };
        Exact { kind, o: v(f.o), x, y, z, r, major, sin, cos }
    }
    /// Distance from the axis and height over the origin.
    pub fn flat(&self, p: &V) -> (Q, Q, V) {
        let d = p.minus(&self.o);
        let h = d.dot(&self.z);
        let w = d.minus(&self.z.times(&h));
        (w.norm(), h, w)
    }
    pub fn dist(&self, p: &V) -> Q {
        let (rho, h, _) = self.flat(p);
        match self.kind {
            0 => h,
            1 => rho - &self.r,
            2 => (rho - &self.r) * &self.cos - h * &self.sin,
            3 => (rho.sq() + h.sq()).sqrt() - &self.r,
            _ => ((rho - &self.major).sq() + h.sq()).sqrt() - &self.r,
        }
    }
    /// The unit normal at the closest point. `None` where there is none.
    pub fn normal(&self, p: &V) -> Option<V> {
        let (rho, h, w) = self.flat(p);
        let none = rho.sign() == 0;
        match self.kind {
            0 => Some(self.z.clone()),
            1 if !none => Some(w.unit()),
            2 if !none => Some(w.unit().times(&self.cos).minus(&self.z.times(&self.sin))),
            3 if !(none && h.sign() == 0) => Some(p.minus(&self.o).unit()),
            4 if !none => {
                let n = w.unit().times(&(rho - &self.major)).plus(&self.z.times(&h));
                (n.norm().sign() != 0).then(|| n.unit())
            }
            _ => None,
        }
    }
    pub fn eval(&self, u: &Q, t: &Q) -> V {
        let e = self.x.times(&u.cos()).plus(&self.y.times(&u.sin()));
        let (a, b) = match self.kind {
            0 => return self.o.plus(&self.x.times(u)).plus(&self.y.times(t)),
            1 => (self.r.clone(), t.clone()),
            2 => (&self.r + t * &self.sin, t * &self.cos),
            3 => (&self.r * t.cos(), &self.r * t.sin()),
            _ => (&self.major + &self.r * t.cos(), &self.r * t.sin()),
        };
        self.o.plus(&e.times(&a)).plus(&self.z.times(&b))
    }
}

// ------------------------------------------------ polynomials in one unknown

pub type Poly = Vec<Q>;

pub fn padd(a: &Poly, b: &Poly) -> Poly {
    let zero = q(0.0);
    (0..a.len().max(b.len()))
        .map(|i| a.get(i).unwrap_or(&zero) + b.get(i).unwrap_or(&zero))
        .collect()
}
pub fn pscale(a: &Poly, k: &Q) -> Poly {
    a.iter().map(|x| x * k).collect()
}
pub fn psub(a: &Poly, b: &Poly) -> Poly {
    padd(a, &pscale(b, &q(-1.0)))
}
pub fn pmul(a: &Poly, b: &Poly) -> Poly {
    let mut out = vec![q(0.0); a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] = &out[i + j] + x * y;
        }
    }
    out
}

/// A piece of a curve as quotients of polynomials in `x`, with the parameter that
/// belongs to `x`.
pub struct Chart {
    pub h: [Poly; 3],
    pub w: Poly,
    pub from: Q,
    pub to: Q,
    kind: u8,
    /// Middle of the piece, for angles.
    mid: Q,
}

impl Chart {
    pub fn param(&self, x: &Q) -> Q {
        match self.kind {
            0 => x.clone(),
            1 => &self.mid + x.atan2(&q(1.0)) * 2.0,
            _ => Q(x.0.clone().ln()),
        }
    }
}

/// The exact point of a curve with a formula.
pub fn curve_at(c: &Curve, t: &Q) -> V {
    let mix = |o: &Vec3, a: (&Vec3, Q), b: (&Vec3, Q)| {
        v(*o).plus(&v(*a.0).times(&a.1)).plus(&v(*b.0).times(&b.1))
    };
    match c {
        Curve::Line { o, d } => v(*o).plus(&v(*d).times(t)),
        Curve::Circle { f, r } => mix(&f.o, (&f.x, t.cos() * *r), (&f.y, t.sin() * *r)),
        Curve::Ellipse { f, a, b } => mix(&f.o, (&f.x, t.cos() * *a), (&f.y, t.sin() * *b)),
        Curve::Parabola { f, focal } => mix(&f.o, (&f.y, t.clone()), (&f.x, t.sq() / *focal / 4.0)),
        Curve::Hyperbola { f, a, b } => mix(&f.o, (&f.x, t.cosh() * *a), (&f.y, t.sinh() * *b)),
        _ => unreachable!(),
    }
}

/// A curve between two parameters as pieces of quotients of polynomials.
pub fn charts(c: &Curve, t0: f64, t1: f64) -> Vec<Chart> {
    // o w + a cx + b cy
    let mix = |o: Vec3,
               a: Vec3,
               ka: f64,
               b: Vec3,
               kb: f64,
               w: &Poly,
               cx: &Poly,
               cy: &Poly|
     -> [Poly; 3] {
        std::array::from_fn(|i| {
            let x = padd(&pscale(w, &q(o[i])), &pscale(cx, &(q(a[i]) * ka)));
            padd(&x, &pscale(cy, &(q(b[i]) * kb)))
        })
    };
    let one = || vec![q(1.0)];
    let line = |x: f64| vec![q(0.0), q(x)];
    let plain = |h| vec![Chart { h, w: one(), from: q(t0), to: q(t1), kind: 0, mid: q(0.0) }];
    match c {
        Curve::Line { o, d } => plain(mix(*o, *d, 1.0, *d, 0.0, &one(), &line(1.0), &line(0.0))),
        Curve::Parabola { f, focal } => {
            let sq = vec![q(0.0), q(0.0), q(1.0) / *focal / 4.0];
            plain(mix(f.o, f.y, 1.0, f.x, 1.0, &one(), &line(1.0), &sq))
        }
        Curve::Hyperbola { f, a, b } => {
            let (w, ch, sh) =
                (line(2.0), vec![q(1.0), q(0.0), q(1.0)], vec![q(-1.0), q(0.0), q(1.0)]);
            let e = |t: f64| Q(q(t).0.exp());
            vec![Chart {
                h: mix(f.o, f.x, *a, f.y, *b, &w, &ch, &sh),
                w,
                from: e(t0),
                to: e(t1),
                kind: 2,
                mid: q(0.0),
            }]
        }
        Curve::Circle { .. } | Curve::Ellipse { .. } => {
            let (f, a, b) = match c {
                Curve::Circle { f, r } => (f, *r, *r),
                Curve::Ellipse { f, a, b } => (f, *a, *b),
                _ => unreachable!(),
            };
            let n = ((t1 - t0) / 2.0).ceil().max(1.0) as usize;
            let at = |k: usize| q(t0) + (q(t1) - t0) * (k as f64) / (n as f64);
            (0..n)
                .map(|k| {
                    let (s, e) = (at(k), at(k + 1));
                    let mid = (&s + &e) * 0.5;
                    let half = (&e - &s) * 0.25;
                    let end = half.sin() / half.cos();
                    // cos and sin of mid + angle, with the tangent of half the angle.
                    let (cm, sm) = (mid.cos(), mid.sin());
                    let (c0, s0) = (vec![q(1.0), q(0.0), q(-1.0)], line(2.0));
                    let cx = psub(&pscale(&c0, &cm), &pscale(&s0, &sm));
                    let sx = padd(&pscale(&c0, &sm), &pscale(&s0, &cm));
                    let w = vec![q(1.0), q(0.0), q(1.0)];
                    Chart {
                        h: mix(f.o, f.x, a, f.y, b, &w, &cx, &sx),
                        w,
                        from: -&end,
                        to: end,
                        kind: 1,
                        mid,
                    }
                })
                .collect()
        }
        _ => unreachable!(),
    }
}

/// The equation of a surface on a piece of a curve, times a power of `w`, and
/// that power. Both nappes of a cone and all sheets of a torus count.
pub fn equation(s: &Exact, c: &Chart) -> (Poly, usize) {
    let d: Vec<Poly> = (0..3).map(|i| psub(&c.h[i], &pscale(&c.w, s.o.at(i)))).collect();
    let dot = |a: &V| (0..3).fold(vec![q(0.0)], |x, i| padd(&x, &pscale(&d[i], a.at(i))));
    let h = dot(&s.z);
    let all = (0..3).fold(vec![q(0.0)], |x, i| padd(&x, &pmul(&d[i], &d[i])));
    let rho2 = psub(&all, &pmul(&h, &h));
    let w2 = pmul(&c.w, &c.w);
    match s.kind {
        0 => (h, 1),
        1 => (psub(&rho2, &pscale(&w2, &s.r.sq())), 2),
        2 => {
            let k = padd(&pscale(&c.w, &(&s.r * &s.cos)), &pscale(&h, &s.sin));
            (psub(&pscale(&rho2, &s.cos.sq()), &pmul(&k, &k)), 2)
        }
        3 => (psub(&all, &pscale(&w2, &s.r.sq())), 2),
        _ => {
            let g = padd(&all, &pscale(&w2, &(s.major.sq() - s.r.sq())));
            (psub(&pmul(&g, &g), &pmul(&pscale(&rho2, &(s.major.sq() * 4.0)), &w2)), 4)
        }
    }
}

/// Parameters in order at which the equation of the surface along the curve has
/// a zero (`true`) or turns.
pub fn events(s: &Exact, c: &Curve, t0: f64, t1: f64) -> Vec<(Q, bool)> {
    let mut out = vec![];
    for c in charts(c, t0, t1) {
        let (f, n) = equation(s, &c);
        // The derivative of f / w^n, without the denominator.
        let turn = psub(
            &pmul(&derivative(&f), &c.w),
            &pscale(
                &pmul(&f, &derivative(&c.w).into_iter().chain([q(0.0)]).collect()),
                &q(n as f64),
            ),
        );
        out.push((c.param(&c.from), false));
        out.extend(roots(&f, &c.from, &c.to).iter().map(|x| (c.param(x), true)));
        out.extend(roots(&turn, &c.from, &c.to).iter().map(|x| (c.param(x), false)));
        out.push((c.param(&c.to), false));
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    out
}

// -------------------------------------------------------------- hard inputs

/// Numbers of a frame: origin, axis and a hint for x.
pub fn draw_frame(r: &mut Rng, far: f64) -> Vec<f64> {
    let k = if r.upto(3) == 0 { 0.0 } else { r.size(-2.0, far) };
    let mut g: Vec<f64> = (0..3).map(|_| k * r.range(-1.0, 1.0)).collect();
    g.extend(r.dir());
    g.extend(r.dir());
    g
}

pub fn frame(g: &[f64]) -> Option<Frame> {
    let z = vec3(g[3], g[4], g[5]);
    let o = vec3(g[0], g[1], g[2]);
    if !(o.abs().max_elem() <= limits().2) || !(z.norm() > 1e-3 && z.norm() < 1e3) {
        return None;
    }
    let f = Frame::from_zx(o, z, vec3(g[6], g[7], g[8]));
    f.x.is_finite().then_some(f)
}

/// Sizes of a surface: two numbers.
pub fn draw_sizes(r: &mut Rng, kind: usize, lo: f64, hi: f64) -> Vec<f64> {
    let a = r.size(lo, hi);
    match kind {
        2 => vec![
            if r.upto(3) == 0 { 0.0 } else { a },
            match r.upto(4) {
                0 => r.size(-6.0, 0.0),
                1 => std::f64::consts::FRAC_PI_2 - r.size(-6.0, 0.0),
                _ => r.range(0.05, 1.5),
            },
        ],
        4 => vec![
            a,
            match r.upto(4) {
                // Rings whose tube almost closes, slender ones, and all others.
                0 => a * (1.0 + r.sign() * r.size(-12.0, -1.0)),
                1 => a * r.size(-6.0, 0.0),
                2 => a * r.size(0.0, 2.0),
                _ => a * r.unit(),
            },
        ],
        _ => vec![a, 0.0],
    }
}

pub fn surface(kind: usize, g: &[f64]) -> Option<Surface> {
    let f = frame(g)?;
    let (a, b) = (g[9], g[10]);
    let (lo, hi, _) = limits();
    let fine = |x: f64| (lo..=hi).contains(&x);
    let least = if parts() { 1e-3 } else { 1e-7 };
    Some(match kind {
        0 => Surface::Plane(f),
        1 if fine(a) => Surface::Cylinder { f, r: a },
        2 if (a == 0.0 || fine(a)) && b > least && b < std::f64::consts::FRAC_PI_2 - least => {
            Surface::cone(f, a, b)
        }
        3 if fine(a) => Surface::Sphere { f, r: a },
        4 if fine(a) && fine(b) => Surface::Torus { f, major: a, minor: b },
        _ => return None,
    })
}
