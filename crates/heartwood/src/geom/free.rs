//! Free-form surfaces as faces use them.
//!
//! A NURBS surface comes with any parametrisation and ends at its border. The
//! algorithms on faces want neither. So a surface is brought into a standard
//! form when it is taken into the kernel:
//!
//! - A closed direction is always `u`, with the period 2π. Open directions run
//!   over about the length of the surface.
//! - It reaches a little beyond its border, where the outer patches go on as the
//!   polynomials they are. Faces that end at the border then have surface on
//!   both sides of their edges, like all other faces.
//! - An edge that is drawn together to a point is at the low end of `v`, or at
//!   both ends.
//!
//! None of this moves the surface or turns its normals.

use super::Surface;
use super::nurbs::basis::Place;
use super::nurbs::{BezierPatch, Hom, NurbsSurface, SurfaceD2};
use crate::TOL;
use crate::bvh::Bvh;
use crate::math::{Aabb, Frame, Point, Transform, Vec2, Vec3, powi, vec::vec2};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::TAU;
use std::fmt;
use std::ops::RangeInclusive;
use std::sync::OnceLock;

/// Why a surface cannot carry a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FreeError {
    /// The surface has a crease along `u` = `at` (or `v` = `at`). It has to be
    /// split there first, so that every face is smooth.
    Crease { along_v: bool, at: f64 },
    /// The two ends of a direction meet, but at an angle. It has to be split.
    Seam { along_v: bool },
    /// The surface has no area, or folds over itself at a point.
    Folded,
    /// The part of the surface that starts at `u` = `at` (or `v` = `at`) is long
    /// for its short range of parameters. Neighbouring numbers there are places
    /// too far apart to put a point where it belongs.
    Uneven { along_v: bool, at: f64 },
}

impl fmt::Display for FreeError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let name = |v: &bool| if *v { "v" } else { "u" };
        match self {
            FreeError::Crease { along_v, at } => {
                write!(f, "the surface has a crease at {} = {at}", name(along_v))
            }
            FreeError::Seam { along_v } => {
                write!(f, "the ends of {} meet at an angle", name(along_v))
            }
            FreeError::Folded => write!(f, "the surface has no area or is folded"),
            FreeError::Uneven { along_v, at } => write!(
                f,
                "the part of the surface from {} = {at} on is too long for its range of parameters",
                name(along_v)
            ),
        }
    }
}
impl std::error::Error for FreeError {}

/// An edge of the domain that is drawn together to a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pole {
    pub p: Point,
    /// Its place in `v`, or in `u` when `sideways`.
    pub at: f64,
    pub sideways: bool,
}

/// A NURBS surface in standard form.
#[derive(Debug)]
pub struct Free {
    s: NurbsSurface,
    /// Stands on the middle of the surface, `z` along the normal.
    frame: Frame,
    poles: SmallVec<[Pole; 2]>,
    border: ((f64, f64), (f64, f64)),
    tree: OnceLock<Box<Cell>>,
}

/// A piece of the surface in a tree of ever smaller pieces. The tree grows where
/// something looks at it.
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub bbox: Aabb,
    /// All normals are within `spread` of `axis`.
    pub axis: Vec3,
    pub spread: f64,
    pub u: (f64, f64),
    pub v: (f64, f64),
    /// How far it reaches along `axis`.
    pub slab: (f64, f64),
    part: Part,
    halves: OnceLock<Option<Box<[Cell; 2]>>>,
}

/// How a surface lies to another one around some point of it.
enum Beside {
    /// They coincide, with the same or with opposite normals.
    Runs(bool),
    /// They meet there, but do not coincide.
    Crosses,
    Away,
    /// The other surface ends before it gets there.
    Beyond,
}

impl PartialEq for Free {
    fn eq(&self, o: &Free) -> bool {
        let same = |a: &[f64], b: &[f64]| a == b;
        std::ptr::eq(self, o)
            || (self.s.control_points() == o.s.control_points()
                && same(self.s.knots().0, o.s.knots().0)
                && same(self.s.knots().1, o.s.knots().1))
    }
}

impl Free {
    pub fn new(s: &NurbsSurface) -> Result<Free, FreeError> {
        Self::reaching(s, false)
    }

    /// The same for a surface that ends exactly where its faces do. Where two of its ends
    /// come close to each other, it does not reach over the gap. The edges of a file can
    /// lie in such a gap, and are then only found beyond the border.
    pub(crate) fn exact(s: &NurbsSurface) -> Result<Free, FreeError> {
        Self::reaching(s, true)
    }

    fn reaching(s: &NurbsSurface, exact: bool) -> Result<Free, FreeError> {
        check_smooth(s)?;
        let mut s =
            if s.closed_v() && !s.closed_u() { s.swapped().reversed_v() } else { s.clone() };
        let size = s.bbox(s.domain().0, s.domain().1).diagonal();
        let ends = poles(&s);
        let at_ends = |v: &[Pole], low: bool| {
            let (a, b) = s.domain().1;
            v.iter().any(|p| !p.sideways && p.at == if low { a } else { b })
        };
        if at_ends(&ends, false) && !at_ends(&ends, true) {
            s = s.reversed_u().reversed_v();
        }
        // Lengths of the two directions, from the rows of the control net.
        let (nu, nv) = s.counts();
        let net: Vec<Point> = s.control_points().iter().map(at).collect();
        let long = |n: usize, m: usize, at: &dyn Fn(usize, usize) -> usize| {
            let row = |j: usize| (1..n).map(|i| net[at(i, j)].dist(net[at(i - 1, j)])).sum::<f64>();
            (0..m).map(row).sum::<f64>() / m as f64
        };
        let (lu, lv) = (long(nu, nv, &|i, j| i + j * nu), long(nv, nu, &|i, j| j + i * nu));
        if !(lu > 1e-12 * size && lv > 1e-12 * size && size > 0.0) {
            return Err(FreeError::Folded);
        }
        let range = |closed: bool, l: f64| if closed { (0.0, TAU) } else { (0.0, l) };
        s = s
            .with_domain(range(s.closed_u(), lu), range(s.closed_v(), lv))
            .map_err(|_| FreeError::Folded)?;
        check_even(&s)?;
        let ends = poles(&s);
        let border = s.domain();
        let s = if exact { with_clear_margin(s, &ends) } else { with_margin(&s, &ends).0 };
        let ((u0, u1), (v0, v1)) = s.domain();
        let (u, v) = (0.5 * (u0 + u1), 0.5 * (v0 + v1));
        let (o, x, _) = s.d1(u, v);
        let frame = Frame::from_zx(o, s.normal(u, v), x);
        if !frame.z.is_finite() || frame.z.norm2() < 0.5 {
            return Err(FreeError::Folded);
        }
        Ok(Free { s, frame, poles: ends, border, tree: OnceLock::new() })
    }

