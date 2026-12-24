//! Makes sure that the changed faces of a body bound a solid.
//!
//! The solver places every edge and corner from the surfaces next to it, so
//! the result is closed whatever happens. It bounds a solid when, on top of
//! that, the loops of every face bound one region, faces meet along the edges
//! they share and nowhere else, and no separate shell changed sides. Only the
//! changed faces are looked at, against everything near them.

use crate::TOL;
use crate::boolean::point_in_body;
use crate::geom::{Curve, Surface};
use crate::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use crate::math::poly::Zeros;
use crate::math::{Aabb, Point, Vec3, angle_diff};
use crate::topo::{
    Body, Chart, EdgeGeom, EdgeId, Face, FaceId, Fin, Loc, Loop, LoopChart, work_surface,
};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::TAU;
use std::sync::{Arc, OnceLock};

/// A face that an edit changed.
#[derive(Clone, Debug)]
pub(super) struct Touched {
    pub id: FaceId,
    /// The surface itself is new. Otherwise only the boundary moved.
    pub whole: bool,
    /// Box of everything that is new or gone.
    pub region: Aabb,
    /// The loops that are new, by index in the face.
    pub loops: SmallVec<[u32; 2]>,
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
}

/// Faces with more loops than this are only looked at where they changed.
const MANY: usize = 12;

/// How far from the edges of a face a point has to be to count as inside.
const CLEAR: f64 = 6.0 * TOL;

struct Look<'a> {
    id: FaceId,
    face: &'a Face,
    bbox: Aabb,
    /// For a face with many loops of which few are new: a layout of these.
    few: OnceLock<Option<Chart>>,
    touched: Option<&'a Touched>,
}

impl<'a> Look<'a> {
    fn new(b: &'a Body, id: FaceId, touched: Option<&'a Touched>) -> Look<'a> {
        Look { id, face: b.face(id), bbox: b.face_bbox(id), few: OnceLock::new(), touched }
    }

    /// Whether a point of the surface is inside the face, clear of its edges.
    fn holds(&self, b: &Body, p: Point) -> bool {
        if !self.bbox.grow(TOL).contains(p) {
            return false;
        }
        // Many of the points asked about lie on the extension of an edge, where
        // a chart can count that edge wrongly. A point right beside it has the
        // same answer and lines up with nothing.
        let n = self.face.surface.normal(p);
        let p = p + n.cross(Vec3::new(0.3713, -0.5417, 0.7541)) * (2.0 * TOL);
        let few = self.few.get_or_init(|| {
            let t = self.touched.filter(|t| {
                self.face.surface.is_plane()
                    && self.face.loops.len() > MANY
                    && t.loops.len() <= MANY
            })?;
            let outer = t
                .loops
                .iter()
                .map(|&l| layout(b, self.face, &self.face.loops[l as usize]))
                .filter(|l| is_outer(self.face, l))
                .collect::<Vec<_>>();
            let s = self.face.surface.clone();
            (!outer.is_empty()).then(|| Chart::from_loops(s, self.face.sense, outer))
        });
        if let Some(c) = few
            && c.locate(p, CLEAR) != Loc::In
        {
            return false;
        }
        b.chart(self.id).locate(p, CLEAR) == Loc::In
    }

    /// Edges whose box meets `region`.
    fn near(&self, b: &'a Body, region: &Aabb, mut f: impl FnMut(Fin, &'a EdgeGeom)) {
        for l in &self.face.loops {
            if l.len() > 8
                && let Some(c) = l.layout()
                && !c.bbox.overlaps(region)
            {
                continue;
            }
            for fin in l.iter() {
                let g = &*b.edge(fin.edge).geom;
                if g.bbox.overlaps(region) {
                    f(*fin, g);
                }
            }
        }
    }
}

fn layout(b: &Body, f: &Face, l: &Loop) -> Arc<LoopChart> {
    match l.layout() {
        Some(c) if c.fits(&f.surface) => c.clone(),
        _ => {
            let fins = l.iter().map(|x| (b.edge(x.edge).geom.clone(), x.fwd));
            Arc::new(LoopChart::new(&f.surface, f.sense, fins))
        }
    }
}

/// Whether the inside of a loop on a plane is on the face's side.
fn is_outer(f: &Face, l: &Arc<LoopChart>) -> bool {
    Chart::from_loops(f.surface.clone(), f.sense, vec![l.clone()]).regions().is_some()
}

