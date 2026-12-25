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
//! Then the distance is written as a series of Chebyshev polynomials. It is
//! smooth, so a few samples give it down to rounding error.

use super::other::Smooth;
use super::side::{Side, Thread};
use crate::math::{Vec3, sin_cos};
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
/// Boxes looked at before trying a series.
const PATIENCE: u32 = 40;
/// Terms of a series.
const TERMS: usize = 14;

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
    stack.push((
        ask.map(|(lo, hi)| 0.5 * (lo + hi)),
        ask.map(|(lo, hi)| (0.5 * (hi - lo) + AROUND).min(0.5)),
    ));
    let mut count = 0;
    let mut patience = PATIENCE;
    'boxes: while let Some((mut m, mut h)) = stack.pop() {
        loop {
            count += 1;
            if count > LIMIT {
                return Err(Lost);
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
            if count > patience && e_n > 0.5 * slope.abs() {
                // The curve runs along the surface: look at the distance from
                // the closest point of the patch.
                if let Some(found) = along(c, b, patch, shift, noise, m, h) {
                    out.extend(found);
                    continue 'boxes;
                }
                patience = count + count / 2;
            }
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
            let mut worst = first;
            let mut slack = [noise / slope.abs(); 3];
            let p = g + dc * t;
            for (k, own, other) in [(1, d0, d1), (2, d1, d0)] {
                // Along this vector only `own` counts.
                let along = other.cross(n);
                let along = along / along.dot(own);
                let (step, l) = (along.dot(dc).abs(), along.norm());
                let r = step * dt + l * e;
                if limit(k, along.dot(p), r).is_none() {
                    continue 'boxes;
                }
                worst = worst.max(r);
                slack[k] = step * slack[0] + l * noise;
            }
            // The box holds one solution at most, and Newton's method finds it.
            if worst <= 0.2
                && let Some(r) = polish(c, b, patch, shift, noise, m2)
            {
                // The true solution may lie just outside the box.
                if (0..3).all(|k| (r[k] - m[k]).abs() <= h[k] + LAP) {
                    let slack = std::array::from_fn(|k| slack[k] * h[k]);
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
            }
        }
    }
    settle(&mut out);
    Ok(out)
}

