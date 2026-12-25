//! Bounds that hold on a whole piece of a rolling-ball blend.
//!
//! Between two positions of the ball the blend is a polynomial of low degree,
//! and so is everything that shows whether it is right. The coefficients of a
//! polynomial bound it on a whole interval. So a wave between two places that
//! were looked at cannot stay hidden, however narrow it is.

use super::rolling::{Carrier, Rolling, Station, Stop};
use crate::geom::Surface;
use crate::geom::nurbs::{BezierPatch, NurbsSurface};
use crate::math::{Frame, Vec2, Vec3, hypot};
use smallvec::SmallVec;
use std::ops::{Add, Mul, Sub};

const TERMS: usize = 8;
/// Rounding of one product, with some room.
const ROUNDING: f64 = 8.0 * f64::EPSILON;

/// A function on the interval from -1 to 1 as a sum of Chebyshev polynomials,
/// with a bound for the terms that were left out. None of these polynomials
/// exceeds 1 there, so the sizes of the coefficients add up to a bound for the
/// function.
#[derive(Clone, Copy, Debug)]
struct Series {
    c: [f64; TERMS],
    /// The coefficients from here on are zero.
    n: usize,
    rest: f64,
}

impl Series {
    fn constant(v: f64) -> Series {
        let mut c = [0.0; TERMS];
        c[0] = v;
        Series { c, n: 1, rest: 0.0 }
    }

    /// The cubic with the given values and derivatives at the ends, for a
    /// parameter that grows by `h`.
    fn cubic([a, b]: [f64; 2], [da, db]: [f64; 2], h: f64) -> Series {
        let (da, db) = (0.5 * h * da, 0.5 * h * db);
        let (sum, step) = (0.5 * (a + b), 0.25 * (b - a));
        let (c2, c3) = (0.25 * (db - da), 0.25 * (da + db) - step);
        let (c0, c1) = (sum - c2, 2.0 * step - c3);
        // The squares and cubes in terms of Chebyshev polynomials.
        let mut c = [0.0; TERMS];
        (c[0], c[1], c[2], c[3]) = (c0 + 0.5 * c2, c1 + 0.75 * c3, 0.5 * c2, 0.25 * c3);
        Series { c, n: 4, rest: 0.0 }
    }

    /// The derivative of a polynomial that has no rest.
    fn derivative(&self) -> Series {
        debug_assert!(self.rest == 0.0);
        let mut c = [0.0; TERMS + 1];
        for k in (1..TERMS).rev() {
            c[k - 1] = c[k + 1] + 2.0 * k as f64 * self.c[k];
        }
        c[0] *= 0.5;
        Series { c: c[..TERMS].try_into().unwrap(), n: self.n, rest: 0.0 }
    }

    /// Nowhere is the size of the function larger than this.
    fn size(&self) -> f64 {
        self.c.iter().fold(self.rest, |sum, c| sum + c.abs())
    }

    /// Nowhere is the function smaller than this.
    fn least(&self) -> f64 {
        self.c[0] + self.c[0].abs() - self.size()
    }

    /// One over the square root, by Newton's method. The last step shows how far
    /// off the result is.
    fn inverse_root(&self) -> Option<Series> {
        if self.c[0] <= 0.0 {
            return None;
        }
        let mut z = Series::constant(1.0 / self.c[0].sqrt());
        let mut off = f64::INFINITY;
        for _ in 0..8 {
            let miss = Series::constant(1.0) - *self * z * z;
            let size = miss.size();
            if size > 0.5 || size.is_nan() {
                return None;
            }
            if size >= 0.5 * off {
                // `z / sqrt(1 - miss)` is the exact value.
                z.rest += z.size() * size;
                return Some(z);
            }
            off = size;
            z = z + z * miss * 0.5;
        }
        None
    }
}

impl Add for Series {
    type Output = Series;
    fn add(mut self, o: Series) -> Series {
        self.c.iter_mut().zip(o.c).for_each(|(a, b)| *a += b);
        self.n = self.n.max(o.n);
        self.rest += o.rest;
        self
    }
}

