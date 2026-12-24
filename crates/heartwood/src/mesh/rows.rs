//! Points in rows over a free-form face, and the strips of triangles between
//! neighbouring rows.
//!
//! The rows lie at levels of constant `y` that are as far apart as the surface
//! allows there, and each row has its own points, as far apart along `x` as the
//! surface allows at each place. Whatever part of a strip comes near the
//! boundary of the face, or does not follow the surface closely enough, is left
//! out. The outline of what is left out is returned, to be filled in another
//! way.

use super::bend::{Bend, Bends};
use super::cut::{Corner, Loop};
use super::face::around;
use super::over::{Arch, Look, Spot, outward, tilted};
use super::refine::{largest, peak};
use super::triangulate::orient2d;
use crate::geom::nurbs::NurbsSurface;
use crate::math::vec::vec2;
use crate::math::{Point, Vec2, Vec3, angle_diff};
use std::f64::consts::TAU;

pub const NONE: u32 = u32::MAX;

/// How far points may be apart.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Largest height of the surface over a triangle.
    pub height: f64,
    /// Squared length that two steps square to each other may have together, as
    /// measured by [`Bend`].
    pub reach2: f64,
    /// Largest turn of the normal over a step.
    pub angle: f64,
    /// Nothing bends along one direction, so points inside are of no use.
    pub straight: bool,
}

impl Limits {
    /// Number of steps per unit of `x` in a row, when the next rows are at the
    /// distance `gap`.
    fn along(&self, b: &Bend, gap: f64) -> f64 {
        let left = (self.reach2 - b.across() * gap * gap).max(0.25 * self.reach2);
        let bend = (b.xx / left).sqrt().max(b.turn_x.sqrt() / self.angle);
        if gap <= 0.0 {
            return bend;
        }
        // Chords of a row must stay clear of the next one.
        bend.max((b.side_x / (2.0 * gap)).sqrt())
    }
}

/// A density over a line, linear between the places `at` where it is known.
#[derive(Clone, Copy)]
struct Graded<'a> {
    at: &'a [f64],
    d: &'a [f64],
    /// The integral of the density up to each place.
    sum: &'a [f64],
    closed: bool,
}

/// Evens out a density so that steps do not grow faster than the distance over
/// which they do, then fills in its integral. Where a line is there twice the
/// surface changes at once, and so may the steps.
fn settle(at: &[f64], d: &mut [f64], sum: &mut [f64], closed: bool) {
    let n = at.len();
    let tiny = 1e-6 * (at[n - 1] - at[0]);
    let near = |d: &mut [f64], i: usize, j: usize| {
        let far = (at[i] - at[j]).abs();
        if far > tiny {
            d[i] = d[i].max(d[j] / (1.0 + far * d[j]));
        }
    };
    for _ in 0..1 + closed as usize {
        if closed {
            let m = d[0].max(d[n - 1]);
            (d[0], d[n - 1]) = (m, m);
        }
        (1..n).for_each(|i| near(d, i, i - 1));
        (1..n).rev().for_each(|i| near(d, i - 1, i));
    }
    sum[0] = 0.0;
    for i in 1..n {
        sum[i] = sum[i - 1] + 0.5 * (d[i] + d[i - 1]) * (at[i] - at[i - 1]);
    }
}

impl Graded<'_> {
    fn total(&self) -> f64 {
        self.sum[self.sum.len() - 1]
    }
    fn cell(&self, x: f64) -> (usize, f64) {
        let i = self.at.partition_point(|&a| a <= x);
        let i = i.clamp(1, self.at.len() - 1) - 1;
        (i, x - self.at[i])
    }
    /// Whole turns in `x`, and the rest.
    fn turns(&self, x: f64) -> (f64, f64) {
        if !self.closed {
            return (0.0, x);
        }
        let k = ((x - self.at[0]) / TAU).floor();
        (k, x - k * TAU)
    }
    fn density(&self, x: f64) -> f64 {
        let (i, h) = self.cell(self.turns(x).1);
        let w = (h / (self.at[i + 1] - self.at[i])).clamp(0.0, 1.0);
        self.d[i] + (self.d[i + 1] - self.d[i]) * w
    }
    /// Number of steps up to `x`.
    fn upto(&self, x: f64) -> f64 {
        let (k, x) = self.turns(x);
        let (i, h) = self.cell(x);
        let w = self.at[i + 1] - self.at[i];
        let h = h.clamp(0.0, w);
        let slope = (self.d[i + 1] - self.d[i]) / w;
        k * self.total() + self.sum[i] + h * (self.d[i] + 0.5 * slope * h)
    }
    /// Where a number of steps ends, the opposite of `upto`.
    fn place(&self, s: f64) -> f64 {
        let total = self.total();
        let k = if self.closed {
            (s / total).floor()
        } else {
            0.0
        };
        let s = s - k * total;
        let i = self.sum.partition_point(|&a| a <= s);
        let i = i.clamp(1, self.sum.len() - 1) - 1;
        let w = self.at[i + 1] - self.at[i];
        let (d, slope) = (self.d[i], (self.d[i + 1] - self.d[i]) / w);
        let s = s - self.sum[i];
        let h = 2.0 * s / (d + (d * d + 2.0 * slope * s).max(0.0).sqrt()).max(1e-300);
        k * TAU + self.at[i] + h.clamp(0.0, w)
    }
}

/// How far apart rows may be, and how many points that takes in all.
pub struct Levels {
    d: Vec<f64>,
    sum: Vec<f64>,
    pub points: f64,
}