/// Newton's method from a guess close to a solution.
fn polish(
    c: &Thread,
    b: &Side,
    patch: u32,
    shift: Vec3,
    noise: f64,
    mut m: [f64; 3],
) -> Option<[f64; 3]> {
    let mut last = f64::INFINITY;
    for _ in 0..12 {
        let (pc, dc) = c.d1(m[0]);
        let (pb, d0, d1) = b.d1(patch, m[1], m[2]);
        let g = pc - pb + shift;
        let n = d0.cross(d1);
        let inv = 1.0 / dc.dot(n);
        let step = [-g.dot(n) * inv, g.dot(d1.cross(dc)) * inv, g.dot(dc.cross(d0)) * inv];
        let size = step.iter().fold(0.0f64, |a, s| a.max(s.abs()));
        if !(size < 0.5) {
            return None;
        }
        for k in 0..3 {
            m[k] += step[k];
        }
        // Steps stop shrinking when only rounding error is left.
        if size <= 1e-15 || (size >= 0.25 * last && (size <= 1e-11 || g.norm() <= noise)) {
            return Some(m);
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
    let mut patience = PATIENCE;
    'boxes: while let Some((mut m, mut h)) = stack.pop() {
        loop {
            count += 1;
            if count > LIMIT {
                return Err(Lost);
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
            if e.is_finite() && r < 0.45 {
                let (lo, hi) = ((mid - r).max(-1.0 - LAP), (mid + r).min(1.0 + LAP));
                if lo > hi {
                    continue 'boxes;
                }
                let (m2, h2) = (m + 0.5 * (lo + hi) * h, 0.5 * (hi - lo) * h);
                if r <= 0.2
                    && let Some(t) = polish_smooth(c, b, shift, noise, m2)
                {
                    if (t - m).abs() <= h + LAP {
                        out.push(Root {
                            t,
                            x: [0.0; 2],
                            slack: [noise / slope.abs() * h, 0.0, 0.0],
                            vague: false,
                        });
                    }
                    continue 'boxes;
                }
                (m, h) = (m2, h2);
                if curved <= noise || h < 1e-14 {
                    out.push(Root::vague([m, 0.0, 0.0], [h, 0.0, 0.0]));
                    continue 'boxes;
                }
                continue;
            }
            if count > patience && near.bend.is_finite() {
                let gap = |t: f64| Some(b.s.near(c.d1(m + t * h).0 + shift).0);
                if let Some(found) = Series::new(gap, noise).and_then(|s| s.roots(noise)) {
                    let root = |(t, slack)| Root {
                        t: m + t * h,
                        x: [0.0; 2],
                        slack: [slack * h, 0.0, 0.0],
                        vague: false,
                    };
                    out.extend(found.into_iter().map(root));
                    continue 'boxes;
                }
                patience = count + count / 2;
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

fn polish_smooth(c: &Thread, b: &Smooth, shift: Vec3, noise: f64, mut t: f64) -> Option<f64> {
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
            return Some(t);
        }
        last = size;
    }
    None
}

/// The solutions in a box in which the curve runs along the patch. `None` when
/// a series cannot tell.
fn along(
    c: &Thread,
    b: &Side,
    patch: u32,
    shift: Vec3,
    noise: f64,
    m: [f64; 3],
    h: [f64; 3],
) -> Option<Roots> {
    let place = |t: f64| m[0] + t * h[0];
    let mut feet: SmallVec<[(f64, [f64; 2]); TERMS]> = SmallVec::new();
    let mut foot = [m[1], m[2]];
    let gap = |t: f64| {
        let f = foot_on(b, patch, c.d1(place(t)).0 + shift, &mut foot);
        feet.push((t, foot));
        f
    };
    let series = Series::new(gap, noise)?;
    let mut out = Roots::new();
    for (t, slack) in series.roots(noise)? {
        // Start from the closest place where the foot is known.
        let near = feet.iter().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs()))?;
        let mut x = near.1;
        foot_on(b, patch, c.d1(place(t)).0 + shift, &mut x)?;
        if (0..2).all(|k| (x[k] - m[k + 1]).abs() <= h[k + 1] + LAP) {
            let slack = [slack * h[0], 1e-9, 1e-9];
            out.push(Root { t: place(t), x, slack, vague: false });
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

/// A function on the range from -1 to 1 as a sum of Chebyshev polynomials.
struct Series([f64; TERMS]);

impl Series {
    /// `None` when the function has more detail than the terms can hold.
    fn new(mut f: impl FnMut(f64) -> Option<f64>, noise: f64) -> Option<Self> {
        let mut c = [0.0; TERMS];
        let scale = 2.0 / TERMS as f64;
        for j in 0..TERMS {
            let x = sin_cos(PI * (j as f64 + 0.5) / TERMS as f64).1;
            let y = f(x)? * scale;
            let (mut a, mut b) = (1.0, x);
            for c in &mut c {
                *c += y * a;
                (a, b) = (b, 2.0 * x * b - a);
            }
        }
        c[0] *= 0.5;
        // The terms get smaller by about the same factor each time, so what is
        // missing is smaller still than the last ones. This is a judgement from samples
        // and no proof. The bounds on second derivatives could give one, but where a
        // curve runs along a surface they hold only in tiny boxes, which is why there is
        // a series.
        c[TERMS - 3..].iter().all(|x| x.abs() <= noise).then_some(Series(c))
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

    /// All zeros, each with how far off it may be. `None` when two of them
    /// cannot be told apart.
    fn roots(&self, noise: f64) -> Option<SmallVec<[(f64, f64); 4]>> {
        let mut out = SmallVec::new();
        let rest: f64 = self.0[1..].iter().map(|c| c.abs()).sum();
        if self.0[0].abs() > rest + noise {
            return Some(out);
        }
        // Largest second derivative.
        let bend: f64 = (self.0.iter().enumerate())
            .map(|(k, c)| (k * k) as f64 * ((k * k) as f64 - 1.0).max(0.0) / 3.0 * c.abs())
            .sum();
        let mut stack: SmallVec<[(f64, f64); 16]> = SmallVec::new();
        stack.push((-1.0, 1.0));
        while let Some((lo, hi)) = stack.pop() {
            let (m, h) = (0.5 * (lo + hi), 0.5 * (hi - lo));
            let (f, d) = self.d1(m);
            if f.abs() > d.abs() * h + 0.5 * bend * h * h {
                continue;
            }
            if d.abs() <= bend * h {
                if h < 1e-5 {
                    return None;
                }
                stack.push((m, hi));
                stack.push((lo, m));
                continue;
            }
            // The function only rises or only falls here.
            let up = |x: f64| self.d1(x).0 >= 0.0;
            let (mut a, mut b) = (lo, hi);
            let first = up(a);
            if first == up(b) {
                continue;
            }
            for _ in 0..52 {
                let x = 0.5 * (a + b);
                if up(x) == first { a = x } else { b = x }
            }
            let x = 0.5 * (a + b);
            out.push((x, 8.0 * noise / self.d1(x).1.abs().max(1e-300)));
        }
        Some(out)
    }
}

/// Puts solutions in order and drops those found from both sides of a cut.
fn settle(out: &mut Roots) {
    out.sort_unstable_by(|a, b| {
        a.t.total_cmp(&b.t).then(a.x[0].total_cmp(&b.x[0])).then(a.x[1].total_cmp(&b.x[1]))
    });
    out.dedup_by(|a, b| a.same(b));
}
