//! The boundary of a face laid out in the parameters of its surface.
//!
//! Point location and loop nesting work on columns: lines of constant `u`. A
//! boundary piece that runs towards larger `u` has the face above it, one that
//! runs towards smaller `u` has the face below it. So the first boundary above
//! a point decides whether the point is inside, and no seam, winding number or
//! unwrapped copy of the boundary is needed on periodic surfaces.

use super::body::EdgeGeom;
use crate::TOL;
use crate::bvh::{Bvh, Ray};
use crate::geom::{Curve, Free, Surface};
use crate::math::poly::{bernstein_roots, find_root, find_root_near};
use crate::math::{Aabb, Frame, Point, Vec2, Vec3, angle_diff, vec::vec2};
use smallvec::{SmallVec, smallvec};
use std::cell::Cell;
use std::f64::consts::{PI, TAU};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

/// Where a point lies relative to a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Loc {
    In,
    Out,
    /// On the boundary: loop, fin within the loop, and edge parameter.
    On {
        lp: u32,
        fin: u32,
        t: f64,
    },
}

/// A stretch of boundary that is monotone in the column coordinate `a`.
#[derive(Clone, Copy, Debug)]
struct Seg {
    /// Column coordinates of the ends. Neighbours store the very same number
    /// for the end they share, so both always agree on which side of a column
    /// it lies.
    a0: f64,
    a1: f64,
    /// Signed way from `a0` to `a1`, less than half a turn.
    da: f64,
    b0: f64,
    b1: f64,
    /// Edge parameters in the direction of the loop.
    t0: f64,
    t1: f64,
    fin: u32,
}

/// Stands for the edge of a segment that lies in the apex of a cone, or in a
/// pole of a free-form surface.
const TURN: u32 = u32::MAX;

/// The lists of a loop. Most loops have four edges, and those need no memory of
/// their own.
type Fins = SmallVec<[(Arc<EdgeGeom>, bool); 4]>;
type Segs = SmallVec<[Seg; 4]>;

/// One loop in surface parameters.
#[derive(Debug)]
pub struct LoopChart {
    fins: Fins,
    segs: Segs,
    pub bbox: Aabb,
    /// The largest gap of an edge, or between two edges at a corner. That far the
    /// boundary can leave the boxes of the edges.
    gap: f64,
    /// Same loop with the roles of `u` and `v` exchanged, for a surface that
    /// closes in both directions.
    swapped: Box<[Seg]>,
    frame: Frame,
}

/// A place where a column meets the boundary.
#[derive(Clone, Copy, Debug)]
struct Hit {
    b: f64,
    lp: u32,
    /// The loop runs towards larger `a` here.
    up: bool,
    /// Tells hits on different edges apart.
    edge: usize,
}

/// A group number for each loop.
pub type Groups = SmallVec<[u32; 8]>;

/// The layouts of the loops of a face, usually one.
pub type LoopCharts = SmallVec<[Arc<LoopChart>; 1]>;

#[derive(Debug)]
pub struct Chart {
    /// The surface, with the axis of a sphere turned so that both poles are
    /// away from the boundary.
    surface: Surface,
    sense: bool,
    pub loops: LoopCharts,
    /// Whether the north pole of a sphere is inside.
    top: OnceLock<bool>,
    bbox: Aabb,
    /// The largest gap of an edge or at a corner.
    gap: f64,
    index: FinIndex,
}

/// Box tree over the fins of a face with many edges. It is built once the face
/// has been asked about often enough to pay for it.
#[derive(Debug, Default)]
struct FinIndex {
    fins: u32,
    asked: AtomicU32,
    /// Few faces need one, so the others only have room for a pointer.
    tree: OnceLock<Box<(Bvh, Vec<FinRef>)>>,
}

/// A fin and its pieces of boundary.
#[derive(Clone, Copy, Debug)]
struct FinRef {
    lp: u32,
    fin: u32,
    from: u32,
    to: u32,
}

/// Surface parameters with an optional exchange of `u` and `v`.
#[derive(Clone, Copy)]
struct Coords<'a> {
    s: &'a Surface,
    swap: bool,
}

impl Coords<'_> {
    fn at(&self, p: Point) -> (f64, f64) {
        self.at_from(p, None)
    }
    /// The same for a point with coordinates of about `hint`.
    fn at_from(&self, p: Point, hint: Option<(f64, f64)>) -> (f64, f64) {
        let q = match self.s.free() {
            Some(s) => s.foot_of(p, hint.map(|h| self.uv(h))),
            None => self.s.invert(p),
        };
        if self.swap { (q.y, q.x) } else { (q.x, q.y) }
    }
    fn uv(&self, (a, b): (f64, f64)) -> crate::math::Vec2 {
        if self.swap { vec2(b, a) } else { vec2(a, b) }
    }
    /// The coordinates at a parameter of a curve on the surface, with those of
    /// a place nearby if known.
    fn on_curve(&self, c: &Curve, t: f64, last: Option<(f64, f64)>) -> (f64, f64) {
        let ab = |q: Vec2| if self.swap { (q.y, q.x) } else { (q.x, q.y) };
        let known = match (c, self.s.free()) {
            (Curve::Section(c), Some(s)) => {
                if let Some((_, _, uv)) = c.on_free(s, t) {
                    return ab(uv);
                }
                c.foot_near(s, t)
            }
            _ => None,
        };
        self.at_from(c.eval(t), known.map(ab).or(last))
    }
    /// About the same, in next to no time. For curves that know it only.
    fn near_curve(&self, c: &Curve, t: f64) -> Option<(f64, f64)> {
        let (Curve::Section(c), Some(s)) = (c, self.s.free()) else { return None };
        c.foot_near(s, t).map(|q| if self.swap { (q.y, q.x) } else { (q.x, q.y) })
    }
    fn a_periodic(&self) -> bool {
        match self.s {
            Surface::Nurbs(s) if self.swap => s.surface().closed_v(),
            Surface::Nurbs(s) => s.surface().closed_u(),
            s => !s.is_plane(),
        }
    }
    fn b_periodic(&self) -> bool {
        match self.s {
            Surface::Nurbs(s) if self.swap => s.surface().closed_u(),
            Surface::Nurbs(s) => s.surface().closed_v(),
            s => matches!(s, Surface::Torus { .. }),
        }
    }
    /// Way from `a0` to `a1`, the short way round on a closed surface.
    fn a_way(&self, a1: f64, a0: f64) -> f64 {
        if self.a_periodic() { angle_diff(a1, a0) } else { a1 - a0 }
    }
    /// How fast `a` grows along a curve on a free-form surface. Zero where the
    /// curve keeps `a` constant. `last` is a place on the curve nearby.
    fn rise(&self, s: &Free, c: &Curve, t: f64, last: &Cell<Option<(f64, f64)>>) -> f64 {
        let at = self.on_curve(c, t, last.get());
        last.set(Some(at));
        let at = self.uv(at);
        let d = c.d1(t).1;
        let (_, du, dv) = s.surface().d1(at.x, at.y);
        let (da, db) = if self.swap { (dv, du) } else { (du, dv) };
        let (e, f, g) = (da.norm2(), da.dot(db), db.norm2());
        let det = e * g - f * f;
        if det <= 1e-12 * e * g {
            return 0.0;
        }
        let r = (d.dot(da) * g - d.dot(db) * f) / det;
        if r.abs() * e.sqrt() < 1e-9 * d.norm() { 0.0 } else { r }
    }
    /// Direction in which `a` grows at a point of the surface.
    fn a_dir(&self, p: Point) -> Vec3 {
        let f = self.s.frame();
        if self.s.is_plane() {
            return f.x;
        }
        let around = f.z.cross((p - f.o).reject(f.z)).unit();
        if self.swap { around.cross(self.s.normal(p)) } else { around }
    }
    /// Signed offset of `p` from the column `a0`, zero on the column.
    fn off(&self, p: Point, a0: f64) -> f64 {
        debug_assert!(self.s.free().is_none());
        let f = self.s.frame();
        if self.s.is_plane() {
            return (p - f.o).dot(f.x) - a0;
        }
        if self.swap {
            return angle_diff(self.at(p).0, a0);
        }
        let (s, c) = crate::math::sin_cos(a0);
        (p - f.o).dot(f.y * c - f.x * s)
    }
}

impl LoopChart {
    /// `sense` is that of the face: whether its outward normal is the natural
    /// normal of the surface.
    pub fn new(
        surface: &Surface,
        sense: bool,
        fins: impl IntoIterator<Item = (Arc<EdgeGeom>, bool)>,
    ) -> LoopChart {
        // Filled in where it stays, as it is large.
        let mut l = LoopChart {
            fins: fins.into_iter().collect(),
            segs: Segs::new(),
            bbox: Aabb::EMPTY,
            gap: 0.0,
            swapped: Box::default(),
            frame: *surface.frame(),
        };
        for (g, _) in &l.fins {
            l.bbox = l.bbox.union(g.bbox);
            l.gap = l.gap.max(g.gap);
        }
        let c = Coords { s: surface, swap: false };
        l.gap = build(c, sense, &l.fins, l.gap, &mut l.segs);
        if c.b_periodic() {
            let mut segs = Segs::new();
            l.gap = build(Coords { s: surface, swap: true }, sense, &l.fins, l.gap, &mut segs);
            l.swapped = segs.into_boxed_slice();
        }
        l
    }

    fn segs(&self, swap: bool) -> &[Seg] {
        if swap { &self.swapped } else { &self.segs }
    }

