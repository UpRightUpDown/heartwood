use super::chart::{Chart, Loc, LoopChart, work_surface};
use super::region::{Places, Spot};
use super::store::Store;
use crate::cells::Cells;
use crate::geom::{Curve, Mover, Surface};
use crate::mass::{Kept, Mass};
use crate::math::{Aabb, Point, Transform, Vec3};
use smallvec::SmallVec;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

macro_rules! ids {
    ($($(#[$m:meta])* $n:ident),+) => {$(
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
        pub struct $n(pub u32);
        impl $n {
            pub const NONE: $n = $n(u32::MAX);
            #[inline]
            pub fn is_none(self) -> bool { self.0 == u32::MAX }
            #[inline]
            pub fn is_some(self) -> bool { self.0 != u32::MAX }
        }
        impl Default for $n {
            fn default() -> $n { $n::NONE }
        }
    )+};
}
ids!(FaceId, EdgeId, VertId);

/// Use of an edge by a face. `fwd` when the loop runs along the curve.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fin {
    pub edge: EdgeId,
    pub fwd: bool,
}

/// A closed chain of fins. Versions of a face share the loops they have in
/// common, together with their layout in surface parameters.
///
/// A plate can have thousands of loops that are one ring edge each, so these
/// need no memory of their own.
#[derive(Clone, Debug)]
pub struct Loop(Fins);

#[derive(Clone, Debug)]
enum Fins {
    One(Fin, OnceLock<Arc<LoopChart>>),
    Many(Arc<LoopData>),
}

#[derive(Debug)]
struct LoopData {
    fins: SmallVec<[Fin; 4]>,
    chart: OnceLock<Arc<LoopChart>>,
}

impl From<&[Fin]> for Loop {
    fn from(v: &[Fin]) -> Loop {
        Loop::with_cell(SmallVec::from_slice(v), OnceLock::new())
    }
}

impl From<Vec<Fin>> for Loop {
    fn from(v: Vec<Fin>) -> Loop {
        Loop::from(&v[..])
    }
}

impl std::ops::Deref for Loop {
    type Target = [Fin];
    #[inline]
    fn deref(&self) -> &[Fin] {
        match &self.0 {
            Fins::One(f, _) => std::slice::from_ref(f),
            Fins::Many(d) => &d.fins,
        }
    }
}

