//! Finds the topology: which knots there are and which of them are joined.
//!
//! The work is done on pairs of cells, one from each surface. A pair is
//! dropped when the bounds of its cells keep them apart. It is settled when a
//! curve of constant parameter on one cell can meet the other cell at most
//! once. Then the intersection in the pair is a graph over that parameter: no
//! loop fits inside, every branch enters and leaves through the sides of the
//! two cells, and the points on the sides, sorted by the parameter, belong
//! together two by two. All other pairs are split.
//!
//! Nearly parallel surfaces bend alike, and where they do the gap between them
//! does not bend. So pairs are also judged by the gap itself, to second order.
//! Where it surely bends one way along one direction, a line in that direction
//! has two common points at most, one on each side of its lowest point. So
//! there are two such graphs, one over the other, as long as the lowest points
//! are all below zero.
//!
//! Before a cell is evaluated it is shrunk to the part that the other one can
//! reach. This keeps the number of pairs low: most cells of two surfaces that
//! lie near each other do not lie opposite each other.
//!
//! Against an analytic surface the pair is one cell and the whole other
//! surface.
//!
//! Real shapes are full of exact coincidences: a plane through the seam of a
//! sphere, two patches that share an edge. So one surface is moved by a
//! distance far below the tolerance and far above rounding error, in a
//! direction that has nothing to do with the model. That leaves only general
//! positions. Points are put back on the unmoved surfaces at the end. Should
//! the parts still not fit together, everything is repeated with another
//! direction.
//!
//! Where the surfaces touch within tolerance, or nearly do, pairs are not split
//! any further at first. `contact` decides what such a place stands for. When
//! it cannot, its pairs are looked at again on the next [`Level`].

use super::gap::{Gap, Valley, Ways};
use super::other::{Against, Smooth};
use super::roots::{self, Root};
use super::side::{Cell, Side, Thread};
use crate::math::{Aabb, Point, Vec3};
use smallvec::SmallVec;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Pairs looked at before giving up, and how many more for each pair of patches
/// at the start.
const BUDGET: usize = 400_000;
const SHARE: usize = 100;
/// Cells are not split below this part of a patch.
pub const FINEST: f64 = 1e-12;

/// Pairs whose normals turn by less than this and that are still not settled
/// are close to touching.
const CLOSE: f64 = 0.1;

/// The square of the slope of the gap, compared with the tolerance times how
/// much the gap bends, from which on a pair is settled. Below this it is no more
/// than half of this times the tolerance to where the surfaces are closest, and
/// they may touch there.
///
/// Branches that meet or nearly do are followed up to here. Where they miss each
/// other by half the tolerance they have a slope of 1 in 6 to the way to the
/// middle by then.
const SOFT: f64 = 6.0;
/// Where the surfaces stay on one side of each other, they are close to touching
/// up to this many times as much. Some room is needed, so that every place is
/// one or the other.
const WIDE: f64 = 4.0;

/// Marks the end of an arc at a node instead of a knot.
pub const NODE: u32 = 1 << 31;
/// The leaf of an arc that leads straight through a place of contact.
pub const LINK: u32 = u32::MAX;

#[derive(Debug)]
pub enum Fail {
    /// The parts do not fit together. Another small shift may help.
    Again,
    /// The surfaces coincide around this point.
    Area(Point),
    /// Too much work.
    Hard,
}

impl From<roots::Lost> for Fail {
    fn from(_: roots::Lost) -> Self {
        Fail::Again
    }
}

/// How closely a pair is looked at.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Level {
    /// Everything within tolerance counts as touching.
    Rough,
    /// Only what lies within a small part of the tolerance does.
    Close,
    /// Only what rounding error hides does. The moved surfaces are worked out
    /// as they are.
    Exact,
}

/// A pair of cells. Against an analytic surface `b` is not used.
#[derive(Clone, Copy)]
pub struct Pair {
    pub a: Cell,
    pub b: Cell,
    /// The part of both patches that the pair stands for: `u` and `v` of the
    /// first, then of the second. The cells only cover what can matter of it.
    /// Its sides are the places where patches were split.
    pub part: [(f64, f64); 4],
    /// In a settled pair the parameter over which the intersection is a graph:
    /// `u` and `v` of the first surface, then of the second.
    pub axis: usize,
    /// There may be two graphs, one on each side of the lowest points of the
    /// gap.
    pub folded: bool,
    /// Bound on how much the direction of the intersection changes, in radian.
    pub turn: f64,
    pub level: Level,
    /// The number of the place that this is a part of, if that place borders on
    /// both sides though no branch runs into it, or else zero.
    pub place: u32,
}

/// A place where branches meet or end because the surfaces touch there.
#[derive(Clone, Copy, Debug)]
pub struct Node {
    /// Parameters on both surfaces, and the point.
    pub at: [f64; 4],
    pub p: Point,
}

/// A point of the intersection on the side of a cell.
pub struct Knot {
    pub p: Point,
    /// The arcs that end here, each as twice its number plus which end.
    pub arcs: SmallVec<[u32; 2]>,
    /// The side of the cell is the border of a surface.
    pub border: bool,
    /// Parameters on both surfaces, counted in patches.
    pub at: [f64; 4],
    /// Position along the side, and on the patch of the other surface.
    root: Root,
}

