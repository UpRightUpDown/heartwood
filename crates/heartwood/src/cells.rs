//! Points against a whole body, for bodies that are asked about more than once.
//!
//! The box of the body is cut into cells. A cell knows the few faces that may
//! enter it, and has some test points of which it is known whether they are
//! inside the body. The straight way from a point to a test point of its cell
//! stays in the cell, so the two are on the same side unless one of these faces
//! is crossed on the way.
//!
//! Most of the time no crossing has to be worked out. The way crosses no plane
//! when both ends are on the same side of it, and the inside of a cylinder, cone
//! or sphere has no dents. When both ends are outside of one of these, a plane
//! that touches it settles nearly all cases. The way to a torus or a free-form
//! surface is long enough when the distances of its ends add up to more than its
//! length. What is left is counted, with the
//! same exact face tests that rays use.
//!
//! Cells are filled when the first point falls into them, and crowded cells
//! split. A cell depends on the body only, so it does not matter which point or
//! thread comes first.

use crate::TOL;
use crate::geom::{Curve, Surface};
use crate::intersect::{curve_surface, surfaces::line_quadric};
use crate::math::{Aabb, Point, Vec3, vec::vec3};
use crate::query::{GRAZE, Side, by_ray};
use crate::topo::{Body, EdgeId, Face, FaceId, Spot};
use smallvec::SmallVec;
use std::sync::{Arc, OnceLock};

type Slot = OnceLock<Box<Cell>>;

#[derive(Debug)]
pub(crate) struct Cells {
    pub bb: Aabb,
    /// Smallest tolerance that is above rounding for every point near the body.
    pub least: f64,
    lo: Point,
    /// Size of a cell, and cells per unit of length.
    size: Vec3,
    k: Vec3,
    n: [u32; 3],
    /// The lists of faces are good up to this tolerance.
    room: f64,
    slots: Box<[Slot]>,
}

#[derive(Debug)]
struct Cell {
    /// In the order of their handles.
    faces: Faces,
    /// The loose edges that enter the cell. Between two of its points no other one
    /// can be in the way.
    loose: Box<[EdgeId]>,
    kind: Kind,
}

type Faces = SmallVec<[(FaceId, Arc<Face>); 3]>;
/// Two are enough where one surface runs through a cell.
type Tests = SmallVec<[Test; 2]>;

#[derive(Debug)]
enum Kind {
    Leaf(Tests),
    Split(Box<Split>),
    /// Too many faces meet here, or no point is clear of them.
    Hard,
}

#[derive(Debug)]
struct Split {
    mid: Point,
    half: Vec3,
    kids: [Slot; 8],
}

impl Split {
    #[inline]
    fn index(&self, p: Point) -> usize {
        let up = |i: usize| ((p[i] > self.mid[i]) as usize) << i;
        up(0) | up(1) | up(2)
    }
}

/// A test point.
#[derive(Clone, Copy, Debug)]
struct Test {
    p: Point,
    /// Bit `i` is set when the point is behind surface `i` of the cell.
    signs: u32,
    inside: bool,
}

/// Cells for each face of the body.
const PER_FACE: f64 = 4.0;
/// A cell with more faces is split.
const MANY: usize = 4;
/// A cell with more faces than this, that cannot be split, is hard.
const MOST: usize = 12;
const DEPTH: u32 = 7;

/// Distance and natural normal of each surface of a cell.
type Near = SmallVec<[(f64, Vec3); MOST]>;

/// Rounding in a distance from a point at `far` from the origin to a face of a
/// body in the given box.
#[inline]
pub(crate) fn rounding(far: f64, bb: &Aabb) -> f64 {
    64.0 * f64::EPSILON * (far + bb.diagonal())
}

impl Cells {
    /// Cells for a body that is not empty.
    pub fn new(body: &Body) -> Cells {
        let bb = body.bbox();
        let size = bb.size();
        let want = (PER_FACE * body.face_count() as f64).max(64.0);
        // Cubes, but for sides that are shorter than one.
        let mut flat = [false; 3];
        let mut h = 0.0;
        for _ in 0..3 {
            let long: SmallVec<[f64; 3]> = (0..3).filter(|&i| !flat[i]).map(|i| size[i]).collect();
            let space: f64 = long.iter().product();
            h = match long.len() {
                3 => libm::cbrt(space / want),
                2 => (space / want).sqrt(),
                _ => space / want,
            };
            let next = [0, 1, 2].map(|i| flat[i] || size[i] < h);
            if next == flat || next == [true; 3] {
                break;
            }
            flat = next;
        }
        let n = [0, 1, 2].map(|i| (size[i] / h).round().clamp(1.0, 1024.0) as u32);
        let cell = vec3(size.x / n[0] as f64, size.y / n[1] as f64, size.z / n[2] as f64);
        let k = |i: usize| if cell[i] > 0.0 { 1.0 / cell[i] } else { 0.0 };
        let count = n.iter().map(|&n| n as usize).product();
        let far = bb.min.abs().max(bb.max.abs()).norm();
        Cells {
            bb,
            least: 1.01 * rounding(far, &bb),
            lo: bb.min,
            size: cell,
            k: vec3(k(0), k(1), k(2)),
            n,
            room: (2e-4 * cell.max_elem()).max(3.0 * body.loose),
            slots: std::iter::repeat_with(Slot::new).take(count).collect(),
        }
    }

