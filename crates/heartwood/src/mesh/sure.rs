//! What is certain about a free-form surface between the places at which it was
//! measured.
//!
//! # Heights over a straight line
//!
//! Take a straight line `c(t) = a + t e` near a surface, with `t` from 0 to 1.
//! Let `f(t)` be the foot of `c(t)`, `n(t)` the unit normal there and `h(t)` the
//! height of the line above the surface, so that `c = f + h n`. Then
//!
//! ```text
//! h'   =  e . n
//! h''  = -II(w, w) + h III(w, w)
//! h''' = -(dII)(w, w, w) - 3 h' III(w, w)
//! ```
//!
//! where `w = f'` is the velocity of the foot, `II` the second fundamental form,
//! `dII` its covariant derivative and `III(w, w) = |n'|^2`. All three hold
//! exactly. So the normals at both ends tell the slopes of `h` there without any
//! error, and a bound of `h'''` tells how far `h` may be from the quadratic with
//! these slopes. That bound comes from a table over the parameters, which is
//! made here, one entry for each cell.
//!
//! # The bound
//!
//! With the parameters `x` and `y` and `S` for the surface,
//!
//! ```text
//! dII(d, d, d) = S_ddd . n + 3 S_dd . n_d
//! ```
//!
//! for a constant step `d` in the parameters. The largest sizes of the third
//! derivatives follow from the differences of the control points, which hold them
//! in their hull. The second derivatives and the normal are known exactly at the
//! corners of a cell, and the third ones tell how much they vary in between.

use super::bend::Map;
use crate::geom::nurbs::{Hom, MAX_DEGREE, NurbsSurface, SurfaceD2};
use crate::math::vec::vec2;
use crate::math::{Vec2, Vec3, ln, sin_cos};
use std::f64::consts::PI;

/// Largest distance of a function on [0, 1] from the quadratic with the same
/// values at both ends and the mean second derivative that its slopes there
/// tell, for a third derivative of at most 1, and for a second derivative that
/// jumps between 0 and 1.
pub const OVER: [f64; 2] = [1.0 / 96.0, 1.0 / 32.0];

/// The same for a function on a triangle and the quadratic that is right in
/// this sense along all three edges, when these bounds hold along every line in
/// it. Of the three lines from the corners to a place, the best one counts.
pub const INSIDE: [f64; 2] = [0.04785, 0.0862];

/// Slopes of the height over a line of a triangle, as a multiple of the largest
/// height for which the table is made. A bowl needs 4, a saddle 6.
const STEEP: f64 = 6.5;

/// Parts of the bounds that a slope between the ends of a line may add to the
/// ones at the ends: for a line whose slopes are known at both ends, and for one
/// from a corner of a triangle to the other side.
pub const EDGE: [f64; 2] = [0.125, 0.125];
pub const CROSS: [f64; 2] = [0.375, 0.5];

/// How far beyond a cell its bounds hold, in parts of its size.
const MARGIN: f64 = 0.1;

/// Bounds that hold in one cell of the table and a little beyond it, for a line
/// whose ends are the steps `x` and `y` apart in the parameters.
#[derive(Clone, Copy, Debug)]
pub struct Sure {
    /// `|dII(w, w, w)|` is at most `s0 x^3 + s1 x^2 y + s2 x y^2 + s3 y^3`.
    sway: [f64; 4],
    /// The normal turns by at most `t0 x + t1 y`.
    turn: [f64; 2],
    /// `II(w, w)` jumps by at most `j0 x^2 + j1 x y + j2 y^2`.
    jump: [f64; 3],
    /// The longest steps for which all this holds.
    far: [f64; 2],
    /// The slopes of the height may be up to [`STEEP`] times this, and the
    /// height itself up to half of that.
    pub top: f64,
    /// The largest curvature.
    pub bend: f64,
}

/// Nothing is known.
const NOTHING: Sure = Sure {
    sway: [f64::INFINITY; 4],
    turn: [f64::INFINITY; 2],
    jump: [f64::INFINITY; 3],
    far: [0.0; 2],
    top: 0.0,
    bend: f64::INFINITY,
};

/// How much a height may change its curvature along a line.
#[derive(Clone, Copy, Debug)]
pub struct Wild {
    /// Bound of the third derivative.
    pub sway: f64,
    /// Bound of the jumps of the second one.
    pub jump: f64,
}

impl Wild {
    pub const NOTHING: Wild = Wild {
        sway: f64::INFINITY,
        jump: f64::INFINITY,
    };

    /// How far off a quadratic may be, by the factors `k`.
    #[inline]
    pub fn doubt(&self, k: [f64; 2]) -> f64 {
        k[0] * self.sway + k[1] * self.jump
    }
}

