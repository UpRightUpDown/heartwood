//! Puts strips and corner patches into the body.

use super::collapse::Short;
use super::corner::{Piece, Plan, turn};
use super::star::{Spoke, Star, Walker};
use super::strip::Strip;
use super::{BlendError, Few, IdMap, Item, guard, overrun};
use crate::TOL;
use crate::geom::Surface;
use crate::math::Point;
use crate::topo::{Body, Edge, EdgeGeom, EdgeId, Face, FaceId, Fin, Loop, VertId, Vertex};
use smallvec::{SmallVec, smallvec};
use std::borrow::Cow;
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

/// A new face at a corner.
pub struct Patch {
    /// Number of the star it belongs to.
    pub star: usize,
    pub skin: Skin,
    rim: Vec<Fin>,
}

pub enum Skin {
    /// Part of a ball that touches all faces around the vertex.
    Ball { c: Point, r: f64, surface: Surface, convex: bool },
    /// A strip along an edge that another strip leaves.
    Bend(Box<Strip>),
}

/// A loop of a face as it is after the pass.
pub enum Part {
    /// Nothing in it changes.
    Kept(Loop),
    New(Vec<Fin>),
}

impl Part {
    fn into_loop(self) -> Loop {
        match self {
            Part::Kept(l) => l,
            Part::New(l) => l.into(),
        }
    }
    pub fn fins(&self) -> &[Fin] {
        match self {
            Part::Kept(l) => l,
            Part::New(l) => l,
        }
    }
}

/// A face as it is after the pass.
pub struct Draft {
    pub face: FaceId,
    pub loops: SmallVec<[Part; 1]>,
    /// Nothing is left of the face.
    pub gone: bool,
}

/// One pass over the body: a set of edges that can be blended together.
pub struct Job<'a> {
    pub body: &'a Body,
    /// The body with the walls that strips cover completely.
    pub whole: &'a Body,
    pub walker: Walker<'a>,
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
    pub inserts: Vec<(FaceId, Spoke, Fin)>,
    pub verts: Vec<Vertex>,
    pub edges: Vec<Edge>,
    /// Faces that change, then one face for each strip, then the patches, in the
    /// order of their numbers.
    pub drafts: Vec<Draft>,
    /// Surface and sense of the new faces.
    skins: Vec<(Surface, bool)>,
    /// New edges and vertices that turned out not to be needed.
    pub spare_edges: Vec<EdgeId>,
    pub spare_verts: Vec<VertId>,
    /// Shared vertices of sides that are a single point.
    tips: Vec<[VertId; 2]>,
    /// The star at work.
    solving: usize,
}

