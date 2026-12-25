//! Where a curve of constant parameter on one surface meets the other surface.
//!
//! These points are the knots that link cells, so none may be missed. The
//! search works on boxes of parameters. In the middle of a box the distance is
//! close to a linear function, and the bounds on the second derivatives say how
//! close. That either proves that the box holds no solution, or gives a
//! smaller box that holds all of them, or else the box is halved. Boxes shrink
//! faster and faster, as in Newton's method, but no solution can get lost.
//!
//! The direction along the normal comes first. There the surface only bends
//! away, which is little, while in other directions the bound also has to hold
//! for parameters that run unevenly.
//!
//! In exact models a curve often runs along the other surface, as the seam of a
//! sphere does in a plane through its poles. Apart from the small shift they
//! coincide, and bounds on single derivatives only settle that in tiny boxes.
//! Then the search works with a polynomial that is zero where the curve meets
//! the surface. Its degree is known, so that many samples give all of it, and
//! nothing between them can go unnoticed.

use super::other::Smooth;
use super::side::{Side, Thread};
use crate::math::{Vec3, powi, sin_cos};
use smallvec::SmallVec;
use std::f64::consts::PI;

/// A solution: the position on the curve, and on the patch it meets.
#[derive(Clone, Copy, Debug)]
pub struct Root {
    pub t: f64,
    pub x: [f64; 2],
    /// How far off `t` and `x` may be. This is a lot where the curve nearly
    /// runs along the surface, and next to a pole. The point lies on both all
    /// the same.
    pub slack: [f64; 3],
    /// Rounding error hides whether there is a solution within `slack`.
    pub vague: bool,
}

impl Root {
    fn vague(m: [f64; 3], h: [f64; 3]) -> Self {
        Root { t: m[0], x: [m[1], m[2]], slack: h, vague: true }
    }
    /// Whether both are the same solution, found from different boxes.
    pub fn same(&self, o: &Root) -> bool {
        let near = |x: f64, y: f64, k: usize| (x - y).abs() <= 1e-11 + self.slack[k] + o.slack[k];
        !self.vague
            && !o.vague
            && near(self.t, o.t, 0)
            && near(self.x[0], o.x[0], 1)
            && near(self.x[1], o.x[1], 2)
    }
}

pub type Roots = SmallVec<[Root; 4]>;

/// The search gave up: the curve runs along the surface.
#[derive(Debug)]
pub struct Lost;

/// Boxes looked at before giving up.
const LIMIT: u32 = 20_000;
/// Halves of boxes overlap by this much, so that a solution on the cut is not
/// lost to rounding.
const LAP: f64 = 1e-13;
/// Room around the ranges asked for, so that two that touch both find a
/// solution at their common end.
const AROUND: f64 = 1e-8;
/// Boxes looked at before starting again with polynomials, and how many boxes
/// one of these counts for.
const PATIENCE: u32 = 40;
const DEAR: u32 = 20;
/// How much of its slope at a solution a curve may lose within the rounding
/// error of the place. Less than all of it is needed for a crossing there, and
/// the rest is room for the slope being taken in the middle of the box.
const SURE: f64 = 0.5;
/// Samples of the closest points of a patch along a curve.
const FEET: usize = 8;
/// A polynomial through values at `n` Chebyshev points is at most
/// `1 + 2 ln(n) / pi` times as large as these. This is enough for 500 points.
const BETWEEN: f64 = 5.0;

