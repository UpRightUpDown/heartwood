//! Proof that the walls of a sweep meet only where they should.
//!
//! The walls over one wire form a sheet: a grid of patches that goes around the
//! wire in `u` and along the sweep in `v`. A patch lies within the hull of its
//! control points, and its two directions within the cones of the steps between
//! them. That settles all pairs of patches:
//!
//! * Patches that do not touch are apart when a plane fits between their hulls.
//! * The way from a point of a patch to a point of itself or of a neighbour is
//!   a sum of steps in `u` and steps in `v`. It cannot come back to where it
//!   began while no step in `u` can be opposite or parallel to one in `v`.
//! * At an apex, or at a corner that they share, patches are apart when a plane
//!   through it fits between them.
//!
//! What a pair does not show, its halves may. The search ends when the pieces
//! are as small as [`TOL`], and then the sweep is refused.

use super::contact;
use super::profile::{Segment, Wire};
use crate::TOL;
use crate::geom::nurbs::Hom;
use crate::math::vec::vec2;
use crate::math::{Aabb, Frame, Point, Vec3};
use smallvec::SmallVec;

const U: usize = 0;
const V: usize = 1;

/// Which wall a patch belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Tag {
    pub column: u32,
    pub layer: u32,
}

/// The walls over one wire, row after row along the sweep.
pub(super) struct Sheet {
    /// Number of patches around the wire.
    pub around: usize,
    /// The last row goes on in the first one.
    pub closed: bool,
    /// Whether all walls run together in one point at either end.
    pub apex: [bool; 2],
    pub patches: Vec<Patch>,
}

/// Control points of one polynomial or rational piece, `u` running fastest.
#[derive(Clone)]
pub(super) struct Patch {
    pub tag: Tag,
    pub degree: [usize; 2],
    pub net: Vec<Hom>,
}

/// A flat end, with `z` along the sweep.
#[derive(Clone, Copy)]
pub(super) struct Lid<'a> {
    pub plane: Frame,
    pub segs: &'a [Segment],
    pub wires: &'a [Wire],
    /// Whether the first row starts on it, and whether the last one ends on it.
    pub touch: [bool; 2],
}

/// All positive sums of some steps are along `axis + d + e`, for a `d` square to
/// `axis` that is no longer than `open`, and an `e` along the axis of the other
/// direction of the patch that is no longer than `skew`.
#[derive(Clone, Copy, Debug)]
struct Cone {
    axis: Vec3,
    open: f64,
    skew: f64,
}

struct Cell {
    tag: Tag,
    sheet: u32,
    degree: [usize; 2],
    net: Vec<Hom>,
    pts: Vec<Point>,
    bbox: Aabb,
    cones: [Cone; 2],
    /// Length along `u` and `v`.
    long: [f64; 2],
    /// How much the directions change along `u` and along `v`.
    turn: [f64; 2],
    apex: [bool; 2],
    /// The halves along `u` and along `v`, once they were needed.
    halves: [Option<[u32; 2]>; 2],
}

#[derive(Clone, Copy, Debug)]
enum Task {
    /// A patch and itself.
    One(u32),
    /// The second follows the first along `u` or `v`.
    Beside(u32, u32, usize),
    /// The patches share a corner, which is at these ends of the first in `u`
    /// and `v`.
    Corner(u32, u32, [usize; 2]),
    /// No more than an apex in common.
    Apart(u32, u32),
    /// A patch and an end of the sweep. It may touch that end with its low or
    /// high side in `v`.
    Lid(u32, usize, Option<usize>),
}