impl Knot {
    /// Whether the knot belongs to a part of the side, given by its range and
    /// what it needs to meet on the other surface.
    fn is_in(
        &self,
        range: (f64, f64),
        other: impl Fn(usize, f64, f64) -> bool,
    ) -> Result<bool, Fail> {
        let Root { t, x, slack: e, vague } = self.root;
        if vague {
            let near = t + e[0] >= range.0 && t - e[0] <= range.1;
            if near && (0..2).all(|k| other(k, x[k], e[k + 1])) {
                return Err(Fail::Again);
            }
            return Ok(false);
        }
        Ok(within(t, range.0, range.1) && (0..2).all(|k| other(k, x[k], 0.0)))
    }

    /// How far off any of its parameters may be.
    pub fn slack(&self) -> f64 {
        self.root.slack.iter().fold(1e-9, |a, &s| a.max(s))
    }
}

/// One end of an arc: a knot, or a node, and the positions on both patches.
#[derive(Clone, Copy, Debug)]
pub struct End {
    pub knot: u32,
    pub x: [f64; 4],
}

/// A piece of a branch in one pair of cells.
pub struct Arc {
    /// The settled pair, or `NODE` plus the number of a node, or `LINK`.
    pub leaf: u32,
    pub ends: [End; 2],
}

/// A side of a cell, stretched to a whole patch, and a patch of the other
/// surface that it may meet.
type Key = (u64, u64);

/// Such a line and the knots on it that are known so far.
struct Line {
    curve: Thread,
    knots: SmallVec<[u32; 4]>,
    /// All of it has been searched.
    whole: bool,
}

/// A fast hash for the keys above. The order of a map is never used.
#[derive(Default)]
pub struct Mixer(u64);

impl Hasher for Mixer {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }
    fn write_u64(&mut self, x: u64) {
        let y = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = y ^ (y >> 29);
    }
}

impl Pair {
    pub fn cell(&self, side: usize) -> &Cell {
        if side == 0 { &self.a } else { &self.b }
    }
    /// What the cells cover.
    fn ranges(&self) -> [(f64, f64); 4] {
        std::array::from_fn(|k| {
            let c = self.cell(k / 2);
            (c.lo(k % 2), c.hi(k % 2))
        })
    }
}

/// Where to split a range: at the roundest binary fraction near its middle, so
/// that neighbours are split at the same places.
fn round_middle(lo: f64, hi: f64) -> f64 {
    let (a, b) = (lo + 0.25 * (hi - lo), hi - 0.25 * (hi - lo));
    let mut step = 1.0;
    loop {
        let x = (b / step).floor() * step;
        if x >= a {
            return x;
        }
        step *= 0.5;
    }
}

enum Verdict {
    Empty,
    Settled {
        axis: usize,
        turn: f64,
        folded: bool,
    },
    /// The surfaces are within tolerance here, and nearly parallel.
    Near,
    /// None of these. The flag tells that both cells are nearly flat, so that
    /// the surfaces must be close to touching.
    Open(bool),
}

pub struct Tracer<'a> {
    pub a: Side<'a>,
    pub b: Against<'a>,
    pub region: Aabb,
    pub tol: f64,
    pub noise: f64,
    /// Added to every point of the first surface.
    pub shift: Vec3,
    pub nodes: Vec<Node>,
    pub knots: Vec<Knot>,
    pub arcs: Vec<Arc>,
    pub leaves: Vec<Pair>,
    /// Pairs in which the surfaces touch within tolerance, or nearly do.
    pub near: Vec<Pair>,
    /// For each place that borders on both sides though no branch runs into it,
    /// whether a branch has to be found there. At the border of a surface or of the
    /// region it can lie outside.
    pub owed: Vec<bool>,
    /// Which arcs belong to loops that do not count, see `trim_loops`. The arcs
    /// after these all count.
    pub idle: Vec<bool>,
    /// Search whole patch sides for knots at once. This takes longer than to
    /// look only where a pair needs them, but then every knot is found once.
    pub thorough: bool,
    /// How straight an arm has to run into a place that was looked at closely, by
    /// the cosine of the angle.
    pub straight: f64,
    /// Give up where the surfaces seem to be the same.
    pub stop_at_area: bool,
    /// How many leaves have their arcs.
    joined: usize,
    lines: Vec<Line>,
    /// Where each line is in `lines`.
    index: HashMap<Key, u32, BuildHasherDefault<Mixer>>,
    steps: usize,
    budget: usize,
}

/// Whether `x` lies in a half open range, closed only at the end of a patch.
fn within(x: f64, lo: f64, hi: f64) -> bool {
    x >= lo && (x < hi || (hi == 1.0 && x <= 1.0))
}

impl<'a> Tracer<'a> {
    pub fn new(a: Side<'a>, b: Against<'a>, region: Aabb, tol: f64, noise: f64) -> Self {
        Tracer {
            a,
            b,
            region,
            tol,
            noise,
            shift: Vec3::ZERO,
            nodes: Vec::new(),
            knots: Vec::new(),
            arcs: Vec::new(),
            leaves: Vec::new(),
            near: Vec::new(),
            owed: Vec::new(),
            idle: Vec::new(),
            thorough: false,
            straight: 1.0,
            stop_at_area: true,
            joined: 0,
            lines: Vec::new(),
            index: HashMap::default(),
            steps: 0,
            budget: 0,
        }
    }