/// All solutions of `curve(t) + shift = b(x)` in one patch of `b` with `t` and
/// `x` in the ranges `ask`, and maybe some just outside them.
pub fn on_patch(
    c: &Thread,
    b: &Side,
    patch: u32,
    shift: Vec3,
    noise: f64,
    ask: [(f64, f64); 3],
) -> Result<Roots, Lost> {
    let mut out = Roots::new();
    if c.length <= noise {
        return Ok(out);
    }
    let mut stack: SmallVec<[([f64; 3], [f64; 3]); 16]> = SmallVec::new();
    let all = (
        ask.map(|(lo, hi)| 0.5 * (lo + hi)),
        ask.map(|(lo, hi)| (0.5 * (hi - lo) + AROUND).min(0.5)),
    );
    stack.push(all);
    let mut count = 0;
    // Whether the curve seems to run along the surface.
    let mut beside = false;
    'boxes: while let Some((mut m, mut h)) = stack.pop() {
        let mut fresh = true;
        loop {
            count += 1;
            if count > LIMIT {
                return Err(Lost);
            }
            if count > PATIENCE && !beside {
                // Large boxes serve a polynomial best, because rounding hides
                // less in them.
                beside = true;
                out.clear();
                stack.clear();
                stack.push(all);
                continue 'boxes;
            }
            let (pc, dc) = c.d1(m[0]);
            let (pb, d0, d1) = b.d1(patch, m[1], m[2]);
            let g = pc - pb + shift;
            let (dc, d0, d1) = (dc * h[0], d0 * h[1], d1 * h[2]);
            let n = d0.cross(d1).try_unit().unwrap_or(Vec3::ZERO);
            let (all, up) = b.bend(patch, [m[1], m[2]], [h[1], h[2]], n);
            // How far the curve and the patch bend within the box.
            let parts = |c: f64, b: [f64; 3]| {
                [
                    0.5 * c * h[0] * h[0],
                    (0.5 * b[0] * h[1] + b[1] * h[2]) * h[1],
                    0.5 * b[2] * h[2] * h[2],
                ]
            };
            let (bent, bent_n) = (parts(c.bend, all), parts(c.bend_along(n), up));
            let e = bent[0] + bent[1] + bent[2] + noise;
            let curved = bent_n[0] + bent_n[1] + bent_n[2];
            let e_n = curved + noise;
            let far = g.norm();
            if far > e {
                let d = g / far;
                if far > d.dot(dc).abs() + d.dot(d0).abs() + d.dot(d1).abs() + e {
                    continue 'boxes;
                }
            }
            let (slope, gap) = (n.dot(dc), n.dot(g));
            if gap.abs() > slope.abs() + e_n && n != Vec3::ZERO {
                continue 'boxes;
            }
            if beside && fresh && e_n > 0.5 * slope.abs() {
                if let Some(found) = along(c, b, patch, shift, noise, m, h) {
                    out.extend(found);
                    continue 'boxes;
                }
                count += DEAR;
            }
            fresh = false;
            let (mut m2, mut h2) = (m, h);
            let mut kept = 1.0;
            // Limits one side of the box. The result is the middle and half of
            // what is left, as parts of the side.
            let mut limit = |k: usize, mid: f64, r: f64| {
                let (lo, hi) = ((mid - r).max(-1.0 - LAP), (mid + r).min(1.0 + LAP));
                if lo > hi {
                    return None;
                }
                let (mid, part) = (0.5 * (lo + hi), (0.5 * (hi - lo)).min(1.0));
                kept *= part;
                if part < 1.0 {
                    m2[k] = m[k] + mid * h[k];
                    h2[k] = part * h[k];
                }
                Some((mid, part))
            };
            let first = e_n / slope.abs();
            let Some((t, dt)) = limit(0, -gap / slope, first) else { continue 'boxes };
            // How far the bend alone moves the solution, as a part of the sides.
            let mut single = curved / slope.abs();
            let pure = single;
            let p = g + dc * t;
            for (k, own, other) in [(1, d0, d1), (2, d1, d0)] {
                // Along this vector only `own` counts.
                let along = other.cross(n);
                let along = along / along.dot(own);
                let (step, l) = (along.dot(dc).abs(), along.norm());
                if limit(k, along.dot(p), step * dt + l * e).is_none() {
                    continue 'boxes;
                }
                single = single.max(step * pure + l * (e - noise));
            }
            // The box holds one solution at most, and Newton's method finds it.
            // Rounding hides where exactly it is, but not that it is there,
            // unless the slope can come to nought within that error.
            if single <= 0.2
                && let Some((r, slack)) = polish(c, b, patch, shift, noise, m2)
                && 2.0 * pure * slack[0] <= SURE * h[0]
            {
                // The true solution may lie just outside the box.
                if (0..3).all(|k| (r[k] - m[k]).abs() <= h[k] + LAP + slack[k]) {
                    out.push(Root { t: r[0], x: [r[1], r[2]], slack, vague: false });
                }
                continue 'boxes;
            }
            // The rest is linear but for rounding error, so smaller boxes would
            // not tell more.
            if (curved <= noise && first >= 1.0) || h2.iter().all(|&x| x < 1e-14) {
                out.push(Root::vague(m2, h2));
                continue 'boxes;
            }
            (m, h) = (m2, h2);
            if kept > 0.3 {
                // Halve the side that bends most in the direction that is
                // still open.
                let bent = if first > 0.2 { bent_n } else { bent };
                let turn = if first > 0.2 { up[1] } else { all[1] } * h[1] * h[2];
                let score = [
                    bent[0] + 0.05 * dc.norm(),
                    bent[1] + 0.05 * d0.norm(),
                    bent[2] + turn + 0.05 * d1.norm(),
                ];
                let k = (0..3).fold(0, |a, k| if score[k] > score[a] { k } else { a });
                h[k] *= 0.5;
                let mut other = m;
                other[k] += h[k];
                m[k] -= h[k];
                stack.push((other, h));
                fresh = true;
            }
        }
    }
    settle(&mut out);
    Ok(out)
}