/// Checks all walls against each other and against the ends. Returns two walls
/// that meet, or a wall twice if it meets itself or an end.
pub(super) fn clear(sheets: Vec<Sheet>, lids: &[Lid]) -> Result<(), (Tag, Tag)> {
    let mut cells: Vec<Cell> = Vec::new();
    let mut tasks: Vec<Task> = Vec::new();
    let all = bounds(sheets.iter().flat_map(|s| &s.patches));
    let mut grids: Vec<(usize, usize, usize, bool)> = Vec::with_capacity(sheets.len());
    for (s, sheet) in sheets.into_iter().enumerate() {
        let (mut around, mut patches) = (sheet.around, sheet.patches);
        // Neighbours on both sides must be different patches.
        while around < 3 {
            patches = patches.iter().flat_map(|p| halved(p, U)).collect();
            around *= 2;
        }
        let mut rows = patches.len() / around;
        while sheet.closed && rows < 3 {
            let rest: Vec<Patch> = std::mem::take(&mut patches);
            for row in rest.chunks(around) {
                let two: Vec<[Patch; 2]> = row.iter().map(|p| halved(p, V)).collect();
                (0..2).for_each(|i| patches.extend(two.iter().map(|t| t[i].clone())));
            }
            rows *= 2;
        }
        let first = cells.len();
        for (i, p) in patches.into_iter().enumerate() {
            let row = i / around;
            let apex = [sheet.apex[0] && row == 0, sheet.apex[1] && row + 1 == rows];
            cells.push(Cell::new(centred(p, &all), s as u32, apex, all.diagonal()));
        }
        grids.push((first, around, rows, sheet.closed));
        let at = |k: usize, j: usize| (first + j % rows * around + k % around) as u32;
        for j in 0..rows {
            let above = j + 1 < rows || sheet.closed;
            for k in 0..around {
                tasks.push(Task::One(at(k, j)));
                tasks.push(Task::Beside(at(k, j), at(k + 1, j), U));
                if above {
                    tasks.push(Task::Beside(at(k, j), at(k, j + 1), V));
                    tasks.push(Task::Corner(at(k, j), at(k + 1, j + 1), [1, 1]));
                    tasks.push(Task::Corner(at(k + 1, j), at(k, j + 1), [0, 1]));
                }
                for (i, l) in lids.iter().enumerate() {
                    let low = (l.touch[0] && j == 0).then_some(0);
                    let high = (l.touch[1] && j + 1 == rows).then_some(1);
                    tasks.push(Task::Lid(at(k, j), i, low.or(high)));
                }
            }
        }
    }
    let touching = |i: usize, j: usize| {
        let at = |i: usize| grids.partition_point(|g| g.0 <= i) - 1;
        let (a, b) = (at(i), at(j));
        let (first, around, rows, closed) = grids[a];
        let near = |x: usize, y: usize, n: usize, ring: bool| {
            x.abs_diff(y) <= 1 || ring && x.abs_diff(y) + 1 == n
        };
        let (i, j) = (i - first, j.wrapping_sub(first));
        a == b
            && near(i % around, j % around, around, true)
            && near(i / around, j / around, rows, closed)
    };
    // Only patches whose boxes come close need a look.
    let long = all.size();
    let along = |v: Vec3| {
        if long.x >= long.y.max(long.z) {
            v.x
        } else if long.y >= long.z {
            v.y
        } else {
            v.z
        }
    };
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_unstable_by(|&i, &j| along(cells[i].bbox.min).total_cmp(&along(cells[j].bbox.min)));
    for (n, &i) in order.iter().enumerate() {
        let end = along(cells[i].bbox.max) + TOL;
        for &j in &order[n + 1..] {
            if along(cells[j].bbox.min) > end {
                break;
            }
            if gap(&cells[i].bbox, &cells[j].bbox) <= TOL && !touching(i.min(j), i.max(j)) {
                tasks.push(Task::Apart(i as u32, j as u32));
            }
        }
    }
    settle(cells, tasks, lids, &all)
}

/// Checks only some groups of walls against each other, which do not touch. A
/// group can hold one of the ends, which is then checked with it.
pub(super) fn clear_pairs(
    groups: Vec<Vec<Patch>>,
    pairs: &[[usize; 2]],
    lids: &[(usize, Lid)],
) -> Result<(), (Tag, Tag)> {
    let all = bounds(groups.iter().flatten());
    let mut cells: Vec<Cell> = Vec::new();
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::with_capacity(groups.len());
    for group in groups {
        let first = cells.len();
        let cell = |p| Cell::new(centred(p, &all), 0, [false; 2], all.diagonal());
        cells.extend(group.into_iter().map(cell));
        ranges.push(first..cells.len());
    }
    let mut tasks: Vec<Task> = Vec::new();
    for [i, j] in pairs {
        for a in ranges[*i].clone() {
            let close = |b: &usize| gap(&cells[a].bbox, &cells[*b].bbox) <= TOL;
            let near = ranges[*j].clone().filter(close);
            tasks.extend(near.map(|b| Task::Apart(a as u32, b as u32)));
        }
        for (l, (home, _)) in lids.iter().enumerate() {
            for (at, other) in [(i, j), (j, i)] {
                if home == at {
                    let walls = ranges[*other].clone();
                    tasks.extend(walls.map(|k| Task::Lid(k as u32, l, None)));
                }
            }
        }
    }
    let lids: Vec<Lid> = lids.iter().map(|l| l.1).collect();
    settle(cells, tasks, &lids, &all)
}