impl Sub for Series {
    type Output = Series;
    fn sub(self, o: Series) -> Series {
        self + o * -1.0
    }
}

impl Mul<f64> for Series {
    type Output = Series;
    fn mul(mut self, k: f64) -> Series {
        self.c.iter_mut().for_each(|c| *c *= k);
        self.rest *= k.abs();
        self
    }
}

impl Mul for Series {
    type Output = Series;
    fn mul(self, o: Series) -> Series {
        // The product of the polynomials `i` and `j` is half the sum of the
        // polynomials `i + j` and `|i - j|`.
        let mut c = [0.0; TERMS];
        let mut left = 0.0;
        for (i, a) in self.c[..self.n].iter().enumerate() {
            for (j, b) in o.c[..o.n].iter().enumerate() {
                let p = 0.5 * a * b;
                match c.get_mut(i + j) {
                    Some(c) => *c += p,
                    None => left += p.abs(),
                }
                c[i.abs_diff(j)] += p;
            }
        }
        let (a, b) = (self.size(), o.size());
        let noise = ROUNDING * a * b;
        // Terms that are smaller than the rounding only cost time, above all
        // when they get so small that the processor slows down.
        let mut n = (self.n + o.n - 1).min(TERMS);
        while n > 1 && c[n - 1].abs() <= noise {
            n -= 1;
            left += c[n].abs();
            c[n] = 0.0;
        }
        let rest = left + self.rest * b + o.rest * a + noise;
        Series { c, n, rest }
    }
}

/// A point or a direction that changes along the piece.
#[derive(Clone, Copy, Debug)]
struct Track([Series; 3]);

impl Track {
    fn cubic([a, b]: [Vec3; 2], [da, db]: [Vec3; 2], h: f64) -> Track {
        let part = |f: fn(Vec3) -> f64| Series::cubic([f(a), f(b)], [f(da), f(db)], h);
        Track([part(|v| v.x), part(|v| v.y), part(|v| v.z)])
    }

    fn derivative(&self) -> Track {
        Track(self.0.map(|s| s.derivative()))
    }

    fn dot(&self, o: &Track) -> Series {
        self.0[0] * o.0[0] + self.0[1] * o.0[1] + self.0[2] * o.0[2]
    }

    fn cross(&self, o: &Track) -> Track {
        let part = |i: usize, j: usize| self.0[i] * o.0[j] - self.0[j] * o.0[i];
        Track([part(1, 2), part(2, 0), part(0, 1)])
    }

    /// Nowhere is the length larger than this.
    fn size(&self) -> f64 {
        let [x, y, z] = &self.0;
        let sum: f64 = (0..TERMS).map(|k| Vec3::new(x.c[k], y.c[k], z.c[k]).norm()).sum();
        sum + Vec3::new(x.rest, y.rest, z.rest).norm()
    }

    /// Coordinates in a frame, for a track that is measured from `o`.
    fn within(&self, f: &Frame, o: Vec3) -> Track {
        let [x, y, z] = self.0;
        Track([f.x, f.y, f.z].map(|d| {
            let mut s = x * d.x + y * d.y + z * d.z;
            s.c[0] += (o - f.o).dot(d);
            s
        }))
    }
}

impl Add for Track {
    type Output = Track;
    fn add(self, o: Track) -> Track {
        Track(std::array::from_fn(|k| self.0[k] + o.0[k]))
    }
}

impl Sub for Track {
    type Output = Track;
    fn sub(self, o: Track) -> Track {
        Track(std::array::from_fn(|k| self.0[k] - o.0[k]))
    }
}

impl Mul<Series> for Track {
    type Output = Track;
    fn mul(self, k: Series) -> Track {
        Track(self.0.map(|s| s * k))
    }
}

/// The largest difference between a length and `r` when their squares differ by
/// no more than `d`.
fn unsquared(d: f64, r: f64) -> f64 {
    d / (r + (r * r - d).max(0.0).sqrt())
}