    /// Finds all nodes, knots and arcs.
    pub fn run(&mut self, starts: &[(u32, u32)], shift: Vec3) -> Result<(), Fail> {
        self.shift = shift;
        self.nodes.clear();
        self.knots.clear();
        self.arcs.clear();
        self.leaves.clear();
        self.near.clear();
        self.owed.clear();
        self.idle.clear();
        self.joined = 0;
        self.lines.clear();
        self.index.clear();
        self.steps = 0;
        self.budget = BUDGET + SHARE * starts.len();
        let mut stack: Vec<Pair> = Vec::with_capacity(64);
        for &(i, j) in starts {
            let whole = |s: &Side, patch: u32| {
                let part = s.part(patch)?;
                let mid = part.map(|r| 0.5 * (r.0 + r.1));
                Some((s.cell(patch, mid, part.map(|r| 0.5 * (r.1 - r.0))), part))
            };
            let other = match &self.b {
                Against::Smooth(_) => Some((Cell::default(), [(0.0, 1.0); 2])),
                Against::Patches(b) => whole(b, j),
            };
            let (Some((a, [u, v])), Some((b, [s, t]))) = (whole(&self.a, i), other) else {
                continue;
            };
            let part = [u, v, s, t];
            let level = Level::Rough;
            stack.push(Pair { a, b, part, axis: 0, folded: false, turn: 0.0, level, place: 0 });
            self.explore(&mut stack)?;
        }
        loop {
            self.join()?;
            stack = self.contacts()?;
            if stack.is_empty() {
                return Ok(());
            }
            self.explore(&mut stack)?;
        }
    }

    fn explore(&mut self, stack: &mut Vec<Pair>) -> Result<(), Fail> {
        while let Some(mut c) = stack.pop() {
            self.steps += 1;
            if self.steps > self.budget {
                return Err(Fail::Hard);
            }
            match self.judge(&c) {
                Verdict::Empty => {}
                Verdict::Settled { axis, turn, folded } => {
                    self.leaves.push(Pair { axis, turn, folded, ..c });
                }
                Verdict::Near => self.near.push(c),
                Verdict::Open(flat) => {
                    if flat
                        && c.level == Level::Rough
                        && let Some(p) = self.same_area(&c)
                    {
                        return Err(Fail::Area(p));
                    }
                    // The bounds of these cells may shrink them further.
                    let old = c.ranges();
                    let Some(new) = self.squeeze(&c, old) else { continue };
                    if self.shrink(&mut c, new, [0.5; 2]) {
                        stack.push(c);
                        continue;
                    }
                    let (side, axis) = self.choose(&c);
                    self.split(&c, side, axis, stack)?;
                }
            }
        }
        Ok(())
    }

    /// Cells closer than this stay.
    fn margin(&self, c: &Pair) -> f64 {
        if c.level == Level::Rough { self.tol } else { self.noise }
    }

    /// Up to this distance the surfaces touch in a pair. Everything between
    /// this and the tolerance is found by the slope of the gap.
    fn room(&self, level: Level) -> f64 {
        match level {
            Level::Rough => 0.9 * self.tol,
            _ => 4.0 * self.sink(level),
        }
    }

    /// How far below zero the lowest points of the gap must be before the two
    /// branches beside them count as two.
    fn sink(&self, level: Level) -> f64 {
        match level {
            // Branches have the same slope then as in `SOFT`.
            Level::Rough => 1.75 * self.tol,
            // More than what the shift can change.
            Level::Close => (0.05 * self.tol).max(2.0 * self.shift.norm()).min(0.2 * self.tol),
            Level::Exact => 4.0 * self.noise,
        }
    }

    /// What a pair can hold, from the bounds on its cells.
    fn judge(&self, c: &Pair) -> Verdict {
        let a = &c.a;
        // A cell of the first surface must reach the region.
        let (mid, half) = (self.region.center(), self.region.size() * 0.5);
        let (d, e) = (a.p - mid, a.d[0].abs() + a.d[1].abs());
        let off = a.off_axes();
        let out = |k: usize| d[k].abs() > e[k] + off[k] + half[k];
        if out(0) || out(1) || out(2) {
            return Verdict::Empty;
        }
        match &self.b {
            Against::Smooth(b) => self.judge_smooth(c, b),
            Against::Patches(_) => self.judge_patches(c),
        }
    }

    /// The distance from an analytic surface is a function on the cell, and the
    /// same reasoning holds as in [`Tracer::judge_patches`], with the gradient
    /// of that function as the normal.
    fn judge_smooth(&self, c: &Pair, b: &Smooth) -> Verdict {
        let (a, margin, soft) = (&c.a, self.margin(c), self.soft(c));
        let near = b.around(a.p + self.shift, a.radius());
        if near.dist.abs() > near.reach + margin + self.noise {
            return Verdict::Empty;
        }
        let across = b.across(near.n, a.d[0]) + b.across(near.n, a.d[1]) + a.off;
        let tilt = near.bend * across;
        let cos = a.n.dot(near.n).abs().min(1.0);
        let sin = (1.0 - cos * cos).sqrt();
        let turn = (a.tilt + tilt) / sin.max(1e-300);
        let settled = |axis: usize| Verdict::Settled { axis, turn, folded: false };
        let gap = Gap::smooth(a, b, self.shift, self.noise);
        if let Some(g) = &gap {
            if g.keeps_off_zero(margin * g.steep) {
                return Verdict::Empty;
            }
            if let Some(axis) = g.one_way(soft) {
                return settled(axis);
            }
        }
        // How far the distance goes from zero in the cell, at most.
        let mut most = near.dist.abs() + near.reach + self.noise;
        if let Some(s) = &a.slab {
            let near = b.around(s.p + self.shift, s.wide);
            let reach = s.reach(near.n) + 0.5 * near.bend * s.wide * s.wide + self.noise;
            if near.dist.abs() > reach + margin {
                return Verdict::Empty;
            }
            most = most.min(near.dist.abs() + reach);
        }
        // Next to an axis nothing is known about how the normal turns. At a
        // pole only bounds on the first derivatives are left.
        if near.bend.is_finite() {
            let slopes = [near.n.dot(a.d[0]), near.n.dot(a.d[1])];
            let e = a.off_along(near.n) + 0.5 * near.bend * across * across + self.noise;
            let reach = slopes[0].abs() + slopes[1].abs() + e;
            if near.dist.abs() > reach + margin {
                return Verdict::Empty;
            }
            most = most.min(near.dist.abs() + reach);
            let mut ways = Ways::new(soft);
            for k in 0..2 {
                let lean = b.lean(near.n, a.way[k], tilt);
                let slack = a.turn_n[k] * cos + a.turn[k] * sin + lean + a.turn[k] * tilt;
                let slack = slack + self.noise * a.fuzz[k];
                ways.see(1 - k, near.n.dot(a.way[k]).abs(), slack, a.len[k]);
            }
            if let Some(axis) = ways.best() {
                return settled(axis);
            }
        }
        if let Some(g) = &gap
            && let Some(v) = self.look(c.level, g, 0)
        {
            return v;
        }
        if self.touches_all_over(c.level, most) {
            return Verdict::Near;
        }
        Verdict::Open(a.tilt + tilt < CLOSE)
    }

