//! Makes sure that the changed faces of a body bound a solid.
//!
//! The solver places every edge and corner from the surfaces next to it, so
//! the result is closed whatever happens. It bounds a solid when, on top of
//! that, the loops of every face bound one region, faces meet along the edges
//! they share and nowhere else, and no separate shell changed sides. Only the
//! changed faces are looked at, against everything near them.

use super::solve::crossing;
use crate::TOL;
use crate::boolean::point_in_body;
use crate::bvh::Bvh;
use crate::geom::{Curve, Surface};
use crate::intersect::{SurfacePair, curve_surface};
use crate::mass::face_mass;
use crate::math::poly::Zeros;
use crate::math::{Aabb, Frame, Point, Vec3, angle_diff, atan2, sin_cos};
use crate::topo::{
    Body, Chart, EdgeGeom, EdgeId, Face, FaceId, Fin, Loc, Loop, LoopChart, work_surface,
};
use smallvec::{SmallVec, smallvec};
use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, VecDeque};
use std::f64::consts::TAU;
use std::ops::Range;
use std::sync::Arc;

/// Edges of a face that changed or are gone, by handle, with the box of where
/// each was and is.
pub(super) type Moved = SmallVec<[(EdgeId, Aabb); 4]>;

/// A face that an edit changed.
#[derive(Clone, Debug)]
pub(super) struct Touched {
    pub id: FaceId,
    /// Its loops were checked before.
    pub sound: bool,
    /// The surface itself is new. Otherwise only the boundary moved.
    pub whole: bool,
    /// Edges came or went, or faces were merged. Otherwise the old edges are all
    /// there and some have moved.
    pub remade: bool,
    /// Box of everything that is new or gone.
    pub region: Aabb,
    /// The loops that are new, by index in the face.
    pub loops: Range<u32>,
    pub moved: Moved,
}

impl Touched {
    /// Whether anything about the face can be different within a box.
    fn is_near(&self, b: &Aabb) -> bool {
        // Edges in one plane can have boxes without any thickness.
        let b = &b.grow(TOL);
        self.whole
            || self.region.overlaps(b)
                && (self.remade
                    || self.moved.len() > 8
                    || self.moved.iter().any(|m| m.1.overlaps(b)))
    }

    /// Box of everything between the old place of the face and the new one.
    fn swept(&self, old: Option<&Body>, b: &Body) -> Aabb {
        let mut out = self.region;
        if self.whole {
            out = out.union(b.face_bbox(self.id));
            if let Some(old) = old.filter(|old| old.get_face(self.id).is_some()) {
                out = out.union(old.face_bbox(self.id));
            }
        }
        out
    }

    fn has_moved(&self, e: EdgeId) -> bool {
        self.whole || self.moved.binary_search_by_key(&e, |m| m.0).is_ok()
    }

    fn is_new(&self, l: usize) -> bool {
        self.loops.contains(&(l as u32))
    }
}

/// What is wrong with a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fault {
    /// The loops of this face do not bound one region.
    Layout(FaceId),
    /// Two faces run into each other.
    Clash(FaceId, FaceId),
    /// The shell with this face went from inside to outside, or back.
    Shell(FaceId),
    /// The body has shrunk to nothing.
    Nothing,
}

/// With more loops than this a face gets a tree over them.
const MANY: usize = 16;

/// How far from the edges of a face a point has to be to count as inside.
const CLEAR: f64 = 6.0 * TOL;

struct Look<'a> {
    id: FaceId,
    face: &'a Face,
    bbox: Aabb,
    touched: Option<&'a Touched>,
    /// For a face with many loops that is asked about more than once or twice.
    tree: OnceCell<Bvh>,
    asked: Cell<u32>,
}

