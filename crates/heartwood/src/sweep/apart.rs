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
//! are as small as [`TOL`], or when there are too many of them. The sweep is refused
//! either way, and [`Open`] says which of the two it was.
//!
//! The same search shows that a surface pushed straight does not run into itself.
//! It then works on the surface as seen along the push.

use super::contact;
use super::near::{close_pairs, gap};
use super::profile::{Segment, Wire};
use crate::TOL;
use crate::geom::nurbs::Hom;
use crate::math::vec::vec2;
use crate::math::{Aabb, Frame, Point, Vec3, asin, atan2};
use smallvec::SmallVec;
use std::f64::consts::PI;

const U: usize = 0;
const V: usize = 1;

/// Which wall a patch belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Tag {
    pub column: u32,
    pub layer: u32,
}

/// Two walls that are not clear of each other, or one wall twice when it is not
/// clear of itself or of an end of the sweep.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Open {
    pub walls: (Tag, Tag),
    /// The search ended before it could tell. Otherwise the walls meet, or are about
    /// as close as [`TOL`].
    pub gave_up: bool,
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
#[derive(Clone, Debug)]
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
    /// Between which heights along the push it lies.
    height: [f64; 2],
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

/// Checks all walls against each other and against the ends.
pub(super) fn clear(sheets: Vec<Sheet>, lids: &[Lid]) -> Result<(), Open> {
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
            cells.push(Cell::new(centred(p, &all), s as u32, apex, all.diagonal(), false));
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
    add_pairs(&cells, touching, &mut tasks);
    settle(cells, tasks, lids, &all, None)
}

/// Adds the pairs of cells that are not known as `touching` and whose boxes come
/// close.
fn add_pairs(cells: &[Cell], touching: impl Fn(usize, usize) -> bool, tasks: &mut Vec<Task>) {
    let boxes: Vec<Aabb> = cells.iter().map(|c| c.bbox).collect();
    let close = close_pairs(&boxes).into_iter().filter(|p| !touching(p[0], p[1]));
    tasks.extend(close.map(|[i, j]| Task::Apart(i as u32, j as u32)));
}

/// Whether a surface can be pushed by `push` along the axis `z` of `f` without
/// running into itself.
///
/// Seen along the push, two places of the surface have to lie beside each other. Or
/// else one lies above the other, and the push must be too short to get there.
/// The patches form an open grid with `around` of them to a row.
pub(super) fn clear_when_pushed(
    patches: impl Iterator<Item = Patch>,
    around: usize,
    f: &Frame,
    push: f64,
) -> Result<(), Open> {
    let to_push = |mut p: Patch| {
        for h in &mut p.net {
            let x = f.to_local(place(h)) * h[3];
            (h[0], h[1], h[2]) = (x.x, x.y, x.z);
        }
        p
    };
    let patches: Vec<Patch> = patches.map(to_push).collect();
    let all = bounds(patches.iter());
    let cell = |p| Cell::new(centred(p, &all), 0, [false; 2], all.diagonal(), true);
    let cells: Vec<Cell> = patches.into_iter().map(cell).collect();
    if never_turns_back(&cells) {
        return Ok(());
    }
    let rows = cells.len() / around;
    let mut tasks: Vec<Task> = Vec::new();
    for i in 0..cells.len() {
        let (k, j, at) = (i % around, i / around, i as u32);
        let n = around as u32;
        tasks.push(Task::One(at));
        if k + 1 < around {
            tasks.push(Task::Beside(at, at + 1, U));
        }
        if j + 1 < rows {
            tasks.push(Task::Beside(at, at + n, V));
        }
        if k + 1 < around && j + 1 < rows {
            tasks.push(Task::Corner(at, at + n + 1, [1, 1]));
            tasks.push(Task::Corner(at + 1, at + n, [0, 1]));
        }
    }
    let touching = |i: usize, j: usize| {
        (i % around).abs_diff(j % around) <= 1 && (i / around).abs_diff(j / around) <= 1
    };
    add_pairs(&cells, touching, &mut tasks);
    settle(cells, tasks, &[], &all, Some(push))
}