    /// Twice the distance within which a place where the surfaces touch must
    /// not go unnoticed, see `settles` in `gap`.
    fn soft(&self, c: &Pair) -> f64 {
        if c.level == Level::Rough { SOFT * self.tol } else { 0.0 }
    }

    /// Whether surfaces that are at most `most` apart in a pair touch there.
    /// This is for cells without a second order, as at a pole. A pair that is
    /// all beyond the tolerance is empty, so there is room above it.
    fn touches_all_over(&self, level: Level, most: f64) -> bool {
        most <= if level == Level::Rough { 1.5 * self.tol } else { self.room(level) }
    }

    /// Judges a pair of patches.
    ///
    /// Why this loses nothing. Let `y(v)` be a cell with the normal `n` in its
    /// middle, and `x(t)` a curve on the other cell along which one parameter
    /// `t` changes. Say `x(t0)` and `x(t1)` both lie on `y`. The way between
    /// them is the mean of the derivative `x'` times `t1 - t0`. It is also a
    /// chord of `y`, that is, a mean of tangent vectors of `y`, each of which is
    /// perpendicular to a normal of `y`. Scaled to length one along `n`, these
    /// normals are `n + m` with `|m| <= tilt`. So for `x' = w + e`, `w` being the
    /// derivative in the middle and `|e| <= turn`,
    ///
    /// `|w n| <= |e n| + |w m| + |e m|`
    ///
    /// would have to hold for some of them. The terms on the right are at most
    /// `turn_n cos + turn sin`, `lean` and `turn tilt`. When `|w n|` is larger,
    /// `t0` and `t1` are the same: every such curve meets the other cell at most
    /// once, and transversally. The intersection is then a graph over the other
    /// parameter of `x`, and has no loop and no fold in the pair.
    ///
    /// This needs three things. The bounds on both cells hold for the whole of
    /// them, which `Side::cell` takes care of. The chord lies over the cell of
    /// `y`, which a parallelogram of parameters gives when `tilt` is finite. And
    /// rounding is counted, which `noise` and `fuzz` do.
    ///
    /// From this follows that no branch is lost where the surfaces do not
    /// touch. Pairs of patches cover both surfaces. A pair is dropped only when
    /// a direction separates its cells by more than the margin, and split into
    /// parts that cover it. In a settled pair every piece of a branch goes from
    /// side to side, `roots` finds every point on the sides, and sorted by the
    /// parameter they belong together two by two. What is left are places where
    /// the surfaces touch within tolerance, and `contact` deals with them.
    ///
    /// The cones of the normals need not be apart for this. A test of cones
    /// alone rules out loops, but not two branches.
    fn judge_patches(&self, c: &Pair) -> Verdict {
        let (a, b, margin, soft) = (&c.a, &c.b, self.margin(c), self.soft(c));
        let r = a.p - b.p + self.shift;
        let off = a.off + b.off + margin + self.noise;
        let reach = a.d[0].abs() + a.d[1].abs() + b.d[0].abs() + b.d[1].abs();
        let reach = reach + a.off_axes() + b.off_axes() + Vec3::splat(margin + self.noise);
        let r_abs = r.abs();
        if r_abs.x > reach.x || r_abs.y > reach.y || r_abs.z > reach.z {
            return Verdict::Empty;
        }
        // Try to separate the cells along both normals and along the line
        // between the two middles. Without the margin, `reach` is how far they
        // go along a direction.
        let reach = |d: Vec3| {
            d.dot(a.d[0]).abs()
                + d.dot(a.d[1]).abs()
                + d.dot(b.d[0]).abs()
                + d.dot(b.d[1]).abs()
                + a.off_along(d)
                + b.off_along(d)
                + self.noise
        };
        let mut most = f64::INFINITY;
        for n in [a.n, b.n] {
            let (l, reach) = (n.dot(r).abs(), reach(n));
            if l > reach + margin {
                return Verdict::Empty;
            }
            if n != Vec3::ZERO {
                most = most.min(l + reach);
            }
        }
        let far = r.norm();
        if far > off && far > reach(r / far) + margin {
            return Verdict::Empty;
        }
        // Around poles there is a better way to tell how high the cells go.
        if let (Some(s), Some(t)) = (&a.slab, &b.slab) {
            for n in [s.normal(), t.normal()] {
                let l = n.dot(s.p - t.p + self.shift).abs();
                let reach = s.reach(n) + t.reach(n) + self.noise;
                if l > reach + margin {
                    return Verdict::Empty;
                }
                most = most.min(l + reach);
            }
        }
        let cos = a.n.dot(b.n).abs().min(1.0);
        let sin = (1.0 - cos * cos).sqrt();
        let turn = (a.tilt + b.tilt) / sin.max(1e-300);
        let settled = |axis: usize| Verdict::Settled { axis, turn, folded: false };
        let mut ways = Ways::new(soft);
        for (from, x, y) in [(0, a, b), (2, b, a)] {
            if !y.tilt.is_finite() {
                continue;
            }
            // The normal is only as good as the derivatives it comes from.
            let blur = y.fuzz[0] / y.len[0].max(1e-300) + y.fuzz[1] / y.len[1].max(1e-300);
            for k in 0..2 {
                let lean = y.lean(x.way[k]).min(x.len[k] * y.tilt);
                let slack = x.turn_n[k] * cos + x.turn[k] * sin + lean + x.turn[k] * y.tilt;
                let slack = slack + self.noise * (x.fuzz[k] + x.len[k] * blur);
                ways.see(from + 1 - k, y.n.dot(x.way[k]).abs(), slack, x.len[k]);
            }
        }
        if let Some(axis) = ways.best() {
            return settled(axis);
        }
        // Surfaces that run side by side need a closer look, from both sides.
        let height = margin.max(self.room(c.level));
        let gaps = [(0, a, b, r), (2, b, a, -r)]
            .map(|(from, x, y, r)| (from, Gap::patch(x, y, r, height, self.noise)));
        for (from, g) in &gaps {
            let Some(g) = g else { continue };
            if g.keeps_off_zero(margin) {
                return Verdict::Empty;
            }
            if let Some(axis) = g.one_way(soft) {
                return settled(from + axis);
            }
        }
        for (from, g) in &gaps {
            if let Some(g) = g
                && let Some(v) = self.look(c.level, g, *from)
            {
                return v;
            }
        }
        if self.touches_all_over(c.level, most) {
            return Verdict::Near;
        }
        Verdict::Open(a.tilt + b.tilt < CLOSE)
    }