impl Sure {
    /// Bounds that hold in both cells.
    #[inline]
    pub fn both(&self, o: &Sure) -> Sure {
        let most = |a: f64, b: f64| if a > b { a } else { b };
        let least = |a: f64, b: f64| if a < b { a } else { b };
        Sure {
            sway: std::array::from_fn(|k| most(self.sway[k], o.sway[k])),
            turn: std::array::from_fn(|k| most(self.turn[k], o.turn[k])),
            jump: std::array::from_fn(|k| most(self.jump[k], o.jump[k])),
            far: std::array::from_fn(|k| least(self.far[k], o.far[k])),
            top: least(self.top, o.top),
            bend: most(self.bend, o.bend),
        }
    }

    /// Bounds for all lines whose steps in the parameters have at most the
    /// sizes of `d`. The slope of the height is at most `steep` and `k` times
    /// the bounds.
    #[inline]
    pub fn wild(&self, d: Vec2, steep: f64, k: [f64; 2]) -> Wild {
        let (x, y) = (d.x.abs(), d.y.abs());
        if !(x <= self.far[0] && y <= self.far[1]) {
            return Wild::NOTHING;
        }
        let [a, b, c, e] = self.sway;
        let sway = ((a * x + b * y) * x + c * y * y) * x + e * y * y * y;
        let jump = (self.jump[0] * x + self.jump[1] * y) * x + self.jump[2] * y * y;
        // The slope takes part in the bound and the bound in the slope, which
        // leads to an equation.
        let turn = self.turn[0] * x + self.turn[1] * y;
        let turn2 = turn * turn;
        let left = 1.0 - 3.0 * k[0] * turn2;
        if !(turn2 < 1.0 && left > 0.2) {
            return Wild::NOTHING;
        }
        let sway = (sway + 3.0 * (steep + k[1] * jump) * turn2) / left;
        if steep + k[0] * sway + k[1] * jump <= STEEP * self.top {
            Wild { sway, jump }
        } else {
            Wild::NOTHING
        }
    }

    /// The same for a table whose new `x` is the old `y`.
    pub fn turned(&self) -> Sure {
        let ([a, b, c, d], [e, f], [g, h, i], [j, k]) = (self.sway, self.turn, self.jump, self.far);
        Sure {
            sway: [d, c, b, a],
            turn: [f, e],
            jump: [i, h, g],
            far: [k, j],
            ..*self
        }
    }
}

/// Largest sizes of the derivatives of the polynomials of one patch, by the
/// number of times in `u` and in `v`.
#[derive(Clone, Copy, Default)]
struct Sizes {
    /// Of the point, seen from the middle of the patch and multiplied by the
    /// weight.
    xyz: [[f64; 4]; 4],
    /// Of the weight.
    w: [[f64; 4]; 4],
    /// The least weight, and the greatest.
    least: f64,
    most: f64,
}

/// Differences of the control points of one patch, step by step.
#[derive(Default)]
struct Nets {
    from: Vec<Hom>,
    to: Vec<Hom>,
    keep: Vec<Hom>,
}

impl Nets {
    /// `net` has the degrees `d` and covers `h` in the parameters.
    fn sizes(&mut self, net: &[Hom], d: [usize; 2], h: [f64; 2], rational: bool) -> Sizes {
        let mut out = Sizes {
            least: f64::INFINITY,
            ..Sizes::default()
        };
        for p in net {
            out.least = out.least.min(p[3]);
            out.most = out.most.max(p[3]);
        }
        self.keep.clear();
        self.keep.extend_from_slice(net);
        if rational {
            // The derivatives do not depend on where the surface is, but the
            // bounds do, and are best with the middle of the patch at zero.
            let first = net[0].map(|x| x / net[0][3]);
            let (mut lo, mut hi) = (first, first);
            for p in net {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k] / p[3]);
                    hi[k] = hi[k].max(p[k] / p[3]);
                }
            }
            for p in &mut self.keep {
                for k in 0..3 {
                    p[k] -= 0.5 * (lo[k] + hi[k]) * p[3];
                }
            }
        }
        // All nets with `i` steps in `u`, each from the one with one step less
        // in `v`.
        let factor = |d: usize, k: usize, h: f64| {
            (0..k).fold(1.0, |f, i| f * d.saturating_sub(i) as f64 / h)
        };
        let mut wide = d[0] + 1;
        for i in 0..4 {
            self.from.clear();
            self.from.extend_from_slice(&self.keep);
            let mut high = d[1] + 1;
            for j in 0..4 - i {
                if i + j > 0 && (rational || i + j == 3) {
                    let (mut xyz, mut w) = (0f64, 0f64);
                    for p in &self.from[..wide * high] {
                        xyz = xyz.max(p[0] * p[0] + p[1] * p[1] + p[2] * p[2]);
                        w = w.max(p[3].abs());
                    }
                    let f = factor(d[0], i, h[0]) * factor(d[1], j, h[1]);
                    (out.xyz[i][j], out.w[i][j]) = (f * xyz.sqrt(), f * w);
                } else if rational {
                    let one = |p: &Hom| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]) / (p[3] * p[3]);
                    out.xyz[0][0] = self.from.iter().map(one).fold(0.0, f64::max).sqrt();
                }
                if high == 1 {
                    break;
                }
                high -= 1;
                self.to.clear();
                let from = &self.from;
                self.to.extend((0..wide * high).map(|k| {
                    std::array::from_fn(|c| from[k + wide][c] - from[k][c])
                }));
                std::mem::swap(&mut self.from, &mut self.to);
            }
            if wide == 1 {
                break;
            }
            // One more step in `u`.
            self.to.clear();
            let keep = &self.keep;
            self.to.extend((0..(wide - 1) * (d[1] + 1)).map(|k| {
                let k = k / (wide - 1) * wide + k % (wide - 1);
                std::array::from_fn(|c| keep[k + 1][c] - keep[k][c])
            }));
            std::mem::swap(&mut self.keep, &mut self.to);
            wide -= 1;
        }
        out
    }
}

