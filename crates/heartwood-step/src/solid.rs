//! One solid of a file, turned into a body.
//!
//! Faces are read with their edges first. Then everything goes that other
//! systems need and Heartwood does not: seams, edges of no length and vertices
//! that serve a single closed edge. Faces on surfaces with creases are cut into
//! smooth ones, and every edge is made to lie on both of its faces.

use crate::crease::{Trouble, slices};
use crate::edges::{Settled, distance, pinned, pole_at, poles, settle};
use crate::error::{ErrorKind, StepError};
use crate::geometry::{CurveIn, Geometry, SurfaceIn, cone_side};
use crate::nurbs::{ROUNDING, plane_of, tidy};
use crate::part21::{Entity, Result};
use crate::shells::faces_outward;
use crate::sweep::Sweep;
use crate::trail::params;
use crate::verify::verify;
use heartwood::{Body, TOL};
use heartwood::audit::audit_body;
use heartwood::geom::nurbs::{NurbsCurve, NurbsError, NurbsSurface};
use heartwood::geom::{Curve, Surface};
use heartwood::mass::{face_mass, volume};
use heartwood::math::{Aabb, Frame, Point, Vec3, acos, atan2};
use heartwood::primitives::block_between;
use heartwood::query::{Side, contains};
use heartwood::relate::{Clash, Group, RelateError, clash};
use heartwood::topo::{EdgeGeom, EdgeId, Face, FaceId, Fin, VertId};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::ops::Range;
use std::sync::Arc;

mod facets;
pub mod given;

/// Edges and vertices of a file may be this far (in millimetres) from where
/// they should be. Beyond that they do not belong together.
pub const MAX_GAP: f64 = 1e-2;
/// In a large part, edges may be this part of its size away from their faces. Other
/// systems work with a tolerance of a hundredth of a millimetre for a part of a metre,
/// and some write their files with single precision.
const FAR_EDGE: f64 = 2e-5;
/// The same if the file says itself that it is no more exact than that.
const FAR_STATED: f64 = 2e-4;
/// The same for vertices and the ends of their edges. These move no face, so more is
/// allowed: up to 5e-4 is found in files of sound parts.
const FAR_VERTEX: f64 = 1e-3;
/// Gaps between edges and faces that count as rounding of the file.
pub const CHECK_TOL: f64 = 1e-6;
/// An audit asks every face about points near every other face, so it takes too long
/// for more faces than this.
const MAX_AUDIT: usize = 2000;

/// For each instance of the file, the vertex or edge made from it. Marked with
/// the solid it belongs to, so it need not be cleared between solids, and with
/// what it is.
pub struct Slots {
    list: Vec<(u32, u32)>,
    solid: u32,
}

impl Slots {
    pub fn new(count: usize) -> Slots {
        Slots {
            list: vec![(0, 0); count],
            solid: 0,
        }
    }
    fn get(&self, i: usize, what: What) -> Option<u32> {
        let (mark, n) = self.list[i];
        (mark == self.mark(what)).then_some(n)
    }
    fn set(&mut self, i: usize, what: What, n: u32) {
        self.list[i] = (self.mark(what), n);
    }
    fn mark(&self, what: What) -> u32 {
        self.solid << 1 | what as u32
    }
}

#[derive(Clone, Copy)]
enum What {
    Vertex,
    Edge,
}

#[derive(Clone, Copy, Debug)]
pub struct Use {
    pub edge: u32,
    /// The loop runs along the curve.
    pub fwd: bool,
}

/// A face as the file has it.
struct RawFace {
    id: u64,
    surface: SurfaceIn,
    /// The outward normal is that of the surface in the file.
    keep: bool,
    loops: Vec<Vec<Use>>,
    hollow: bool,
}

/// Whether the loops of a face have one side only. A loop on a sphere or torus
/// has a face on either side, and free-form faces take too much work for this.
fn simple(f: &RawFace) -> bool {
    use Surface::{Cone, Cylinder, Plane};
    let SurfaceIn::Exact { surface, .. } = &f.surface else {
        return false;
    };
    matches!(surface, Plane(_) | Cylinder { .. } | Cone { .. }) && !f.loops.is_empty()
}

/// The torus of a tube that is wider than its ring, as a free-form surface. It ends in
/// two points on the axis, which the kernel knows only on free-form surfaces.
fn tips(s: &Surface) -> Option<Sweep> {
    let Surface::Torus { f, major, minor } = s else { return None };
    let end = (major < minor).then(|| acos(-major / minor))?;
    let tube = Frame::from_zx(f.o + f.x * *major, -f.y, f.x);
    let profile = Curve::Nurbs(Arc::new(NurbsCurve::arc(&tube, *minor, -end, end).ok()?));
    Some(Sweep::About { profile, axis: *f })
}

/// The normal of a face that points out of the solid.
fn outward(f: &RawFace, p: Point) -> Option<Vec3> {
    let (n, same) = match &f.surface {
        SurfaceIn::Exact { surface, same } => (surface.normal(p), *same),
        SurfaceIn::Patch(s) => (Surface::nurbs(s).ok()?.normal(p), true),
        SurfaceIn::Swept(_) => return None,
    };
    Some(if f.keep == same { n } else { -n })
}

/// A point on every vertex, edge and face of a body.
fn points(b: &Body) -> impl Iterator<Item = Point> + '_ {
    let corners = b.vertices().map(|v| v.1.p);
    let edges = b.edges().map(|e| e.1.geom.mid());
    corners.chain(edges).chain(b.faces().filter_map(|f| b.chart(f.0).interior_point()))
}

#[derive(Clone)]
struct FaceIn {
    /// The instance it was made from.
    id: u64,
    surface: Surface,
    sense: bool,
    loops: Vec<Vec<Use>>,
    /// Belongs to a shell around a hollow.
    hollow: bool,
}

impl FaceIn {
    /// Gives the face its other side.
    fn turn(&mut self) {
        self.sense = !self.sense;
        self.loops.iter_mut().for_each(|l| turn(l));
    }
}

#[derive(Clone)]
pub enum Shape {
    /// A B-spline may still have corners before the faces are made.
    Exact(Curve),
    /// No length, or taken away.
    Gone,
}

#[derive(Clone)]
pub struct EdgeIn {
    pub id: u64,
    pub shape: Shape,
    pub t0: f64,
    pub t1: f64,
    /// Vertices in the direction of the curve. `NONE` twice for a ring.
    pub v: [u32; 2],
    /// How far it is from its faces at the places that were looked at, once that is known.
    pub off: Option<f64>,
}

/// Which edges are closed and have a vertex that nothing else needs.
type Lone = Vec<bool>;

pub struct VertexIn {
    pub p: Point,
    /// Largest distance to the end of a curve.
    gap: f64,
    /// A seam ended here.
    seam: bool,
    /// It is in a pole of one of its faces, where it has to stay.
    pole: bool,
}

pub const NONE: u32 = u32::MAX;

/// Makes a loop run the other way round.
fn turn(l: &mut [Use]) {
    l.reverse();
    l.iter_mut().for_each(|u| u.fwd = !u.fwd);
}

/// What [`Solid::body`] made of each vertex and edge, marked with the number of
/// the call. So a body of one face costs no more than that face.
#[derive(Default)]
struct Table {
    call: u32,
    vertices: Vec<(u32, VertId)>,
    edges: Vec<(u32, EdgeId)>,
    /// The geometry of each edge, and how far it is from the faces of the call.
    geoms: Vec<(u32, Option<EdgeGeom>, f64)>,
}

pub struct Solid<'g, 'f, 'a> {
    geo: &'g Geometry<'f, 'a>,
    slots: &'g mut Slots,
    pub vertices: Vec<VertexIn>,
    pub edges: Vec<EdgeIn>,
    raw: Vec<RawFace>,
    /// Where each shell ends in `raw`.
    shells: Vec<usize>,
    /// What to do about the loops, and what else may help.
    turn: Turn,
    doubt: Turn,
    table: RefCell<Table>,
    /// Free-form surfaces that are smooth as they are, by the address of the
    /// one in the file and whether the face has a seam.
    smooth: HashMap<(*const NurbsSurface, bool), Surface>,
    faces: Vec<FaceIn>,
    /// Edges of poly loops, by their end points.
    straight: HashMap<(u32, u32), u32>,
    /// Vertices in the same place, at the two ends of an edge without length.
    same: Vec<[u32; 2]>,
    /// What edges have been split into, in the direction of their curves.
    parts: HashMap<u32, Vec<u32>>,
    notes: Vec<StepError>,
    /// The largest distance of an edge from its faces, and of a vertex from an edge.
    off: f64,
    gap: f64,
    /// How far an edge may be from its faces.
    pub most: f64,
    /// For each of `faces` the instance it comes from.
    from: Vec<u64>,
}

/// Which loops to turn round.
#[derive(Clone, Copy, Default)]
struct Turn {
    /// Those of whole shells where nothing says earlier which way they run. Loops
    /// on free-form faces show that only when the faces are finished.
    all: bool,
    /// Those of single faces that run against their neighbours.
    odd: bool,
}

/// What became of a solid.
pub struct Made {
    pub body: Body,
    pub notes: Vec<StepError>,
    /// The largest distance of an edge from one of its faces.
    pub off: f64,
    /// The largest distance of a vertex from the end of one of its edges.
    pub gap: f64,
    /// For each face of the body the instance it comes from.
    pub from: Vec<u64>,
}

/// Reads the faces of all shells into a solid.
type Load<'l> = &'l dyn Fn(&mut Solid) -> Result<()>;

/// Whether something with this name is a solid that consists of triangles.
pub fn has_facets(name: &[u8]) -> bool {
    matches!(name, b"TESSELLATED_SOLID" | b"TESSELLATED_SHELL")
}