impl Levels {
    pub fn new(b: &Bends, lim: &Limits, closed: bool) -> Levels {
        let (nx, ny) = (b.xs.len(), b.ys.len());
        let (mut d, mut cost) = (vec![0.0; ny], vec![0.0; ny]);
        for j in 0..ny {
            let (mut across, mut turn) = (0f64, 0f64);
            for i in 0..nx {
                across = across.max(b.node(i, j).across());
                turn = turn.max(b.node(i, j).turn_y);
            }
            // Closer rows allow longer steps along them. Take what needs the
            // fewest points.
            let widest = (lim.reach2 / across.max(1e-300)).sqrt();
            let mut most = lim.angle / turn.sqrt().max(1e-300);
            // Edges from row to row must stay clear of their neighbours too.
            for i in 0..nx {
                let n = b.node(i, j);
                let gap = most.min(0.7 * widest);
                if n.side_y * gap * gap * lim.along(n, gap) > 2.0 {
                    most = (2.0 / (n.side_y * lim.along(n, gap))).sqrt();
                }
            }
            let mut best = (f64::INFINITY, 0.0);
            for k in [0.5, 0.58, 0.66, 0.74, 0.82, 0.9] {
                let gap = (widest * k).min(most);
                let mut sum = 0.0;
                let mut last = 0.0;
                for i in 0..nx {
                    let now = lim.along(b.node(i, j), gap);
                    if i > 0 {
                        sum += 0.5 * (now + last) * (b.xs[i] - b.xs[i - 1]);
                    }
                    last = now;
                }
                let c = sum.max(1.0) / gap;
                if c < best.0 {
                    best = (c, 1.0 / gap);
                }
            }
            (cost[j], d[j]) = (best.0, best.1);
        }
        let points = (1..ny)
            .map(|j| 0.5 * (cost[j] + cost[j - 1]) * (b.ys[j] - b.ys[j - 1]))
            .sum();
        let mut sum = vec![0.0; ny];
        settle(&b.ys, &mut d, &mut sum, closed);
        Levels { d, sum, points }
    }

    fn graded<'a>(&'a self, b: &'a Bends, closed: bool) -> Graded<'a> {
        Graded {
            at: &b.ys,
            d: &self.d,
            sum: &self.sum,
            closed,
        }
    }

    /// The distance of rows at the height `y`.
    pub fn gap(&self, b: &Bends, closed: bool, y: f64) -> f64 {
        1.0 / self.graded(b, closed).density(y).max(1e-300)
    }

    /// Levels strictly between `y0` and `y1`, at least `least - 1` of them.
    pub fn between(&self, b: &Bends, closed: bool, y0: f64, y1: f64, least: usize) -> Vec<f64> {
        let g = self.graded(b, closed);
        let (a, z) = (g.upto(y0), g.upto(y1));
        let n = ((z - a - 1e-9).ceil() as usize).max(least).max(1);
        let at = |k: usize| g.place(a + (z - a) * k as f64 / n as f64);
        (1..n).map(at).collect()
    }

    /// Levels all round a surface that closes in `y`.
    pub fn round(&self, b: &Bends) -> Vec<f64> {
        let g = self.graded(b, true);
        let n = ((g.total() - 1e-9).ceil() as usize).max(3);
        (0..n)
            .map(|k| g.place(g.total() * k as f64 / n as f64))
            .collect()
    }
}

/// A point of a row, and the edge from it to the next one.
#[derive(Clone, Copy, Debug)]
pub struct Pt {
    pub q: Vec2,
    pub spot: Spot,
    /// Heights of the surface over the edge.
    arch: Arch,
    /// The cell of the table of bends that holds it.
    pub cell: [u16; 2],
    /// The corner for a point on the boundary.
    pub corner: u32,
    /// The point after this one on the outline of the part that is left out.
    next: u32,
    /// Which sides of the edge are covered.
    sides: u8,
    banned: bool,
}

const ABOVE: u8 = 1;
const BELOW: u8 = 2;

#[derive(Clone, Copy, Debug)]
struct Row {
    /// Lowest and highest point. The same number except for a boundary.
    lo: f64,
    hi: f64,
    from: usize,
    to: usize,
    /// The points go all the way round.
    full: bool,
    /// For the points of a boundary loop, the side that is outside the face.
    beyond: u8,
}

impl Row {
    fn is_edge(&self) -> bool {
        self.beyond != 0
    }
}

/// One triangle of a strip, after the one to its left.
#[derive(Clone, Copy, Debug)]
pub struct Tri {
    pub v: [u32; 3],
    /// It has its edge along the row above, not along the one below.
    up: bool,
    pub keep: bool,
    /// It looks about the same way as the surface.
    flat: bool,
}

/// Triangles that follow each other from left to right.
#[derive(Clone, Copy, Debug)]
struct Section {
    from: usize,
    to: usize,
    ring: bool,
}

/// A row that is a loop of the boundary, the upper or the lower one.
pub struct EdgeRow {
    pub points: std::ops::Range<usize>,
    pub high: bool,
}

/// What the rows of a face depend on.
pub struct Plan<'a> {
    pub look: Look<'a>,
    /// The surface with its first parameter along the rows. Many points that
    /// share the second one are quick to evaluate.
    pub along: &'a NurbsSurface,
    pub lim: Limits,
    pub closed: [bool; 2],
    /// The rows go all the way round in `y` as well.
    pub round: bool,
    /// Whether the first and the last row are there to keep a pole apart from
    /// the boundary.
    pub poles: [bool; 2],
    /// The lowest `y` on a surface that closes in `y`.
    pub base: f64,
}