    /// A surface that is in standard form already.
    pub(crate) fn from_parts(
        s: NurbsSurface,
        frame: Frame,
        poles: Vec<Pole>,
        border: ((f64, f64), (f64, f64)),
    ) -> Free {
        Free { s, frame, poles: poles.into(), border, tree: OnceLock::new() }
    }

    pub fn surface(&self) -> &NurbsSurface {
        &self.s
    }
    pub fn frame(&self) -> &Frame {
        &self.frame
    }
    pub fn poles(&self) -> &[Pole] {
        &self.poles
    }
    /// The ranges of `u` and `v` that the surface had before it was made to reach
    /// beyond its border.
    pub fn border(&self) -> ((f64, f64), (f64, f64)) {
        self.border
    }
    /// The heights in `v` at which the surface closes in a point.
    pub fn ends(&self) -> (Option<f64>, Option<f64>) {
        let ((_, _), (a, b)) = self.s.domain();
        let end = |x: f64| self.poles.iter().any(|p| !p.sideways && p.at == x).then_some(x);
        (end(a), end(b))
    }

    pub fn eval(&self, uv: Vec2) -> Point {
        self.s.eval(uv.x, uv.y)
    }
    pub fn d2(&self, uv: Vec2) -> SurfaceD2 {
        self.s.d2(uv.x, uv.y)
    }
    /// Parameters of the closest point, searched for near `hint` if there is
    /// one.
    pub fn foot(&self, p: Point, hint: Option<Vec2>) -> Vec2 {
        match hint {
            Some(h) => self.s.project_local(p, h),
            None => self.s.project(p, None),
        }
    }
    /// Parameters of a point that lies on the surface, or within a small
    /// distance of it. `hint` is a guess.
    pub fn foot_of(&self, p: Point, hint: Option<Vec2>) -> Vec2 {
        if let Some(h) = hint {
            if let Some(uv) = self.settle(p, h) {
                return uv;
            }
            let uv = self.s.project(p, Some(h));
            if self.eval(uv).dist2(p) < 1e-12 {
                return self.settle(p, uv).unwrap_or_else(|| self.in_pole(p, uv, h));
            }
        }
        let uv = self.s.project(p, None);
        self.settle(p, uv)
            .or_else(|| self.beside_pole(p))
            .unwrap_or_else(|| self.in_pole(p, uv, uv))
    }
    /// A point in a pole gets the very height of the pole, and the column of
    /// `hint`, since all columns meet there.
    fn in_pole(&self, p: Point, uv: Vec2, hint: Vec2) -> Vec2 {
        let here = |x: &&Pole| !x.sideways && x.p.dist2(p) < 1e-14;
        self.poles.iter().find(here).map_or(uv, |x| vec2(hint.x, x.at))
    }

    /// Parameters of a point on the surface close to a pole. The pole itself is
    /// about as close as the right place, and there `u` can be anything.
    fn beside_pole(&self, p: Point) -> Option<Vec2> {
        let far = |x: &&Pole| x.p.dist2(p);
        let pole =
            self.poles.iter().filter(|x| !x.sideways).min_by(|a, b| far(a).total_cmp(&far(b)))?;
        let ((u0, u1), (v0, v1)) = self.s.domain();
        let r = pole.p.dist(p);
        let at = |k: i32| {
            let u = u0 + (u1 - u0) * (k as f64 + 0.5) / 12.0;
            let step = (r / self.s.d1(u, pole.at).2.norm().max(1e-300)).min(0.1 * (v1 - v0));
            vec2(u, if pole.at == v0 { v0 + step } else { v1 - step })
        };
        let off = |a: &Vec2| self.eval(*a).dist2(p);
        let start = (0..12).map(at).min_by(|a, b| off(a).total_cmp(&off(b)))?;
        self.settle(p, start)
    }

