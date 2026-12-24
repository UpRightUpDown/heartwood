//! Puts strips and corner patches into the body.

use super::corner::{Piece, Plan, seen_from, turn};
use super::star::{Spoke, Star};
use super::strip::Strip;
use super::{BlendError, Few, IdMap, Item, Size, guard};
use crate::TOL;
use crate::geom::Surface;
use crate::math::Point;
use crate::topo::{Body, Edge, EdgeGeom, EdgeId, EdgeUse, Face, FaceId, Fin, Loop, VertId, Vertex};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::TAU;
use std::sync::Arc;

/// One end of a strip.
#[derive(Clone, Debug, Default)]
pub struct End {
    /// Parameter and vertex where the contact curve of each side ends.
    pub at: [(f64, VertId); 2],
    /// Edges across the end, from the side after the blended edge to the side
    /// before it, as seen from the vertex.
    chain: Few<Fin>,
}

/// Parts of the body that go.
#[derive(Debug, Default)]
pub struct Gone {
    pub edges: IdMap<()>,
    pub verts: Vec<VertId>,
    pub faces: IdMap<()>,
}

impl Gone {
    pub fn extend(&mut self, s: &Star) {
        self.verts.extend_from_slice(&s.gone_verts);
        self.edges.extend(s.gone_edges.iter().map(|e| (e.0, ())));
        self.faces.extend(s.gone_faces.iter().map(|f| (f.0, ())));
    }
}

/// A patch of a ball at a corner.
pub struct Patch {
    pub surface: Surface,
    pub sense: bool,
    pub rim: Vec<Fin>,
}

/// One pass over the body: a set of edges that can be blended together.
pub struct Job<'a> {
    pub body: &'a Body,
    pub strips: Vec<Strip>,
    /// Number of the strip along an edge.
    pub strip_of: IdMap<u32>,
    pub ends: Vec<[End; 2]>,
    pub stars: Vec<Star>,
    pub patches: Vec<Patch>,
    pub gone: Gone,
    /// Edges that wait for a later pass and must survive this one.
    wait: IdMap<()>,
    /// New ends of edges that stay.
    pub trims: IdMap<[Option<(f64, VertId)>; 2]>,
    /// Edges to put into a loop of a face right after a fin that arrives at a
    /// vertex, given by the edge and its end.
    inserts: Vec<(FaceId, Spoke, Fin)>,
    verts: Vec<Vertex>,
    edges: Vec<Edge>,
    /// Shared vertices of sides that are a single point.
    tips: Vec<[VertId; 2]>,
}