    /// Number of the cell for a point.
    #[inline]
    pub fn index(&self, p: Point) -> usize {
        let q = p - self.lo;
        // Negative numbers become zero.
        let at = |i: usize| ((q[i] * self.k[i]) as u32).min(self.n[i] - 1) as usize;
        (at(0) * self.n[1] as usize + at(1)) * self.n[2] as usize + at(2)
    }

    fn cell(&self, body: &Body, i: usize) -> Cell {
        let (nz, ny) = (self.n[2] as usize, self.n[1] as usize);
        let at = [i / nz / ny, i / nz % ny, i % nz].map(|x| x as f64 + 0.5);
        let mid = self.lo + vec3(at[0] * self.size.x, at[1] * self.size.y, at[2] * self.size.z);
        let half = self.size * 0.5;
        let grown = Aabb { min: mid - half, max: mid + half }.grow(2.0 * self.room);
        let mut ids: SmallVec<[FaceId; 16]> = SmallVec::new();
        body.index.overlapping(body, &grown, |f| ids.push(f));
        ids.sort_unstable();
        let faces = ids.iter().map(|&f| (f, body.faces.get(f.0).unwrap()));
        Cell::new(body, mid, half, faces, self.room, 0)
    }

    /// Where a point in the box of the body lies, or `None` when a ray has to
    /// find out.
    #[inline]
    pub fn side(&self, body: &Body, p: Point, tol: f64) -> Option<Side> {
        if tol + 2.0 * body.loose > self.room {
            return None;
        }
        let i = self.index(p);
        let mut cell = self.slots[i].get_or_init(|| Box::new(self.cell(body, i)));
        let mut depth = 0;
        loop {
            match &cell.kind {
                Kind::Leaf(tests) => return cell.side(body, tests, p, tol),
                Kind::Hard => return None,
                Kind::Split(split) => {
                    let k = split.index(p);
                    depth += 1;
                    let make = || Box::new(cell.child(body, split, k, self.room, depth));
                    cell = split.kids[k].get_or_init(make);
                }
            }
        }
    }
}

/// A point of a batch, with its number.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Asked {
    p: Point,
    i: u32,
}

/// Points of one leaf that are worked on together.
const ROW: usize = 32;

impl Cells {
    /// Finds the sides of points that lie in the box of the body, or within the
    /// tolerance of it. The same answers as from [`Cells::side`], and `None`
    /// where a ray has to find out.
    ///
    /// The points are sorted by cell. All points of a cell then go through the
    /// same few surfaces together, which the processor does several at a time.
    pub fn sides(
        &self,
        body: &Body,
        points: impl Iterator<Item = (usize, Point)> + Clone,
        tol: f64,
        mut emit: impl FnMut(usize, Option<Side>),
    ) {
        if tol + 2.0 * body.loose > self.room {
            return points.for_each(|(i, _)| emit(i, None));
        }
        let mut ends = vec![0u32; self.slots.len() + 1];
        let keys: Vec<u32> = points.clone().map(|(_, p)| self.index(p) as u32).collect();
        for &k in &keys {
            ends[k as usize + 1] += 1;
        }
        for c in 0..self.slots.len() {
            ends[c + 1] += ends[c];
        }
        let none = Asked { p: Vec3::ZERO, i: 0 };
        let mut list = vec![none; keys.len()];
        for ((i, p), &k) in points.zip(&keys) {
            let at = &mut ends[k as usize];
            list[*at as usize] = Asked { p, i: i as u32 };
            *at += 1;
        }
        // Each end has moved to that of its own cell.
        let mut from = 0;
        for (c, &to) in ends[..self.slots.len()].iter().enumerate() {
            let part = &mut list[from..to as usize];
            from = to as usize;
            if !part.is_empty() {
                let cell = self.slots[c].get_or_init(|| Box::new(self.cell(body, c)));
                self.go(body, cell, 0, part, tol, &mut emit);
            }
        }
    }

