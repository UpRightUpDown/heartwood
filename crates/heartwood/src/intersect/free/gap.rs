//! The gap between the surfaces over a cell, to second order.
//!
//! Bounds that hold for each surface alone add up how much both bend. Where
//! two surfaces run side by side they bend alike, and the gap between them
//! hardly bends at all. So the closer they lie to each other, the more it pays
//! to look at the gap itself.

use super::other::Smooth;
use super::side::Cell;
use crate::math::Vec3;

/// A function that is zero where the surfaces meet. For positions `x` from -1 to
/// 1 on a cell it is `h + g x + x C x / 2`, with bounds on what that leaves out.
#[derive(Clone, Copy, Debug)]
pub struct Gap {
    pub h: f64,
    pub g: [f64; 2],
    /// The entries `00`, `01` and `11` of the matrix.
    pub c: [f64; 3],
    /// How far off the value can be, the first derivatives, and the second
    /// derivatives `00` and `11`.
    pub e: f64,
    pub e1: [f64; 2],
    pub e2: [f64; 2],
    /// How much the function changes for a step of length one off the surface:
    /// in the middle, and at most.
    pub long: f64,
    pub steep: f64,
    /// Lengths of the steps from the middle of the cell to its sides.
    pub len: [f64; 2],
}

/// The extreme values of the gap on the lines along one position. They are
/// counted so that the gap bends up along these lines.
#[derive(Clone, Copy, Debug)]
pub enum Valley {
    /// No line has one inside the cell.
    Beside,
    /// The least and the largest one.
    Range(f64, f64),
}

impl Gap {
    /// The gap to an analytic surface. `None` at a pole, and where nothing is
    /// known.
    #[inline]
    pub fn smooth(a: &Cell, b: &Smooth, shift: Vec3, noise: f64) -> Option<Gap> {
        let [uu, uv, vv] = a.bent?;
        let e = b.equation(a.p + shift, a.radius());
        if !e.third.is_finite() {
            return None;
        }
        // Steps on the surface go up to `reach` far, and miss their first order
        // part by `off`.
        let first = b.turning(a.d[0]) + b.turning(a.d[1]);
        let off = a.off;
        let reach = first + off;
        let turned = e.bend * reach + 0.5 * e.third * reach * reach;
        let long = e.slope.norm();
        let steep = long + turned;
        let [d0, d1] = a.d;
        let rest = [a.rest_d_along(0, e.slope), a.rest_d_along(1, e.slope)];
        Some(Gap {
            h: e.value,
            g: [e.slope.dot(d0), e.slope.dot(d1)],
            c: [
                e.slope.dot(uu) + e.form.along(d0, d0),
                e.slope.dot(uv) + e.form.along(d0, d1),
                e.slope.dot(vv) + e.form.along(d1, d1),
            ],
            e: a.rest_along(e.slope)
                + e.bend * off * (first + 0.5 * off)
                + e.third * reach * reach * reach / 6.0
                + noise * steep,
            e1: [0, 1].map(|k: usize| {
                rest[k]
                    + e.bend * (off * a.len[k] + reach * a.turn[k])
                    + 0.5 * e.third * reach * reach * (a.len[k] + a.turn[k])
                    + noise * a.fuzz[k] * long
            }),
            e2: [0, 1].map(|k: usize| {
                let (l, t) = (a.len[k], a.turn[k]);
                // `slope * uu` changes with both factors, and so does the form.
                2.0 * rest[k]
                    + turned * t
                    + e.third * reach * (l + t) * (l + t)
                    + e.bend * t * (2.0 * l + t)
                    + 2.0 * noise * a.fuzz[k] * a.fuzz[k] * long
            }),
            long,
            steep,
            len: a.len,
        })
    }