/// Checks the touched faces of `b`. `old` is the body before the edit. Pairs
/// for which `known` is true are fine for another reason.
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
        if !loops_fit(b, t) {
            return Err(Fault::Layout(t.id));
        }
    }
    let mut pairs: Vec<(FaceId, FaceId)> = Vec::with_capacity(order.len() * 4);
    let mut close: Vec<FaceId> = Vec::new();
    for t in &order {
        let region = if t.whole { b.face_bbox(t.id) } else { t.region };
        b.index.overlapping(b, &region.grow(TOL), |g| {
            if g != t.id {
                pairs.push((t.id.min(g), t.id.max(g)));
                close.push(g);
            }
        });
    }
    pairs.sort_unstable();
    pairs.dedup();
    let mut last: Option<Look> = None;
    for (f, g) in pairs {
        if known(f, g) {
            continue;
        }
        if last.as_ref().is_none_or(|l| l.id != f) {
            last = Some(Look::new(b, f, find(f)));
        }
        let l = last.as_ref().unwrap();
        if clash(b, l, &Look::new(b, g, find(g))) {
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
        if std::env::var_os("DBG").is_some() { eprintln!("DBG crosses itself {:?}", t.id); }
        return false;
    }
    if f.surface.is_plane() && f.loops.len() > MANY {
        return holes_fit(b, f, t);
    }
    let chart = b.chart(t.id);
    let new = |i: usize| t.loops.contains(&(i as u32));
    in_one_region(chart, f.sense, new, |i, out| {
        out.extend(f.loops[i].iter().map(|x| (&*b.edge(x.edge).geom, x.fwd)));
    })
}

/// Whether loops bound one region of a surface that does not reach out to
/// infinity. They must not cross each other.
pub(super) fn one_region(
    s: &Surface,
    sense: bool,
    loops: &[Vec<(Arc<EdgeGeom>, bool)>],
) -> bool {
    let s = work_surface(s, loops.iter().flatten().map(|x| &*x.0));
    let charts = loops.iter().map(|l| Arc::new(LoopChart::new(&s, sense, l.iter().cloned())));
    let chart = Chart::from_loops(s.clone(), sense, charts.collect());
    in_one_region(&chart, sense, |_| true, |i, out| {
        out.extend(loops[i].iter().map(|x| (&*x.0, x.1)));
    })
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
    let turns: SmallVec<[i32; 8]> = match s {
        Surface::Cylinder { .. } | Surface::Cone { .. } => {
            loops.iter().map(|l| winding(s, l)).collect()
        }
        _ => smallvec![0; n],
    };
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
        let own = Chart::from_loops(s.clone(), sense, vec![one.clone()]);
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
                let rest = Chart::from_loops(s.clone(), !sense, vec![one.clone()]);
                (rest, (g[0] == low) != (turns[i] != 0))
            });
            !rest.contains(p) && *far
        })
    })
}

/// How often a loop goes round the axis of its surface.
fn winding(s: &Surface, l: &Fins) -> i32 {
    let mut sum = 0.0;
    for (g, fwd) in l {
        const N: usize = 16;
        let at = |k: usize| {
            s.invert(g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / N as f64)).x
        };
        let mut a = at(0);
        let mut turn = 0.0;
        for k in 1..=N {
            let c = at(k);
            turn += angle_diff(c, a);
            a = c;
        }
        sum += if *fwd { turn } else { -turn };
    }
    (sum / TAU).round() as i32
}