impl<'a> Look<'a> {
    fn new(b: &'a Body, id: FaceId, touched: Option<&'a Touched>) -> Look<'a> {
        let (tree, asked) = (OnceCell::new(), Cell::new(0));
        Look { id, face: b.face(id), bbox: b.face_bbox(id), touched, tree, asked }
    }

    /// Whether a point of the surface is inside the face, clear of its edges.
    fn holds(&self, b: &Body, p: Point) -> bool {
        self.side(b, p) == Some(true)
    }

    /// Whether a point of the surface is inside the face or outside, and `None`
    /// when it is too close to an edge to tell.
    fn side(&self, b: &Body, p: Point) -> Option<bool> {
        if !self.bbox.grow(TOL).contains(p) {
            return Some(false);
        }
        // Many of the points asked about lie on the extension of an edge, where
        // a chart can count that edge wrongly. A point right beside it has the
        // same answer and lines up with nothing.
        let n = self.face.surface.normal(p);
        let p = p + n.cross(Vec3::new(0.3713, -0.5417, 0.7541)) * (2.0 * TOL);
        if self.face.surface.is_plane()
            && let Ok(side) = self.side_flat(b, n, p)
        {
            return side;
        }
        match b.chart(self.id).locate(p, CLEAR) {
            Loc::In => Some(true),
            Loc::Out => Some(false),
            Loc::On { .. } => None,
        }
    }

    /// The same for a flat face with edges that are easy to follow, an error for
    /// others.
    fn side_flat(&self, b: &Body, n: Vec3, p: Point) -> Result<Option<bool>, ()> {
        let mut sum = 0.0;
        let mut on = false;
        let mut hard = false;
        let spot = Aabb::from_points([p]).grow(CLEAR);
        self.loops_near(b, &spot, |l| {
            if on || hard {
                return;
            }
            let hit = |g: &EdgeGeom| g.bbox.overlaps(&spot) && g.nearest(p).1 <= CLEAR;
            on = l.iter().any(|x| hit(&b.edge(x.edge).geom));
            match around(b, l, n, p) {
                Some(w) => sum += w,
                None => hard = !on,
            }
        });
        if hard {
            return Err(());
        }
        let sum = if self.face.sense { sum } else { -sum };
        Ok((!on).then_some(sum > 3.0))
    }

    /// Loops whose box meets `region`, and perhaps some more.
    fn loops_near(&self, b: &Body, region: &Aabb, mut f: impl FnMut(&'a Loop)) {
        let loops = &self.face.loops;
        if loops.len() <= MANY {
            loops.iter().for_each(f);
            return;
        }
        self.asked.set(self.asked.get() + 1);
        if self.asked.get() > 4 {
            let tree = self.tree.get_or_init(|| {
                Bvh::new(loops.iter().zip(0..).map(|(l, i)| (loop_box(b, l), i)).collect())
            });
            tree.visit(|x| x.overlaps(region), |i| f(&loops[i as usize]));
            return;
        }
        for l in loops {
            if l.layout().is_none_or(|c| c.bbox.overlaps(region)) {
                f(l);
            }
        }
    }

    /// Edges whose box meets `region`.
    fn near(&self, b: &'a Body, region: &Aabb, mut f: impl FnMut(Fin, &'a EdgeGeom)) {
        self.loops_near(b, region, |l| {
            for fin in l.iter() {
                let g = &*b.edge(fin.edge).geom;
                if g.bbox.overlaps(region) {
                    f(*fin, g);
                }
            }
        });
    }
}

fn loop_box(b: &Body, l: &Loop) -> Aabb {
    match l.layout() {
        Some(c) => c.bbox,
        None => l.iter().fold(Aabb::EMPTY, |bb, x| bb.union(b.edge(x.edge).geom.bbox)),
    }
}