    /// The gap to a cell of a patch, `r` being the way from the middle of `b` to
    /// that of `a`.
    ///
    /// A point `x` of `a` lies over a point `y` of `b`, along the normal `n` in
    /// the middle of `b`. The equation in the tangent plane gives `y = c + L x +
    /// e` with a small error `e`. Put into the one along `n` this gives the
    /// height of `a` over `b`, with a cubic error. The heights hold where they
    /// are no more than `margin`.
    #[inline]
    pub fn patch(a: &Cell, b: &Cell, r: Vec3, margin: f64, noise: f64) -> Option<Gap> {
        let (bent_a, bent_b) = (a.bent.as_ref()?, b.bent.as_ref()?);
        let n = b.n;
        let dual = [b.dual[0].norm(), b.dual[1].norm()];
        let loose = dual[0] * b.turn[0] + dual[1] * b.turn[1];
        if !(loose < 0.7) {
            return None;
        }
        let c = b.dual.map(|d| d.dot(r));
        let l = b.dual.map(|d| [d.dot(a.d[0]), d.dot(a.d[1])]);
        let [a0, a1, a2] = bent_a.map(|d| d.dot(n));
        let [b0, b1, b2] = bent_b.map(|d| d.dot(n));
        let times_b = |v: [f64; 2]| [b0 * v[0] + b1 * v[1], b1 * v[0] + b2 * v[1]];
        let dot = |v: [f64; 2], w: [f64; 2]| v[0] * w[0] + v[1] * w[1];
        // Steps on `b` for those on `a`, one column for each.
        let columns = [[l[0][0], l[1][0]], [l[0][1], l[1][1]]];
        let bc = times_b(c);
        let bl = columns.map(times_b);
        // Bounds on the error of `y` and on what it does to the products with
        // the bends of `b`.
        let e = [0, 1]
            .map(|k: usize| a.off_along(b.dual[k]) + b.off_along(b.dual[k]) + dual[k] * margin);
        let size = [b0.abs() + b1.abs(), b1.abs() + b2.abs()];
        let wide = [b0.abs() * e[0] + b1.abs() * e[1], b1.abs() * e[0] + b2.abs() * e[1]];
        let rest_b = [b.rest_d_along(0, n), b.rest_d_along(1, n)];
        let (mut e1, mut e2) = ([0.0; 2], [0.0; 2]);
        for k in 0..2 {
            // The step on `b` for one along `k` on `a`, and how much it changes.
            let step = [columns[k][0].abs(), columns[k][1].abs()];
            let more =
                (step[0] * b.turn[0] + step[1] * b.turn[1] + loose * a.turn[k]) / (1.0 - loose);
            let off = dual.map(|d| d * (a.turn[k] + more));
            let all = [step[0] + off[0], step[1] + off[1]];
            let of_b = |i: usize| all[i] * (rest_b[i] + wide[i]) + off[i] * size[i];
            let rest = a.rest_d_along(k, n);
            let fuzz = a.fuzz[k] + all[0] * b.fuzz[0] + all[1] * b.fuzz[1];
            e1[k] = rest + of_b(0) + of_b(1) + noise * fuzz;
            // The second derivative of the height is that of `a` less that of
            // `b` along the step, less the slope of `b` times the second
            // derivative of the step.
            let most = all[0].max(all[1]);
            let swing = all[0] * b.turn[0] + all[1] * b.turn[1];
            let second = (a.turn[k] + most * swing) / (1.0 - loose);
            e2[k] = 2.0 * rest
                + 2.0 * most * (all[0] * rest_b[0] + all[1] * rest_b[1])
                + 2.0 * (off[0] * bl[k][0].abs() + off[1] * bl[k][1].abs())
                + off[0].max(off[1]) * (off[0] * size[0] + off[1] * size[1])
                + second * (dual[0] * b.turn_n[0] + dual[1] * b.turn_n[1])
                + 2.0 * noise * fuzz * fuzz;
        }
        Some(Gap {
            h: n.dot(r) - 0.5 * dot(c, bc),
            g: [0, 1].map(|k| n.dot(a.d[k]) - dot(columns[k], bc)),
            c: [
                a0 - dot(columns[0], bl[0]),
                a1 - dot(columns[0], bl[1]),
                a2 - dot(columns[1], bl[1]),
            ],
            e: a.rest_along(n)
                + b.rest_along(n)
                + e[0] * (size[0] + 0.5 * wide[0])
                + e[1] * (size[1] + 0.5 * wide[1])
                + noise,
            e1,
            e2,
            long: 1.0,
            steep: 1.0,
            len: a.len,
        })
    }