/// Whether the steps in `u` of all these flat cells together, and those in `v`, are
/// so close to one direction each that no way over the surface can end where it
/// began. Most surfaces that are pushed are like that.
fn never_turns_back(cells: &[Cell]) -> bool {
    let Some(x) = sum(cells.iter().map(|c| c.cones[U].axis)).try_unit() else { return false };
    // Between which angles, seen from `x`, the steps are.
    let range = |way: usize| {
        cells.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], c| {
            let Cone { axis, open, skew } = c.cones[way];
            let at = atan2(x.cross(axis).z, x.dot(axis));
            let off = if open.is_finite() && skew < 1.0 {
                atan2(open, 1.0) + asin(skew)
            } else {
                f64::INFINITY
            };
            [lo.min(at - off), hi.max(at + off)]
        })
    };
    let ([u0, u1], [v0, v1]) = (range(U), range(V));
    let room = 1e-9;
    v0 > u1 + room && v1 < u0 + PI - room || v1 < u0 - room && v0 > u1 - PI + room
}

/// Checks only some groups of walls against each other, which do not touch. A
/// group can hold one of the ends, which is then checked with it.
pub(super) fn clear_pairs(
    groups: Vec<Vec<Patch>>,
    pairs: &[[usize; 2]],
    lids: &[(usize, Lid)],
) -> Result<(), Open> {
    let all = bounds(groups.iter().flatten());
    let mut cells: Vec<Cell> = Vec::new();
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::with_capacity(groups.len());
    for group in groups {
        let first = cells.len();
        let cell = |p| Cell::new(centred(p, &all), 0, [false; 2], all.diagonal(), false);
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
    settle(cells, tasks, &lids, &all, None)
}

/// Whether the first and the last row of a patch are farther than [`TOL`] from each
/// other, each piece of one from the same piece of the other.
pub(super) fn is_wide(p: &Patch) -> bool {
    let m = p.degree[U] + 1;
    let mut todo = vec![(p.clone(), 0)];
    while let Some((p, depth)) = todo.pop() {
        let pts: Vec<Point> = p.net.iter().map(place).collect();
        let (low, high) = (&pts[..m], &pts[pts.len() - m..]);
        let along = low[m - 1] - low[0] + high[m - 1] - high[0];
        let across = sum(low.iter().zip(high).map(|(&p, &q)| q - p));
        let d = along.try_unit().map_or(across, |u| across.reject(u)).try_unit();
        let far = d.is_some_and(|d| {
            let floor = low.iter().map(|p| p.dot(d)).fold(f64::NEG_INFINITY, f64::max);
            high.iter().all(|p| p.dot(d) - floor > TOL)
        });
        if far {
            continue;
        }
        // One narrow place is proof. Pieces as small as this one are straight, and
        // halves of them show no more.
        if low[0].dist(high[0]) <= TOL || depth == 24 {
            return false;
        }
        todo.extend(halved(&p, U).map(|h| (h, depth + 1)));
    }
    true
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

/// Works through the tasks and all that comes from them. With a `push`, the cells
/// are flat and have heights.
fn settle(
    cells: Vec<Cell>,
    mut tasks: Vec<Task>,
    lids: &[Lid],
    all: &Aabb,
    push: Option<f64>,
) -> Result<(), Open> {
    let (o, size) = (all.center(), all.diagonal());
    let lids: Vec<Lid> =
        lids.iter().map(|l| Lid { plane: l.plane.at(l.plane.o - o), ..*l }).collect();
    let most = 20_000 + 100 * cells.len();
    let mut proof = Proof { cells, size, most, push };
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
    push: Option<f64>,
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
                // How far one lies above the other.
                let over = (a.height[0] - b.height[1]).max(b.height[0] - a.height[1]);
                match shared(a, b) {
                    [false, false] => between(a, b) || self.push.is_some_and(|h| over > h + TOL),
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
            self.cells.push(Cell::new(p, sheet, apex, self.size, self.push.is_some()));
        }
        self.cells[i as usize].halves[way] = Some([at, at + 1]);
        [at, at + 1]
    }

    /// Replaces a pair that is still open by pairs of halves.
    fn split(&mut self, t: Task, out: &mut Vec<Task>) -> Result<(), Open> {
        let (i, j) = match t {
            Task::One(i) | Task::Lid(i, ..) => (i, i),
            Task::Beside(i, j, _) | Task::Corner(i, j, _) | Task::Apart(i, j) => (i, j),
        };
        let (a, b) = (&self.cells[i as usize], &self.cells[j as usize]);
        let largest = a.bbox.diagonal().max(b.bbox.diagonal());
        let open = |gave_up: bool| Err(Open { walls: (a.tag, b.tag), gave_up });
        if !(largest > TOL) {
            return open(false);
        }
        if self.cells.len() > self.most {
            return open(true);
        }
        let ends = shared(a, b);
        // Halves of flat patches show no more than the whole. They lie on each other,
        // or at such an angle that rounding decides.
        let flat = |c: &Cell| c.cones.iter().all(|c| c.open < 1e-9);
        if !matches!(t, Task::Apart(..) | Task::Lid(..)) && flat(a) && flat(b) {
            return open(false);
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
    /// With `flat`, only the heights keep what the patch does along `z`.
    fn new(p: Patch, sheet: u32, apex: [bool; 2], size: f64, flat: bool) -> Cell {
        let mut pts: Vec<Point> = p.net.iter().map(place).collect();
        let mut height = [0.0; 2];
        if flat {
            height = [f64::INFINITY, f64::NEG_INFINITY];
            for p in &mut pts {
                height = [height[0].min(p.z), height[1].max(p.z)];
                p.z = 0.0;
            }
        }
        let bbox = Aabb::from_points(pts.iter().copied());
        let mut c = Cell {
            tag: p.tag,
            sheet,
            degree: p.degree,
            net: p.net,
            pts,
            bbox,
            cones: [Cone { axis: Vec3::ZERO, open: f64::INFINITY, skew: 0.0 }; 2],
            height,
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

#[cfg(test)]
mod tests {
    use super::super::profile::Profile;
    use super::*;
    use crate::audit::Rng;
    use crate::math::vec::vec3;

    fn at(p: &Patch, u: f64, v: f64) -> Point {
        let base = |n: usize, k: usize, x: f64| {
            let choose = (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64);
            (0..n).fold(choose, |c, i| c * if i < k { x } else { 1.0 - x })
        };
        let [m, n] = p.degree;
        let mut sum = [0.0; 4];
        for (i, h) in p.net.iter().enumerate() {
            let w = base(m, i % (m + 1), u) * base(n, i / (m + 1), v);
            (0..4).for_each(|c| sum[c] += w * h[c]);
        }
        place(&sum)
    }

    fn cell(p: &Patch) -> Cell {
        let size = bounds(std::iter::once(p)).diagonal();
        Cell::new(p.clone(), 0, [false; 2], size, false)
    }

    /// A patch over a sheared grid with uneven weights.
    fn any_patch(rng: &mut Rng) -> Patch {
        let degree = [1 + (3.0 * rng.unit()) as usize, 1 + (3.0 * rng.unit()) as usize];
        let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
        let (rough, shear, heavy) = (r(0.0, 0.5), r(-2.0, 2.0), r(0.0, 1.0));
        let long = libm::pow(10.0, r(-1.0, 1.0));
        let mut net = Vec::new();
        for j in 0..=degree[V] {
            for i in 0..=degree[U] {
                let mut d = || r(-rough, rough);
                let p = vec3(i as f64 + shear * j as f64 + d(), j as f64 * long + d(), d());
                let w = libm::pow(10.0, r(-heavy, heavy));
                net.push([p.x * w, p.y * w, p.z * w, w]);
            }
        }
        Patch { tag: Tag { column: 0, layer: 0 }, degree, net }
    }

    #[test]
    fn ways_along_patches_that_are_ahead_turn_one_way() {
        let mut rng = Rng::new(31);
        let mut settled = [0; 3];
        for case in 0..60_000 {
            let p = any_patch(&mut rng);
            // One patch, or two beside each other.
            let two = match case % 3 {
                0 => vec![p],
                k => halved(&p, k - 1).to_vec(),
            };
            let cells: Vec<Cell> = two.iter().map(cell).collect();
            if !ahead(&cells.iter().collect::<Vec<_>>()) {
                continue;
            }
            settled[case % 3] += 1;
            let up = |c: &Cell| c.cones[U].axis.cross(c.cones[V].axis).unit();
            let z = sum(cells.iter().map(up)).unit();
            for _ in 0..20 {
                // The ends of a patch count most.
                let mut any = || (1.4 * rng.unit() - 0.2).clamp(0.0, 1.0);
                let [u0, u1, u, v0, v1, v] = [any(), any(), any(), any(), any(), any()];
                let [p, q] = [any(), any()].map(|x| &two[(x * two.len() as f64 * 0.99) as usize]);
                let (d, e) = (at(p, u1, v) - at(p, u0, v), at(q, u, v1) - at(q, u, v0));
                let turn = d.cross(e).dot(z) * (u1 - u0).signum() * (v1 - v0).signum();
                assert!(turn > -1e-12, "{case}: {turn} for {p:?} and {q:?}");
            }
        }
        assert!(settled.iter().all(|&n| n > 500), "{settled:?}");
    }

    /// Two bent columns side by side, with a weight in the middle of the second one. A
    /// small weight pulls it straight, and over the first one if there is no room.
    #[test]
    fn weights_that_pull_one_column_over_another_are_seen() {
        let bent = |room: f64, weight: f64| {
            let mut net: Vec<Hom> = Vec::new();
            for (x, y) in [(0.0, 0.0), (0.3, 1.0), (0.0, 2.0)] {
                let w = if y == 1.0 { weight } else { 1.0 };
                net.push([x, y, 0.0, 1.0]);
                net.push([(x + room) * w, y * w, 0.0, w]);
            }
            Patch { tag: Tag { column: 0, layer: 0 }, degree: [1, 2], net }
        };
        let straight = |p: &Patch| ahead(&[&cell(p)]);
        let over = |p: &Patch| at(p, 1.0, 0.5).x < at(p, 0.0, 0.5).x;
        for (room, weight) in [(0.05, 1.0), (1.0, 0.9), (1.0, 1.1)] {
            assert!(straight(&bent(room, weight)), "{room} {weight}");
        }
        for (room, weight) in [(0.05, 0.1), (0.05, 0.3), (0.01, 0.8)] {
            let p = bent(room, weight);
            assert!(over(&p) && !straight(&p), "{room} {weight}");
        }
    }

    #[test]
    fn a_cell_beyond_an_end_is_clear_of_it() {
        let mut rng = Rng::new(32);
        let mut d = Profile::on(Frame::WORLD);
        d.rectangle((-2.0, -1.0), (2.0, 1.0)).circle((1.0, 0.0), 0.5);
        let end = d.build().unwrap();
        let lid =
            Lid { plane: Frame::WORLD, segs: &end.segs, wires: &end.wires, touch: [false; 2] };
        // The distance from a plate with a hole.
        let clear = |p: Point| {
            let out = vec2((p.x.abs() - 2.0).max(0.0), (p.y.abs() - 1.0).max(0.0)).norm();
            let hole = 0.5 - vec2(p.x - 1.0, p.y).norm();
            vec2(out.max(hole).max(0.0), p.z).norm()
        };
        let mut through = 0;
        for case in 0..20_000 {
            let mut p = any_patch(&mut rng);
            let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
            let size = libm::pow(10.0, r(-2.0, -0.3));
            let x = vec3(r(-1.0, 1.0), r(-1.0, 1.0), r(-1.0, 1.0)).unit();
            let f = Frame::from_z(vec3(r(-2.5, 2.5), r(-1.5, 1.5), r(-0.1, 0.1)), x);
            for h in &mut p.net {
                let q = f.to_world(place(h) * size);
                *h = [q.x * h[3], q.y * h[3], q.z * h[3], h[3]];
            }
            let c = cell(&p);
            if !beyond(&c, &lid) {
                continue;
            }
            through += usize::from(c.bbox.min.z < -TOL && c.bbox.max.z > TOL);
            // Along lines over the patch, and where these go through the plane.
            for i in 0..=8 {
                for j in 0..16 {
                    let (k, x, y) = (f64::from(i) / 8.0, f64::from(j / 2), f64::from(j / 2 + 1));
                    let on =
                        |x: f64| if j % 2 == 0 { at(&p, k, x / 8.0) } else { at(&p, x / 8.0, k) };
                    let (mut x, mut y) = (x, y);
                    if on(x).z * on(y).z < 0.0 {
                        for _ in 0..60 {
                            let mid = 0.5 * (x + y);
                            (x, y) = if on(x).z * on(mid).z < 0.0 { (x, mid) } else { (mid, y) };
                        }
                    }
                    let q = on(x);
                    assert!(clear(q) > TOL, "{case}: {q:?} is on the end, {p:?}");
                }
            }
        }
        assert!(through > 1000, "{through}");
    }
}
