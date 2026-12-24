//! How fast the derivatives of a free-form surface can change, as a table over
//! the parameters of a face.
//!
//! The differences of the control points hold the derivatives of a patch in
//! their hull. The fourth ones are bounded in this way. The second ones are
//! known exactly at the corners of each cell of the table, and the fourth ones
//! tell how much they, and the third ones, can vary in between. So everything
//! here is a bound, and it gets close to the truth as the cells get small.
//!
//! Between patches the higher derivatives may jump. The table knows by how much.

use super::bend::Map;
use crate::geom::nurbs::{Hom, MAX_DEGREE, NurbsSurface, SurfaceD2};
use crate::math::vec::vec2;
use crate::math::{Vec2, Vec3, ln, sin_cos};
use std::f64::consts::{PI, TAU};

/// Number of orders of derivatives in the table, with the surface itself.
const ORDER: usize = 5;

/// Largest sizes of the derivatives in one cell of the table.
#[derive(Clone, Copy, Debug)]
pub struct Sure {
    /// By `xx`, `xy` and `yy`.
    pub two: [f64; 3],
    /// By `xxx`, `xxy`, `xyy` and `yyy`.
    pub three: [f64; 4],
    /// By `xxxx` and so on.
    pub four: [f64; 5],
    /// The second derivatives again, in the cells around it too.
    pub near: [f64; 3],
    /// Least size of these cells.
    pub room: [f64; 2],
    pub pole: Option<Pole>,
}

/// A side of a cell that is only one point. The derivatives along it are zero
/// there, and grow with the distance.
#[derive(Clone, Copy, Debug)]
pub struct Pole {
    /// Whether this is a line of constant `y`, and where.
    pub level: bool,
    pub at: f64,
    /// By how much the second, the third and the fourth derivative along the
    /// side grow at most for a step of 1 away from it. These numbers hold for
    /// the cells next to this one too.
    pub grow: [f64; 3],
}

impl Pole {
    fn both(a: &Option<Pole>, b: &Option<Pole>) -> Option<Pole> {
        let (a, b) = ((*a)?, (*b)?);
        (a.level == b.level && a.at == b.at).then(|| Pole {
            grow: std::array::from_fn(|k| a.grow[k].max(b.grow[k])),
            ..a
        })
    }

    /// The greatest distance from it in a triangle.
    fn far(&self, q: [Vec2; 3]) -> f64 {
        let far = q.map(|q| (if self.level { q.y } else { q.x } - self.at).abs());
        far[0].max(far[1]).max(far[2])
    }
}

impl Sure {
    /// The bounds in a triangle inside the cell, which are smaller near a pole.
    #[inline]
    pub fn within(&self, q: [Vec2; 3]) -> Sure {
        let mut b = *self;
        if let Some(p) = b.pole {
            let far = p.far(q);
            let k = 1 - p.level as usize;
            let [two, three, four] = p.grow.map(|g| g * far);
            b.two[2 * k] = b.two[2 * k].min(two);
            b.three[3 * k] = b.three[3 * k].min(three);
            b.four[4 * k] = b.four[4 * k].min(four);
            // The way back to the foot may lead twice as far from the pole.
            b.near[2 * k] = b.near[2 * k].min(2.0 * two);
            b.room[1 - k] = b.room[1 - k].min(far);
        }
        b
    }

    /// Bounds that hold in both cells.
    fn both(&self, o: &Sure) -> Sure {
        Sure {
            two: std::array::from_fn(|k| self.two[k].max(o.two[k])),
            three: std::array::from_fn(|k| self.three[k].max(o.three[k])),
            four: std::array::from_fn(|k| self.four[k].max(o.four[k])),
            near: std::array::from_fn(|k| self.near[k].max(o.near[k])),
            room: std::array::from_fn(|k| self.room[k].min(o.room[k])),
            pole: Pole::both(&self.pole, &o.pole),
        }
    }