    /// The least and the largest value in a box, without the error, and where
    /// they are.
    pub fn range_in(&self, [u, v]: [(f64, f64); 2]) -> [(f64, [f64; 2]); 2] {
        let (h, g, c) = (self.h, self.g, self.c);
        let at = |x: f64, y: f64| {
            h + g[0] * x + g[1] * y + 0.5 * (c[0] * x * x + c[2] * y * y) + c[1] * x * y
        };
        let mut out = [(f64::INFINITY, [0.0; 2]), (f64::NEG_INFINITY, [0.0; 2])];
        let mut see = |x: f64, y: f64| {
            // Not a number stands for no position.
            if x >= u.0 && x <= u.1 && y >= v.0 && y <= v.1 {
                let value = at(x, y);
                if value < out[0].0 {
                    out[0] = (value, [x, y]);
                }
                if value > out[1].0 {
                    out[1] = (value, [x, y]);
                }
            }
        };
        for x in [u.0, u.1] {
            see(x, v.0);
            see(x, v.1);
            // Where the slope along a side is zero.
            see(x, -(g[1] + c[1] * x) / c[2]);
        }
        for y in [v.0, v.1] {
            see(-(g[0] + c[1] * y) / c[0], y);
        }
        let det = c[0] * c[2] - c[1] * c[1];
        see((c[1] * g[1] - c[2] * g[0]) / det, (c[1] * g[0] - c[0] * g[1]) / det);
        out
    }

    /// Whether the function is more than `margin` away from zero all over the
    /// cell.
    #[inline]
    pub fn keeps_off_zero(&self, margin: f64) -> bool {
        let (g, c) = (self.g, self.c);
        // The least value of one part, `g x + c x^2 / 2`.
        let low = |g: f64, c: f64| if c > g { -0.5 * g * g / c } else { 0.5 * c - g };
        let side = self.h.signum();
        let least = low(g[0].abs(), side * c[0]) + low(g[1].abs(), side * c[2]) - c[1].abs();
        self.h.abs() + least > self.e + margin
    }

    /// Whether the slope at a position is so small that the surfaces may touch
    /// close by: its square is no more than `soft` times the bend.
    pub fn is_soft(&self, [x, y]: [f64; 2], soft: f64) -> bool {
        let (g, c) = (self.g, self.c);
        let slope = [g[0] + c[0] * x + c[1] * y, g[1] + c[1] * x + c[2] * y];
        (0..2).all(|k| {
            let bend = c[2 * k].abs() + c[1].abs();
            slope[k] * slope[k] <= soft * self.long * bend
        })
    }

    /// The direction in which the gap only rises or only falls all over the
    /// cell. If there is one, the result is the other direction, over which the
    /// zeros are a graph. When both do, the steeper one counts.
    ///
    /// Take two common points on a line along which only one position changes.
    /// The mean of the derivative between them is zero. If the derivative keeps
    /// one sign, the two are one. `soft` asks for more, see [`settles`].
    #[inline]
    pub fn one_way(&self, soft: f64) -> Option<usize> {
        let (g, c) = (self.g, self.c);
        let mut ways = Ways::new(soft * self.long);
        for k in 0..2 {
            let change = c[2 * k].abs() + c[1].abs() + self.e1[k];
            ways.see(1 - k, g[k].abs(), change, self.len[k]);
        }
        ways.best()
    }