    /// Judges a pair by the gap where that changes little.
    ///
    /// On the first level a place is near when one surface stays on one side of
    /// the other, up to the tolerance, and comes closest where the gap has next
    /// to no slope. A branch that runs along the side of a cell also leaves the
    /// surface on one side in there, but at a branch the gap has a slope.
    fn look(&self, level: Level, g: &Gap, from: usize) -> Option<Verdict> {
        let (room, sink) = (self.room(level) * g.long, self.sink(level) * g.long);
        let ends = g.range_in([(-1.0, 1.0); 2]);
        let (low, high) = (ends[0].0 - g.e, ends[1].0 + g.e);
        let margin = if level == Level::Rough { self.tol } else { self.noise } * g.steep;
        if low > margin || high < -margin {
            return Some(Verdict::Empty);
        }
        let folds = || {
            (0..2).find_map(|s| {
                // Lines that have their lowest point just beside the cell count
                // too, while a place next to them could still touch.
                let reach = if level == Level::Rough {
                    (SOFT * self.tol * g.long / g.c[2 * s].abs()).sqrt()
                } else {
                    0.0
                };
                match g.valley(s, reach)? {
                    Valley::Range(_, hi) if hi >= -sink => None,
                    _ => Some(Verdict::Settled {
                        axis: from + 1 - s,
                        turn: f64::INFINITY,
                        folded: true,
                    }),
                }
            })
        };
        let (above, below) = (low > -room, high < room);
        match level {
            Level::Rough => {
                let soft = |x: [f64; 2]| g.is_soft(x, WIDE * SOFT * self.tol);
                if (above && below) || (above && soft(ends[0].1)) || (below && soft(ends[1].1)) {
                    return Some(Verdict::Near);
                }
                folds()
            }
            _ => folds().or_else(|| {
                let flat = |s| match g.valley(s, 0.0) {
                    Some(Valley::Range(lo, hi)) => lo > -room && hi < room,
                    _ => false,
                };
                ((above && below) || flat(0) || flat(1)).then_some(Verdict::Near)
            }),
        }
    }

    /// Which cell to split and in which direction.
    fn choose(&self, c: &Pair) -> (usize, usize) {
        match &self.b {
            Against::Smooth(b) => {
                let near = b.around(c.a.p + self.shift, 0.0);
                let extra = [0, 1].map(|k: usize| {
                    let x = b.across(near.n, c.a.d[k]);
                    // Far from the surface its curvature there says little.
                    if near.bend.is_finite() { near.bend * x * x } else { x }
                });
                (0, self.a.split_axis(&c.a, extra))
            }
            Against::Patches(b) => {
                let worth = |x: &Cell| {
                    let size = x.d[0].norm() + x.d[1].norm();
                    x.off + (0.1 + 0.3 * x.tilt.min(1.0)) * size
                };
                if worth(&c.a) >= worth(&c.b) {
                    (0, self.a.split_axis(&c.a, [0.0; 2]))
                } else {
                    (1, b.split_axis(&c.b, [0.0; 2]))
                }
            }
        }
    }