/// How well one contact fits its face.
struct Fit {
    /// Distance of the rim from the face.
    rim: f64,
    /// Distance of the centre from the line square to the face at the contact.
    aside: f64,
    /// Difference between the radius and the distance of the centre from the
    /// contact.
    along: f64,
}

impl Rolling<'_> {
    /// Checks the blend between two positions on its whole length `h`. The
    /// result bounds the distance between the blend and the pipe swept by the
    /// ball, and between the rims and the faces. Its square is left out.
    ///
    /// An error can also mean that the piece is too long to decide.
    pub(super) fn bound(&self, ends: [&Station; 2], h: f64, halves: bool) -> Result<f64, Stop> {
        let r = self.r;
        let o = (ends[0].centre + ends[1].centre) * 0.5;
        let way = ends.map(|s| s.d_centre.unit());
        let centre = Track::cubic(ends.map(|s| s.centre - o), way, h);
        // Control points of the sections from the centre, times their weights.
        let [from, to] = ends.map(|s| s.arc(r, halves, o));
        let rows: SmallVec<[(Track, Series); 5]> = from
            .iter()
            .zip(&to)
            .map(|(a, b)| {
                let w = Series::cubic([a.w, b.w], [a.dw, b.dw], h);
                (Track::cubic([a.p, b.p], [a.dp, b.dp], h) - centre * w, w)
            })
            .collect();

        // The sections as arcs around the centre. The difference between the
        // squares is a quotient of two polynomials across the blend, and no
        // larger than the largest quotient of their coefficients.
        let mut arc = 0.0f64;
        for i in (0..rows.len() - 1).step_by(2) {
            let mean = |f: &dyn Fn(usize, usize) -> Series| {
                let middle = (f(i, i + 2) + f(i + 1, i + 1) * 2.0) * (1.0 / 3.0);
                [f(i, i), f(i, i + 1), middle, f(i + 1, i + 2), f(i + 2, i + 2)]
            };
            let weight = |i: usize, j: usize| rows[i].1 * rows[j].1;
            let miss = |i: usize, j: usize| rows[i].0.dot(&rows[j].0) - weight(i, j) * (r * r);
            for (m, w) in mean(&miss).iter().zip(mean(&weight)) {
                let least = w.least();
                if least.is_nan() || least <= 0.0 {
                    return Err(Stop::Limit);
                }
                arc = arc.max(m.size() / least);
            }
        }
        let arc = unsquared(arc, r);

        // The speed of a point of the section along the path is linear in its
        // position. The arc lies between its control points, so it goes forwards
        // where they do. It also does where the path bends less than the ball.
        let d = centre.derivative();
        let dd = d.derivative();
        let speed = d.dot(&d);
        let turn = d.cross(&dd);
        let is_open = (speed * speed * speed - turn.dot(&turn) * (r * r)).least() > 0.0;
        if !is_open && !rows.iter().all(|(p, w)| (speed * *w - p.dot(&dd)).least() > 0.0) {
            return Err(Stop::Overlap);
        }

        let mut off = 0.0f64;
        let mut worst = arc;
        for (k, row) in [(0, 0), (1, rows.len() - 1)] {
            // The weight at a rim is 1.
            let to_rim = rows[row].0;
            let fit = match self.sides[k].carrier {
                Carrier::Analytic(s) => {
                    let mut fit = beside_analytic(s, &centre, &to_rim, o).ok_or(Stop::Fold(k))?;
                    fit.along = arc + fit.rim;
                    fit
                }
                Carrier::Nurbs(s) => {
                    let ends = ends.map(|e| (e.uv[k], e.d_contacts[k] / e.d_centre.norm()));
                    let path = Patch::new(s, ends, h).ok_or(Stop::Limit)?;
                    path.beside(&centre, &to_rim, o, r).ok_or(Stop::Fold(k))?
                }
            };
            worst = worst.max(fit.rim);
            off = off.max(hypot(fit.aside, fit.along + fit.aside * fit.aside / r));
        }
        // The centre belongs where the two faces, moved by the radius, meet. The
        // flatter the angle there, the farther away that can be.
        let across = rows[0].0.dot(&rows[rows.len() - 1].0).size() / (r * r);
        if across.is_nan() || across >= 1.0 || off > 0.25 * r {
            return Err(if across >= 1.0 { Stop::Tangent } else { Stop::Limit });
        }
        Ok(worst.max(arc + off * (2.0 / (1.0 - across)).sqrt()))
    }
}