/// Checks the touched faces of `b`. `old` is the body before the edit. Pairs
/// for which `known` is true are fine for another reason.
///
/// Only the end of the edit is looked at. When all faces move to their inner
/// side, that says enough about the way as well: a point that a face passes goes
/// from inside to outside, so how often the surface winds around it can only
/// fall. A surface that crossed itself on the way would leave points it winds
/// around less than no times, and it could not bound a solid at the end. The
/// same holds when all faces move outwards. An edit that moves some faces out
/// and some in can pass through states that are no solids. There the result is
/// right for the faces where they are now, whatever they went through.
pub(super) fn verify(
    old: Option<&Body>,
    b: &Body,
    touched: &[Touched],
    known: impl Fn(FaceId, FaceId) -> bool,
) -> Result<(), Fault> {
    let mut order: Vec<&Touched> = touched.iter().collect();
    order.sort_unstable_by_key(|t| t.id);
    let find = |f: FaceId| order.binary_search_by_key(&f, |t| t.id).ok().map(|i| order[i]);
    for t in &order {
        if !t.sound && !loops_fit(b, t) {
            return Err(Fault::Layout(t.id));
        }
    }
    let mut pairs: Vec<(FaceId, FaceId)> = Vec::with_capacity(order.len() * 4);
    let mut close: Vec<FaceId> = Vec::new();
    for t in &order {
        let mut near = |region: Aabb| {
            b.index.overlapping(b, &region.grow(TOL), |g| {
                if g != t.id {
                    pairs.push((t.id.min(g), t.id.max(g)));
                    close.push(g);
                }
            })
        };
        if t.whole {
            // A shell that the face went past does not touch it now.
            let now = b.face_bbox(t.id).grow(TOL);
            b.index.overlapping(b, &t.swept(old, b).grow(TOL), |g| {
                if g != t.id {
                    if b.face_bbox(g).overlaps(&now) {
                        pairs.push((t.id.min(g), t.id.max(g)));
                    }
                    close.push(g);
                }
            });
        } else if t.remade || t.moved.len() > 8 {
            near(t.region);
        } else {
            t.moved.iter().for_each(|m| near(m.1));
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    let mut last: Option<Look> = None;
    let mut big: Vec<Look> = Vec::new();
    for (f, g) in pairs {
        if known(f, g) {
            continue;
        }
        // Faces with many loops are worth keeping, with their trees.
        for f in [f, g] {
            if b.face(f).loops.len() > MANY && !big.iter().any(|l| l.id == f) {
                big.push(Look::new(b, f, find(f)));
            }
        }
        let kept = |f: FaceId| big.iter().find(|l| l.id == f);
        if kept(f).is_none() && last.as_ref().is_none_or(|l| l.id != f) {
            last = Some(Look::new(b, f, find(f)));
        }
        let l = kept(f).unwrap_or_else(|| last.as_ref().unwrap());
        let hit = match kept(g) {
            Some(k) => clash(b, l, k),
            None => clash(b, l, &Look::new(b, g, find(g))),
        };
        if hit {
            return Err(Fault::Clash(f, g));
        }
    }
    if let Some(old) = old {
        close.sort_unstable();
        close.dedup();
        shells_stay(old, b, &order, &close)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The loops of one face

fn loops_fit(b: &Body, t: &Touched) -> bool {
    let f = b.face(t.id);
    if f.loops.is_empty() {
        return super::web::Web::closes(&f.surface);
    }
    if crosses_itself(b, f, t) {
        return false;
    }
    if f.surface.is_plane() {
        return flat_fit(b, f, t);
    }
    if let [k, l] = &f.loops[..]
        && let ([x], [y]) = (&k[..], &l[..])
        && let [g, h] = [x, y].map(|x| (&*b.edge(x.edge).geom, x.fwd))
        && let Some(gap) = band(&f.surface, f.sense, g, h)
    {
        return gap > 0.0;
    }
    let chart = b.chart(t.id);
    in_one_region(
        chart,
        f.sense,
        |i| t.is_new(i),
        |i, out| {
            out.extend(f.loops[i].iter().map(|x| (&*b.edge(x.edge).geom, x.fwd)));
        },
    )
}

/// Whether loops bound one region of a surface that does not reach out to
/// infinity. They must not cross each other.
pub(super) fn one_region(s: &Surface, sense: bool, loops: &[Vec<(Arc<EdgeGeom>, bool)>]) -> bool {
    let s = work_surface(s, loops.iter().flatten().map(|x| &*x.0));
    let charts = loops.iter().map(|l| Arc::new(LoopChart::new(&s, sense, l.iter().cloned())));
    let chart = Chart::from_loops(s.clone(), sense, charts.collect());
    in_one_region(
        &chart,
        sense,
        |_| true,
        |i, out| {
            out.extend(loops[i].iter().map(|x| (&*x.0, x.1)));
        },
    )
}

type Fins<'a> = SmallVec<[(&'a EdgeGeom, bool); 8]>;

fn in_one_region<'a>(
    chart: &Chart,
    sense: bool,
    new: impl Fn(usize) -> bool,
    fins: impl Fn(usize, &mut Fins<'a>),
) -> bool {
    let s = chart.surface();
    let n = chart.loops.len();
    let loops: SmallVec<[Fins; 2]> = (0..n)
        .map(|i| {
            let mut l = Fins::new();
            fins(i, &mut l);
            l
        })
        .collect();
    let long = matches!(s, Surface::Cylinder { .. } | Surface::Cone { .. });
    let laid: SmallVec<[(i32, f64); 8]> = if long {
        loops.iter().map(|l| unroll(s, l, 16)).collect()
    } else {
        smallvec![(0, 0.0); n]
    };
    let turns: SmallVec<[i32; 8]> = laid.iter().map(|x| x.0).collect();
    if long {
        // One loop goes around the face, or it lies between rings. All other
        // loops are holes.
        let outer = laid.iter().filter(|x| x.0 == 0 && (x.1 > 0.0) == sense).count();
        if outer + turns.iter().any(|&t| t != 0) as usize != 1 {
            return false;
        }
    }
    // Without a loop at each end a cylinder would never stop, and neither would
    // a cone without one at its wide end.
    let open: i32 = turns.iter().sum::<i32>() * if sense { 1 } else { -1 };
    if open != 0 && (open > 0 || matches!(s, Surface::Cylinder { .. })) {
        return false;
    }
    if !chart.regions().is_some_and(|r| r.iter().all(|&g| g == r[0])) {
        return false;
    }
    if n < 2 || matches!(s, Surface::Torus { .. }) {
        return true;
    }
    // Every loop has to lie on that side of every other loop where the face is.
    let some = |i: usize| loops[i][0].0.mid();
    (0..n).all(|i| {
        let one = &chart.loops[i];
        let own = Chart::from_loops(s.clone(), sense, [one.clone()].into_iter().collect());
        let mut other = None;
        (0..n).filter(|&j| i != j && (new(i) || new(j))).all(|j| {
            let p = some(j);
            if own.contains(p) || matches!(s, Surface::Sphere { .. }) {
                return own.contains(p);
            }
            // A chart does not count the far end of an open surface as part of
            // a face. Ask for the other side of the loop as well, and when the
            // point is on neither, it is out there.
            let (rest, far) = other.get_or_insert_with(|| {
                let (g, low) = own.groups();
                let rest =
                    Chart::from_loops(s.clone(), !sense, [one.clone()].into_iter().collect());
                (rest, (g[0] == low) != (turns[i] != 0))
            });
            !rest.contains(p) && *far
        })
    })
}

/// How often a loop goes round the axis of a cylinder or a cone, and the area
/// it runs around on the unrolled surface, positive when counter-clockwise.
fn unroll(s: &Surface, l: &Fins, n: usize) -> (i32, f64) {
    let tip = s.apex();
    // Angle and height, without an angle at the tip of a cone.
    let at = |g: &EdgeGeom, fwd: bool, k: usize| {
        let k = if fwd { k } else { n - k };
        let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / n as f64);
        let q = s.invert(p);
        ((!tip.is_some_and(|t| t.dist2(p) < 1e-14)).then_some(q.x), q.y)
    };
    let (mut area, mut turn) = (0.0, 0.0);
    let (mut u, mut last) = (0.0, None);
    let mut through_tip = false;
    let mut size = (Aabb::EMPTY, 0.0);
    for (g, fwd) in l {
        let mut v = at(g, *fwd, 0).1;
        for k in 0..=n {
            let (a, h) = at(g, *fwd, k);
            let from = u;
            match (a, last) {
                (Some(a), Some(l)) => {
                    let d = angle_diff(a, l);
                    turn += d;
                    u += d;
                    area += 0.5 * (from + u) * (h - v);
                }
                (Some(a), None) => {
                    // The first point, or the first one after the tip. A ruling
                    // leads there, so the angle was the same before.
                    u = if through_tip { u + angle_diff(a, u) } else { a };
                    area += u * (h - v);
                }
                (None, _) => {
                    through_tip = true;
                    area += u * (h - v);
                }
            }
            last = a;
            v = h;
            size.0.add(Vec3::new(u, h, 0.0));
        }
    }
    size.1 = size.0.size().x * size.0.size().y;
    if area.abs() < 0.02 * size.1 && n < 256 {
        // Too thin to be sure with so few points.
        return unroll(s, l, 512);
    }
    (if through_tip { 0 } else { (turn / TAU).round() as i32 }, area)
}

/// The width of a band between two rings that go straight around its surface,
/// or between two circles on a plane. It is negative when the band is inside
/// out, and `None` when the rings are not of this kind.
pub(super) fn band(
    s: &Surface,
    sense: bool,
    g: (&EdgeGeom, bool),
    h: (&EdgeGeom, bool),
) -> Option<f64> {
    let (Curve::Circle { f: a, r }, Curve::Circle { f: b, r: q }) = (&g.0.curve, &h.0.curve) else {
        return None;
    };
    let fr = s.frame();
    // Whether the face is above the ring, or inside it on a plane.
    let up = |c: &Frame, fwd: bool| ((c.z.dot(fr.z) > 0.0) == fwd) == sense;
    let (x, y) = (up(a, g.1), up(b, h.1));
    match s {
        Surface::Cylinder { .. } | Surface::Cone { .. } => {
            let level = |c: &Frame, r: f64| {
                let d = c.o - fr.o;
                let ok = c.z.cross(fr.z).norm2() < 1e-20
                    && d.reject(fr.z).norm2() < 1e-14
                    && match s {
                        // The other half of the cone is not part of it.
                        Surface::Cone { r: w, sin, cos, .. } => {
                            (w * cos + d.dot(fr.z) * sin - r * cos).abs() < 1e-6
                        }
                        _ => true,
                    };
                ok.then(|| d.dot(fr.z))
            };
            let (u, v) = (level(a, *r)?, level(b, *q)?);
            let gap = if x { v - u } else { u - v };
            Some(if x == y { -gap.abs() } else { gap })
        }
        Surface::Plane(_) => {
            let gap = if x { r - q } else { q - r } - a.o.dist(b.o);
            Some(if x == y { -gap.abs() } else { gap })
        }
        _ => None,
    }
}

/// Whether the edges of a face that moved meet other edges of it away from
/// common corners.
///
/// This goes when the check of whole bodies in `topo` has the same test. It is
/// being added there on another branch, and can be used here once both are merged.
fn crosses_itself(b: &Body, f: &Face, t: &Touched) -> bool {
    let mut list: SmallVec<[(&EdgeGeom, EdgeId, bool); 8]> = SmallVec::new();
    for (i, l) in f.loops.iter().enumerate() {
        let new = t.is_new(i);
        if !new && l.layout().is_some_and(|c| !t.is_near(&c.bbox)) {
            continue;
        }
        for x in l.iter() {
            let g = &*b.edge(x.edge).geom;
            let moved = new && t.remade || t.has_moved(x.edge);
            if moved || t.is_near(&g.bbox) {
                list.push((g, x.edge, moved));
            }
        }
    }
    if list.len() < 2 {
        return false;
    }
    let key = |g: &EdgeGeom| g.bbox.min.x;
    list.sort_unstable_by(|a, b| key(a.0).total_cmp(&key(b.0)).then(a.1.cmp(&b.1)));
    for i in 0..list.len() {
        let (g, e, moved) = list[i];
        let bb = g.bbox.grow(TOL);
        for &(h, k, other) in list[i + 1..].iter().take_while(|x| key(x.0) <= bb.max.x) {
            if (moved || other) && e != k && bb.overlaps(&h.bbox) && edges_cross(b, f, e, k) {
                return true;
            }
        }
    }
    false
}

/// Whether two edges of a face meet away from their common ends.
fn edges_cross(b: &Body, f: &Face, e: EdgeId, k: EdgeId) -> bool {
    let (x, y) = (b.edge(e), b.edge(k));
    let (g, h) = (&*x.geom, &*y.geom);
    let corner = |p: Point| {
        x.v.iter().any(|v| v.is_some() && y.v.contains(v) && b.vertex(*v).p.dist(p) < 20.0 * TOL)
    };
    if let (Curve::Line { o, d }, Curve::Line { o: q, d: w }) = (&g.curve, &h.curve) {
        let n = d.cross(*w);
        let n2 = n.norm2();
        if n2 < 1e-16 {
            // Parallel. They overlap when an end of one lies inside the other.
            let on = |p: Point, g: &EdgeGeom| g.nearest(p).1 < TOL && !corner(p);
            return on(h.start(), g) || on(h.end(), g) || on(g.start(), h) || on(g.end(), h);
        }
        let r = *q - *o;
        let (s, t) = (r.cross(*w).dot(n) / n2, r.cross(*d).dot(n) / n2);
        let p = *o + *d * s;
        return s > g.t0 - TOL
            && s < g.t1 + TOL
            && t > h.t0 - TOL
            && t < h.t1 + TOL
            && p.dist(*q + *w * t) < 10.0 * TOL
            && !corner(p);
    }
    // Where one edge meets the surface on the far side of the other.
    let own = |u: &crate::topo::EdgeUse| std::ptr::eq(b.face(u.face), f);
    for (x, g, h) in [(x, g, h), (y, h, g)] {
        let Some(u) = x.uses.iter().find(|u| !own(u)) else { continue };
        let s = &b.face(u.face).surface;
        let m = g.mid();
        if s.normal(m).cross(f.surface.normal(m)).norm() < 1e-3 {
            continue;
        }
        return match curve_surface(&h.curve, h.t0, h.t1, s, TOL) {
            Zeros::Everywhere => {
                let on = |p: Point, g: &EdgeGeom| g.nearest(p).1 < TOL && !corner(p);
                on(h.start(), g) || on(h.mid(), g) || on(h.end(), g) || on(g.mid(), h)
            }
            Zeros::At(z) => z.iter().any(|z| {
                let p = h.curve.eval(z.t);
                g.nearest(p).1 < 10.0 * TOL && !corner(p)
            }),
        };
    }
    false
}

/// The area that a flat loop runs around, positive when it goes round `n`
/// counter-clockwise.
fn area(b: &Body, l: &Loop, n: Vec3) -> f64 {
    let o = b.edge(l[0].edge).geom.start();
    let mut sum = 0.0;
    for x in l.iter() {
        let g = &*b.edge(x.edge).geom;
        let half = |p: Point, q: Point| 0.5 * n.dot((p - o).cross(q - o));
        let a = match &g.curve {
            Curve::Line { .. } => half(g.start(), g.end()),
            Curve::Circle { f, r } => {
                let w = g.t1 - g.t0;
                let bulge = 0.5 * r * r * (w - sin_cos(w).0);
                half(g.start(), g.end()) + if f.z.dot(n) > 0.0 { bulge } else { -bulge }
            }
            c => {
                const N: usize = 32;
                let at = |k: usize| c.eval(g.t0 + (g.t1 - g.t0) * k as f64 / N as f64);
                (0..N).map(|k| half(at(k), at(k + 1))).sum()
            }
        };
        sum += if x.fwd { a } else { -a };
    }
    sum
}

/// The angle by which a flat loop runs around a point that is not on it, seen
/// from the side of `n`. `None` when it has sides other than lines and circles.
fn around(b: &Body, l: &Loop, n: Vec3, p: Point) -> Option<f64> {
    let mut sum = 0.0;
    for x in l.iter() {
        let g = &*b.edge(x.edge).geom;
        let (u, v) = (g.start() - p, g.end() - p);
        // Adding zero makes a negative zero positive.
        let cross = n.dot(u.cross(v)) + 0.0;
        let mut w = atan2(cross, u.dot(v));
        match &g.curve {
            Curve::Line { .. } => {}
            Curve::Circle { f, r } => {
                // An arc goes round a point the other way than its chord when
                // the point lies between the two.
                let ccw = f.z.dot(n) > 0.0;
                let between = if ccw { cross < 0.0 } else { cross >= 0.0 };
                let ring = g.t1 - g.t0 > TAU - 1e-9;
                if (between || ring) && f.o.dist2(p) < r * r {
                    // The ends of a ring are one point, and its chord is nothing.
                    w = if ring { 0.0 } else { w } + if ccw { TAU } else { -TAU };
                }
            }
            _ => return None,
        }
        sum += if x.fwd { w } else { -w };
    }
    Some(sum)
}

/// Whether the loops of a flat face, which do not cross, bound one region: one
/// of them goes around it and the others are holes in it, side by side.
///
/// The old face was fine, so a loop that nothing came near is still on the same
/// side of all others.
fn flat_fit(b: &Body, f: &Face, t: &Touched) -> bool {
    let n = f.surface.frame().z * if f.sense { 1.0 } else { -1.0 };
    let loops = &f.loops;
    if loops.len() == 1 {
        return area(b, &loops[0], n) > 0.0;
    }
    let boxes: SmallVec<[Aabb; 4]> = loops.iter().map(|l| loop_box(b, l)).collect();
    // The outer loop has the largest box.
    let size = |i: usize| boxes[i].size().norm2();
    let out = (0..loops.len()).max_by(|&i, &j| size(i).total_cmp(&size(j))).unwrap();
    let near: SmallVec<[usize; 8]> =
        (0..loops.len()).filter(|&i| i != out && (t.is_new(i) || t.is_near(&boxes[i]))).collect();
    if t.is_new(out) && area(b, &loops[out], n) <= 0.0
        || near.iter().any(|&i| t.is_new(i) && area(b, &loops[i], n) >= 0.0)
    {
        return false;
    }
    let inside = |i: usize, p: Point| {
        boxes[i].grow(TOL).contains(p)
            && match around(b, &loops[i], n, p) {
                Some(w) => w.abs() > 3.0,
                None => {
                    let fins = loops[i].iter().map(|x| (b.edge(x.edge).geom.clone(), x.fwd));
                    let c = Arc::new(LoopChart::new(&f.surface, f.sense, fins));
                    let sense = f.sense == (i == out);
                    Chart::from_loops(f.surface.clone(), sense, [c].into_iter().collect())
                        .contains(p)
                }
            }
    };
    let some = |i: usize| b.edge(loops[i][0].edge).geom.mid();
    if near.iter().any(|&i| (t.is_new(i) || t.is_new(out)) && !inside(out, some(i))) {
        return false;
    }
    let apart = |i: usize, j: usize| i == j || !(t.is_new(i) || t.is_new(j)) || !inside(j, some(i));
    if near.len() <= MANY {
        return near.iter().all(|&i| near.iter().all(|&j| apart(i, j)));
    }
    let tree = Bvh::new(near.iter().map(|&i| (boxes[i].grow(TOL), i as u32)).collect());
    near.iter().all(|&i| {
        let ok = Cell::new(true);
        let p = some(i);
        tree.visit(|x| ok.get() && x.contains(p), |j| ok.set(ok.get() && apart(i, j as usize)));
        ok.get()
    })
}

// ---------------------------------------------------------------------------
// Two faces

/// Whether two faces meet anywhere but along the edges they share.
fn clash(b: &Body, f: &Look, g: &Look) -> bool {
    let mut region = f.bbox.grow(TOL).intersection(g.bbox.grow(TOL));
    let whole = |l: &Look| l.touched.is_some_and(|t| t.whole);
    if !whole(f) && !whole(g) {
        let part = |l: &Look| l.touched.map_or(Aabb::EMPTY, |t| t.region);
        region = region.intersection(part(f).union(part(g)).grow(TOL));
    }
    if region.is_empty() {
        return false;
    }
    if one_side(b, f, &g.face.surface) || one_side(b, g, &f.face.surface) {
        return false;
    }
    let (small, big) = if f.face.loops.len() <= g.face.loops.len() { (f, g) } else { (g, f) };
    let shared: SmallVec<[EdgeId; 4]> = small
        .face
        .fins()
        .filter(|x| b.edge(x.edge).uses.iter().any(|u| u.face == big.id))
        .map(|x| x.edge)
        .collect();
    let (sf, sg) = (&f.face.surface, &g.face.surface);
    let round = |s: &Surface| {
        matches!(s, Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. })
    };
    if let [e] = shared[..]
        && b.edge(e).is_ring()
        && matches!(b.edge(e).geom.curve, Curve::Circle { .. })
        && (sf.is_plane() && round(sg) || sg.is_plane() && round(sf))
    {
        // A plane meets a round surface in one circle at most, and this is it.
        return false;
    }
    let smooth = shared.iter().any(|&e| {
        let m = b.edge(e).geom.mid();
        sf.normal(m).cross(sg.normal(m)).norm() < 1e-4
    });
    if smooth && sf.coincides(sg, &region, TOL).is_none() {
        // The surfaces touch along the edge. Look for edges that go through.
        return pierces(b, f, g, &shared, &region) || pierces(b, g, f, &shared, &region);
    }
    let curves = match crossing(sf, sg, &region.grow(0.01 * region.diagonal())) {
        Some(SurfacePair::Coincident(_)) => return overlap(b, f, g) || overlap(b, g, f),
        Some(SurfacePair::Meets { curves, .. }) => curves,
        // What cannot be checked must not pass.
        _ => return true,
    };
    for c in &curves {
        let (curve, w) = (&c.curve, c.closed.then_some(c.t1 - c.t0));
        let at = |p: Point| {
            let t = curve.project(p, c.t0);
            (curve.eval(t).dist(p) < 20.0 * TOL).then_some(t)
        };
        // Parts of the curve that are shared edges, and places where it can
        // enter or leave a face.
        let mut covered: SmallVec<[(f64, f64); 4]> = SmallVec::new();
        let mut stops: SmallVec<[f64; 16]> = SmallVec::new();
        for &e in &shared {
            let edge = b.edge(e);
            let g = &edge.geom;
            if at(g.mid()).is_none() {
                continue;
            }
            if edge.is_ring() || edge.v[0] == edge.v[1] {
                covered.push((c.t0, c.t1));
                continue;
            }
            let (Some(p), Some(q), Some(m)) = (at(g.start()), at(g.end()), at(g.mid())) else {
                continue;
            };
            stops.extend([p, q]);
            let (lo, hi) = (p.min(q), p.max(q));
            if w.is_none() || (m > lo && m < hi) {
                covered.push((lo, hi));
            } else {
                covered.extend([(c.t0, lo), (hi, c.t1)]);
            }
        }
        if covered.iter().any(|x| x.0 <= c.t0 && x.1 >= c.t1) {
            continue;
        }
        for (a, s) in [(f, sg), (g, sf)] {
            a.near(b, &region, |fin, g| {
                if !shared.contains(&fin.edge) {
                    meets(g, s, |p| stops.extend(at(p)));
                }
            });
        }
        stops.extend([c.t0, c.t1]);
        stops.sort_unstable_by(f64::total_cmp);
        for x in stops.windows(2) {
            let m = 0.5 * (x[0] + x[1]);
            if covered.iter().any(|c| m > c.0 && m < c.1) {
                continue;
            }
            let p = curve.eval(m);
            if p.dist(curve.eval(x[0])) < 5.0 * TOL && x[1] - x[0] < 0.5 * (c.t1 - c.t0) {
                continue;
            }
            if f.holds(b, p) && g.holds(b, p) {
                return true;
            }
        }
    }
    false
}