    /// Splits a cell near its middle.
    fn split(
        &self,
        c: &Pair,
        side: usize,
        axis: usize,
        stack: &mut Vec<Pair>,
    ) -> Result<(), Fail> {
        let k = 2 * side + axis;
        let ranges = c.ranges();
        let (lo, hi) = ranges[k];
        if hi - lo < FINEST {
            return Err(Fail::Hard);
        }
        let cut = round_middle(lo, hi);
        for first in [true, false] {
            let mut part = c.part;
            let mut new = ranges;
            if first {
                (new[k].1, part[k].1) = (cut, cut);
            } else {
                (new[k].0, part[k].0) = (cut, cut);
            }
            if let Some(new) = self.squeeze(c, new) {
                let mut half = Pair { part, ..*c };
                // The cell that is split always changes.
                let mut share = [0.8; 2];
                share[side] = 1.0;
                self.shrink(&mut half, new, share);
                stack.push(half);
            }
        }
        Ok(())
    }

    /// Evaluates the cells of a pair again for smaller ranges, each one when
    /// that leaves no more than its given share. Returns whether any did.
    fn shrink(&self, c: &mut Pair, new: [(f64, f64); 4], share: [f64; 2]) -> bool {
        let old = c.ranges();
        let mut any = false;
        for side in 0..2 {
            let s = match (side, &self.b) {
                (0, _) => &self.a,
                (_, Against::Patches(b)) => b,
                _ => continue,
            };
            let k = 2 * side;
            let width = |r: (f64, f64)| r.1 - r.0;
            let was = width(old[k]) * width(old[k + 1]);
            if width(new[k]) * width(new[k + 1]) > share[side] * was {
                continue;
            }
            let mid = [0, 1].map(|i| 0.5 * (new[k + i].0 + new[k + i].1));
            let half = [0, 1].map(|i| 0.5 * width(new[k + i]));
            let cell = s.cell(c.cell(side).patch, mid, half);
            if side == 0 {
                c.a = cell
            } else {
                c.b = cell
            }
            any = true;
        }
        any
    }

    /// Limits ranges of a pair to where its cells can come within tolerance of
    /// each other. `None` when they cannot.
    fn squeeze(&self, c: &Pair, ranges: [(f64, f64); 4]) -> Option<[(f64, f64); 4]> {
        let margin = self.margin(c);
        // Middles and half widths as parts of the cells.
        let mut x: [(f64, f64); 4] = std::array::from_fn(|k| {
            let own = c.cell(k / 2);
            let (lo, hi) = ranges[k];
            let half = own.half[k % 2].max(1e-300);
            ((0.5 * (lo + hi) - own.mid[k % 2]) / half, 0.5 * (hi - lo) / half)
        });
        let limit = |x: &mut (f64, f64), mid: f64, reach: f64| {
            let (lo, hi) = ((x.0 - x.1).max(mid - reach), (x.0 + x.1).min(mid + reach));
            // Not a number stands for no limit.
            if lo > hi {
                return false;
            }
            if hi - lo < 2.0 * x.1 {
                *x = (0.5 * (lo + hi), 0.5 * (hi - lo));
            }
            true
        };
        let count = match &self.b {
            Against::Smooth(b) => {
                let gap = Gap::smooth(&c.a, b, self.shift, self.noise);
                let (value, slope, e) = if let Some(g) = gap {
                    let [uu, uv, vv] = g.c.map(f64::abs);
                    (g.h, g.g, g.e + margin * g.steep + 0.5 * (uu + vv) + uv)
                } else {
                    let near = b.around(c.a.p + self.shift, c.a.radius());
                    if near.bend.is_infinite() {
                        return Some(ranges);
                    }
                    let across = b.across(near.n, c.a.d[0]) + b.across(near.n, c.a.d[1]) + c.a.off;
                    let e = c.a.off_along(near.n) + 0.5 * near.bend * across * across;
                    (near.dist, c.a.d.map(|d| near.n.dot(d)), e + margin + self.noise)
                };
                for k in 0..2 {
                    let (m, w) = x[1 - k];
                    let mid = -(value + slope[1 - k] * m) / slope[k];
                    let reach = (slope[1 - k].abs() * w + e) / slope[k].abs();
                    if !limit(&mut x[k], mid, reach) {
                        return None;
                    }
                }
                2
            }
            Against::Patches(_) => {
                let r = c.a.p - c.b.p + self.shift;
                for side in [1, 0] {
                    let (own, other) = (c.cell(side), c.cell(1 - side));
                    // From the middle of this cell to the other surface.
                    let r = if side == 1 { r } else { -r };
                    let (m, w) = (x[2 - 2 * side], x[3 - 2 * side]);
                    let p = r + other.d[0] * m.0 + other.d[1] * w.0;
                    for k in 0..2 {
                        // Along this vector only `d[k]` counts.
                        let along = own.d[1 - k].cross(own.n);
                        let inv = 1.0 / along.dot(own.d[k]);
                        let reach = along.dot(other.d[0]).abs() * m.1
                            + along.dot(other.d[1]).abs() * w.1
                            + own.off_along(along)
                            + other.off_along(along)
                            + along.norm() * (margin + self.noise);
                        if !limit(&mut x[2 * side + k], along.dot(p) * inv, reach * inv.abs()) {
                            return None;
                        }
                    }
                    // Along the other normal only this cell counts.
                    let n = other.n;
                    let e = own.off_along(n) + other.off_n + margin + self.noise;
                    let slope = [n.dot(own.d[0]), n.dot(own.d[1])];
                    let h = n.dot(r);
                    for k in 0..2 {
                        let (m, w) = x[2 * side + 1 - k];
                        let mid = (h - slope[1 - k] * m) / slope[k];
                        let reach = (slope[1 - k].abs() * w + e) / slope[k].abs();
                        if !limit(&mut x[2 * side + k], mid, reach) {
                            return None;
                        }
                    }
                }
                4
            }
        };
        let mut out = ranges;
        for k in 0..count {
            let own = c.cell(k / 2);
            let (mid, half) = (own.mid[k % 2], own.half[k % 2]);
            // Room for rounding error.
            let room = 1e-9 * x[k].1 * half + 1e-13;
            out[k].0 = out[k].0.max(mid + (x[k].0 - x[k].1) * half - room);
            out[k].1 = out[k].1.min(mid + (x[k].0 + x[k].1) * half + room);
        }
        Some(out)
    }