fn bounds<'a>(patches: impl Iterator<Item = &'a Patch>) -> Aabb {
    Aabb::from_points(patches.flat_map(|p| &p.net).map(place))
}

/// The origin near the walls keeps rounding small.
fn centred(mut p: Patch, all: &Aabb) -> Patch {
    let o = all.center();
    for h in &mut p.net {
        (h[0], h[1], h[2]) = (h[0] - o.x * h[3], h[1] - o.y * h[3], h[2] - o.z * h[3]);
    }
    p
}

/// Works through the tasks and all that comes from them.
fn settle(
    cells: Vec<Cell>,
    mut tasks: Vec<Task>,
    lids: &[Lid],
    all: &Aabb,
) -> Result<(), (Tag, Tag)> {
    let (o, size) = (all.center(), all.diagonal());
    let lids: Vec<Lid> =
        lids.iter().map(|l| Lid { plane: l.plane.at(l.plane.o - o), ..*l }).collect();
    let most = 20_000 + 100 * cells.len();
    let mut proof = Proof { cells, size, most };
    while let Some(t) = tasks.pop() {
        if !proof.done(t, &lids) {
            proof.split(t, &mut tasks)?;
        }
    }
    Ok(())
}

struct Proof {
    cells: Vec<Cell>,
    size: f64,
    /// When there are more cells than this the search is given up.
    most: usize,
}

impl Proof {
    fn done(&self, t: Task, lids: &[Lid]) -> bool {
        let c = |i: u32| &self.cells[i as usize];
        match t {
            Task::One(i) => ahead(&[c(i)]),
            Task::Beside(i, j, _) => ahead(&[c(i), c(j)]),
            Task::Corner(i, j, at) => {
                let (a, [m, n]) = (c(i), c(i).degree);
                ahead(&[a, c(j)]) || {
                    let corner = a.pts[at[1] * n * (m + 1) + at[0] * m];
                    fan(a, c(j), corner, 1e-13 * self.size)
                }
            }
            Task::Apart(i, j) => {
                let (a, b) = (c(i), c(j));
                match shared(a, b) {
                    [false, false] => between(a, b),
                    [true, true] => false,
                    [low, _] => {
                        // All of the last row is in the apex too, up to rounding.
                        let top = if low { 0 } else { a.pts.len() - 1 };
                        fan(a, b, a.pts[top], 1e-13 * self.size)
                    }
                }
            }
            Task::Lid(i, l, Some(_)) => {
                let ([u, v], z) = (&c(i).cones, lids[l].plane.z);
                v.axis.dot(z) > v.open + v.skew * u.axis.dot(z).abs() + 1e-12
            }
            Task::Lid(i, l, None) => beyond(c(i), &lids[l]),
        }
    }

    fn halves(&mut self, i: u32, way: usize) -> [u32; 2] {
        if let Some(h) = self.cells[i as usize].halves[way] {
            return h;
        }
        let c = &self.cells[i as usize];
        let whole = Patch { tag: c.tag, degree: c.degree, net: c.net.clone() };
        let (sheet, apex) = (c.sheet, c.apex);
        let at = self.cells.len() as u32;
        for (k, p) in halved(&whole, way).into_iter().enumerate() {
            let apex = if way == U { apex } else { [apex[0] && k == 0, apex[1] && k == 1] };
            self.cells.push(Cell::new(p, sheet, apex, self.size));
        }
        self.cells[i as usize].halves[way] = Some([at, at + 1]);
        [at, at + 1]
    }

