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

use super::contact::Touch;
use super::other::{Against, Near, Smooth};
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
const FINEST: f64 = 1e-12;

/// Pairs whose normals turn by less than this and that are still not settled
/// are close to touching.
const CLOSE: f64 = 0.1;

/// Surfaces that touch may have this times the tolerance times how much the gap
/// between them bends as the square of its slope. Within twice the tolerance of
/// the place where they are closest it is no more than half of this.
const SOFT: f64 = 8.0;

/// Pairs looked at to follow a branch into a place where the surfaces seem to
/// touch.
const FOLLOW: usize = 3000;
/// Marks a place of contact in which branches do end.
const FADES: u32 = u32::MAX;

/// Marks the end of an arc at a crossing instead of a knot.
pub const ZONE: u32 = 1 << 31;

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

/// A pair of cells. Against an analytic surface `b` is not used.
#[derive(Clone, Copy)]
pub struct Pair {
    pub a: Cell,
    pub b: Cell,
    /// The part of both patches that the pair stands for: `u` and `v` of the
    /// first, then of the second. The cells only cover what can matter of it.
    /// Its sides are the places where patches were split.
    pub part: [(f64, f64); 4],
    /// The parameter over which the intersection is known to be a graph: `u`
    /// and `v` of the first surface, then of the second.
    pub axis: Option<u8>,
    /// Bound on how much the direction of the intersection changes, in radian.
    pub turn: f64,
    /// The surfaces come within tolerance here, but not in a way that one point
    /// can stand for. So only rounding error counts from here on.
    exact: bool,
    /// One surface passes through the other here, even though it does so within
    /// tolerance. So this is worked out to rounding error, too.
    crosses: bool,
}

/// A place where the surfaces touch, with a box around it that is left out of
/// the search.
#[derive(Clone, Debug)]
pub struct Zone {
    /// Corner and sides on the first surface, counted in patches.
    pub lo: [f64; 2],
    pub size: [f64; 2],
    /// Ranges on the second surface that go with it. They may run past the
    /// ends of a closed direction.
    pub other: [(f64, f64); 2],
    /// Parameters on both surfaces, and the point.
    pub at: [f64; 4],
    pub p: Point,
    /// Branches meet here.
    pub crossing: bool,
}

/// A point of the intersection on the side of a cell.
pub struct Knot {
    pub p: Point,
    /// The arcs that end here, each as twice its number plus which end.
    pub arcs: SmallVec<[u32; 2]>,
    /// The side of the cell is the border of a surface.
    pub border: bool,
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
}

/// One end of an arc: a knot, or a zone, and the positions on both patches.
#[derive(Clone, Copy, Debug)]
pub struct End {
    pub knot: u32,
    pub x: [f64; 4],
}