/// The surface around one corner of a cell.
#[derive(Clone, Copy, Default)]
struct Corner {
    /// Sizes of the first derivatives and of their cross product.
    du: f64,
    dv: f64,
    n: f64,
    /// Sizes of the second derivatives, and of their parts along the normal and
    /// across it, for `uu`, `uv` and `vv`.
    all: [f64; 3],
    up: [f64; 3],
    flat: [f64; 3],
}

impl Corner {
    fn new(d: &SurfaceD2) -> Corner {
        let n = d.du.cross(d.dv);
        let size = n.norm();
        let dd = [d.duu, d.duv, d.dvv];
        let up = dd.map(|x| (x.dot(n) / size).abs());
        let all = dd.map(|x| x.norm());
        Corner {
            du: d.du.norm(),
            dv: d.dv.norm(),
            n: size,
            all,
            up,
            flat: std::array::from_fn(|k| (all[k] * all[k] - up[k] * up[k]).max(0.0).sqrt()),
        }
    }
}

/// The table for the cells between the lines `xs` and `ys`.
pub struct Table {
    /// One entry for each pair of steps between lines that are not next to each
    /// other within rounding.
    at: Vec<Sure>,
    /// The number of the cell in the table for each step between lines.
    rank: [Vec<u16>; 2],
    /// Number of cells in each direction.
    n: [usize; 2],
    closed: [bool; 2],
}

/// What the table is made from.
pub struct Source<'a> {
    pub srf: &'a NurbsSurface,
    pub map: Map,
    pub lines: [&'a [f64]; 2],
    pub closed: [bool; 2],
    pub jet: &'a dyn Fn(usize, usize) -> &'a SurfaceD2,
    /// The size of the second fundamental form for a unit step in `x` and in
    /// `y` at each crossing of lines.
    pub form: &'a dyn Fn(usize, usize) -> [f64; 2],
    pub chord: f64,
}

/// Which steps between lines are cells of their own, and the number of the cell
/// that each step belongs to.
fn ranks(v: &[f64]) -> (Vec<usize>, Vec<u16>) {
    let tiny = 1e-6 * (v[v.len() - 1] - v[0]);
    let mut from = Vec::with_capacity(v.len());
    let mut rank = Vec::with_capacity(v.len());
    for (i, w) in v.windows(2).enumerate() {
        if w[1] - w[0] > tiny {
            from.push(i);
        }
        rank.push(from.len().max(1) as u16 - 1);
    }
    if from.is_empty() {
        from.push(0);
    }
    (from, rank)
}