/// Newton's method from a guess close to a solution. The result comes with how
/// far off rounding may leave it, which only the slope at the solution tells.
fn polish(
    c: &Thread,
    b: &Side,
    patch: u32,
    shift: Vec3,
    noise: f64,
    mut m: [f64; 3],
) -> Option<([f64; 3], [f64; 3])> {
    let mut last = f64::INFINITY;
    for _ in 0..12 {
        let (pc, dc) = c.d1(m[0]);
        let (pb, d0, d1) = b.d1(patch, m[1], m[2]);
        let g = pc - pb + shift;
        let n = d0.cross(d1);
        let inv = 1.0 / dc.dot(n);
        let rows = [-n, d1.cross(dc), dc.cross(d0)];
        let step = rows.map(|r| g.dot(r) * inv);
        let size = step.iter().fold(0.0f64, |a, s| a.max(s.abs()));
        if !(size < 0.5) {
            return None;
        }
        for k in 0..3 {
            m[k] += step[k];
        }
        // Steps stop shrinking when only rounding error is left.
        if size <= 1e-15 || (size >= 0.25 * last && (size <= 1e-11 || g.norm() <= noise)) {
            return Some((m, rows.map(|r| noise * r.norm() * inv.abs())));
        }
        last = size;
    }
    None
}

/// All solutions of `b.near(curve(t) + shift) = 0`.
pub fn on_smooth(c: &Thread, b: &Smooth, shift: Vec3, noise: f64) -> Result<Roots, Lost> {
    let mut out = Roots::new();
    if c.length <= noise {
        return Ok(out);
    }
    let mut stack: SmallVec<[(f64, f64); 16]> = SmallVec::new();
    stack.push((0.5, 0.5));
    let mut count = 0;
    let mut beside = false;
    'boxes: while let Some((mut m, mut h)) = stack.pop() {
        loop {
            count += 1;
            if count > LIMIT {
                return Err(Lost);
            }
            if count > PATIENCE && !beside {
                beside = true;
                out.clear();
                stack.clear();
                stack.push((0.5, 0.5));
                continue 'boxes;
            }
            let (p, d) = c.d1(m);
            let d = d * h;
            let off = 0.5 * c.bend * h * h;
            let near = b.around(p + shift, d.norm() + off);
            if near.dist.abs() > near.reach + noise {
                continue 'boxes;
            }
            let across = b.across(near.n, d) + off;
            let own = 0.5 * c.bend_along(near.n) * h * h;
            let curved = own + 0.5 * near.bend * across * across;
            let e = curved + noise;
            let slope = near.n.dot(d);
            if near.dist.abs() > slope.abs() + e {
                continue 'boxes;
            }
            let (mid, r) = (-near.dist / slope, e / slope.abs());
            let single = curved / slope.abs();
            // The same tests as for a patch.
            if single <= 0.2
                && let Some((t, slack)) = polish_smooth(c, b, shift, noise, m + mid * h)
                && 2.0 * single * slack <= SURE * h
            {
                if (t - m).abs() <= h + LAP + slack {
                    out.push(Root { t, x: [0.0; 2], slack: [slack, 0.0, 0.0], vague: false });
                }
                continue 'boxes;
            }
            if e.is_finite() && r < 0.45 {
                let (lo, hi) = ((mid - r).max(-1.0 - LAP), (mid + r).min(1.0 + LAP));
                if lo > hi {
                    continue 'boxes;
                }
                (m, h) = (m + 0.5 * (lo + hi) * h, 0.5 * (hi - lo) * h);
                if curved <= noise || h < 1e-14 {
                    out.push(Root::vague([m, 0.0, 0.0], [h, 0.0, 0.0]));
                    continue 'boxes;
                }
                continue;
            }
            if beside {
                if let Some(found) = along_smooth(c, b, shift, noise, m, h) {
                    out.extend(found);
                    continue 'boxes;
                }
                count += DEAR;
            }
            if curved <= noise || h < 1e-14 {
                out.push(Root::vague([m, 0.0, 0.0], [h, 0.0, 0.0]));
                continue 'boxes;
            }
            h *= 0.5;
            stack.push((m + h, h));
            m -= h;
        }
    }
    settle(&mut out);
    Ok(out)
}