/// A piece of a branch in one pair of cells.
pub struct Arc {
    /// The settled pair, or `ZONE` plus the number of a zone.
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
    fn cell(&self, side: usize) -> &Cell {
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

/// The equation of an analytic surface over a cell: `value + slope x +
/// x bend x / 2` for positions `x` from -1 to 1, with bounds on the errors of
/// that and of its derivatives.
struct Expansion {
    value: f64,
    slope: [f64; 2],
    bend: [f64; 3],
    error: f64,
    error_d: [f64; 2],
    /// How much the value changes for a step of length one off the surface.
    long: f64,
    /// Bound on how much the direction of the intersection changes.
    turn: f64,
}

enum Verdict {
    Empty,
    Settled(u8, f64),
    /// Not settled. The flag tells that both cells are nearly flat, so that the
    /// surfaces must be close to touching.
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
    /// Largest size of a zone, as a part of the radius of curvature.
    pub zone_size: f64,
    pub zones: Vec<Zone>,
    pub knots: Vec<Knot>,
    pub arcs: Vec<Arc>,
    pub leaves: Vec<Pair>,
    /// Pairs in which one surface stays on one side of the other.
    pub grazing: Vec<Pair>,
    /// Which of them hang together: a number for each.
    places: Vec<u32>,
    /// Search whole patch sides for knots at once. This takes longer than to
    /// look only where a pair needs them, but then every knot is found once.
    pub thorough: bool,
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
    pub fn new(
        a: Side<'a>,
        b: Against<'a>,
        region: Aabb,
        tol: f64,
        noise: f64,
    ) -> Self {
        Tracer {
            a,
            b,
            region,
            tol,
            noise,
            shift: Vec3::ZERO,
            zone_size: 0.08,
            zones: Vec::new(),
            knots: Vec::new(),
            arcs: Vec::new(),
            leaves: Vec::new(),
            grazing: Vec::new(),
            places: Vec::new(),
            thorough: false,
            lines: Vec::new(),
            index: HashMap::default(),
            steps: 0,
            budget: 0,
        }
    }

    /// Finds all zones, knots and arcs.
    pub fn run(&mut self, starts: &[(u32, u32)], shift: Vec3) -> Result<(), Fail> {
        self.shift = shift;
        self.zones.clear();
        self.knots.clear();
        self.arcs.clear();
        self.leaves.clear();
        self.grazing.clear();
        self.places.clear();
        self.lines.clear();
        self.index.clear();
        self.steps = 0;
        self.budget = BUDGET + SHARE * starts.len();
        self.tips()?;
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
            stack.push(Pair { a, b, part, axis: None, turn: 0.0, exact: false, crosses: false });
            self.explore(&mut stack)?;
        }
        // Zones may have turned up after pairs around them were settled.
        if !self.zones.is_empty() {
            let all = std::mem::take(&mut self.leaves);
            for l in all {
                if self.zones.iter().any(|z| self.meets(z, &l)) {
                    stack.push(l);
                } else {
                    self.leaves.push(l);
                }
            }
            self.explore(&mut stack)?;
        }
        self.graze(&mut stack);
        self.explore(&mut stack)?;
        loop {
            let into = self.join()?;
            if into.is_empty() {
                return Ok(());
            }
            for place in into {
                self.follow(place, &mut stack)?;
            }
        }
    }

    /// Searches a place where the surfaces seem to touch, because a branch goes
    /// into it. When there is no end to it the surfaces do touch there, and the
    /// branch ends.
    fn follow(&mut self, place: u32, stack: &mut Vec<Pair>) -> Result<(), Fail> {
        let is_in = |i: usize, s: &Self| s.places[i] == place;
        let cells: Vec<Pair> =
            (0..self.grazing.len()).filter(|&i| is_in(i, self)).map(|i| self.grazing[i]).collect();
        let (leaves, budget) = (self.leaves.len(), self.budget);
        self.budget = budget.min(self.steps + FOLLOW);
        stack.extend(cells.iter().map(|&c| Pair { exact: true, crosses: true, ..c }));
        let got = self.explore(stack);
        let all = self.budget == budget;
        self.budget = budget;
        match got {
            Ok(()) => {
                let keep: Vec<bool> = self.places.iter().map(|&p| p != place).collect();
                let mut it = keep.iter();
                self.grazing.retain(|_| *it.next().unwrap());
                self.places.retain(|&p| p != place);
            }
            Err(Fail::Hard) if !all => {
                stack.clear();
                self.leaves.truncate(leaves);
                self.places.iter_mut().filter(|p| **p == place).for_each(|p| *p = FADES);
            }
            Err(e) => return Err(e),
        }
        Ok(())
    }

    fn explore(&mut self, stack: &mut Vec<Pair>) -> Result<(), Fail> {
        while let Some(mut c) = stack.pop() {
            self.steps += 1;
            if self.steps > self.budget {
                return Err(Fail::Hard);
            }
            if let Some(cut) = self.beside_zone(&c) {
                if let Some((side, axis, at)) = cut {
                    self.split(&c, side, axis, at, stack)?;
                }
                continue;
            }
            match self.judge(&c) {
                Verdict::Empty => {}
                Verdict::Settled(axis, turn) => {
                    if !c.crosses && c.axis.is_none() && self.grazes(&c) {
                        self.grazing.push(c);
                        continue;
                    }
                    if c.axis.is_none() {
                        c.axis = Some(axis);
                    }
                    c.turn = turn;
                    self.leaves.push(c);
                }
                Verdict::Open(_) if c.axis.is_some() => self.leaves.push(c),
                Verdict::Open(flat) => {
                    if flat && !c.exact {
                        match self.touch(&c)? {
                            Touch::No | Touch::Along => {}
                            // A new zone may hold this pair or cut it.
                            Touch::Zone => {
                                stack.push(c);
                                continue;
                            }
                            Touch::Unclear => c.exact = true,
                        }
                    }
                    if !c.crosses && self.grazes(&c) {
                        self.grazing.push(c);
                        continue;
                    }
                    // The bounds of these cells may shrink them further.
                    let old = c.ranges();
                    let Some(new) = self.squeeze(&c, old) else { continue };
                    if self.shrink(&mut c, new, [0.5; 2]) {
                        stack.push(c);
                        continue;
                    }
                    let (side, axis) = self.choose(&c);
                    self.split(&c, side, axis, None, stack)?;
                }
            }
        }
        Ok(())
    }

    /// Cells closer than this stay, so that touching is noticed.
    fn margin(&self, c: &Pair) -> f64 {
        if c.exact { self.noise } else { self.tol }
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
            Against::Smooth(b) => self.judge_smooth(a, b, self.margin(c)),
            Against::Patches(_) => self.judge_patches(a, &c.b, self.margin(c)),
        }
    }