impl Loop {
    fn with_cell(mut fins: SmallVec<[Fin; 4]>, chart: OnceLock<Arc<LoopChart>>) -> Loop {
        fins.shrink_to_fit();
        Loop(match fins[..] {
            [f] => Fins::One(f, chart),
            _ => Fins::Many(Arc::new(LoopData { fins, chart })),
        })
    }
    /// A loop whose layout is known.
    pub(crate) fn with_chart(
        v: impl IntoIterator<Item = Fin>,
        chart: Option<Arc<LoopChart>>,
    ) -> Loop {
        let chart = chart.map_or_else(OnceLock::new, OnceLock::from);
        Loop::with_cell(v.into_iter().collect(), chart)
    }
    /// Where the memory is that versions of this loop share.
    pub(crate) fn address(&self) -> Option<*const ()> {
        match &self.0 {
            Fins::One(..) => None,
            Fins::Many(d) => Some(Arc::as_ptr(d).cast()),
        }
    }
    /// The layout, if it has been worked out.
    pub(crate) fn layout(&self) -> Option<&Arc<LoopChart>> {
        match &self.0 {
            Fins::One(_, chart) => chart.get(),
            Fins::Many(d) => d.chart.get(),
        }
    }
    pub fn ptr_eq(&self, o: &Loop) -> bool {
        match (&self.0, &o.0) {
            // Edges are never exchanged under their handle.
            (Fins::One(a, _), Fins::One(b, _)) => a == b,
            (Fins::Many(a), Fins::Many(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

#[derive(Debug)]
pub struct Face {
    pub surface: Surface,
    /// True when the outward normal is the natural normal of the surface.
    pub sense: bool,
    pub loops: SmallVec<[Loop; 2]>,
    /// Free for the caller. Faces cut from this one inherit it.
    pub tag: u64,
    chart: OnceLock<Arc<Chart>>,
    bbox: OnceLock<Aabb>,
    /// Whether `bbox` can be larger than the face. Known once `bbox` is.
    roomy: AtomicBool,
    places: OnceLock<Box<Places>>,
    pub(crate) mass: Kept,
}

impl Clone for Face {
    fn clone(&self) -> Self {
        Face {
            surface: self.surface.clone(),
            sense: self.sense,
            loops: self.loops.clone(),
            tag: self.tag,
            chart: self.chart.clone(),
            bbox: self.bbox.clone(),
            roomy: AtomicBool::new(self.roomy.load(Ordering::Relaxed)),
            places: OnceLock::new(),
            mass: Kept::default(),
        }
    }
}

impl Face {
    pub fn new(surface: Surface, sense: bool, loops: impl IntoIterator<Item = Vec<Fin>>) -> Face {
        Face::with_loops(surface, sense, loops.into_iter().map(Loop::from))
    }
    /// A face from loops that may be shared with another face.
    pub fn with_loops(
        surface: Surface,
        sense: bool,
        loops: impl IntoIterator<Item = Loop>,
    ) -> Face {
        // A face can have thousands of loops, and lives as long as the body.
        let mut loops: SmallVec<_> = loops.into_iter().collect();
        loops.shrink_to_fit();
        Face {
            surface,
            sense,
            loops,
            tag: 0,
            chart: OnceLock::new(),
            bbox: OnceLock::new(),
            roomy: AtomicBool::new(false),
            places: OnceLock::new(),
            mass: Kept::default(),
        }
    }
    /// For a caller who knows the box already.
    pub(crate) fn with_bbox(mut self, b: Aabb) -> Face {
        self.bbox = OnceLock::from(b);
        self
    }
    pub fn with_tag(mut self, tag: u64) -> Face {
        self.tag = tag;
        self
    }
    /// Outward unit normal at a point of the face.
    #[inline]
    pub fn normal(&self, p: Point) -> Vec3 {
        let n = self.surface.normal(p);
        if self.sense { n } else { -n }
    }
    pub fn fins(&self) -> impl Iterator<Item = Fin> + Clone + '_ {
        self.loops.iter().flat_map(|l| l.iter()).copied()
    }
}

/// The geometry of an edge. Never changes once made, so versions share it.
#[derive(Clone, Debug)]
pub struct EdgeGeom {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
    /// How far the curve may be from the surfaces of the faces beside it. Zero
    /// for an edge that is exact, as all edges are that the kernel makes.
    pub gap: f64,
    /// Holds everything within `gap` of the curve.
    pub bbox: Aabb,
}

impl EdgeGeom {
    pub fn new(curve: Curve, t0: f64, t1: f64) -> EdgeGeom {
        let bbox = curve.bbox(t0, t1);
        EdgeGeom { curve, t0, t1, gap: 0.0, bbox }
    }
    /// The same edge, where the faces beside it may be up to `gap` away.
    pub fn with_gap(mut self, gap: f64) -> EdgeGeom {
        if gap != self.gap {
            self.gap = gap;
            self.bbox = self.curve.bbox(self.t0, self.t1).grow(gap);
        }
        self
    }
    /// How far the curve is from a surface, along its whole length.
    pub fn off(&self, s: &Surface) -> f64 {
        if let (Curve::Line { .. }, Surface::Plane(_)) = (&self.curve, s) {
            return s.dist(self.start()).abs().max(s.dist(self.end()).abs());
        }
        const N: usize = 16;
        let mut feet = None;
        let mut most = 0.0;
        let mut at = |k: f64, most: &mut f64| {
            let p = self.curve.eval(self.t0 + (self.t1 - self.t0) * k / N as f64);
            let mut d = s.near_from(p, &mut feet).0.abs();
            // On a free-form surface the last place can lead astray. Then the distance is
            // too large, which matters only where it would be the largest one.
            if s.free().is_some() && d > most.max(1e-9) {
                let mut other = None;
                let e = s.near_from(p, &mut other).0.abs();
                if e < d {
                    (d, feet) = (e, other);
                }
            }
            // Not a number is never less than anything.
            if d.is_nan() || d > *most {
                *most = d;
            }
            d
        };
        let mut best = 0.0;
        for k in 0..=N {
            let before = most;
            at(k as f64, &mut most);
            if most != before {
                best = k as f64;
            }
        }
        if most <= 1e-9 || most.is_nan() {
            return most;
        }
        // The largest distance is next to the largest of the samples. Eight steps come so
        // close to its place that less than a thousandth of the distance is missing.
        const G: f64 = 0.6180339887498949;
        let (mut lo, mut hi) = ((best - 1.0).max(0.0), (best + 1.0).min(N as f64));
        let (mut m, mut n) = (hi - G * (hi - lo), lo + G * (hi - lo));
        let (mut x, mut y) = (at(m, &mut most), at(n, &mut most));
        for _ in 0..8 {
            if x < y {
                (lo, m, x) = (m, n, y);
                n = lo + G * (hi - lo);
                y = at(n, &mut most);
            } else {
                (hi, n, y) = (n, m, x);
                m = hi - G * (hi - lo);
                x = at(m, &mut most);
            }
        }
        most
    }
    pub fn start(&self) -> Point {
        self.curve.eval(self.t0)
    }
    pub fn end(&self) -> Point {
        self.curve.eval(self.t1)
    }
    pub fn mid_param(&self) -> f64 {
        // Off centre, so that symmetric parts do not meet at the test point.
        self.t0 + 0.4831 * (self.t1 - self.t0)
    }
    pub fn mid(&self) -> Point {
        self.curve.eval(self.mid_param())
    }
    /// Closest point of the edge: its parameter and distance.
    pub fn nearest(&self, p: Point) -> (f64, f64) {
        let mut t = self.curve.project(p, self.t0);
        if t < self.t0 || t > self.t1 {
            t = match self.curve {
                Curve::Line { .. } => t.clamp(self.t0, self.t1),
                // From the point of a circle closest to `p` the distance grows
                // all the way to the opposite point.
                Curve::Circle { .. } => {
                    let (a, b) = (self.start().dist2(p), self.end().dist2(p));
                    if a <= b { self.t0 } else { self.t1 }
                }
                _ => self.nearest_param(p),
            };
        }
        (t, self.curve.eval(t).dist(p))
    }
    /// Parameter of the point of the edge closest to `p`, for curves that can have
    /// several places where the distance is smallest nearby. The closest one of the
    /// whole curve may lie beyond the ends of the edge.
    pub(crate) fn nearest_param(&self, p: Point) -> f64 {
        let c = &self.curve;
        let d2 = |q: Point| q.dist2(p);
        let far = d2(self.start()).max(d2(self.end())) + self.bbox.size().norm2();
        let turning = c.turning_params(d2, 2, self.t0, self.t1, 1e-14 * far);
        let mut best = (self.t0, d2(self.start()));
        for t in turning.into_iter().chain([self.t1]) {
            let d = d2(c.eval(t));
            if d < best.1 {
                best = (t, d);
            }
        }
        let mut t = best.0;
        for _ in 0..3 {
            let (q, d) = c.d1(t);
            let r = q - p;
            let bend = d.norm2() + r.dot(c.d2(t));
            if bend <= 0.0 {
                break;
            }
            t = (t - r.dot(d) / bend).clamp(self.t0, self.t1);
        }
        if d2(c.eval(t)) < best.1 { t } else { best.0 }
    }
    /// A rough length, for sizing steps.
    pub fn length_hint(&self) -> f64 {
        let n = 8;
        let mut l = 0.0;
        let mut p = self.start();
        for i in 1..=n {
            let q = self.curve.eval(self.t0 + (self.t1 - self.t0) * i as f64 / n as f64);
            l += p.dist(q);
            p = q;
        }
        l
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EdgeUse {
    pub face: FaceId,
    pub fwd: bool,
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub geom: Arc<EdgeGeom>,
    /// Vertices at `t0` and `t1`. Both are `NONE` for a ring.
    pub v: [VertId; 2],
    /// The two faces that meet here.
    pub uses: SmallVec<[EdgeUse; 2]>,
}

/// Whether a line comes closer to a loose edge than its gap, or nearly so.
fn passes(g: &EdgeGeom, o: Point, d: Vec3, len: f64) -> bool {
    if g.gap == 0.0 {
        return false;
    }
    let Some((mut t, end)) = g.bbox.grow(0.2 * g.gap).clip_line(o, d, 0.0, len) else {
        return false;
    };
    // The distance changes no faster than the way along the line, so that much of
    // it can be left out. A line that runs beside the edge for long is in doubt.
    for _ in 0..50 {
        let room = g.nearest(o + d * t).1 - 1.1 * g.gap;
        if room <= 0.1 * g.gap {
            return true;
        }
        t += room;
        if t > end {
            return false;
        }
    }
    true
}

impl Vertex {
    /// The radius if the vertex is loose, and 0 otherwise.
    pub(crate) fn slack(&self) -> f64 {
        if self.tol > crate::TOL { self.tol } else { 0.0 }
    }
}

impl Edge {
    pub fn is_ring(&self) -> bool {
        self.v[0].is_none()
    }
    /// The use on the other side of the edge.
    pub fn mate(&self, fwd: bool) -> EdgeUse {
        if self.uses[0].fwd == fwd { self.uses[1] } else { self.uses[0] }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub p: Point,
    /// Radius of the ball in which the curves of the vertex meet. A vertex where
    /// they are off by less than [`TOL`](crate::TOL) counts as exact.
    pub tol: f64,
    /// How many ends of edges are here. Parts of a body that only touch can
    /// share a vertex, so the faces beside one edge do not show all of them.
    pub(crate) ends: u32,
}

/// What the table of faces keeps besides the faces.
#[derive(Debug, Default)]
pub(crate) struct Notes {
    bbox: OnceLock<Aabb>,
    cells: OnceLock<Arc<Cells>>,
    /// Points that were asked about without cells.
    asked: AtomicU32,
    pub(crate) mass: OnceLock<Mass>,
}

impl Clone for Notes {
    fn clone(&self) -> Notes {
        Notes {
            bbox: self.bbox.clone(),
            cells: self.cells.clone(),
            asked: AtomicU32::new(0),
            mass: self.mass.clone(),
        }
    }
}

/// What each chunk of the table of faces keeps.
#[derive(Debug, Default)]
pub(crate) struct ChunkNotes {
    bbox: OnceLock<Aabb>,
    pub(crate) mass: Kept,
}

impl Clone for ChunkNotes {
    /// Empty, as a chunk is only copied when it is about to change.
    fn clone(&self) -> ChunkNotes {
        ChunkNotes::default()
    }
}

/// A solid. Cloning is cheap, and versions share everything they have in
/// common.
#[derive(Clone, Debug, Default)]
pub struct Body {
    pub(crate) faces: Store<Arc<Face>, Notes, ChunkNotes>,
    pub(crate) edges: Store<Edge>,
    pub(crate) verts: Store<Vertex>,
    pub(crate) index: crate::bvh::Index,
    /// No edge has a larger gap and no vertex a larger radius, as far as they
    /// count as loose. It stays when such an edge goes, so [`Body::gap`] can be
    /// smaller. Zero for a body that has been exact all along.
    pub(crate) loose: f64,
}

impl Body {
    pub fn new() -> Body {
        Body::default()
    }
    #[inline]
    pub fn face(&self, f: FaceId) -> &Face {
        self.faces.get(f.0).expect("no such face")
    }
    #[inline]
    pub fn edge(&self, e: EdgeId) -> &Edge {
        self.edges.get(e.0).expect("no such edge")
    }
    #[inline]
    pub fn vertex(&self, v: VertId) -> &Vertex {
        self.verts.get(v.0).expect("no such vertex")
    }
    pub fn get_face(&self, f: FaceId) -> Option<&Face> {
        self.faces.get(f.0).map(|f| &**f)
    }
    pub fn get_edge(&self, e: EdgeId) -> Option<&Edge> {
        self.edges.get(e.0)
    }
    pub fn get_vertex(&self, v: VertId) -> Option<&Vertex> {
        self.verts.get(v.0)
    }
    pub fn faces(&self) -> impl Iterator<Item = (FaceId, &Face)> + '_ {
        self.faces.iter().map(|(i, f)| (FaceId(i), &**f))
    }
    pub fn edges(&self) -> impl Iterator<Item = (EdgeId, &Edge)> + '_ {
        self.edges.iter().map(|(i, e)| (EdgeId(i), e))
    }
    pub fn vertices(&self) -> impl Iterator<Item = (VertId, &Vertex)> + '_ {
        self.verts.iter().map(|(i, v)| (VertId(i), v))
    }
    pub fn face_count(&self) -> usize {
        self.faces.len()
    }
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }
    pub fn vertex_count(&self) -> usize {
        self.verts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    pub fn add_vertex(&mut self, p: Point) -> VertId {
        self.add_vertex_tol(p, 0.0)
    }
    pub fn add_vertex_tol(&mut self, p: Point, tol: f64) -> VertId {
        if tol > crate::TOL {
            self.loosen(tol);
        }
        VertId(self.verts.push(Vertex { p, tol, ends: 0 }))
    }
    fn loosen(&mut self, gap: f64) {
        self.loose = self.loose.max(gap);
    }
    /// The largest gap of an edge or radius of a vertex: how far a curve of this
    /// body may be from its faces, or from the point where it ends. It is about
    /// zero for a body that was made here, and about the precision of the file
    /// for one that was read.
    pub fn gap(&self) -> f64 {
        let edges = self.edges().map(|(_, e)| e.geom.gap);
        self.vertices().map(|(_, v)| v.tol).chain(edges).fold(0.0, f64::max)
    }
    /// The ball of a vertex holds the ends of the tubes of its edges.
    #[cold]
    fn nest(&mut self, v: [VertId; 2], gap: f64) {
        for v in v.into_iter().filter(|v| v.is_some()) {
            if self.vertex(v).tol < gap {
                self.widen_vertex(v, gap);
            }
        }
    }
    /// Lets a vertex reach as far as `tol`.
    pub(crate) fn widen_vertex(&mut self, v: VertId, tol: f64) {
        self.loosen(if tol > crate::TOL { tol } else { 0.0 });
        self.verts.get_mut(v.0).expect("no such vertex").tol = tol;
    }
    /// Gives an edge the same curve with a larger gap.
    pub(crate) fn widen_edge(&mut self, e: EdgeId, geom: Arc<EdgeGeom>) {
        self.loosen(geom.gap);
        self.nest(self.edge(e).v, geom.gap);
        self.edges.get_mut(e.0).expect("no such edge").geom = geom;
    }
    /// Adds an edge between two vertices. Where it has a gap, they get at least
    /// that radius.
    pub fn add_edge(&mut self, geom: Arc<EdgeGeom>, v: [VertId; 2]) -> EdgeId {
        if geom.gap > 0.0 {
            self.loosen(geom.gap);
            self.nest(v, geom.gap);
        }
        self.count_ends(v, 1);
        EdgeId(self.edges.push(Edge { geom, v, uses: SmallVec::new() }))
    }
    fn count_ends(&mut self, v: [VertId; 2], by: i32) {
        for v in v {
            if let Some(v) = self.verts.get_mut(v.0) {
                v.ends = v.ends.wrapping_add_signed(by);
            }
        }
    }
    /// Lets an edge run between other vertices.
    pub(crate) fn set_ends(&mut self, e: EdgeId, v: [VertId; 2]) {
        let edge = self.edges.get_mut(e.0).expect("no such edge");
        let old = std::mem::replace(&mut edge.v, v);
        self.count_ends(old, -1);
        self.count_ends(v, 1);
    }
    /// Adds a straight edge between two vertices.
    pub fn add_line(&mut self, a: VertId, b: VertId) -> EdgeId {
        let (p, q) = (self.vertex(a).p, self.vertex(b).p);
        self.add_edge(Arc::new(EdgeGeom::new(Curve::line(p, q), 0.0, p.dist(q))), [a, b])
    }
    /// Adds a face and registers it with its edges.
    pub fn add_face(&mut self, face: Face) -> FaceId {
        let id = FaceId(self.faces.capacity() as u32);
        for fin in face.fins() {
            let e = self.edges.get_mut(fin.edge.0).expect("face uses an unknown edge");
            e.uses.push(EdgeUse { face: id, fwd: fin.fwd });
        }
        let got = self.faces.push(Arc::new(face));
        debug_assert_eq!(got, id.0);
        self.index.add(id);
        id
    }
    /// Removes a face and its uses. Edges stay, even without uses.
    pub fn remove_face(&mut self, f: FaceId) -> Option<Arc<Face>> {
        let face = self.faces.remove(f.0)?;
        for fin in face.fins() {
            if let Some(e) = self.edges.get_mut(fin.edge.0)
                && let Some(i) = e.uses.iter().position(|u| u.face == f && u.fwd == fin.fwd)
            {
                e.uses.remove(i);
            }
        }
        Some(face)
    }
    /// Exchanges a face without touching the uses of its edges.
    pub(crate) fn swap_face(&mut self, f: FaceId, face: Arc<Face>) {
        *self.faces.get_mut(f.0).expect("no such face") = face;
    }
    /// Lets the faces at these edges forget what they worked out from them, after the
    /// edges were widened.
    pub(crate) fn forget_layout(&mut self, edges: &[EdgeId]) {
        let uses = edges.iter().flat_map(|&e| &self.edge(e).uses);
        let mut faces: Vec<FaceId> = uses.map(|u| u.face).collect();
        faces.sort_unstable();
        faces.dedup();
        for f in faces {
            let old = self.face(f);
            let loops = old.loops.iter().map(|l| {
                let changed = l.iter().any(|x| edges.contains(&x.edge));
                if changed { Loop::from(&l[..]) } else { l.clone() }
            });
            let new = Face::with_loops(old.surface.clone(), old.sense, loops).with_tag(old.tag);
            self.swap_face(f, Arc::new(new));
            self.index.note_grown(f);
        }
    }
    /// Returns whether there is such an edge.
    #[must_use]
    pub(crate) fn add_use(&mut self, fin: Fin, f: FaceId) -> bool {
        let Some(e) = self.edges.get_mut(fin.edge.0) else { return false };
        e.uses.push(EdgeUse { face: f, fwd: fin.fwd });
        true
    }
    pub(crate) fn drop_use(&mut self, fin: Fin, f: FaceId) {
        if let Some(e) = self.edges.get_mut(fin.edge.0)
            && let Some(i) = e.uses.iter().position(|u| u.face == f && u.fwd == fin.fwd)
        {
            e.uses.remove(i);
        }
    }
    pub fn remove_edge(&mut self, e: EdgeId) {
        if let Some(e) = self.edges.remove(e.0) {
            self.count_ends(e.v, -1);
        }
    }
    pub fn remove_vertex(&mut self, v: VertId) {
        self.verts.remove(v.0);
    }
    /// Removes a vertex where no edge ends any more.
    pub(crate) fn remove_loose_vertex(&mut self, v: VertId) {
        if self.get_vertex(v).is_some_and(|v| v.ends == 0) {
            self.remove_vertex(v);
        }
    }

    /// The face's boundary laid out in surface parameters.
    pub fn chart(&self, f: FaceId) -> &Arc<Chart> {
        self.chart_of(self.face(f))
    }

    pub(crate) fn chart_of<'a>(&self, face: &'a Face) -> &'a Arc<Chart> {
        face.chart.get_or_init(|| {
            let surface =
                work_surface(&face.surface, face.fins().map(|fin| &*self.edge(fin.edge).geom));
            let loops =
                face.loops.iter().map(|l| self.loop_chart(&surface, face.sense, l)).collect();
            Arc::new(Chart::from_loops(surface, face.sense, loops))
        })
    }

    fn loop_chart(&self, surface: &Surface, sense: bool, l: &Loop) -> Arc<LoopChart> {
        let make = || {
            Arc::new(LoopChart::new(
                surface,
                sense,
                l.iter().map(|fin| (self.edge(fin.edge).geom.clone(), fin.fwd)),
            ))
        };
        let cell = match &l.0 {
            Fins::One(_, chart) => chart,
            Fins::Many(d) => &d.chart,
        };
        let c = cell.get_or_init(make);
        // The layout of a sphere depends on the axis chosen for the face.
        if c.fits(surface) { c.clone() } else { make() }
    }

    pub fn face_bbox(&self, f: FaceId) -> Aabb {
        let face = self.face(f);
        *face.bbox.get_or_init(|| {
            let mut b = Aabb::EMPTY;
            let mut roomy = face.surface.free().is_some();
            for fin in face.fins() {
                let g = &self.edge(fin.edge).geom;
                b = b.union(g.bbox);
                let curved = matches!(g.curve, Curve::Section(_) | Curve::Nurbs(_));
                roomy |= curved || g.gap > 0.0;
            }
            face.roomy.store(roomy, Ordering::Relaxed);
            if let Some(s) = face.surface.free() {
                let (u, v) = self.chart(f).ranges(s);
                return b.union(s.bbox_of(u, v));
            }
            face.surface.extreme_points(|p| {
                // A box that is too large costs a little time, and one that is too
                // small hides a contact.
                if !b.contains(p) && self.chart(f).may_contain(p) {
                    b.add(p);
                }
            });
            b
        })
    }

    /// Whether the box of a face can be larger than the face, since its surface or one of
    /// its edges has no formula for the box, or an edge has a gap.
    pub(crate) fn has_roomy_box(&self, f: FaceId) -> bool {
        self.face_bbox(f);
        self.face(f).roomy.load(Ordering::Relaxed)
    }

    pub fn bbox(&self) -> Aabb {
        *self.faces.notes.bbox.get_or_init(|| {
            let all = self.faces.chunks().map(|(first, c)| {
                *c.notes.bbox.get_or_init(|| {
                    let boxes = c.iter().map(|(i, _)| self.face_bbox(FaceId(first | i)));
                    boxes.fold(Aabb::EMPTY, Aabb::union)
                })
            });
            all.fold(Aabb::EMPTY, Aabb::union)
        })
    }

    /// The cells for point queries. They are made once `more` points and those
    /// before them are enough to pay for it.
    #[inline]
    pub(crate) fn cells(&self, more: usize) -> Option<&Cells> {
        let notes = &self.faces.notes;
        if let Some(c) = notes.cells.get() {
            return Some(c);
        }
        let more = more.min(1 << 24) as u32;
        let asked = notes.asked.fetch_add(more, Ordering::Relaxed) + more;
        if self.is_empty() || (asked as usize) < 32 + self.face_count() / 4 {
            return None;
        }
        Some(notes.cells.get_or_init(|| Arc::new(Cells::new(self))))
    }

    #[inline]
    pub(crate) fn places<'a>(&self, face: &'a Face) -> &'a Places {
        face.places.get_or_init(|| Box::new(Places::new(self, face)))
    }