    /// The same for a table whose new `x` is the old `y`.
    fn turned(&self) -> Sure {
        fn back<const N: usize>(a: [f64; N]) -> [f64; N] {
            std::array::from_fn(|k| a[N - 1 - k])
        }
        Sure {
            two: back(self.two),
            three: back(self.three),
            four: back(self.four),
            near: back(self.near),
            room: back(self.room),
            pole: self.pole.map(|p| Pole {
                level: !p.level,
                at: if p.level { p.at } else { -p.at },
                ..p
            }),
        }
    }
}

/// The jump of the second derivative across a line where patches meet.
#[derive(Clone, Copy, Debug)]
struct Jump {
    /// A part of it is this multiple of the first derivative.
    pull: f64,
    /// Bound of the size of the rest.
    rest: f64,
    /// By how much the rest grows at most for a step of 1 away from the low end
    /// of the line, and from the high end, should the surface be only one point
    /// there.
    grow: [f64; 2],
}

/// Nothing when the first derivative jumps.
type Kink = Option<Jump>;

/// The lines between cells that a triangle crosses, as far as derivatives jump
/// there. First those of constant `x`, then those of constant `y`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Crossed {
    /// Number of lines where the third derivative by `x`, or by `y`, jumps and
    /// nothing else.
    pub third: [f64; 2],
    /// Number of lines where lower ones jump, and the sum of these jumps: the
    /// multiple of the first derivative, and the rest.
    pub kinks: f64,
    pub kink: [[f64; 2]; 2],
}

/// Largest sizes of the derivatives of the polynomials of one patch, by the
/// number of times in `u` and in `v`.
#[derive(Clone, Copy, Default)]
struct Sizes {
    /// Of the point, seen from the middle of the patch and multiplied by the
    /// weight.
    xyz: [[f64; ORDER]; ORDER],
    /// Of the weight.
    w: [[f64; ORDER]; ORDER],
    /// The least weight, and the greatest.
    least: f64,
    most: f64,
}

impl Sizes {
    /// Bounds of the fourth derivatives when all weights are the same.
    fn four(&self) -> [f64; 5] {
        std::array::from_fn(|k| self.xyz[4 - k][k] / self.least)
    }
}

/// Differences of the control points of one patch, step by step.
#[derive(Default)]
struct Nets {
    from: Vec<Hom>,
    to: Vec<Hom>,
    keep: Vec<Hom>,
}