impl Table {
    pub fn new(s: &Source) -> Table {
        let (fx, rx) = ranks(s.lines[0]);
        let (fy, ry) = ranks(s.lines[1]);
        let n = [fx.len(), fy.len()];
        let turn = s.map.turn;
        let joints = Joints::new(s.srf);
        let rational = s.srf.is_rational();
        let breaks = s.srf.breaks();
        let (p, q) = s.srf.degrees();
        let mut nets = Nets::default();
        // The bounds of each patch are worked out when a cell in it asks first.
        let (mu, mv) = (breaks.0.len() - 1, breaks.1.len() - 1);
        let mut known: Vec<Option<Sizes>> = vec![None; mu * mv];
        let size = |k: usize, i: usize| {
            let (v, f) = (s.lines[k], if k == 0 { &fx } else { &fy });
            let i = f[i];
            v[i + 1] - v[i]
        };
        let span = |v: &[f64], x: f64| v.partition_point(|&b| b <= x).clamp(1, v.len() - 1) - 1;
        // Each cell with its range of parameters, its patch and the bounds of
        // the third derivatives there.
        let mut places = Vec::with_capacity(n[0] * n[1]);
        for &b in &fy {
            for &a in &fx {
                let uv = |a: usize, b: usize| s.map.uv(vec2(s.lines[0][a], s.lines[1][b]));
                let (c, d) = (uv(a, b), uv(a + 1, b + 1));
                let (lo, hi) = (vec2(c.x.min(d.x), c.y.min(d.y)), vec2(c.x.max(d.x), c.y.max(d.y)));
                let mid = (lo + hi) * 0.5;
                places.push(Place {
                    lo,
                    hi,
                    patch: [span(breaks.0, mid.x), span(breaks.1, mid.y)],
                    third: None,
                });
            }
        }
        for (k, c) in places.iter_mut().enumerate() {
            let (a, b) = (fx[k % n[0]], fy[k / n[0]]);
            let [iu, iv] = c.patch;
            let whole = known[iv * mu + iu].get_or_insert_with(|| {
                let (hu, hv) = (breaks.0[iu + 1] - breaks.0[iu], breaks.1[iv + 1] - breaks.1[iv]);
                nets.sizes(s.srf.patch(iu, iv).points, [p, q], [hu, hv], rational)
            });
            if !rational {
                let w = 1.0 / whole.least;
                c.third = Some([
                    whole.xyz[3][0] * w,
                    whole.xyz[2][1] * w,
                    whole.xyz[1][2] * w,
                    whole.xyz[0][3] * w,
                ]);
                continue;
            }
            let mut sizes = *whole;
            if whole.most > 1.5 * whole.least {
                // Where the weights differ much the bounds are only good for
                // small parts of a patch.
                let part = |lo: f64, hi: f64, v: &[f64], i: usize| {
                    let h = v[i + 1] - v[i];
                    let more = MARGIN * (hi - lo);
                    let at = |x: f64| ((x - v[i]) / h).clamp(0.0, 1.0);
                    let (a, b) = (at(lo - more), at(hi + more));
                    ((a, b), (b - a) * h)
                };
                let (x, hu) = part(c.lo.x, c.hi.x, breaks.0, iu);
                let (y, hv) = part(c.lo.y, c.hi.y, breaks.1, iv);
                if hu > 0.0 && hv > 0.0 {
                    sizes = nets.sizes(&s.srf.part(iu, iv, x, y), [p, q], [hu, hv], true);
                }
            }
            c.third = quotient(&sizes, c.hi - c.lo, &corners(s, a, b));
        }
        let near = |k: usize, i: usize| {
            let last = n[k] - 1;
            let before = if i > 0 { Some(i - 1) } else { s.closed[k].then_some(last) };
            let after = if i < last { Some(i + 1) } else { s.closed[k].then_some(0) };
            [before, after]
        };
        let mut cells = Vec::with_capacity(places.len());
        for (j, &b) in fy.iter().enumerate() {
            for (i, &a) in fx.iter().enumerate() {
                let here = &places[j * n[0] + i];
                // The joints of patches at the sides of the cell, and the bounds
                // in the patches beyond them.
                let mut third = here.third;
                let (mut rough, mut leap) = ([0f64; 2], [0f64; 2]);
                for (di, dj) in [(0, 1), (1, 0), (0, 2), (2, 0), (1, 1), (1, 2), (2, 1), (2, 2)] {
                    let step = |k: usize, i: usize, d: usize| match d {
                        0 => Some(i),
                        d => near(k, i)[d - 1],
                    };
                    let (Some(i), Some(j)) = (step(0, i, di), step(1, j, dj)) else {
                        continue;
                    };
                    let there = &places[j * n[0] + i];
                    if there.patch != here.patch {
                        third = third.zip(there.third).map(|(a, b)| std::array::from_fn(|k| a[k].max(b[k])));
                    }
                }
                for k in 0..2 {
                    let breaks = [breaks.0, breaks.1][k];
                    let at = |c: Vec2| if k == 0 { c.x } else { c.y };
                    let (lo, hi) = (at(here.lo), at(here.hi));
                    let tiny = 1e-6 * (breaks[breaks.len() - 1] - breaks[0]);
                    let m = here.patch[k];
                    for (at, joint) in [(breaks[m], m), (breaks[m + 1], m + 1)] {
                        if (at - lo).abs() > tiny && (at - hi).abs() > tiny {
                            continue;
                        }
                        // The bounds reach a little into the next patches along
                        // the joint too.
                        let o = here.patch[1 - k];
                        for o in o.saturating_sub(1)..=(o + 1).min([mv, mu][k] - 1) {
                            match joints.get(k, joint, o) {
                                Some(x) => {
                                    rough[k] = rough[k].max(x[0]);
                                    leap[k] = leap[k].max(x[1]);
                                }
                                None => third = None,
                            }
                        }
                    }
                }
                let around = |k: usize, i: usize| {
                    let here = size(k, i);
                    let [a, b] = near(k, i).map(|i| i.map_or(here, |i| size(k, i)));
                    here + a.max(b)
                };
                // Steps for which the surface is within the chord height are
                // hardly longer than this.
                let four = [(a, b), (a + 1, b), (a, b + 1), (a + 1, b + 1)];
                let form = four.map(|(a, b)| (s.form)(a, b));
                let step = |k: usize, w: f64| {
                    let f = form.iter().map(|f| f[k]).fold(f64::INFINITY, f64::min);
                    (1.3 * w).min(2.0 * (8.0 * s.chord / f).sqrt())
                };
                let (wx, wy) = (step(0, around(0, i)), step(1, around(1, j)));
                let h = here.hi - here.lo;
                let sure = third.and_then(|third| {
                    let cell = Cell {
                        corners: corners(s, a, b),
                        h: [h.x, h.y],
                        far: if turn { [wy, wx] } else { [wx, wy] },
                        chord: s.chord,
                        third,
                        rough,
                        leap,
                    };
                    cell.sure()
                });
                let sure = sure.unwrap_or(NOTHING);
                cells.push(if turn { sure.turned() } else { sure });
            }
        }
        Table {
            at: cells,
            rank: [rx, ry],
            n,
            closed: s.closed,
        }
    }