/// Whether edges of the new loops meet other edges of the face away from
/// common corners.
fn crosses_itself(b: &Body, f: &Face, t: &Touched) -> bool {
    let all = f.loops.len() == t.loops.len();
    let mut list: Vec<(&EdgeGeom, EdgeId, bool)> = Vec::new();
    for (i, l) in f.loops.iter().enumerate() {
        let new = all || t.loops.contains(&(i as u32));
        if !new
            && let Some(c) = l.layout()
            && !c.bbox.overlaps(&t.region)
        {
            continue;
        }
        for x in l.iter() {
            let g = &*b.edge(x.edge).geom;
            if new || g.bbox.overlaps(&t.region) {
                list.push((g, x.edge, new));
            }
        }
    }
    if list.len() < 2 {
        return false;
    }
    let key = |g: &EdgeGeom| g.bbox.min.x;
    list.sort_unstable_by(|a, b| key(a.0).total_cmp(&key(b.0)).then(a.1.cmp(&b.1)));
    for i in 0..list.len() {
        let (g, e, new) = list[i];
        let bb = g.bbox.grow(TOL);
        for &(h, k, other) in list[i + 1..].iter().take_while(|x| key(x.0) <= bb.max.x) {
            if (new || other) && e != k && bb.overlaps(&h.bbox) && edges_cross(b, f, e, k) {
                if std::env::var_os("DBG").is_some() { eprintln!("DBG cross {e:?} {k:?}"); }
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

/// The same as asking for one region, for a plane with many loops of which
/// some are new.
fn holes_fit(b: &Body, f: &Face, t: &Touched) -> bool {
    let all = t.loops.len() == f.loops.len();
    let chart = |i: usize| layout(b, f, &f.loops[i]);
    let inside = |c: &Arc<LoopChart>, outer: bool, p: Point| {
        c.bbox.grow(TOL).contains(p)
            && Chart::from_loops(f.surface.clone(), f.sense == outer, vec![c.clone()]).contains(p)
    };
    let boxes: Vec<Aabb> = f
        .loops
        .iter()
        .map(|l| match l.layout() {
            Some(c) => c.bbox,
            None => l.iter().fold(Aabb::EMPTY, |bb, x| bb.union(b.edge(x.edge).geom.bbox)),
        })
        .collect();
    let some = |i: usize| b.edge(f.loops[i][0].edge).geom.mid();
    // The outer loop has the largest box.
    let out = (0..boxes.len())
        .max_by(|&i, &j| boxes[i].diagonal().total_cmp(&boxes[j].diagonal()))
        .unwrap();
    let outer = chart(out);
    if !is_outer(f, &outer) {
        return false;
    }
    let outer_new = all || t.loops.contains(&(out as u32));
    let tree = crate::bvh::Bvh::new(boxes.iter().zip(0..).map(|(b, i)| (*b, i)).collect());
    let mut ok = true;
    for i in 0..boxes.len() {
        let new = all || t.loops.contains(&(i as u32));
        if i == out || !(new || boxes[i].overlaps(&t.region)) {
            continue;
        }
        let p = some(i);
        if (new || outer_new) && !inside(&outer, true, p) {
            return false;
        }
        let own = chart(i);
        if new && is_outer(f, &own) {
            return false;
        }
        tree.visit(
            |x| x.contains(p),
            |j| {
                let j = j as usize;
                let other = all || t.loops.contains(&(j as u32));
                if ok && j != i && j != out && (new || other) {
                    ok = !inside(&chart(j), false, p);
                }
            },
        );
        if !ok {
            return false;
        }
    }
    ok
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
    let smooth = shared.iter().any(|&e| {
        let m = b.edge(e).geom.mid();
        sf.normal(m).cross(sg.normal(m)).norm() < 1e-4
    });
    if smooth && sf.coincides(sg, &region, TOL).is_none() {
        // The surfaces touch along the edge. Look for edges that go through.
        return pierces(b, f, g, &shared, &region) || pierces(b, g, f, &shared, &region);
    }
    let curves = match intersect_surfaces(sf, sg, &region.grow(0.01 * region.diagonal()), TOL) {
        SurfacePair::Coincident(_) => return overlap(b, f, g) || overlap(b, g, f),
        SurfacePair::Meets { curves, .. } => curves,
    };
    for c in &curves {
        let (curve, w) = (&c.curve, c.closed.then(|| c.t1 - c.t0));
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
                if std::env::var("DBG").is_ok() {
                    for l in [f, g] { eprintln!("DBG  {:?} {:?}", l.id, l.face.surface); for x in l.face.fins() { let g = &b.edge(x.edge).geom; eprintln!("DBG    {:?} fwd {} {:?}..{:?} mid {:?}", x.edge, x.fwd, g.start(), g.end(), g.mid()); } }
                    eprintln!("DBG clash {:?} {:?} at {p:?} covered {covered:?} {x:?} of {} {} stops {stops:?} {curve:?}", f.id, g.id, c.t0, c.t1); }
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
    let inner = b.chart(f.id).interior_point();
    if inner.is_none_or(|p| g.holds(b, p)) {
        return true;
    }
    let region = f.bbox.grow(TOL).intersection(g.bbox.grow(TOL));
    let mut hit = false;
    f.near(b, &region, |_, e| {
        hit = hit || g.holds(b, e.start()) || g.holds(b, e.mid());
    });
    hit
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
fn shells_stay(
    old: &Body,
    b: &Body,
    touched: &[&Touched],
    close: &[FaceId],
) -> Result<(), Fault> {
    let is_touched = |f: FaceId| touched.binary_search_by_key(&f, |t| t.id).is_ok();
    let around = |b: &Body, f: FaceId, out: &mut Vec<FaceId>| {
        for fin in b.face(f).fins() {
            out.extend(b.edge(fin.edge).uses.iter().map(|u| u.face));
        }
    };
    // Faces known to belong to a shell that is only partly new.
    let mut rooted: std::collections::HashSet<FaceId> = Default::default();
    let mut region = Aabb::EMPTY;
    for t in touched {
        region = region.union(t.region);
    }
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
                let stays = if whole { !is_touched(f) } else {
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
        if shell.len() == b.face_count() {
            return Ok(());
        }
        rooted.extend(seen);
        suspects.push(shell);
    }
    for shell in suspects {
        let id = shell[0];
        let inside = |b: &Body| -> Option<bool> {
            let first = shell.iter().copied().find(|&f| b.get_face(f).is_some())?;
            let p = some_point(b, first);
            let mut rest = b.clone();
            let mut all = vec![first];
            let mut seen: std::collections::HashSet<FaceId> = [first].into();
            let mut i = 0;
            let mut next = Vec::new();
            while i < all.len() {
                next.clear();
                around(b, all[i], &mut next);
                all.extend(next.iter().copied().filter(|f| seen.insert(*f)));
                i += 1;
            }
            for &f in &all {
                rest.remove_face(f);
            }
            if rest.is_empty() { Some(false) } else { point_in_body(&rest, p, TOL) }
        };
        let (was, is) = (inside(old), inside(b));
        if was.is_none() || was != is {
            return Err(Fault::Shell(id));
        }
    }
    Ok(())
}

fn some_point(b: &Body, f: FaceId) -> Point {
    let face = b.face(f);
    match face.fins().next() {
        Some(x) => b.edge(x.edge).geom.mid(),
        None => face.surface.closest(face.surface.frame().o + Vec3::new(0.31, 0.52, 0.77)),
    }
}