/// Calls `f` where an edge meets a surface.
fn meets(g: &EdgeGeom, s: &Surface, mut f: impl FnMut(Point)) {
    if let (Curve::Line { o, d }, Surface::Plane(fr)) = (&g.curve, s) {
        let k = d.dot(fr.z);
        if k.abs() > 1e-12 {
            let t = (fr.o - *o).dot(fr.z) / k;
            if t >= g.t0 - TOL && t <= g.t1 + TOL {
                f(*o + *d * t);
            }
            return;
        }
        if (*o - fr.o).dot(fr.z).abs() > TOL {
            return;
        }
    }
    match curve_surface(&g.curve, g.t0, g.t1, s, TOL) {
        Zeros::Everywhere => {
            f(g.start());
            f(g.end());
        }
        Zeros::At(z) => z.iter().for_each(|z| f(g.curve.eval(z.t))),
    }
}

/// Whether an edge of `f` goes through the inside of `g`.
fn pierces(b: &Body, f: &Look, g: &Look, shared: &[EdgeId], region: &Aabb) -> bool {
    let mut hit = false;
    let ends: SmallVec<[_; 8]> = shared.iter().flat_map(|&e| b.edge(e).v).collect();
    f.near(b, region, |fin, e| {
        let v = b.edge(fin.edge).v;
        if hit || shared.contains(&fin.edge) || v.iter().any(|v| v.is_some() && ends.contains(v)) {
            return;
        }
        if let Zeros::At(z) = curve_surface(&e.curve, e.t0, e.t1, &g.face.surface, TOL) {
            hit |= z.iter().any(|z| z.crosses() && g.holds(b, e.curve.eval(z.t)));
        }
    });
    hit
}