    fn column(&self, c: Coords, a0: f64, lp: u32, out: &mut SmallVec<[Hit; 16]>) {
        self.column_in(c, a0, lp, self.segs(c.swap), out);
    }

    fn column_in(&self, c: Coords, a0: f64, lp: u32, segs: &[Seg], out: &mut SmallVec<[Hit; 16]>) {
        for s in segs {
            let (x, y) = (c.a_way(s.a0, a0), c.a_way(s.a1, a0));
            // Half open, so a shared end point counts for one side only.
            if (x > 0.0) == (y > 0.0) {
                continue;
            }
            // Far apart: they straddle the opposite side of the axis.
            if c.a_periodic() && (x - y).abs() > PI {
                continue;
            }
            if s.fin == TURN {
                out.push(Hit { b: s.b0, lp, up: y > x, edge: 0 });
                continue;
            }
            let geom = &self.fins[s.fin as usize].0;
            let edge = Arc::as_ptr(geom) as usize;
            if let Some(b) = on_circle(c, &geom.curve, s, a0) {
                out.push(Hit { b, lp, up: y > x, edge });
                continue;
            }
            // Work along the curve whatever way the loop runs, so that two loops
            // on both sides of one edge get the very same number.
            let (t0, t1) = if s.t0 < s.t1 { (s.t0, s.t1) } else { (s.t1, s.t0) };
            if c.s.free().is_some() {
                let b = on_free(c, &geom.curve, (t0, t1), s, a0);
                out.push(Hit { b, lp, up: y > x, edge });
                continue;
            }
            if let Curve::Section(s) = &geom.curve
                && let Some((_, p)) = s.cross(t0, t1, |p| c.off(p, a0))
            {
                out.push(Hit { b: c.at(p).1, lp, up: y > x, edge });
                continue;
            }
            let t = match &geom.curve {
                Curve::Line { o, d } if c.s.is_plane() => {
                    let fx = c.s.frame().x;
                    let t = -c.off(*o, a0) / d.dot(fx);
                    // A line that lies in the column to the last bit.
                    if t.is_nan() { t0 } else { t.clamp(t0, t1) }
                }
                curve => {
                    let f = |t: f64| c.off(curve.eval(t), a0);
                    let (f0, f1) = (f(t0), f(t1));
                    if f0 == 0.0 || (f0 > 0.0) == (f1 > 0.0) {
                        // Rounding at an end: the column passes through it.
                        if f0.abs() < f1.abs() { t0 } else { t1 }
                    } else {
                        find_root(f, t0, f0, t1, f1)
                    }
                }
            };
            let b = c.at(geom.curve.eval(t)).1;
            out.push(Hit { b, lp, up: y > x, edge });
        }
    }