impl Plan<'_> {
    fn unsure(&self, a: &Pt, b: &Pt) -> usize {
        if self.lim.straight {
            return 0;
        }
        self.look.unsure(a.cell, b.cell)
    }

    /// Heights over the edge between two points at the parameters `q` and `r`,
    /// and whether the edge is too long to tell them from its ends.
    fn over(&self, (a, q): (&Pt, Vec2), (b, r): (&Pt, Vec2)) -> (Arch, bool) {
        let n = self.unsure(a, b);
        let doubt = if self.lim.straight || n > 0 {
            0.0
        } else {
            self.look.doubt(a.cell, b.cell, r - q).0
        };
        let limit = self.lim.height;
        let out = self.look.over((&a.spot, q), (&b.spot, r), n, doubt, limit);
        (out, n > 0)
    }
}

#[derive(Default)]
pub struct Rows {
    rows: Vec<Row>,
    pub pts: Vec<Pt>,
    pub tris: Vec<Tri>,
    sections: Vec<Section>,
    /// Densities along each row, and their integrals.
    d: Vec<f64>,
    sum: Vec<f64>,
}

/// Where a boundary passes through a row, or too close to it.
#[derive(Clone, Copy)]
struct Mark {
    row: u32,
    lo: f64,
    hi: f64,
}

/// Where a boundary crosses a row.
#[derive(Clone, Copy)]
struct Cross {
    row: u32,
    x: f64,
    /// The boundary runs downwards, so that the face is on the right.
    down: bool,
}

/// The entries for one row of a list that is sorted by rows.
fn of<T>(list: &[T], row: usize, key: impl Fn(&T) -> u32) -> &[T] {
    let from = list.partition_point(|m| (key(m) as usize) < row);
    let n = list[from..].partition_point(|m| key(m) as usize == row);
    &list[from..from + n]
}

impl Rows {
    /// Lays out the rows between the loops `low` and `high`, which run once
    /// around the surface and are used as rows themselves, at the given levels.
    /// `inside` says whether a level that meets no boundary is inside the face.
    pub fn new(
        plan: &Plan,
        levels: &[f64],
        low: Option<(&Loop, &[Spot])>,
        high: Option<(&Loop, &[Spot])>,
        loops: &[Loop],
        inside: impl Fn(f64) -> bool,
    ) -> Rows {
        let mut s = Rows::default();
        let nx = plan.look.bends.xs.len();
        let blank = |y: f64| Row {
            lo: y,
            hi: y,
            from: 0,
            to: 0,
            full: false,
            beyond: 0,
        };
        let ring = |l: &Loop, beyond: u8| {
            let (lo, hi) = super::face::heights(l);
            Row {
                hi,
                beyond,
                ..blank(lo)
            }
        };
        s.rows.extend(low.map(|l| ring(l.0, BELOW)));
        s.rows.extend(levels.iter().map(|&y| blank(y)));
        s.rows.extend(high.map(|l| ring(l.0, ABOVE)));
        let n = s.rows.len();
        s.densities(plan);
        let (marks, bars, crossings) = s.meet(plan, loops);

        let (mut xs, mut cuts) = (Vec::new(), Vec::new());
        let mut work = Eval::default();
        for r in 0..n {
            s.rows[r].from = s.pts.len();
            let ring = match s.rows[r].beyond {
                BELOW => low,
                ABOVE => high,
                _ => None,
            };
            if let Some((l, spots)) = ring {
                s.edge_row(plan, l, spots, s.rows[r].beyond == ABOVE);
                s.rows[r].full = true;
            } else {
                let y = s.rows[r].lo;
                let cross = of(&crossings, r, |c| c.row);
                let full = s.places(plan, r, cross, || inside(y), &mut xs);
                merge(plan, &[of(&marks, r, |m| m.row)], &mut cuts);
                if !cuts.is_empty() {
                    xs.retain(|x| {
                        let i = cuts.partition_point(|c| c.0 <= *x);
                        i == 0 || cuts[i - 1].1 < *x
                    });
                }
                s.rows[r].full = full && cuts.is_empty();
                work.row(plan, y, &xs, &mut s.pts);
            }
            s.rows[r].to = s.pts.len();
            s.arches(plan, r);
            // Steps that turn out too long get more points. Two rounds are
            // enough for nearly all of them, and the rest is left to others.
            for _ in 0..2 {
                if ring.is_some() || !s.divide(plan, r, &cuts, &mut xs) {
                    break;
                }
                let (from, y) = (s.rows[r].from, s.rows[r].lo);
                s.pts.truncate(from);
                work.row(plan, y, &xs, &mut s.pts);
                s.rows[r].to = s.pts.len();
                s.arches(plan, r);
            }
        }

        let (mut a, mut b) = (Vec::new(), Vec::new());
        let strips = if plan.round { n } else { n.max(1) - 1 };
        s.tris.reserve(2 * s.pts.len());
        for r in 0..strips {
            let t = (r + 1) % n;
            let (low, high) = (s.rows[r], s.rows[t]);
            if low.from == low.to || high.from == high.to {
                continue;
            }
            let near = [
                of(&bars, r, |m| m.row),
                of(&marks, r, |m| m.row),
                of(&marks, t, |m| m.row),
            ];
            merge(plan, &near, &mut cuts);
            if cuts.is_empty() && low.full && high.full {
                s.ring(plan, low, high, &mut a, &mut b);
                continue;
            }
            let first = cuts.first().copied();
            for k in 0..=cuts.len() {
                // From the end of one obstacle to the start of the next.
                let from = match k {
                    0 if plan.closed[0] => continue,
                    0 => f64::NEG_INFINITY,
                    k => cuts[k - 1].1,
                };
                let to = match (cuts.get(k), first) {
                    (Some(c), _) => c.0,
                    // An obstacle on the seam is listed at both ends.
                    (None, Some(f)) if plan.closed[0] => {
                        if f.0 < plan.look.bends.xs[0] {
                            continue;
                        }
                        f.0 + TAU
                    }
                    _ => f64::INFINITY,
                };
                s.span(plan, low, from, to, &mut a);
                s.span(plan, high, from, to, &mut b);
                s.stitch(plan, &a, &b, false, low.is_edge() || high.is_edge());
            }
        }
        debug_assert_eq!(s.d.len(), n * nx);
        s
    }