    fn go(
        &self,
        body: &Body,
        cell: &Cell,
        depth: u32,
        list: &mut [Asked],
        tol: f64,
        emit: &mut impl FnMut(usize, Option<Side>),
    ) {
        match &cell.kind {
            Kind::Hard => list.iter().for_each(|a| emit(a.i as usize, None)),
            Kind::Leaf(tests) => {
                list.chunks(ROW).for_each(|row| cell.row(body, tests, row, tol, emit));
            }
            Kind::Split(split) => {
                let half = |list: &mut [Asked], ax: usize| {
                    let mut m = 0;
                    for i in 0..list.len() {
                        if list[i].p[ax] <= split.mid[ax] {
                            list.swap(m, i);
                            m += 1;
                        }
                    }
                    m
                };
                let mut parts =
                    [list, &mut [], &mut [], &mut [], &mut [], &mut [], &mut [], &mut []];
                for ax in 0..3 {
                    for k in 0..1 << ax {
                        let list = std::mem::take(&mut parts[k]);
                        let m = half(list, ax);
                        (parts[k], parts[k | 1 << ax]) = list.split_at_mut(m);
                    }
                }
                for (k, part) in parts.into_iter().enumerate().filter(|p| !p.1.is_empty()) {
                    let make = || Box::new(cell.child(body, split, k, self.room, depth + 1));
                    self.go(body, split.kids[k].get_or_init(make), depth + 1, part, tol, emit);
                }
            }
        }
    }
}

impl Cell {
    /// [`Cell::side`] for a few points at once.
    fn row(
        &self,
        body: &Body,
        tests: &[Test],
        row: &[Asked],
        tol: f64,
        emit: &mut impl FnMut(usize, Option<Side>),
    ) {
        let n = row.len().min(ROW);
        let (mut signs, mut close) = ([0u32; ROW], [false; ROW]);
        // For each test point, whether the way to it is known to be clear.
        let mut clear = [u32::MAX; ROW];
        for (i, (_, f)) in self.faces.iter().enumerate() {
            let mut d = [0.0; ROW];
            // The same steps for all kinds, written out for each so that the
            // loops have no branches.
            macro_rules! curved {
                ($s:expr) => {{
                    let s = $s;
                    let mut away = [Vec3::ZERO; ROW];
                    for k in 0..n {
                        (d[k], away[k]) = s.near(row[k].p);
                    }
                    for (j, t) in tests.iter().enumerate() {
                        for k in 0..n {
                            let ok = (d[k] < 0.0) | ((t.p - row[k].p).dot(away[k]) + d[k] > 0.0);
                            clear[k] &= !((!ok as u32) << j);
                        }
                    }
                }};
            }
            match &f.surface {
                s @ Surface::Plane(_) => (0..n).for_each(|k| d[k] = s.near(row[k].p).0),
                s @ Surface::Cylinder { .. } => curved!(s),
                s @ Surface::Cone { .. } => curved!(s),
                s @ Surface::Sphere { .. } => curved!(s),
                s @ (Surface::Torus { .. } | Surface::Nurbs(_)) => {
                    (0..n).for_each(|k| d[k] = s.near(row[k].p).0);
                    for (j, t) in tests.iter().enumerate() {
                        let e = s.dist(t.p).abs();
                        for k in 0..n {
                            let ok = d[k].abs() + e > row[k].p.dist(t.p);
                            clear[k] &= !((!ok as u32) << j);
                        }
                    }
                }
            }
            for k in 0..n {
                signs[k] |= ((d[k] < 0.0) as u32) << i;
                close[k] |= d[k].abs() <= tol + 2.0 * body.loose;
            }
        }
        for k in 0..n {
            let known = tests
                .iter()
                .enumerate()
                .find(|(j, t)| !close[k] && t.signs == signs[k] && clear[k] >> j & 1 == 1);
            let side = match known {
                Some((_, t)) if !self.slips(body, row[k].p, t) => {
                    Some(if t.inside { Side::In } else { Side::Out })
                }
                _ => self.side(body, tests, row[k].p, tol),
            };
            emit(row[k].i as usize, side);
        }
    }