    /// Newton's method for the parameters of a point on the surface, until
    /// they get no better. Next to a pole a small distance says little about
    /// them, so a search that stops at a distance would leave them wrong.
    fn settle(&self, p: Point, hint: Vec2) -> Option<Vec2> {
        let small = 1e-15 * (1.0 + p.abs().max_elem());
        let (mut uv, mut last) = (hint, f64::INFINITY);
        for _ in 0..10 {
            let (q, du, dv) = self.s.d1(uv.x, uv.y);
            let w = p - q;
            let (e, f, g) = (du.norm2(), du.dot(dv), dv.norm2());
            let det = e * g - f * f;
            if det <= 1e-12 * e * g {
                return None;
            }
            let (a, b) = (w.dot(du), w.dot(dv));
            let (x, y) = ((a * g - b * f) / det, (b * e - a * f) / det);
            let step = (du * x + dv * y).norm();
            if step >= 0.5 * last {
                // Only rounding is left, or this leads nowhere.
                return (step < 1e3 * small && w.norm2() < 1e-12).then_some(uv);
            }
            uv = self.s.confine(vec2(uv.x + x, uv.y + y));
            if step <= small {
                return (w.norm2() < 1e-12).then_some(uv);
            }
            last = step;
        }
        None
    }
    /// Distance from the surface, positive on the side of the normal, and the
    /// normal, both at `uv`, the parameters of the closest point.
    pub fn near_at(&self, p: Point, uv: Vec2) -> (f64, Vec3) {
        let (q, du, dv) = self.s.d1(uv.x, uv.y);
        let n = du.cross(dv);
        let l2 = n.norm2();
        let n = if l2 > 1e-12 * du.norm2() * dv.norm2() && l2 > 0.0 {
            n / l2.sqrt()
        } else {
            self.s.normal(uv.x, uv.y)
        };
        let w = p - q;
        let d = w.dot(n);
        // Off the end of the surface the closest point is not straight below.
        let l = w.norm();
        if d.abs() > 0.999 * l || l < 1e-9 { (d, n) } else { (l.copysign(d), n) }
    }
    pub fn near(&self, p: Point) -> (f64, Vec3) {
        self.near_at(p, self.foot(p, None))
    }
    /// Whether `uv` is inside the domain, not at an end that is a border.
    pub fn inside(&self, uv: Vec2) -> bool {
        let ((u0, u1), (v0, v1)) = self.s.domain();
        let low = self.ends();
        (self.s.closed_u() || (uv.x > u0 && uv.x < u1))
            && (self.s.closed_v()
                || ((uv.y > v0 || low.0.is_some()) && (uv.y < v1 || low.1.is_some())))
    }

    /// Curvature of the section along the unit direction `t`, positive when the
    /// surface bends towards the normal.
    pub fn bend(&self, uv: Vec2, t: Vec3) -> f64 {
        let s = self.d2(uv);
        let n = self.s.normal(uv.x, uv.y);
        let (e, f, g) = (s.du.norm2(), s.du.dot(s.dv), s.dv.norm2());
        let det = e * g - f * f;
        if det <= 1e-12 * e * g {
            return 0.0;
        }
        let (a, b) = (t.dot(s.du), t.dot(s.dv));
        let (x, y) = ((a * g - b * f) / det, (b * e - a * f) / det);
        let form = s.duu.dot(n) * x * x + 2.0 * s.duv.dot(n) * x * y + s.dvv.dot(n) * y * y;
        form / (e * x * x + 2.0 * f * x * y + g * y * y).max(1e-300)
    }

    /// The larger of the two principal curvatures.
    pub fn sharpest(&self, uv: Vec2) -> f64 {
        let s = self.d2(uv);
        let n = self.s.normal(uv.x, uv.y);
        let (e, f, g) = (s.du.norm2(), s.du.dot(s.dv), s.dv.norm2());
        let (l, m, k) = (s.duu.dot(n), s.duv.dot(n), s.dvv.dot(n));
        let det = e * g - f * f;
        if det <= 1e-12 * e * g {
            return 1.0 / self.s.bbox(self.s.domain().0, self.s.domain().1).diagonal();
        }
        let mean = 0.5 * (e * k - 2.0 * f * m + g * l) / det;
        let gauss = (l * k - m * m) / det;
        mean.abs() + (mean * mean - gauss).max(0.0).sqrt()
    }

    /// A box around the whole surface.
    pub fn bbox(&self) -> Aabb {
        let d = self.s.domain();
        self.bbox_of(d.0, d.1)
    }

    /// A box around the part with parameters in the given ranges, which may
    /// reach beyond the domain. It is about half a percent larger than need be
    /// at most.
    pub fn bbox_of(&self, u: (f64, f64), v: (f64, f64)) -> Aabb {
        type Part = (Place, Place);
        const DEEP: u32 = 12;
        let (bu, bv) = self.s.breaks();
        // The part of each stretch between two breaks that is in the range. A range
        // over the seam goes on at the start.
        let inside = |b: &[f64], r: (f64, f64), closed: bool| -> SmallVec<[(usize, Part); 8]> {
            let (lo, hi) = (b[0], b[b.len() - 1]);
            let turn = if closed { ((r.0 - lo) / (hi - lo)).floor() * (hi - lo) } else { 0.0 };
            let (from, to) = (r.0 - turn, r.1 - turn);
            let over = if closed && to > hi { lo..=to - (hi - lo) } else { hi..=lo };
            let ranges = [from..=to, over];
            let part = |r: &RangeInclusive<f64>, i: usize| {
                let (s, e) = (b[i], b[i + 1]);
                let at = |x: f64| Place::between(x.clamp(s, e), s, e);
                (*r.start() < e && *r.end() > s).then(|| (i, (at(*r.start()), at(*r.end()))))
            };
            // Both together may hold a stretch twice, which does no harm to a box.
            ranges.iter().flat_map(|r| (0..b.len() - 1).filter_map(move |i| part(r, i))).collect()
        };
        // Corners of a control net are points of the surface. The box of these
        // shows which pieces can make the result larger, and only those are
        // looked at more closely.
        let known = std::cell::Cell::new(Aabb::EMPTY);
        let (nu, nv) = (self.s.degrees().0 + 1, self.s.degrees().1 + 1);
        let look = |i: usize, j: usize, x: Part, y: Part, depth: u32| {
            let net: SmallVec<[Point; 16]> = self.s.part(i, j, x, y).iter().map(at).collect();
            let mut b = known.get();
            [0, nu - 1, nu * (nv - 1), nu * nv - 1].iter().for_each(|&k| b.add(net[k]));
            known.set(b);
            // How far the rows and the columns are from straight.
            let bent =
                |step: usize, k: usize| (net[k] + net[k + 2 * step] - net[k + step] * 2.0).norm2();
            let (mut rows, mut columns) = (0.0f64, 0.0f64);
            for k in 0..nu * nv {
                if k % nu + 2 < nu {
                    rows = rows.max(bent(1, k));
                }
                if k / nu + 2 < nv {
                    columns = columns.max(bent(nu, k));
                }
            }
            (i, j, x, y, depth, Aabb::from_points(net), rows >= columns)
        };
        let mut todo: SmallVec<[_; 32]> = SmallVec::new();
        let across = inside(bv, v, self.s.closed_v());
        for (i, x) in inside(bu, u, self.s.closed_u()) {
            todo.extend(across.iter().map(|&(j, y)| look(i, j, x, y, 0)));
        }
        if todo.is_empty() {
            return self.s.bbox(u, v);
        }
        let mut out = Aabb::EMPTY;
        while let Some((i, j, x, y, depth, bbox, along_u)) = todo.pop() {
            let close = known.get().grow(5e-3 * known.get().diagonal()).contains_box(&bbox);
            if close || depth == DEEP || out.contains_box(&bbox) {
                out = out.union(bbox);
                continue;
            }
            let half = |r: Part| {
                let m = r.0.middle(r.1);
                [(r.0, m), (m, r.1)]
            };
            if along_u {
                todo.extend(half(x).map(|x| look(i, j, x, y, depth + 1)));
            } else {
                todo.extend(half(y).map(|y| look(i, j, x, y, depth + 1)));
            }
        }
        out
    }