/// Reads a solid, a shell based surface model or a closed set of triangles.
pub fn read(geo: &Geometry, slots: &mut Slots, e: Entity) -> Result<Made> {
    let facets = has_facets(geo.file.record(e)?.0);
    attempts(geo, slots, e, &|s| if facets { s.facets(e) } else { s.shells(e) })
}

fn attempts(geo: &Geometry, slots: &mut Slots, e: Entity, load: Load) -> Result<Made> {
    let mut turn = Turn::default();
    let (first, mut doubt) = attempt(geo, slots, e, load, turn);
    while first.is_err() {
        if doubt.odd && !turn.odd {
            turn.odd = true;
        } else if doubt.all && !turn.all {
            turn.all = true;
        } else {
            break;
        }
        let made;
        (made, doubt) = attempt(geo, slots, e, load, turn);
        if made.is_ok() {
            return made;
        }
    }
    first
}

/// Reads a solid. The second result says which loops it may help to turn round.
fn attempt(
    geo: &Geometry,
    slots: &mut Slots,
    e: Entity,
    load: Load,
    turn: Turn,
) -> (Result<Made>, Turn) {
    slots.solid += 1;
    let mut s = Solid {
        geo,
        slots,
        vertices: Vec::with_capacity(64),
        edges: Vec::with_capacity(64),
        raw: Vec::new(),
        shells: Vec::new(),
        turn,
        doubt: Turn::default(),
        table: RefCell::default(),
        smooth: HashMap::new(),
        faces: Vec::new(),
        straight: HashMap::new(),
        same: Vec::new(),
        parts: HashMap::new(),
        notes: Vec::new(),
        off: 0.0,
        gap: 0.0,
        most: MAX_GAP,
        from: Vec::new(),
    };
    let body = load(&mut s).and_then(|()| s.finish(e));
    let doubt = s.doubt;
    let made = body.map(|body| Made {
        body,
        notes: s.notes,
        off: s.off,
        gap: s.gap,
        from: s.from,
    });
    (made, doubt)
}