/// Whether faces on one surface cover each other, seen from points of `f`.
fn overlap(b: &Body, f: &Look, g: &Look) -> bool {
    let room = g.bbox.grow(TOL);
    let mut hit = false;
    let mut out = room.union(f.bbox) != room;
    f.near(b, &room, |_, e| {
        for p in [e.start(), e.mid()] {
            if !hit {
                let side = g.side(b, p);
                hit = side == Some(true);
                out |= side == Some(false);
            }
        }
    });
    if hit {
        return true;
    }
    // With all of its edges on those of the other, it is either the same face
    // or beside it.
    !out && b.chart(f.id).interior_point().is_none_or(|p| g.holds(b, p))
}

/// Whether a flat face lies on one side of a plane.
fn one_side(b: &Body, f: &Look, s: &Surface) -> bool {
    let (Surface::Plane(p), Surface::Plane(_)) = (s, &f.face.surface) else { return false };
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for fin in f.face.fins() {
        let g = &b.edge(fin.edge).geom;
        let (x, y) = match &g.curve {
            Curve::Line { o, d } => {
                ((*o + *d * g.t0 - p.o).dot(p.z), (*o + *d * g.t1 - p.o).dot(p.z))
            }
            Curve::Circle { f, r } => {
                let (h, w) = ((f.o - p.o).dot(p.z), r * p.z.reject(f.z).norm());
                (h - w, h + w)
            }
            _ => {
                let half = g.bbox.size() * 0.5;
                let (h, w) = ((g.bbox.center() - p.o).dot(p.z), half.dot(p.z.abs()));
                (h - w, h + w)
            }
        };
        lo = lo.min(x.min(y));
        hi = hi.max(x.max(y));
        if lo < -TOL && hi > TOL {
            return false;
        }
    }
    // A face within the plane itself is another matter.
    lo > -TOL && hi > TOL || hi < TOL && lo < -TOL
}