    /// Whether some of the surface may be in a box.
    pub(crate) fn may_reach(&self, b: &Aabb) -> bool {
        let mut todo: SmallVec<[&Cell; 32]> = smallvec![self.cells()];
        while let Some(c) = todo.pop() {
            if !c.bbox.overlaps(b) {
                continue;
            }
            let (m, h) = (b.center().dot(c.axis), 0.5 * b.size().dot(c.axis.abs()));
            if m - h > c.slab.1 || m + h < c.slab.0 {
                continue;
            }
            match self.halves(c) {
                // The box is no larger than the cell, so a closer look at the
                // surface can still tell them apart.
                Some(two) if c.bbox.diagonal() > b.diagonal() => todo.extend(two),
                _ => return true,
            }
        }
        false
    }

    /// Whether all normals are proved to be on the side of `d`. False can also mean
    /// that this was not decided.
    pub fn faces_one_way(&self, d: Vec3) -> bool {
        self.faces_within(d, 0.5 * std::f64::consts::PI)
    }

    /// Whether all normals are at a smaller angle than `limit` to `d`.
    pub(crate) fn faces_within(&self, d: Vec3, limit: f64) -> bool {
        let mut todo: SmallVec<[&Cell; 32]> = smallvec![self.cells()];
        while let Some(c) = todo.pop() {
            if c.axis.angle(d) + c.spread < limit {
                continue;
            }
            match self.halves(c) {
                Some(two) => todo.extend(two),
                None => return false,
            }
        }
        true
    }

    /// Whether the part of the surface in `region` lies on another surface, and
    /// if so whether the normals agree. What either of them does beyond its
    /// border does not count, so pieces of one surface that overlap lie on each
    /// other.
    ///
    /// Most surfaces that come here do not, and the first point shows it. When
    /// the two are known to coincide around the point `seen`, the parts of this
    /// surface that are away from the other one do not count either.
    pub fn lies_on(
        &self,
        o: &Surface,
        region: &Aabb,
        tol: f64,
        seen: Option<Point>,
    ) -> Option<bool> {
        let region = region.grow(tol);
        let size = region.diagonal();
        let part_of = |c: &Cell| {
            let clip = |r: (f64, f64), b: (f64, f64)| (r.0.max(b.0), r.1.min(b.1));
            (clip(c.u, self.border.0), clip(c.v, self.border.1))
        };
        let mut same = None;
        if let Some(p) = seen {
            let uv = self.foot(p, None);
            let mut c = self.cells();
            while let Some([a, b]) = self.halves(c) {
                let holds = uv.x >= a.u.0 && uv.x <= a.u.1 && uv.y >= a.v.0 && uv.y <= a.v.1;
                c = if holds { a } else { b };
            }
            let Beside::Runs(agrees) = self.agrees_at(part_of(c), uv, o, size, tol) else {
                return None;
            };
            same = Some(agrees);
        }
        let mut todo: SmallVec<[&Cell; 32]> = smallvec![self.cells()];
        while let Some(c) = todo.pop() {
            if !c.bbox.overlaps(&region) {
                continue;
            }
            let part = part_of(c);
            if !(part.0.0 < part.0.1 && part.1.0 < part.1.1) {
                continue;
            }
            if let Some(two) = self.halves(c) {
                todo.extend(two);
                continue;
            }
            let at = |x: f64, y: f64| {
                let (u, v) = part;
                vec2(u.0 + (u.1 - u.0) * x, v.0 + (v.1 - v.0) * y)
            };
            // Few points at first, and many where the region or the other
            // surface may take up only a small part of the piece.
            let few = (0..9).map(|i| (0.07 + 0.43 * (i % 3) as f64, 0.05 + 0.45 * (i / 3) as f64));
            let more = if o.free().is_some() { 81 } else { 0 };
            let more =
                (0..more).map(|i| (0.02 + 0.12 * (i % 9) as f64, 0.02 + 0.12 * (i / 9) as f64));
            for uv in few.chain(more).map(|(x, y)| at(x, y)) {
                let p = self.eval(uv);
                if !region.contains(p) {
                    continue;
                }
                match self.agrees_at(part, uv, o, size, tol) {
                    Beside::Runs(agrees) => {
                        same = same.or(Some(agrees));
                        // One smooth piece lies on the other surface as a whole.
                        break;
                    }
                    Beside::Away if seen.is_some() => {}
                    Beside::Away | Beside::Crosses => return None,
                    Beside::Beyond => {}
                }
            }
        }
        same
    }