    /// The cell of the table for a step between two lines in each direction.
    #[inline]
    pub fn cell(&self, i: usize, j: usize) -> [u16; 2] {
        [self.rank[0][i], self.rank[1][j]]
    }

    #[inline]
    fn get(&self, [i, j]: [u16; 2]) -> &Sure {
        &self.at[j as usize * self.n[0] + i as usize]
    }

    /// What is certain between places in the given cells. Nothing when some of
    /// them are neither the same nor neighbours.
    #[inline]
    pub fn between(&self, cells: &[[u16; 2]]) -> Sure {
        let first = cells[0];
        if cells.iter().all(|c| *c == first) {
            return *self.get(first);
        }
        self.block(cells)
    }

    /// Whether nothing is certain although these cells are close together, so
    /// that shorter steps would not help.
    pub fn unknown(&self, cells: &[[u16; 2]]) -> bool {
        cells.iter().any(|&c| self.get(c).top == 0.0)
    }

    fn block(&self, cells: &[[u16; 2]]) -> Sure {
        // The range of cells in each direction. On a closed surface it may run
        // over the end.
        let mut from = [0usize; 2];
        let mut wide = [false; 2];
        for k in 0..2 {
            let n = self.n[k];
            let at = |c: &[u16; 2]| c[k] as usize;
            let lo = cells.iter().map(at).min().unwrap_or(0);
            let hi = cells.iter().map(at).max().unwrap_or(0);
            if hi - lo <= 1 {
                (from[k], wide[k]) = (lo, hi > lo);
            } else if self.closed[k] && cells.iter().all(|c| at(c) == 0 || at(c) == n - 1) {
                (from[k], wide[k]) = (n - 1, true);
            } else {
                return NOTHING;
            }
        }
        let next = |k: usize| ((from[k] + wide[k] as usize) % self.n[k]) as u16;
        let (a, b) = ([from[0] as u16, from[1] as u16], [next(0), next(1)]);
        let mut out = *self.get(a);
        for c in [[b[0], a[1]], [a[0], b[1]], b] {
            if c != a {
                out = out.both(self.get(c));
            }
        }
        out
    }

    /// The same table for rows that run the other way: the new `x` is the old
    /// `y`, the new `y` is minus the old `x`.
    pub fn turned(&self) -> Table {
        let [nx, ny] = self.n;
        let mut at = Vec::with_capacity(self.at.len());
        for i in (0..nx).rev() {
            at.extend((0..ny).map(|j| self.at[j * nx + i].turned()));
        }
        let last = nx as u16 - 1;
        Table {
            at,
            rank: [
                self.rank[1].clone(),
                self.rank[0].iter().rev().map(|r| last - r).collect(),
            ],
            n: [ny, nx],
            closed: [self.closed[1], self.closed[0]],
        }
    }
}

/// One cell of the table, in the parameters of the surface.
struct Place {
    lo: Vec2,
    hi: Vec2,
    patch: [usize; 2],
    /// Bounds of the third derivatives, `uuu`, `uuv`, `uvv` and `vvv`.
    third: Option<[f64; 4]>,
}

/// The corners of the cell between the lines `a` and `b` and the next ones.
fn corners(s: &Source, a: usize, b: usize) -> [Corner; 4] {
    [(a, b), (a + 1, b), (a, b + 1), (a + 1, b + 1)].map(|(a, b)| Corner::new((s.jet)(a, b)))
}

/// The largest value at the corners.
fn top(c: &[Corner; 4], f: impl Fn(&Corner) -> f64) -> f64 {
    c.iter().map(f).fold(0.0, f64::max)
}