    /// Works out the heights over the steps of a row.
    fn arches(&mut self, plan: &Plan, r: usize) {
        let row = self.rows[r];
        for i in row.from..row.to {
            let (j, turn) = if i + 1 < row.to {
                (i + 1, 0.0)
            } else {
                (row.from, TAU)
            };
            let (a, b) = (&self.pts[i], &self.pts[j]);
            let to = b.q + vec2(turn, 0.0);
            self.pts[i].arch = plan.over((a, a.q), (b, to)).0;
        }
    }

    /// Lists the places of the points of a row again, with more of them where
    /// the surface is too high over a step. Returns whether there are more.
    fn divide(&self, plan: &Plan, r: usize, cuts: &[(f64, f64)], xs: &mut Vec<f64>) -> bool {
        let row = self.rows[r];
        let limit = plan.lim.height;
        let high = |p: &Pt| p.arch.most > 1.0001 * limit;
        let pts = &self.pts[row.from..row.to];
        if plan.lim.straight || !pts.iter().any(high) {
            return false;
        }
        xs.clear();
        let mut more = false;
        for (i, p) in pts.iter().enumerate() {
            xs.push(p.q.x);
            let to = match pts.get(i + 1) {
                Some(b) => b.q.x,
                None if row.full && plan.closed[0] => pts[0].q.x + TAU,
                None => continue,
            };
            // No points where the boundary is close, and none in a step that
            // passes over a stretch outside the face.
            let clear = !cuts.iter().any(|c| c.0 < to && c.1 > p.q.x);
            if high(p) && clear && to > p.q.x {
                let n = (p.arch.most / limit).sqrt().ceil().min(4.0);
                xs.extend((1..n as usize).map(|k| p.q.x + (to - p.q.x) * k as f64 / n));
                more = true;
            }
        }
        more
    }

    fn graded<'a>(&'a self, plan: &'a Plan, r: usize) -> Graded<'a> {
        let nx = plan.look.bends.xs.len();
        Graded {
            at: &plan.look.bends.xs,
            d: &self.d[r * nx..][..nx],
            sum: &self.sum[r * nx..][..nx],
            closed: plan.closed[0],
        }
    }

    /// Works out how close together the points of each row have to be.
    fn densities(&mut self, plan: &Plan) {
        let (b, n) = (plan.look.bends, self.rows.len());
        let nx = b.xs.len();
        self.d.reserve(n * nx);
        self.sum.resize(n * nx, 0.0);
        let mut widest = Vec::new();
        if plan.lim.straight {
            // Rows are joined along the straight lines, so all of them need as
            // many points as the one that needs most.
            widest = (0..nx)
                .map(|i| {
                    let d = (0..b.ys.len()).map(|j| plan.lim.along(b.node(i, j), 0.0));
                    d.fold(0.0, f64::max)
                })
                .collect();
        }
        for r in 0..n {
            let y = 0.5 * (self.rows[r].lo + self.rows[r].hi);
            let to = |k: usize, turn: f64| (self.rows[k].lo + turn - y).abs();
            let below = match r {
                0 if plan.round => to(n - 1, -TAU),
                0 => 0.0,
                r => (y - self.rows[r - 1].hi).max(0.0),
            };
            let above = match r + 1 {
                k if k < n => to(k, 0.0),
                _ if plan.round => to(0, TAU),
                _ => 0.0,
            };
            if plan.lim.straight {
                self.d.extend_from_slice(&widest);
            } else {
                let gap = below.max(above);
                b.row(y, |b| self.d.push(plan.lim.along(&b, gap)));
            }
            let at = r * nx..(r + 1) * nx;
            settle(
                &b.xs,
                &mut self.d[at.clone()],
                &mut self.sum[at],
                plan.closed[0],
            );
        }
    }

