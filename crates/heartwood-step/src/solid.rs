//! One solid of a file, turned into a body.
//!
//! Faces are read with their edges first. Then everything goes that other
//! systems need and Heartwood does not: seams, edges of no length and vertices
//! that serve a single closed edge.

use crate::error::{ErrorKind, StepError};
use crate::geometry::{CurveIn, Geometry, cone_side};
use crate::nurbs::BsplineCurve;
use crate::part21::{Entity, Result};
use crate::shells::faces_outward;
use heartwood::Body;
use heartwood::geom::section::slide;
use heartwood::geom::{Curve, SectionCurve, Surface};
use heartwood::math::{Aabb, Point, Vec3, atan2};
use heartwood::topo::{EdgeGeom, EdgeId, Face, Fin, VertId, check};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::Arc;

/// Vertices may be this far (in millimetres) from their curves before the
/// checker hears about it.
const MAX_GAP: f64 = 1e-2;
/// Gaps between edges and faces that count as rounding of the file.
pub const CHECK_TOL: f64 = 1e-6;

/// For each instance of the file, the vertex or edge made from it. Marked with
/// the solid it belongs to, so it need not be cleared between solids.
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
    fn get(&self, i: usize) -> Option<u32> {
        let (solid, n) = self.list[i];
        (solid == self.solid).then_some(n)
    }
    fn set(&mut self, i: usize, n: u32) {
        self.list[i] = (self.solid, n);
    }
}

#[derive(Clone, Copy)]
struct Use {
    edge: u32,
    /// The loop runs along the curve.
    fwd: bool,
}

struct FaceIn {
    surface: Surface,
    sense: bool,
    loops: Vec<Vec<Use>>,
}

#[derive(Clone)]
enum Shape {
    Exact(Curve),
    Spline(Arc<BsplineCurve>),
    /// No length, or taken away.
    Gone,
}

#[derive(Clone)]
struct EdgeIn {
    id: u64,
    shape: Shape,
    t0: f64,
    t1: f64,
    /// Vertices in the direction of the curve. `NONE` twice for a ring.
    v: [u32; 2],
}

struct VertexIn {
    p: Point,
    /// Largest distance to the end of a curve.
    gap: f64,
    /// A seam ended here.
    seam: bool,
}

const NONE: u32 = u32::MAX;

pub struct Solid<'g, 'f, 'a> {
    geo: &'g Geometry<'f, 'a>,
    slots: &'g mut Slots,
    vertices: Vec<VertexIn>,
    edges: Vec<EdgeIn>,
    faces: Vec<FaceIn>,
    /// Edges of poly loops, by their end points.
    straight: HashMap<(u32, u32), u32>,
    pub notes: Vec<StepError>,
}

/// Reads a solid or a shell based surface model.
pub fn read(geo: &Geometry, slots: &mut Slots, e: Entity) -> Result<(Body, Vec<StepError>)> {
    slots.solid += 1;
    let mut s = Solid {
        geo,
        slots,
        vertices: Vec::with_capacity(64),
        edges: Vec::with_capacity(64),
        faces: Vec::new(),
        straight: HashMap::new(),
        notes: Vec::new(),
    };
    let (name, mut c) = geo.file.record(e)?;
    c.skip()?;
    let mut outer = 0;
    match name {
        b"MANIFOLD_SOLID_BREP" | b"FACETED_BREP" | b"BREP_WITH_VOIDS" => {
            s.shell(c.reference()?, false)?;
            outer = s.faces.len();
            if name == b"BREP_WITH_VOIDS" {
                c.open()?;
                while c.more() {
                    s.shell(c.reference()?, false)?;
                }
            }
        }
        _ => {
            c.open()?;
            while c.more() {
                s.shell(c.reference()?, false)?;
            }
        }
    }
    let body = s.finish(e, outer)?;
    Ok((body, s.notes))
}