    fn judge_smooth(&self, a: &Cell, b: &Smooth, margin: f64) -> Verdict {
        let near = b.around(a.p + self.shift, a.radius());
        if near.dist.abs() > near.reach + margin {
            return Verdict::Empty;
        }
        if let Some(e) = self.expand(a, b, margin) {
            if keeps_off_zero(e.value, e.slope, e.bend, e.error) {
                return Verdict::Empty;
            }
            if let Some(axis) = one_way(e.slope, e.bend, e.error_d, a.len) {
                return Verdict::Settled(axis, e.turn);
            }
        }
        // At a pole only bounds on the first derivatives are left.
        let Some(e) = self.error(a, b, &near) else { return Verdict::Open(false) };
        let across = b.across(near.n, a.d[0]) + b.across(near.n, a.d[1]) + a.off;
        let slopes = [near.n.dot(a.d[0]), near.n.dot(a.d[1])];
        if near.dist.abs() > slopes[0].abs() + slopes[1].abs() + e + margin {
            return Verdict::Empty;
        }
        let tilt = near.bend * across;
        let c = a.n.dot(near.n).abs().min(1.0);
        let s = (1.0 - c * c).sqrt();
        let mut best = (0.0, 0u8);
        for k in 0..2 {
            let slope = near.n.dot(a.way[k]).abs();
            let lean = b.lean(near.n, a.way[k], tilt);
            let slack = a.turn_n[k] * c + a.turn[k] * s + lean + a.turn[k] * tilt + self.noise;
            let share = slope / a.len[k].max(1e-300);
            if slope > slack && share > best.0 {
                best = (share, 1 - k as u8);
            }
        }
        if best.0 > 0.0 {
            return Verdict::Settled(best.1, (a.tilt + tilt) / s.max(1e-300));
        }
        Verdict::Open(a.tilt + tilt < CLOSE)
    }

    /// The equation of the other surface over a cell, to second order. `None`
    /// at a pole and where nothing is known.
    fn expand(&self, a: &Cell, b: &Smooth, margin: f64) -> Option<Expansion> {
        let [uu, uv, vv] = a.bent?;
        let e = b.equation(a.p + self.shift, a.radius());
        if !e.third.is_finite() {
            return None;
        }
        // Steps on the surface go up to `reach` far, and miss their first order
        // part by `off`.
        let first = b.turning(a.d[0]) + b.turning(a.d[1]);
        let off = a.off;
        let reach = first + off;
        let steep = e.slope.norm() + e.bend * reach + 0.5 * e.third * reach * reach;
        let long = e.slope.norm();
        let c = a.n.dot(e.slope).abs() / long;
        let tilt = a.tilt + (steep - long) / long;
        let [d0, d1] = a.d;
        Some(Expansion {
            long,
            turn: tilt / (1.0 - c * c).max(0.0).sqrt().max(1e-300),
            value: e.value,
            slope: [e.slope.dot(d0), e.slope.dot(d1)],
            bend: [
                e.slope.dot(uu) + e.form.along(d0, d0),
                e.slope.dot(uv) + e.form.along(d0, d1),
                e.slope.dot(vv) + e.form.along(d1, d1),
            ],
            error: a.rest_along(e.slope)
                + e.bend * off * (first + 0.5 * off)
                + e.third * reach * reach * reach / 6.0
                + (self.noise + margin) * steep,
            error_d: [0, 1].map(|k: usize| {
                a.rest_d_along(k, e.slope)
                    + e.bend * (off * a.len[k] + reach * a.turn[k])
                    + 0.5 * e.third * reach * reach * (a.len[k] + a.turn[k])
                    + self.noise * long
            }),
        })
    }

    /// How far the distance can be from a linear function over a cell. `None`
    /// when nothing is known.
    fn error(&self, a: &Cell, b: &Smooth, near: &Near) -> Option<f64> {
        if near.bend.is_infinite() {
            return None;
        }
        let across = b.across(near.n, a.d[0]) + b.across(near.n, a.d[1]) + a.off;
        Some(a.off_along(near.n) + 0.5 * near.bend * across * across + self.noise)
    }