    /// Locates a point of the surface of a face. The same answer as from the
    /// chart of the face, and quicker for the common kinds of face.
    #[inline]
    pub(crate) fn locate(&self, f: FaceId, p: Point, tol: f64) -> Spot {
        self.locate_wide(f, p, tol, 1.0)
    }

    /// The same with another width for edges that have a gap, and for loose
    /// vertices: `tol` and `wide` times the gap.
    #[inline]
    pub(crate) fn locate_wide(&self, f: FaceId, p: Point, tol: f64, wide: f64) -> Spot {
        let face = self.face(f);
        let places = self.places(face);
        match places.locate(p, tol + wide * places.gap) {
            // Only some of the edges may be that wide.
            Some(s) if s != Spot::On || places.gap == 0.0 => return s,
            _ => {}
        }
        match self.chart_of(face).locate_wide(p, tol, wide) {
            Loc::On { .. } => Spot::On,
            _ if places.gap > 0.0 && self.at_vertex(face, p, tol, wide) => Spot::On,
            Loc::In => Spot::In,
            Loc::Out => Spot::Out,
        }
    }

    /// Whether a point is within `tol` and `wide` times its radius of a loose
    /// vertex of a face.
    fn at_vertex(&self, face: &Face, p: Point, tol: f64, wide: f64) -> bool {
        let ends = face.fins().flat_map(|fin| self.edge(fin.edge).v);
        ends.filter(|v| v.is_some()).map(|v| self.vertex(v)).any(|v| {
            let r = v.slack();
            r > 0.0 && v.p.dist(p) <= tol + wide * r
        })
    }

