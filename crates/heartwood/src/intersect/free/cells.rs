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

use super::other::{Against, Smooth};
use super::roots::{self, Roots};
use super::side::{Cell, Side};
use crate::math::{Aabb, Point, Vec3};
use smallvec::SmallVec;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Pairs looked at before giving up.
const BUDGET: u32 = 400_000;
/// Cells are not split below this part of a patch.
const FINEST: f64 = 1.0 / (1u64 << 46) as f64;

/// Marks the end of an arc at a crossing instead of a knot.
pub const ZONE: u32 = 1 << 31;

#[derive(Debug)]
pub enum Fail {
    /// The parts do not fit together. Another small shift may help.
    Again,
    /// The surfaces touch along a curve through this point.
    Along(Point),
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
    /// The parameter over which the intersection is known to be a graph: `u`
    /// and `v` of the first surface, then of the second.
    pub axis: Option<u8>,
    /// Bound on how much the direction of the intersection changes, in radian.
    pub turn: f64,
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
    border: bool,
    /// Position along the side, and on the patch of the other surface.
    t: f64,
    x: [f64; 2],
    /// Rounding error hides whether there is a point within this distance of
    /// the position.
    vague: Option<[f64; 3]>,
}

impl Knot {
    /// Whether the knot belongs to a part of the side, given by its range and
    /// what it needs to meet on the other surface.
    fn is_in(
        &self,
        range: (f64, f64),
        other: impl Fn(usize, f64, f64) -> bool,
    ) -> Result<bool, Fail> {
        if let Some(e) = self.vague {
            let near = self.t + e[0] >= range.0 && self.t - e[0] <= range.1;
            if near && (0..2).all(|k| other(k, self.x[k], e[k + 1])) {
                return Err(Fail::Again);
            }
            return Ok(false);
        }
        Ok(within(self.t, range.0, range.1) && (0..2).all(|k| other(k, self.x[k], 0.0)))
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
    lines: HashMap<Key, (u32, u32), BuildHasherDefault<Mixer>>,
    pub steps: u32,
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
            zone_size: 0.08,
            zones: Vec::new(),
            knots: Vec::new(),
            arcs: Vec::new(),
            leaves: Vec::new(),
            lines: HashMap::default(),
            steps: 0,
        }
    }

    /// Finds all zones, knots and arcs.
    pub fn run(&mut self, starts: &[(u32, u32)], shift: Vec3) -> Result<(), Fail> {
        self.shift = shift;
        self.zones.clear();
        self.knots.clear();
        self.arcs.clear();
        self.leaves.clear();
        self.lines.clear();
        self.steps = 0;
        self.tips()?;
        let mut stack: Vec<Pair> = Vec::with_capacity(64);
        for &(i, j) in starts {
            let a = self.a.cell(i, [0.5; 2], [0.5; 2]);
            let b = match &self.b {
                Against::Smooth(_) => Cell::default(),
                Against::Patches(b) => b.cell(j, [0.5; 2], [0.5; 2]),
            };
            stack.push(Pair { a, b, axis: None, turn: 0.0 });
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
        self.join()
    }

    fn explore(&mut self, stack: &mut Vec<Pair>) -> Result<(), Fail> {
        while let Some(mut c) = stack.pop() {
            self.steps += 1;
            if self.steps > BUDGET {
                return Err(Fail::Hard);
            }
            if let Some(cut) = self.beside_zone(&c) {
                match cut {
                    None => {}
                    Some((side, axis)) => self.split(&c, side, axis, stack)?,
                }
                continue;
            }
            match self.judge(&c) {
                Verdict::Empty => {}
                Verdict::Settled(axis, turn) => {
                    if c.axis.is_none() {
                        c.axis = Some(axis);
                    }
                    c.turn = turn;
                    self.leaves.push(c);
                }
                Verdict::Open(_) if c.axis.is_some() => self.leaves.push(c),
                Verdict::Open(flat) => {
                    if flat && self.touch(&c)? {
                        // A new zone may hold this pair or cut it.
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

    /// What a pair can hold, from the bounds on its cells.
    fn judge(&self, c: &Pair) -> Verdict {
        let a = &c.a;
        // A cell of the first surface must reach the region.
        let (mid, half) = (self.region.center(), self.region.size() * 0.5);
        let (d, e) = (a.p - mid, a.d[0].abs() + a.d[1].abs());
        let out = |k: usize| d[k].abs() > e[k] + a.off + half[k];
        if out(0) || out(1) || out(2) {
            return Verdict::Empty;
        }
        match &self.b {
            Against::Smooth(b) => self.judge_smooth(a, b),
            Against::Patches(_) => self.judge_patches(a, &c.b),
        }
    }

    fn judge_smooth(&self, a: &Cell, b: &Smooth) -> Verdict {
        let near = b.around(a.p + self.shift, a.radius());
        if near.dist.abs() > near.reach + self.tol {
            return Verdict::Empty;
        }
        if near.bend.is_infinite() {
            return Verdict::Open(false);
        }
        let across = b.across(near.n, a.d[0]) + b.across(near.n, a.d[1]) + a.off;
        let e = a.off_along(near.n) + 0.5 * near.bend * across * across + self.noise;
        let slopes = [near.n.dot(a.d[0]), near.n.dot(a.d[1])];
        if near.dist.abs() > slopes[0].abs() + slopes[1].abs() + e + self.tol {
            return Verdict::Empty;
        }
        let tilt = near.bend * across;
        let c = a.n.dot(near.n).abs().min(1.0);
        let s = (1.0 - c * c).sqrt();
        let mut best = (0.0, 0u8);
        for k in 0..2 {
            let slack = a.turn_n[k] * c + a.turn[k] * s + (a.len[k] + a.turn[k]) * tilt;
            let slope = near.n.dot(a.way[k]).abs();
            let share = slope / a.len[k].max(1e-300);
            if slope > slack && share > best.0 {
                best = (share, 1 - k as u8);
            }
        }
        if best.0 > 0.0 {
            return Verdict::Settled(best.1, (a.tilt + tilt) / s.max(1e-300));
        }
        Verdict::Open(a.tilt + tilt < 0.6)
    }

    fn judge_patches(&self, a: &Cell, b: &Cell) -> Verdict {
        let r = a.p - b.p + self.shift;
        // Cells closer than the tolerance stay, so that touching is noticed.
        let off = a.off + b.off + self.tol;
        let reach = a.d[0].abs() + a.d[1].abs() + b.d[0].abs() + b.d[1].abs();
        let r_abs = r.abs();
        if r_abs.x > reach.x + off || r_abs.y > reach.y + off || r_abs.z > reach.z + off {
            return Verdict::Empty;
        }
        // Try to separate the cells along both normals and along the line
        // between the two middles.
        let gap = |d: Vec3, l: f64| {
            let reach = d.dot(a.d[0]).abs()
                + d.dot(a.d[1]).abs()
                + d.dot(b.d[0]).abs()
                + d.dot(b.d[1]).abs();
            l > reach + a.off_along(d) + b.off_along(d) + self.tol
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
                let slack = x.turn_n[k] * c + x.turn[k] * s + (x.len[k] + x.turn[k]) * y.tilt;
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
        Verdict::Open(a.tilt + b.tilt < 0.6)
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

    fn split(&self, c: &Pair, side: usize, axis: usize, stack: &mut Vec<Pair>) -> Result<(), Fail> {
        let cell = if side == 0 { &c.a } else { &c.b };
        if cell.half[axis] < FINEST {
            return Err(Fail::Hard);
        }
        match (side, &self.b) {
            (0, _) => stack.extend(self.a.halves(cell, axis).map(|a| Pair { a, ..*c })),
            (_, Against::Patches(b)) => {
                stack.extend(b.halves(cell, axis).map(|b| Pair { b, ..*c }))
            }
            _ => {}
        }
        Ok(())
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
                d < z.size[k] || e < size
            } else {
                lo < z.lo[k] + z.size[k] && z.lo[k] < lo + size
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
    /// the pair lies in the zone, or else the cell to split and the direction.
    fn beside_zone(&self, c: &Pair) -> Option<Option<(usize, usize)>> {
        for z in &self.zones {
            if !self.meets(z, c) {
                continue;
            }
            for k in 0..2 {
                let d = self.ahead(k, z.lo[k], self.corner(&c.a, k));
                if d < 0.0 || d + 2.0 * c.a.half[k] > z.size[k] {
                    return Some(Some((0, k)));
                }
            }
            if let Against::Patches(_) = &self.b {
                for k in 0..2 {
                    if 2.0 * c.b.half[k] > (z.other[k].1 - z.other[k].0).max(4.0 * FINEST) {
                        return Some(Some((1, k)));
                    }
                }
            }
            return Some(None);
        }
        None
    }

    /// The knots on a whole patch side: where parameter `axis` of a surface is
    /// at `x`, in patches, along span `seg`, against a patch of the other one.
    fn line(
        &mut self,
        side: usize,
        axis: usize,
        x: f64,
        seg: usize,
        other: u32,
    ) -> Result<std::ops::Range<u32>, Fail> {
        let s = match (side, &self.b) {
            (0, _) => &self.a,
            (_, Against::Patches(b)) => b,
            _ => return Ok(0..0),
        };
        let n = s.spans[axis];
        let x = if s.closed[axis] && x == n as f64 { 0.0 } else { x };
        let border = s.is_border(axis, x);
        let tag = side as u64 | (axis as u64) << 1 | (seg as u64) << 2 | (other as u64) << 32;
        let key = (x.to_bits(), tag);
        if let Some(&(i, j)) = self.lines.get(&key) {
            return Ok(i..j);
        }
        let i = (x as usize).min(n - 1);
        let at = if axis == 0 { (i, seg) } else { (seg, i) };
        let first = self.knots.len() as u32;
        let (thread, found): (_, Roots) = match (side, &mut self.b) {
            (0, Against::Smooth(b)) => {
                let id = self.a.patch(at.0, at.1);
                let c = self.a.thread(id, axis, x - i as f64);
                let r = roots::on_smooth(&c, b, self.shift, self.noise)?;
                (c, r)
            }
            (0, Against::Patches(b)) => {
                let id = self.a.patch(at.0, at.1);
                let c = self.a.thread(id, axis, x - i as f64);
                let r = roots::on_patch(&c, b, other, self.shift, self.noise)?;
                (c, r)
            }
            (_, Against::Patches(b)) => {
                let id = b.patch(at.0, at.1);
                let c = b.thread(id, axis, x - i as f64);
                let r = roots::on_patch(&c, &self.a, other, -self.shift, self.noise)?;
                (c, r)
            }
            _ => return Ok(0..0),
        };
        // Every place belongs to one patch: its end belongs to the next one.
        let s = match (side, &self.b) {
            (1, Against::Patches(b)) => b,
            _ => &self.a,
        };
        let last = seg + 1 == s.spans[1 - axis] && !s.closed[1 - axis];
        let o = match (side, &self.b) {
            (0, Against::Patches(b)) => Some(b),
            (1, _) => Some(&self.a),
            _ => None,
        };
        let ends = |k: usize| {
            o.is_some_and(|o| o.patches[other as usize].at[k] + 1 == o.spans[k] && !o.closed[k])
        };
        let ends = [ends(0), ends(1)];
        let own = |x: f64, last: bool| x >= 0.0 && (x < 1.0 || (last && x <= 1.0));
        for r in found {
            let vague = r.vague.then_some(r.slack);
            if vague.is_some()
                || own(r.t, last) && (o.is_none() || (own(r.x[0], ends[0]) && own(r.x[1], ends[1])))
            {
                let p = thread.d1(r.t).0;
                self.knots.push(Knot { p, arcs: SmallVec::new(), border, t: r.t, x: r.x, vague });
            }
        }
        let range = (first, self.knots.len() as u32);
        self.lines.insert(key, range);
        Ok(range.0..range.1)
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
                    let local = own.mid[axis] + s * own.half[axis];
                    let x = at[axis] as f64 + local;
                    for id in self.line(side, axis, x, at[cross], other.patch)? {
                        let k = &self.knots[id as usize];
                        let meets = |i: usize, x: f64, e: f64| {
                            let (lo, hi) = (other.lo(i), other.hi(i));
                            sides == 1
                                || if e > 0.0 {
                                    x + e >= lo && x - e <= hi
                                } else {
                                    within(x, lo, hi)
                                }
                        };
                        if !k.is_in((own.lo(cross), own.hi(cross)), meets)? {
                            continue;
                        }
                        let mut x = [0.0; 4];
                        x[2 * side + axis] = local;
                        x[2 * side + cross] = k.t;
                        if sides == 2 {
                            x[2 - 2 * side] = k.x[0];
                            x[3 - 2 * side] = k.x[1];
                        }
                        out.push(End { knot: id, x });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Joins the knots of every settled pair, then those around the zones.
    fn join(&mut self) -> Result<(), Fail> {
        for i in 0..self.leaves.len() {
            let c = self.leaves[i];
            let axis = c.axis.unwrap_or(0) as usize;
            let mut ends = self.ends(&c)?;
            if ends.len() % 2 == 1 {
                return Err(Fail::Again);
            }
            ends.sort_unstable_by(|p, q| p.x[axis].total_cmp(&q.x[axis]).then(p.knot.cmp(&q.knot)));
            for w in ends.chunks_exact(2) {
                self.link(Arc { leaf: i as u32, ends: [w[0], w[1]] });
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
        for i in 0..self.knots.len() {
            let k = &self.knots[i];
            let want = if k.border { 1 } else { 2 };
            let few = !k.arcs.is_empty() && k.arcs.len() < want;
            if k.arcs.len() > want || (few && region.contains(k.p)) {
                return Err(Fail::Again);
            }
        }
        Ok(())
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
            for side in [0.0, z.size[axis]] {
                let n = self.a.spans[axis] as f64;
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
                        for id in self.line(0, axis, x, seg as usize, o)? {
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