    /// How the surface lies to another one around `uv`, a place in the given
    /// `part` of one smooth piece. The box of a flat face holds only points of
    /// its plane, so this has to look past the points in the box.
    fn agrees_at(
        &self,
        part: ((f64, f64), (f64, f64)),
        uv: Vec2,
        o: &Surface,
        size: f64,
        tol: f64,
    ) -> Beside {
        // Distance and normal of the other surface, if it goes that far.
        let near = |p: Point| match o.free() {
            Some(f) => {
                let at = f.foot(p, None);
                f.within(at).then(|| f.near_at(p, at))
            }
            None => Some(o.near(p)),
        };
        let (p, du, dv) = self.s.d1(uv.x, uv.y);
        let Some((d, n)) = near(p) else { return Beside::Beyond };
        if !(d.abs() <= tol) {
            return Beside::Away;
        }
        let step =
            |d: Vec3, (a, b): (f64, f64)| (0.3 * size / d.norm().max(1e-300)).min(0.5 * (b - a));
        let (hu, hv) = (step(du, part.0), step(dv, part.1));
        let mut seen = false;
        for (x, y) in [(-1.0, -0.9), (0.9, 1.0), (-0.9, 1.0), (1.0, -0.9), (0.45, 0.1)] {
            // Steps in `u` and then in `v`, as far as the other surface goes.
            let mut at = uv;
            let mut moved = true;
            for axis in 0..2 {
                let far = (0..14).find_map(|i| {
                    let k = powi(0.5, i);
                    let q = if axis == 0 {
                        vec2((uv.x + k * x * hu).clamp(part.0.0, part.0.1), at.y)
                    } else {
                        vec2(at.x, (uv.y + k * y * hv).clamp(part.1.0, part.1.1))
                    };
                    near(self.eval(q)).map(|(d, _)| (q, d))
                });
                let Some((q, d)) = far else {
                    moved = false;
                    continue;
                };
                if !(d.abs() <= tol) {
                    return Beside::Crosses;
                }
                moved &= self.eval(q).dist(self.eval(at)) > 10.0 * tol;
                at = q;
            }
            seen |= moved;
        }
        // Surfaces that share no more than an edge do not coincide.
        if seen { Beside::Runs(n.dot(du.cross(dv)) > 0.0) } else { Beside::Beyond }
    }

    /// Whether parameters are within the border.
    fn within(&self, uv: Vec2) -> bool {
        let ((u0, u1), (v0, v1)) = self.border;
        (self.s.closed_u() || (uv.x >= u0 && uv.x <= u1))
            && (self.s.closed_v() || (uv.y >= v0 && uv.y <= v1))
    }

    /// Whether either surface can stand for the other: they are proved to lie
    /// within twice `tol` of each other everywhere up to their borders. Borders
    /// that are the same line drawn in another way count as different.
    pub fn ends_with(&self, o: &Free, tol: f64) -> bool {
        let own = |f: &Free| f.s.trimmed(f.border.0, f.border.1).ok();
        self == o
            || matches!((own(self), own(o)), (Some(a), Some(b)) if a.proved_same(&b, 2.0 * tol))
    }

    pub fn transformed(&self, t: &Transform) -> Free {
        let z = t.dir(self.frame.z) * if t.is_mirror() { -1.0 } else { 1.0 };
        let s = self.s.transformed(t);
        Free {
            frame: Frame::from_zx(t.point(self.frame.o), z, t.dir(self.frame.x)),
            poles: self.poles.iter().map(|p| Pole { p: t.point(p.p), ..*p }).collect(),
            border: self.border,
            s,
            tree: OnceLock::new(),
        }
    }

    /// The whole surface as the root of the tree of its pieces.
    pub(crate) fn cells(&self) -> &Cell {
        self.tree.get_or_init(|| {
            let (bu, bv) = self.s.breaks();
            Box::new(self.block((0, bu.len() - 1), (0, bv.len() - 1)))
        })
    }