    /// Whether a line from `o` along the unit vector `d` passes a loose edge or
    /// vertex of a face as closely as the curve may be off. It can then slip
    /// through between this face and the next one, so what it crosses says nothing
    /// about its two ends. Any other line crosses a face there or stays clear.
    pub(crate) fn slips(&self, face: &Face, o: Point, d: Vec3, len: f64) -> bool {
        self.places(face).gap > 0.0 && face.fins().any(|fin| self.slips_by(fin.edge, o, d, len))
    }

    /// The same for one edge and its two vertices.
    pub(crate) fn slips_by(&self, e: EdgeId, o: Point, d: Vec3, len: f64) -> bool {
        let e = self.edge(e);
        let by_vertex = |v: VertId| {
            let v = self.vertex(v);
            let t = (v.p - o).dot(d).clamp(0.0, len);
            v.slack() > 0.0 && v.p.dist(o + d * t) <= 1.2 * v.tol
        };
        e.v.into_iter().filter(|v| v.is_some()).any(by_vertex) || passes(&e.geom, o, d, len)
    }

    /// Whether a point is as close to a loose edge or vertex of a face as the
    /// curve may be off.
    pub(crate) fn at_loose_edge(&self, face: &Face, p: Point, tol: f64) -> bool {
        let gap = self.places(face).gap;
        let (limit, mut at) = (std::cell::Cell::new((tol + gap) * (tol + gap)), false);
        self.places(face).edges_near(self, face, p, &limit, |e| {
            let g = &self.edge(e).geom;
            at |= g.gap > 0.0 && g.nearest(p).1 <= tol + g.gap;
        });
        at || self.at_vertex(face, p, tol, 1.0)
    }