/// Compares a contact with an analytic face. `None` where the face folds when it
/// is moved to the centre.
///
/// The line square to such a face through a point close to it is square to the
/// face at the closest point too, so the direction at the rim serves for both.
fn beside_analytic(s: &Surface, centre: &Track, to_rim: &Track, o: Vec3) -> Option<Fit> {
    let f = s.frame();
    let mid = centre.within(f, o);
    let away = to_rim.within(f, f.o);
    let p = mid + away;
    let [x, y, z] = p.0;
    let none = Series::constant(0.0);
    let round = |a: &Track, b: &Track| a.0[0] * b.0[0] + a.0[1] * b.0[1];
    let rho = |k: Series| Some(k * k.inverse_root()?);
    let (rim, normal) = match s {
        Surface::Plane(_) => (z.size(), Track([none, none, Series::constant(1.0)])),
        Surface::Cylinder { r, .. } => {
            let miss = round(&p, &p) - Series::constant(r * r);
            (unsquared(miss.size(), *r), Track([x, y, none]))
        }
        Surface::Sphere { r, .. } => {
            let miss = p.dot(&p) - Series::constant(r * r);
            (unsquared(miss.size(), *r), p)
        }
        Surface::Cone { r, sin, cos, .. } => {
            let rho = rho(round(&p, &p))?;
            let miss = (rho - Series::constant(*r)) * *cos - z * *sin;
            (miss.size(), Track([x * *cos, y * *cos, rho * -sin]))
        }
        Surface::Torus { major, minor, .. } => {
            let rho = rho(round(&p, &p))?;
            let m = rho - Series::constant(*major);
            let miss = m * m + z * z - Series::constant(minor * minor);
            (unsquared(miss.size(), *minor), Track([x * m, y * m, z * rho]))
        }
        Surface::Nurbs(_) => return None,
    };
    // The centre and the contact stay on one side of the axis.
    let swings = matches!(s, Surface::Cone { .. } | Surface::Torus { .. });
    if swings && round(&p, &mid).least() <= 0.0 {
        return None;
    }
    let length = normal.dot(&normal).least();
    (length > 0.0).then(|| Fit {
        rim,
        aside: normal.cross(&away).size() / length.sqrt(),
        along: 0.0,
    })
}

/// The path of a contact on one patch of a NURBS face.
struct Patch {
    degree: (usize, usize),
    /// Coefficients of the powers of the parameters around the middle of the
    /// path, the first parameter fastest: a vector and a weight.
    terms: SmallVec<[(Vec3, f64); 16]>,
    /// The products of the powers along the path, in the same order.
    powers: SmallVec<[Series; 16]>,
}

/// Turns Bernstein coefficients, `stride` apart, into coefficients of powers
/// around `x`.
fn around(b: &mut [[f64; 4]], start: usize, stride: usize, degree: usize, x: f64) {
    let mut d: SmallVec<[[f64; 4]; 8]> = (0..=degree).map(|i| b[start + i * stride]).collect();
    let mut times = 1.0;
    for k in 0..=degree {
        let mut e = d.clone();
        for n in (1..e.len()).rev() {
            for i in 0..n {
                e[i] = std::array::from_fn(|c| e[i][c] + (e[i + 1][c] - e[i][c]) * x);
            }
        }
        b[start + k * stride] = e[0].map(|c| c * times);
        times *= (degree - k) as f64 / (k + 1) as f64;
        for i in 1..d.len() {
            d[i - 1] = std::array::from_fn(|c| d[i][c] - d[i - 1][c]);
        }
        d.pop();
    }
}