    /// The two halves of a cell. `None` for one that is flat enough.
    pub(crate) fn halves<'a>(&self, c: &'a Cell) -> Option<&'a [Cell; 2]> {
        c.halves.get_or_init(|| self.split(c).map(Box::new)).as_deref()
    }

    /// A block of patches, down to its single patches.
    fn block(&self, i: (usize, usize), j: (usize, usize)) -> Cell {
        let (bu, bv) = self.s.breaks();
        let (u, v) = ((bu[i.0], bu[i.1]), (bv[j.0], bv[j.1]));
        let half = |r: (usize, usize)| {
            let m = (r.0 + r.1) / 2;
            [(r.0, m), (m, r.1)]
        };
        let two = match (i.1 - i.0 > 1, j.1 - j.0 > 1) {
            (false, false) => return self.piece(i.0, j.0, (0.0, 1.0), (0.0, 1.0), 0),
            // Halve the longer side.
            (true, more) if !more || u.1 - u.0 >= v.1 - v.0 => half(i).map(|i| self.block(i, j)),
            _ => half(j).map(|j| self.block(i, j)),
        };
        let [a, b] = &two;
        let bbox = a.bbox.union(b.bbox);
        let (axis, spread) = join((a.axis, a.spread), (b.axis, b.spread));
        let slab = [a, b].map(|c| c.slab_along(axis));
        let slab = (slab[0].0.min(slab[1].0), slab[0].1.max(slab[1].1));
        Cell {
            bbox,
            axis,
            spread,
            u,
            v,
            slab,
            part: Part::Block,
            halves: Some(Box::new(two)).into(),
        }
    }

    fn split(&self, c: &Cell) -> Option<[Cell; 2]> {
        const FLAT: f64 = 0.2;
        let Part::Patch(i, j, x, y, depth) = c.part else { return None };
        if c.spread <= FLAT || depth >= 9 {
            return None;
        }
        // Halve the side along which the tangents turn more, since the cone of
        // the normals comes from those.
        let turn = |along_v: bool| {
            let at = |k: f64| {
                let mix = |r: (f64, f64), k: f64| r.0 + (r.1 - r.0) * k;
                let (u, v) = if along_v { (0.5, k) } else { (k, 0.5) };
                let (_, du, dv) = self.s.d1(mix(c.u, u), mix(c.v, v));
                (du.unit(), dv.unit())
            };
            let (a, m, b) = (at(0.02), at(0.5), at(0.98));
            let way = |f: fn(&(Vec3, Vec3)) -> Vec3| f(&a).dist(f(&m)) + f(&m).dist(f(&b));
            way(|x| x.0).max(way(|x| x.1))
        };
        let half = |r: (f64, f64)| {
            let m = 0.5 * (r.0 + r.1);
            [(r.0, m), (m, r.1)]
        };
        Some(if turn(false) >= turn(true) {
            half(x).map(|x| self.piece(i, j, x, y, depth + 1))
        } else {
            half(y).map(|y| self.piece(i, j, x, y, depth + 1))
        })
    }

    fn piece(&self, i: usize, j: usize, x: (f64, f64), y: (f64, f64), depth: u32) -> Cell {
        let net: Vec<Hom> = self.s.part(i, j, x, y);
        let (bu, bv) = self.s.breaks();
        let at = |b: &[f64], i: usize, x: (f64, f64)| {
            let to = |x: f64| if x == 1.0 { b[i + 1] } else { b[i] + (b[i + 1] - b[i]) * x };
            (to(x.0), to(x.1))
        };
        let bbox = net.iter().map(self::at).fold(Aabb::EMPTY, |mut b, p| {
            b.add(p);
            b
        });
        let (u, v) = (at(bu, i, x), at(bv, j, y));
        let cone = BezierPatch { u, v, degree: self.s.degrees(), points: &net, bbox }.normal_cone();
        let high = net.iter().map(|h| self::at(h).dot(cone.axis));
        let slab = high.fold((f64::INFINITY, f64::NEG_INFINITY), |s, h| (s.0.min(h), s.1.max(h)));
        let part = Part::Patch(i, j, x, y, depth);
        Cell {
            bbox,
            axis: cone.axis,
            spread: cone.half_angle,
            u,
            v,
            slab,
            part,
            halves: OnceLock::new(),
        }
    }
}

impl Cell {
    /// How far the box of the cell reaches along another direction.
    fn slab_along(&self, axis: Vec3) -> (f64, f64) {
        let (m, h) = (self.bbox.center().dot(axis), 0.5 * self.bbox.size().dot(axis.abs()));
        (m - h, m + h)
    }
}

/// What a cell is: a block of patches, or a part of one patch, as its numbers,
/// its ranges within the patch and how often it was halved.
#[derive(Clone, Copy, Debug)]
enum Part {
    Block,
    Patch(usize, usize, (f64, f64), (f64, f64), u32),
}

fn at(h: &Hom) -> Point {
    Vec3 { x: h[0], y: h[1], z: h[2] } / h[3]
}

/// A cone of directions around two others.
pub(crate) fn join(a: (Vec3, f64), b: (Vec3, f64)) -> (Vec3, f64) {
    let angle = a.0.angle(b.0);
    if angle + b.1 <= a.1 {
        return a;
    }
    if angle + a.1 <= b.1 {
        return b;
    }
    let half = 0.5 * (angle + a.1 + b.1);
    match (a.0 + b.0).try_unit() {
        // The middle direction, a little wider than need be when the two
        // cones differ in size.
        Some(axis) if half < 1.5 => (axis, 0.5 * angle + a.1.max(b.1)),
        _ => (a.0, std::f64::consts::PI),
    }
}

/// Finds creases: lines where patches meet at an angle, and ends that do.
fn check_smooth(s: &NurbsSurface) -> Result<(), FreeError> {
    for along_v in [false, true] {
        if let Some(at) = s.creases(along_v).next() {
            return Err(FreeError::Crease { along_v, at });
        }
        let closed = if along_v { s.closed_v() } else { s.closed_u() };
        if !closed && s.ends_touch(along_v) {
            return Err(FreeError::Seam { along_v });
        }
    }
    Ok(())
}

/// Refuses surfaces on which a point cannot be put to its place, because the
/// parameters there have too few digits for the distance they stand for.
fn check_even(s: &NurbsSurface) -> Result<(), FreeError> {
    let (bu, bv) = s.breaks();
    for (k, b) in s.boxes().iter().enumerate() {
        let (i, j) = (k % (bu.len() - 1), k / (bu.len() - 1));
        for (along_v, b01, n, i) in [(false, bu, s.degrees().0, i), (true, bv, s.degrees().1, j)] {
            // The derivative is at most the degree times the longest step between
            // control points, over the range. This is for weights that are about
            // even. A parameter is rounded by half a unit of its last digit.
            let speed = n as f64 * b.diagonal() / (b01[i + 1] - b01[i]);
            if speed * 0.5 * f64::EPSILON * b01[b01.len() - 1] > 0.1 * TOL {
                return Err(FreeError::Uneven { along_v, at: b01[i] });
            }
        }
    }
    Ok(())
}