    fn new<'a>(
        body: &Body,
        mid: Point,
        half: Vec3,
        faces: impl Iterator<Item = (FaceId, &'a Arc<Face>)>,
        room: f64,
        depth: u32,
    ) -> Cell {
        let bb = Aabb { min: mid - half, max: mid + half }.grow(2.0 * room);
        let enters = |id: FaceId, s: &Surface| {
            let (d, n) = s.near(mid);
            let reach = if s.is_plane() { half.dot(n.abs()) } else { half.norm() };
            d.abs() <= reach + 2.0 * room && body.face_bbox(id).overlaps(&bb)
        };
        let faces: Faces = faces
            .filter(|(id, f)| enters(*id, &f.surface))
            .map(|(id, f)| (id, f.clone()))
            .collect();
        let mut loose: Vec<EdgeId> = Vec::new();
        for (_, f) in faces.iter().filter(|(_, f)| body.loose > 0.0 && body.places(f).gap > 0.0) {
            loose.extend(f.fins().map(|x| x.edge).filter(|&e| {
                let e = body.edge(e);
                let ends = e.v.iter().filter(|v| v.is_some()).map(|&v| body.vertex(v));
                let reach = ends.map(|v| v.slack()).fold(e.geom.gap, f64::max);
                reach > 0.0 && e.geom.bbox.grow(1.2 * reach).overlaps(&bb)
            }));
        }
        loose.sort_unstable();
        loose.dedup();
        let mut cell = Cell { faces, loose: loose.into(), kind: Kind::Hard };
        if cell.faces.len() > MANY && depth < DEPTH {
            cell.kind = Kind::Split(Box::new(Split { mid, half, kids: Default::default() }));
        } else if cell.faces.len() <= MOST {
            let tests = cell.tests(body, mid, half, room);
            if !tests.is_empty() {
                cell.kind = Kind::Leaf(tests);
            }
        }
        cell
    }

    fn child(&self, body: &Body, split: &Split, k: usize, room: f64, depth: u32) -> Cell {
        let half = split.half * 0.5;
        let way = |i: usize| if k >> i & 1 == 1 { half[i] } else { -half[i] };
        let mid = split.mid + vec3(way(0), way(1), way(2));
        Cell::new(body, mid, half, self.faces.iter().map(|(id, f)| (*id, f)), room, depth)
    }

    /// Picks a test point in each part of the cell that the surfaces make, as
    /// far as a coarse pattern of points shows them.
    fn tests(&self, body: &Body, mid: Point, h: Vec3, room: f64) -> Tests {
        // Off the axes and diagonals of the cell, which the edges of parts like
        // to follow.
        const SPOTS: [[f64; 3]; 9] = [
            [0.07, -0.11, 0.05],
            [-0.83, -0.81, -0.79],
            [0.79, -0.83, -0.81],
            [-0.81, 0.79, -0.83],
            [0.83, 0.81, -0.79],
            [-0.79, -0.83, 0.81],
            [0.81, -0.79, 0.83],
            [-0.83, 0.81, 0.79],
            [0.79, 0.83, 0.81],
        ];
        // For each set of signs the point farthest from all curved surfaces, and
        // how many points have these signs.
        let mut best: SmallVec<[(Test, f64, u32); 9]> = SmallVec::new();
        for s in SPOTS {
            let p = mid + vec3(s[0] * h.x, s[1] * h.y, s[2] * h.z);
            let (mut signs, mut clear, mut away) = (0, f64::INFINITY, f64::INFINITY);
            for (i, (_, f)) in self.faces.iter().enumerate() {
                let d = f.surface.dist(p);
                signs |= ((d < 0.0) as u32) << i;
                clear = clear.min(d.abs());
                if !f.surface.is_plane() {
                    away = away.min(d.abs());
                }
            }
            if clear < room {
                continue;
            }
            let t = Test { p, signs, inside: false };
            match best.iter_mut().find(|b| b.0.signs == signs) {
                Some(b) if b.1 >= away => b.2 += 1,
                Some(b) => *b = (t, away, b.2 + 1),
                None => best.push((t, away, 1)),
            }
        }
        best.sort_by_key(|b| std::cmp::Reverse(b.2));
        let mut tests = Tests::new();
        for (mut t, _, _) in best {
            let near = self.near(t.p);
            let known = tests.first().and_then(|x| self.count(body, t.p, t.signs, &near, x));
            t.inside = match known {
                Some(inside) => inside,
                None => match by_ray(body, t.p, 0.0) {
                    Side::In => true,
                    Side::Out => false,
                    Side::On(_) => continue,
                },
            };
            tests.push(t);
        }
        tests
    }

    fn near(&self, p: Point) -> Near {
        self.faces.iter().map(|(_, f)| f.surface.near(p)).collect()
    }