fn polish_smooth(
    c: &Thread,
    b: &Smooth,
    shift: Vec3,
    noise: f64,
    mut t: f64,
) -> Option<(f64, f64)> {
    let mut last = f64::INFINITY;
    for _ in 0..12 {
        let (p, d) = c.d1(t);
        let (f, n) = b.s.near(p + shift);
        let step = -f / n.dot(d);
        let size = step.abs();
        if !(size < 0.5) {
            return None;
        }
        t += step;
        if size <= 1e-15 || (size >= 0.25 * last && (size <= 1e-11 || f.abs() <= noise)) {
            return Some((t, noise / n.dot(d).abs()));
        }
        last = size;
    }
    None
}

/// The solutions in a range in which the curve runs along the surface. `None`
/// when rounding error hides them.
///
/// The equation of the surface times a power of the weight is a polynomial.
fn along_smooth(c: &Thread, b: &Smooth, shift: Vec3, noise: f64, m: f64, h: f64) -> Option<Roots> {
    let times = b.degree();
    let mut steep = 0.0f64;
    let f = |t: f64| {
        let t = m + t * h;
        let weight = powi(c.weight(t), times as u32);
        let (value, slope) = b.polynomial(c.d1(t).0 + shift);
        steep = steep.max(slope * weight);
        value * weight
    };
    let series = Series::new(c.degree() * times, f);
    let mut out = Roots::new();
    for (t, slack) in series.roots(2.0 * BETWEEN * noise * steep)? {
        // The equation can have another sheet, as on the far side of the tip of a
        // cone.
        let (t, slack) = (m + t * h, slack * h);
        if b.s.near(c.d1(t).0 + shift).0.abs() <= 1e3 * noise {
            let (t, slack) = polish_smooth(c, b, shift, noise, t)
                .filter(|(r, _)| (r - t).abs() <= 2.0 * slack + LAP)
                .unwrap_or((t, slack));
            out.push(Root { t, x: [0.0; 2], slack: [slack, 0.0, 0.0], vague: false });
        }
    }
    Some(out)
}