/// Blends as many of the edges as can go together. Returns the new body and
/// what is left to do on it.
pub fn stage(body: &Body, todo: &[Item]) -> Result<(Body, Vec<Item>), BlendError> {
    let mut job = Job::new(body, todo)?;
    let mut later: Vec<(usize, EdgeId, Few<EdgeId>, bool)> = Vec::new();
    let mut groups = Groups((0..todo.len() as u32).collect());
    let mut plans = Vec::with_capacity(job.stars.len());
    for (k, star) in job.stars.iter().enumerate() {
        let num = |e: EdgeId| job.strip_of[&e.0];
        match job.plan(star)? {
            Plan::Later { first, rest, join } => {
                if join {
                    groups.join(num(rest[0]), num(rest[1]));
                }
                later.push((k, first, rest, join));
            }
            Plan::Runout(_) => {}
            Plan::Joint(i, j) | Plan::Mitre(i, j) => {
                groups.join(num(star.spokes[i].edge), num(star.spokes[j].edge));
            }
            Plan::Ball(ks) | Plan::Point(ks) => {
                for &k in &ks[1..] {
                    groups.join(num(star.spokes[ks[0]].edge), num(star.spokes[k].edge));
                }
            }
        }
        plans.push(());
    }
    if later.is_empty() {
        return Ok((job.run()?, Vec::new()));
    }
    // A group has to wait while another one has to go before it.
    let mut waits = vec![false; todo.len()];
    for (k, first, rest, _) in &later {
        for r in rest {
            let (a, b) = (groups.find(job.strip_of[&first.0]), groups.find(job.strip_of[&r.0]));
            if a == b {
                return Err(BlendError::Corner { edge: *first, vertex: job.stars[*k].vert });
            }
            waits[b as usize] = true;
        }
    }
    let ready = |i: usize| !waits[groups.find(i as u32) as usize];
    let now: Vec<Item> = (0..todo.len()).filter(|&i| ready(i)).map(|i| todo[i]).collect();
    let mut rest: Vec<Item> = (0..todo.len()).filter(|&i| !ready(i)).map(|i| todo[i]).collect();
    if now.is_empty() {
        let (k, first, ..) = later[0];
        return Err(BlendError::Corner { edge: first, vertex: job.stars[k].vert });
    }
    let mut sub = Job::new(body, &now)?;
    sub.wait = rest.iter().map(|i| (i.0.0, ())).collect();
    let mut joins = Vec::new();
    for (k, first, _, join) in later {
        if !join || !sub.strip_of.contains_key(&first.0) {
            continue;
        }
        let star = &job.stars[k];
        let i = star.spokes.iter().position(|s| s.edge == first).unwrap();
        let size = job.joining_size(star, first);
        joins.push((star.faces[(i + 1) % 3], star.spokes[(i + 2) % 3], size, star.vert));
    }
    job = sub;
    let (out, inserts) = job.run_keeping_inserts()?;
    for (face, spoke, size, vertex) in joins {
        let fin = inserts.iter().find(|x| x.0 == face && x.1 == spoke).map(|x| x.2);
        let (Some(fin), Some(size)) = (fin, size) else {
            return Err(BlendError::Corner { edge: spoke.edge, vertex });
        };
        rest.push((fin.edge, seen_from(size, fin.fwd)));
    }
    rest.sort_unstable_by_key(|i| i.0);
    Ok((out, rest))
}

/// Edges that have to go together.
struct Groups(Vec<u32>);

impl Groups {
    fn find(&self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            i = self.0[i as usize];
        }
        i
    }
    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}