    /// Fin and parameter of the boundary point within `tol` of `p`, if any. The
    /// gap of an edge counts `wide` times on top of that.
    fn touching(&self, p: Point, tol: f64, wide: f64) -> Option<(u32, f64)> {
        let reach = tol + wide * self.gap;
        if !self.bbox.grow(reach).contains(p) {
            return None;
        }
        let mut best: Option<(f64, u32, f64)> = None;
        for (i, (g, _)) in self.fins.iter().enumerate() {
            if g.bbox.grow(reach).contains(p) {
                let (t, d) = g.nearest(p);
                if d <= tol + wide * g.gap && best.is_none_or(|b| d < b.0) {
                    best = Some((d, i as u32, t));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }
}

/// Where a column meets a piece of boundary on a free-form surface.
fn on_free(c: Coords, curve: &Curve, (t0, t1): (f64, f64), s: &Seg, a0: f64) -> f64 {
    let (first, last) = if s.t0 < s.t1 { (s.b0, s.b1) } else { (s.b1, s.b0) };
    if t0 == t1 {
        return first;
    }
    let guess = |t: f64| {
        let k = (t - t0) / (t1 - t0);
        let step = if c.b_periodic() { angle_diff(last, first) } else { last - first };
        (a0, first + step * k)
    };
    let at = |t: f64| c.on_curve(curve, t, Some(guess(t)));
    let f = |t: f64| c.a_way(at(t).0, a0);
    // The ends are known, and next to a pole they cannot be worked out again.
    let (x, y) = (c.a_way(s.a0, a0), c.a_way(s.a1, a0));
    let (f0, f1) = if s.t0 < s.t1 { (x, y) } else { (y, x) };
    let t = if f0 == 0.0 {
        t0
    } else if f1 == 0.0 {
        t1
    } else if c.near_curve(curve, t0).is_some() {
        let rough = |t: f64| c.a_way(c.near_curve(curve, t).map_or(a0, |x| x.0), a0);
        find_root_near(rough, f, t0, f0, t1, f1)
    } else {
        find_root(f, t0, f0, t1, f1)
    };
    if t == t0 {
        first
    } else if t == t1 {
        last
    } else {
        at(t).1
    }
}

/// Where a column meets a piece of a circle, in the two common cases that need
/// no search: a circle square to the axis, and any circle in a plane.
#[inline]
fn on_circle(c: Coords, curve: &Curve, s: &Seg, a0: f64) -> Option<f64> {
    let Curve::Circle { f, r } = curve else { return None };
    let fr = c.s.frame();
    if c.s.free().is_some() {
        return None;
    }
    if c.swap || f.z.cross(fr.z).norm2() > 1e-24 {
        return None;
    }
    if !c.s.is_plane() {
        // The same number whatever way the loop runs. On the inside of a torus
        // rounding can put one end at half a turn and the other at minus that.
        let apart = c.b_periodic() && (s.b0 - s.b1).abs() > PI;
        return Some(if apart { s.b0.max(s.b1) } else { 0.5 * (s.b0 + s.b1) });
    }
    let m = f.o - fr.o;
    let dx = a0 - m.dot(fr.x);
    let h = (r * r - dx * dx).max(0.0).sqrt();
    // A counter-clockwise circle runs towards larger `a` on its lower half.
    let rising = (s.da > 0.0) == (s.t1 > s.t0);
    let lower = rising == (f.z.dot(fr.z) > 0.0);
    Some(m.dot(fr.y) + if lower { -h } else { h })
}

/// Cuts the fins of a loop into pieces that are monotone in `a`. Returns the
/// larger one of `gap` and the largest gap at a corner.
fn build(c: Coords, sense: bool, fins: &[(Arc<EdgeGeom>, bool)], gap: f64, segs: &mut Segs) -> f64 {
    let gap = Cell::new(gap);
    segs.reserve_exact(fins.len());
    // Where all columns meet: at the low end, at the high end.
    let ends = ends(c);
    let some_end = ends.iter().any(Option::is_some);
    let pole = |p: Point, gap: f64| {
        let near = |q: Point| {
            let r = 1e-7 + 3.0 * gap;
            q.dist2(p) < r * r
        };
        some_end && ends.iter().flatten().any(|x| near(x.1))
    };
    // For a corner whose edges end at different points, away from any pole:
    // whether it is where the first one ends. That does not depend on the
    // direction, so the loops on both sides of the edges have the same corner.
    let loose = |s: &Seg, r: &Seg| {
        let (g, h) = (&fins[s.fin as usize].0, &fins[r.fin as usize].0);
        let (p, q) = ends_at(g, s.t1, h, r.t0);
        let apart = p.dist(q) > 1e-7 && !pole(p, g.gap.max(h.gap));
        if apart {
            gap.set(gap.get().max(p.dist(q)));
        }
        apart.then(|| (p.x, p.y, p.z) < (q.x, q.y, q.z))
    };
    for (i, (g, fwd)) in fins.iter().enumerate() {
        let mut ts: SmallVec<[f64; 16]> = SmallVec::new();
        ts.push(g.t0);
        // The place looked at last, to start from on a free-form surface.
        let last = Cell::new(None);
        let rises = |t: f64| {
            if let Some(s) = c.s.free() {
                return c.rise(s, &g.curve, t, &last);
            }
            let (p, d) = g.curve.d1(t);
            d.dot(c.a_dir(p))
        };
        let ruling = match &g.curve {
            _ if c.s.free().is_some() => false,
            Curve::Line { .. } => true,
            // A circle square to the axis, or a tube circle, holds one of the
            // coordinates constant and needs no search for turning points.
            Curve::Circle { f, .. } if !c.s.is_plane() => {
                let n = ((g.t1 - g.t0) / 1.6).ceil() as usize;
                for k in 1..n {
                    ts.push(g.t0 + (g.t1 - g.t0) * k as f64 / n as f64);
                }
                f.z.cross(c.s.frame().z).norm() < 1e-9
            }
            _ => false,
        };
        if !ruling {
            if c.s.is_plane() && !matches!(g.curve, Curve::Section(_)) {
                let f = c.s.frame();
                ts.truncate(1);
                ts.extend(g.curve.turning_params(|p| (p - f.o).dot(f.x), 1, g.t0, g.t1, 0.0));
            } else {
                let mut cuts: SmallVec<[f64; 32]> = SmallVec::new();
                g.curve.smooth_cuts(g.t0, g.t1, &mut cuts);
                let more = match &g.curve {
                    Curve::Section(_) => 1,
                    Curve::Nurbs(c) => c.degree(),
                    _ => 4usize.div_ceil(cuts.len() - 1),
                };
                if more > 1 {
                    let old = std::mem::take(&mut cuts);
                    for w in old.windows(2) {
                        cuts.extend(
                            (0..more).map(|k| w[0] + (w[1] - w[0]) * k as f64 / more as f64),
                        );
                    }
                    cuts.push(g.t1);
                }
                ts.clear();
                ts.push(g.t0);
                // Between two nodes a section curve is nearly a cubic, which may turn twice.
                let cubic = matches!(g.curve, Curve::Section(_)) && c.s.free().is_none() && !c.swap;
                let ends = Cell::new(None);
                let rises = |t: f64| {
                    if !cubic {
                        return rises(t);
                    }
                    let (p, d) = g.curve.d1(t);
                    ends.set(Some((p, d)));
                    d.dot(c.a_dir(p))
                };
                let mut r0 = rises(cuts[0]);
                let start = last.get();
                let mut from = ends.get();
                for w in cuts.windows(2) {
                    let r1 = rises(w[1]);
                    let to = ends.get();
                    let mut stops: SmallVec<[(f64, f64); 4]> = SmallVec::new();
                    if let (Some(from), Some(to)) = (from, to) {
                        between_turns(c, from, to, w[1] - w[0], |x| {
                            let t = w[0] + (w[1] - w[0]) * x;
                            stops.push((t, rises(t)));
                        });
                    }
                    from = to;
                    stops.push((w[1], r1));
                    let mut t0 = w[0];
                    for (t1, r1) in stops {
                        if r0 * r1 < 0.0 {
                            ts.push(match &g.curve {
                                Curve::Section(s) if c.s.free().is_none() => {
                                    let rough = |t: f64| {
                                        let (p, d) = s.rough(t);
                                        d.dot(c.a_dir(p))
                                    };
                                    find_root_near(rough, rises, t0, r0, t1, r1)
                                }
                                _ => find_root(rises, t0, r0, t1, r1),
                            });
                        }
                        if t1 < g.t1 {
                            ts.push(t1);
                        }
                        (t0, r0) = (t1, r1);
                    }
                }
                last.set(start);
            }
        }
        ts.push(g.t1);
        ts.sort_unstable_by(f64::total_cmp);
        if !*fwd {
            ts.reverse();
        }
        let at = |t: f64| {
            let p = g.curve.eval(t);
            let (mut a, b) = c.on_curve(&g.curve, t, last.get());
            // The angle at an apex is that of the ruling that runs into it.
            if pole(p, g.gap) {
                // Far enough away for an edge that misses the apex a little.
                let k = match g.gap {
                    0.0 => 1e-4,
                    gap => (100.0 * gap / g.length_hint()).clamp(1e-4, 0.1),
                };
                let k = if t - g.t0 < g.t1 - t { k } else { -k };
                a = c.at(g.curve.eval(t + k * (g.t1 - g.t0))).0;
                if let Some(s) = c.s.free().filter(|_| !c.swap) {
                    a = into_pole(s, g.curve.d1(t).1 * k.signum(), a, b);
                }
            }
            last.set(Some((a, b)));
            (a, b)
        };
        let mut prev = (ts[0], at(ts[0]));
        let from = segs.len();
        for &t in &ts[1..] {
            let mut next = (t, at(t));
            // Rounding along a line of constant `a`.
            if c.s.free().is_some()
                && c.a_way(next.1.0, prev.1.0).abs() < 1e-10 * next.1.0.abs().max(1.0)
            {
                next.1.0 = prev.1.0;
            }
            if t != prev.0 {
                push_split(c, segs, i as u32, prev, next, &at, 0);
            }
            prev = next;
        }
        // Make neighbours agree on the shared end point to the last bit.
        if from > 0 && from < segs.len() {
            join(c, segs, from - 1, from, loose);
        }
    }
    if segs.len() > 1 {
        let l = segs.len() - 1;
        join(c, segs, l, 0, loose);
    }
    for (end, sense) in ends.into_iter().zip([sense, !sense]) {
        if let Some(end) = end {
            turn_at_apex(c, sense, end, fins, segs);
        }
    }
    gap.get()
}

/// Calls `f` with a place between any two turning points of a cubic, from 0 to 1, since
/// the signs at its ends do not show them. `p` and `q` are the points and directions at
/// the ends, and `h` is the way between them. The turning points are the roots of a
/// polynomial. For the angle around an axis that is `(p - o) x p' . z`, of degree 5.
fn between_turns(c: Coords, p: (Point, Vec3), q: (Point, Vec3), h: f64, f: impl FnMut(f64)) {
    let fr = c.s.frame();
    let flat = |v: Vec3| vec2(v.dot(fr.x), v.dot(fr.y));
    let (p0, p1) = (flat(p.0 - fr.o), flat(q.0 - fr.o));
    let (d0, d1) = (flat(p.1) * (h / 3.0), flat(q.1) * (h / 3.0));
    let q = [p0, p0 + d0, p1 - d1, p1];
    let way = [d0, q[2] - q[1], d1];
    // The coefficients in Bernstein form, from the products of those of both factors.
    let x = |i: usize, j: usize| q[i].x * way[j].y - q[i].y * way[j].x;
    let (round, flat);
    let poly: &[f64] = if c.s.is_plane() {
        flat = way.map(|e| e.x);
        &flat
    } else {
        round = [
            x(0, 0),
            0.4 * x(0, 1) + 0.6 * x(1, 0),
            0.1 * x(0, 2) + 0.6 * x(1, 1) + 0.3 * x(2, 0),
            0.3 * x(1, 2) + 0.6 * x(2, 1) + 0.1 * x(3, 0),
            0.6 * x(2, 2) + 0.4 * x(3, 1),
            x(3, 2),
        ];
        &round
    };
    // Descartes: without two changes of sign there are no two roots.
    let mut last = 0.0;
    let mut changes = 0;
    for &v in poly.iter().filter(|&&v| v != 0.0) {
        changes += (v * last < 0.0) as u32;
        last = v;
    }
    if changes < 2 {
        return;
    }
    let mut roots: SmallVec<[f64; 5]> = SmallVec::new();
    bernstein_roots(poly, &mut |x| roots.push(x));
    roots.sort_unstable_by(f64::total_cmp);
    roots.windows(2).map(|r| 0.5 * (r[0] + r[1])).for_each(f);
}

/// The column along which a curve with the direction `d` leaves a pole at the
/// height `b`, which is about `a`.
fn into_pole(s: &Free, d: Vec3, a: f64, b: f64) -> f64 {
    let up = s.surface().normal(a, b);
    // Zero where the column runs along `d`.
    let off = |a: f64| s.surface().d1(a, b).2.unit().dot(up.cross(d.unit()));
    let (mut x, mut fx) = (a, off(a));
    let mut y = a + 1e-3;
    for _ in 0..8 {
        let fy = off(y);
        if fy == fx || (y - x).abs() < 1e-15 {
            break;
        }
        let z = y - fy * (y - x) / (fy - fx);
        if !z.is_finite() || (z - a).abs() > 0.1 {
            return a;
        }
        (x, fx, y) = (y, fy, z);
    }
    y
}

/// Where all columns of a surface run into one point: at the low end and at the
/// high end, with the height. The poles of a sphere are not among them, since
/// they are kept clear of the boundary.
fn ends(c: Coords) -> [Option<(f64, Point)>; 2] {
    match c.s {
        _ if c.swap => [None, None],
        Surface::Cone { r, sin, .. } => [c.s.apex().map(|p| (-r / sin, p)), None],
        Surface::Nurbs(s) => {
            let point = |at: Option<f64>| {
                at.and_then(|x| {
                    s.poles().iter().find(|p| !p.sideways && p.at == x).map(|p| (x, p.p))
                })
            };
            let (a, b) = s.ends();
            [point(a), point(b)]
        }
        _ => [None, None],
    }
}

/// A loop that passes through the apex of a cone turns there from one ruling
/// to another. The turn becomes a stretch of boundary at the height of the
/// apex, with the face above it. At a high end the face is below it, which
/// comes to the same as the opposite `sense`.
fn turn_at_apex(
    c: Coords,
    sense: bool,
    (b, apex): (f64, Point),
    fins: &[(Arc<EdgeGeom>, bool)],
    segs: &mut Segs,
) {
    let n = segs.len();
    let mut i = 0;
    while i < segs.len() {
        let j = (i + 1) % segs.len();
        let (s, r) = (segs[i], segs[j]);
        let at_apex = s.fin != TURN && {
            let g = &fins[s.fin as usize].0;
            g.curve.eval(s.t1).dist(apex) < 1e-7 + 3.0 * g.gap
        };
        if n > 1 && r.fin != TURN && at_apex && s.a1 != r.a0 {
            let way = if sense { 1.0 } else { -1.0 };
            let d = (r.a0 - s.a1) * way;
            let d = if c.a_periodic() { d - (d / TAU).floor() * TAU } else { d };
            if d <= 0.0 {
                i += 1;
                continue;
            }
            if !c.a_periodic() {
                let (a0, a1) = (s.a1, r.a0);
                let turn = Seg { a0, a1, da: a1 - a0, b0: b, b1: b, t0: 0.0, t1: 0.0, fin: TURN };
                segs.insert(i + 1, turn);
                i += 2;
                continue;
            }
            let m = (d / 1.6).ceil().max(1.0) as usize;
            let at = |k: usize| match k {
                0 => s.a1,
                k if k == m => r.a0,
                k => angle_diff(s.a1 + way * d * k as f64 / m as f64, 0.0),
            };
            for k in 0..m {
                let seg = Seg {
                    a0: at(k),
                    a1: at(k + 1),
                    da: way * d / m as f64,
                    b0: b,
                    b1: b,
                    t0: 0.0,
                    t1: 0.0,
                    fin: TURN,
                };
                segs.insert(i + 1 + k, seg);
            }
            i += m;
        }
        i += 1;
    }
}

fn push_split(
    c: Coords,
    segs: &mut Segs,
    fin: u32,
    p: (f64, (f64, f64)),
    q: (f64, (f64, f64)),
    at: &impl Fn(f64) -> (f64, f64),
    depth: u32,
) {
    let da = c.a_way(q.1.0, p.1.0);
    if c.a_periodic() && da.abs() > 1.7 && depth < 24 {
        let t = 0.5 * (p.0 + q.0);
        let m = (t, at(t));
        push_split(c, segs, fin, p, m, at, depth + 1);
        push_split(c, segs, fin, m, q, at, depth + 1);
        return;
    }
    segs.push(Seg { a0: p.1.0, a1: q.1.0, da, b0: p.1.1, b1: q.1.1, t0: p.0, t1: q.0, fin });
}

/// The two points at a corner whose parameters differ by more than rounding.
#[cold]
fn ends_at(g: &EdgeGeom, t: f64, h: &EdgeGeom, u: f64) -> (Point, Point) {
    (g.curve.eval(t), h.curve.eval(u))
}

/// Gives segment `j` the end of segment `i` as its start, to the last bit. A segment
/// at constant `a` stays that way, so then those after it move as well.
/// Otherwise a column in the gap would meet the loop an odd number of times.
/// Where a loop passes through an apex the two are really apart. `loose` tells
/// for a loose corner whether it is at the end of piece `i`. Otherwise that piece
/// moves.
#[inline]
fn join(
    c: Coords,
    segs: &mut [Seg],
    i: usize,
    j: usize,
    loose: impl Fn(&Seg, &Seg) -> Option<bool>,
) {
    let (end, start) = (segs[i].a1, segs[j].a0);
    if end.to_bits() == start.to_bits() {
        return;
    }
    let (off, size) = (c.a_way(end, start).abs(), 1.0 + 1e-6 * start.abs());
    let corner = if off > 1e-9 * size { loose(&segs[i], &segs[j]) } else { None };
    if off >= 1e-3 * size && corner.is_none() {
        return;
    }
    let n = segs.len();
    if corner == Some(false) {
        for k in (i + 1..=i + n).rev().map(|k| k % n) {
            if segs[k].a1 != end {
                break;
            }
            let level = segs[k].a0 == end;
            segs[k].a1 = start;
            if !level {
                break;
            }
            segs[k].a0 = start;
        }
        return;
    }
    for k in (j..j + n).map(|k| k % n) {
        if segs[k].a0 != start {
            break;
        }
        let level = segs[k].a1 == start;
        segs[k].a0 = end;
        if !level {
            break;
        }
        segs[k].a1 = end;
    }
}

/// What a loop has below it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Under {
    /// The outside of the face. On a plane the loop is an outer boundary.
    Nothing,
    /// The inside, so the loop is a hole. The next loop further down is on the same
    /// region, if there is one.
    Face(Option<u32>),
}

impl Chart {
    /// A chart from loops that were laid out on this very surface.
    pub fn from_loops(surface: Surface, sense: bool, loops: LoopCharts) -> Chart {
        let bbox = loops.iter().fold(Aabb::EMPTY, |b, l| b.union(l.bbox));
        let gap = loops.iter().map(|l| l.gap).fold(0.0, f64::max);
        let fins = loops.iter().map(|l| l.fins.len() as u32).sum();
        let index = FinIndex { fins, ..FinIndex::default() };
        Chart { surface, sense, loops, top: OnceLock::new(), bbox, gap, index }
    }

    /// The fin tree, for faces where it helps. Columns are straight lines on
    /// planes, cylinders and cones, so a column query is a ray through the tree.
    fn fin_tree(&self) -> Option<&(Bvh, Vec<FinRef>)> {
        let ix = &self.index;
        if ix.fins < 24 || self.closed_columns() {
            return None;
        }
        if let Some(t) = ix.tree.get() {
            return Some(t);
        }
        if ix.asked.fetch_add(1, Ordering::Relaxed) < 16 {
            return None;
        }
        Some(self.make_tree())
    }

    fn make_tree(&self) -> &(Bvh, Vec<FinRef>) {
        self.index.tree.get_or_init(|| {
            let n = self.index.fins as usize;
            let (mut refs, mut items) = (Vec::with_capacity(n), Vec::with_capacity(n));
            for (lp, l) in self.loops.iter().enumerate() {
                let mut from = 0;
                for (fin, g) in l.fins.iter().enumerate() {
                    let n = l.segs[from..].iter().take_while(|s| s.fin == fin as u32).count();
                    items.push((g.0.bbox, refs.len() as u32));
                    refs.push(FinRef {
                        lp: lp as u32,
                        fin: fin as u32,
                        from: from as u32,
                        to: (from + n) as u32,
                    });
                    from += n;
                }
            }
            Box::new((Bvh::new(items), refs))
        })
    }

    /// Calls `f` with the loop, the fin and the box of every fin whose box
    /// overlaps `b`. `asks` is how often this will be asked in all, which
    /// decides whether a tree is worth its cost.
    pub(crate) fn fins_near(&self, b: &Aabb, asks: usize, mut f: impl FnMut(u32, u32, &Aabb)) {
        let n = self.index.fins;
        if self.index.tree.get().is_some() || (n >= 24 && asks >= 8) {
            let (tree, refs) = self.make_tree();
            tree.visit(
                |x| x.overlaps(b),
                |i| {
                    let r = &refs[i as usize];
                    f(r.lp, r.fin, &self.loops[r.lp as usize].fins[r.fin as usize].0.bbox);
                },
            );
            return;
        }
        for (lp, l) in self.loops.iter().enumerate() {
            if !l.bbox.overlaps(b) {
                continue;
            }
            for (fin, g) in l.fins.iter().enumerate() {
                if g.0.bbox.overlaps(b) {
                    f(lp as u32, fin as u32, &g.0.bbox);
                }
            }
        }
    }

    pub fn surface(&self) -> &Surface {
        &self.surface
    }

    fn coords(&self, swap: bool) -> Coords<'_> {
        Coords { s: &self.surface, swap }
    }

    /// `up` boundary has the face above it, seen along the natural normal.
    fn inside_above(&self, up: bool, swap: bool) -> bool {
        (up == self.sense) != swap
    }

    fn column(&self, a0: f64, swap: bool) -> SmallVec<[Hit; 16]> {
        let mut out = SmallVec::new();
        for (i, l) in self.loops.iter().enumerate() {
            l.column(self.coords(swap), a0, i as u32, &mut out);
        }
        out
    }

    /// The hits of a column from low to high. Where two loops run along one
    /// edge, the one with the face below it comes first.
    fn sorted_column(&self, a0: f64, swap: bool) -> SmallVec<[Hit; 16]> {
        let mut hits = self.column(a0, swap);
        self.sort_hits(&mut hits, swap);
        hits
    }

    /// Columns are circles on a sphere and a torus, and straight lines on the
    /// other surfaces.
    fn closed_columns(&self) -> bool {
        matches!(self.surface, Surface::Sphere { .. } | Surface::Torus { .. } | Surface::Nurbs(_))
    }

    /// The highest place of every column, where they end in one point that the
    /// face may go around.
    fn top(&self) -> Option<f64> {
        match &self.surface {
            Surface::Sphere { .. } => Some(0.5 * PI),
            Surface::Nurbs(s) if s.surface().closed_u() => s.ends().1,
            _ => None,
        }
    }

    /// The same for the lowest place.
    fn bottom(&self) -> Option<f64> {
        match &self.surface {
            Surface::Sphere { .. } => Some(-0.5 * PI),
            Surface::Cone { r, sin, .. } => Some(-r / sin),
            Surface::Nurbs(s) if s.surface().closed_u() => s.ends().0,
            _ => None,
        }
    }

    /// The hits of a column from low to high, up to those of loop `lp`. Hits
    /// farther below the loop than the closest one may be missing.
    fn column_below(&self, a: f64, lp: u32) -> SmallVec<[Hit; 16]> {
        let Some(t) = self.index.tree.get().filter(|_| !self.closed_columns()) else {
            return self.sorted_column(a, false);
        };
        let (tree, refs) = &**t;
        let c = self.coords(false);
        let mut hits = SmallVec::new();
        self.loops[lp as usize].column(c, a, lp, &mut hits);
        let Some(b) = hits.iter().map(|h| h.b).min_by(f64::total_cmp) else { return hits };
        let p = self.surface.eval(vec2(a, b));
        let pad = 1e-6 + 1e-9 * p.norm() + self.gap;
        let down = Ray::new(p, c.a_dir(p).cross(c.s.normal(p)), pad);
        let limit = Cell::new(f64::INFINITY);
        tree.visit_nearest(
            |x| down.enter(x),
            &limit,
            |i| {
                let r = refs[i as usize];
                if r.lp == lp {
                    return;
                }
                let l = &self.loops[r.lp as usize];
                let old = hits.len();
                l.column_in(c, a, r.lp, &l.segs[r.from as usize..r.to as usize], &mut hits);
                // One at the same height is the other side of the same edge.
                for h in hits[old..].iter().filter(|h| h.b < b) {
                    limit.set(limit.get().min(b - h.b + 2.0 * pad));
                }
            },
        );
        self.sort_hits(&mut hits, false);
        hits
    }

    fn sort_hits(&self, hits: &mut [Hit], swap: bool) {
        if self.surface.free().is_some() {
            // The place on the surface is found by a search, so the loops on
            // both sides of an edge get numbers that differ by rounding.
            for i in 1..hits.len() {
                let h = &hits[i];
                let same = |x: &&Hit| x.edge == h.edge && x.up != h.up && (x.b - h.b).abs() < 1e-9;
                if let Some(b) = hits[..i].iter().find(same).map(|x| x.b) {
                    hits[i].b = b;
                }
            }
        }
        hits.sort_unstable_by(|x, y| {
            let above = |h: &Hit| self.inside_above(h.up, swap);
            x.b.total_cmp(&y.b).then(above(x).cmp(&above(y)))
        });
    }

    pub fn contains(&self, p: Point) -> bool {
        self.side(p) == Some(true)
    }

    /// Whether the face may hold a point. It is only sure to be outside if this
    /// says no.
    pub fn may_contain(&self, p: Point) -> bool {
        self.side(p) != Some(false)
    }

    /// The largest gap of an edge of the face that comes into `region`.
    pub(crate) fn gap_in(&self, region: &Aabb) -> f64 {
        if self.gap == 0.0 {
            return 0.0;
        }
        let fins = self.loops.iter().flat_map(|l| &l.fins);
        fins.filter(|f| f.0.bbox.overlaps(region)).map(|f| f.0.gap).fold(0.0, f64::max)
    }

    /// Locates a point of the surface. Points within `tol` of the boundary
    /// count as on it, and at an edge with a gap those within `tol` of that.
    pub fn locate(&self, p: Point, tol: f64) -> Loc {
        self.locate_wide(p, tol, 1.0)
    }

    /// The same with another width for edges that have a gap: `tol` and `wide`
    /// times the gap.
    pub(crate) fn locate_wide(&self, p: Point, tol: f64, wide: f64) -> Loc {
        if let Some((tree, refs)) = self.fin_tree() {
            // The same choice as below: first loop, then nearest fin.
            let mut best: Option<(u32, f64, u32, f64)> = None;
            tree.visit(
                |b| b.grow(tol + wide * self.gap).contains(p),
                |i| {
                    let r = refs[i as usize];
                    let g = &self.loops[r.lp as usize].fins[r.fin as usize].0;
                    let (t, d) = g.nearest(p);
                    let new = (r.lp, d, r.fin, t);
                    if d <= tol + wide * g.gap && best.is_none_or(|b| new < b) {
                        best = Some(new);
                    }
                },
            );
            if let Some((lp, _, fin, t)) = best {
                return Loc::On { lp, fin, t };
            }
            return if self.may_contain(p) { Loc::In } else { Loc::Out };
        }
        for (i, l) in self.loops.iter().enumerate() {
            if let Some((fin, t)) = l.touching(p, tol, wide) {
                return Loc::On { lp: i as u32, fin, t };
            }
        }
        // One contact too many ends in an error, and one too few in a wrong solid.
        if self.may_contain(p) { Loc::In } else { Loc::Out }
    }

    /// Whether the face holds a point. `None` if that cannot be told, which only
    /// happens on a ring.
    fn side(&self, p: Point) -> Option<bool> {
        if self.loops.is_empty() {
            return Some(true);
        }
        let c = self.coords(false);
        // The box is made of the edges, which may lie off the surface, and so may
        // the point. Only what is far away is settled here.
        let room = 1e-4 + 1e-2 * self.bbox.diagonal() + self.gap;
        if c.s.is_plane() && !self.bbox.grow(room).contains(p) {
            return Some(false);
        }
        let (a, b) = c.at(p);
        if c.b_periodic() {
            return self.side_on_ring(a, b);
        }
        if let Some(t) = self.index.tree.get().filter(|_| !self.closed_columns()) {
            let (tree, refs) = &**t;
            // The ray runs in the surface, however far the point is off it.
            let p = c.s.eval(vec2(a, b));
            let pad = 1e-6 + 1e-9 * p.norm() + self.gap;
            let up = Ray::new(p, c.s.normal(p).cross(c.a_dir(p)), pad);
            let mut hits: SmallVec<[Hit; 16]> = SmallVec::new();
            let limit = Cell::new(f64::INFINITY);
            tree.visit_nearest(
                |x| up.enter(x),
                &limit,
                |i| {
                    let r = refs[i as usize];
                    let l = &self.loops[r.lp as usize];
                    let old = hits.len();
                    l.column_in(c, a, r.lp, &l.segs[r.from as usize..r.to as usize], &mut hits);
                    // Boundaries farther up than the closest one do not matter.
                    for h in hits[old..].iter().filter(|h| h.b >= b) {
                        limit.set(limit.get().min(h.b - b + 2.0 * pad));
                    }
                },
            );
            // What lies behind the closest boundary was not looked up. The
            // closest one decides when it stands alone.
            let above = || hits.iter().filter(|h| h.b >= b);
            let Some(first) = above().min_by(|x, y| x.b.total_cmp(&y.b)) else {
                return Some(false);
            };
            if above().filter(|h| h.b - first.b <= pad).count() == 1 {
                return Some(!self.inside_above(first.up, false));
            }
        }
        // Every boundary above the point leads into the face or out of it. The
        // difference tells the side, in whatever order they come: a column that
        // grazes a boundary meets it twice at almost one height, and rounding
        // can swap the two.
        let way = |h: &Hit| if self.inside_above(h.up, false) { -1 } else { 1 };
        let ways: i32 = self.column(a, false).iter().filter(|h| h.b >= b).map(way).sum();
        Some(ways > 0 || (ways == 0 && self.top().is_some() && self.top_inside()))
    }

    /// How many more boundaries above a point lead out of the face than into it.
    /// This also says something about a part of an outline, such as some holes
    /// without the loop around them: where a loop moves, the number falls by one at
    /// the points that go from the inside to the outside. `None` on a surface where
    /// columns are closed, since no place there is above all boundaries.
    pub(crate) fn ways_out(&self, p: Point) -> Option<i32> {
        if self.closed_columns() {
            return None;
        }
        let c = self.coords(false);
        let (a, b) = c.at(p);
        let mut hits = SmallVec::new();
        for (i, l) in self.loops.iter().enumerate() {
            // Around a place outside of its box a flat loop adds up to nothing.
            if !c.s.is_plane() || l.bbox.grow(crate::TOL + l.gap).contains(p) {
                l.column(c, a, i as u32, &mut hits);
            }
        }
        let way = |h: &Hit| if self.inside_above(h.up, false) { -1 } else { 1 };
        Some(hits.iter().filter(|h| h.b >= b).map(way).sum())
    }

    /// Whether the face holds a point, on a surface that closes both ways.
    fn side_on_ring(&self, a: f64, b: f64) -> Option<bool> {
        if let Some(ans) = self.first_above(&self.column(a, false), b, false) {
            return Some(ans);
        }
        if self.top().is_some() {
            return Some(self.top_inside());
        }
        if let Some(ans) = self.first_above(&self.column(b, true), a, true) {
            return Some(ans);
        }
        self.side_by_gap(a, b)
    }

    /// Whether the face lies below the first boundary above `b` in a closed
    /// column.
    fn first_above(&self, hits: &[Hit], b: f64, swap: bool) -> Option<bool> {
        let mut hits: SmallVec<[(f64, bool); 16]> =
            hits.iter().map(|h| (around(h.b - b), h.up)).collect();
        // Where the column grazes a boundary it meets it twice at almost one
        // height. Rounding moves these places by its square root, so they come
        // in either order. Any such pair leaves the side as it was.
        while let Some(i) = (0..hits.len()).min_by(|&i, &j| hits[i].0.total_cmp(&hits[j].0)) {
            let first = hits.swap_remove(i);
            match hits.iter().position(|h| h.1 != first.1 && h.0 - first.0 <= 1e-6) {
                Some(j) => hits.swap_remove(j),
                None => return Some(!self.inside_above(first.1, swap)),
            };
        }
        None
    }

    fn top_inside(&self) -> bool {
        *self.top.get_or_init(|| {
            // A boundary through the pole is met by every column on the inside.
            let top = self.top().filter(|_| self.surface.free().is_some());
            if self.loops.iter().flat_map(|l| &l.segs).any(|s| s.fin == TURN && Some(s.b0) == top) {
                return false;
            }
            for s in self.loops.iter().flat_map(|l| &l.segs) {
                if s.da.abs() < 1e-7 {
                    continue;
                }
                let hits = self.column(s.a0 + 0.4871 * s.da, false);
                if let Some(h) = hits.iter().max_by(|x, y| x.b.total_cmp(&y.b)) {
                    return self.inside_above(h.up, false);
                }
            }
            false
        })
    }

    /// The side of a point on a ring whose column and row meet no boundary, or
    /// only graze one. The side is the same all along both of them, so any other
    /// column will do that no boundary grazes, and the same for rows. That is
    /// surest where the boundaries are farthest from the row and from each other.
    fn side_by_gap(&self, a: f64, b: f64) -> Option<bool> {
        // How far they are from each other goes by the size of the face, which can
        // be tiny on a large ring. Below the second number it may be rounding.
        const CLEAR: f64 = 1e-3;
        const LEAST: f64 = 1e-10;
        let mut best = (LEAST, None);
        for swap in [false, true] {
            let y = if swap { a } else { b };
            for s in self.loops.iter().flat_map(|l| l.segs(swap)) {
                let hits = self.column(s.a0 + 0.4871 * s.da, swap);
                let up = |h: &Hit| around(h.b - y);
                let Some(first) = hits.iter().min_by(|g, h| up(g).total_cmp(&up(h))) else {
                    continue;
                };
                let others = |i: usize| hits[..i].iter().map(|g| g.b).chain([y]);
                let gaps = (0..hits.len())
                    .flat_map(|i| others(i).map(move |x| (i, x)))
                    .map(|(i, x)| angle_diff(hits[i].b, x).abs());
                let gap = gaps.fold(s.da.abs(), f64::min);
                if gap > best.0 {
                    best = (gap, Some(!self.inside_above(first.up, swap)));
                }
                if gap > CLEAR {
                    return best.1;
                }
            }
        }
        best.1
    }

    /// Where the boundary turns at a pole at the height `b`: start and way.
    pub(crate) fn turns_at(&self, b: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        let all = self.loops.iter().flat_map(|l| &l.segs);
        all.filter(move |s| s.fin == TURN && s.b0 == b).map(|s| (s.a0, s.da))
    }

    /// Ranges of the parameters that hold the face, for a free-form surface.
    /// They may be a little too wide.
    pub(crate) fn ranges(&self, s: &Free) -> ((f64, f64), (f64, f64)) {
        let (whole_u, whole_v) = s.surface().domain();
        let (mut u, mut v) =
            ((f64::INFINITY, f64::NEG_INFINITY), (f64::INFINITY, f64::NEG_INFINITY));
        let add = |r: &mut (f64, f64), x: f64| *r = (r.0.min(x), r.1.max(x));
        let c = self.coords(false);
        for l in &self.loops {
            for g in &l.segs {
                add(&mut u, g.a0);
                add(&mut u, g.a1);
                add(&mut v, g.b0);
                add(&mut v, g.b1);
                if g.fin != TURN && g.b0 != g.b1 {
                    // How far the boundary bulges beyond its ends.
                    let k = 0.5 * (g.t0 + g.t1);
                    let mid = 0.5 * (g.b0 + g.b1);
                    let b = c.on_curve(&l.fins[g.fin as usize].0.curve, k, Some((g.a0, mid))).1;
                    let bulge = 2.0 * (b - mid);
                    add(&mut v, mid + bulge);
                }
            }
        }
        // A face that goes round a pole reaches it, and where a direction is
        // closed the ends say little.
        if s.surface().closed_u() || self.loops.is_empty() {
            u = whole_u;
            if self.top().is_some() && self.top_inside() {
                v.1 = whole_v.1;
            }
            if let Some(low) = self.bottom() {
                let hits = self.sorted_column(0.5 * (whole_u.0 + whole_u.1), false);
                if hits.first().map_or(v.1 == whole_v.1, |h| !self.inside_above(h.up, false)) {
                    v.0 = low;
                }
            }
        }
        if s.surface().closed_v() || self.loops.is_empty() {
            v = whole_v;
        }
        (u, v)
    }

    /// A point well inside the face, for classifying it as a whole.
    pub fn interior_point(&self) -> Option<Point> {
        let eval = |a: f64, b: f64| self.surface.eval(vec2(a, b));
        if self.loops.is_empty() {
            let uv = match &self.surface {
                Surface::Nurbs(s) => {
                    let ((a, b), (c, d)) = s.surface().domain();
                    vec2(a + 0.3711 * (b - a), c + 0.4513 * (d - c))
                }
                _ => vec2(0.3711, 0.2513),
            };
            return Some(self.surface.eval(uv));
        }
        let mut best: Option<(f64, Point)> = None;
        let try_column = |a: f64, swap: bool, best: &mut Option<(f64, Point)>| {
            let hits = self.sorted_column(a, swap);
            let n = hits.len();
            for i in 0..n {
                if !self.inside_above(hits[i].up, swap) {
                    continue;
                }
                let hi = if i + 1 < n {
                    hits[i + 1].b
                } else if self.coords(swap).b_periodic() {
                    hits[0].b + TAU
                } else if let Some(top) = self.top().filter(|_| !swap) {
                    top
                } else {
                    continue;
                };
                let m = hits[i].b + 0.4871 * (hi - hits[i].b);
                let p = if swap { eval(m, a) } else { eval(a, m) };
                let w = hi - hits[i].b;
                if best.is_none_or(|b| w > b.0) {
                    *best = Some((w, p));
                }
            }
            // The cap under the lowest boundary of a sphere or cone.
            if let Some(h) = hits.first()
                && !swap
                && !self.inside_above(h.up, false)
            {
                let Some(lo) = self.bottom() else { return };
                let w = h.b - lo;
                if best.is_none_or(|b| w > b.0) {
                    *best = Some((w, eval(a, lo + 0.4871 * w)));
                }
            }
        };
        // Every column meets all loops, so a few loops are enough for a face
        // with many.
        for (i, l) in self.loops.iter().enumerate() {
            if i >= 8 && best.is_some() {
                break;
            }
            let mut try_column = |a, swap| try_column(a, swap, &mut best);
            let step = (l.segs.len() / 6).max(1);
            for s in l.segs.iter().step_by(step) {
                try_column(s.a0 + 0.4871 * s.da, false);
            }
            for s in l.swapped.iter().step_by(step) {
                try_column(s.a0 + 0.4871 * s.da, true);
            }
        }
        best.map(|b| b.1)
    }

    /// Whether the loops can bound the face as they are. Along a column the face lies above
    /// and below its boundaries in turn, it does not go on where the surface has no end,
    /// and all columns agree about a pole. A normal that contradicts the loops fails this,
    /// and so does a loop that runs against the others. When all of them are turned on a
    /// closed surface, the face is what they left out before. Loops on a torus that share
    /// no column are not compared.
    pub fn bounded(&self) -> bool {
        if self.loops.is_empty() {
            return self.surface.is_closed();
        }
        // A tube that is wider than its ring meets itself on the axis, and its other half
        // is no part of the surface. A boundary through such a point has no one angle there.
        if let Surface::Torus { f, major, minor } = &self.surface
            && major <= minor
        {
            let up = f.z * (minor * minor - major * major).sqrt();
            let meets = |p| self.loops.iter().any(|l| l.touching(p, TOL, 1.0).is_some());
            if major < minor && self.side_on_ring(0.4871, PI) == Some(true)
                || meets(f.o + up)
                || meets(f.o - up)
            {
                return false;
            }
        }
        let n = self.loops.len();
        if n >= 8 && self.index.fins >= 24 && !self.closed_columns() {
            self.make_tree();
        }
        // What a column through a loop says about the low and the high pole. `None` when
        // the column contradicts itself.
        type Ends = [Option<bool>; 2];
        let column = |i: usize, swap: bool, a: f64| -> Option<Ends> {
            // On a closed column there is no first boundary and no last one.
            let around = self.coords(swap).b_periodic();
            let full = i == 0 || around || n < 16 || self.closed_columns();
            let hits =
                if full { self.sorted_column(a, swap) } else { self.column_below(a, i as u32) };
            let above = |h: &Hit| self.inside_above(h.up, swap);
            let turns = |w: &[Hit]| above(&w[0]) != above(&w[1]);
            let (Some(first), Some(last)) = (hits.first(), hits.last()) else {
                return Some([None; 2]);
            };
            if !full {
                let k = hits.iter().position(|h| h.lp == i as u32).unwrap_or(0);
                let good = if k > 0 {
                    turns(&hits[k - 1..=k])
                } else {
                    above(first) || self.bottom().is_some()
                };
                return good.then_some([None; 2]);
            }
            let good = hits.windows(2).all(turns);
            if around {
                return (good && above(first) != above(last)).then_some([None; 2]);
            }
            let end = |inside: bool, pole: Option<f64>| match pole.filter(|_| !swap) {
                Some(_) => Some(Some(inside)),
                None => (!inside).then_some(None),
            };
            let ends = [end(!above(first), self.bottom())?, end(above(last), self.top())?];
            good.then_some(ends)
        };
        // A boundary through a pole leaves it to one side in some columns only.
        let mut poles =
            self.loops.iter().all(|l| l.segs.iter().all(|s| s.fin != TURN)).then_some([None; 2]);
        // Loops of nothing but columns have no width, so there is no face between them. A
        // loop around a patch that closes in its poles is one of those if it runs the wrong
        // way, because it does not go along the poles then.
        let mut wide = self.surface.is_closed();
        for (i, l) in self.loops.iter().enumerate() {
            for (swap, segs) in [(false, &l.segs[..]), (true, &l.swapped[..])] {
                let widest = segs.iter().max_by(|x, y| x.da.abs().total_cmp(&y.da.abs()));
                // A loop that follows a column says nothing there.
                let Some(s) = widest.filter(|s| s.da.abs() > 1e-9) else { continue };
                wide = true;
                // A column that grazes a boundary may meet it in the wrong order, so three
                // of them have to agree that something is wrong.
                let mut tries = [0.4871, 0.3113, 0.7239].into_iter();
                let Some(ends) = tries.find_map(|k| column(i, swap, s.a0 + k * s.da)) else {
                    return false;
                };
                for (known, new) in poles.iter_mut().flatten().zip(ends) {
                    if new.is_some() && *known.get_or_insert(new) != new {
                        return false;
                    }
                }
            }
        }
        wide
    }

    /// Groups loops that bound the same connected region. Returns a group
    /// number for each loop, or `None` when the loops cannot bound regions of
    /// finite size.
    pub fn regions(&self) -> Option<Groups> {
        let (groups, rest) = self.groups();
        let closed = self.bottom().is_some() || self.coords(false).b_periodic();
        (closed || !groups.contains(&rest)).then_some(groups)
    }

    /// Group number of each loop, and the number of the group that reaches the
    /// low end of the surface without meeting a loop.
    pub fn groups(&self) -> (Groups, u32) {
        let n = self.loops.len();
        let mut up: SmallVec<[u32; 8]> = (0..=n as u32).collect();
        fn find(up: &mut [u32], mut i: u32) -> u32 {
            while up[i as usize] != i {
                up[i as usize] = up[up[i as usize] as usize];
                i = up[i as usize];
            }
            i
        }
        let mut union = |x: u32, y: u32| {
            let (x, y) = (find(&mut up, x), find(&mut up, y));
            up[x.max(y) as usize] = x.min(y);
            x != y
        };
        if self.coords(false).b_periodic() {
            self.torus_links(&mut |x, y| {
                union(x, y);
            });
        } else {
            if n >= 8 && self.index.fins >= 24 && !self.closed_columns() {
                self.make_tree();
            }
            for i in 0..n {
                let Some(a) = self.across(i) else { continue };
                let mut at = i as u32;
                // Two loops can each be below the other, in different columns. Such links
                // run in a circle and none leads out of it. All loops of the circle have
                // the face below them, so going on down one column always ends at a loop
                // outside.
                while let Under::Face(below) = self.under_in(a, at) {
                    let new = union(at, below.unwrap_or(n as u32));
                    let Some(below) = below.filter(|_| !new) else { break };
                    at = below;
                }
            }
        }
        let groups = (0..n as u32).map(|i| find(&mut up, i)).collect();
        (groups, find(&mut up, n as u32))
    }

    /// A column that crosses a loop. Any will do, and the middle of the widest segment is
    /// the furthest from doubtful cases.
    fn across(&self, i: usize) -> Option<f64> {
        self.loops[i].widest(|_| true).map(|s| s.a0 + 0.4871 * s.da)
    }

    /// What is right below a loop, on a surface that does not close in `b`.
    pub(crate) fn under(&self, i: usize) -> Option<Under> {
        self.across(i).map(|a| self.under_in(a, i as u32))
    }

    /// What is right below a loop in one column.
    fn under_in(&self, a: f64, i: u32) -> Under {
        let hits = self.column_below(a, i);
        Under::Face(match hits.iter().position(|h| h.lp == i) {
            Some(k) if self.inside_above(hits[k].up, false) => return Under::Nothing,
            Some(k) => hits[..k].last().map(|h| h.lp),
            // The sides of a slit that runs along a column.
            None => {
                let segs = &self.loops[i as usize].segs;
                let low = segs.iter().map(|s| s.b0).fold(f64::INFINITY, f64::min);
                let hits = self.sorted_column(a, false);
                hits.iter().rfind(|h| h.b < low).map(|h| h.lp)
            }
        })
    }

    /// Links the loops of a torus face that bound one region.
    ///
    /// Between two neighbouring turning points in `u` of all the loops, every
    /// column meets the same boundaries in the same order, so one column from
    /// each such gap shows all links. A gap that meets no boundary links the
    /// loops that turn back at its two ends.
    fn torus_links(&self, link: &mut impl FnMut(u32, u32)) {
        const NARROW: f64 = 1e-9;
        if self.loops.len() < 2 {
            return;
        }
        let mut turns: Vec<Turn> = Vec::new();
        let climb = |s: &Seg| {
            let db = angle_diff(s.b1, s.b0);
            db / (db.abs() + s.da.abs()).max(1e-300)
        };
        // How far `r` is above `s` in a column that meets both, close to where `s` ends
        // and `r` turns back. The slopes of whole pieces do not tell when the pieces are
        // curved and one is longer than the other.
        let above = |l: &LoopChart, s: &Seg, r: &Seg| {
            let way = 0.4871 * s.da.abs().min(r.da.abs());
            let height = |x: &Seg| {
                let mut hits = SmallVec::new();
                let a = s.a1 - way.copysign(s.da);
                l.column_in(self.coords(false), a, 0, std::slice::from_ref(x), &mut hits);
                hits.first().map(|h: &Hit| h.b)
            };
            Some(angle_diff(height(r)?, height(s)?)).filter(|d| *d != 0.0)
        };
        for (lp, l) in self.loops.iter().enumerate() {
            let (lp, n) = (lp as u32, l.segs.len());
            let runs = |i: usize| l.segs[i % n].da.abs() > NARROW;
            let Some(from) = (0..n).find(|&i| runs(i)) else {
                // A tube circle: the face lies to the left of its direction.
                // Along the sides of a slit it lies on both.
                let up = l.segs.iter().map(climb).sum::<f64>();
                let sides = [true, false].into_iter();
                let sides = sides.filter(|s| up.abs() < 0.5 || ((up > 0.0) != self.sense) == *s);
                let u = around(l.segs[0].a0);
                turns.extend(sides.map(|s| Turn { u, lp, beyond: Some(s), strands: None }));
                continue;
            };
            let mut i = from;
            while i < from + n {
                let mut j = i + 1;
                let mut turn = climb(&l.segs[i % n]);
                while !runs(j) {
                    turn += climb(&l.segs[j % n]);
                    j += 1;
                }
                let (s, r) = (&l.segs[i % n], &l.segs[j % n]);
                if (s.da > 0.0) != (r.da > 0.0) {
                    turn += climb(r);
                    if j == i + 1 {
                        turn = above(l, s, r).unwrap_or(turn);
                    }
                    let right = s.da > 0.0;
                    // Climbing, the face is on the side of smaller `u`.
                    let beyond = ((turn > 0.0) != self.sense) == right;
                    let (beyond, strands) = (beyond.then_some(right), Some((right, [s.b1, r.b0])));
                    turns.push(Turn { u: around(s.a1), lp, beyond, strands });
                }
                i = j;
            }
        }
        let mut show = |a: f64| {
            let hits = self.sorted_column(a, false);
            self.spans(&hits).for_each(|(k, l)| link(hits[k].lp, hits[l].lp));
            hits.is_empty()
        };
        turns.sort_by(|x, y| x.u.total_cmp(&y.u));
        let n = turns.len();
        let gap = |k: usize| {
            let next = turns[(k + 1) % n].u + if k + 1 == n { TAU } else { 0.0 };
            next - turns[k].u
        };
        // Turning points closer than `NARROW` count as one place.
        let Some(first) = (0..n).find(|&k| gap(k) > NARROW) else {
            show(turns.first().map_or(0.3711, |t| t.u + PI));
            return;
        };
        let mut empty: Vec<(bool, usize, usize)> = Vec::new();
        let mut from = first + 1;
        for k in first + 1..=first + n {
            if gap(k % n) > NARROW {
                let none = show(turns[k % n].u + 0.4871 * gap(k % n));
                empty.push((none, from, k));
                from = k + 1;
            }
        }
        for &(_, a, b) in empty.iter().filter(|e| e.2 > e.1) {
            let here: SmallVec<[Turn; 8]> = (a..=b).map(|k| turns[k % n]).collect();
            self.links_at(&here, gap((a + n - 1) % n).min(gap(b % n)), link);
        }
        for (i, &(none, a, b)) in empty.iter().enumerate() {
            if none {
                let (_, c, d) = empty[(i + 1) % empty.len()];
                let left = (a..=b).map(|k| turns[k % n]).filter(|t| t.beyond == Some(true));
                let right = (c..=d).map(|k| turns[k % n]).filter(|t| t.beyond == Some(false));
                let mut ends = left.chain(right).map(|t| t.lp);
                if let Some(x) = ends.next() {
                    ends.for_each(|y| link(x, y));
                }
            }
        }
    }

    /// The stretches of a closed column that lie in the face, each from one hit
    /// to the next.
    fn spans(&self, hits: &[Hit]) -> impl Iterator<Item = (usize, usize)> {
        let m = hits.len();
        let above = |k: usize| self.inside_above(hits[k % m].up, false);
        // Along a column the face lies above and below its boundaries in turn. A
        // column that grazes one does not show that.
        let clear = m.is_multiple_of(2) && (0..m).all(|k| above(k) != above(k + 1));
        let list: SmallVec<[usize; 8]> = (0..m).filter(|&k| clear && above(k)).collect();
        list.into_iter().map(move |k| (k, (k + 1) % m))
    }

    /// Links loops of a torus face where several of them turn at the same `u`,
    /// so that no column meets all of them. The face goes on from the column
    /// just before the place to the one just after it wherever both lie in the
    /// face and no boundary runs along the place itself. `room` is the way to
    /// the next turning point.
    fn links_at(&self, turns: &[Turn], room: f64, link: &mut impl FnMut(u32, u32)) {
        const CLEAR: f64 = 1e-3;
        let u = turns[0].u;
        let d = (0.1 * room).min(1e-7);
        // Start and length of the stretches at the place itself, and their loops,
        // from the column just before it or just after it. Where a boundary turns
        // back, its two strands meet in the turn. A little to the side they can
        // still be far apart, if the turn is flat.
        let beside = |before: bool| {
            let hits = self.sorted_column(if before { u - d } else { u + d }, false);
            let mut at: SmallVec<[Option<f64>; 8]> = smallvec![None; hits.len()];
            for t in turns {
                let Some((_, strands)) = t.strands.filter(|s| s.0 == before) else { continue };
                // The first one goes to the place and the second one comes back.
                for (b, up) in strands.into_iter().zip([before, !before]) {
                    let off = |k: usize| angle_diff(hits[k].b, b).abs();
                    let own = (0..hits.len()).filter(|&k| hits[k].lp == t.lp && hits[k].up == up);
                    let own = own.filter(|&k| at[k].is_none());
                    if let Some(k) = own.min_by(|&j, &k| off(j).total_cmp(&off(k))) {
                        at[k] = Some(b);
                    }
                }
            }
            let span = |(k, l): (usize, usize)| {
                let [from, to] = [k, l].map(|k| at[k].unwrap_or(hits[k].b));
                // Between the strands of one turn there is nothing or all of it.
                let len = match angle_diff(to, from).abs() < 1e-6 {
                    true if around(hits[l].b - hits[k].b) < PI => 0.0,
                    true => TAU,
                    false => around(to - from),
                };
                (from, len, hits[k].lp, hits[l].lp)
            };
            self.spans(&hits).map(span).collect::<SmallVec<[_; 8]>>()
        };
        let (before, after) = (beside(true), beside(false));
        // Start and length of the boundaries along the place.
        let walls: SmallVec<[(f64, f64); 8]> = (self.loops.iter().flat_map(|l| &l.segs))
            .filter(|s| s.da.abs() < 1e-8 && angle_diff(s.a0, u).abs() < 1e-8)
            .map(|s| (angle_diff(s.b1, s.b0), s))
            .map(|(db, s)| (if db < 0.0 { s.b1 } else { s.b0 }, db.abs()))
            .collect();
        let wall = |b: f64| walls.iter().any(|w| around(b - w.0 + 0.1 * CLEAR) < w.1 + 0.2 * CLEAR);
        for x in &before {
            for y in &after {
                // Two arcs overlap from the start of one of them.
                let open = [x.0, y.0].iter().any(|&b| {
                    let len = (x.1 - around(b - x.0)).min(y.1 - around(b - y.0));
                    len > CLEAR && (0..16).any(|k| !wall(b + len * (k as f64 + 0.5) / 16.0))
                });
                if open {
                    link(x.2, y.2);
                }
            }
        }
    }

    /// The loop directly below a point in its column.
    pub fn loop_below(&self, p: Point) -> Option<u32> {
        let (a, b) = self.coords(false).at(p);
        self.sorted_column(a, false).iter().rfind(|h| h.b < b).map(|h| h.lp)
    }
}

/// A place where a loop on a torus turns back in `u`, or runs along a tube
/// circle.
#[derive(Clone, Copy)]
struct Turn {
    u: f64,
    lp: u32,
    /// If the face lies beyond the turn, whether that is towards larger `u`.
    beyond: Option<bool>,
    /// Whether the loop comes from smaller `u` and goes back there, and the
    /// heights at which it arrives and leaves.
    strands: Option<(bool, [f64; 2])>,
}

/// Whether these loops together go round a tube or a ring. Loops that bound a
/// region never do: their turns add up to zero.
pub fn winds<'a>(s: &Surface, loops: impl Iterator<Item = &'a LoopChart>) -> bool {
    if !matches!(s, Surface::Cylinder { .. } | Surface::Torus { .. }) {
        return false;
    }
    let way = |segs: &[Seg]| segs.iter().map(|s| s.da).sum::<f64>();
    let sum = loops.fold([0.0; 2], |t, l| [t[0] + way(&l.segs), t[1] + way(&l.swapped)]);
    sum.iter().any(|t| t.abs() > PI)
}