    /// The knots on a line: where parameter `axis` of a surface is at `x`, in
    /// patches, along span `seg`, against a patch of the other one. None is
    /// missing in the box `ask`, which holds ranges along the line and on the
    /// other patch.
    fn line(
        &mut self,
        side: usize,
        axis: usize,
        x: f64,
        seg: usize,
        other: u32,
        ask: [(f64, f64); 3],
    ) -> Result<SmallVec<[u32; 4]>, Fail> {
        let s = match (side, &self.b) {
            (1, Against::Patches(b)) => b,
            _ => &self.a,
        };
        let n = s.spans[axis];
        let x = if s.closed[axis] && x == n as f64 { 0.0 } else { x };
        let tag = side as u64 | (axis as u64) << 1 | (seg as u64) << 2 | (other as u64) << 32;
        let key = (x.to_bits(), tag);
        let id = match self.index.get(&key) {
            Some(&id) => id as usize,
            None => {
                let i = (x as usize).min(n - 1);
                let at = if axis == 0 { (i, seg) } else { (seg, i) };
                let s = match (side, &mut self.b) {
                    (1, Against::Patches(b)) => b,
                    _ => &mut self.a,
                };
                let patch = s.patch(at.0, at.1);
                let curve = s.thread(patch, axis, x - i as f64);
                self.lines.push(Line { curve, knots: SmallVec::new(), whole: false });
                self.index.insert(key, self.lines.len() as u32 - 1);
                self.lines.len() - 1
            }
        };
        let line = &mut self.lines[id];
        if line.whole {
            return Ok(line.knots.clone());
        }
        let (s, o) = match (side, &self.b) {
            (0, Against::Patches(b)) => (&self.a, Some(b)),
            (1, Against::Patches(b)) => (b, Some(&self.a)),
            _ => (&self.a, None),
        };
        let shift = if side == 0 { self.shift } else { -self.shift };
        line.whole = self.thorough || o.is_none();
        let found = match (&self.b, o) {
            (Against::Smooth(b), _) => roots::on_smooth(&line.curve, b, shift, self.noise)?,
            (_, Some(o)) => {
                let ask = if line.whole { [(0.0, 1.0); 3] } else { ask };
                roots::on_patch(&line.curve, o, other, shift, self.noise, ask)?
            }
            _ => return Ok(SmallVec::new()),
        };
        // Every place belongs to one patch: its end belongs to the next one.
        let last = seg + 1 == s.spans[1 - axis] && !s.closed[1 - axis];
        let ends = [0, 1].map(|k: usize| {
            o.is_some_and(|o| o.patches[other as usize].at[k] + 1 == o.spans[k] && !o.closed[k])
        });
        let own = |x: f64, last: bool| x >= 0.0 && (x < 1.0 || (last && x <= 1.0));
        // The search does not go to the very ends of a surface.
        let reached = |r: &Root| {
            s.is_within(1 - axis, seg as f64 + r.t)
                && o.is_none_or(|o| {
                    let at = o.patches[other as usize].at;
                    (0..2).all(|k| o.is_within(k, at[k] as f64 + r.x[k]))
                })
        };
        let border = s.is_border(axis, x);
        for r in found {
            // Found before from another pair. The first result counts for all.
            if !reached(&r) || line.knots.iter().any(|&k| self.knots[k as usize].root.same(&r)) {
                continue;
            }
            if r.vague
                || own(r.t, last) && (o.is_none() || (own(r.x[0], ends[0]) && own(r.x[1], ends[1])))
            {
                let p = line.curve.d1(r.t).0;
                line.knots.push(self.knots.len() as u32);
                let mut at = [0.0; 4];
                (at[2 * side + axis], at[2 * side + 1 - axis]) = (x, seg as f64 + r.t);
                if let Some(o) = o {
                    let from = o.patches[other as usize].at;
                    (0..2).for_each(|k| at[2 - 2 * side + k] = from[k] as f64 + r.x[k]);
                }
                self.knots.push(Knot { p, arcs: SmallVec::new(), border, at, root: r });
            }
        }
        Ok(line.knots.clone())
    }