    /// Finds the places where loops come near rows, where they pass through the
    /// strips above rows, and where they cross rows, each sorted by rows.
    fn meet(&self, plan: &Plan, loops: &[Loop]) -> (Vec<Mark>, Vec<Mark>, Vec<Cross>) {
        let (mut marks, mut bars, mut crossings) = (Vec::new(), Vec::new(), Vec::new());
        let n = self.rows.len();
        if n == 0 {
            return (marks, bars, crossings);
        }
        let ys: Vec<f64> = self.rows.iter().map(|r| 0.5 * (r.lo + r.hi)).collect();
        // Height of the strip above each row.
        let gaps: Vec<f64> = (0..n)
            .map(|r| match ys.get(r + 1) {
                Some(y) => y - ys[r],
                None if plan.round => ys[0] + TAU - ys[r],
                None => 0.0,
            })
            .collect();
        let mut margin: Vec<f64> = (0..n)
            .map(|r| 0.4 * gaps[r].max(gaps[(r + n - 1) % n]))
            .collect();
        // The row next to a pole lies beyond the boundary and has to go all the
        // way round, however close the two are.
        for (r, low) in [(0, true), (n - 1, false)] {
            if plan.poles[!low as usize] && !self.rows[r].is_edge() {
                let to = |c: &Corner| if low { c.q.y - ys[r] } else { ys[r] - c.q.y };
                let room = loops.iter().flatten().map(to).fold(f64::INFINITY, f64::min);
                if room > 0.0 {
                    margin[r] = margin[r].min(0.5 * room);
                }
            }
        }
        let most = margin.iter().fold(0.0, |a: f64, &b| a.max(b));
        let x0 = plan.look.bends.xs[0];
        let home = |x: f64| {
            if plan.closed[0] {
                x0 + around(x - x0)
            } else {
                x
            }
        };
        for l in loops {
            for i in 0..l.len() {
                let (p, q) = (l[i].q, l[(i + 1) % l.len()].q);
                let way = |k: usize, d: f64| {
                    if plan.closed[k] {
                        angle_diff(d, 0.0)
                    } else {
                        d
                    }
                };
                let d = vec2(way(0, q.x - p.x), way(1, q.y - p.y));
                let y = if plan.closed[1] {
                    plan.base + around(p.y - plan.base)
                } else {
                    p.y
                };
                let turns: &[f64] = if plan.closed[1] {
                    &[-TAU, 0.0, TAU]
                } else {
                    &[0.0]
                };
                for turn in turns {
                    let p = vec2(p.x, y + turn);
                    let (lo, hi) = (p.y.min(p.y + d.y), p.y.max(p.y + d.y));
                    // The part between two heights.
                    let clip = |a: f64, b: f64| {
                        if d.y == 0.0 {
                            return (p.x.min(p.x + d.x), p.x.max(p.x + d.x));
                        }
                        let at = |y: f64| p.x + d.x * ((y - p.y) / d.y).clamp(0.0, 1.0);
                        let (a, b) = (at(a), at(b));
                        (a.min(b), a.max(b))
                    };
                    let first = ys.partition_point(|&y| y < lo - most);
                    for r in first.saturating_sub(2)..n {
                        if ys[r] > hi + most && self.rows[r].lo > hi {
                            break;
                        }
                        let step = 1.0 / self.graded(plan, r).density(p.x).max(1e-300);
                        let note = |list: &mut Vec<Mark>, (a, b): (f64, f64), m: f64| {
                            let m = m.min(1.0);
                            let lo = home(a - m);
                            list.push(Mark {
                                row: r as u32,
                                lo,
                                hi: lo + (b - a) + 2.0 * m,
                            });
                        };
                        let row = self.rows[r];
                        if !row.is_edge() && lo <= ys[r] + margin[r] && hi >= ys[r] - margin[r] {
                            let part = clip(ys[r] - margin[r], ys[r] + margin[r]);
                            note(&mut marks, part, 0.4 * step);
                        }
                        if !row.is_edge() && (p.y < ys[r]) != (p.y + d.y < ys[r]) {
                            crossings.push(Cross {
                                row: r as u32,
                                x: home(p.x + d.x * (ys[r] - p.y) / d.y),
                                down: d.y < 0.0,
                            });
                        }
                        let top = match self.rows.get(r + 1) {
                            Some(t) => t.hi,
                            None if plan.round => ys[0] + TAU,
                            None => continue,
                        };
                        if lo <= top && hi >= row.lo {
                            note(&mut bars, clip(row.lo, top), 0.15 * step);
                        }
                    }
                }
            }
        }
        let by_place = |a: &Mark, b: &Mark| a.row.cmp(&b.row).then(a.lo.total_cmp(&b.lo));
        marks.sort_unstable_by(by_place);
        bars.sort_unstable_by(by_place);
        crossings.sort_unstable_by(|a, b| a.row.cmp(&b.row).then(a.x.total_cmp(&b.x)));
        (marks, bars, crossings)
    }

    /// The points of a row inside the face, in rising order. Returns whether
    /// they go all the way round.
    fn places(
        &self,
        plan: &Plan,
        r: usize,
        cross: &[Cross],
        inside: impl Fn() -> bool,
        xs: &mut Vec<f64>,
    ) -> bool {
        xs.clear();
        let g = self.graded(plan, r);
        let total = g.total();
        if cross.is_empty() {
            if !plan.closed[0] || !inside() {
                return false;
            }
            let n = ((total - 1e-9).ceil() as usize).max(3);
            // Every other row is moved by half a step, which gives triangles
            // with more even sides.
            let from = if r % 2 == 1 { 0.5 } else { 0.0 };
            xs.extend((0..n).map(|k| g.place(total * (k as f64 + from) / n as f64)));
            return true;
        }
        let end = plan.look.bends.xs[0] + TAU;
        for (i, c) in cross.iter().enumerate() {
            if !c.down {
                continue;
            }
            let (to, turn) = match cross.get(i + 1) {
                Some(t) => (t, 0.0),
                None if plan.closed[0] => (&cross[0], TAU),
                None => break,
            };
            if to.down {
                continue;
            }
            let (a, b) = (g.upto(c.x), g.upto(to.x + turn));
            let n = (b - a - 1e-9).ceil().max(1.0) as usize;
            for k in 1..n {
                let x = g.place(a + (b - a) * k as f64 / n as f64);
                xs.push(if plan.closed[0] && x >= end {
                    x - TAU
                } else {
                    x
                });
            }
            if turn > 0.0 {
                xs.sort_unstable_by(f64::total_cmp);
            }
        }
        false
    }