// ---------------------------------------------------------------------------
// Shells

/// Makes sure that no shell near the edit changed sides, and that a shell that
/// moved as a whole did not either.
fn shells_stay(old: &Body, b: &Body, touched: &[&Touched], close: &[FaceId]) -> Result<(), Fault> {
    let remade = touched.iter().any(|t| t.remade);
    let is_touched = |f: FaceId| touched.binary_search_by_key(&f, |t| t.id).is_ok();
    let around = |b: &Body, f: FaceId, out: &mut Vec<FaceId>| {
        for fin in b.face(f).fins() {
            out.extend(b.edge(fin.edge).uses.iter().map(|u| u.face));
        }
    };
    // A shell can be inside out when the part it was in has shrunk to nothing
    // and it has not.
    let is_right = |shell: &[FaceId]| {
        let volume: f64 = shell.iter().map(|&f| face_mass(b, f).volume).sum();
        let hollow = shell.len() < b.face_count() && is_within(b, shell) == Some(true);
        (volume > 0.0) != hollow
    };
    if remade && let Some(part) = parts(b, touched).iter().find(|x| !is_right(x)) {
        return Err(Fault::Shell(part[0]));
    }
    // Faces known to belong to a shell that is only partly new.
    let mut rooted: std::collections::HashSet<FaceId> = Default::default();
    let mut region = Aabb::EMPTY;
    for t in touched {
        region = region.union(t.swept(Some(old), b));
    }
    let region = region.grow(TOL);
    let mut suspects: Vec<Vec<FaceId>> = Vec::new();
    let starts = close.iter().copied().filter(|&f| !is_touched(f));
    'next: for start in starts.chain(touched.iter().map(|t| t.id)) {
        if rooted.contains(&start) {
            continue;
        }
        let whole = is_touched(start);
        let mut shell = vec![start];
        let mut seen: std::collections::HashSet<FaceId> = [start].into();
        let mut i = 0;
        let mut next = Vec::new();
        while i < shell.len() {
            next.clear();
            around(b, shell[i], &mut next);
            for &f in &next {
                // A shell with touched and untouched faces would have run into
                // something. So would one that sticks out of the edit.
                let stays = if whole {
                    !is_touched(f)
                } else {
                    is_touched(f) || !region.overlaps(&b.face_bbox(f))
                };
                if stays || rooted.contains(&f) {
                    rooted.extend(seen);
                    continue 'next;
                }
                if seen.insert(f) {
                    shell.push(f);
                }
            }
            i += 1;
        }
        let all = shell.len() == b.face_count();
        if remade && !is_right(&shell) {
            return Err(if all { Fault::Nothing } else { Fault::Shell(start) });
        }
        if all {
            return Ok(());
        }
        rooted.extend(seen);
        suspects.push(shell);
    }
    for shell in suspects {
        let id = shell[0];
        let (was, is) = (is_within(old, &shell), is_within(b, &shell));
        if was.is_none() || was != is {
            return Err(Fault::Shell(id));
        }
    }
    Ok(())
}