/// Finds the sides that are shorter than `TOL`.
fn poles(s: &NurbsSurface) -> SmallVec<[Pole; 2]> {
    let (nu, nv) = s.counts();
    let pts = s.control_points();
    let ((u0, u1), (v0, v1)) = s.domain();
    let b = s.bounds();
    let far = b.min.abs().max(b.max.abs()).max_elem();
    let tol = TOL + 8.0 * f64::EPSILON * far;
    let mut out = SmallVec::new();
    // Each side as its first control point, the step to the next, and how many.
    let sides = [
        (false, v0, 0, 1, nu),
        (false, v1, (nv - 1) * nu, 1, nu),
        (true, u0, 0, nu, nv),
        (true, u1, nu - 1, nu, nv),
    ];
    for (sideways, place, from, step, n) in sides {
        let first = at(&pts[from]);
        if (1..n).all(|k| at(&pts[from + k * step]).dist(first) <= tol) {
            out.push(Pole { p: first, at: place, sideways });
        }
    }
    out
}

/// Lets the surface reach beyond its border like [`with_margin`]. Where its two ends come
/// close to each other, the margins stay clear of the other end. Over a gap that is
/// smaller than them, the surface would be there twice.
fn with_clear_margin(s: NurbsSurface, poles: &[Pole]) -> NurbsSurface {
    let (mut t, mut grow) = with_margin(&s, poles);
    for (along_v, i) in [(false, 0), (true, 2)] {
        let by = grow[i] + grow[i + 1];
        // Ends that touch keep the margins, as no margin is small enough for them.
        if by == 0.0
            || ends_apart(&t, along_v, [grow[i], grow[i + 1]], poles)
            || !ends_apart(&s, along_v, [0.0; 2], poles)
        {
            continue;
        }
        let mut less = facing(&s, along_v) / (8.0 * by);
        for round in 0..=8 {
            let k = if round < 8 { less.min(0.25) } else { 0.0 };
            (grow[i], grow[i + 1]) = (grow[i] * k, grow[i + 1] * k);
            less = 0.25;
            // A part of margins that were fine is fine, too.
            if let Some(smaller) = s.extended((grow[0], grow[1]), (grow[2], grow[3])) {
                t = smaller;
                if ends_apart(&t, along_v, [grow[i], grow[i + 1]], poles) {
                    break;
                }
            }
        }
    }
    t
}

/// The least distance between the two ends of a direction, seen at the same places of
/// the other direction. They can be closer at places that are not opposite each other,
/// so this is only a first guess.
fn facing(s: &NurbsSurface, along_v: bool) -> f64 {
    let ((u0, u1), (v0, v1)) = s.domain();
    let (bu, bv) = s.breaks();
    let across = |y: f64| {
        if along_v {
            s.eval(y, v0).dist2(s.eval(y, v1))
        } else {
            s.eval(u0, y).dist2(s.eval(u1, y))
        }
    };
    let middles = if along_v { bu } else { bv }.windows(2).map(|w| across(0.5 * (w[0] + w[1])));
    middles.fold(f64::INFINITY, f64::min).sqrt()
}

/// Whether the margins at the two ends of a direction, `by` wide, are proved to be
/// farther from the opposite outer patches than they are wide. Two pieces are apart if
/// the control points of one are on one side of a plane and those of the other beyond it.
/// Ends that run into a pole meet there, and the quarter of a patch next to it is left
/// out. Two ends that are apart farther out come together evenly in it.
fn ends_apart(t: &NurbsSurface, along_v: bool, by: [f64; 2], poles: &[Pole]) -> bool {
    type Piece = (u32, f64, f64);
    let (bu, bv) = t.breaks();
    let (here, other) = if along_v { (bv, bu) } else { (bu, bv) };
    let (n, m) = (here.len() - 1, other.len() - 1);
    // Ends that are closer than this touch.
    let room = by[0].max(by[1]) + 0.1 * TOL;
    // The outer `share` of the outer patch at an end, between two places across it.
    let part = |end: usize, share: f64, (l, a, b): Piece| {
        let (k, x) = if end == 0 { (0, (0.0, share)) } else { (n - 1, (1.0 - share, 1.0)) };
        let l = l as usize;
        if along_v { t.part(l, k, (a, b), x) } else { t.part(k, l, x, (a, b)) }
    };
    let net = |end, share, piece| part(end, share, piece).iter().map(at).collect::<Vec<Point>>();
    let outwards = |end: usize, (l, a, b): Piece| {
        let l = l as usize;
        let (x, y) = (here[end * n], other[l] + (other[l + 1] - other[l]) * 0.5 * (a + b));
        let d = if along_v { t.d1(y, x).2 } else { t.d1(x, y).1 };
        d.try_unit().unwrap_or(Vec3::ZERO) * if end == 0 { -1.0 } else { 1.0 }
    };
    let middle = |p: &[Point]| p.iter().fold(Vec3::ZERO, |s, x| s + *x) / p.len() as f64;
    let halves = |(l, a, b): Piece| [(l, a, 0.5 * (a + b)), (l, 0.5 * (a + b), b)];
    let pole = |y: f64| poles.iter().any(|p| p.sideways == along_v && p.at == y);
    let (low, high) = (pole(other[0]), pole(other[m]));
    let whole = |l: u32| -> Piece {
        let a = if low && l == 0 { 0.25 } else { 0.0 };
        (l, a, if high && l as usize == m - 1 { 0.75 } else { 1.0 })
    };
    [0, 1].into_iter().all(|end| {
        let share = by[end] / (here[end * (n - 1) + 1] - here[end * (n - 1)]);
        let boxes = |end: usize, share: f64| {
            (0..m as u32)
                .map(move |l| (Aabb::from_points(part(end, share, whole(l)).iter().map(at)), l))
        };
        let others = Bvh::new(boxes(1 - end, 0.5).collect());
        // Enough for a few looks at each pair of a long wall.
        let mut tries = 10_000 + 50 * m;
        let mut todo: Vec<(Piece, Piece, u32)> = Vec::new();
        boxes(end, share).all(|(strip, l)| {
            let strip = strip.grow(room);
            others.visit(|b| b.overlaps(&strip), |k| todo.push((whole(l), whole(k), 0)));
            while let Some((p, q, depth)) = todo.pop() {
                let (a, b) = (net(end, share, p), net(1 - end, 0.5, q));
                let (d, e) = (outwards(end, p), -outwards(1 - end, q));
                let apart = |d: Vec3| {
                    let high = a.iter().map(|x| x.dot(d)).fold(f64::NEG_INFINITY, f64::max);
                    b.iter().all(|x| x.dot(d) > high + room)
                };
                let ways = [d, e, d + e, middle(&b) - middle(&a)];
                if ways.into_iter().filter_map(|d| d.try_unit()).any(apart) {
                    continue;
                }
                tries -= 1;
                if depth == 8 || tries == 0 {
                    return false;
                }
                let four =
                    halves(p).into_iter().flat_map(|p| halves(q).map(move |q| (p, q, depth + 1)));
                todo.extend(four);
            }
            true
        })
    })
}