/// The solutions in a box in which the curve runs along the patch. `None` when
/// that cannot be told.
///
/// Let `Y(t)` and `n(t)` be polynomials through some closest points of the patch
/// `B` and the normals there. They need not be exact in between. Then the
/// weights times `n(t) (C(t) + shift - B(Y(t)))` is a polynomial `G` of known
/// degree. At a solution `C(t) + shift = B(y)`, so the way in the brackets, call
/// it `R`, is a chord of the patch from `Y(t)` to `y`. A chord leaves the
/// tangent plane by half the bend times its length squared, and `n` is
/// perpendicular to that plane but for a small error. So `G` is below a bound
/// there that is far smaller than the shift.
fn along(
    c: &Thread,
    b: &Side,
    patch: u32,
    shift: Vec3,
    noise: f64,
    m: [f64; 3],
    h: [f64; 3],
) -> Option<Roots> {
    // The patch must not come back to the same place within the box. This also
    // bounds the steps that go with a chord.
    let (_, d0, d1) = b.d1(patch, m[1], m[2]);
    let (d0, d1) = (d0 * h[1], d1 * h[2]);
    let cross = d0.cross(d1);
    let area = cross.norm();
    let dual = [d1.norm() / area, d0.norm() / area];
    let (all, _) = b.bend(patch, [m[1], m[2]], [h[1], h[2]], cross / area);
    let scale = [h[1] * h[1], h[1] * h[2], h[2] * h[2]];
    let all = [0, 1, 2].map(|k| all[k] * scale[k]);
    let loose = dual[0] * (all[0] + all[1]) + dual[1] * (all[1] + all[2]);
    if !(loose < 0.5) {
        return None;
    }
    let place = |t: f64| m[0] + t * h[0];
    let mut feet = [[0.0; 5]; FEET];
    let mut foot = [m[1], m[2]];
    for (j, f) in feet.iter_mut().enumerate() {
        foot_on(b, patch, c.d1(place(node(j, FEET))).0 + shift, &mut foot)?;
        let (_, d0, d1) = b.d1(patch, foot[0], foot[1]);
        let n = d0.cross(d1).try_unit()?;
        *f = [foot[0], foot[1], n.x, n.y, n.z];
    }
    let fits: [Series; 5] = std::array::from_fn(|k| Series::through(FEET, |j| feet[j][k]));
    let at = |t: f64| {
        let [u, v, x, y, z] = std::array::from_fn(|k| fits[k].d1(t).0);
        ([u, v], Vec3::new(x, y, z))
    };
    // The longest chord, and how far off the normal is.
    let (mut chord, mut slant) = (0.0f64, 0.0f64);
    let (mut light, mut heavy) = (f64::INFINITY, 0.0f64);
    let f = |t: f64| {
        let ([u, v], n) = at(t);
        let (p, d0, d1) = b.d1(patch, u, v);
        let r = c.d1(place(t)).0 + shift - p;
        chord = chord.max(r.norm());
        slant = slant.max(n.dot(d0).abs() * h[1] * dual[0] + n.dot(d1).abs() * h[2] * dual[1]);
        let w = c.weight(place(t)) * b.weight(patch, u, v);
        (light, heavy) = (light.min(w), heavy.max(w));
        n.dot(r) * w
    };
    let [p, q] = b.degree(patch);
    let series = Series::new(c.degree() + (p + q + 1) * (FEET - 1), f);
    // Between the samples the weight goes no farther from the middle of these
    // than `BETWEEN` times half their difference. That keeps it above half of
    // the least and below twice the largest.
    if heavy > 1.25 * light {
        return None;
    }
    // The chord times the weight is a polynomial, too.
    let chord = 2.5 * BETWEEN * (chord + noise);
    let step = dual.map(|d| d * chord);
    let bent = 0.5 * (all[0] * step[0] * step[0] + all[2] * step[1] * step[1])
        + all[1] * step[0] * step[1];
    let model = BETWEEN * slant * chord + bent;
    let blur = 2.0 * heavy * (model + 2.0 * BETWEEN * noise);
    // What `G` leaves out swings no faster than `G` itself. Its slope is then
    // at most its size times the square of the degree (Markov's inequality).
    let swing = powi(series.0.len() as f64, 2) * heavy * model / blur;
    let mut out = Roots::new();
    for (t, slack) in series.roots(blur)? {
        // Where `G` rises faster than that, one zero of `G` stands for one
        // solution.
        if slack * swing > 0.5 {
            return None;
        }
        let mut x = at(t).0;
        let (p, d) = c.d1(place(t));
        foot_on(b, patch, p + shift, &mut x)?;
        // The closest point moves along with the one on the curve.
        let step = 2.0 * d.norm() * h[0] * slack;
        let slack = [slack * h[0], 1e-9 + dual[0] * step * h[1], 1e-9 + dual[1] * step * h[2]];
        // `G` has a zero near the solution. Newton's method goes the rest of
        // the way, unless rounding hides that.
        let guess = [place(t), x[0], x[1]];
        let exact = polish(c, b, patch, shift, noise, guess)
            .filter(|(r, _)| (0..3).all(|k| (r[k] - guess[k]).abs() <= 2.0 * slack[k] + LAP));
        let (r, slack, room) = match exact {
            Some((r, slack)) => (r, slack, [LAP; 2]),
            None => (guess, slack, [slack[1], slack[2]]),
        };
        if (0..2).all(|k| (r[k + 1] - m[k + 1]).abs() <= h[k + 1] + room[k]) {
            out.push(Root { t: r[0], x: [r[1], r[2]], slack, vague: false });
        }
    }
    Some(out)
}