    /// The bottom of the gap along the position `s`, for every value of the
    /// other one. `None` when its second derivative may change sign.
    ///
    /// If that keeps one sign, a line along `s` has two zeros at most, and the
    /// gap has a slope of another sign at each. Their number only changes from
    /// one line to the next where the bottom passes through zero, or where a
    /// zero leaves the cell. So this turns contact of any order into a question
    /// about one function of one variable. `reach` counts lines in, too, whose
    /// bottom lies up to so much beside the cell.
    pub fn valley(&self, s: usize, reach: f64) -> Option<Valley> {
        let bend = self.c[2 * s];
        let sure = bend.abs() - self.e2[s];
        if !(sure > 0.0) {
            return None;
        }
        let up = |x: f64| x * bend.signum();
        let (bend, cross, along) = (bend.abs(), up(self.c[1]), up(self.c[2 - 2 * s]));
        let (gs, gt) = (up(self.g[s]), up(self.g[1 - s]));
        let slack = self.e1[s] / sure;
        // The bottom is at `-(gs + cross t) / bend`.
        let wide = (1.0 + slack + reach) * bend;
        let (mut lo, mut hi) = (-1.0f64, 1.0f64);
        if cross == 0.0 {
            if gs.abs() > wide {
                return Some(Valley::Beside);
            }
        } else {
            let (x, y) = ((-wide - gs) / cross, (wide - gs) / cross);
            (lo, hi) = (lo.max(x.min(y)), hi.min(x.max(y)));
            if lo > hi {
                return Some(Valley::Beside);
            }
        }
        let value = |t: f64| {
            let g = gs + cross * t;
            up(self.h) + gt * t + 0.5 * along * t * t - 0.5 * g * g / bend
        };
        let (x, y) = (value(lo), value(hi));
        let (mut least, mut most) = (x.min(y), x.max(y));
        let t = (gs * cross / bend - gt) / (along - cross * cross / bend);
        if t > lo && t < hi {
            (least, most) = (least.min(value(t)), most.max(value(t)));
        }
        Some(Valley::Range(least - self.e, most + self.e + 0.5 * bend * slack * slack))
    }
}

/// Picks the direction in which two surfaces part the fastest, out of those in
/// which they surely do.
pub struct Ways {
    soft: f64,
    /// The steepest slope that is sure, and the parameter over which the
    /// intersection is then a graph.
    sure: (f64, usize),
    /// The steepest slope that is possible.
    most: f64,
}

impl Ways {
    pub fn new(soft: f64) -> Self {
        Ways { soft, sure: (0.0, 0), most: 0.0 }
    }

    /// Looks at one direction: the slope of the gap for a step of length `len`,
    /// and how much that changes within the cell. The graph is then one over
    /// `axis`.
    #[inline(always)]
    pub fn see(&mut self, axis: usize, slope: f64, change: f64, len: f64) {
        let one = 1.0 / len.max(1e-300);
        self.most = self.most.max((slope + change) * one);
        if slope * one > self.sure.0 && settles(slope, change, self.soft) {
            self.sure = (slope * one, axis);
        }
    }

    /// A branch that nearly runs along the best direction is a very steep graph,
    /// and its points are hard to find. When another direction may be this much
    /// steeper, smaller cells will tell.
    #[inline(always)]
    pub fn best(&self) -> Option<usize> {
        (self.sure.0 > 1e-3 * self.most).then_some(self.sure.1)
    }
}

/// Whether a function with this `slope` in the middle of a cell only rises or
/// only falls, when the slope changes by up to `change`.
///
/// Where surfaces cross at a very small angle they may touch right beside the
/// branch, within tolerance. A contact there must not go unnoticed. A function
/// that bends by `change` and is less than `t` away from its extreme value has a
/// slope whose square is below `2 t change`. So no place that is closer than
/// half of `soft` to touching is in the cell.
#[inline]
fn settles(slope: f64, change: f64, soft: f64) -> bool {
    let over = slope - change;
    over > 0.0 && over * over > soft * change
}