impl Solid<'_, '_, '_> {
    fn error(&self, e: Entity, kind: ErrorKind, m: impl Into<String>) -> StepError {
        self.geo.file.error(e, kind, m)
    }

    /// Reads the faces of all shells.
    fn shells(&mut self, e: Entity) -> Result<()> {
        let (name, mut c) = self.geo.file.record(e)?;
        c.skip()?;
        let closed = matches!(
            name,
            b"MANIFOLD_SOLID_BREP" | b"FACETED_BREP" | b"BREP_WITH_VOIDS"
        );
        let mut seen = HashSet::new();
        if closed {
            self.shell(c.reference()?, false, &mut seen)?;
        }
        let outer = self.raw.len();
        if !closed || name == b"BREP_WITH_VOIDS" {
            c.open()?;
            while c.more() {
                self.shell(c.reference()?, false, &mut seen)?;
            }
        }
        if closed {
            self.raw[outer..].iter_mut().for_each(|f| f.hollow = true);
        }
        Ok(())
    }

    /// Whether a shell or a face is listed for the first time. A second time adds nothing.
    fn first(&mut self, id: u64, seen: &mut HashSet<u64>) -> Result<bool> {
        let first = seen.insert(id);
        if !first {
            let m = "a solid lists this twice; it counts once";
            self.notes.push(self.error(self.geo.get(id)?, ErrorKind::Topology, m));
        }
        Ok(first)
    }

    fn shell(&mut self, id: u64, turned: bool, seen: &mut HashSet<u64>) -> Result<()> {
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        match name {
            b"CLOSED_SHELL" | b"OPEN_SHELL" => {
                if !self.first(id, seen)? {
                    return Ok(());
                }
                c.skip()?;
                c.open()?;
                let mut seen = HashSet::new();
                while c.more() {
                    let id = c.reference()?;
                    if self.first(id, &mut seen)? {
                        self.face(id, turned, 0).map_err(|x| x.entity(id))?;
                    }
                }
                self.shells.push(self.raw.len());
                Ok(())
            }
            b"ORIENTED_CLOSED_SHELL" | b"ORIENTED_OPEN_SHELL" if !turned => {
                c.skip()?;
                c.skip()?;
                let inner = c.reference()?;
                // Only one level: an oriented shell holds a plain one.
                let keep = c.boolean()?;
                let (name, _) = self.geo.file.record(self.geo.get(inner)?)?;
                if name.starts_with(b"ORIENTED") {
                    return Err(self.geo.file.wrong(self.geo.get(inner)?, "a plain shell"));
                }
                self.shell(inner, !keep, seen)
            }
            _ => Err(self.geo.file.wrong(e, "a shell")),
        }
    }

    fn face(&mut self, id: u64, turned: bool, depth: u32) -> Result<()> {
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        match name {
            b"ADVANCED_FACE" | b"FACE_SURFACE" => c.skip()?,
            b"ORIENTED_FACE" if depth < 4 => {
                c.skip()?;
                c.skip()?;
                let inner = c.reference()?;
                let keep = c.boolean()?;
                return self.face(inner, turned == keep, depth + 1);
            }
            _ => return Err(self.geo.file.wrong(e, "a face")),
        }
        let mut loops = Vec::new();
        c.open()?;
        while c.more() {
            let bound = c.reference()?;
            if let Some(l) = self.bound(bound, turned)? {
                loops.push(l);
            }
        }
        c.close()?;
        let surface = self.geo.surface(c.reference()?)?;
        let keep = c.boolean()? != turned;
        self.raw.push(RawFace {
            id,
            surface,
            keep,
            loops,
            hollow: false,
        });
        Ok(())
    }

    /// One bound of a face. A loop that is a single point bounds nothing.
    fn bound(&mut self, id: u64, turned: bool) -> Result<Option<Vec<Use>>> {
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        if name != b"FACE_BOUND" && name != b"FACE_OUTER_BOUND" {
            return Err(self.geo.file.wrong(e, "a bound of a face"));
        }
        c.skip()?;
        let l = self.geo.get(c.reference()?)?;
        let back = !c.boolean()? != turned;
        let (name, mut c) = self.geo.file.record(l)?;
        let mut out = Vec::new();
        match name {
            b"VERTEX_LOOP" => return Ok(None),
            b"EDGE_LOOP" => {
                c.skip()?;
                c.open()?;
                while c.more() {
                    let (edge, fwd) = self.oriented_edge(c.reference()?, 0)?;
                    if !matches!(self.edges[edge as usize].shape, Shape::Gone) {
                        out.push(Use { edge, fwd });
                    }
                }
            }
            b"POLY_LOOP" => {
                c.skip()?;
                c.open()?;
                let mut corners = Vec::new();
                while c.more() {
                    corners.push(self.vertex(c.reference()?, b"CARTESIAN_POINT")?);
                }
                for i in 0..corners.len() {
                    let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
                    if a != b {
                        out.push(self.straight_edge(l, a, b)?);
                    }
                }
            }
            _ => return Err(self.geo.file.wrong(l, "a loop")),
        }
        if back {
            turn(&mut out);
        }
        if out.is_empty() {
            return Ok(None);
        }
        Ok(Some(out))
    }

    /// The vertex for a `VERTEX_POINT`, or for a `CARTESIAN_POINT` in a poly loop.
    fn vertex(&mut self, id: u64, want: &'static [u8]) -> Result<u32> {
        let i = self.geo.file.position(id);
        if let Some(n) = i.and_then(|i| self.slots.get(i, What::Vertex)) {
            return Ok(n);
        }
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        if name != want {
            return Err(self.geo.file.wrong(e, &String::from_utf8_lossy(want)));
        }
        let p = if want == b"VERTEX_POINT" {
            c.skip()?;
            self.geo.point(c.reference()?)?
        } else {
            self.geo.point(id)?
        };
        let n = self.vertices.len() as u32;
        self.vertices.push(VertexIn {
            p,
            gap: 0.0,
            seam: false,
            pole: false,
        });
        self.slots.set(i.unwrap_or(0), What::Vertex, n);
        Ok(n)
    }

    fn straight_edge(&mut self, l: Entity, a: u32, b: u32) -> Result<Use> {
        let key = (a.min(b), a.max(b));
        if let Some(&edge) = self.straight.get(&key) {
            return Ok(Use {
                edge,
                fwd: a == key.0,
            });
        }
        let (p, q) = (
            self.vertices[key.0 as usize].p,
            self.vertices[key.1 as usize].p,
        );
        if p.dist(q) < 1e-9 {
            return Err(self.error(l, ErrorKind::Value, "two corners lie in the same place"));
        }
        let edge = self.edges.len() as u32;
        let shape = Shape::Exact(Curve::line(p, q));
        self.edges.push(EdgeIn {
            id: l.id,
            shape,
            t0: 0.0,
            t1: p.dist(q),
            v: [key.0, key.1],
            off: None,
        });
        self.straight.insert(key, edge);
        Ok(Use {
            edge,
            fwd: a == key.0,
        })
    }

    /// The edge under an `ORIENTED_EDGE`, and whether it is used along its
    /// curve.
    fn oriented_edge(&mut self, id: u64, depth: u32) -> Result<(u32, bool)> {
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        match name {
            b"ORIENTED_EDGE" if depth < 4 => {
                for _ in 0..3 {
                    c.skip()?;
                }
                let inner = c.reference()?;
                let keep = c.boolean()?;
                let (edge, fwd) = self.oriented_edge(inner, depth + 1)?;
                Ok((edge, fwd == keep))
            }
            b"EDGE_CURVE" if depth > 0 => {
                let i = self.geo.file.position(id).unwrap_or(0);
                // The lowest bit holds the direction of the edge on its curve.
                if let Some(n) = self.slots.get(i, What::Edge) {
                    return Ok((n >> 1, n & 1 == 1));
                }
                let (edge, same) = self.edge(e).map_err(|x| x.entity(id))?;
                let n = self.edges.len() as u32;
                self.edges.push(edge);
                self.slots.set(i, What::Edge, n << 1 | same as u32);
                Ok((n, same))
            }
            _ => {
                let want = if depth == 0 { "ORIENTED_EDGE" } else { "an edge" };
                Err(self.geo.file.wrong(e, want))
            }
        }
    }

    fn edge(&mut self, e: Entity) -> Result<(EdgeIn, bool)> {
        let (_, mut c) = self.geo.file.record(e)?;
        c.skip()?;
        let a = self.vertex(c.reference()?, b"VERTEX_POINT")?;
        let b = self.vertex(c.reference()?, b"VERTEX_POINT")?;
        let CurveIn { curve, same } = self.geo.curve(c.reference()?)?;
        let along = c.boolean()? == same;
        self.edge_between(e, a, b, curve, along)
    }

    /// The edge from vertex `a` to vertex `b`, and whether it runs along its
    /// curve. `along` says so too, but for open curves the vertices know better.
    fn edge_between(
        &mut self,
        e: Entity,
        a: u32,
        b: u32,
        curve: Curve,
        along: bool,
    ) -> Result<(EdgeIn, bool)> {
        let (p, q) = (self.vertices[a as usize].p, self.vertices[b as usize].p);
        let gone = EdgeIn {
            id: e.id,
            shape: Shape::Gone,
            t0: 0.0,
            t1: 0.0,
            v: [a, b],
            off: None,
        };
        let (curve, t0, t1, same) = if let Curve::Nurbs(c) = &curve {
            let (p, q) = if along { (p, q) } else { (q, p) };
            let (lo, hi) = c.domain();
            if a == b && c.bbox(lo, hi).diagonal() < 1e-7 {
                return Ok((gone, true));
            }
            let (t0, t1) = self.stretch(e, c, p, q)?;
            (curve, t0, t1, along)
        } else if curve.period().is_some() {
            let (p, q) = if along { (p, q) } else { (q, p) };
            let t0 = curve.project(p, 0.0);
            let mut t1 = if a == b { t0 } else { curve.project(q, t0) };
            if t1 - t0 < 1e-12 {
                t1 = t0 + TAU;
            }
            (curve, t0, t1, along)
        } else {
            // The order of the vertices settles the direction. Files that
            // contradict themselves mean what the vertices say.
            let (t, u) = (curve.project(p, 0.0), curve.project(q, 0.0));
            if a == b {
                // Without the edge its loop would be lost, and with it a hole or
                // the end of a face.
                let m = "this edge starts and ends in the same vertex, but its curve does not close";
                return Err(self.error(e, ErrorKind::Value, m));
            }
            let (t0, t1) = (t.min(u), t.max(u));
            if !(t1 - t0).is_finite() {
                return Err(self.error(e, ErrorKind::Value, "this edge has no length"));
            }
            if p.dist(q) < 1e-9 || curve.eval(t0).dist(curve.eval(t1)) < 1e-9 {
                self.same.push([a, b]);
                return Ok((gone, true));
            }
            let (curve, t0, t1) = match curve {
                Curve::Line { o, d } => (Curve::Line { o: o + d * t0, d }, 0.0, t1 - t0),
                c => (c, t0, t1),
            };
            (curve, t0, t1, t < u)
        };
        let v = if same { [a, b] } else { [b, a] };
        let ends = if a == b && curve.period().is_some() {
            [curve.eval(t0); 2]
        } else {
            [curve.eval(t0), curve.eval(t1)]
        };
        for (v, p) in v.into_iter().zip(ends) {
            let v = &mut self.vertices[v as usize];
            v.gap = v.gap.max(v.p.dist(p));
        }
        Ok((
            EdgeIn {
                id: e.id,
                shape: Shape::Exact(curve),
                t0,
                t1,
                v,
                off: None,
            },
            same,
        ))
    }

    /// The part of a B-spline between two vertices.
    fn stretch(&self, e: Entity, c: &NurbsCurve, p: Point, q: Point) -> Result<(f64, f64)> {
        let (lo, hi) = c.domain();
        let (a, b) = (c.eval(lo), c.eval(hi));
        // Edges nearly always use the whole curve.
        if a.dist(p) < 1e-7 && b.dist(q) < 1e-7 {
            return Ok((lo, hi));
        }
        let near = |p: Point| match (a.dist(p) < 1e-7, b.dist(p) < 1e-7) {
            (true, _) => lo,
            (_, true) => hi,
            _ => c.project(p, None, (lo, hi)),
        };
        let (mut t0, mut t1) = (near(p), near(q));
        if a.dist(b) < 1e-6 {
            // Closed: an end of the edge may be either end of the curve.
            if t0 > hi - 1e-9 * (hi - lo) {
                t0 = lo;
            }
            if t1 <= t0 + 1e-9 * (hi - lo) {
                t1 = if t0 == lo || t1 <= lo + 1e-9 * (hi - lo) {
                    hi
                } else if c.is_closed() {
                    t1 + (hi - lo)
                } else {
                    let m = "this edge runs over the ends of a curve that has a corner there";
                    return Err(self.error(e, ErrorKind::Unsupported, m));
                };
            }
        }
        if t1 <= t0 {
            let m = "this edge runs against its curve or has no length";
            return Err(self.error(e, ErrorKind::Value, m));
        }
        Ok((t0, t1))
    }

    pub fn add_vertex(&mut self, p: Point) -> u32 {
        self.vertices.push(VertexIn {
            p,
            gap: 0.0,
            seam: false,
            pole: false,
        });
        self.vertices.len() as u32 - 1
    }

    pub fn add_edge(&mut self, e: EdgeIn) -> u32 {
        self.edges.push(e);
        self.edges.len() as u32 - 1
    }

    /// Splits an edge at vertices, given with their parameters in rising order.
    /// Returns the parts in the direction of the curve. Loops go on naming the
    /// old edge until [`Solid::expand`] puts the parts there.
    pub fn split_edge(&mut self, edge: u32, cuts: &[(f64, u32)]) -> Vec<u32> {
        let e = self.edges[edge as usize].clone();
        let Shape::Exact(curve) = &e.shape else {
            return vec![edge];
        };
        let mut stops = cuts.to_vec();
        if e.v[0] != NONE {
            stops.insert(0, (e.t0, e.v[0]));
            stops.push((e.t1, e.v[1]));
        } else if let Some(&(t, v)) = cuts.first() {
            stops.push((t + (e.t1 - e.t0), v));
        }
        let mut curves = Vec::with_capacity(stops.len());
        match curve {
            Curve::Nurbs(c) if stops.len() > 1 => {
                let at: Vec<f64> = stops.iter().map(|s| s.0).collect();
                slices(c, &at, &mut curves);
            }
            c => curves.extend(stops.windows(2).map(|w| (c.clone(), w[0].0, w[1].0))),
        }
        let mut out = Vec::with_capacity(stops.len());
        for (w, (curve, t0, t1)) in stops.windows(2).zip(curves) {
            let (a, b) = (w[0].1, w[1].1);
            out.push(self.add_edge(EdgeIn {
                id: e.id,
                shape: Shape::Exact(curve),
                t0,
                t1,
                v: [a, b],
                off: None,
            }));
        }
        self.parts.insert(edge, out.clone());
        out
    }

    /// Puts the parts of edges that have been split into loops.
    pub fn expand(&self, loops: &mut [Vec<Use>]) {
        if self.parts.is_empty() {
            return;
        }
        for l in loops {
            while l.iter().any(|u| self.parts.contains_key(&u.edge)) {
                let old = std::mem::take(l);
                for u in old {
                    let Some(parts) = self.parts.get(&u.edge) else {
                        l.push(u);
                        continue;
                    };
                    let at = l.len();
                    l.extend(parts.iter().map(|&edge| Use { edge, fwd: u.fwd }));
                    if !u.fwd {
                        l[at..].reverse();
                    }
                }
            }
        }
    }

    /// The area of a face as its loops tell it, which is negative when they run
    /// the wrong way round its normal.
    fn told_area(&self, f: &RawFace) -> Option<f64> {
        let SurfaceIn::Exact { surface, same } = &f.surface else {
            return None;
        };
        let mut face = FaceIn {
            id: f.id,
            surface: surface.clone(),
            sense: f.keep == *same,
            loops: f.loops.clone(),
            hollow: false,
        };
        self.cone(&mut face);
        let area = face_mass(&self.body(&[face]), FaceId(0)).area;
        (area.abs() > 1e-9).then_some(area)
    }

    /// Turns the loops of each shell where they run the wrong way round the
    /// normals of the faces. Systems that keep a mirrored part as the part and a
    /// mirror write that.
    fn turn_loops(&mut self, e: Entity) {
        if self.turn.odd {
            self.turn_odd_faces(e);
        }
        let (mut from, mut turned) = (0, false);
        for to in std::mem::take(&mut self.shells) {
            let shell = std::mem::replace(&mut from, to)..to;
            if self.backward(shell.clone()) {
                turned = true;
                for l in self.raw[shell].iter_mut().flat_map(|f| &mut f.loops) {
                    turn(l);
                }
            }
        }
        if turned {
            let m = "the loops of its faces ran the wrong way round and have been turned";
            self.notes.push(self.error(e, ErrorKind::Topology, m));
        }
    }

    /// Turns the loops of faces that run against those of their neighbours, if
    /// something proves that these are the wrong ones. OpenCASCADE writes that for
    /// every second rounding of a round rim.
    fn turn_odd_faces(&mut self, e: Entity) {
        let mut uses: Vec<Vec<(usize, bool)>> = vec![Vec::new(); self.edges.len()];
        for (i, f) in self.raw.iter().enumerate() {
            for u in f.loops.iter().flatten() {
                uses[u.edge as usize].push((i, u.fwd));
            }
        }
        // For each face its neighbours with the edge between them, and whether
        // one of the two has to be turned.
        let mut near: Vec<Vec<(usize, u32, bool)>> = vec![Vec::new(); self.raw.len()];
        for (edge, u) in uses.iter().enumerate() {
            if let &[(a, x), (b, y)] = &u[..]
                && a != b
            {
                near[a].push((b, edge as u32, x == y));
                near[b].push((a, edge as u32, x == y));
            }
        }
        let mut side: Vec<Option<bool>> = vec![None; self.raw.len()];
        let mut odd = Vec::new();
        for start in 0..side.len() {
            if side[start].is_some() {
                continue;
            }
            side[start] = Some(false);
            let (mut group, mut next) = (vec![start], 0);
            while let Some(&f) = group.get(next) {
                next += 1;
                for &(g, _, odd) in &near[f] {
                    let want = side[f].map(|s| s != odd);
                    if side[g].is_none() {
                        side[g] = want;
                        group.push(g);
                    } else if side[g] != want {
                        return;
                    }
                }
            }
            let (mut few, mut many): (Vec<_>, Vec<_>) =
                group.into_iter().partition(|&f| side[f] == Some(true));
            if few.len() > many.len() {
                std::mem::swap(&mut few, &mut many);
            }
            if few.is_empty() {
                continue;
            }
            let fewer = few.len() < many.len();
            let told = |f: usize, by_neighbours| self.is_turned(f, &near[f], by_neighbours);
            let all = |l: &[usize], by| l.iter().all(|&f| told(f, by) == Some(true));
            // A face on a ring or a ball says nothing about itself. It is the wrong one
            // where most faces run the other way, some of them are right by themselves,
            // and none is wrong. One against one proves nothing: a face whose normal and
            // loops are both the wrong way round is right by itself as well.
            let right = || {
                let mut said = many.iter().filter_map(|&f| told(f, false)).peekable();
                fewer && said.peek().is_some() && said.all(|turned| !turned)
            };
            if all(&few, fewer) || right() && few.iter().all(|&f| told(f, true) != Some(false)) {
                odd.extend(few);
            } else if all(&many, false) {
                odd.extend(many);
            } else {
                return;
            }
        }
        if odd.is_empty() {
            return;
        }
        for &f in &odd {
            self.raw[f].loops.iter_mut().for_each(|l| turn(l));
        }
        let m = format!(
            "the loops of {} of its faces ran against those of their neighbours and have been turned",
            odd.len()
        );
        self.notes.push(self.error(e, ErrorKind::Topology, m));
    }

    /// Whether the loops of a face run the wrong way round, `None` if nothing says
    /// so. The area of most faces shows that. A face that goes on smoothly in a
    /// neighbour has to lie on the other side of the edge between them.
    fn is_turned(
        &self,
        f: usize,
        near: &[(usize, u32, bool)],
        by_neighbours: bool,
    ) -> Option<bool> {
        let face = &self.raw[f];
        if simple(face) {
            return self.told_area(face).map(|area| area < 0.0);
        }
        let mut smooth = 0;
        for &(g, edge, odd) in near.iter().filter(|_| by_neighbours) {
            let EdgeIn { shape: Shape::Exact(c), t0, t1, .. } = &self.edges[edge as usize] else {
                continue;
            };
            let p = c.eval(0.5 * (t0 + t1));
            let (Some(m), Some(n)) = (outward(face, p), outward(&self.raw[g], p)) else {
                continue;
            };
            match m.dot(n) {
                d if d > 0.99 && odd => smooth += 1,
                d if d < -0.99 => return Some(false),
                _ => {}
            }
        }
        (smooth > 0).then_some(true)
    }

    fn backward(&mut self, shell: Range<usize>) -> bool {
        let faces = &self.raw[shell];
        let simple = |f: &&RawFace| simple(f);
        let size = |f: &&RawFace| f.loops.iter().map(Vec::len).sum::<usize>();
        // One face tells for the whole shell, because neighbours use an edge in
        // opposite directions. Only if it says that something is wrong it is
        // worth asking others.
        let first = faces.iter().filter(simple).min_by_key(size);
        match first.and_then(|f| self.told_area(f)) {
            Some(area) if area > 0.0 => false,
            Some(_) => {
                let votes = faces.iter().filter(simple).filter_map(|f| self.told_area(f));
                votes.map(f64::signum).sum::<f64>() < 0.0
            }
            None => {
                let free = |f: &RawFace| !matches!(f.surface, SurfaceIn::Exact { .. });
                self.doubt.all |= faces.iter().any(|f| free(f) && !f.loops.is_empty());
                self.doubt.all && self.turn.all
            }
        }
    }

    /// A body of some of the faces, as they are or turned over.
    fn part(&self, faces: &[FaceId], turned: bool) -> Body {
        let faces = faces.iter().map(|f| self.faces[f.0 as usize].clone());
        let mut faces: Vec<FaceIn> = faces.collect();
        if turned {
            faces.iter_mut().for_each(FaceIn::turn);
        }
        self.body(&faces)
    }

    /// For each shell the others that it lies in. Two shells that cross bound no solid.
    fn nest(
        &mut self,
        e: Entity,
        shells: &[Vec<FaceId>],
        outward: &[bool],
    ) -> Result<Vec<Vec<usize>>> {
        let mut inside = vec![Vec::new(); shells.len()];
        if shells.len() < 2 {
            return Ok(inside);
        }
        let unclear = |x: RelateError| {
            let m = format!("it is not clear how the shells of this solid lie in each other: {x}");
            self.error(e, ErrorKind::Topology, m)
        };
        let fill = |(s, &out): (&Vec<FaceId>, &bool)| self.part(s, !out);
        let fills: Vec<Body> = shells.iter().zip(outward).map(fill).collect();
        let group = Group::new(&fills[..]).map_err(unclear)?;
        let found = group.clashes(0.0).map_err(unclear)?;
        if let Some(x) = found.unclear.into_iter().next() {
            return Err(unclear(x.2));
        }
        let all = fills.iter().fold(Aabb::EMPTY, |all, b| all.union(b.bbox()));
        let all = all.grow(all.diagonal());
        // What is outside of a shell, up to a box around everything. A shell that lies
        // inside may touch it, but not overlap it.
        let mut outside: Vec<Option<Body>> = vec![None; shells.len()];
        let free = |b: &Body| b.faces().any(|f| f.1.surface.free().is_some());
        let tol = self.off.max(self.gap).max(TOL);
        let mut sampled = false;
        let mut holds = |a: usize, b: usize| {
            let (outer, inner) = (&fills[a], &fills[b]);
            // To prove that two free-form shells do not cross takes as many boxes as it
            // takes to fill the space between them. For a thin wall that is a minute.
            if free(outer) && free(inner) {
                sampled = true;
                let out = |p: Point| contains(outer, p, tol) == Side::Out;
                let within = |p: Point| contains(inner, p, tol) == Side::In;
                return Ok(!points(inner).any(out) && !points(outer).any(within));
            }
            let outside = outside[a].get_or_insert_with(|| {
                let mut rest = block_between(all.min, all.max);
                rest.append(&self.part(&shells[a], outward[a]));
                rest
            });
            clash(outside, inner).map(|x| x != Clash::Overlap).map_err(unclear)
        };
        for x in found.pairs.iter().filter(|x| x.distance.clash == Clash::Overlap) {
            let size = |i: usize| fills[i].bbox().diagonal();
            let (a, b) = if size(x.a) < size(x.b) { (x.b, x.a) } else { (x.a, x.b) };
            if holds(a, b)? {
                inside[b].push(a);
            } else if holds(b, a)? {
                inside[a].push(b);
            } else {
                let m = "two shells of this solid cross each other";
                return Err(self.error(e, ErrorKind::Topology, m));
            }
        }
        if sampled {
            let m = "a hollow and the shell around it are free-form; that they do not cross was \
                     checked at their vertices, edges and faces, but not everywhere";
            self.notes.push(self.error(e, ErrorKind::Topology, m));
        }
        Ok(inside)
    }

    /// Finds out which shells are hollows, and turns those that are inside out.
    fn settle_shells(&mut self, e: Entity, body: Body) -> Result<Body> {
        let shells = body.shells();
        let outward = |s: &Vec<FaceId>| {
            faces_outward(&body, s).unwrap_or_else(|| volume(&self.part(s, false)) > 0.0)
        };
        let outward: Vec<bool> = shells.iter().map(outward).collect();
        let inside = self.nest(e, &shells, &outward)?;
        let hollow = |s: &Vec<FaceId>| self.faces[s[0].0 as usize].hollow;
        let mut hollow: Vec<bool> = shells.iter().map(hollow).collect();
        // The shell around all others is the outer one, whatever the file says.
        // OpenCASCADE mixes them up in a mirrored part.
        let mut outer = (0..shells.len()).filter(|&i| !hollow[i]);
        if let (Some(i), None) = (outer.next(), outer.next())
            && let [around] = inside[i][..]
        {
            hollow.swap(i, around);
            let m = "a hollow and the shell around it had changed places";
            self.notes.push(self.error(e, ErrorKind::Topology, m));
        }
        let mut turned = Vec::new();
        for (i, shell) in shells.iter().enumerate() {
            let depth = inside[i].len();
            let within = depth % 2 == 1;
            // A shell that is not called a hollow has to show it by its normals. If those
            // of the shell around everything are wrong, all of them may be.
            let first = inside[i].iter().find(|&&x| inside[x].is_empty());
            let same = first.is_none_or(|&x| outward[x] == outward[i]);
            let m = match hollow[i] {
                true if depth == 0 => "a hollow of this solid lies outside of it",
                true if !within => "a hollow of this solid lies inside another one",
                false if same == within => {
                    "a shell lies inside another one, and its normals do not say that it is a hollow"
                }
                _ => {
                    if outward[i] == within {
                        turned.push(shell);
                    }
                    continue;
                }
            };
            return Err(self.error(e, ErrorKind::Topology, m));
        }
        if turned.is_empty() {
            return Ok(body);
        }
        for f in turned.into_iter().flatten() {
            self.faces[f.0 as usize].turn();
        }
        let m = "a shell was inside out and has been turned over";
        self.notes.push(self.error(e, ErrorKind::Topology, m));
        Ok(self.body(&self.faces))
    }

    /// Looks for signs that a finished body bounds everything but the solid.
    fn judge(&self, e: Entity, body: &Body) -> Result<()> {
        let round = |s: &Surface| matches!(s, Surface::Sphere { .. } | Surface::Torus { .. });
        let free = |f: &Face| f.surface.free().is_some();
        if self.doubt.all {
            let faces = body.faces().filter(|f| !round(&f.1.surface));
            let faces = faces.filter(|f| !f.1.loops.is_empty());
            let best = faces.min_by_key(|f| (free(f.1), f.1.fins().count()));
            if best.is_some_and(|f| face_mass(body, f.0).area < 0.0) {
                let m = "the loops of its faces run the wrong way round";
                return Err(self.error(e, ErrorKind::Topology, m));
            }
        }
        // For free-form faces the volume takes longer than reading them. It has to be known
        // where one reaches out much further than all edges, as with one wrong number in
        // the file: such a face may go through the others.
        let edges = body.edges().fold(Aabb::EMPTY, |all, e| all.union(e.1.geom.bbox));
        let around = edges.grow(edges.diagonal());
        let inside = |x: Aabb| around.contains(x.min) && around.contains(x.max);
        let far = |(id, f): (FaceId, &Face)| {
            let net = f.surface.free().map(|s| s.surface().bbox(s.border().0, s.border().1));
            net.is_some_and(|x| !inside(x)) && !inside(body.face_bbox(id))
        };
        let known = body.faces().any(|f| free(f.1)) && (edges.is_empty() || !body.faces().any(far));
        if !known && volume(body) <= 0.0 {
            let m = "its faces bound a negative volume";
            return Err(self.error(e, ErrorKind::Topology, m));
        }
        Ok(())
    }

    /// Finds pairs of edges that each go all the way around one circle, between the
    /// same two vertices. These lie so close together that the angle does not show
    /// which edge is the whole circle and which has no length. It makes no difference,
    /// so the first one goes.
    fn drop_second_turns(&mut self) {
        let full = |e: &EdgeIn| {
            let Shape::Exact(c) = &e.shape else { return false };
            c.period().is_some() && e.v[0] != e.v[1] && e.t1 - e.t0 > TAU - 1e-6
        };
        let mut around: HashMap<[u32; 2], Vec<usize>> = HashMap::new();
        for (i, e) in self.edges.iter().enumerate().filter(|(_, e)| full(e)) {
            around.entry([e.v[0].min(e.v[1]), e.v[0].max(e.v[1])]).or_default().push(i);
        }
        for (v, list) in around {
            let [i, j] = list[..] else { continue };
            let (Shape::Exact(a), Shape::Exact(b)) = (&self.edges[i].shape, &self.edges[j].shape)
            else {
                continue;
            };
            let near = |t: f64| {
                let p = a.eval(t);
                b.eval(b.project(p, 0.0)).dist(p) < 10.0 * ROUNDING
            };
            if [1.0, 3.0, 5.0].into_iter().all(near) {
                self.edges[i].shape = Shape::Gone;
                self.same.push(v);
            }
        }
    }

    /// Makes one vertex of those that lie in the same place, and takes edges without
    /// length out of the loops.
    fn join_vertices(&mut self) {
        if self.same.is_empty() {
            return;
        }
        let mut up: Vec<u32> = (0..self.vertices.len() as u32).collect();
        fn find(up: &mut [u32], mut i: u32) -> u32 {
            while up[i as usize] != i {
                up[i as usize] = up[up[i as usize] as usize];
                i = up[i as usize];
            }
            i
        }
        for [a, b] in std::mem::take(&mut self.same) {
            let (a, b) = (find(&mut up, a), find(&mut up, b));
            let gap = self.vertices[a as usize].p.dist(self.vertices[b as usize].p);
            let kept = &mut self.vertices[a.min(b) as usize];
            kept.gap = kept.gap.max(gap);
            up[a.max(b) as usize] = a.min(b);
        }
        for v in self.edges.iter_mut().flat_map(|e| &mut e.v).filter(|v| **v != NONE) {
            *v = find(&mut up, *v);
        }
        for f in &mut self.raw {
            for l in &mut f.loops {
                l.retain(|u| !matches!(self.edges[u.edge as usize].shape, Shape::Gone));
            }
            f.loops.retain(|l| !l.is_empty());
        }
    }

    /// Makes one vertex of two where a loop runs into the one and out of the other. They
    /// may be `loose` apart.
    fn join_corners(&mut self, loose: f64) -> Result<()> {
        for f in &self.raw {
            for l in &f.loops {
                for (i, u) in l.iter().enumerate() {
                    let next = l[(i + 1) % l.len()];
                    let a = self.edges[u.edge as usize].v[u.fwd as usize];
                    let b = self.edges[next.edge as usize].v[!next.fwd as usize];
                    if a == b || a == NONE || b == NONE {
                        continue;
                    }
                    let gap = self.vertices[a as usize].p.dist(self.vertices[b as usize].p);
                    if gap.is_nan() || gap > loose {
                        let m = "the edges of a loop of this face do not follow each other";
                        return Err(self.at(f.id, m));
                    }
                    self.same.push([a, b]);
                }
            }
        }
        self.join_vertices();
        Ok(())
    }

    fn finish(&mut self, e: Entity) -> Result<Body> {
        let size = Aabb::from_points(self.vertices.iter().map(|v| v.p)).diagonal();
        let stated = self.geo.accuracy.min(FAR_STATED * size);
        self.most = MAX_GAP.max(FAR_EDGE * size).max(stated);
        let loose = MAX_GAP.max(FAR_VERTEX * size);
        self.drop_second_turns();
        self.join_vertices();
        self.join_corners(loose)?;
        self.turn_loops(e);
        for i in 0..self.edges.len() as u32 {
            self.split_corners(i);
        }
        for f in std::mem::take(&mut self.raw) {
            let id = f.id;
            self.settle_face(f).map_err(|x| x.entity(id))?;
            self.from.resize(self.faces.len(), id);
        }
        let mut faces = std::mem::take(&mut self.faces);
        faces.iter_mut().for_each(|f| self.expand(&mut f.loops));
        self.faces = faces;
        self.pair_uses(e)?;
        self.vertices_to_poles(loose);
        let lone = self.join_and_free();
        self.split_at_poles();
        self.settle_edges(&lone, loose)?;
        let mut faces = std::mem::take(&mut self.faces);
        faces.iter_mut().for_each(|f| self.cone(f));
        self.faces = faces;
        let mut body = self.body(&self.faces);
        // An open list of faces or a shell that is inside out would mislead
        // everything that comes later.
        if self.faces.is_empty() {
            return Err(self.error(e, ErrorKind::Topology, "this solid has no faces"));
        }
        let endless = |f: &&FaceIn| f.loops.is_empty() && !f.surface.is_closed();
        if let Some(f) = self.faces.iter().find(endless) {
            return Err(self.at(f.id, "nothing says where this face ends"));
        }
        let (changed, odd) = self.settle_sides(e, &body)?;
        if changed {
            body = self.body(&self.faces);
        }
        body = self.settle_shells(e, body)?;
        // The loops of these faces explain nothing, for example where they touch
        // themselves. Only the whole solid shows whether something is wrong.
        if let Some(&id) = odd.first()
            && (self.faces.len() > MAX_AUDIT
                || verify(&body).is_err()
                || audit_body(&body).is_err())
        {
            let m = "the loops of this face and its normal contradict each other";
            return Err(self.at(id, m));
        }
        self.judge(e, &body)?;
        self.off = body.edges().map(|(_, e)| e.geom.gap).fold(self.off, f64::max);
        // An edge was looked at in a few places before, and may be a little further off
        // between them, but not much.
        if self.off > 1.5 * self.most {
            let m = format!("an edge lies {:.3} mm away from its face", self.off);
            return Err(self.error(e, ErrorKind::Topology, m));
        }
        Ok(body)
    }

    /// Whether the loops of a face can bound it, as it is or with the other normal.
    fn bounded(&self, face: &FaceIn, turned: bool) -> bool {
        let sense = face.sense != turned;
        self.body(&[FaceIn { sense, ..face.clone() }]).chart(FaceId(0)).bounded()
    }

    /// Finds faces whose loops contradict their normals, and turns the one that is wrong
    /// where something proves which one it is. Returns whether a face has changed, and
    /// the instances of the faces that nothing explains.
    fn settle_sides(&mut self, e: Entity, body: &Body) -> Result<(bool, Vec<u64>)> {
        let ids: Vec<FaceId> = body.faces().map(|f| f.0).collect();
        let mut bad: Vec<bool> = ids.iter().map(|&f| !body.chart(f).bounded()).collect();
        if !bad.contains(&true) {
            return Ok((false, Vec::new()));
        }
        let mut uses = vec![[usize::MAX; 2]; self.edges.len()];
        for (i, f) in self.faces.iter().enumerate() {
            for u in f.loops.iter().flatten() {
                uses[u.edge as usize][u.fwd as usize] = i;
            }
        }
        // On a closed surface both sides of the loops are a face, so such a face proves
        // nothing by itself.
        let open: Vec<bool> = self.faces.iter().map(|f| !f.surface.is_closed()).collect();
        let mut todo: Vec<usize> = (0..bad.len()).filter(|&f| open[f] && !bad[f]).collect();
        let mut sure = vec![false; bad.len()];
        let (mut turned, mut rings) = (vec![false; bad.len()], 0);
        for round in 0..2 {
            // A loop that a face proves is right in the face on its other side, and with it
            // all loops there, if they agree with each other. Where they do not agree with
            // the normal, the normal is wrong.
            todo.iter().for_each(|&f| sure[f] = true);
            while let Some(f) = todo.pop() {
                let near: Vec<usize> = self.near(f, &uses).collect();
                for g in near {
                    if sure[g] || bad[g] && !self.bounded(&self.faces[g], true) {
                        continue;
                    }
                    if bad[g] {
                        self.faces[g].sense ^= true;
                        (bad[g], turned[g]) = (false, true);
                    }
                    sure[g] = true;
                    todo.push(g);
                }
            }
            if round == 1 {
                break;
            }
            // Vertices say which way other edges run, but nothing does for a closed one.
            // It is wrong when both faces are right with it turned, and when turning the
            // normal instead would not help. Every try goes over a face again, so the
            // number of them has an end.
            let mut tries = 1000;
            for f in (0..bad.len()).filter(|&f| open[f]) {
                for l in 0..self.faces[f].loops.len() {
                    let [u] = self.faces[f].loops[l][..] else { continue };
                    let [a, b] = uses[u.edge as usize];
                    let g = if a == f { b } else { a };
                    if !bad[f] || g == f || tries == 0 {
                        continue;
                    }
                    tries -= 1;
                    let unclear = !bad[g] && self.bounded(&self.faces[f], true);
                    self.turn_ring([f, g], u.edge);
                    if !unclear && [f, g].iter().all(|&f| self.bounded(&self.faces[f], false)) {
                        (bad[f], bad[g]) = (false, false);
                        rings += 1;
                        todo.push(f);
                    } else {
                        self.turn_ring([f, g], u.edge);
                    }
                }
            }
        }
        for shell in body.shells() {
            let faces = || shell.iter().map(|f| f.0 as usize);
            let wrong = faces().filter(|&f| turned[f]).count();
            let right = faces().filter(|&f| sure[f] && open[f] && !turned[f]).count();
            // No face of the shell is right, or most normals were wrong. Then it is more
            // likely that all loops are. That comes to the same solid, unless there is a
            // face on a closed surface. But if that is the reason, no normal is wrong once
            // the loops have been turned.
            let none = faces().any(|f| bad[f]) && !faces().any(|f| sure[f]);
            let most = wrong > right && !faces().all(|f| open[f]);
            if none || most || self.turn.all && wrong > 0 {
                self.doubt.all = true;
                let m = "the loops of its faces run the wrong way round";
                return Err(self.error(e, ErrorKind::Topology, m));
            }
        }
        let normals = turned.iter().filter(|t| **t).count();
        for (n, what) in [
            (normals, "of its faces had a normal against their loops, which has been turned"),
            (rings, "of its closed edges ran against their curves and have been turned"),
        ] {
            if n > 0 {
                self.notes.push(self.error(e, ErrorKind::Topology, format!("{n} {what}")));
            }
        }
        let odd = bad.iter().zip(&self.faces).filter(|(bad, _)| **bad).map(|(_, f)| f.id);
        Ok((normals + rings > 0, odd.collect()))
    }

    /// The faces across the edges of a face.
    fn near<'a>(&'a self, f: usize, uses: &'a [[usize; 2]]) -> impl Iterator<Item = usize> + 'a {
        let edges = self.faces[f].loops.iter().flatten();
        edges.flat_map(move |u| uses[u.edge as usize]).filter(move |&g| g != f)
    }

    /// Turns the uses of a closed edge that is a whole loop of two faces.
    fn turn_ring(&mut self, faces: [usize; 2], edge: u32) {
        for f in faces {
            let loops = self.faces[f].loops.iter_mut();
            loops.filter(|l| l.len() == 1 && l[0].edge == edge).for_each(|l| turn(l));
        }
    }

    /// Gives an edge a vertex at each corner of its curve.
    fn split_corners(&mut self, edge: u32) {
        let e = &self.edges[edge as usize];
        let Shape::Exact(Curve::Nurbs(c)) = &e.shape else {
            return;
        };
        let (t0, t1) = (e.t0, e.t1);
        let (lo, hi) = c.domain();
        let turns = if t1 > hi { 2 } else { 1 };
        let mut cuts: Vec<(f64, Point)> = Vec::new();
        for t in c.corners() {
            for k in 0..turns {
                let t = t + k as f64 * (hi - lo);
                let p = c.eval(t);
                let clear = c.eval(t0).dist(p).min(c.eval(t1).dist(p)) > 1e-7;
                if t > t0 && t < t1 && clear {
                    cuts.push((t, p));
                }
            }
        }
        if cuts.is_empty() {
            return;
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let cuts: Vec<(f64, u32)> = cuts
            .into_iter()
            .map(|(t, p)| (t, self.add_vertex(p)))
            .collect();
        self.split_edge(edge, &cuts);
    }

    /// Makes the surface of a face, and several faces where it has creases.
    fn settle_face(&mut self, mut f: RawFace) -> Result<()> {
        self.expand(&mut f.loops);
        let seam = self.remove_seams(&mut f.loops);
        let Some(at) = self.geo.file.get(f.id) else {
            return Err(self.at(f.id, "this face does not exist"));
        };
        // One pair of uses makes a seam. Where a loop has nothing but more uses of such
        // edges, it bounds nothing, and nobody can say what the face is.
        let gone = |u: &Use| matches!(self.edges[u.edge as usize].shape, Shape::Gone);
        if f.loops.iter().any(|l| l.iter().all(gone)) {
            let m = "the boundary of this face uses its seams more than twice";
            return Err(self.error(at, ErrorKind::Topology, m));
        }
        let patch = match f.surface {
            SurfaceIn::Exact { surface, same } => {
                let face = FaceIn {
                    id: f.id,
                    surface,
                    sense: f.keep == same,
                    loops: f.loops,
                    hollow: f.hollow,
                };
                let tips = tips(&face.surface).filter(|_| {
                    !self.bounded(&face, false) && !self.bounded(&face, true)
                });
                let Some(s) = tips else {
                    self.faces.push(face);
                    return Ok(());
                };
                (f.keep, f.loops) = (face.sense, face.loops);
                Arc::new(s.patch(&[]).map_err(|m| self.error(at, ErrorKind::Value, m.to_string()))?)
            }
            SurfaceIn::Patch(s) => match self.smooth.get(&(Arc::as_ptr(&s), seam)) {
                Some(surface) => {
                    self.faces.push(FaceIn {
                        id: f.id,
                        surface: surface.clone(),
                        sense: f.keep,
                        loops: f.loops,
                        hollow: f.hollow,
                    });
                    return Ok(());
                }
                None => s,
            },
            SurfaceIn::Swept(s) => {
                let points = self.points(&f.loops);
                let made = s.patch(&points).map_err(|m| match m {
                    NurbsError::EmptyDomain => {
                        let m = "nothing says where this swept surface ends";
                        self.error(at, ErrorKind::Value, m)
                    }
                    m => self.error(at, ErrorKind::Value, m.to_string()),
                })?;
                if points.is_empty() && s.runs_back(&made) {
                    let m = "the profile of this surface runs back on itself";
                    return Err(self.error(at, ErrorKind::Value, m));
                }
                Arc::new(made)
            }
        };
        let faces = if let Some(p) = plane_of(&patch) {
            vec![(p, f.loops)]
        } else {
            // With a seam between them the ends have to meet, even if the file
            // is not very exact.
            let gap = if seam { 0.1 * MAX_GAP } else { ROUNDING };
            let whole = tidy(NurbsSurface::clone(&patch), gap);
            let made = match Surface::nurbs(&whole) {
                Ok(s) => {
                    self.smooth.insert((Arc::as_ptr(&patch), seam), s.clone());
                    Ok(vec![(s, f.loops)])
                }
                Err(_) => self.smooth_faces(whole, f.keep, f.loops, f.id),
            };
            made.map_err(|m| match m {
                Trouble::Surface(m) => self.error(at, ErrorKind::Value, m.to_string()),
                Trouble::Off(edge, d) => self.too_far(edge, d),
                Trouble::Boundary => {
                    let m = "the boundary of this face does not close on its surface";
                    self.error(at, ErrorKind::Topology, m)
                }
            })?
        };
        self.faces
            .extend(faces.into_iter().map(|(surface, loops)| FaceIn {
                id: f.id,
                surface,
                sense: f.keep,
                loops,
                hollow: f.hollow,
            }));
        Ok(())
    }

    fn too_far(&self, edge: u32, d: f64) -> StepError {
        let m = format!("this edge lies {d:.3} mm away from the surface of its face");
        self.at(self.edges[edge as usize].id, m)
    }

    fn at(&self, id: u64, m: impl Into<String>) -> StepError {
        match self.geo.get(id) {
            Ok(e) => self.error(e, ErrorKind::Topology, m).entity(id),
            Err(e) => e,
        }
    }

    /// Points all along the edges of some loops.
    fn points(&self, loops: &[Vec<Use>]) -> Vec<Point> {
        let (mut out, mut ts) = (Vec::new(), Vec::new());
        for u in loops.iter().flatten() {
            let e = &self.edges[u.edge as usize];
            if let Shape::Exact(c) = &e.shape {
                ts.clear();
                params(c, e.t0, e.t1, &mut ts);
                out.extend(ts.iter().map(|&t| c.eval(t)));
            }
        }
        out
    }

    /// For each loop the number of the region of the surface that it bounds.
    pub fn regions(&self, s: &Surface, sense: bool, loops: &[Vec<Use>]) -> Option<Vec<u32>> {
        let f = FaceIn {
            id: 0,
            surface: s.clone(),
            sense,
            loops: loops.to_vec(),
            hollow: false,
        };
        let b = self.body(&[f]);
        Some(b.chart(FaceId(0)).regions()?.to_vec())
    }

    /// Takes away edges that a face uses twice, once in each direction. The
    /// loops on both sides of such an edge become one, or one loop falls into
    /// two.
    fn remove_seams(&mut self, loops: &mut Vec<Vec<Use>>) -> bool {
        if loops.len() == 1 && loops[0].len() < 2 {
            return false;
        }
        // The uses in a row, each with the ones before and after it in its loop.
        let uses: Vec<Use> = loops.iter().flatten().copied().collect();
        let (mut before, mut after) = (vec![0; uses.len()], vec![0; uses.len()]);
        let mut from = 0;
        for l in loops.iter() {
            for k in 0..l.len() {
                let (a, b) = (from + k, from + (k + 1) % l.len());
                (after[a], before[b]) = (b, a);
            }
            from += l.len();
        }
        // Pairs of uses, found by sorting.
        let mut order: Vec<usize> = (0..uses.len()).collect();
        order.sort_unstable_by_key(|&i| (uses[i].edge, uses[i].fwd, i));
        let mut gone = vec![false; uses.len()];
        let mut any = false;
        for w in order.windows(2) {
            let (x, y) = (w[0], w[1]);
            if uses[x].edge != uses[y].edge || uses[x].fwd == uses[y].fwd {
                continue;
            }
            any = true;
            (gone[x], gone[y]) = (true, true);
            // What came before one use now leads to what came after the other.
            let (a, b) = (before[x], before[y]);
            after.swap(a, b);
            (before[after[a]], before[after[b]]) = (a, b);
            for i in [x, y] {
                let (a, b) = (before[i], after[i]);
                (after[a], before[b]) = (b, a);
            }
            let e = &mut self.edges[uses[x].edge as usize];
            e.shape = Shape::Gone;
            for v in e.v {
                self.vertices[v as usize].seam = true;
            }
        }
        if !any {
            return false;
        }
        loops.clear();
        for start in 0..uses.len() {
            let (mut l, mut i) = (Vec::new(), start);
            while !std::mem::replace(&mut gone[i], true) {
                l.push(uses[i]);
                i = after[i];
            }
            loops.push(l);
        }
        loops.retain(|l| !l.is_empty());
        true
    }

    /// Checks that each edge has two faces. Where more faces meet, the edge is
    /// doubled so that each copy bounds one wedge of material.
    fn pair_uses(&mut self, e: Entity) -> Result<()> {
        let mut uses: Vec<[u32; 2]> = vec![[0; 2]; self.edges.len()];
        for u in self.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
            uses[u.edge as usize][u.fwd as usize] += 1;
        }
        let open = uses.iter().filter(|u| u[0] + u[1] == 1).count();
        if open > 0 {
            let m = format!("the faces do not close: {open} edges belong to one face only");
            return Err(self.error(e, ErrorKind::Topology, m));
        }
        if let Some(i) = uses.iter().position(|u| u[0] != u[1]) {
            self.doubt.odd = true;
            let m = "the faces at this edge do not agree about which side is outside";
            return Err(self
                .error(e, ErrorKind::Topology, m)
                .entity(self.edges[i].id));
        }
        for i in 0..uses.len() {
            if uses[i][0] > 1 {
                self.split_uses(i as u32);
            }
        }
        Ok(())
    }

    fn split_uses(&mut self, edge: u32) {
        let e = self.edges[edge as usize].clone();
        let t = e.t0 + 0.4831 * (e.t1 - e.t0);
        let Shape::Exact(c) = &e.shape else { return };
        let (p, d) = c.d1(t);
        let d = d.unit();
        let x = d.any_perp();
        let y = d.cross(x);
        // Angle about the edge at which each face leaves it.
        let mut around: Vec<(f64, bool, usize, usize, usize)> = Vec::new();
        for (i, f) in self.faces.iter().enumerate() {
            for (j, l) in f.loops.iter().enumerate() {
                for (k, u) in l.iter().enumerate().filter(|(_, u)| u.edge == edge) {
                    let n = f.surface.normal(p);
                    let n = if f.sense == u.fwd { n } else { -n };
                    let into = n.cross(d);
                    around.push((atan2(into.dot(y), into.dot(x)), u.fwd, i, j, k));
                }
            }
        }
        around.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // Turning about the curve, material starts at a face that uses the edge
        // backwards and ends at the next one, which uses it forwards.
        let n = around.len();
        let mut first = true;
        for i in 0..n {
            let (a, b) = (around[i], around[(i + 1) % n]);
            if a.1 || !b.1 {
                continue;
            }
            if !std::mem::replace(&mut first, false) {
                let copy = self.edges.len() as u32;
                self.edges.push(e.clone());
                for u in [a, b] {
                    self.faces[u.2].loops[u.3][u.4].edge = copy;
                }
            }
        }
    }

    /// Joins two edges on the same curve at a vertex that only a seam needed,
    /// and turns closed edges with a vertex of their own into rings.
    fn join_and_free(&mut self) -> Lone {
        let mut ends: Vec<[u32; 2]> = vec![[NONE; 2]; self.vertices.len()];
        let mut count = vec![0u32; self.vertices.len()];
        let mut used = vec![false; self.edges.len()];
        for u in self.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
            used[u.edge as usize] = true;
        }
        for (i, e) in self.edges.iter().enumerate().filter(|(i, _)| used[*i]) {
            for v in e.v.into_iter().filter(|&v| v != NONE) {
                let n = &mut count[v as usize];
                if *n < 2 {
                    ends[v as usize][*n as usize] = i as u32;
                }
                *n += 1;
            }
        }
        let mut dropped = vec![false; self.edges.len()];
        for v in 0..self.vertices.len() {
            let [a, b] = ends[v];
            if count[v] != 2 || a == b || !self.vertices[v].seam || self.vertices[v].pole {
                continue;
            }
            if self.join(v as u32, a, b) {
                dropped[b as usize] = true;
                // The far end of `b` now belongs to `a`.
                for w in self.edges[a as usize].v {
                    for x in &mut ends[w as usize] {
                        if *x == b {
                            *x = a;
                        }
                    }
                }
            }
        }
        if dropped.contains(&true) {
            for l in self.faces.iter_mut().flat_map(|f| f.loops.iter_mut()) {
                l.retain(|u| !dropped[u.edge as usize]);
            }
        }
        let mut lone = vec![false; self.edges.len()];
        for (i, e) in self.edges.iter_mut().enumerate() {
            let v = e.v[0];
            let closed = v != NONE && v == e.v[1] && !self.vertices[v as usize].pole;
            if used[i] && !dropped[i] && closed && count[v as usize] == 2 {
                let Shape::Exact(c) = &e.shape else { continue };
                lone[i] = true;
                if let Some(period) = c.period() {
                    let start = if matches!(c, Curve::Nurbs(_)) {
                        c.domain().0
                    } else {
                        0.0
                    };
                    (e.t0, e.t1) = (start, start + period);
                    e.v = [NONE; 2];
                }
            }
        }
        lone
    }

    /// Lengthens edge `a` over edge `b` across vertex `v`, if both lie on one
    /// curve.
    fn join(&mut self, v: u32, a: u32, b: u32) -> bool {
        let (ea, eb) = (&self.edges[a as usize], &self.edges[b as usize]);
        let (Shape::Exact(ca), Shape::Exact(cb)) = (&ea.shape, &eb.shape) else {
            return false;
        };
        let near = |p: Point, q: Point| p.dist(q) < 1e-7;
        let axes = |x: Vec3, y: Vec3| x.cross(y).norm() < 1e-9;
        let same = match (ca, cb) {
            (Curve::Line { d, .. }, Curve::Line { d: g, .. }) => axes(*d, *g),
            (Curve::Circle { f, r }, Curve::Circle { f: g, r: q }) => {
                near(f.o, g.o) && axes(f.z, g.z) && (r - q).abs() < 1e-7
            }
            (Curve::Ellipse { f, a, b }, Curve::Ellipse { f: g, a: c, b: d }) => {
                near(f.o, g.o)
                    && axes(f.z, g.z)
                    && axes(f.x, g.x)
                    && (a - c).abs() + (b - d).abs() < 1e-7
            }
            _ => false,
        };
        let len = eb.t1 - eb.t0;
        let far = if eb.v[0] == v { eb.v[1] } else { eb.v[0] };
        if !same || ca.period().is_some_and(|p| ea.t1 - ea.t0 + len > p + 1e-6) {
            return false;
        }
        let e = &mut self.edges[a as usize];
        if e.v[1] == v {
            e.t1 += len;
            e.v[1] = far;
        } else {
            e.t0 -= len;
            e.v[0] = far;
        }
        true
    }

    /// Makes every edge on a free-form surface and every edge with a B-spline
    /// lie on both of its faces, and measures how far off the others are. No vertex may
    /// be further than `loose` from the end of an edge.
    fn settle_edges(&mut self, lone: &Lone, loose: f64) -> Result<()> {
        // An edge that is worked out anew moves no face, as little as a vertex does.
        let most = [self.most, loose.min(10.0 * self.most).max(self.most)];
        let free = |s: &Surface| s.free().is_some();
        let mut faces = vec![[NONE; 2]; self.edges.len()];
        for (i, f) in self.faces.iter().enumerate() {
            for u in f.loops.iter().flatten() {
                faces[u.edge as usize][u.fwd as usize] = i as u32;
            }
        }
        for (i, f) in faces.into_iter().enumerate() {
            if f.contains(&NONE) {
                continue;
            }
            let sides = f.map(|f| &self.faces[f as usize].surface);
            let e = &self.edges[i];
            let Shape::Exact(c) = &e.shape else { continue };
            let mut v = e.v;
            let end = |v: u32| self.vertices.get(v as usize).map(|v| v.p);
            let tip = |v: u32, t: [f64; 2]| {
                let p = end(v)?;
                sides.iter().find_map(|s| pole_at(s, c, t, p, loose))
            };
            let tips = [tip(v[0], [e.t0, e.t1]), tip(v[1], [e.t1, e.t0])];
            if !matches!(c, Curve::Nurbs(_)) && !sides.iter().any(|s| free(s)) && tips == [None; 2]
            {
                let off = distance(c, e.t0, e.t1, sides, f64::INFINITY);
                if off.is_nan() || off > self.most {
                    return Err(self.too_far(i as u32, off));
                }
                self.off = self.off.max(off);
                self.ends_meet(i as u32, off, loose)?;
                continue;
            }
            // The ends of a spline may meet at an angle although the curve that
            // it stands for is smooth there.
            let open = lone.get(i) == Some(&true) && v[0] != NONE && tips == [None; 2];
            let ring = open.then(|| settle(c, e.t0, e.t1, sides, [None; 2], most));
            let ring = ring
                .and_then(|x| x.ok())
                .filter(|x| x.curve.period().is_some());
            let got = if let Some(x) = ring {
                v = [NONE; 2];
                Ok(x)
            } else {
                settle(c, e.t0, e.t1, sides, v.map(end), most)
            };
            let mut new = got.map_err(|d| self.too_far(i as u32, d))?;
            if v[0] != NONE
                && let Some(x) = pinned(&new.curve, new.t0, new.t1, tips)
            {
                new = Settled {
                    off: x.off.max(new.off),
                    ..x
                };
            }
            self.off = self.off.max(new.off);
            let e = &mut self.edges[i];
            (e.shape, e.t0, e.t1, e.v) = (Shape::Exact(new.curve), new.t0, new.t1, v);
            e.off = Some(new.off);
            self.ends_meet(i as u32, new.off, loose)?;
        }
        Ok(())
    }

    /// Notes how far the vertices of an edge are from its ends. `off` is its distance
    /// from its faces.
    fn ends_meet(&mut self, edge: u32, off: f64, loose: f64) -> Result<()> {
        let e = &self.edges[edge as usize];
        let Shape::Exact(c) = &e.shape else { return Ok(()) };
        for (v, t) in e.v.into_iter().zip([e.t0, e.t1]).filter(|x| x.0 != NONE) {
            let v = &mut self.vertices[v as usize];
            let gap = v.p.dist(c.eval(t));
            if gap.is_nan() || gap > loose {
                let m = format!("a vertex of this edge lies {gap:.3} mm away from its end");
                return Err(self.at(e.id, m));
            }
            v.gap = v.gap.max(gap).max(off);
            self.gap = self.gap.max(gap);
        }
        Ok(())
    }

    /// Moves the vertices that lie in a pole of a face to the very pole. No vertex may
    /// move further than `loose`.
    fn vertices_to_poles(&mut self, loose: f64) {
        for f in &self.faces {
            for u in f.loops.iter().flatten() {
                let e = &self.edges[u.edge as usize];
                let Shape::Exact(c) = &e.shape else { continue };
                for (v, t) in e.v.into_iter().zip([[e.t0, e.t1], [e.t1, e.t0]]) {
                    let Some(at) = self.vertices.get_mut(v as usize) else { continue };
                    if !at.pole
                        && let Some(p) = pole_at(&f.surface, c, t, at.p, loose)
                    {
                        at.gap = at.gap.max(at.p.dist(p));
                        (at.p, at.pole) = (p, true);
                    }
                }
            }
        }
    }

    /// Gives edges that pass over a pole of their face a vertex there. A curve has no
    /// angle around a pole that it passes, only one before and one after it.
    fn split_at_poles(&mut self) {
        let mut faces = std::mem::take(&mut self.faces);
        for f in &mut faces {
            self.expand(&mut f.loops);
            let poles: Vec<Point> = poles(&f.surface).collect();
            for u in f.loops.iter().flatten().filter(|_| !poles.is_empty()) {
                let e = &self.edges[u.edge as usize];
                let Shape::Exact(c) = &e.shape else { continue };
                let ring = e.v[0] == NONE;
                let apart = |v: u32, p: Point| ring || self.vertices[v as usize].p != p;
                let mut cuts: Vec<(f64, Point)> = Vec::new();
                for &p in poles.iter().filter(|&&p| e.v.iter().all(|&v| apart(v, p))) {
                    let t = c.project(p, e.t0);
                    let inside = t > e.t0 && t < e.t1 || ring && t == e.t0;
                    let at = c.eval(t);
                    let off = f.surface.near_from(at, &mut None).0.abs();
                    if inside && at.dist(p) < ROUNDING.max(4.0 * off) {
                        cuts.push((t, p));
                    }
                }
                if cuts.is_empty() || self.parts.contains_key(&u.edge) {
                    continue;
                }
                cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
                let cuts: Vec<(f64, u32)> = cuts
                    .into_iter()
                    .map(|(t, p)| {
                        let v = self.vertices.iter().position(|v| v.pole && v.p == p);
                        (t, v.map_or_else(|| self.add_pole(p), |v| v as u32))
                    })
                    .collect();
                self.split_edge(u.edge, &cuts);
            }
        }
        faces.iter_mut().for_each(|f| self.expand(&mut f.loops));
        self.faces = faces;
    }

    fn add_pole(&mut self, p: Point) -> u32 {
        let v = self.add_vertex(p);
        self.vertices[v as usize].pole = true;
        v
    }

    /// Puts a cone on the side of its tip where its boundary lies.
    fn cone(&self, f: &mut FaceIn) {
        let Some(apex) = f.surface.apex() else {
            return;
        };
        let mut far = (0.0, apex);
        for u in f.loops.iter().flatten() {
            let e = &self.edges[u.edge as usize];
            if let Shape::Exact(c) = &e.shape {
                for t in [e.t0, 0.5 * (e.t0 + e.t1)] {
                    let p = c.eval(t);
                    let d = p.dist(apex);
                    if d > far.0 {
                        far = (d, p);
                    }
                }
            }
        }
        f.surface = cone_side(f.surface.clone(), far.1);
    }

    /// The curve of an edge, before anything is known of its faces.
    fn geom(&self, edge: u32) -> Option<EdgeGeom> {
        let e = &self.edges[edge as usize];
        let Shape::Exact(curve) = &e.shape else {
            return None;
        };
        Some(match curve {
            // The box of a whole circle needs no angles.
            Curve::Circle { f, r } if e.v[0] == NONE => {
                let reach = |x: f64, y: f64| r * (x * x + y * y).sqrt();
                let h = Vec3::new(reach(f.x.x, f.y.x), reach(f.x.y, f.y.y), reach(f.x.z, f.y.z));
                let bbox = Aabb::from_points([f.o - h, f.o + h]);
                EdgeGeom {
                    curve: curve.clone(),
                    t0: e.t0,
                    t1: e.t1,
                    gap: 0.0,
                    bbox,
                }
            }
            _ => EdgeGeom::new(curve.clone(), e.t0, e.t1),
        })
    }

    /// The solid that some faces bound. A file gives its numbers to so many digits,
    /// and that alone moves faces off their edges, so each edge says how far it is off.
    fn body(&self, faces: &[FaceIn]) -> Body {
        let mut b = Body::new();
        let mut table = self.table.borrow_mut();
        table.call += 1;
        let call = table.call;
        table.vertices.resize(self.vertices.len(), (0, VertId::NONE));
        table.edges.resize(self.edges.len(), (0, EdgeId::NONE));
        table.geoms.resize(self.edges.len(), (0, None, 0.0));
        let Table {
            vertices,
            edges,
            geoms,
            ..
        } = &mut *table;
        for f in faces {
            for u in f.loops.iter().flatten() {
                let slot = &mut geoms[u.edge as usize];
                if slot.0 != call {
                    *slot = (call, self.geom(u.edge), 0.0);
                }
                if let Some(g) = &slot.1 {
                    // What is known comes from a few places. That tells whether there is
                    // a gap, but it can be a little wider between them.
                    let known = self.edges[u.edge as usize].off;
                    let off = match known {
                        Some(off) if off <= 0.1 * TOL => off,
                        _ => g.off(&f.surface).max(known.unwrap_or(0.0)),
                    };
                    slot.2 = slot.2.max(off);
                }
            }
        }
        for f in faces {
            let mut loops = Vec::with_capacity(f.loops.len());
            for l in &f.loops {
                let mut fins = Vec::with_capacity(l.len());
                for u in l {
                    let slot = &mut edges[u.edge as usize];
                    if slot.0 != call {
                        let (_, geom, off) = &mut geoms[u.edge as usize];
                        let Some(g) = geom.take() else {
                            continue;
                        };
                        // Less than a tenth of the tolerance is as good as nothing.
                        let gap = if *off > 0.1 * TOL { 1.01 * *off } else { 0.0 };
                        let v = self.edges[u.edge as usize].v.map(|v| {
                            if v == NONE {
                                return VertId::NONE;
                            }
                            let slot = &mut vertices[v as usize];
                            if slot.0 != call {
                                let v = &self.vertices[v as usize];
                                let tol = if v.gap > 1e-12 { v.gap } else { 0.0 };
                                *slot = (call, b.add_vertex_tol(v.p, tol));
                            }
                            slot.1
                        });
                        *slot = (call, b.add_edge(Arc::new(g.with_gap(gap)), v));
                    }
                    fins.push(Fin {
                        edge: slot.1,
                        fwd: u.fwd,
                    });
                }
                loops.push(fins);
            }
            b.add_face(Face::new(f.surface.clone(), f.sense, loops));
        }
        b
    }
}