    /// A row from the points of a loop. `back` when the loop runs towards
    /// smaller `x`.
    fn edge_row(&mut self, plan: &Plan, l: &Loop, spots: &[Spot], back: bool) {
        let x0 = plan.look.bends.xs[0];
        let n = l.len();
        let at = |k: usize| if back { n - 1 - k } else { k };
        let home = |c: &Corner| x0 + around(c.q.x - x0);
        let first = (0..n)
            .min_by(|&a, &b| home(&l[at(a)]).total_cmp(&home(&l[at(b)])))
            .unwrap_or(0);
        for k in 0..n {
            let i = at((first + k) % n);
            let cell = plan.look.bends.cell_of(l[i].q);
            self.pts.push(Pt {
                q: vec2(home(&l[i]), l[i].q.y),
                spot: spots[i],
                arch: Arch::default(),
                cell,
                corner: i as u32,
                next: NONE,
                sides: 0,
                banned: false,
            });
        }
    }

    /// The points of a row between two places, each with an `x` in that range.
    fn span(&self, plan: &Plan, row: Row, from: f64, to: f64, out: &mut Vec<(u32, f64)>) {
        out.clear();
        let pts = &self.pts[row.from..row.to];
        let turns: &[f64] = if plan.closed[0] { &[0.0, TAU] } else { &[0.0] };
        for turn in turns {
            let i = pts.partition_point(|p| p.q.x + turn <= from);
            for (k, p) in pts.iter().enumerate().skip(i) {
                let x = p.q.x + turn;
                if x >= to {
                    return;
                }
                out.push(((row.from + k) as u32, x));
            }
        }
    }

    /// The strip between two rows that both go all the way round.
    fn ring(
        &mut self,
        plan: &Plan,
        low: Row,
        high: Row,
        a: &mut Vec<(u32, f64)>,
        b: &mut Vec<(u32, f64)>,
    ) {
        let x = |i: usize| self.pts[i].q.x;
        a.clear();
        a.extend((low.from..low.to).map(|i| (i as u32, x(i))));
        a.push((low.from as u32, x(low.from) + TAU));
        // Start above with the point closest to the first one below.
        let x0 = x(low.from);
        let off = |i: usize| angle_diff(x(i), x0);
        let k = self.pts[high.from..high.to].partition_point(|p| p.q.x < x0) + high.from;
        let prev = |i: usize| if i == high.from { high.to } else { i } - 1;
        let k = if k == high.to { high.from } else { k };
        let k = if off(prev(k)).abs() < off(k).abs() {
            prev(k)
        } else {
            k
        };
        b.clear();
        let shift = x0 + off(k) - x(k);
        b.extend((k..high.to).map(|i| (i as u32, x(i) + shift)));
        b.extend((high.from..=k).map(|i| (i as u32, x(i) + shift + TAU)));
        self.stitch(plan, a, b, true, low.is_edge() || high.is_edge());
    }