/// Bounds of the third derivatives of a rational surface over a cell of the size
/// `h`. They follow from the lower ones by the rule for quotients, and the lower
/// ones are known at the corners.
fn quotient(s: &Sizes, h: Vec2, c: &[Corner; 4]) -> Option<[f64; 4]> {
    let i = 1.0 / s.least;
    let (a, w) = (s.xyz.map(|r| r.map(|x| x * i)), s.w.map(|r| r.map(|x| x * i)));
    let r = s.xyz[0][0];
    let (du, dv) = (top(c, |c| c.du), top(c, |c| c.dv));
    let all: [f64; 3] = std::array::from_fn(|k| top(c, |c| c.all[k]));
    // The third derivatives for given bounds of them, which enter through the
    // lower derivatives between the corners.
    let next = |t: [f64; 4]| {
        let d2: [f64; 3] = std::array::from_fn(|k| all[k] + 0.5 * (h.x * t[k] + h.y * t[k + 1]));
        let u = du + 0.5 * (h.x * d2[0] + h.y * d2[1]);
        let v = dv + 0.5 * (h.x * d2[1] + h.y * d2[2]);
        [
            a[3][0] + 3.0 * w[1][0] * d2[0] + 3.0 * w[2][0] * u + w[3][0] * r,
            a[2][1]
                + 2.0 * w[1][0] * d2[1]
                + w[0][1] * d2[0]
                + w[2][0] * v
                + 2.0 * w[1][1] * u
                + w[2][1] * r,
            a[1][2]
                + 2.0 * w[0][1] * d2[1]
                + w[1][0] * d2[2]
                + w[0][2] * u
                + 2.0 * w[1][1] * v
                + w[1][2] * r,
            a[0][3] + 3.0 * w[0][1] * d2[2] + 3.0 * w[0][2] * v + w[0][3] * r,
        ]
    };
    // The bounds are linear in themselves with positive factors, `t <= b + M t`.
    // Whatever positive numbers this rule makes smaller are such a bound: then
    // the powers of `M` die away, and the sum of all of them is below.
    let mut t = next([0.0; 4]).map(|x| 1.5 * x + 1e-300);
    for _ in 0..12 {
        let to = next(t);
        if (0..4).all(|k| to[k] <= t[k]) {
            return Some(t);
        }
        t = std::array::from_fn(|k| (1.1 * to[k]).max(t[k]));
    }
    None
}

/// What happens where patches meet with a second derivative that jumps.
struct Joints {
    /// By direction, then by joint, then by patch along the joint. Joints that
    /// are smoother have no entry.
    at: [Vec<Option<Vec<Leap>>>; 2],
}

/// Bounds of the jump of the second derivative across a joint: its part along
/// the normal, times the size of the cross product of the first derivatives,
/// and its size. Nothing when the first derivative jumps too.
type Leap = Option<[f64; 2]>;

impl Joints {
    fn new(srf: &NurbsSurface) -> Joints {
        let breaks = srf.breaks();
        let (p, q) = srf.degrees();
        let (ku, kv) = srf.knots();
        let one = |k: usize| {
            let (knots, breaks, other) = [(ku, breaks.0, breaks.1), (kv, breaks.1, breaks.0)][k];
            let closed = [srf.closed_u(), srf.closed_v()][k];
            let n = breaks.len() - 1;
            let mut out: Vec<Option<Vec<Leap>>> = vec![None; n + 1];
            for i in 1..=n {
                let times = knots.iter().filter(|&&x| x == breaks[i]).count();
                let smooth = i < n && times + 2 <= [p, q][k];
                if smooth || i == n && !closed {
                    continue;
                }
                let along = |j: usize| leap(srf, k, [i - 1, i % n], j);
                out[i] = Some((0..other.len() - 1).map(along).collect());
            }
            if closed {
                out[0] = out[n].clone();
            }
            out
        };
        Joints { at: [one(0), one(1)] }
    }

    fn get(&self, k: usize, joint: usize, along: usize) -> Leap {
        match &self.at[k][joint] {
            None => Some([0.0; 2]),
            Some(v) => v[along],
        }
    }
}