impl Patch {
    /// The cubic through the parameters of the two ends, given with the speeds
    /// of the contact. `None` when it leaves the patch in between.
    fn new(s: &NurbsSurface, ends: [(Vec2, Vec3); 2], h: f64) -> Option<Patch> {
        let period = periods(s);
        let ends = {
            let [a, b] = ends;
            let near =
                |x: f64, y: f64, p: f64| if p > 0.0 { y - p * ((y - x) / p).round() } else { y };
            let to = Vec2::new(near(a.0.x, b.0.x, period.x), near(a.0.y, b.0.y, period.y));
            [a, (to, b.1)]
        };
        let rates = ends.map(|(uv, d)| {
            let (_, su, sv) = s.d1(uv.x, uv.y);
            let (a, b, c) = (su.norm2(), su.dot(sv), sv.norm2());
            let (x, y) = (d.dot(su), d.dot(sv));
            Vec2::new(c * x - b * y, a * y - b * x) / (a * c - b * b)
        });
        let ((u0, u1), (v0, v1)) = s.domain();
        let (ku, kv) = s.knots();
        let mut places = [0; 2];
        let mut parts = [(0.0, 0.0); 2];
        let mut paths = [Series::constant(0.0); 2];
        let mut middle = [0.0; 2];
        let mut spans = [0; 2];
        let axes = [(ku, u0, u1, period.x), (kv, v0, v1, period.y)];
        for (k, (knots, lo, hi, period)) in axes.into_iter().enumerate() {
            let get = |v: Vec2| if k == 0 { v.x } else { v.y };
            let (a, b) = (get(ends[0].0), get(ends[1].0));
            // The whole path moves by a period when it lies beyond a closed end.
            let mid = 0.5 * (a + b);
            let shift = if period > 0.0 { period * ((mid - lo) / period).floor() } else { 0.0 };
            let (a, b, mid) = (a - shift, b - shift, (mid - shift).clamp(lo, hi));
            let mut start = lo;
            let mut end = hi;
            for w in knots.windows(2).filter(|w| w[0] < w[1] && w[0] >= lo && w[1] <= hi) {
                if w[0] <= mid {
                    (start, end) = (w[0], w[1]);
                    places[k] = spans[k];
                }
                spans[k] += 1;
            }
            let size = 1.0 / (end - start);
            let (a, b) = ((a - start) * size, (b - start) * size);
            let d = rates.map(|d| get(d) * size);
            // The control points of the cubic hold it.
            let slack = 1e-8 * (hi - lo) * size;
            let hull = [a, a + d[0] * h / 3.0, b - d[1] * h / 3.0, b];
            if !hull.iter().all(|x| (-slack..=1.0 + slack).contains(x)) {
                return None;
            }
            parts[k] = (start, end);
            middle[k] = 0.5 * (a + b);
            paths[k] = Series::cubic([a - middle[k], b - middle[k]], d, h);
        }
        let BezierPatch { degree, points, .. } =
            s.patches().nth(places[0] + places[1] * spans[0])?;
        let (n, m) = (degree.0 + 1, degree.1 + 1);
        let mut net: SmallVec<[[f64; 4]; 16]> = points.iter().copied().collect();
        (0..m).for_each(|j| around(&mut net, j * n, 1, degree.0, middle[0]));
        (0..n).for_each(|i| around(&mut net, i, n, degree.1, middle[1]));
        let terms = net.iter().map(|p| (Vec3::new(p[0], p[1], p[2]), p[3])).collect();
        let mut powers: SmallVec<[Series; 16]> = SmallVec::with_capacity(n * m);
        for j in 0..m {
            for i in 0..n {
                powers.push(match (i, j) {
                    (0, 0) => Series::constant(1.0),
                    (0, _) => powers[(j - 1) * n] * paths[1],
                    _ => powers[j * n + i - 1] * paths[0],
                });
            }
        }
        Some(Patch { degree, terms, powers })
    }