    /// Whether two cells of patches miss each other, or every curve of constant parameter
    /// of one of them crosses the other cell at most once.
    ///
    /// The second is decided like this. Let `w` be the middle derivative of the cell of `x`
    /// in one direction. The true one differs from it by at most `turn`, and by at most
    /// `turn_n` along the middle normal `n_x`. The normals of the cell of `y`, scaled to 1
    /// along its middle normal `n_y`, differ from that one by at most `tilt`. Suppose that
    /// a curve met the cell of `y` twice. The difference of the two points, divided by that
    /// of their parameters, is the mean of the derivative on the way, so it is `w + d` with
    /// a `d` within these bounds. Both points lie on `y`, so it is also a combination of
    /// the means of the two derivatives of `y` on the straight way between their
    /// parameters. It is therefore square to `N = n_y + e`, their cross product, with an
    /// `e` of at most `tilt`:
    ///
    ///   `0 = w.n_y + d.n_y + w.e + d.e`
    ///
    /// With `c = |n_x.n_y|` and `s = sqrt(1 - c^2)` the second term is at most
    /// `turn_n c + turn s`, the third at most `lean` and the last at most `turn tilt`. When
    /// `|w.n_y|` is larger than their sum there are no two such points. If the two move
    /// together, the same bound says that the curve crosses there and does not touch.
    ///
    /// In such a pair of cells the intersection is a graph over the other parameter. No
    /// loop fits in, every arc ends on a side of a cell, and the ends in the order of that
    /// parameter belong together in pairs.
    fn judge_patches(&self, a: &Cell, b: &Cell, margin: f64) -> Verdict {
        let r = a.p - b.p + self.shift;
        let off = a.off + b.off + margin;
        let reach = a.d[0].abs() + a.d[1].abs() + b.d[0].abs() + b.d[1].abs();
        let reach = reach + a.off_axes() + b.off_axes() + Vec3::splat(margin);
        let r_abs = r.abs();
        if r_abs.x > reach.x || r_abs.y > reach.y || r_abs.z > reach.z {
            return Verdict::Empty;
        }
        // Try to separate the cells along both normals and along the line
        // between the two middles.
        let gap = |d: Vec3, l: f64| {
            let reach = d.dot(a.d[0]).abs()
                + d.dot(a.d[1]).abs()
                + d.dot(b.d[0]).abs()
                + d.dot(b.d[1]).abs();
            l > reach + a.off_along(d) + b.off_along(d) + margin
        };
        if gap(a.n, a.n.dot(r).abs()) || gap(b.n, b.n.dot(r).abs()) {
            return Verdict::Empty;
        }
        let far = r.norm();
        if far > off && gap(r / far, far) {
            return Verdict::Empty;
        }
        let c = a.n.dot(b.n).abs().min(1.0);
        let s = (1.0 - c * c).sqrt();
        let mut best = (0.0, 0u8);
        for (from, x, y) in [(0u8, a, b), (2, b, a)] {
            if !y.tilt.is_finite() {
                continue;
            }
            for k in 0..2 {
                let lean = y.lean(x.way[k]).min(x.len[k] * y.tilt);
                let slack =
                    x.turn_n[k] * c + x.turn[k] * s + lean + x.turn[k] * y.tilt + self.noise;
                let slope = y.n.dot(x.way[k]).abs();
                let share = slope / x.len[k].max(1e-300);
                if slope > slack && share > best.0 {
                    best = (share, from + 1 - k as u8);
                }
            }
        }
        if best.0 > 0.0 {
            return Verdict::Settled(best.1, (a.tilt + b.tilt) / s.max(1e-300));
        }
        // Surfaces that run side by side need a closer look.
        for (from, x, y, r) in [(0, a, b, r), (2, b, a, -r)] {
            match side_by_side(x, y, r, margin, self.noise) {
                Verdict::Open(_) => {}
                Verdict::Settled(axis, _) => {
                    return Verdict::Settled(from + axis, (a.tilt + b.tilt) / s.max(1e-300));
                }
                Verdict::Empty => return Verdict::Empty,
            }
        }
        Verdict::Open(a.tilt + b.tilt < CLOSE)
    }

    /// Looks at the pairs in which one surface stays on one side of the other,
    /// within tolerance. Where such pairs hang together and the surface is on
    /// the same side in all of them, the two only touch. Where it changes sides,
    /// they cross at a very small angle, and the pairs have to be searched after
    /// all. Beyond the borders of the surfaces the side does not count.
    fn graze(&mut self, stack: &mut Vec<Pair>) {
        let all = std::mem::take(&mut self.grazing);
        // Boxes on the first surface, counted in patches.
        let boxes: Vec<[(f64, f64); 2]> = all
            .iter()
            .map(|c| {
                let at = self.a.patches[c.a.patch as usize].at;
                [0, 1].map(|k| (at[k] as f64 + c.part[k].0, at[k] as f64 + c.part[k].1))
            })
            .collect();
        let mut up: Vec<u32> = (0..all.len() as u32).collect();
        fn root(up: &mut [u32], mut i: u32) -> u32 {
            while up[i as usize] != i {
                up[i as usize] = up[up[i as usize] as usize];
                i = up[i as usize];
            }
            i
        }
        let mut order: Vec<u32> = (0..all.len() as u32).collect();
        order.sort_unstable_by(|&i, &j| boxes[i as usize][0].0.total_cmp(&boxes[j as usize][0].0));
        // Once round a closed direction, the end meets the start again.
        let turns = |k: usize| if self.a.closed[k] { self.a.spans[k] as f64 } else { 0.0 };
        let (tu, tv) = (turns(0), turns(1));
        for shift in [0.0, tu] {
            for (n, &i) in order.iter().enumerate() {
                let [x, y] = boxes[i as usize];
                let from = if shift == 0.0 { n + 1 } else { 0 };
                for &j in &order[from..] {
                    let [z, w] = boxes[j as usize];
                    if z.0 + shift > x.1 + FINEST {
                        break;
                    }
                    let meets = |t: f64| y.0 <= w.1 + t + FINEST && w.0 + t <= y.1 + FINEST;
                    if z.1 + shift >= x.0 - FINEST && (meets(0.0) || meets(tv) || meets(-tv)) {
                        let (p, q) = (root(&mut up, i), root(&mut up, j));
                        up[p.max(q) as usize] = p.min(q);
                    }
                }
            }
            if tu == 0.0 {
                break;
            }
        }
        let mut sides = vec![(false, false); all.len()];
        for (i, c) in all.iter().enumerate() {
            let (above, below) = self.sides(c);
            let s = &mut sides[root(&mut up, i as u32) as usize];
            *s = (s.0 || above, s.1 || below);
        }
        for (i, c) in all.into_iter().enumerate() {
            let place = root(&mut up, i as u32);
            if sides[place as usize] == (true, true) {
                stack.push(Pair { exact: true, crosses: true, ..c });
            } else {
                self.grazing.push(c);
                self.places.push(place);
            }
        }
    }