    /// Joins two runs of points, `a` below `b`, by triangles from left to right.
    fn stitch(
        &mut self,
        plan: &Plan,
        a: &[(u32, f64)],
        b: &[(u32, f64)],
        ring: bool,
        uneven: bool,
    ) {
        if a.is_empty() || b.is_empty() || a.len() + b.len() < 3 {
            return;
        }
        let from = self.tris.len();
        let limit = plan.lim.height;
        let pts = &self.pts;
        let pt = |v: u32| &pts[v as usize];
        let (mut i, mut k) = (0, 0);
        let look = &plan.look;
        // The upper row may be a turn above the lower one.
        let up = if plan.closed[1] {
            let (low, high) = (pt(a[0].0).q.y, pt(b[0].0).q.y);
            ((low - high) / TAU).round() * TAU
        } else {
            0.0
        };
        let up = if plan.round && b[0].0 < a[0].0 {
            TAU
        } else {
            up
        };
        let low = |i: usize| (pt(a[i].0), vec2(a[i].1, pt(a[i].0).q.y));
        let high = |k: usize| (pt(b[k].0), vec2(b[k].1, pt(b[k].0).q.y + up));
        let across = |i: usize, k: usize| plan.over(low(i), high(k));
        let mut side = across(0, 0);
        // The price of joining two points: the height over the edge, and a
        // little for running at a slant.
        let price = |i: usize, k: usize, step: f64| {
            let g = across(i, k);
            let slant = (a[i].1 - b[k].1) / step;
            let far = (slant.abs() - 2.0).max(0.0);
            (g, g.0.most + limit * (0.03 * slant * slant + 100.0 * far))
        };
        while i + 1 < a.len() || k + 1 < b.len() {
            // The triangle with its edge along the lower or the upper row, and
            // whether it looks about the same way as the surface.
            let tri = |up_row: bool| {
                let v = if up_row {
                    [a[i].0, b[k + 1].0, b[k].0]
                } else {
                    [a[i].0, a[i + 1].0, b[k].0]
                };
                (v, !tilted(v.map(|v| &pt(v).spot)))
            };
            let below = (i + 1 < a.len()).then(|| price(i + 1, k, a[i + 1].1 - a[i].1));
            let above = (k + 1 < b.len()).then(|| price(i, k + 1, b[k + 1].1 - b[k].1));
            let mut up_row = match (below, above) {
                (Some(x), Some(y)) => y.1 < x.1,
                (x, _) => x.is_none(),
            };
            let (mut v, mut flat) = tri(up_row);
            if !flat && below.is_some() && above.is_some() {
                let other = tri(!up_row);
                if other.1 {
                    up_row = !up_row;
                    (v, flat) = other;
                }
            }
            let along = pt(if up_row { b[k].0 } else { a[i].0 }).arch;
            let next = if up_row { above } else { below }.map_or(side, |x| x.0);
            // Where one of the rows ends first the other goes on alone. Edges
            // across several steps tell too little about the surface.
            let far = {
                let (i, k) = (i + !up_row as usize, k + up_row as usize);
                let step = |v: &[(u32, f64)], i: usize| {
                    let i = i.clamp(1, (v.len() - 1).max(1));
                    v.get(i).map_or(0.0, |x| x.1 - v[i - 1].1)
                };
                (a[i].1 - b[k].1).abs() > 2.5 * step(a, i).max(step(b, k))
            };
            // The height in the middle has to be looked up if the edges do not
            // tell enough about it.
            let inside = || {
                let c = if up_row {
                    [low(i), high(k + 1), high(k)]
                } else {
                    [low(i), low(i + 1), high(k)]
                };
                let mut doubt = f64::INFINITY;
                if !(side.1 || next.1) {
                    let g = [side.0.mid, along.mid, next.0.mid];
                    let top = peak(g).max(largest(g));
                    let one = |i: usize, j: usize| {
                        let (a, b) = (&c[i], &c[j]);
                        look.doubt(a.0.cell, b.0.cell, b.1 - a.1).1
                    };
                    doubt = one(0, 1).max(one(1, 2)).max(one(2, 0));
                    if top > limit || top + doubt <= limit {
                        return top;
                    }
                }
                let at = |w: [f64; 3]| c[0].1 * w[0] + c[1].1 * w[1] + c[2].1 * w[2];
                look.inside(c.map(|c| c.0.spot.p), at, doubt, limit)
            };
            let keep = side.0.most.max(along.most).max(next.0.most) <= limit
                && flat
                && (!far || plan.lim.straight)
                && (plan.lim.straight || inside() <= limit)
                && !(uneven && {
                    // Points of a boundary may be higher or lower than others.
                    let x = if up_row {
                        [a[i].1, b[k + 1].1, b[k].1]
                    } else {
                        [a[i].1, a[i + 1].1, b[k].1]
                    };
                    let q = |j: usize| vec2(x[j], pt(v[j]).q.y);
                    let q = [0, 1, 2].map(|j| {
                        let high = j == 2 || (j == 1 && up_row);
                        q(j) + vec2(0.0, if high { up } else { 0.0 })
                    });
                    orient2d(q[0], q[1], q[2]) <= 0.0
                });
            self.tris.push(Tri {
                v,
                up: up_row,
                keep,
                flat,
            });
            side = next;
            if up_row { k += 1 } else { i += 1 }
        }
        self.sections.push(Section {
            from,
            to: self.tris.len(),
            ring,
        });
    }

    /// The rows whose points are those of a boundary loop.
    pub fn edges(&self) -> Vec<EdgeRow> {
        let rows = self.rows.iter().filter(|r| r.is_edge());
        rows.map(|r| EdgeRow {
            points: r.from..r.to,
            high: r.beyond == ABOVE,
        })
        .collect()
    }

    /// The points of the first or the last row, if they go all the way round.
    pub fn end(&self, high: bool) -> Option<std::ops::Range<usize>> {
        let r = if high {
            self.rows.last()
        } else {
            self.rows.first()
        }?;
        r.full.then_some(r.from..r.to)
    }

    /// Follows the outline of everything that is not covered by triangles, with
    /// the uncovered part to the left. `poles` says at which ends the first and
    /// the last row are joined to a pole. Points where the covered part would
    /// touch itself are given up.
    pub fn outline(&mut self, plan: &Plan, poles: [bool; 2]) -> Vec<Vec<u32>> {
        // Around a triangle that is turned the wrong way the others are given
        // up as well, since its own edges leave no room to do better.
        for t in self.tris.iter().filter(|t| !t.flat) {
            for v in t.v {
                self.pts[v as usize].banned = true;
            }
        }
        self.give_up();
        loop {
            self.cover(poles);
            if !self.trace() && !self.pinched(plan) {
                break;
            }
            self.give_up();
        }
        let mut out = Vec::new();
        for i in 0..self.pts.len() {
            let mut l = Vec::new();
            let mut v = i as u32;
            while v != NONE && self.pts[v as usize].next != NONE {
                l.push(v);
                v = std::mem::replace(&mut self.pts[v as usize].next, NONE);
            }
            if !l.is_empty() {
                out.push(l);
            }
        }
        out
    }