/// Compares the patches `i` in the direction `k` where they meet, over the
/// patch `j` in the other direction.
///
/// Along the joint the parts of the jump are polynomials after they have been
/// multiplied by a power of the weight. A polynomial that is known at as many
/// places as it has coefficients, close together towards the ends, is nowhere
/// much larger than at these places.
fn leap(srf: &NurbsSurface, k: usize, i: [usize; 2], j: usize) -> Leap {
    let patch = |i: usize| if k == 0 { srf.patch(i, j) } else { srf.patch(j, i) };
    let (a, b) = (patch(i[0]), patch(i[1]));
    let (p, q) = if k == 0 { a.degree } else { (a.degree.1, a.degree.0) };
    let wide = a.degree.0 + 1;
    // Control point `c` across the joint and `d` along it.
    let at = |s: &[Hom], c: usize, d: usize| if k == 0 { s[c + d * wide] } else { s[d + c * wide] };
    let size = |r: [(f64, f64); 2]| r[k].1 - r[k].0;
    let (ha, hb) = (size([a.u, a.v]), size([b.u, b.v]));
    let long = |h: &Hom| h[0].abs().max(h[1].abs()).max(h[2].abs()) + h[3].abs();
    // The first derivatives are the same when those of the control points differ
    // by one multiple of the points on the joint.
    let sum = |d: usize| -> Hom {
        let (x, y) = (at(a.points, p - 1, d), at(b.points, 1, d));
        std::array::from_fn(|c| x[c] / ha + y[c] / hb)
    };
    let ratio = sum(0)[3] / at(b.points, 0, 0)[3];
    let step = (0..=q)
        .map(|d| {
            let (x, y) = (at(b.points, 0, d), at(b.points, 1, d));
            (0..3).map(|c| (y[c] / y[3] - x[c] / x[3]).abs()).fold(0.0, f64::max) * y[3] / hb
        })
        .fold(0.0, f64::max);
    for d in 0..=q {
        let (s, o, l) = (sum(d), at(b.points, 0, d), at(a.points, p, d));
        let off = (0..4).map(|c| (s[c] - ratio * o[c]).abs()).fold(0.0, f64::max);
        let gap = (0..4).map(|c| (l[c] - o[c]).abs()).fold(0.0, f64::max);
        // A kink of this size changes no height by as much as a millionth of
        // the length of an edge.
        let fine = 1e-7 * step + 1e-12 * long(&s);
        if !(off <= fine && gap <= 1e-9 * long(&o) + fine * hb) {
            return None;
        }
    }
    if p == 1 {
        return Some([0.0; 2]);
    }

    // The largest of the degrees of the polynomials below is `4 q - 1`.
    let n = (4 * q).max(4);
    let spread = 1.0 + 2.0 / PI * ln(n as f64);
    let least = (0..=q).map(|d| at(b.points, 0, d)[3]).fold(f64::INFINITY, f64::min);
    let line = |s: &[Hom], c: usize, y: f64| -> (Hom, Hom) {
        let mut net = [[0.0; 4]; MAX_DEGREE + 1];
        for (d, x) in net.iter_mut().take(q + 1).enumerate() {
            *x = at(s, c, d);
        }
        let mut slope = [0.0; 4];
        for m in (1..=q).rev() {
            if m == 1 {
                slope = std::array::from_fn(|c| q as f64 * (net[1][c] - net[0][c]));
            }
            for d in 0..m {
                net[d] = std::array::from_fn(|c| net[d][c] + (net[d + 1][c] - net[d][c]) * y);
            }
        }
        (net[0], slope)
    };
    let v3 = |h: &Hom| Vec3::new(h[0], h[1], h[2]);
    let (mut rough, mut leap) = (0f64, 0f64);
    let f = (p * (p - 1)) as f64;
    for m in 0..n {
        let y = 0.5 - 0.5 * sin_cos(PI * (m as f64 + 0.5) / n as f64).1;
        let (h, along) = line(b.points, 0, y);
        let w = 1.0 / h[3];
        let s = v3(&h) * w;
        let side = (v3(&along) - s * along[3]) * w;
        // The derivatives on one side, from the next two rows of points there.
        let second = |x: Hom, z: Hom, h1: f64| {
            let d: Hom = std::array::from_fn(|c| p as f64 * (x[c] - h[c]) / h1);
            let dd: Hom = std::array::from_fn(|c| f * (z[c] - 2.0 * x[c] + h[c]) / (h1 * h1));
            let ds = (v3(&d) - s * d[3]) * w;
            (ds, (v3(&dd) - ds * (2.0 * d[3]) - s * dd[3]) * w)
        };
        let (ds, right) = second(line(b.points, 1, y).0, line(b.points, 2, y).0, hb);
        let (_, left) = second(line(a.points, p - 1, y).0, line(a.points, p - 2, y).0, -ha);
        let more = h[3] / least;
        let jump = right - left;
        leap = leap.max(more * more * more * jump.norm());
        rough = rough.max(more * more * more * more * jump.dot(ds.cross(side)).abs());
    }
    Some([spread * rough, spread * leap])
}

/// Everything that the bounds of one cell are made from, in the order `u`, `v`.
struct Cell {
    corners: [Corner; 4],
    /// Size of the cell.
    h: [f64; 2],
    /// The longest steps that matter.
    far: [f64; 2],
    chord: f64,
    third: [f64; 4],
    /// The jumps at the sides of the cell across lines of constant `u` and `v`,
    /// see [`Leap`].
    rough: [f64; 2],
    leap: [f64; 2],
}