/// The signed distance of `p` from a patch, measured at its closest point near
/// the position `x`, which moves there. The patch goes on a little outside its
/// sides.
fn foot_on(b: &Side, patch: u32, p: Vec3, x: &mut [f64; 2]) -> Option<f64> {
    for _ in 0..12 {
        let (q, d0, d1) = b.d1(patch, x[0], x[1]);
        let r = p - q;
        let (e, f, g) = (d0.norm2(), d0.dot(d1), d1.norm2());
        let det = e * g - f * f;
        if !(det > 1e-12 * e * g) {
            return None;
        }
        let (u, v) = (r.dot(d0), r.dot(d1));
        let step = [(g * u - f * v) / det, (e * v - f * u) / det];
        for k in 0..2 {
            x[k] += step[k];
            if !(-0.2..=1.2).contains(&x[k]) {
                return None;
            }
        }
        if step[0].abs().max(step[1].abs()) <= 1e-9 {
            // The rest of the step moves within the surface.
            return Some(r.dot(d0.cross(d1).unit()));
        }
    }
    None
}

/// Chebyshev point `j` out of `n`.
fn node(j: usize, n: usize) -> f64 {
    sin_cos(PI * (j as f64 + 0.5) / n as f64).1
}

/// A polynomial on the range from -1 to 1 as a sum of Chebyshev polynomials.
struct Series(SmallVec<[f64; 32]>);

impl Series {
    /// All of a polynomial of the given degree.
    fn new(degree: usize, mut f: impl FnMut(f64) -> f64) -> Self {
        Series::through(degree + 1, |j| f(node(j, degree + 1)))
    }

    /// The polynomial through values at `n` Chebyshev points.
    fn through(n: usize, mut f: impl FnMut(usize) -> f64) -> Self {
        let mut c: SmallVec<[f64; 32]> = SmallVec::from_elem(0.0, n);
        for j in 0..n {
            let (x, y) = (node(j, n), f(j) * 2.0 / n as f64);
            let (mut a, mut b) = (1.0, x);
            for c in &mut c {
                *c += y * a;
                (a, b) = (b, 2.0 * x * b - a);
            }
        }
        c[0] *= 0.5;
        Series(c)
    }

    /// Value and derivative.
    fn d1(&self, x: f64) -> (f64, f64) {
        let (mut f, mut d) = (self.0[0], 0.0);
        // Polynomials of the first and second kind.
        let (mut t, mut t1) = (1.0, x);
        let (mut u, mut u1) = (1.0, 2.0 * x);
        for (k, c) in self.0.iter().enumerate().skip(1) {
            f += c * t1;
            d += c * k as f64 * u;
            (t, t1) = (t1, 2.0 * x * t1 - t);
            (u, u1) = (u1, 2.0 * x * u1 - u);
        }
        (f, d)
    }

    /// All zeros of any function within `blur` of this one, each with how far
    /// off it may be. `None` when they cannot be told apart.
    fn roots(mut self, blur: f64) -> Option<SmallVec<[(f64, f64); 4]>> {
        let mut out: SmallVec<[(f64, f64); 4]> = SmallVec::new();
        // The last terms are often nothing but rounding error.
        let mut blur = blur;
        while self.0.len() > 1 && self.0[self.0.len() - 1].abs() <= 0.1 * blur {
            blur += self.0.pop().unwrap_or(0.0).abs();
        }
        let rest: f64 = self.0[1..].iter().map(|c| c.abs()).sum();
        if self.0[0].abs() > rest + blur {
            return Some(out);
        }
        // Largest second derivative.
        let bend: f64 = (self.0.iter().enumerate())
            .map(|(k, c)| (k * k) as f64 * ((k * k) as f64 - 1.0).max(0.0) / 3.0 * c.abs())
            .sum();
        // Places where the polynomial comes close to zero without a change of
        // sign on this side of a cut.
        let mut doubt: SmallVec<[f64; 4]> = SmallVec::new();
        let mut stack: SmallVec<[(f64, f64); 16]> = SmallVec::new();
        stack.push((-1.0, 1.0));
        while let Some((lo, hi)) = stack.pop() {
            let (m, h) = (0.5 * (lo + hi), 0.5 * (hi - lo));
            let (f, d) = self.d1(m);
            if f.abs() > d.abs() * h + 0.5 * bend * h * h + blur {
                continue;
            }
            if d.abs() <= 2.0 * bend * h {
                if h < 1e-5 {
                    return None;
                }
                stack.push((m, hi));
                stack.push((lo, m));
                continue;
            }
            // The polynomial only rises or only falls here, with at least half
            // the slope in the middle.
            let slack = 2.0 * blur / d.abs();
            let (a, b) = (self.d1(lo).0, self.d1(hi).0);
            if (a >= 0.0) == (b >= 0.0) {
                doubt.extend([(lo, a), (hi, b)].iter().filter(|x| x.1.abs() <= blur).map(|x| x.0));
                continue;
            }
            let (mut p, mut q) = (lo, hi);
            for _ in 0..52 {
                let x = 0.5 * (p + q);
                if (self.d1(x).0 >= 0.0) == (a >= 0.0) { p = x } else { q = x }
            }
            out.push((0.5 * (p + q), slack));
        }
        let known = |x: &f64| out.iter().any(|(t, slack)| (t - x).abs() <= 2.0 * slack);
        doubt.iter().all(known).then_some(out)
    }
}