    /// A derivative of the patch along the path, times its weight and measured
    /// from `o`, and the same derivative of the weight.
    fn at(&self, (du, dv): (usize, usize), o: Vec3) -> (Track, Series) {
        let n = self.degree.0 + 1;
        let times = |i: usize, d: usize| (0..d).map(|k| (i - k) as f64).product::<f64>();
        let mut sum = [Series::constant(0.0); 4];
        for j in dv..=self.degree.1 {
            for i in du..n {
                let (p, w) = self.terms[i + j * n];
                let k = times(i, du) * times(j, dv);
                let p = (p - o * w) * k;
                let power = &self.powers[i - du + (j - dv) * n];
                for (s, c) in sum.iter_mut().zip([p.x, p.y, p.z, w * k]) {
                    *s = *s + *power * c;
                }
            }
        }
        let [x, y, z, w] = sum;
        (Track([x, y, z]), w)
    }

    /// Compares the contact with the patch. `None` when it is not everywhere the
    /// closest point to the centre in its surroundings.
    fn beside(&self, centre: &Track, to_rim: &Track, o: Vec3, r: f64) -> Option<Fit> {
        // From the centre to the patch, times the weight.
        let part = |du: usize, dv: usize| {
            let (p, w) = self.at((du, dv), o);
            (p - *centre * w, w)
        };
        let (q, qu, qv) = (part(0, 0), part(1, 0), part(0, 1));
        let w = q.1.least();
        if w <= 0.0 {
            return None;
        }
        // Half the square of the distance has a minimum where its second
        // derivatives are positive in every direction.
        let pair = |a: &(Track, Series), b: &(Track, Series)| a.0.dot(&b.0) - a.1 * b.1 * (r * r);
        let a = pair(&qu, &qu) + pair(&q, &part(2, 0));
        let b = pair(&qu, &qv) + pair(&q, &part(1, 1));
        let c = pair(&qv, &qv) + pair(&q, &part(0, 2));
        if a.least() <= 0.0 || (a * c - b * b).least() <= 0.0 {
            return None;
        }
        let normal = qu.0.cross(&qv.0) * q.1 - q.0.cross(&qv.0) * qu.1 - qu.0.cross(&q.0) * qv.1;
        let length = normal.dot(&normal).least();
        (length > 0.0).then(|| Fit {
            rim: (*to_rim * q.1 - q.0).size() / w,
            aside: normal.cross(&q.0).size() / (length.sqrt() * w),
            along: unsquared(pair(&q, &q).size() / (w * w), r),
        })
    }
}