    /// Gives up points where the outline has a narrow corner that is open in the
    /// parameters but closed in space, since edges do not follow the parameters
    /// exactly. Returns whether there were any.
    fn pinched(&mut self, plan: &Plan) -> bool {
        let way = |a: Vec2, b: Vec2| {
            let one = |closed: bool, d: f64| if closed { angle_diff(d, 0.0) } else { d };
            vec2(
                one(plan.closed[0], b.x - a.x),
                one(plan.closed[1], b.y - a.y),
            )
        };
        let mut found = false;
        for i in 0..self.pts.len() {
            let j = self.pts[i].next;
            if j == NONE || self.pts[j as usize].next == NONE {
                continue;
            }
            let k = self.pts[j as usize].next;
            let [a, b, c] = [i as u32, j, k].map(|v| &self.pts[v as usize]);
            let (to, from) = (c.spot.p - b.spot.p, a.spot.p - b.spot.p);
            let open = way(b.q, c.q).cross(way(b.q, a.q)) > 0.0;
            let wide = to.cross(from).dot(b.spot.n);
            if open && to.dot(from) > 0.0 && wide < 0.02 * to.dot(from) && !b.banned {
                self.pts[j as usize].banned = true;
                found = true;
            }
        }
        found
    }

    fn give_up(&mut self) {
        for t in &mut self.tris {
            t.keep &= !t.v.iter().any(|&v| self.pts[v as usize].banned);
        }
    }

    /// Notes for all edges along rows which sides are covered.
    fn cover(&mut self, poles: [bool; 2]) {
        for p in &mut self.pts {
            (p.sides, p.next) = (0, NONE);
        }
        let ends = [(0, BELOW), (self.rows.len().max(1) - 1, ABOVE)];
        for (r, row) in self.rows.iter().enumerate() {
            let mut side = row.beyond;
            for k in 0..2 {
                if poles[k] && ends[k].0 == r {
                    side |= ends[k].1;
                }
            }
            if side != 0 {
                let pts = &mut self.pts[row.from..row.to];
                pts.iter_mut().for_each(|p| p.sides |= side);
            }
        }
        for t in self.tris.iter().filter(|t| t.keep) {
            let (v, side) = if t.up {
                (t.v[2], BELOW)
            } else {
                (t.v[0], ABOVE)
            };
            self.pts[v as usize].sides |= side;
        }
    }

    /// Links the edges of the outline. Returns whether some points had to be
    /// given up.
    fn trace(&mut self) -> bool {
        let mut again = false;
        let pts = &mut self.pts[..];
        for s in &self.sections {
            let tris = &self.tris[s.from..s.to];
            let n = tris.len();
            // Edges across the strip, each before the triangle `k`.
            for k in 0..n + !s.ring as usize {
                let last = if k > 0 {
                    tris[k - 1].keep
                } else {
                    s.ring && tris[n - 1].keep
                };
                let here = k < n && tris[k].keep;
                if last == here {
                    continue;
                }
                let (low, high) = if k < n {
                    (tris[k].v[0], tris[k].v[2])
                } else {
                    let t = &tris[n - 1];
                    if t.up {
                        (t.v[0], t.v[1])
                    } else {
                        (t.v[1], t.v[2])
                    }
                };
                let (from, to) = if here { (low, high) } else { (high, low) };
                again |= link(pts, from, to);
            }
        }
        for r in &self.rows {
            for i in r.from..r.to {
                let j = if i + 1 < r.to { i + 1 } else { r.from };
                match pts[i].sides {
                    ABOVE => again |= link(pts, j as u32, i as u32),
                    BELOW => again |= link(pts, i as u32, j as u32),
                    _ => {}
                }
            }
        }
        again
    }
}

/// Adds an edge to the outline. Returns true, and gives up the first point, if
/// another edge already leaves from there.
fn link(pts: &mut [Pt], from: u32, to: u32) -> bool {
    let p = &mut pts[from as usize];
    let clash = p.next != NONE && !p.banned;
    p.banned |= clash;
    p.next = to;
    clash
}

/// Joins ranges that overlap. On a closed surface a range that runs over the
/// end is listed at the start as well.
fn merge(plan: &Plan, lists: &[&[Mark]], out: &mut Vec<(f64, f64)>) {
    out.clear();
    let end = plan.look.bends.xs[0] + TAU;
    for m in lists.iter().copied().flatten() {
        out.push((m.lo, m.hi));
        if plan.closed[0] && m.hi >= end {
            out.push((m.lo - TAU, m.hi - TAU));
        }
    }
    out.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut n = 0;
    for i in 0..out.len() {
        let c = out[i];
        if n > 0 && c.0 <= out[n - 1].1 {
            out[n - 1].1 = out[n - 1].1.max(c.1);
        } else {
            out[n] = c;
            n += 1;
        }
    }
    out.truncate(n);
}

/// Memory for the evaluation of rows.
#[derive(Default)]
struct Eval {
    t: Vec<f64>,
    out: Vec<(Point, Vec3, Vec3)>,
}

impl Eval {
    fn row(&mut self, plan: &Plan, y: f64, xs: &[f64], pts: &mut Vec<Pt>) {
        let (srf, map) = (plan.look.srf, plan.look.map);
        self.out.clear();
        self.out.resize(xs.len(), Default::default());
        self.t.clear();
        let level = if map.turn {
            self.t.extend_from_slice(xs);
            map.uv(vec2(0.0, y)).x
        } else {
            self.t.extend(xs.iter().map(|x| x * map.flip));
            y
        };
        plan.along.d1_grid(&self.t, &[level], &mut self.out);
        pts.extend(xs.iter().zip(&self.out).map(|(&x, &(p, a, b))| {
            let q = vec2(x, y);
            let (du, dv) = if map.turn { (b, a) } else { (a, b) };
            let cell = plan.look.bends.cell_of(q);
            Pt {
                q,
                spot: Spot {
                    p,
                    n: outward(srf, map, q, du, dv),
                },
                arch: Arch::default(),
                cell,
                corner: NONE,
                next: NONE,
                sides: 0,
                banned: false,
            }
        }));
    }
}