/// The shells with touched faces, when there is more than one of them. The edit
/// may have taken away what was between them.
///
/// The search goes out from all touched faces at the same time, one edge after
/// the other, and stops when they are all connected. That is soon, because they
/// are close to each other.
fn parts(b: &Body, touched: &[&Touched]) -> Vec<Vec<FaceId>> {
    struct Part {
        faces: Vec<FaceId>,
        /// Faces with neighbours to look at, and how far that has come.
        open: VecDeque<(FaceId, usize, usize)>,
    }
    let mut parts: Vec<Part> = Vec::with_capacity(touched.len());
    let mut of: HashMap<FaceId, usize> = HashMap::with_capacity(4 * touched.len());
    for t in touched {
        of.insert(t.id, parts.len());
        parts.push(Part { faces: vec![t.id], open: [(t.id, 0, 0)].into() });
    }
    // The part that each part became a part of.
    let mut into: Vec<usize> = (0..parts.len()).collect();
    let root = |into: &[usize], mut i: usize| {
        while into[i] != i {
            i = into[i];
        }
        i
    };
    let mut done: Vec<usize> = Vec::new();
    let mut active: Vec<usize> = (0..parts.len()).collect();
    while active.len() > 1 || !done.is_empty() && !active.is_empty() {
        for &i in &active {
            if into[i] != i {
                continue;
            }
            let Some(&(f, l, k)) = parts[i].open.front() else { continue };
            let loops = &b.face(f).loops;
            let Some(x) = loops.get(l).and_then(|l| l.get(k)) else {
                parts[i].open.pop_front();
                if l + 1 < loops.len() {
                    parts[i].open.push_front((f, l + 1, 0));
                }
                continue;
            };
            parts[i].open[0].2 += 1;
            let g = b.edge(x.edge).mate(x.fwd).face;
            match of.get(&g).map(|&j| root(&into, j)) {
                None => {
                    of.insert(g, i);
                    parts[i].faces.push(g);
                    parts[i].open.push_back((g, 0, 0));
                }
                Some(j) if j != i => {
                    let (to, from) =
                        if parts[i].faces.len() < parts[j].faces.len() { (j, i) } else { (i, j) };
                    into[from] = to;
                    let Part { faces, open } = std::mem::replace(
                        &mut parts[from],
                        Part { faces: vec![], open: [].into() },
                    );
                    parts[to].faces.extend(faces);
                    parts[to].open.extend(open);
                }
                _ => {}
            }
        }
        active.retain(|&i| {
            let whole = into[i] == i && parts[i].open.is_empty();
            if whole {
                done.push(i);
            }
            into[i] == i && !whole
        });
    }
    done.into_iter().map(|i| std::mem::take(&mut parts[i].faces)).collect()
}

/// Whether the shell with these faces, some of which may be gone, lies within
/// the material of the others.
fn is_within(b: &Body, shell: &[FaceId]) -> Option<bool> {
    let first = shell.iter().copied().find(|&f| b.get_face(f).is_some())?;
    let p = some_point(b, first);
    let mut rest = b.clone();
    let mut all = vec![first];
    let mut seen: std::collections::HashSet<FaceId> = [first].into();
    let mut i = 0;
    while i < all.len() {
        for fin in b.face(all[i]).fins() {
            let f = b.edge(fin.edge).mate(fin.fwd).face;
            if seen.insert(f) {
                all.push(f);
            }
        }
        i += 1;
    }
    for &f in &all {
        rest.remove_face(f);
    }
    if rest.is_empty() { Some(false) } else { point_in_body(&rest, p, TOL) }
}

fn some_point(b: &Body, f: FaceId) -> Point {
    let face = b.face(f);
    match face.fins().next() {
        Some(x) => b.edge(x.edge).geom.mid(),
        None => face.surface.closest(face.surface.frame().o + Vec3::new(0.31, 0.52, 0.77)),
    }
}