    /// Whether the first surface goes more than the tolerance above the second
    /// one in a pair, and whether it goes below it, within both borders.
    fn sides(&self, c: &Pair) -> (bool, bool) {
        let room = 0.9 * self.tol;
        // The part of a cell within the border, in positions from -1 to 1.
        let inside = |s: &Side, c: &Cell| {
            let own = &s.patches[c.patch as usize];
            [0, 1].map(|k: usize| {
                let (a, b) = own.range[k];
                let at = |x: f64| ((x - a) / (b - a) - c.mid[k]) / c.half[k];
                let (from, to) = s.ends(k);
                (at(from).max(-1.0), at(to).min(1.0))
            })
        };
        let look = |(h, g, bend): (f64, [f64; 2], [f64; 3]), part| {
            let [low, high] = range_in(h, g, bend, part);
            (high.0 > room, low.0 < -room)
        };
        let part = inside(&self.a, &c.a);
        match &self.b {
            Against::Smooth(b) => self.expand(&c.a, b, 0.0).map_or((true, true), |e| {
                let k = 1.0 / e.long;
                look((e.value * k, e.slope.map(|x| x * k), e.bend.map(|x| x * k)), part)
            }),
            Against::Patches(b) => {
                let r = c.a.p - c.b.p + self.shift;
                let one = Facing::new(&c.a, &c.b, r, self.tol).map(|f| look((f.h, f.g, f.bend), part));
                let part = inside(b, &c.b);
                let two = Facing::new(&c.b, &c.a, -r, self.tol).map(|f| look((f.h, f.g, f.bend), part));
                let (one, two) = (one.unwrap_or((true, true)), two.unwrap_or((true, true)));
                let two = if c.a.n.dot(c.b.n) > 0.0 { (two.1, two.0) } else { two };
                (one.0 && two.0, one.1 && two.1)
            }
        }
    }