impl Nets {
    /// `net` has the degrees `d` and covers `h` in the parameters. With `more`
    /// one derivative of the next order is there too, four times by the first
    /// parameter, or by the second.
    fn sizes(&mut self, net: &[Hom], d: [usize; 2], h: [f64; 2], rational: bool, more: Option<usize>) -> Sizes {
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
        let last = more.map(|k| [4, 1][k]);
        let mut wide = d[0] + 1;
        for i in 0..ORDER {
            self.from.clear();
            self.from.extend_from_slice(&self.keep);
            let mut high = d[1] + 1;
            for j in 0..ORDER - i + (Some(i) == last) as usize {
                if i + j > 0 && (rational || i + j >= ORDER - 1) {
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

/// What happens at a line between two cells of the table.
#[derive(Clone)]
enum Line {
    Smooth,
    /// Only the third derivative across it jumps, and higher ones.
    Third,
    /// By cell along the line. Both numbers for the growth are that at the pole
    /// that the cell touches.
    Kinks(Vec<Kink>),
}

/// The table for the cells between the lines `xs` and `ys`.
pub struct Table {
    /// One entry for each pair of steps between lines that are not next to each
    /// other within rounding.
    at: Vec<Sure>,
    /// The number of the cell in the table for each step between lines.
    rank: [Vec<u16>; 2],
    /// The middle of each cell.
    mid: [Vec<f64>; 2],
    /// What happens at the low end of each cell.
    lines: [Vec<Line>; 2],
    closed: [bool; 2],
}

/// What the table is made from.
pub struct Source<'a> {
    pub srf: &'a NurbsSurface,
    pub map: Map,
    pub lines: [&'a [f64]; 2],
    pub closed: [bool; 2],
    pub jet: &'a dyn Fn(usize, usize) -> &'a SurfaceD2,
    /// The lines on which the surface is only one point: whether `y` is
    /// constant there, and where.
    pub poles: &'a [(bool, f64)],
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
        let rational = s.srf.is_rational();
        let (bu, bv) = s.srf.breaks();
        let (p, q) = s.srf.degrees();
        let mut nets = Nets::default();
        // The bounds of each patch are worked out when a cell in it asks first.
        let mu = bu.len() - 1;
        let mut known: Vec<Option<Sizes>> = vec![None; mu * (bv.len() - 1)];
        let span = |v: &[f64], x: f64| v.partition_point(|&b| b <= x).clamp(1, v.len() - 1) - 1;
        let mut at = Vec::with_capacity(n[0] * n[1]);
        let mut patch = Vec::with_capacity(n[0] * n[1]);
        for &b in &fy {
            for &a in &fx {
                let uv = |a: usize, b: usize| s.map.uv(vec2(s.lines[0][a], s.lines[1][b]));
                let (c, d) = (uv(a, b), uv(a + 1, b + 1));
                let (lo, hi) = (vec2(c.x.min(d.x), c.y.min(d.y)), vec2(c.x.max(d.x), c.y.max(d.y)));
                let mid = (lo + hi) * 0.5;
                let (iu, iv) = (span(bu, mid.x), span(bv, mid.y));
                let whole = known[iv * mu + iu].get_or_insert_with(|| {
                    let h = [bu[iu + 1] - bu[iu], bv[iv + 1] - bv[iv]];
                    nets.sizes(s.srf.patch(iu, iv).points, [p, q], h, rational, None)
                });
                let cell = Cell::new(s, a, b, hi - lo);
                let pole = s.poles.iter().find(|p| {
                    let (v, i) = if p.0 { (s.lines[1], b) } else { (s.lines[0], a) };
                    (v[i] - p.1).abs() < 1e-9 || (v[i + 1] - p.1).abs() < 1e-9
                });
                // The parameter of the surface that runs along the pole.
                let along = pole.map(|p| (p.0 == turn) as usize);
                let easy = along.is_none() && whole.most <= 1.5 * whole.least;
                let mut sure = if !rational && along.is_none() {
                    cell.sure(whole.four())
                } else if let Some(sure) = easy.then(|| cell.quotient(whole, along)).flatten() {
                    sure
                } else {
                    // Where the weights differ much the bounds are only good for
                    // small parts of a patch.
                    let jets = cell.jets.map(|j| j.map(|j| *j));
                    parts(s.srf, [iu, iv], lo, hi, &jets, &mut nets, along, 0)
                };
                if turn {
                    sure = sure.turned();
                }
                if let (Some(p), Some(&(level, at))) = (&mut sure.pole, pole) {
                    (p.level, p.at) = (level, at);
                }
                at.push(sure);
                patch.push(if turn { [iv, iu] } else { [iu, iv] });
            }
        }
        let size = |k: usize, i: usize| {
            let i = [&fx, &fy][k][i];
            s.lines[k][i + 1] - s.lines[k][i]
        };
        // The cells around each one.
        let near = |k: usize, i: usize| {
            let last = n[k] - 1;
            let before = if i > 0 { Some(i - 1) } else { s.closed[k].then_some(last) };
            let after = if i < last { Some(i + 1) } else { s.closed[k].then_some(0) };
            [before, Some(i), after].into_iter().flatten()
        };
        let mut near_poles = Vec::with_capacity(at.len());
        for j in 0..n[1] {
            for i in 0..n[0] {
                let (mut most, mut room) = ([0f64; 3], [f64::INFINITY; 2]);
                for b in near(1, j) {
                    for a in near(0, i) {
                        let two = at[b * n[0] + a].two;
                        most = std::array::from_fn(|k| most[k].max(two[k]));
                        room = [room[0].min(size(0, a)), room[1].min(size(1, b))];
                    }
                }
                let mut pole = at[j * n[0] + i].pole;
                if let Some(p) = pole {
                    let along = |k: usize| if p.level { at[j * n[0] + k].pole } else { at[k * n[0] + i].pole };
                    let there = if p.level { near(0, i) } else { near(1, j) };
                    pole = there.map(along).fold(pole, |a, b| Pole::both(&a, &b));
                }
                near_poles.push(pole);
                let here = &mut at[j * n[0] + i];
                (here.near, here.room) = (most, room);
            }
        }
        for (here, pole) in at.iter_mut().zip(near_poles) {
            here.pole = pole;
        }
        let joints = Joints::new(s.srf);
        let line = |k: usize, i: usize| {
            if i == 0 && !s.closed[k] {
                return Line::Smooth;
            }
            // A cell on each side, the first one along the line.
            let place = |i: usize, o: usize| if k == 0 { patch[o * n[0] + i] } else { patch[i * n[0] + o] };
            let before = place(if i > 0 { i } else { n[k] } - 1, 0)[k];
            let (here, axis) = (place(i, 0)[k], k ^ turn as usize);
            if i > 0 && here == before {
                return Line::Smooth;
            }
            match &joints.at[axis][here.max(before) * (i > 0) as usize] {
                Joint::Smooth => Line::Smooth,
                Joint::Third => Line::Third,
                Joint::Kinks(v) => {
                    let jump = |o: usize| {
                        let patch = place(i, o)[1 - k];
                        let pole = at[if k == 0 { o * n[0] } else { o }].pole;
                        let grow = match pole.filter(|p| p.level == (k == 0)) {
                            None => |_| f64::INFINITY,
                            Some(p) => {
                                let uv = s.map.uv(vec2(p.at, p.at));
                                let (x, v) = if axis == 0 { (uv.y, bv) } else { (uv.x, bu) };
                                if 2.0 * x < v[patch] + v[patch + 1] {
                                    |j: Jump| j.grow[0]
                                } else {
                                    |j: Jump| j.grow[1]
                                }
                            }
                        };
                        v[patch].map(|j| Jump {
                            grow: [grow(j); 2],
                            ..j
                        })
                    };
                    Line::Kinks((0..n[1 - k]).map(jump).collect())
                }
            }
        };
        let lines = [0, 1].map(|k| (0..n[k]).map(|i| line(k, i)).collect());
        let mid = [&fx, &fy];
        let mid = [0, 1].map(|k| {
            let v = s.lines[k];
            mid[k].iter().map(|&i| 0.5 * (v[i] + v[i + 1])).collect()
        });
        Table {
            at,
            rank: [rx, ry],
            mid,
            lines,
            closed: s.closed,
        }
    }

    /// The cell of the table for a step between two lines in each direction.
    #[inline]
    pub fn cell(&self, i: usize, j: usize) -> [u16; 2] {
        [self.rank[0][i], self.rank[1][j]]
    }

    #[inline]
    pub fn get(&self, [i, j]: [u16; 2]) -> &Sure {
        &self.at[j as usize * self.mid[0].len() + i as usize]
    }

    /// Bounds for the triangle between three places, which are given with their
    /// cells, and the lines that it crosses. Nothing when the first derivatives
    /// jump on the way.
    pub fn over(&self, c: [([u16; 2], Vec2); 3]) -> Option<(Sure, Crossed)> {
        // The range of cells in each direction. On a closed surface it may run
        // over the end.
        let n = [self.mid[0].len(), self.mid[1].len()];
        let range = [0, 1].map(|k| {
            let at = c.map(|(cell, q)| {
                let i = cell[k] as usize;
                if !self.closed[k] {
                    return i as i64;
                }
                let x = if k == 0 { q.x } else { q.y };
                i as i64 + n[k] as i64 * ((x - self.mid[k][i]) / TAU).round() as i64
            });
            let (lo, hi) = (at[0].min(at[1]).min(at[2]), at[0].max(at[1]).max(at[2]));
            (lo.rem_euclid(n[k] as i64) as usize, (hi - lo) as usize)
        });
        let cells = |k: usize| {
            let (from, more) = range[k];
            (0..=more.min(n[k] - 1)).map(move |i| (from + i) % n[k])
        };
        let mut sure: Option<Sure> = None;
        for j in cells(1) {
            for i in cells(0) {
                let one = &self.at[j * n[0] + i];
                sure = Some(sure.map_or(*one, |s| s.both(one)));
            }
        }
        let sure = sure?;
        let mut crossed = Crossed::default();
        for k in 0..2 {
            let (from, more) = range[k];
            for i in 1..=more {
                match &self.lines[k][(from + i) % n[k]] {
                    Line::Smooth => {}
                    Line::Third => crossed.third[k] += 1.0,
                    Line::Kinks(v) => {
                        let far = match sure.pole {
                            Some(p) if p.level == (k == 0) => p.far(c.map(|c| c.1)),
                            _ => f64::INFINITY,
                        };
                        let mut most = [0f64; 2];
                        for o in cells(1 - k) {
                            let one = v[o]?;
                            let rest = one.rest.min(one.grow[0] * far);
                            most = [most[0].max(one.pull), most[1].max(rest)];
                        }
                        crossed.kinks += 1.0;
                        crossed.kink[k][0] += most[0];
                        crossed.kink[k][1] += most[1];
                    }
                }
            }
        }
        Some((sure.within(c.map(|c| c.1)), crossed))
    }

    /// The same table for rows that run the other way: the new `x` is the old
    /// `y`, the new `y` is minus the old `x`.
    pub fn turned(&self) -> Table {
        let [nx, ny] = [self.mid[0].len(), self.mid[1].len()];
        let mut at = Vec::with_capacity(self.at.len());
        for i in (0..nx).rev() {
            at.extend((0..ny).map(|j| self.at[j * nx + i].turned()));
        }
        let last = nx as u16 - 1;
        // The low end of a cell was the high end, which is the low end of the
        // next one. The first cell on a surface that is not closed has none.
        let from_x = (0..nx).map(|i| self.lines[0][(nx - i) % nx].clone());
        let from_y = self.lines[1].iter().map(|l| match l {
            Line::Kinks(v) => Line::Kinks(v.iter().rev().copied().collect()),
            l => l.clone(),
        });
        Table {
            at,
            rank: [
                self.rank[1].clone(),
                self.rank[0].iter().rev().map(|r| last - r).collect(),
            ],
            mid: [self.mid[1].clone(), self.mid[0].iter().rev().map(|x| -x).collect()],
            lines: [from_y.collect(), from_x.collect()],
            closed: [self.closed[1], self.closed[0]],
        }
    }
}

/// One cell of the table while its bounds are worked out, in the parameters of
/// the surface.
struct Cell<'a> {
    /// The surface at the ends in `u`, then in `v`.
    jets: [[&'a SurfaceD2; 2]; 2],
    /// Size of the cell.
    h: Vec2,
}

impl<'a> Cell<'a> {
    /// The cell between the lines `a` and `b` and the next ones.
    fn new(s: &Source<'a>, a: usize, b: usize, h: Vec2) -> Cell<'a> {
        let at = |i: usize, j: usize| {
            let (i, j) = if s.map.turn { (j, i) } else { (i, j) };
            (s.jet)(a + i, b + j)
        };
        Cell {
            jets: [[at(0, 0), at(0, 1)], [at(1, 0), at(1, 1)]],
            h,
        }
    }

    /// The largest size of a derivative at the corners.
    fn top(&self, f: impl Fn(&SurfaceD2) -> Vec3) -> f64 {
        let all = self.jets.iter().flatten();
        all.map(|j| f(j).norm2()).fold(0.0, f64::max).sqrt()
    }

    /// Bounds of the third and the second derivatives for given ones of the
    /// fourth.
    ///
    /// A derivative is as far from its mean over a side of the cell as the next
    /// one allows on half the way, and that mean is known. A value between the
    /// corners is at most an eighth of the next but one off a straight line.
    fn lower(&self, four: &[f64; 5]) -> ([f64; 4], [f64; 3]) {
        let j = &self.jets;
        let (hu, hv) = (self.h.x, self.h.y);
        let u = |f: fn(&SurfaceD2) -> Vec3| {
            f(j[0][0]).dist2(f(j[1][0])).max(f(j[0][1]).dist2(f(j[1][1]))).sqrt() / hu
        };
        let v = |f: fn(&SurfaceD2) -> Vec3| {
            f(j[0][0]).dist2(f(j[0][1])).max(f(j[1][0]).dist2(f(j[1][1]))).sqrt() / hv
        };
        let more = |k: usize| 0.5 * (hu * four[k] + hv * four[k + 1]);
        let three = [
            u(|j| j.duu) + more(0),
            v(|j| j.duu).min(u(|j| j.duv)) + more(1),
            u(|j| j.dvv).min(v(|j| j.duv)) + more(2),
            v(|j| j.dvv) + more(3),
        ];
        let more = |k: usize| 0.125 * (hu * hu * four[k] + hv * hv * four[k + 2]);
        let two = [
            self.top(|j| j.duu) + more(0),
            self.top(|j| j.duv) + more(1),
            self.top(|j| j.dvv) + more(2),
        ];
        (three, two)
    }

    fn sure(&self, four: [f64; 5]) -> Sure {
        let (three, two) = self.lower(&four);
        Sure {
            two,
            three,
            four,
            near: two,
            room: [0.0; 2],
            pole: None,
        }
    }

    /// The same for a cell with a side that is one point, along which the
    /// parameter `along` runs.
    fn end(&self, four: [f64; 5], fifth: f64, along: Option<usize>) -> Sure {
        let sure = self.sure(four);
        let grow = |k: usize| [sure.three[1 + k], four[1 + 2 * k], fifth];
        Sure {
            pole: along.map(|k| Pole {
                level: k == 0,
                at: 0.0,
                grow: grow(k),
            }),
            ..sure
        }
    }

    /// The bounds for a rational surface. The fourth derivatives follow from the
    /// lower ones by the rule for quotients, and the lower ones from those and
    /// what is known at the corners. Nothing when the cell is too large for that.
    fn quotient(&self, s: &Sizes, along: Option<usize>) -> Option<Sure> {
        let i = 1.0 / s.least;
        let (hu, hv) = (self.h.x, self.h.y);
        let ends = [self.top(|j| j.du), self.top(|j| j.dv)];
        // The rule for the derivative that is taken `u` and `v` times, from
        // bounds of the lower ones.
        let rule = |lower: &[[f64; ORDER]; ORDER], u: usize, v: usize| {
            const CHOOSE: [[f64; ORDER]; ORDER] = [
                [1.0, 0.0, 0.0, 0.0, 0.0],
                [1.0, 1.0, 0.0, 0.0, 0.0],
                [1.0, 2.0, 1.0, 0.0, 0.0],
                [1.0, 3.0, 3.0, 1.0, 0.0],
                [1.0, 4.0, 6.0, 4.0, 1.0],
            ];
            let mut sum = s.xyz[u][v];
            for a in 0..=u {
                for b in (a == 0) as usize..=v {
                    sum += CHOOSE[u][a] * CHOOSE[v][b] * s.w[a][b] * lower[u - a][v - b];
                }
            }
            sum * i
        };
        let all = |t: &[f64; 5]| {
            let (three, two) = self.lower(t);
            let more = |k: usize| 0.125 * (hu * hu * three[k] + hv * hv * three[k + 2]);
            // By the number of times in `u` and in `v`.
            [
                [s.xyz[0][0], ends[1] + more(1), two[2], three[3], t[4]],
                [ends[0] + more(0), two[1], three[2], t[3], 0.0],
                [two[0], three[1], t[2], 0.0, 0.0],
                [three[0], t[1], 0.0, 0.0, 0.0],
                [t[0], 0.0, 0.0, 0.0, 0.0],
            ]
        };
        let next = |t: &[f64; 5]| -> [f64; 5] {
            let lower = all(t);
            std::array::from_fn(|v| rule(&lower, 4 - v, v))
        };
        // The bounds are linear in themselves with positive factors, `t <= b + M t`.
        // Whatever positive numbers this rule makes smaller are such a bound: then
        // the powers of `M` die away, and the sum of all of them is below.
        let mut t = next(&[0.0; 5]).map(|x| 1.2 * x + 1e-300);
        for _ in 0..12 {
            let to = next(&t);
            if (0..5).all(|k| to[k] <= t[k]) {
                let fifth = along.map_or(0.0, |k| if k == 0 { rule(&all(&to), 4, 1) } else { rule(&all(&to), 1, 4) });
                return Some(self.end(to, fifth, along));
            }
            t = std::array::from_fn(|k| (1.1 * to[k]).max(t[k]));
        }
        None
    }
}

/// Bounds for the part of a rational patch between `lo` and `hi`, from smaller
/// parts of it when it is too large.
fn parts(
    srf: &NurbsSurface,
    patch: [usize; 2],
    lo: Vec2,
    hi: Vec2,
    jets: &[[SurfaceD2; 2]; 2],
    nets: &mut Nets,
    along: Option<usize>,
    depth: u32,
) -> Sure {
    let (bu, bv) = srf.breaks();
    let part = |lo: f64, hi: f64, v: &[f64], i: usize| {
        let h = v[i + 1] - v[i];
        let at = |x: f64| ((x - v[i]) / h).clamp(0.0, 1.0);
        ((at(lo), at(hi)), (at(hi) - at(lo)) * h)
    };
    let (x, hu) = part(lo.x, hi.x, bu, patch[0]);
    let (y, hv) = part(lo.y, hi.y, bv, patch[1]);
    let cell = Cell {
        jets: [[&jets[0][0], &jets[0][1]], [&jets[1][0], &jets[1][1]]],
        h: hi - lo,
    };
    if !(hu > 0.0 && hv > 0.0) {
        return cell.sure([f64::INFINITY; 5]);
    }
    let (p, q) = srf.degrees();
    let rational = srf.is_rational();
    let sizes = nets.sizes(&srf.part(patch[0], patch[1], x, y), [p, q], [hu, hv], rational, along);
    if !rational {
        let fifth = along.map_or(0.0, |k| [sizes.xyz[4][1], sizes.xyz[1][4]][k] / sizes.least);
        return cell.end(sizes.four(), fifth, along);
    }
    if let Some(sure) = cell.quotient(&sizes, along) {
        return sure;
    }
    if depth == 4 {
        return cell.sure([f64::INFINITY; 5]);
    }
    // In halves along the side over which the surface goes further.
    let long = |f: fn(&SurfaceD2) -> Vec3| jets.iter().flatten().map(|j| f(j).norm()).fold(0.0, f64::max);
    let mid = (lo + hi) * 0.5;
    if long(|j| j.du) * hu >= long(|j| j.dv) * hv {
        let new = [srf.d2(mid.x, lo.y), srf.d2(mid.x, hi.y)];
        let a = parts(srf, patch, lo, vec2(mid.x, hi.y), &[jets[0], new], nets, along, depth + 1);
        a.both(&parts(srf, patch, vec2(mid.x, lo.y), hi, &[new, jets[1]], nets, along, depth + 1))
    } else {
        let new = [srf.d2(lo.x, mid.y), srf.d2(hi.x, mid.y)];
        let [[a, b], [c, d]] = *jets;
        let low = [[a, new[0]], [c, new[1]]];
        let high = [[new[0], b], [new[1], d]];
        let a = parts(srf, patch, lo, vec2(hi.x, mid.y), &low, nets, along, depth + 1);
        a.both(&parts(srf, patch, vec2(lo.x, mid.y), hi, &high, nets, along, depth + 1))
    }
}

/// How the patches of a surface meet.
enum Joint {
    Smooth,
    /// Only the third derivative across it jumps, and higher ones.
    Third,
    /// By patch along the joint.
    Kinks(Vec<Kink>),
}

/// The joints by direction. The seam of a closed direction comes first.
struct Joints {
    at: [Vec<Joint>; 2],
}

impl Joints {
    fn new(srf: &NurbsSurface) -> Joints {
        let breaks = srf.breaks();
        let (p, q) = srf.degrees();
        let (ku, kv) = srf.knots();
        let one = |k: usize| {
            let (knots, breaks, other) = [(ku, breaks.0, breaks.1), (kv, breaks.1, breaks.0)][k];
            let closed = [srf.closed_u(), srf.closed_v()][k];
            let n = breaks.len() - 1;
            let kinks = |i: usize| {
                let along = |j: usize| leap(srf, k, [(i + n - 1) % n, i], j);
                Joint::Kinks((0..other.len() - 1).map(along).collect())
            };
            let joint = |i: usize| {
                // The derivatives up to this one do not jump.
                let smooth = [p, q][k] as i64 - knots.iter().filter(|&&x| x == breaks[i]).count() as i64;
                match (i, smooth) {
                    (0, _) if closed => kinks(0),
                    (0, _) | (_, 3..) => Joint::Smooth,
                    (_, 2) => Joint::Third,
                    _ => kinks(i),
                }
            };
            (0..n).map(joint).collect()
        };
        Joints { at: [one(0), one(1)] }
    }
}

/// Compares the patches `i` in the direction `k` where they meet, over the
/// patch `j` in the other direction.
///
/// Along the joint the parts of the jump are polynomials after they have been
/// multiplied by a power of the weight. A polynomial that is known at as many
/// places as it has coefficients, close together towards the ends, is nowhere
/// much larger than at these places.
fn leap(srf: &NurbsSurface, k: usize, i: [usize; 2], j: usize) -> Kink {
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
        return Some(Jump {
            pull: 0.0,
            rest: 0.0,
            grow: [0.0; 2],
        });
    }

    // The largest of the degrees of the polynomials below is `3 q`.
    let n = 3 * q + 1;
    let spread = 1.0 + 2.0 / PI * ln(n as f64);
    let least = (0..=q).map(|d| at(b.points, 0, d)[3]).fold(f64::INFINITY, f64::min);
    let line = |s: &[Hom], c: usize, y: f64| -> Hom {
        let mut net = [[0.0; 4]; MAX_DEGREE + 1];
        for (d, x) in net.iter_mut().take(q + 1).enumerate() {
            *x = at(s, c, d);
        }
        for m in (1..=q).rev() {
            for d in 0..m {
                net[d] = std::array::from_fn(|c| net[d][c] + (net[d + 1][c] - net[d][c]) * y);
            }
        }
        net[0]
    };
    let v3 = |h: &Hom| Vec3::new(h[0], h[1], h[2]);
    // Both derivatives at every place, and what the weight there does to a
    // polynomial that is to be bounded.
    let mut seen = Vec::with_capacity(n);
    let f = (p * (p - 1)) as f64;
    for m in 0..n {
        let y = 0.5 - 0.5 * sin_cos(PI * (m as f64 + 0.5) / n as f64).1;
        let h = line(b.points, 0, y);
        let w = 1.0 / h[3];
        let s = v3(&h) * w;
        // The derivatives on one side, from the next two rows of points there.
        let second = |x: Hom, z: Hom, h1: f64| {
            let d: Hom = std::array::from_fn(|c| p as f64 * (x[c] - h[c]) / h1);
            let dd: Hom = std::array::from_fn(|c| f * (z[c] - 2.0 * x[c] + h[c]) / (h1 * h1));
            let ds = (v3(&d) - s * d[3]) * w;
            (ds, (v3(&dd) - ds * (2.0 * d[3]) - s * dd[3]) * w)
        };
        let (ds, right) = second(line(b.points, 1, y), line(b.points, 2, y), hb);
        let (_, left) = second(line(a.points, p - 1, y), line(a.points, p - 2, y), -ha);
        let more = h[3] / least;
        seen.push((ds, right - left, more * more * more, y));
    }
    // Where parts of the same curve meet the second derivatives often differ by
    // a multiple of the first one, which only says how fast the parameter runs.
    let sum = |f: &dyn Fn(&(Vec3, Vec3, f64, f64)) -> f64| seen.iter().map(f).sum::<f64>();
    let pull = sum(&|s| s.0.dot(s.1)) / sum(&|s| s.0.norm2()).max(1e-300);
    // Where the rest is zero at an end it can be divided by the distance from
    // there, and is still a polynomial.
    let most = |by: &dyn Fn(f64) -> f64| {
        let rest = seen.iter().map(|s| s.2 * (s.1 - s.0 * pull).norm() / by(s.3));
        spread * rest.fold(0.0, f64::max)
    };
    let along = size([a.v, a.u]);
    Some(Jump {
        pull: pull.abs(),
        rest: most(&|_| 1.0),
        grow: [most(&|y| y * along), most(&|y| (1.0 - y) * along)],
    })
}