/// Puts solutions in order and drops those found from both sides of a cut.
fn settle(out: &mut Roots) {
    out.sort_unstable_by(|a, b| {
        a.t.total_cmp(&b.t).then(a.x[0].total_cmp(&b.x[0])).then(a.x[1].total_cmp(&b.x[1]))
    });
    out.dedup_by(|a, b| a.same(b));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Surface;
    use crate::geom::nurbs::NurbsSurface;
    use crate::math::Frame;

    fn choose(n: usize, k: usize) -> f64 {
        (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64)
    }

    /// The product of two Bernstein polynomials.
    fn times(a: &[f64], b: &[f64]) -> Vec<f64> {
        let (n, m) = (a.len() - 1, b.len() - 1);
        let mut out = vec![0.0; n + m + 1];
        for (i, x) in a.iter().enumerate() {
            for (j, y) in b.iter().enumerate() {
                out[i + j] += x * y * choose(n, i) * choose(m, j) / choose(n + m, i + j);
            }
        }
        out
    }

    fn bezier(u: usize, v: usize, net: Vec<[f64; 4]>) -> NurbsSurface {
        let knots = |n: usize| [vec![0.0; n + 1], vec![1.0; n + 1]].concat();
        NurbsSurface::from_homogeneous(u, v, knots(u), knots(v), net).unwrap()
    }

    /// A curve that swings `waves` times around a sheet, by less than the bounds
    /// on its bend can tell, meets it that many times.
    #[test]
    fn a_curve_that_runs_along_a_patch_is_met_at_each_of_its_waves() {
        let hill = |x: f64, y: f64| [x, y, 0.3 * (x * x + y * y)];
        let floor = {
            // `x^2` has the control values 0, 0 and 1.
            let sq = |i: usize| if i == 2 { 1.0 } else { 0.0 };
            let x = |i: usize| i as f64 / 2.0;
            let net = (0..9).map(|k| (k % 3, k / 3));
            bezier(2, 2, net.map(|(i, j)| [x(i), x(j), 0.3 * (sq(i) + sq(j)), 1.0]).collect())
        };
        for waves in 1..=13 {
            // A Chebyshev polynomial on the range from 0 to 1.
            let sign = |i: usize| if (waves - i).is_multiple_of(2) { 1.0 } else { -1.0 };
            let swing: Vec<f64> = (0..=waves)
                .map(|i| 1e-9 * sign(i) * choose(2 * waves, 2 * i) / choose(waves, i))
                .collect();
            for weight in [[1.0, 1.0], [1.0, 5.0]] {
                // All of the curve times the weight, as one polynomial.
                let w = times(&vec![1.0; waves.max(2) + 1], &weight);
                let up =
                    |c: &[f64]| times(&times(c, &vec![1.0; waves.max(2) + 2 - c.len()]), &weight);
                let (x, sq, h) = (up(&[0.0, 1.0]), up(&[0.0, 0.0, 1.0]), up(&swing));
                let net = (0..2 * w.len()).map(|k| {
                    let (i, y) = (k % w.len(), (k / w.len()) as f64);
                    // Straight across, so only the middle lies on the sheet.
                    let [_, _, z] = hill(0.0, 0.5);
                    [x[i], y * w[i], 0.3 * sq[i] + h[i] + z * w[i] + (y - 0.5) * w[i], w[i]]
                });
                let ribbon = bezier(w.len() - 1, 1, net.collect());
                let side = |s| {
                    let mut side =
                        Side::new(s, Vec3::ZERO, (((0.0, 1.0), (0.0, 1.0)), 0.0), 0.0, 1e-13);
                    side.patch(0, 0);
                    side
                };
                let (a, b) = (side(&ribbon), side(&floor));
                let curve = a.thread(0, 1, 0.5);
                let whole = [(0.0, 1.0); 3];
                let found = on_patch(&curve, &b, 0, Vec3::ZERO, 1e-14, whole).unwrap();
                let places: Vec<f64> = found.iter().map(|r| curve.d1(r.t).0.x).collect();
                assert_eq!(found.len(), waves, "{weight:?}: {places:?}");
                for (k, r) in found.iter().enumerate() {
                    let want = 0.5 - 0.5 * sin_cos(PI * (k as f64 + 0.5) / waves as f64).1;
                    assert!(!r.vague && (places[k] - want).abs() < 1e-4, "{want} in {places:?}");
                    assert!((r.x[0] - want).abs() < 1e-4 && (r.x[1] - 0.5).abs() < 1e-4);
                }
            }
        }
    }

    /// A straight line goes through a sheet at a small angle. Rounding hides the
    /// place, by a thousandth of the line, but not that there is just one.
    #[test]
    fn a_crossing_is_sure_even_where_rounding_hides_its_place() {
        let flat = |slope: f64, bow: f64| {
            // The height is `slope (x - 0.37) + bow x (x - 1)`.
            let high = [-0.37 * slope, 0.13 * slope - 0.5 * bow, 0.63 * slope];
            let net = (0..6).map(|k| [(k % 3) as f64 / 2.0, (k / 3) as f64, high[k % 3], 1.0]);
            bezier(2, 1, net.collect())
        };
        let ground =
            bezier(1, 1, (0..4).map(|k| [(k % 2) as f64, (k / 2) as f64, 0.0, 1.0]).collect());
        fn side(s: &NurbsSurface) -> Side<'_> {
            let mut side = Side::new(s, Vec3::ZERO, (((0.0, 1.0), (0.0, 1.0)), 0.0), 0.0, 1e-13);
            side.patch(0, 0);
            side
        }
        let floor = side(&ground);
        let plane = Surface::Plane(Frame::from_z(Vec3::ZERO, Vec3::Z));
        let smooth = Smooth::new(&plane, Vec3::ZERO);
        let noise = 1e-12;
        for bow in [0.0, 0.05, -0.05] {
            let slope = 1e-9;
            let sheet = flat(slope, bow * slope);
            let own = side(&sheet);
            let line = own.thread(0, 1, 0.4);
            let one = on_smooth(&line, &smooth, Vec3::ZERO, noise).unwrap();
            let two = on_patch(&line, &floor, 0, Vec3::ZERO, noise, [(0.0, 1.0); 3]).unwrap();
            for found in [one, two] {
                assert!(found.len() == 1 && !found[0].vague, "bow {bow}: {found:?}");
                assert!((found[0].t - 0.37).abs() < 0.02, "bow {bow}: {found:?}");
            }
        }
    }

    /// A circle on a ball, both a little apart, meets it where that motion is
    /// along the ball.
    #[test]
    fn a_circle_moved_along_a_ball_still_meets_it() {
        let f = Frame::from_z(Vec3::ZERO, Vec3::Z);
        let ball = Surface::Sphere { f, r: 2.0 };
        let quarter = (0.1, 1.4);
        let sheet = NurbsSurface::sphere_patch(&f, 2.0, quarter, quarter).unwrap();
        let mut side = Side::new(&sheet, Vec3::ZERO, (sheet.domain(), 0.0), 0.0, 1e-13);
        side.patch(0, 0);
        for axis in 0..2 {
            for t in [0.2, 0.5, 0.9] {
                let curve = side.thread(0, axis, t);
                for s in [0.1, 0.35, 0.8] {
                    let (p, d) = curve.d1(s);
                    let way = d.unit() * 0.6 + p.cross(d).unit() * 0.8;
                    // Half the square of the step makes up for the bend.
                    let shift = way * 1e-10 - p.unit() * (0.25 * 1e-20);
                    let smooth = Smooth::new(&ball, Vec3::ZERO);
                    let one = on_smooth(&curve, &smooth, shift, 1e-15).unwrap();
                    let two = on_patch(&curve, &side, 0, shift, 1e-15, [(0.0, 1.0); 3]).unwrap();
                    for found in [one, two] {
                        assert!(found.len() == 1 && !found[0].vague, "{found:?}");
                        assert!((found[0].t - s).abs() < 1e-4, "{} for {s}", found[0].t);
                    }
                }
            }
        }
    }
}