    /// Whether the surfaces only touch in a pair, as far as can be told from it
    /// alone: they are within tolerance of each other all over it, or one stays
    /// on one side of the other or passes through it by less than the tolerance.
    ///
    /// A branch that runs along the side of a cell also leaves the surface on
    /// one side in there. But at a branch the gap has a slope. Where surfaces
    /// touch it has none, up to what the tolerance allows.
    fn grazes(&self, c: &Pair) -> bool {
        let room = 0.9 * self.tol;
        let look = |h: f64, g: [f64; 2], bend: [f64; 3], error: f64| {
            let [low, high] = range_in(h, g, bend, [(-1.0, 1.0); 2]);
            let (above, below) = (low.0 - error > -room, high.0 + error < room);
            let soft = |[x, y]: [f64; 2]| {
                let slope = [g[0] + bend[0] * x + bend[1] * y, g[1] + bend[1] * x + bend[2] * y];
                (0..2).all(|k| {
                    let bend = bend[2 * k].abs() + bend[1].abs();
                    slope[k] * slope[k] <= SOFT * self.tol * bend
                })
            };
            (above && below) || (above && soft(low.1)) || (below && soft(high.1))
        };
        match &self.b {
            Against::Smooth(b) => self.expand(&c.a, b, 0.0).is_some_and(|e| {
                // In lengths.
                let k = 1.0 / e.long;
                look(e.value * k, e.slope.map(|x| x * k), e.bend.map(|x| x * k), e.error * k)
            }),
            Against::Patches(_) => {
                let r = c.a.p - c.b.p + self.shift;
                [(&c.a, &c.b, r), (&c.b, &c.a, -r)].into_iter().any(|(x, y, r)| {
                    Facing::new(x, y, r, self.tol)
                        .is_some_and(|f| look(f.h, f.g, f.bend, f.error + self.noise))
                })
            }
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

    /// Splits a cell, at a given place or near its middle.
    fn split(
        &self,
        c: &Pair,
        side: usize,
        axis: usize,
        at: Option<f64>,
        stack: &mut Vec<Pair>,
    ) -> Result<(), Fail> {
        let k = 2 * side + axis;
        let ranges = c.ranges();
        let (lo, hi) = ranges[k];
        if hi - lo < FINEST {
            return Err(Fail::Hard);
        }
        let cut = at.unwrap_or_else(|| round_middle(lo, hi));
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
                let (value, slope, e) = if let Some(e) = self.expand(&c.a, b, margin) {
                    let [uu, uv, vv] = e.bend.map(f64::abs);
                    (e.value, e.slope, e.error + 0.5 * (uu + vv) + uv)
                } else {
                    let near = b.around(c.a.p + self.shift, c.a.radius());
                    let Some(e) = self.error(&c.a, b, &near) else { return Some(ranges) };
                    (near.dist, c.a.d.map(|d| near.n.dot(d)), e + margin)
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
                            + along.norm() * margin;
                        if !limit(&mut x[2 * side + k], along.dot(p) * inv, reach * inv.abs()) {
                            return None;
                        }
                    }
                    // Along the other normal only this cell counts.
                    let n = other.n;
                    let e = own.off_along(n) + other.off_n + margin;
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

    /// Corner of a cell on the first surface, counted in patches.
    fn corner(&self, a: &Cell, k: usize) -> f64 {
        self.a.patches[a.patch as usize].at[k] as f64 + a.lo(k)
    }

    /// The way from `from` up to `to`, round a closed direction if need be.
    fn ahead(&self, k: usize, from: f64, to: f64) -> f64 {
        let d = to - from;
        if self.a.closed[k] { d.rem_euclid(self.a.spans[k] as f64) } else { d }
    }

    /// Whether the cells of a pair overlap a zone on both surfaces.
    fn meets(&self, z: &Zone, c: &Pair) -> bool {
        (0..2).all(|k| {
            let lo = self.corner(&c.a, k);
            let size = 2.0 * c.a.half[k];
            let (d, e) = (self.ahead(k, z.lo[k], lo), self.ahead(k, lo, z.lo[k]));
            if self.a.closed[k] {
                d < z.size[k] - FINEST || e < size - FINEST
            } else {
                lo < z.lo[k] + z.size[k] - FINEST && z.lo[k] < lo + size - FINEST
            }
        }) && self.meets_other(z, c)
    }

    fn meets_other(&self, z: &Zone, c: &Pair) -> bool {
        let Against::Patches(b) = &self.b else { return true };
        let at = b.patches[c.b.patch as usize].at;
        (0..2).all(|k| {
            let (lo, hi) = (at[k] as f64 + c.b.lo(k), at[k] as f64 + c.b.hi(k));
            overlaps(b, k, (lo, hi), z.other[k])
        })
    }

    /// How a zone affects a pair: `None` when it does not, `Some(None)` when
    /// the pair lies in the zone, or else the cell to split, the direction, and
    /// where.
    fn beside_zone(&self, c: &Pair) -> Option<Option<(usize, usize, Option<f64>)>> {
        for z in &self.zones {
            if !self.meets(z, c) {
                continue;
            }
            let at = self.a.patches[c.a.patch as usize].at;
            for k in 0..2 {
                for edge in [z.lo[k], z.lo[k] + z.size[k]] {
                    let mut x = edge - at[k] as f64;
                    if self.a.closed[k] {
                        x = x.rem_euclid(self.a.spans[k] as f64);
                    }
                    if x > c.a.lo(k) + FINEST && x < c.a.hi(k) - FINEST {
                        return Some(Some((0, k, Some(x))));
                    }
                }
            }
            if let Against::Patches(_) = &self.b {
                for k in 0..2 {
                    if 2.0 * c.b.half[k] > (z.other[k].1 - z.other[k].0).max(4.0 * FINEST) {
                        return Some(Some((1, k, None)));
                    }
                }
            }
            return Some(None);
        }
        None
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
                self.knots.push(Knot { p, arcs: SmallVec::new(), border, root: r });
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

    /// Joins the knots of every settled pair, then those around the zones.
    /// Returns the places of contact that branches run into.
    fn join(&mut self) -> Result<SmallVec<[u32; 4]>, Fail> {
        self.arcs.clear();
        self.knots.iter_mut().for_each(|k| k.arcs.clear());
        for i in 0..self.leaves.len() {
            let c = self.leaves[i];
            let axis = c.axis.unwrap_or(0) as usize;
            let mut ends = self.ends(&c)?;
            if ends.len() % 2 == 1 {
                return Err(Fail::Again);
            }
            ends.sort_unstable_by(|p, q| p.x[axis].total_cmp(&q.x[axis]).then(p.knot.cmp(&q.knot)));
            for w in ends.as_chunks::<2>().0 {
                self.link(Arc { leaf: i as u32, ends: *w });
            }
        }
        for z in 0..self.zones.len() {
            let zone = self.zones[z].clone();
            for knot in self.around_zone(&zone)? {
                let end = End { knot, x: [0.0; 4] };
                let middle = End { knot: ZONE | z as u32, x: [0.0; 4] };
                self.link(Arc { leaf: ZONE | z as u32, ends: [end, middle] });
            }
        }
        // Every knot that a pair asked for has an arc on both sides, unless the
        // curve ends there. Others lie inside a cell that was not cut at their
        // place. Outside the region there may be nothing on one side.
        let region = self.region.grow(-self.noise);
        let mut into = SmallVec::new();
        for i in 0..self.knots.len() {
            let k = &self.knots[i];
            let want = if k.border { 1 } else { 2 };
            let few = !k.arcs.is_empty() && k.arcs.len() < want;
            if k.arcs.len() > want {
                return Err(Fail::Again);
            }
            if few && region.contains(k.p) {
                // A branch also ends where the surfaces go on side by side.
                let near = |c: &Pair| c.a.p.dist(k.p - self.shift) <= c.a.radius() + self.tol;
                let mut fades = false;
                for (c, &place) in self.grazing.iter().zip(&self.places) {
                    if near(c) {
                        fades = true;
                        if place != FADES && !into.contains(&place) {
                            into.push(place);
                        }
                    }
                }
                if !fades {
                    return Err(Fail::Again);
                }
            }
        }
        Ok(into)
    }

    fn link(&mut self, arc: Arc) {
        let id = self.arcs.len() as u32;
        for (e, end) in arc.ends.iter().enumerate() {
            if end.knot & ZONE == 0 {
                self.knots[end.knot as usize].arcs.push(2 * id + e as u32);
            }
        }
        self.arcs.push(arc);
    }

    /// The knots on the border of a zone that belong to it.
    pub fn around_zone(&mut self, z: &Zone) -> Result<SmallVec<[u32; 8]>, Fail> {
        let mut others: SmallVec<[u32; 4]> = SmallVec::new();
        if let Against::Patches(b) = &mut self.b {
            for j in 0..b.spans[1] {
                for i in 0..b.spans[0] {
                    if overlaps(b, 0, (i as f64, i as f64 + 1.0), z.other[0])
                        && overlaps(b, 1, (j as f64, j as f64 + 1.0), z.other[1])
                    {
                        others.push(b.patch(i, j));
                    }
                }
            }
        } else {
            others.push(0);
        }
        let mut out = SmallVec::new();
        for axis in 0..2 {
            let cross = 1 - axis;
            let n = self.a.spans[axis] as f64;
            if self.a.closed[axis] && z.size[axis] == n {
                // The zone goes all the way round, as it does at a pole.
                continue;
            }
            for side in [0.0, z.size[axis]] {
                let mut x = z.lo[axis] + side;
                if self.a.closed[axis] && x >= n {
                    x -= n;
                }
                let (mut from, mut left) = (z.lo[cross], z.size[cross]);
                while left > 0.0 {
                    let seg = from.floor();
                    let part = left.min(seg + 1.0 - from);
                    let range = (from - seg, from - seg + part);
                    for &o in &others {
                        let ask = [range, (0.0, 1.0), (0.0, 1.0)];
                        for id in self.line(0, axis, x, seg as usize, o, ask)? {
                            let k = &self.knots[id as usize];
                            let meets = |i: usize, x: f64, e: f64| match &self.b {
                                Against::Patches(b) => {
                                    let y = b.patches[o as usize].at[i] as f64 + x;
                                    overlaps(b, i, (y - e, y + e), z.other[i])
                                }
                                Against::Smooth(_) => true,
                            };
                            if k.is_in(range, meets)? {
                                out.push(id);
                            }
                        }
                    }
                    from += part;
                    left -= part;
                    if self.a.closed[cross] && from >= self.a.spans[cross] as f64 {
                        from = 0.0;
                    }
                }
            }
        }
        Ok(out)
    }
}

/// Whether two ranges along `axis` overlap. The second may run past the ends
/// of a closed direction.
fn overlaps(s: &Side, axis: usize, a: (f64, f64), b: (f64, f64)) -> bool {
    let hit = |k: f64| a.0 + k <= b.1 && b.0 <= a.1 + k;
    let n = s.spans[axis] as f64;
    hit(0.0) || (s.closed[axis] && (hit(n) || hit(-n)))
}

/// The gap between two cells that are nearly parallel, `r` being the way from
/// the middle of `b` to that of `a`.
///
/// Bounds that hold for each cell alone add up how much both bend. But where
/// both bend alike the gap hardly bends, so this works with the difference. All
/// positions `x` on `a` and `y` on `b` count from -1 to 1, and `n` is the
/// normal of `b`.
///
/// A common point has `y = c + L x + e` with a small error `e`, from the
/// equation in the tangent plane. Put into the one along `n` this gives
/// `h + g x + x C x / 2 = 0` with a cubic error. The same number is the height
/// of `a` over `b` where that is no more than `margin`.
struct Facing {
    h: f64,
    g: [f64; 2],
    bend: [f64; 3],
    error: f64,
    /// Steps on `b` for those on `a`, one column for each.
    columns: [[f64; 2]; 2],
    dual: [f64; 2],
    /// How much steps on `b` can differ from those along its middle
    /// derivatives.
    loose: f64,
    /// The bends of `b`, added up, and the same times the error of `y`.
    size: [f64; 2],
    wide: [f64; 2],
}

impl Facing {
    #[inline(always)]
    fn new(a: &Cell, b: &Cell, r: Vec3, margin: f64) -> Option<Facing> {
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
        let columns = [[l[0][0], l[1][0]], [l[0][1], l[1][1]]];
        let bc = times_b(c);
        let bl = columns.map(times_b);
        // Bounds on the error of `y` and on what it does to the products with
        // `B`.
        let e = [0, 1]
            .map(|k: usize| a.off_along(b.dual[k]) + b.off_along(b.dual[k]) + dual[k] * margin);
        let size = [b0.abs() + b1.abs(), b1.abs() + b2.abs()];
        let wide = [b0.abs() * e[0] + b1.abs() * e[1], b1.abs() * e[0] + b2.abs() * e[1]];
        Some(Facing {
            h: n.dot(r) - 0.5 * dot(c, bc),
            g: [0, 1].map(|k| n.dot(a.d[k]) - dot(columns[k], bc)),
            bend: [
                a0 - dot(columns[0], bl[0]),
                a1 - dot(columns[0], bl[1]),
                a2 - dot(columns[1], bl[1]),
            ],
            error: a.rest_along(n)
                + b.rest_along(n)
                + e[0] * (size[0] + 0.5 * wide[0])
                + e[1] * (size[1] + 0.5 * wide[1]),
            columns,
            dual,
            loose,
            size,
            wide,
        })
    }
}

/// Judges two cells that are nearly parallel by the gap between them. Where it
/// has no zero, the pair is empty.
///
/// Take two common points on a line where only one position on `a` changes. The
/// step between them is a mean of the derivatives of either surface, and that
/// mean is the derivative half way, again with a cubic error. So the derivative
/// of the gap is zero half way. If it cannot be, the two are one.
fn side_by_side(a: &Cell, b: &Cell, r: Vec3, margin: f64, noise: f64) -> Verdict {
    let Some(f) = Facing::new(a, b, r, margin) else { return Verdict::Open(false) };
    if keeps_off_zero(f.h, f.g, f.bend, f.error + margin) {
        return Verdict::Empty;
    }
    let error = [0, 1].map(|k: usize| {
        // Steps on `b` for one along `k` on `a`.
        let step = [f.columns[k][0].abs(), f.columns[k][1].abs()];
        let more =
            (step[0] * b.turn[0] + step[1] * b.turn[1] + f.loose * a.turn[k]) / (1.0 - f.loose);
        let off = f.dual.map(|d| d * (a.turn[k] + more));
        let of_b = |i: usize| {
            (step[i] + off[i]) * (b.rest_d_along(i, b.n) + f.wide[i]) + off[i] * f.size[i]
        };
        a.rest_d_along(k, b.n) + of_b(0) + of_b(1) + noise
    });
    one_way(f.g, f.bend, error, a.len).map_or(Verdict::Open(false), |k| Verdict::Settled(k, 0.0))
}

/// The least and the largest value of `h + g x + x C x / 2` in a box, and where
/// they are.
fn range_in(
    h: f64,
    g: [f64; 2],
    c: [f64; 3],
    [u, v]: [(f64, f64); 2],
) -> [(f64, [f64; 2]); 2] {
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

/// Whether `h + g x + x C x / 2` is more than `error` away from zero for all `x`
/// from -1 to 1. The three numbers of `c` are those of the matrix.
fn keeps_off_zero(h: f64, g: [f64; 2], c: [f64; 3], error: f64) -> bool {
    // The least value of one part, `g x + c x^2 / 2`.
    let low = |g: f64, c: f64| if c > g { -0.5 * g * g / c } else { 0.5 * c - g };
    let side = h.signum();
    h.abs() + low(g[0].abs(), side * c[0]) + low(g[1].abs(), side * c[2]) - c[1].abs() > error
}

/// The direction in which `g x + x C x / 2` only rises or only falls, for all
/// `x` from -1 to 1 and with an error of the derivatives. If there is one, the
/// result is the other direction, over which the zeros are a graph. When both
/// do, the steeper one counts, by the lengths `len` of the steps.
fn one_way(g: [f64; 2], c: [f64; 3], error: [f64; 2], len: [f64; 2]) -> Option<u8> {
    let share = [0, 1].map(|k: usize| {
        let sure = g[k].abs() > c[2 * k].abs() + c[1].abs() + error[k];
        if sure { g[k].abs() / len[k].max(1e-300) } else { 0.0 }
    });
    if share == [0.0; 2] { None } else { Some(u8::from(share[0] >= share[1])) }
}