impl<'a> Job<'a> {
    fn new(body: &'a Body, todo: &[Item]) -> Result<Job<'a>, BlendError> {
        let mut job = Job {
            body,
            strips: Vec::with_capacity(todo.len()),
            strip_of: IdMap::default(),
            ends: vec![<[End; 2]>::default(); todo.len()],
            stars: Vec::new(),
            patches: Vec::new(),
            gone: Gone::default(),
            wait: IdMap::default(),
            trims: IdMap::default(),
            inserts: Vec::new(),
            verts: Vec::new(),
            edges: Vec::new(),
            tips: vec![[VertId::NONE; 2]; todo.len()],
        };
        for (i, &(e, size)) in todo.iter().enumerate() {
            job.strips.push(Strip::new(body, e, size)?);
            job.strip_of.insert(e.0, i as u32);
        }
        let mut seen: IdMap<u8> = IdMap::default();
        for i in 0..job.strips.len() {
            let s = &job.strips[i];
            let (edge, v) = (s.edge, s.v);
            for end in 0..2 {
                let bit = 1 << end;
                if v[end].is_none() || seen.get(&edge.0).is_some_and(|b| b & bit != 0) {
                    continue;
                }
                let refuse = BlendError::Corner { edge, vertex: v[end] };
                let star = Star::new(body, Spoke { edge, end }).ok_or(refuse.clone())?;
                if v[0] == v[1] {
                    // A closed edge that starts and ends at a vertex with
                    // nothing else there is a ring all the same.
                    let g = &job.strips[i].geom;
                    if star.len() != 2 || (g.t1 - g.t0 - TAU).abs() > 1e-9 {
                        return Err(refuse);
                    }
                    job.gone.verts.push(v[0]);
                    job.strips[i].v = [VertId::NONE; 2];
                    break;
                }
                for sp in &star.spokes {
                    if job.strip_of.contains_key(&sp.edge.0) {
                        *seen.entry(sp.edge.0).or_default() |= 1 << sp.end;
                    }
                }
                job.stars.push(star);
            }
        }
        Ok(job)
    }

    pub fn add_vert(&mut self, p: Point) -> VertId {
        self.verts.push(Vertex { p, tol: 0.0 });
        VertId((self.body.verts.capacity() + self.verts.len() - 1) as u32)
    }

    fn new_edge(&mut self, geom: EdgeGeom, v: [VertId; 2]) -> EdgeId {
        self.edges.push(Edge { geom: Arc::new(geom), v, uses: SmallVec::new() });
        EdgeId((self.body.edges.capacity() + self.edges.len() - 1) as u32)
    }

    /// Adds an edge that runs from the first vertex to the second one.
    pub fn add_piece(&mut self, p: Piece, v: [VertId; 2]) -> Fin {
        let v = if p.fwd { v } else { [v[1], v[0]] };
        Fin { edge: self.new_edge(p.geom, v), fwd: p.fwd }
    }

    /// The vertex of a contact point. Sides that are a single point have one
    /// vertex for both ends of the strip.
    pub fn contact_vert(&mut self, who: [(EdgeId, usize); 2], p: Point) -> VertId {
        let who = who.map(|(e, side)| (self.strip_of[&e.0] as usize, side));
        let at_tip = |j: &Self, (i, side): (usize, usize)| j.strips[i].sides[side].curve.is_none();
        let known = who.iter().find(|&&w| at_tip(self, w) && self.tips[w.0][w.1].is_some());
        let v = match known {
            Some(w) => self.tips[w.0][w.1],
            None => self.add_vert(p),
        };
        for w in who {
            if at_tip(self, w) {
                self.tips[w.0][w.1] = v;
            }
        }
        v
    }

    /// Puts the other use of `fin` into the loop of a face.
    pub fn insert(&mut self, face: FaceId, arrives: Spoke, fin: Fin) {
        self.inserts.push((face, arrives, turn(fin)));
    }

    pub fn trim(&mut self, s: Spoke, t: f64, v: VertId, _p: Point) {
        self.trims.entry(s.edge.0).or_default()[s.end] = Some((t, v));
    }

    /// Sets the end of a strip. The first contact is the one after the edge,
    /// counter-clockwise around the vertex.
    pub fn end_strip(&mut self, s: Spoke, at: [(f64, VertId); 2], chain: Few<Fin>) {
        let i = self.strip_of[&s.edge.0] as usize;
        let at = if s.end == 0 { at } else { [at[1], at[0]] };
        self.ends[i][s.end] = End { at, chain };
    }

    pub fn add_face(&mut self, surface: Surface, sense: bool, rim: Vec<Fin>) {
        self.patches.push(Patch { surface, sense, rim });
    }

    /// Range of the contact curve on one side of a strip.
    pub fn range(&self, i: usize, side: usize) -> (f64, f64) {
        let s = &self.strips[i];
        if s.is_ring() {
            return (s.geom.t0, s.geom.t0 + TAU);
        }
        (self.ends[i][0].at[side].0, self.ends[i][1].at[side].0)
    }

    /// Geometry of an edge made in this pass.
    pub fn made(&self, e: EdgeId) -> &EdgeGeom {
        &self.edges[e.0 as usize - self.body.edges.capacity()].geom
    }

    /// Edges across an end of a strip.
    pub fn chain(&self, i: usize, end: usize) -> &[Fin] {
        &self.ends[i][end].chain
    }

    fn run(self) -> Result<Body, BlendError> {
        self.run_keeping_inserts().map(|r| r.0)
    }

    fn run_keeping_inserts(mut self) -> Result<(Body, Vec<(FaceId, Spoke, Fin)>), BlendError> {
        let stars = std::mem::take(&mut self.stars);
        for s in &stars {
            self.solve(s)?;
        }
        self.stars = stars;
        self.check_lengths()?;
        guard::check(&self)?;
        let out = self.splice()?;
        Ok((out, self.inserts))
    }

    /// Every contact curve and every edge that was cut back must keep some
    /// length.
    fn check_lengths(&self) -> Result<(), BlendError> {
        for (i, s) in self.strips.iter().enumerate() {
            for side in (0..2).filter(|&k| s.sides[k].curve.is_some()) {
                let (a, b) = self.range(i, side);
                let l = match s.sides[side].curve.as_ref().and_then(|c| c.period()) {
                    Some(p) if b - a > p + 1e-9 => return Err(self.narrow(s.edge)),
                    _ => (b - a) * s.speed(),
                };
                if l <= TOL {
                    return Err(self.narrow(s.edge));
                }
            }
        }
        let mut trims: Vec<_> = self.trims.iter().collect();
        trims.sort_unstable_by_key(|t| t.0);
        for (&e, t) in trims {
            let g = &self.body.edge(EdgeId(e)).geom;
            let (a, b) = (t[0].map_or(g.t0, |x| x.0), t[1].map_or(g.t1, |x| x.0));
            let room = g.curve.period().is_none_or(|p| b - a < p - 1e-9);
            if (b - a) * g.curve.d1(a).1.norm() <= TOL || !room || self.gone.edges.contains_key(&e) {
                return Err(self.narrow(self.near(EdgeId(e))));
            }
        }
        let mut lost: Vec<u32> = self.gone.edges.keys().copied().collect();
        lost.sort_unstable();
        match lost.into_iter().find(|e| {
            self.wait.contains_key(e) || self.strip_of.contains_key(e) || self.trims.contains_key(e)
        }) {
            Some(e) => Err(self.narrow(self.near(EdgeId(e)))),
            None => Ok(()),
        }
    }

    fn narrow(&self, edge: EdgeId) -> BlendError {
        BlendError::TooLarge { edge, limit: None }
    }

    /// A blended edge that meets the given one, to name it in an error.
    fn near(&self, e: EdgeId) -> EdgeId {
        let hit = self.stars.iter().find(|s| s.spokes.iter().any(|x| x.edge == e));
        let on = |s: &Star| s.spokes.iter().find(|x| self.strip_of.contains_key(&x.edge.0)).copied();
        hit.and_then(on).map_or(e, |s| s.edge)
    }

    /// Builds the new body.
    fn splice(&mut self) -> Result<Body, BlendError> {
        let body = self.body;
        let first_face = body.faces.capacity() as u32;
        // The contact curves become edges.
        let mut contact: Vec<[EdgeId; 2]> = Vec::with_capacity(self.strips.len());
        let mut faces: Vec<Face> = Vec::with_capacity(self.strips.len() + self.patches.len());
        for i in 0..self.strips.len() {
            let mut ids = [EdgeId::NONE; 2];
            for side in 0..2 {
                let Some(curve) = self.strips[i].sides[side].curve.clone() else { continue };
                let (t0, t1) = self.range(i, side);
                let v = if self.strips[i].is_ring() {
                    [VertId::NONE; 2]
                } else {
                    [0, 1].map(|k| self.ends[i][k].at[side].1)
                };
                ids[side] = self.new_edge(EdgeGeom::new(curve, t0, t1), v);
            }
            contact.push(ids);
            let s = &self.strips[i];
            let up = ids[1].is_some().then_some(Fin { edge: ids[1], fwd: true });
            let down = ids[0].is_some().then_some(Fin { edge: ids[0], fwd: false });
            let loops: Vec<Vec<Fin>> = if s.is_ring() {
                up.into_iter().chain(down).map(|f| vec![f]).collect()
            } else {
                let [e0, e1] = &self.ends[i];
                let l = up.into_iter().chain(e1.chain.iter().copied()).chain(down);
                vec![l.chain(e0.chain.iter().copied()).collect()]
            };
            faces.push(Face::new(s.surface.clone(), s.sense, loops));
        }
        for p in &mut self.patches {
            faces.push(Face::new(p.surface.clone(), p.sense, [std::mem::take(&mut p.rim)]));
        }

        // Faces of the body with an edge that changes.
        let mut touched: Vec<FaceId> = Vec::new();
        for s in &self.strips {
            touched.extend(s.sides.iter().map(|x| x.face));
        }
        for &e in self.trims.keys().chain(self.gone.edges.keys()) {
            touched.extend(body.edge(EdgeId(e)).uses.iter().map(|u| u.face));
        }
        touched.sort_unstable();
        touched.dedup();
        touched.retain(|f| !self.gone.faces.contains_key(&f.0));

        let mut out = body.clone();
        for v in &self.verts {
            out.verts.push(*v);
        }
        for e in &self.edges {
            out.edges.push(e.clone());
        }
        for f in touched {
            let face = body.face(f);
            let mut loops: SmallVec<[Loop; 1]> = SmallVec::with_capacity(face.loops.len());
            for l in &face.loops {
                match self.rebuild(f, l, &contact) {
                    None => loops.push(l.clone()),
                    Some(fins) if fins.is_empty() => {}
                    Some(fins) => {
                        for &fin in fins.iter().filter(|x| x.edge.0 as usize >= body.edges.capacity()) {
                            out.add_use(fin, f);
                        }
                        loops.push(fins.into());
                    }
                }
            }
            if loops.is_empty() {
                // A disc whose rim shrank to a point.
                out.faces.remove(f.0);
                continue;
            }
            let new = Face::with_loops(face.surface.clone(), face.sense, loops).with_tag(face.tag);
            out.swap_face(f, new);
        }
        for (&e, t) in &self.trims {
            let edge = out.edges.get_mut(e).expect("a trimmed edge is in the body");
            let g = &edge.geom;
            let (a, b) = (t[0].map_or(g.t0, |x| x.0), t[1].map_or(g.t1, |x| x.0));
            edge.geom = Arc::new(EdgeGeom::new(g.curve.clone(), a, b));
            for k in 0..2 {
                if let Some((_, v)) = t[k] {
                    edge.v[k] = v;
                }
            }
        }
        for (k, face) in faces.into_iter().enumerate() {
            let id = FaceId(first_face + k as u32);
            for fin in face.fins() {
                out.add_use(fin, id);
            }
            out.faces.push(Arc::new(face));
            out.index.add(id);
        }
        // A face at the end of a strip can reach farther than before.
        let mut grown: Vec<FaceId> = self.inserts.iter().map(|x| x.0).collect();
        grown.sort_unstable();
        grown.dedup();
        for f in grown {
            out.index.note_grown(f);
        }
        for &f in self.gone.faces.keys() {
            out.faces.remove(f);
        }
        for e in self.strip_of.keys().chain(self.gone.edges.keys()) {
            out.remove_edge(EdgeId(*e));
        }
        for &v in &self.gone.verts {
            out.remove_vertex(v);
        }
        Ok(out)
    }

    /// The new fins of a loop, or `None` when nothing in it changes.
    fn rebuild(&self, f: FaceId, l: &Loop, contact: &[[EdgeId; 2]]) -> Option<Vec<Fin>> {
        let changes = |e: EdgeId| {
            self.strip_of.contains_key(&e.0)
                || self.trims.contains_key(&e.0)
                || self.gone.edges.contains_key(&e.0)
        };
        if !l.iter().any(|x| changes(x.edge)) {
            return None;
        }
        let mut out = Vec::with_capacity(l.len() + 4);
        for &x in l.iter() {
            if let Some(&i) = self.strip_of.get(&x.edge.0) {
                let e = contact[i as usize][!x.fwd as usize];
                if e.is_some() {
                    out.push(Fin { edge: e, fwd: x.fwd });
                }
            } else if !self.gone.edges.contains_key(&x.edge.0) {
                out.push(x);
            }
            let arrives = Spoke { edge: x.edge, end: x.fwd as usize };
            out.extend(self.inserts.iter().filter(|i| i.0 == f && i.1 == arrives).map(|i| i.2));
        }
        Some(out)
    }
}

/// The two uses of an edge, for new edges that are used by known faces.
#[allow(unused)]
fn uses(a: EdgeUse, b: EdgeUse) -> SmallVec<[EdgeUse; 2]> {
    smallvec![a, b]
}

#[allow(unused)]
fn size_of(i: &Item) -> Size {
    i.1
}