    /// Replaces a pair that is still open by pairs of halves.
    fn split(&mut self, t: Task, out: &mut Vec<Task>) -> Result<(), (Tag, Tag)> {
        let (i, j) = match t {
            Task::One(i) | Task::Lid(i, ..) => (i, i),
            Task::Beside(i, j, _) | Task::Corner(i, j, _) | Task::Apart(i, j) => (i, j),
        };
        let (a, b) = (&self.cells[i as usize], &self.cells[j as usize]);
        let largest = a.bbox.diagonal().max(b.bbox.diagonal());
        if !(largest > TOL) || self.cells.len() > self.most {
            return Err((a.tag, b.tag));
        }
        let ends = shared(a, b);
        // Halves of flat patches show no more than the whole.
        let flat = |c: &Cell| c.cones.iter().all(|c| c.open < 1e-9);
        if !matches!(t, Task::Apart(..) | Task::Lid(..)) && flat(a) && flat(b) {
            return Err((a.tag, b.tag));
        }
        let turn = |w: usize| a.turn[w].max(b.turn[w]);
        let bent = if turn(U) >= turn(V) { U } else { V };
        let longer = |c: &Cell| if c.long[U] >= c.long[V] { U } else { V };
        let ways = [longer(a), longer(b)];
        let first = a.bbox.diagonal() >= b.bbox.diagonal();
        match t {
            Task::One(i) => {
                let [l, r] = self.halves(i, bent);
                out.extend([Task::One(l), Task::One(r), Task::Beside(l, r, bent)]);
            }
            Task::Beside(i, j, d) => {
                let (p, q) = (self.halves(i, bent), self.halves(j, bent));
                if bent == d {
                    out.extend(
                        [(p[0], q[0]), (p[0], q[1]), (p[1], q[1])].map(|(a, b)| Task::Apart(a, b)),
                    );
                    out.push(Task::Beside(p[1], q[0], d));
                } else {
                    // The first is on the low side along `d`.
                    let at = |k: usize| if d == U { [1, k] } else { [k, 1] };
                    out.push(Task::Corner(p[0], q[1], at(1)));
                    out.push(Task::Corner(p[1], q[0], at(0)));
                    out.push(Task::Beside(p[0], q[0], d));
                    out.push(Task::Beside(p[1], q[1], d));
                }
            }
            Task::Corner(i, j, at) => {
                let (p, q) = (self.halves(i, bent), self.halves(j, bent));
                let k = at[bent];
                out.push(Task::Apart(p[1 - k], q[k]));
                out.push(Task::Apart(p[1 - k], q[1 - k]));
                out.push(Task::Apart(p[k], q[k]));
                out.push(Task::Corner(p[k], q[1 - k], at));
            }
            Task::Apart(i, j) => match ends {
                [false, false] => {
                    let h = if first { self.halves(i, ways[0]) } else { self.halves(j, ways[1]) };
                    out.extend(
                        h.map(|h| if first { Task::Apart(h, j) } else { Task::Apart(i, h) }),
                    );
                }
                _ => {
                    let way = if ends == [true, true] { V } else { bent };
                    let (p, q) = (self.halves(i, way), self.halves(j, way));
                    for a in p {
                        out.extend(q.map(|b| Task::Apart(a, b)));
                    }
                }
            },
            Task::Lid(i, l, touch) => {
                let way = if touch.is_some() { bent } else { ways[0] };
                for (k, h) in self.halves(i, way).into_iter().enumerate() {
                    let touch = if way == U { touch } else { touch.filter(|&t| t == k) };
                    out.push(Task::Lid(h, l, touch));
                }
            }
        }
        Ok(())
    }
}

/// How far two boxes are apart along one of the axes, negative when they overlap.
fn gap(a: &Aabb, b: &Aabb) -> f64 {
    (a.min - b.max).max(b.min - a.max).max_elem()
}

fn sum(v: impl Iterator<Item = Vec3>) -> Vec3 {
    v.fold(Vec3::ZERO, |s, x| s + x)
}

fn place(h: &Hom) -> Point {
    Vec3::new(h[0], h[1], h[2]) / h[3]
}

/// Both halves of a patch along one of its directions.
fn halved(p: &Patch, way: usize) -> [Patch; 2] {
    let [m, n] = p.degree.map(|d| d + 1);
    let (count, step, rows, next) = if way == U { (m, 1, n, m) } else { (n, m, m, 1) };
    let (mut l, mut r) = (p.clone(), p.clone());
    for row in 0..rows {
        let at = |i: usize| row * next + i * step;
        for k in 0..count {
            l.net[at(k)] = r.net[at(0)];
            for i in 0..count - 1 - k {
                let (a, b) = (r.net[at(i)], r.net[at(i + 1)]);
                r.net[at(i)] = std::array::from_fn(|c| 0.5 * (a[c] + b[c]));
            }
        }
    }
    [l, r]
}