/// How long each parameter is until it comes back, or zero.
pub(super) fn periods(s: &NurbsSurface) -> Vec2 {
    let ((u0, u1), (v0, v1)) = s.domain();
    let of = |closed: bool, size: f64| if closed { size } else { 0.0 };
    Vec2::new(of(s.closed_u(), u1 - u0), of(s.closed_v(), v1 - v0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::vec::{vec2, vec3};

    impl Series {
        /// The polynomial at `x`, without the rest.
        fn eval(&self, x: f64) -> f64 {
            let (mut a, mut b) = (0.0, 0.0);
            for c in self.c[1..].iter().rev() {
                (a, b) = (2.0 * x * a - b + c, a);
            }
            x * a - b + self.c[0]
        }

        /// Checks the series against the function it stands for.
        #[track_caller]
        fn agrees(&self, f: impl Fn(f64) -> f64) {
            for k in -50..=50 {
                let x = k as f64 / 50.0;
                let (got, want) = (self.eval(x), f(x));
                assert!((got - want).abs() <= self.rest + 1e-14 * self.size(), "{got} {want}");
                assert!(want.abs() <= self.size() * (1.0 + 1e-14));
                assert!(want >= self.least() - 1e-14 * self.size());
            }
        }
    }

    fn random_cubic(r: &mut Rng, size: f64) -> Series {
        let mut next = || size * (2.0 * r.unit() - 1.0);
        Series::cubic([next(), next()], [next(), next()], 1.7)
    }

    #[test]
    fn a_cubic_has_its_values_and_derivatives() {
        let s = Series::cubic([2.0, -1.0], [0.3, 4.0], 0.8);
        let d = s.derivative();
        assert!((s.eval(-1.0) - 2.0).abs() < 1e-15 && (s.eval(1.0) + 1.0).abs() < 1e-15);
        // The interval is 2 long and the parameter grows by 0.8 on it.
        assert!(
            (d.eval(-1.0) - 0.4 * 0.3).abs() < 1e-15 && (d.eval(1.0) - 0.4 * 4.0).abs() < 1e-15
        );
        for x in [-0.8, -0.1, 0.6] {
            let slope = (s.eval(x + 1e-4) - s.eval(x - 1e-4)) / 2e-4;
            assert!((d.eval(x) - slope).abs() < 1e-7);
        }
    }

    #[test]
    fn products_and_roots_stay_within_their_bounds() {
        let mut r = Rng::new(3);
        for _ in 0..200 {
            let [a, b, c] = [1.0, 0.1, 2.0].map(|s| random_cubic(&mut r, s));
            // Degree 12, more than a series holds.
            let p = (a * b + c) * c * a;
            p.agrees(|x| (a.eval(x) * b.eval(x) + c.eval(x)) * c.eval(x) * a.eval(x));
            let k = a * 0.2 + Series::constant(1.0);
            if let Some(z) = k.inverse_root() {
                z.agrees(|x| 1.0 / k.eval(x).sqrt());
            }
        }
        assert!(Series::constant(-1.0).inverse_root().is_none());
        // Zero inside of the interval.
        assert!(Series::cubic([-0.1, 1.0], [0.55; 2], 2.0).inverse_root().is_none());
    }

    #[test]
    fn a_square_of_a_bump_is_bounded_without_loss() {
        // The error of a cubic looks like this, so its bound has to be sharp.
        let s = Series::cubic([1.0, 1.0], [-2.0, 2.0], 2.0);
        let bump = Series::constant(1.0) - s;
        assert!(((bump * bump).size() - 1.0).abs() < 1e-14);
    }

    #[test]
    fn a_path_on_a_patch_is_the_path_on_the_surface() {
        let round = NurbsSurface::torus_patch(&Frame::WORLD, 5.0, 2.0, (0.0, 6.0), (0.0, 6.0));
        let round = round.unwrap();
        let ((u0, u1), (v0, v1)) = round.domain();
        let mut r = Rng::new(8);
        let mut tried = 0;
        for _ in 0..200 {
            let (u, v) = (u0 + (u1 - u0) * r.unit(), v0 + (v1 - v0) * r.unit());
            let a = vec2(u, v);
            let b = vec2((u + 0.4 * r.unit()).min(u1), (v + 0.3 * r.unit()).min(v1));
            let speed = |p: Vec2| {
                let (_, du, dv) = round.d1(p.x, p.y);
                du * (b.x - a.x) + dv * (b.y - a.y)
            };
            // At this speed the path is straight in the parameters.
            let Some(path) = Patch::new(&round, [(a, speed(a)), (b, speed(b))], 1.0) else {
                continue;
            };
            tried += 1;
            let o = vec3(1.0, 2.0, 3.0);
            let (p, w) = path.at((0, 0), o);
            for k in 0..=10 {
                let x = k as f64 / 10.0;
                let at = a + (b - a) * x;
                let x = 2.0 * x - 1.0;
                let q = vec3(p.0[0].eval(x), p.0[1].eval(x), p.0[2].eval(x)) / w.eval(x) + o;
                let room = 1e-12 + p.0.iter().map(|s| s.rest).sum::<f64>() + 9.0 * w.rest;
                assert!(q.dist(round.eval(at.x, at.y)) <= room, "{:e}", room);
                assert!(room < 1e-3);
            }
        }
        assert!(tried > 50, "{tried}");
    }
}