impl Cell {
    fn sure(&self) -> Option<Sure> {
        let c = &self.corners;
        let [hu, hv] = self.h;
        let third = self.third;
        // No place is further from a corner than half the size of the cell. The
        // third derivatives tell how much the second ones may change on that
        // way, those how much the first ones may, and those the normal. The
        // second ones may be those on the other side of a joint.
        let more: [f64; 3] = std::array::from_fn(|k| 0.5 * (hu * third[k] + hv * third[k + 1]));
        let leap = [self.leap[0], 0.0, self.leap[1]];
        let near: [f64; 3] = std::array::from_fn(|k| top(c, |c| c.all[k]) + leap[k] + more[k]);
        let mu = 0.5 * (hu * near[0] + hv * near[1]);
        let mv = 0.5 * (hu * near[1] + hv * near[2]);
        // The least size of the cross product, and the largest angle between the
        // normal and the one at the nearest corner.
        let (mut least, mut lean) = (f64::INFINITY, 0f64);
        for c in c {
            let off = mu * c.dv + mv * c.du + mu * mv;
            if !(off < 0.5 * c.n) {
                return None;
            }
            least = least.min(c.n - off);
            // An angle is at most 1.05 times its sine when that is below a half.
            lean = lean.max(1.05 * off / c.n);
        }
        let jump = [self.rough[0] / least, self.rough[1] / least];
        let rough = [jump[0], 0.0, jump[1]];
        let up: [f64; 3] = std::array::from_fn(|k| {
            top(c, |c| c.up[k] + c.flat[k] * lean) + leap[k] * lean + rough[k] + more[k]
        });
        let flat: [f64; 3] =
            std::array::from_fn(|k| top(c, |c| c.flat[k] + c.up[k] * lean) + leap[k] + more[k]);
        // A step along the surface of length 1 changes the parameters by at most
        // these.
        let (au, av) = (
            (top(c, |c| c.dv) + mv) / least,
            (top(c, |c| c.du) + mu) / least,
        );
        // Turn of the normal per unit of each parameter.
        let nu = up[0] * au + up[1] * av;
        let nv = up[1] * au + up[2] * av;
        let bend = nu * au + nv * av;
        let sway = [
            third[0] + 3.0 * flat[0] * nu,
            third[1] + 2.0 * flat[1] * nu + flat[0] * nv,
            third[2] + 2.0 * flat[1] * nv + flat[2] * nu,
            third[3] + 3.0 * flat[2] * nv,
        ];

        // The parameters of the foot do not run evenly along the line. Their
        // speed differs from the mean by at most half of the largest change of
        // speed, which is what the lines of the parameters bend sideways within
        // the surface, and a little for the way in which the foot itself is
        // slowed down by the curvature.
        let high = self.chord.min(0.025 / bend);
        let slow = 1.0 / (1.0 - 0.5 * STEEP * bend * high);
        let mut far = self.far;
        let mut grow = [[0.0; 2]; 2];
        for _ in 0..4 {
            let [wu, wv] = far;
            let side = [
                flat[0] * wu + flat[1] * wv,
                flat[1] * wu + flat[2] * wv,
            ];
            let pull = |n: f64, a: f64, b: f64| {
                slow * STEEP * high * (2.0 * n + 0.5 * (au * a + av * b))
            };
            let slip = [
                pull(nu, sway[0] * wu + sway[1] * wv, sway[1] * wu + sway[2] * wv),
                pull(nv, sway[1] * wu + sway[2] * wv, sway[2] * wu + sway[3] * wv),
            ];
            let m = [au, av].map(|a| [0.5 * a * (side[0] + slip[0]), 0.5 * a * (side[1] + slip[1])]);
            // The same with the steps measured in units of the longest ones.
            let rows = [m[0][0] + m[0][1] * wv / wu, m[1][0] * wu / wv + m[1][1]];
            // The foot leaves the straight way in the parameters by at most a
            // quarter of what the speed is off, and must not get past the part
            // for which the bounds hold.
            let k = |i: usize| (0.3 / rows[i]).min(4.0 * MARGIN * self.h[i] / (rows[i] * far[i]));
            let k = k(0).min(k(1));
            if k >= 1.0 {
                // The inverse of one minus `m`, where `m` stands for the speed
                // along lines inside a triangle too. Their ends may be off the
                // straight way already, by half as much again.
                let [[a, b], [c, d]] = m.map(|r| r.map(|x| 1.5 * x));
                let det = (1.0 - a) * (1.0 - d) - b * c;
                grow = [[(1.0 - d) / det, b / det], [c / det, (1.0 - a) / det]];
                break;
            }
            far = far.map(|w| 0.95 * k * w);
        }
        let [[a, b], [c, d]] = grow;
        if !(a > 0.0) {
            return None;
        }
        let [s0, s1, s2, s3] = sway;
        let cube =
            |a: f64, c: f64| ((s0 * a + 3.0 * s1 * c) * a + 3.0 * s2 * c * c) * a + s3 * c * c * c;
        // The sway for one step of `(a, c)` and two of `(b, d)`, three times.
        let mix = |a: f64, c: f64, b: f64, d: f64| {
            3.0 * (s0 * a * b * b
                + s1 * (c * b * b + 2.0 * a * b * d)
                + s2 * (a * d * d + 2.0 * c * b * d)
                + s3 * c * d * d)
        };
        let [ju, jv] = jump;
        let out = Sure {
            sway: [cube(a, c), mix(b, d, a, c), mix(a, c, b, d), cube(b, d)],
            turn: [nu * a + nv * c, nu * b + nv * d],
            jump: [
                ju * a * a + jv * c * c,
                2.0 * (ju * a * b + jv * c * d),
                ju * b * b + jv * d * d,
            ],
            far,
            top: high,
            bend,
        };
        let sizes = out.sway.iter().chain(&out.turn).chain(&out.jump);
        sizes
            .chain(&out.far)
            .all(|x| x.is_finite())
            .then_some(out)
    }
}