impl Cell {
    fn new(p: Patch, sheet: u32, apex: [bool; 2], size: f64) -> Cell {
        let pts: Vec<Point> = p.net.iter().map(place).collect();
        let bbox = Aabb::from_points(pts.iter().copied());
        let mut c = Cell {
            tag: p.tag,
            sheet,
            degree: p.degree,
            net: p.net,
            pts,
            bbox,
            cones: [Cone { axis: Vec3::ZERO, open: f64::INFINITY, skew: 0.0 }; 2],
            long: [0.0; 2],
            turn: [0.0; 2],
            apex,
            halves: [None; 2],
        };
        let axes = [U, V].map(|way| c.axis(way));
        for way in [U, V] {
            c.look_along(way, axes, 4.0 * f64::EPSILON * size);
        }
        c
    }

    /// The mean direction along `u` or `v`.
    fn axis(&self, way: usize) -> Option<Vec3> {
        let m = self.degree[U] + 1;
        let step = if way == U { 1 } else { m };
        let steps = (0..self.pts.len() - step)
            .filter(|i| way == V || i % m + 1 < m)
            .map(|i| self.pts[i + step] - self.pts[i]);
        sum(steps.filter_map(|d| d.try_unit())).try_unit()
    }

    /// Finds the cone of the steps along `u` or `v`, their length, and how much
    /// they turn.
    fn look_along(&mut self, way: usize, axes: [Option<Vec3>; 2], noise: f64) {
        let [m, n] = self.degree.map(|d| d + 1);
        let (count, step, rows, next) = if way == U { (m, 1, n, m) } else { (n, m, m, 1) };
        let at = |row: usize, i: usize| row * next + i * step;
        // Each step with what may be missing from it, along the other axis and
        // in any direction.
        let mut steps: SmallVec<[(Vec3, f64, f64); 32]> = SmallVec::new();
        let mut units: SmallVec<[Vec3; 32]> = SmallVec::new();
        for row in 0..rows {
            let mut long = 0.0;
            for i in 1..count {
                let d = self.pts[at(row, i)] - self.pts[at(row, i - 1)];
                let l = d.norm();
                long += l;
                // Rows that are one point have no direction.
                units.push(if l > 4.0 * noise { d / l } else { Vec3::ZERO });
                steps.push((d, 0.0, noise));
            }
            self.long[way] = self.long[way].max(long);
        }
        // Where the weights do not go together from step to step, the mean of
        // the steps is off by a part of the way from row to row.
        let other = axes[1 - way].unwrap_or(Vec3::ZERO);
        for i in 1..count {
            let ratio = |row: usize| self.net[at(row, i)][3] / self.net[at(row, i - 1)][3];
            let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
            (0..rows).for_each(|r| (lo, hi) = (lo.min(ratio(r)), hi.max(ratio(r))));
            let k = hi / lo - 1.0;
            if k > 1e-14 {
                let first = self.pts[at(0, i)];
                let (mut far, mut wide) = ([0.0f64; 2], 0.0f64);
                for r in 1..rows {
                    let d = self.pts[at(r, i)] - first;
                    let x = d.dot(other);
                    far = [far[0].min(x), far[1].max(x)];
                    wide = wide.max((d - other * x).norm());
                }
                for r in 0..rows {
                    let s = &mut steps[r * (count - 1) + i - 1];
                    s.1 += k * (far[1] - far[0]);
                    s.2 += 2.0 * k * wide;
                }
            }
        }
        let Some(axis) = axes[way] else { return };
        let (mut open, mut skew) = (0.0f64, 0.0f64);
        for ((d, along, off), u) in steps.iter().zip(&units) {
            if *u == Vec3::ZERO {
                continue;
            }
            let ahead = d.dot(axis) - off;
            if ahead > 0.0 {
                open = open.max((d.reject(axis).norm() + off) / ahead);
                skew = skew.max(along / ahead);
            } else {
                open = f64::INFINITY;
            }
        }
        self.cones[way] = Cone { axis, open, skew };
        // Between the first and the last step of a row, and between rows.
        let bend = |a: Vec3, b: Vec3| {
            if a == Vec3::ZERO || b == Vec3::ZERO { 0.0 } else { 1.0 - a.dot(b) }
        };
        let last = count - 2;
        let unit = |row: usize, i: usize| units[row * (count - 1) + i];
        for row in [0, rows - 1] {
            self.turn[way] = self.turn[way].max(bend(unit(row, 0), unit(row, last)));
        }
        for i in [0, last] {
            self.turn[1 - way] = self.turn[1 - way].max(bend(unit(0, i), unit(rows - 1, i)));
        }
    }
}