    #[inline]
    fn side(&self, body: &Body, tests: &[Test], p: Point, tol: f64) -> Option<Side> {
        let mut near = Near::new();
        let mut signs = 0;
        for (i, (id, f)) in self.faces.iter().enumerate() {
            let (d, n) = f.surface.near(p);
            if on_face(body, *id, f, p, d, tol) {
                return Some(Side::On(*id));
            }
            signs |= ((d < 0.0) as u32) << i;
            near.push((d, n));
        }
        let answer = |inside: bool| Some(if inside { Side::In } else { Side::Out });
        let mut closest = (u32::MAX, 0);
        for (i, t) in tests.iter().enumerate() {
            let differ = (t.signs ^ signs).count_ones();
            if differ == 0
                && (0..self.faces.len()).all(|i| self.clear(i, p, near[i], t.p))
                && !self.slips(body, p, t)
            {
                return answer(t.inside);
            }
            closest = closest.min((differ, i));
        }
        answer(self.count(body, p, signs, &near, &tests[closest.1])?)
    }

    /// Whether the way to a test point can lead through a slit between two faces.
    #[inline]
    fn slips(&self, body: &Body, p: Point, t: &Test) -> bool {
        !self.loose.is_empty() && {
            let (way, len) = (t.p - p, t.p.dist(p));
            self.loose.iter().any(|&e| body.slips_by(e, p, way / len.max(1e-300), len))
        }
    }

    /// True when the way from `p` to `q` surely misses surface `i`, for two
    /// points on the same side of it. `near` is the distance and normal at `p`.
    #[inline]
    fn clear(&self, i: usize, p: Point, near: (f64, Vec3), q: Point) -> bool {
        let (d, n) = near;
        match &self.faces[i].1.surface {
            Surface::Plane(_) => true,
            // The plane that touches the surface where it is closest to `p`.
            Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. } => {
                d < 0.0 || (q - p).dot(n) + d > 0.0
            }
            // The distance changes no faster than the way is long.
            s @ (Surface::Torus { .. } | Surface::Nurbs(_)) => {
                d.abs() + s.dist(q).abs() > p.dist(q)
            }
        }
    }

    /// Whether `p` is inside, from the faces between it and a test point. `None`
    /// when the way runs through an edge or along a face.
    fn count(&self, body: &Body, p: Point, signs: u32, near: &Near, t: &Test) -> Option<bool> {
        if self.slips(body, p, t) {
            return None;
        }
        let way = t.p - p;
        let len = way.norm();
        let mut wraps = t.inside as i32;
        for (i, (id, f)) in self.faces.iter().enumerate() {
            // A free-form surface can end, so the way may lead around it.
            let ends = f.surface.free().is_some();
            let crossed = (signs ^ t.signs) >> i & 1 == 1;
            if (ends || !crossed) && self.clear(i, p, near[i], t.p) {
                continue;
            }
            let mut hits: SmallVec<[f64; 4]> = SmallVec::new();
            match &f.surface {
                s @ Surface::Plane(_) => {
                    let (d, e) = (near[i].0, s.dist(t.p));
                    hits.push(d / (d - e) * len);
                }
                s @ (Surface::Torus { .. } | Surface::Nurbs(_)) => {
                    let line = Curve::Line { o: p, d: way / len };
                    for z in curve_surface(&line, 0.0, len, s, 1e-10).points() {
                        if !z.crosses() {
                            return None;
                        }
                        hits.push(z.t);
                    }
                }
                s => {
                    let all = line_quadric(p, way / len, s);
                    hits.extend(all.into_iter().filter(|t| (0.0..=len).contains(t)));
                }
            }
            if !ends && (hits.len() % 2 == 1) != crossed {
                return None;
            }
            for h in hits {
                let q = p + way * (h / len);
                match body.locate(*id, q, TOL) {
                    Spot::Out => {}
                    Spot::On => return None,
                    Spot::In => {
                        let k = way.dot(f.normal(q)) / len;
                        if k.abs() <= GRAZE {
                            return None;
                        }
                        wraps += if k > 0.0 { 1 } else { -1 };
                    }
                }
            }
        }
        match wraps {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

/// Whether a point is within `tol` of a face, or as close to a loose edge of it
/// as the curve may be off. `d` is its distance from the surface.
#[inline]
pub(crate) fn on_face(body: &Body, id: FaceId, f: &Face, p: Point, d: f64, tol: f64) -> bool {
    let near = || body.face_bbox(id).grow(tol).contains(p);
    d.abs() <= tol && near() && body.locate(id, f.surface.closest(p), tol) != Spot::Out
        || body.loose > 0.0
            && d.abs() <= tol + 2.0 * body.loose
            && near()
            && body.at_loose_edge(f, p, tol)
}