    /// Outward direction inside the face, square to a fin, at a point of it:
    /// it points from the edge into the face.
    pub fn into_face(&self, f: &Face, fin_tangent: Vec3, p: Point) -> Vec3 {
        f.normal(p).cross(fin_tangent)
    }

    /// Groups faces that are connected through edges.
    pub fn shells(&self) -> Vec<Vec<FaceId>> {
        let mut seen = self.faces.beside(false);
        let mut out = Vec::new();
        for (id, _) in self.faces() {
            if std::mem::replace(&mut seen[id.0], true) {
                continue;
            }
            let mut shell = vec![id];
            let mut i = 0;
            while i < shell.len() {
                for fin in self.face(shell[i]).fins() {
                    for u in &self.edge(fin.edge).uses {
                        if !std::mem::replace(&mut seen[u.face.0], true) {
                            shell.push(u.face);
                        }
                    }
                }
                i += 1;
            }
            out.push(shell);
        }
        out
    }

    /// A copy moved by `t`. Faces, edges and vertices keep their numbers.
    pub fn transformed(&self, t: &Transform) -> Body {
        let (mirror, mut m) = (t.is_mirror(), Mover::new(t));
        let verts = self.verts.map(|v| Vertex { p: t.point(v.p), tol: v.tol * t.scale, ..*v });
        let edges = self.edges.map(|e| {
            let k = e.geom.curve.param_scale(t.scale);
            let g = EdgeGeom::new(e.geom.curve.moved(&mut m), e.geom.t0 * k, e.geom.t1 * k)
                .with_gap(e.geom.gap * t.scale);
            let uses = e.uses.iter().map(|u| EdgeUse { fwd: u.fwd != mirror, ..*u }).collect();
            Edge { geom: Arc::new(g), v: e.v, uses }
        });
        let faces = self.faces.map(|f| {
            let (s, flip) = f.surface.moved(&mut m);
            let loops = f.loops.iter().map(|l| {
                let mut l: SmallVec<[Fin; 4]> =
                    l.iter().map(|x| Fin { fwd: x.fwd != mirror, ..*x }).collect();
                if mirror {
                    l.reverse();
                }
                Loop::with_cell(l, OnceLock::new())
            });
            Arc::new(Face::with_loops(s, f.sense != flip, loops).with_tag(f.tag))
        });
        // What was within the tolerance may be more than that now.
        let wide = |v: &Vertex| if t.scale > 1.0 && v.tol > crate::TOL { v.tol } else { 0.0 };
        let loose = verts.iter().map(|(_, v)| wide(v)).fold(self.loose * t.scale, f64::max);
        Body { faces, edges, verts, index: Default::default(), loose }
    }

    /// The faces of `other` added as further lumps, without looking at how the
    /// two bodies meet.
    pub fn append(&mut self, other: &Body) {
        let mut vmap = other.verts.beside(VertId::NONE);
        for (id, v) in other.vertices() {
            vmap[id.0] = self.add_vertex_tol(v.p, v.tol);
        }
        let mut emap = other.edges.beside(EdgeId::NONE);
        for (id, e) in other.edges() {
            let v = e.v.map(|v| if v.is_none() { v } else { vmap[v.0] });
            emap[id.0] = self.add_edge(e.geom.clone(), v);
        }
        for (_, f) in other.faces() {
            let loops = f.loops.iter().map(|l| {
                l.iter().map(|x| Fin { edge: emap[x.edge.0], fwd: x.fwd }).collect::<Vec<_>>()
            });
            self.add_face(Face::new(f.surface.clone(), f.sense, loops).with_tag(f.tag));
        }
    }

    /// Table chunks shared with another version, for tests and measurements.
    pub fn shared_chunks(&self, other: &Body) -> usize {
        self.faces.shared_chunks(&other.faces)
            + self.edges.shared_chunks(&other.edges)
            + self.verts.shared_chunks(&other.verts)
    }
}