/// Blends as many of the edges as can go together. Returns the new body and
/// what is left to do on it.
pub fn stage(body: &Body, todo: &[Item]) -> Result<(Body, Vec<Item>), BlendError> {
    let (work, strips) = prepare(body, todo, todo)?;
    let job = Job::new(&work, body, strips)?;
    let mut later: Vec<(usize, EdgeId, Few<EdgeId>)> = Vec::new();
    let mut groups = Groups((0..todo.len() as u32).collect());
    for (k, star) in job.stars.iter().enumerate() {
        let num = |i: usize| job.strip_of[&star.spokes[i].edge.0];
        match job.plan(star)? {
            Plan::Later { first, rest } => later.push((k, first, rest)),
            Plan::Runout(_) => {}
            Plan::Joint(i, j) | Plan::Mitre(i, j) => groups.join(num(i), num(j)),
            Plan::Ridge => groups.join(num(0), num(1)),
            Plan::Bend(_) | Plan::Across(_) => {
                let ks: Few<usize> =
                    (0..3).filter(|&k| job.strip_of.contains_key(&star.spokes[k].edge.0)).collect();
                ks[1..].iter().for_each(|&k| groups.join(num(ks[0]), num(k)));
            }
            Plan::Ball(ks) | Plan::Point(ks) => {
                ks[1..].iter().for_each(|&k| groups.join(num(ks[0]), num(k)));
            }
        }
    }
    if later.is_empty() {
        return Ok((job.run()?, Vec::new()));
    }
    // A group has to wait while another one has to go before it.
    let mut waits = vec![false; todo.len()];
    for (k, first, rest) in &later {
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
    let rest: Vec<Item> = (0..todo.len()).filter(|&i| !ready(i)).map(|i| todo[i]).collect();
    if now.is_empty() {
        let (k, first, _) = later[0];
        return Err(BlendError::Corner { edge: first, vertex: job.stars[k].vert });
    }
    let (work, strips) = prepare(body, &now, todo)?;
    let mut sub = Job::new(&work, body, strips)?;
    sub.wait = rest.iter().map(|i| (i.0.0, ())).collect();
    Ok((sub.run()?, rest))
}

/// The strips for a list of edges, and the body without the walls that they
/// cover completely. `all` has the edges of later passes as well. Both lists
/// are in order.
fn prepare<'a>(
    body: &'a Body,
    now: &[Item],
    all: &[Item],
) -> Result<(Cow<'a, Body>, Vec<Strip>), BlendError> {
    let mut strips = Vec::with_capacity(now.len());
    for &(e, size) in now {
        strips.push(Strip::new(body, e, size)?);
    }
    let mut work = Cow::Borrowed(body);
    let is_busy = |e: EdgeId| all.binary_search_by_key(&e, |i| i.0).is_ok();
    for s in &mut strips {
        let Some(o) = overrun::find(body, s, is_busy) else { continue };
        let p = body.edge(o.far.edge).geom.start();
        let next = body.face(o.next);
        let Some(over) = s.step_over(o.side, o.corner, o.opposite, o.next, next, p) else {
            continue;
        };
        let refuse = BlendError::TooLarge { edge: s.edge, limit: None };
        overrun::absorb(work.to_mut(), &o, is_busy).ok_or(refuse)?;
        *s = over;
    }
    Ok((work, strips))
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
    fn new(body: &'a Body, whole: &'a Body, strips: Vec<Strip>) -> Result<Job<'a>, BlendError> {
        let count = strips.len();
        let mut job = Job {
            body,
            whole,
            walker: Walker::new(body),
            strips,
            strip_of: IdMap::default(),
            ends: vec![<[End; 2]>::default(); count],
            stars: Vec::new(),
            patches: Vec::new(),
            gone: Gone::default(),
            wait: IdMap::default(),
            trims: IdMap::default(),
            inserts: Vec::new(),
            verts: Vec::new(),
            edges: Vec::new(),
            drafts: Vec::new(),
            skins: Vec::new(),
            spare_edges: Vec::new(),
            spare_verts: Vec::new(),
            tips: vec![[VertId::NONE; 2]; count],
            solving: 0,
        };
        for (i, s) in job.strips.iter_mut().enumerate() {
            s.v = body.edge(s.edge).v;
            job.strip_of.insert(s.edge.0, i as u32);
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
                let star = Star::new(&job.walker, Spoke { edge, end }).ok_or(refuse.clone())?;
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
                let closed = |s: &Spoke| body.edge(s.edge).v[0] == body.edge(s.edge).v[1];
                if star.spokes.iter().any(closed) {
                    // Something round that only touches the edge here.
                    return Err(refuse);
                }
                let is_free = |f: &FaceId| body.face(*f).surface.free().is_some();
                if star.faces.iter().chain(&star.gone_faces).any(is_free) {
                    return Err(BlendError::Unsupported(edge));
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
        self.verts.push(Vertex { p, tol: 0.0, ends: 0 });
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

    pub fn trim(&mut self, s: Spoke, t: f64, v: VertId) {
        self.trims.entry(s.edge.0).or_default()[s.end] = Some((t, v));
    }

    /// Sets the end of a strip. The first contact is the one after the edge,
    /// counter-clockwise around the vertex.
    pub fn end_strip(&mut self, s: Spoke, at: [(f64, VertId); 2], chain: Few<Fin>) {
        let i = self.strip_of[&s.edge.0] as usize;
        let at = if s.end == 0 { at } else { [at[1], at[0]] };
        self.ends[i][s.end] = End { at, chain };
    }

    pub fn add_patch(&mut self, skin: Skin, rim: Vec<Fin>) {
        self.patches.push(Patch { star: self.solving, skin, rim });
    }

    /// Range of the contact curve on one side of a strip.
    pub fn range(&self, i: usize, side: usize) -> (f64, f64) {
        let s = &self.strips[i];
        if s.is_ring() {
            return (s.geom.t0, s.geom.t0 + TAU);
        }
        (self.ends[i][0].at[side].0, self.ends[i][1].at[side].0)
    }

    /// Number of an edge among the ones made in this pass.
    pub fn made(&self, e: EdgeId) -> Option<usize> {
        (e.0 as usize).checked_sub(self.body.edges.capacity())
    }

    pub fn geom(&self, e: EdgeId) -> &Arc<EdgeGeom> {
        match self.made(e) {
            Some(i) => &self.edges[i].geom,
            None => &self.body.edge(e).geom,
        }
    }

    /// Vertices at the ends of an edge after the pass.
    pub fn ends_of(&self, e: EdgeId) -> [VertId; 2] {
        match self.made(e) {
            Some(i) => self.edges[i].v,
            None => {
                let (v, t) = (self.body.edge(e).v, self.trims.get(&e.0));
                [0, 1].map(|k| t.and_then(|t| t[k]).map_or(v[k], |x| x.1))
            }
        }
    }

    /// The face of a strip after the pass.
    pub fn strip_face(&self, i: usize) -> &Draft {
        &self.drafts[self.drafts.len() - self.skins.len() + i]
    }

    pub fn patch_face(&self, i: usize) -> &Draft {
        self.strip_face(self.strips.len() + i)
    }

    fn run(mut self) -> Result<Body, BlendError> {
        let stars = std::mem::take(&mut self.stars);
        // Vertices that go, with the corner that takes them.
        let mut taken: Vec<(VertId, usize)> = Vec::with_capacity(stars.len());
        for (i, s) in stars.iter().enumerate() {
            self.solving = i;
            let from = self.gone.verts.len();
            self.solve(s)?;
            taken.extend(self.gone.verts[from..].iter().map(|&v| (v, i)));
        }
        self.stars = stars;
        // An end that runs on over the next corner cannot know what happens to
        // the edges there.
        if taken.len() > self.stars.len() {
            taken.sort_unstable();
            if let Some(w) = taken.windows(2).find(|w| w[0].0 == w[1].0 && w[0].1 != w[1].1) {
                let spokes = &self.stars[w[0].1].spokes;
                let on = spokes.iter().find(|x| self.strip_of.contains_key(&x.edge.0));
                return Err(self.narrow(on.unwrap_or(&spokes[0]).edge));
            }
        }
        let short = self.check_lengths()?;
        self.draft();
        self.collapse(short)?;
        guard::check(&self)?;
        Ok(self.commit())
    }

    /// Refuses contact curves and cut edges that would run backwards. Returns
    /// the ones that shrink to a point.
    fn check_lengths(&self) -> Result<Short, BlendError> {
        let mut short = Short::default();
        for (i, s) in self.strips.iter().enumerate() {
            for side in (0..2).filter(|&k| s.sides[k].curve.is_some()) {
                let (a, b) = self.range(i, side);
                let turn = s.sides[side].curve.as_ref().and_then(|c| c.period());
                let l = (b - a) * s.speed();
                if l < -TOL || turn.is_some_and(|p| b - a > p + 1e-9) {
                    return Err(self.narrow(s.edge));
                }
                if l <= TOL {
                    short.contacts.push((i, side));
                }
            }
            if self.ends_cross(i) {
                return Err(self.narrow(s.edge));
            }
        }
        let mut trims: Vec<_> = self.trims.iter().collect();
        trims.sort_unstable_by_key(|t| t.0);
        for (&e, t) in trims {
            let g = &self.body.edge(EdgeId(e)).geom;
            let (a, b) = (t[0].map_or(g.t0, |x| x.0), t[1].map_or(g.t1, |x| x.0));
            let room = g.curve.period().is_none_or(|p| b - a < p - 1e-9);
            let l = (b - a) * g.curve.d1(a).1.norm();
            let short_waits = l <= TOL && self.wait.contains_key(&e);
            if l < -TOL || !room || short_waits || self.gone.edges.contains_key(&e) {
                return Err(self.narrow(self.near(EdgeId(e))));
            }
            if l <= TOL {
                short.edges.push(EdgeId(e));
            }
        }
        let mut lost: Vec<u32> = self.gone.edges.keys().copied().collect();
        lost.sort_unstable();
        match lost.into_iter().find(|e| {
            self.wait.contains_key(e) || self.strip_of.contains_key(e) || self.trims.contains_key(e)
        }) {
            Some(e) => Err(self.narrow(self.near(EdgeId(e)))),
            None => Ok(short),
        }
    }

    /// Whether the two ends of a strip may cross between its sides. An end that
    /// runs over several faces can reach far into the strip.
    fn ends_cross(&self, i: usize) -> bool {
        let (s, ends) = (&self.strips[i], &self.ends[i]);
        if s.is_ring() || ends.iter().all(|e| e.chain.len() < 2) {
            return false;
        }
        let mid = 0.5 * (s.geom.t0 + s.geom.t1);
        let places = |e: &End| -> SmallVec<[f64; 16]> {
            let at = |x: &Fin| {
                let g = self.geom(x.edge).clone();
                (1..8).map(move |k| g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / 8.0))
            };
            e.chain.iter().flat_map(at).map(|p| s.station(p, mid)).collect()
        };
        let first = places(&ends[0]).into_iter().fold(f64::NEG_INFINITY, f64::max);
        let last = places(&ends[1]).into_iter().fold(f64::INFINITY, f64::min);
        first >= last
    }

    pub fn narrow(&self, edge: EdgeId) -> BlendError {
        BlendError::TooLarge { edge, limit: None }
    }

    /// A blended edge that meets the given one, to name it in an error. An edge
    /// farther in can end on a strip as well, after what was between them is
    /// drawn into the corner.
    pub fn near(&self, e: EdgeId) -> EdgeId {
        let hit = self.stars.iter().find(|s| s.spokes.iter().any(|x| x.edge == e));
        let on =
            |s: &Star| s.spokes.iter().find(|x| self.strip_of.contains_key(&x.edge.0)).copied();
        if let Some(s) = hit.and_then(on) {
            return s.edge;
        }
        let new: SmallVec<[VertId; 2]> =
            self.trims.get(&e.0).into_iter().flatten().flatten().map(|x| x.1).collect();
        let meets = |end: &End| {
            let mut chain = end.chain.iter().flat_map(|x| self.ends_of(x.edge));
            end.at.iter().any(|x| new.contains(&x.1)) || chain.any(|v| new.contains(&v))
        };
        let i = self.ends.iter().position(|x| x.iter().any(meets)).unwrap_or(0);
        self.strips[i].edge
    }

    /// Works out the loops of all faces that change and of the new ones.
    fn draft(&mut self) {
        let body = self.body;
        let first = body.faces.capacity() as u32;
        // The contact curves become edges.
        let mut contact: Vec<[EdgeId; 2]> = Vec::with_capacity(self.strips.len());
        let mut fresh: Vec<Draft> = Vec::with_capacity(self.strips.len() + self.patches.len());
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
            let loops: SmallVec<[Part; 1]> = if s.is_ring() {
                up.into_iter().chain(down).map(|f| Part::New(vec![f])).collect()
            } else {
                let [e0, e1] = &self.ends[i];
                let l = up.into_iter().chain(e1.chain.iter().copied()).chain(down);
                smallvec![Part::New(l.chain(e0.chain.iter().copied()).collect())]
            };
            fresh.push(Draft { face: FaceId(first + fresh.len() as u32), loops, gone: false });
            self.skins.push((s.surface.clone(), s.sense));
        }
        for p in &mut self.patches {
            let loops = smallvec![Part::New(std::mem::take(&mut p.rim))];
            fresh.push(Draft { face: FaceId(first + fresh.len() as u32), loops, gone: false });
            self.skins.push(match &p.skin {
                Skin::Ball { surface, convex, .. } => (surface.clone(), *convex),
                Skin::Bend(s) => (s.surface.clone(), s.sense),
            });
        }

        // Faces of the body with an edge that changes, once for each use.
        let mut touched: Vec<FaceId> = Vec::new();
        for s in &self.strips {
            touched.extend(s.sides.iter().map(|x| x.face));
        }
        for &e in self.trims.keys().chain(self.gone.edges.keys()) {
            touched.extend(body.edge(EdgeId(e)).uses.iter().map(|u| u.face));
        }
        touched.retain(|f| !self.gone.faces.contains_key(&f.0));
        touched.sort_unstable();
        self.inserts.sort_by_key(|i| (i.0, i.1.edge, i.1.end));
        for uses in touched.chunk_by(|a, b| a == b) {
            let face = uses[0];
            let old = &body.face(face).loops;
            let mut loops = SmallVec::with_capacity(old.len());
            // Most loops of a plate with many holes stay as they are. There is
            // no need to look at the rest once all changes are found.
            let mut left = uses.len();
            for l in old {
                match self.rebuild(face, l, &contact, &mut left) {
                    None => loops.push(Part::Kept(l.clone())),
                    Some(fins) if fins.is_empty() => {}
                    Some(fins) => loops.push(Part::New(fins)),
                }
            }
            // A disc whose rim shrank to a point is gone.
            let gone = loops.is_empty();
            self.drafts.push(Draft { face, loops, gone });
        }
        self.drafts.append(&mut fresh);
    }

    /// Builds the new body.
    fn commit(mut self) -> Body {
        let body = self.body;
        let is_new = |e: EdgeId| e.0 as usize >= body.edges.capacity();
        let mut out = body.clone();
        for v in &self.verts {
            out.verts.push(*v);
        }
        for e in &self.edges {
            out.add_edge(e.geom.clone(), e.v);
        }
        let first = body.faces.capacity() as u32;
        let mut skins = std::mem::take(&mut self.skins).into_iter();
        for d in std::mem::take(&mut self.drafts) {
            if d.face.0 >= first {
                let (surface, sense) = skins.next().expect("one for each new face");
                if d.gone {
                    continue;
                }
                let id = FaceId(out.faces.capacity() as u32);
                let loops = d.loops.into_iter().map(|p| p.into_loop());
                let face = Face::with_loops(surface, sense, loops);
                for fin in face.fins() {
                    let is_there = out.add_use(fin, id);
                    debug_assert!(is_there, "a new face has an edge that is gone");
                }
                out.faces.push(Arc::new(face));
                out.index.add(id);
                continue;
            }
            let old = body.face(d.face);
            if d.gone {
                for fin in old.fins() {
                    out.drop_use(fin, d.face);
                }
                out.faces.remove(d.face.0);
                continue;
            }
            for p in &d.loops {
                if let Part::New(l) = p {
                    for &x in l.iter().filter(|x| is_new(x.edge)) {
                        let is_there = out.add_use(x, d.face);
                        debug_assert!(is_there, "a face has a new edge that is gone");
                    }
                }
            }
            let loops = d.loops.into_iter().map(|p| p.into_loop());
            let face = Face::with_loops(old.surface.clone(), old.sense, loops).with_tag(old.tag);
            out.swap_face(d.face, Arc::new(face));
        }
        for (&e, t) in &self.trims {
            let geom = self.trimmed(EdgeId(e)).expect("it is in the list");
            let edge = out.edges.get_mut(e).expect("a trimmed edge is in the body");
            edge.geom = Arc::new(geom);
            let v = [0, 1].map(|k| t[k].map_or(edge.v[k], |x| x.1));
            out.set_ends(EdgeId(e), v);
        }
        // A face at the end of a strip can reach farther than before.
        let mut grown: Vec<FaceId> = self.inserts.iter().map(|x| x.0).collect();
        for s in self.strips.iter().filter(|s| s.has_step()) {
            grown.extend(s.sides.iter().map(|x| x.face));
        }
        grown.sort_unstable();
        grown.dedup();
        for f in grown {
            if out.get_face(f).is_some() {
                out.index.note_grown(f);
            }
        }
        for &f in self.gone.faces.keys() {
            out.faces.remove(f);
        }
        for e in self.strip_of.keys().chain(self.gone.edges.keys()) {
            out.remove_edge(EdgeId(*e));
        }
        for &e in &self.spare_edges {
            out.remove_edge(e);
        }
        for &v in &self.gone.verts {
            // Parts of a body that only touch in a point can share a vertex there,
            // and one of them may still need it.
            out.remove_loose_vertex(v);
        }
        for &v in &self.spare_verts {
            out.remove_vertex(v);
        }
        out
    }

    /// Whether an edge of the body changes or goes.
    fn changes(&self, e: EdgeId) -> bool {
        self.loses(e) || self.trims.contains_key(&e.0)
    }

    /// Whether an edge of the body goes.
    pub fn loses(&self, e: EdgeId) -> bool {
        self.strip_of.contains_key(&e.0) || self.gone.edges.contains_key(&e.0)
    }

    /// The part that stays of an edge that is cut shorter or runs on.
    pub fn trimmed(&self, e: EdgeId) -> Option<EdgeGeom> {
        let t = self.trims.get(&e.0)?;
        let g = &self.body.edge(e).geom;
        let end = |k: usize, old: f64| t[k].map_or(old, |x| x.0);
        Some(EdgeGeom::new(g.curve.clone(), end(0, g.t0), end(1, g.t1)))
    }

    /// An edge as it is after the pass.
    pub fn shape(&self, e: EdgeId) -> Arc<EdgeGeom> {
        self.trimmed(e).map_or_else(|| self.geom(e).clone(), Arc::new)
    }

    /// The new fins of a loop, or `None` when nothing in it changes. `left`
    /// counts the uses of edges that change and are not found yet.
    fn rebuild(
        &self,
        f: FaceId,
        l: &Loop,
        contact: &[[EdgeId; 2]],
        left: &mut usize,
    ) -> Option<Vec<Fin>> {
        if *left == 0 {
            return None;
        }
        let count = l.iter().filter(|x| self.changes(x.edge)).count();
        if count == 0 {
            return None;
        }
        *left = left.saturating_sub(count);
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
            let key = (f, x.edge, x.fwd as usize);
            let from = self.inserts.partition_point(|i| (i.0, i.1.edge, i.1.end) < key);
            let more = self.inserts[from..].iter();
            out.extend(more.take_while(|i| (i.0, i.1.edge, i.1.end) == key).map(|i| i.2));
        }
        Some(out)
    }
}