/// Whether every step in `u` and every step in `v`, of any of the cells, turn the
/// same way about one direction.
fn ahead(cells: &[&Cell]) -> bool {
    let up = |u: &Cone, v: &Cone| u.axis.cross(v.axis);
    let normals = cells.iter().filter_map(|c| up(&c.cones[U], &c.cones[V]).try_unit());
    let Some(z) = sum(normals).try_unit() else { return false };
    cells.iter().all(|a| {
        cells.iter().all(|b| {
            let (u, v) = (&a.cones[U], &b.cones[V]);
            let (p, q) = (a.cones[V].axis, b.cones[U].axis);
            let mut off = u.open + v.open + u.open * v.open;
            if u.skew + v.skew > 0.0 {
                off += u.skew * (p.cross(v.axis).norm() + v.open + v.skew)
                    + v.skew * (q.cross(u.axis).norm() + u.open);
            }
            up(u, v).dot(z) > off + 1e-12
        })
    })
}

/// The ends at which two cells meet in one apex.
fn shared(a: &Cell, b: &Cell) -> [bool; 2] {
    let same = a.sheet == b.sheet;
    [same && a.apex[0] && b.apex[0], same && a.apex[1] && b.apex[1]]
}

/// Whether a plane with room on both sides fits between two cells.
fn between(a: &Cell, b: &Cell) -> bool {
    if gap(&a.bbox, &b.bbox) > TOL {
        return true;
    }
    let fits = |d: Vec3| {
        let Some(d) = d.try_unit() else { return false };
        let range = |c: &Cell| {
            let reach = c.pts.iter().map(|p| p.dot(d));
            reach.fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| (r.0.min(x), r.1.max(x)))
        };
        let (p, q) = (range(a), range(b));
        (q.0 - p.1).max(p.0 - q.1) > TOL
    };
    let normal = |c: &Cell| c.cones[U].axis.cross(c.cones[V].axis);
    fits(b.bbox.center() - a.bbox.center())
        || fits(normal(a))
        || fits(normal(b))
        || [a, b].iter().any(|c| fits(c.cones[U].axis) || fits(c.cones[V].axis))
}

/// Whether a plane through a point fits between two cells that meet there.
fn fan(a: &Cell, b: &Cell, at: Point, noise: f64) -> bool {
    // Every ray should be on the same side as `m`.
    let mut rays: SmallVec<[Vec3; 64]> = SmallVec::new();
    let mut m = Vec3::ZERO;
    for (c, side) in [(a, -1.0), (b, 1.0)] {
        let from = rays.len();
        let away = c.pts.iter().map(|&p| p - at).filter(|d| d.norm() > noise);
        rays.extend(away.map(|d| d * (side / d.norm())));
        let Some(mean) = sum(rays[from..].iter().copied()).try_unit() else { return false };
        m += mean;
    }
    for _ in 0..24 {
        let Some(u) = m.try_unit() else { return false };
        let far = |r: &&Vec3| r.dot(u);
        let Some(worst) = rays.iter().min_by(|r, s| far(r).total_cmp(&far(s))) else {
            return false;
        };
        if worst.dot(u) > 1e-12 {
            return true;
        }
        // Turn towards the ray that is on the wrong side. If there is a plane,
        // this finds one.
        m = u + *worst * (0.05 - worst.dot(u));
    }
    false
}

/// Whether a cell stays away from a flat end.
fn beyond(c: &Cell, lid: &Lid) -> bool {
    let f = &lid.plane;
    let height = c.pts.iter().map(|&p| (p - f.o).dot(f.z));
    let (lo, hi) = height.fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| (r.0.min(x), r.1.max(x)));
    if lo > TOL || hi < -TOL {
        return true;
    }
    let mid = c.bbox.center();
    let far = c.pts.iter().map(|p| p.dist(mid)).fold(0.0, f64::max);
    let at = f.to_local(mid);
    contact::distance(lid.segs, lid.wires, vec2(at.x, at.y)) > far + TOL
}