    /// The knots on the sides of both cells of a pair.
    fn ends(&mut self, c: &Pair) -> Result<SmallVec<[End; 8]>, Fail> {
        let mut out = SmallVec::new();
        let sides = if let Against::Patches(_) = &self.b { 2 } else { 1 };
        for side in 0..sides {
            let (own, other) = if side == 0 { (c.a, c.b) } else { (c.b, c.a) };
            let at = match (side, &self.b) {
                (1, Against::Patches(b)) => b.patches[own.patch as usize].at,
                _ => self.a.patches[own.patch as usize].at,
            };
            let shift = if side == 0 { self.shift } else { -self.shift };
            for axis in 0..2 {
                let cross = 1 - axis;
                for s in [-1.0, 1.0] {
                    let (lo, hi) = c.part[2 * side + axis];
                    let local = if s < 0.0 { lo } else { hi };
                    if (own.mid[axis] + s * own.half[axis] - local).abs() > 1e-11 {
                        // The intersection does not get there.
                        continue;
                    }
                    // The bounds often show that nothing meets this side.
                    let p = own.p + own.d[axis] * s + shift;
                    let far = |d: Vec3, l: f64| {
                        l > d.dot(own.d[cross]).abs()
                            + d.dot(other.d[0]).abs()
                            + d.dot(other.d[1]).abs()
                            + own.off_along(d)
                            + other.off_along(d)
                            + self.noise
                    };
                    match &self.b {
                        Against::Smooth(b) => {
                            let l = own.d[cross].norm() + own.off;
                            let near = b.around(p, l);
                            let x = b.across(near.n, own.d[cross]) + own.off;
                            let e = own.off_along(near.n) + 0.5 * near.bend * x * x + self.noise;
                            let slope = near.n.dot(own.d[cross]).abs();
                            if near.dist.abs() > (slope + e).min(l + self.noise) {
                                continue;
                            }
                        }
                        Against::Patches(_) => {
                            let r = p - other.p;
                            let l = r.norm();
                            if far(other.n, other.n.dot(r).abs()) || (l > 0.0 && far(r / l, l)) {
                                continue;
                            }
                        }
                    }
                    let x = at[axis] as f64 + local;
                    let ask = [
                        (own.lo(cross), own.hi(cross)),
                        (other.lo(0), other.hi(0)),
                        (other.lo(1), other.hi(1)),
                    ];
                    for id in self.line(side, axis, x, at[cross], other.patch, ask)? {
                        let k = &self.knots[id as usize];
                        let meets = |i: usize, x: f64, e: f64| {
                            let (lo, hi) = c.part[2 - 2 * side + i];
                            sides == 1
                                || if e > 0.0 {
                                    x + e >= lo && x - e <= hi
                                } else {
                                    within(x, lo, hi)
                                }
                        };
                        if !k.is_in(c.part[2 * side + cross], meets)? {
                            continue;
                        }
                        let mut x = [0.0; 4];
                        x[2 * side + axis] = local;
                        x[2 * side + cross] = k.root.t;
                        if sides == 2 {
                            x[2 - 2 * side] = k.root.x[0];
                            x[3 - 2 * side] = k.root.x[1];
                        }
                        out.push(End { knot: id, x });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Joins the knots of the settled pairs that are new.
    fn join(&mut self) -> Result<(), Fail> {
        for i in self.joined..self.leaves.len() {
            let c = self.leaves[i];
            let mut ends: SmallVec<[(bool, End); 8]> = SmallVec::new();
            for e in self.ends(&c)? {
                ends.push((c.folded && self.rises(&c, &e.x), e));
            }
            ends.sort_unstable_by(|(s, p), (t, q)| {
                let (x, y) = (p.x[c.axis], q.x[c.axis]);
                s.cmp(t).then(x.total_cmp(&y)).then(p.knot.cmp(&q.knot))
            });
            for w in ends.chunks(2) {
                let [(s, p), (t, q)] = w else { return Err(Fail::Again) };
                if s != t {
                    return Err(Fail::Again);
                }
                self.link(Arc { leaf: i as u32, ends: [*p, *q] });
            }
        }
        self.joined = self.leaves.len();
        Ok(())
    }

    /// On which side of the lowest points of the gap a place in a folded pair
    /// lies: whether the gap rises there, along the other parameter of the same
    /// surface. The two branches have different answers.
    pub fn rises(&self, c: &Pair, x: &[f64; 4]) -> bool {
        let (p, au, av) = self.a.d1(c.a.patch, x[0], x[1]);
        match &self.b {
            Against::Smooth(b) => {
                let n = b.s.near(p + self.shift).1;
                [av, au][c.axis].dot(n) > 0.0
            }
            Against::Patches(b) => {
                let (_, bu, bv) = b.d1(c.b.patch, x[2], x[3]);
                match c.axis {
                    0 | 1 => [av, au][c.axis].dot(bu.cross(bv)) > 0.0,
                    _ => [bv, bu][c.axis - 2].dot(au.cross(av)) > 0.0,
                }
            }
        }
    }

    pub fn link(&mut self, arc: Arc) {
        let id = self.arcs.len() as u32;
        for (e, end) in arc.ends.iter().enumerate() {
            if end.knot & NODE == 0 {
                self.knots[end.knot as usize].arcs.push(2 * id + e as u32);
            }
        }
        self.arcs.push(arc);
    }

    /// Takes back all arcs from number `from` on.
    pub fn unlink(&mut self, from: usize) {
        for arc in self.arcs.drain(from..) {
            for end in arc.ends.iter().filter(|e| e.knot & NODE == 0) {
                self.knots[end.knot as usize].arcs.retain(|a| (*a as usize) < 2 * from);
            }
        }
    }
}

/// Whether two ranges along `axis` overlap. The second may run past the ends
/// of a closed direction.
pub fn overlaps(s: &Side, axis: usize, a: (f64, f64), b: (f64, f64)) -> bool {
    let hit = |k: f64| a.0 + k <= b.1 && b.0 <= a.1 + k;
    let n = s.spans[axis] as f64;
    hit(0.0) || (s.closed[axis] && (hit(n) || hit(-n)))
}