/// An angle as a way round from zero, in `[0, 2π)`.
fn around(a: f64) -> f64 {
    a - (a / TAU).floor() * TAU
}

/// For a sphere, turns the axis until both poles are clear of all edges.
pub fn work_surface<'a>(s: &Surface, edges: impl Iterator<Item = &'a EdgeGeom> + Clone) -> Surface {
    let Surface::Sphere { f, r } = s else { return s.clone() };
    let dirs = [
        (f.z, f.x),
        (f.x, f.y),
        (f.y, f.z),
        (f.x + f.y * 0.7 + f.z * 0.4, f.x),
        (f.x * 0.5 - f.y + f.z * 0.6, f.y),
        (f.x * -0.3 + f.y * 0.5 + f.z, f.x),
        (f.x + f.y * 0.2 - f.z * 0.9, f.y),
        (f.x * 0.9 - f.y * 0.8 - f.z * 0.35, f.x),
    ];
    let mut best = (f64::NEG_INFINITY, *f);
    for (z, x) in dirs {
        let g = Frame::from_zx(f.o, z, x);
        let clear = edges
            .clone()
            .map(|e| {
                [g.o + g.z * *r, g.o - g.z * *r]
                    .into_iter()
                    .map(|q| if e.bbox.dist2(q) > r * r { *r } else { e.nearest(q).1 })
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(f64::INFINITY, f64::min);
        if clear > 0.2 * r {
            return Surface::Sphere { f: g, r: *r };
        }
        if clear > best.0 {
            best = (clear, g);
        }
    }
    Surface::Sphere { f: best.1, r: *r }
}

impl LoopChart {
    /// Whether this is the layout of a loop along these very edges.
    pub(crate) fn is_of<'a>(&self, edges: impl Iterator<Item = Option<&'a Arc<EdgeGeom>>>) -> bool {
        let mut own = self.fins.iter();
        edges.into_iter().all(|e| own.next().zip(e).is_some_and(|(f, e)| Arc::ptr_eq(&f.0, e)))
    }

    /// The widest segment. A column through its middle is the furthest from the
    /// corners, where rounding decides which loops the column meets.
    fn widest(&self, of: impl Fn(&&Seg) -> bool) -> Option<&Seg> {
        self.segs.iter().filter(of).max_by(|x, y| x.da.abs().total_cmp(&y.da.abs()))
    }

    /// A point of the loop that is good for finding what lies below the loop.
    pub fn clear_point(&self) -> Option<Point> {
        let s = self.widest(|s| s.fin != TURN)?;
        Some(self.fins[s.fin as usize].0.curve.eval(s.t0 + 0.4871 * (s.t1 - s.t0)))
    }

    /// Whether this layout can be reused on a chart of `surface`.
    pub fn fits(&self, surface: &Surface) -> bool {
        self.frame == *surface.frame()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Frame;
    use crate::topo::{Body, Face, FaceId, Fin};
    use std::sync::Arc;

    /// A patch of a torus between two angles around the axis and two around the tube,
    /// with a corner that is out of its place along the tube by `off`.
    fn patch(major: f64, minor: f64, sense: bool, off: f64) -> Body {
        let s = Surface::Torus { f: Frame::WORLD, major, minor };
        let ((a, b), (c, d)) = ((PI, 3.7), (-0.3, 0.3));
        let mut out = Body::new();
        let at = [(a, d - off), (a, d), (a, c), (b, c), (b, d - off)].map(|(u, v)| vec2(u, v));
        let v = at.map(|x| out.add_vertex(s.eval(x)));
        let ring = |v: f64| {
            let (y, x) = crate::math::sin_cos(v);
            Curve::circle(Frame::WORLD.at(Frame::WORLD.z * (minor * y)), major + minor * x)
        };
        let tube = |u: f64| {
            let (y, x) = crate::math::sin_cos(u);
            let out = Frame::WORLD.x * x + Frame::WORLD.y * y;
            let f = Frame::from_zx(out * major, out.cross(Frame::WORLD.z), out);
            Curve::circle(f, minor)
        };
        let mut fins = Vec::new();
        let mut add = |c: Curve, t0: f64, t1: f64, i: usize, j: usize, fwd: bool| {
            let edge = out.add_edge(Arc::new(EdgeGeom::new(c, t0, t1)), [v[i], v[j]]);
            fins.push(Fin { edge, fwd });
        };
        let (p, q) = (s.eval(at[0]), s.eval(at[1]));
        add(Curve::line(p, q), 0.0, p.dist(q), 0, 1, true);
        add(tube(a), c, d, 2, 1, false);
        add(ring(c), a, b, 2, 3, true);
        add(tube(b), c, d - off, 3, 4, true);
        add(ring(d - off), a, b, 0, 4, false);
        if !sense {
            fins.reverse();
            fins.iter_mut().for_each(|f| f.fwd = !f.fwd);
        }
        out.add_face(Face::new(s, sense, vec![fins]));
        out
    }

    #[test]
    fn a_corner_out_of_place_does_not_change_the_side() {
        for (major, minor) in [(5.0, 2.0), (3.0, 5.0), (-3.0, 5.0)] {
            for (sense, off) in [(true, 1e-8), (false, 1e-8), (true, 1e-5), (false, 1e-5)] {
                let b = patch(major, minor, sense, off);
                let chart = b.chart(FaceId(0));
                let at = |u: f64, v: f64| chart.contains(chart.surface().eval(vec2(u, v)));
                assert!(at(3.4, 0.0) && at(3.6, 0.2));
                for v in [-0.8, -0.1, 0.2, 0.7] {
                    assert!(
                        !at(0.4871, v) && !at(3.0, v) && !at(4.0, v),
                        "{major} {sense} {off} {v}"
                    );
                }
                assert!(chart.bounded());
            }
        }
    }

    #[test]
    fn a_face_of_a_tube_that_meets_itself_stays_on_its_half() {
        for (major, minor) in [(3.0, 5.0), (-3.0, 5.0)] {
            let mut b = patch(major, minor, true, 1e-8);
            let f = b.remove_face(FaceId(0)).unwrap();
            // With the other normal the face would be all the rest of the surface.
            let loops: Vec<Vec<Fin>> = f.loops.iter().map(|l| l.to_vec()).collect();
            let id = b.add_face(Face::new(f.surface.clone(), false, loops));
            assert!(!b.chart(id).bounded());
            let whole = b.add_face(Face::new(f.surface.clone(), true, Vec::new()));
            assert!(!b.chart(whole).bounded());
        }
    }
}