/// Lets the surface reach beyond its border, except at poles, as far as it goes on well.
/// Also says how far that is at the start and the end of `u` and `v`.
fn with_margin(s: &NurbsSurface, poles: &[Pole]) -> (NurbsSurface, [f64; 4]) {
    let (bu, bv) = s.breaks();
    let ends = |b: &[f64], closed: bool, sideways: bool| {
        let n = b.len() - 1;
        let reach = |at: f64, first: f64| {
            let pole = poles.iter().any(|p| p.sideways == sideways && p.at == at);
            if closed || pole { 0.0 } else { (0.1 * first).min(0.02 * (b[n] - b[0])) }
        };
        [reach(b[0], b[1] - b[0]), reach(b[n], b[n] - b[n - 1])]
    };
    let (gu, gv) = (ends(bu, s.closed_u(), true), ends(bv, s.closed_v(), false));
    let mut grow = [gu[0], gu[1], gv[0], gv[1]];
    // After seven reductions the margin is about a millionth of the domain, which
    // is of no use any more. A side that folds even then gets none.
    for round in 0..=8 {
        if let Some(t) = s.extended((grow[0], grow[1]), (grow[2], grow[3])) {
            let bad = (0..4).filter(|&i| grow[i] > 0.0 && !goes_on(&t, i, grow[i]));
            let bad: Vec<usize> = bad.collect();
            if bad.is_empty() {
                return (t, grow);
            }
            bad.into_iter().for_each(|i| grow[i] *= if round < 7 { 0.25 } else { 0.0 });
        } else {
            grow.iter_mut().for_each(|g| *g *= 0.25);
        }
    }
    (s.clone(), [0.0; 4])
}

/// Whether a surface goes on as before in the strip of the width `by` that was
/// added at the start of `u`, the end of `u`, the start of `v` or the end of `v`.
fn goes_on(t: &NurbsSurface, side: usize, by: f64) -> bool {
    let (along_v, end) = (side >= 2, side % 2 == 1);
    let (bu, bv) = t.breaks();
    let (here, other) = if along_v { (bv, bu) } else { (bu, bv) };
    let n = here.len() - 1;
    // The strip is a part of the outer patches.
    let (k, part, out, border) = if end {
        (n - 1, (1.0 - by / (here[n] - here[n - 1]), 1.0), here[n], here[n] - by)
    } else {
        (0, (0.0, by / (here[1] - here[0])), here[0], here[0] + by)
    };
    let area = |x: f64, y: f64| {
        let (_, du, dv) = if along_v { t.d1(y, x) } else { t.d1(x, y) };
        du.cross(dv)
    };
    other.windows(2).enumerate().all(|(l, w)| {
        // The patches should not become much larger or smaller there, since
        // steps from the border would then go wrong. This is about quality, so
        // it is enough to look at the joints and between them. Next to a pole
        // there is no area to compare.
        let middle = area(border, 0.5 * (w[0] + w[1])).norm2();
        let even = |y: f64| {
            let (m, n) = (area(border, y), area(out, y));
            let ratio = m.dot(n) / m.norm2().max(1e-300);
            m.norm2() <= 1e-12 * middle || (ratio > 0.5 && ratio < 2.0)
        };
        if ![w[0], 0.5 * (w[0] + w[1]), w[1]].into_iter().all(even) {
            return false;
        }
        // That it does not fold needs a proof. All normals of a piece of the
        // strip are in a cone of less than 90 degrees, and so on one side of
        // the plane across its axis.
        let mut todo: SmallVec<[(f64, f64, u32); 8]> = smallvec![(0.0, 1.0, 0)];
        while let Some((a, b, depth)) = todo.pop() {
            let cone =
                if along_v { t.cone_of(l, k, (a, b), part) } else { t.cone_of(k, l, part, (a, b)) };
            if cone.half_angle < 0.5 * std::f64::consts::PI {
                continue;
            }
            if depth == 6 {
                return false;
            }
            let m = 0.5 * (a + b);
            todo.extend([(a, m, depth + 1), (m, b, depth + 1)]);
        }
        true
    })
}

/// Parameters between two others, the short way round where a direction is
/// closed.
pub(crate) fn between(s: &NurbsSurface, a: Vec2, b: Vec2, k: f64) -> Vec2 {
    let go = |a: f64, b: f64, closed: bool| {
        let d = if closed { crate::math::angle_diff(b, a) } else { b - a };
        a + d * k
    };
    vec2(go(a.x, b.x, s.closed_u()), go(a.y, b.y, s.closed_v()))
}