impl Solid<'_, '_, '_> {
    fn error(&self, e: Entity, kind: ErrorKind, m: impl Into<String>) -> StepError {
        self.geo.file.error(e, kind, m)
    }

    fn shell(&mut self, id: u64, turned: bool) -> Result<()> {
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        c.skip()?;
        match name {
            b"CLOSED_SHELL" | b"OPEN_SHELL" => {
                c.open()?;
                while c.more() {
                    let id = c.reference()?;
                    self.face(id, turned, 0).map_err(|x| x.entity(id))?;
                }
                Ok(())
            }
            b"ORIENTED_CLOSED_SHELL" | b"ORIENTED_OPEN_SHELL" if !turned => {
                c.skip()?;
                let inner = c.reference()?;
                // Only one level: an oriented shell holds a plain one.
                let keep = c.boolean()?;
                let (name, _) = self.geo.file.record(self.geo.get(inner)?)?;
                if name.starts_with(b"ORIENTED") {
                    return Err(self.error(e, ErrorKind::Type, "expected a plain shell inside"));
                }
                self.shell(inner, !keep)
            }
            _ => Err(self.error(e, ErrorKind::Type, "expected a shell")),
        }
    }

    fn face(&mut self, id: u64, turned: bool, depth: u32) -> Result<()> {
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        c.skip()?;
        match name {
            b"ADVANCED_FACE" | b"FACE_SURFACE" => {}
            b"ORIENTED_FACE" if depth < 4 => {
                c.skip()?;
                let inner = c.reference()?;
                let keep = c.boolean()?;
                return self.face(inner, turned == keep, depth + 1);
            }
            _ => return Err(self.error(e, ErrorKind::Type, "expected a face")),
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
        let s = self.geo.surface(c.reference()?)?;
        let sense = (c.boolean()? == s.same) != turned;
        self.faces.push(FaceIn {
            surface: s.surface,
            sense,
            loops,
        });
        Ok(())
    }

    /// One bound of a face. A loop that is a single point bounds nothing.
    fn bound(&mut self, id: u64, turned: bool) -> Result<Option<Vec<Use>>> {
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        if name != b"FACE_BOUND" && name != b"FACE_OUTER_BOUND" {
            return Err(self.error(e, ErrorKind::Type, "expected the bound of a face"));
        }
        c.skip()?;
        let l = self.geo.get(c.reference()?)?;
        let back = !c.boolean()? != turned;
        let (name, mut c) = self.geo.file.record(l)?;
        c.skip()?;
        let mut out = Vec::new();
        match name {
            b"VERTEX_LOOP" => return Ok(None),
            b"EDGE_LOOP" => {
                c.open()?;
                while c.more() {
                    let (edge, fwd) = self.oriented_edge(c.reference()?, 0)?;
                    if !matches!(self.edges[edge as usize].shape, Shape::Gone) {
                        out.push(Use { edge, fwd });
                    }
                }
            }
            b"POLY_LOOP" => {
                c.open()?;
                let mut corners = Vec::new();
                while c.more() {
                    corners.push(self.vertex(c.reference()?)?);
                }
                for i in 0..corners.len() {
                    let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
                    if a != b {
                        out.push(self.straight_edge(l, a, b)?);
                    }
                }
            }
            _ => return Err(self.error(l, ErrorKind::Type, "expected an EDGE_LOOP")),
        }
        if back {
            out.reverse();
            out.iter_mut().for_each(|u| u.fwd = !u.fwd);
        }
        if out.is_empty() {
            return Ok(None);
        }
        Ok(Some(out))
    }

    /// A `VERTEX_POINT` or `CARTESIAN_POINT`.
    fn vertex(&mut self, id: u64) -> Result<u32> {
        let i = self.geo.file.position(id);
        if let Some(n) = i.and_then(|i| self.slots.get(i)) {
            // An edge under this id would be nonsense in the file.
            return if (n as usize) < self.vertices.len() {
                Ok(n)
            } else {
                Err(self.error(self.geo.get(id)?, ErrorKind::Type, "expected a vertex"))
            };
        }
        let e = self.geo.get(id)?;
        let (name, mut c) = self.geo.file.record(e)?;
        let p = match name {
            b"VERTEX_POINT" => {
                c.skip()?;
                self.geo.point(c.reference()?)?
            }
            _ => self.geo.point(id)?,
        };
        let n = self.vertices.len() as u32;
        self.vertices.push(VertexIn {
            p,
            gap: 0.0,
            seam: false,
        });
        self.slots.set(i.unwrap_or(0), n);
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
            b"EDGE_CURVE" => {
                let i = self.geo.file.position(id).unwrap_or(0);
                // The lowest bit holds the direction of the edge on its curve.
                if let Some(n) = self.slots.get(i) {
                    let edge = n >> 1;
                    return if (edge as usize) < self.edges.len() {
                        Ok((edge, n & 1 == 1))
                    } else {
                        Err(self.error(e, ErrorKind::Type, "expected an edge"))
                    };
                }
                let (edge, same) = self.edge(e).map_err(|x| x.entity(id))?;
                let n = self.edges.len() as u32;
                self.edges.push(edge);
                self.slots.set(i, n << 1 | same as u32);
                Ok((n, same))
            }
            _ => Err(self.error(e, ErrorKind::Type, "expected an ORIENTED_EDGE")),
        }
    }

    fn edge(&mut self, e: Entity) -> Result<(EdgeIn, bool)> {
        let (_, mut c) = self.geo.file.record(e)?;
        c.skip()?;
        let (a, b) = (self.vertex(c.reference()?)?, self.vertex(c.reference()?)?);
        let curve = self.geo.curve(c.reference()?)?;
        let along = c.boolean()?;
        let (p, q) = (self.vertices[a as usize].p, self.vertices[b as usize].p);
        let gone = EdgeIn {
            id: e.id,
            shape: Shape::Gone,
            t0: 0.0,
            t1: 0.0,
            v: [a, b],
        };
        let (shape, t0, t1, same) = match curve {
            CurveIn::Exact { curve, same } => {
                let along = along == same;
                if curve.period().is_some() {
                    let (p, q) = if along { (p, q) } else { (q, p) };
                    let t0 = curve.project(p, 0.0);
                    let mut t1 = if a == b { t0 } else { curve.project(q, t0) };
                    if t1 - t0 < 1e-12 {
                        t1 = t0 + TAU;
                    }
                    (Shape::Exact(curve), t0, t1, along)
                } else {
                    // The order of the vertices settles the direction. Files
                    // that contradict themselves mean what the vertices say.
                    let (t, u) = (curve.project(p, 0.0), curve.project(q, 0.0));
                    if a == b {
                        return Ok((gone, true));
                    }
                    let (t0, t1) = (t.min(u), t.max(u));
                    if !(t1 - t0).is_finite() || curve.eval(t0).dist(curve.eval(t1)) < 1e-9 {
                        return Err(self.error(e, ErrorKind::Value, "this edge has no length"));
                    }
                    let (curve, t0, t1) = match curve {
                        Curve::Line { o, d } => (Curve::Line { o: o + d * t0, d }, 0.0, t1 - t0),
                        c => (c, t0, t1),
                    };
                    (Shape::Exact(curve), t0, t1, t < u)
                }
            }
            CurveIn::Spline { curve, same } => {
                let along = along == same;
                let (p, q) = if along { (p, q) } else { (q, p) };
                let size = curve
                    .points
                    .iter()
                    .map(|x| x.dist(curve.points[0]))
                    .fold(0.0, f64::max);
                if size < 1e-7 && a == b {
                    return Ok((gone, true));
                }
                let (lo, hi) = curve.domain();
                let (mut t0, mut t1) = (nearest(&curve, p), nearest(&curve, q));
                if curve.eval(lo).dist(curve.eval(hi)) < 1e-6 {
                    // Closed: an end of the edge may be either end of the curve.
                    if t0 > hi - 1e-9 * (hi - lo) {
                        t0 = lo;
                    }
                    if t1 <= t0 {
                        t1 = hi;
                    }
                }
                if t1 <= t0 {
                    let m = "this edge runs against its curve or has no length";
                    return Err(self.error(e, ErrorKind::Value, m));
                }
                (Shape::Spline(Arc::new(curve)), t0, t1, along)
            }
        };
        let v = if same { [a, b] } else { [b, a] };
        let ends = match &shape {
            Shape::Exact(c) if a == b => [c.eval(t0); 2],
            Shape::Exact(c) => [c.eval(t0), c.eval(t1)],
            Shape::Spline(c) => [c.eval(t0), c.eval(t1)],
            Shape::Gone => [p, q],
        };
        for (v, p) in v.into_iter().zip(ends) {
            let v = &mut self.vertices[v as usize];
            v.gap = v.gap.max(v.p.dist(p));
        }
        Ok((
            EdgeIn {
                id: e.id,
                shape,
                t0,
                t1,
                v,
            },
            same,
        ))
    }

    fn finish(&mut self, e: Entity, outer: usize) -> Result<Body> {
        for i in 0..self.faces.len() {
            self.remove_seams(i);
        }
        self.pair_uses(e)?;
        self.join_and_free();
        self.exact_sections()?;
        self.cones();
        let mut body = self.body();
        // An open list of faces or a shell that is inside out would mislead
        // everything that comes later.
        if self.faces.is_empty() {
            return Err(self.error(e, ErrorKind::Topology, "this solid has no faces"));
        }
        let mut turned = false;
        for shell in body.shells() {
            let hollow = outer > 0 && shell[0].0 as usize >= outer;
            if outer > 0 && faces_outward(&body, &shell) == Some(hollow) {
                turned = true;
                for f in shell {
                    let f = &mut self.faces[f.0 as usize];
                    f.sense = !f.sense;
                    for l in &mut f.loops {
                        l.reverse();
                        l.iter_mut().for_each(|u| u.fwd = !u.fwd);
                    }
                }
            }
        }
        if turned {
            let m = "a shell was inside out and has been turned over";
            self.notes.push(self.error(e, ErrorKind::Topology, m));
            body = self.body();
        }
        Ok(body)
    }

    /// Takes away edges that a face uses twice, once in each direction. The
    /// loops on both sides of such an edge become one, or one loop falls into
    /// two.
    fn remove_seams(&mut self, face: usize) {
        let loops = &mut self.faces[face].loops;
        if loops.len() == 1 && loops[0].len() < 2 {
            return;
        }
        // Pairs of uses, found by sorting.
        let mut all: Vec<(u32, bool)> = loops.iter().flatten().map(|u| (u.edge, u.fwd)).collect();
        all.sort_unstable();
        let seams: Vec<u32> = all
            .windows(2)
            .filter(|w| w[0].0 == w[1].0 && w[0].1 != w[1].1)
            .map(|w| w[0].0)
            .collect();
        for edge in seams {
            let find = |loops: &[Vec<Use>], fwd: bool| {
                loops.iter().enumerate().find_map(|(i, l)| {
                    l.iter()
                        .position(|u| u.edge == edge && u.fwd == fwd)
                        .map(|k| (i, k))
                })
            };
            let (Some((i, k)), Some((j, m))) = (find(loops, true), find(loops, false)) else {
                continue;
            };
            let mut l = std::mem::take(&mut loops[i]);
            if i == j {
                l.rotate_left(k);
                let m = (m + l.len() - k) % l.len();
                let mut rest = l.split_off(m);
                l.remove(0);
                rest.remove(0);
                loops[i] = l;
                loops.push(rest);
            } else {
                let mut o = std::mem::take(&mut loops[j]);
                l.rotate_left(k);
                o.rotate_left(m);
                l.remove(0);
                o.remove(0);
                l.append(&mut o);
                loops[i] = l;
            }
            let e = &mut self.edges[edge as usize];
            e.shape = Shape::Gone;
            for v in e.v {
                self.vertices[v as usize].seam = true;
            }
        }
        self.faces[face].loops.retain(|l| !l.is_empty());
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
        let (p, d) = match &e.shape {
            Shape::Exact(c) => c.d1(t),
            Shape::Spline(c) => {
                let h = 1e-4 * (e.t1 - e.t0);
                (c.eval(t), c.eval(t + h) - c.eval(t - h))
            }
            Shape::Gone => return,
        };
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
    fn join_and_free(&mut self) {
        let mut ends: Vec<[u32; 2]> = vec![[NONE; 2]; self.vertices.len()];
        let mut count = vec![0u32; self.vertices.len()];
        let mut used = vec![false; self.edges.len()];
        for u in self.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
            used[u.edge as usize] = true;
        }
        for (i, e) in self.edges.iter().enumerate().filter(|(i, _)| used[*i]) {
            for v in e.v {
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
            if count[v] != 2 || a == b || !self.vertices[v].seam {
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
        for (i, e) in self.edges.iter_mut().enumerate() {
            let v = e.v[0];
            if used[i] && !dropped[i] && v == e.v[1] && count[v as usize] == 2 {
                e.v = [NONE; 2];
                if let Shape::Exact(c) = &e.shape
                    && let Some(period) = c.period()
                {
                    (e.t0, e.t1) = (0.0, period);
                }
            }
        }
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

    /// Replaces B-splines by the exact curve in which the two faces of the edge
    /// meet, or by a NURBS curve where the faces only touch.
    fn exact_sections(&mut self) -> Result<()> {
        if !self
            .edges
            .iter()
            .any(|e| matches!(e.shape, Shape::Spline(_)))
        {
            return Ok(());
        }
        let mut faces = vec![[NONE; 2]; self.edges.len()];
        for (i, f) in self.faces.iter().enumerate() {
            for u in f.loops.iter().flatten() {
                faces[u.edge as usize][u.fwd as usize] = i as u32;
            }
        }
        for i in 0..self.edges.len() {
            let e = &self.edges[i];
            let Shape::Spline(s) = &e.shape else { continue };
            let [f, g] = faces[i];
            if f == NONE || g == NONE {
                continue;
            }
            let (a, b) = (
                &self.faces[f as usize].surface,
                &self.faces[g as usize].surface,
            );
            let ends =
                e.v.map(|v| (v != NONE).then(|| self.vertices[v as usize].p));
            let (curve, t0, t1) = match section(s, e.t0, e.t1, a, b, ends) {
                Some(c) => {
                    let (t0, t1) = c.domain();
                    (c, t0, t1)
                }
                None => match s.to_curve() {
                    Ok(c) => (c, e.t0, e.t1),
                    Err(m) => {
                        let at = self.geo.get(e.id)?;
                        return Err(self.error(at, ErrorKind::Unsupported, m));
                    }
                },
            };
            for (v, p) in e.v.into_iter().zip([curve.eval(t0), curve.eval(t1)]) {
                if v != NONE {
                    let v = &mut self.vertices[v as usize];
                    v.gap = v.gap.max(v.p.dist(p));
                }
            }
            let e = &mut self.edges[i];
            (e.shape, e.t0, e.t1) = (Shape::Exact(curve), t0, t1);
        }
        Ok(())
    }

    /// Puts each cone on the side of its tip where its boundary lies.
    fn cones(&mut self) {
        for f in &mut self.faces {
            let Some(apex) = f.surface.apex() else {
                continue;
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
    }

    fn body(&self) -> Body {
        let mut b = Body::new();
        let mut verts = vec![VertId::NONE; self.vertices.len()];
        let mut edges = vec![EdgeId::NONE; self.edges.len()];
        for f in &self.faces {
            let mut loops = Vec::with_capacity(f.loops.len());
            for l in &f.loops {
                let mut fins = Vec::with_capacity(l.len());
                for u in l {
                    let slot = &mut edges[u.edge as usize];
                    if slot.is_none() {
                        let e = &self.edges[u.edge as usize];
                        let Shape::Exact(curve) = &e.shape else {
                            continue;
                        };
                        let v = e.v.map(|v| {
                            if v == NONE {
                                return VertId::NONE;
                            }
                            let slot = &mut verts[v as usize];
                            if slot.is_none() {
                                let v = &self.vertices[v as usize];
                                let ok = v.gap > 1e-12 && v.gap < MAX_GAP;
                                *slot = b.add_vertex_tol(v.p, if ok { v.gap } else { 0.0 });
                            }
                            *slot
                        });
                        let g = match curve {
                            // The box of a whole circle needs no angles.
                            Curve::Circle { f, r } if e.v[0] == NONE => {
                                let reach = |x: f64, y: f64| r * (x * x + y * y).sqrt();
                                let h = Vec3::new(
                                    reach(f.x.x, f.y.x),
                                    reach(f.x.y, f.y.y),
                                    reach(f.x.z, f.y.z),
                                );
                                let bbox = Aabb::from_points([f.o - h, f.o + h]);
                                EdgeGeom {
                                    curve: curve.clone(),
                                    t0: e.t0,
                                    t1: e.t1,
                                    bbox,
                                }
                            }
                            _ => EdgeGeom::new(curve.clone(), e.t0, e.t1),
                        };
                        *slot = b.add_edge(Arc::new(g), v);
                    }
                    fins.push(Fin {
                        edge: *slot,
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

/// Parameter of the point of a B-spline closest to `p`.
fn nearest(c: &BsplineCurve, p: Point) -> f64 {
    let (lo, hi) = c.domain();
    // Edges nearly always use the whole curve.
    for t in [lo, hi] {
        if c.eval(t).dist(p) < 1e-7 {
            return t;
        }
    }
    let breaks = c.breaks();
    let m = 4 * c.degree;
    let mut best = (f64::INFINITY, lo, lo, hi);
    for w in breaks.windows(2) {
        let h = (w[1] - w[0]) / m as f64;
        for i in 0..=m {
            let t = w[0] + h * i as f64;
            let d = c.eval(t).dist2(p);
            if d < best.0 {
                best = (d, t, (t - h).max(lo), (t + h).min(hi));
            }
        }
    }
    // Golden section search around the best sample.
    let (mut a, mut b) = (best.2, best.3);
    let g = 0.381966011250105;
    for _ in 0..60 {
        let (x, y) = (a + g * (b - a), b - g * (b - a));
        if c.eval(x).dist2(p) < c.eval(y).dist2(p) {
            b = y
        } else {
            a = x
        }
    }
    0.5 * (a + b)
}

/// The curve in which `a` and `b` meet along a B-spline. `None` when the
/// surfaces touch there instead of crossing, or are further away from the
/// B-spline than an approximation could be.
fn section(
    s: &BsplineCurve,
    t0: f64,
    t1: f64,
    a: &Surface,
    b: &Surface,
    ends: [Option<Point>; 2],
) -> Option<Curve> {
    let closed = ends[0].is_none();
    // Close enough together for the direction to turn a little between points.
    let mut ts = vec![t0];
    ts.extend(s.breaks().into_iter().filter(|&t| t > t0 && t < t1));
    ts.push(t1);
    let mut fine = Vec::new();
    for w in ts.windows(2) {
        for i in 0..4 {
            fine.push(w[0] + (w[1] - w[0]) * i as f64 / 4.0);
        }
    }
    fine.push(t1);
    let at: Vec<Point> = fine.iter().map(|&t| s.eval(t)).collect();
    let mut points: Vec<Point> = Vec::new();
    let total: f64 = at.windows(2).map(|w| w[0].dist(w[1])).sum();
    let last = at.len() - 1;
    let mut last_dir = Vec3::ZERO;
    let mut turn = 0.0;
    for i in 0..=last {
        let dir = (at[(i + 1).min(last)] - at[i.max(1) - 1]).unit();
        if i > 0 {
            turn += dir.angle(last_dir);
        }
        last_dir = dir;
        // Leave out points that add nothing to the shape.
        let step = points.last().map_or(total, |p| p.dist(at[i]));
        if i > 0 && i < last && turn < 0.2 && step < total / 8.0 {
            continue;
        }
        if i == last && step < 1e-3 * total && points.len() > 1 {
            points.pop();
        }
        turn = 0.0;
        let mut h = at[i];
        if (i == 0 || i == last)
            && let Some(v) = ends[(i > 0) as usize]
        {
            h = v;
        }
        if closed && i == last {
            points.push(points[0]);
            break;
        }
        let (p, na, nb) = slide(a, b, h, dir);
        let off = a.dist(p).abs().max(b.dist(p).abs());
        if na.cross(nb).norm() < 1e-3 || off > 1e-9 || p.dist(at[i]) > 1e-2 {
            return None;
        }
        points.push(p);
    }
    if points.len() < if closed { 4 } else { 2 } {
        return None;
    }
    let c = SectionCurve::new(a.clone(), b.clone(), &points, closed);
    // The exact curve has to stay with the B-spline between the nodes too.
    let len = c.domain().1;
    let c = Curve::Section(Arc::new(c));
    for i in 0..24 {
        let p = c.eval(len * (i as f64 + 0.5) / 24.0);
        let d = s.eval(nearest(s, p)).dist(p);
        if d.is_nan() || d > 1e-2 {
            return None;
        }
    }
    Some(c)
}

/// Runs the checker of the kernel.
pub fn verify(b: &Body) -> std::result::Result<(), String> {
    check(b, CHECK_TOL).map_err(|e| format!("the solid does not pass the check: {e}"))
}
