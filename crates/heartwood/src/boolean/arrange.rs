//! Nodes and edge pieces: everything the two boundaries have in common.

use super::boxes_meet;
use crate::geom::{Curve, Surface};
use crate::intersect::{SectionPiece, SurfacePair, curve_surface, intersect_surfaces};
use crate::math::poly::{self, Params, Zeros, zeros};
use crate::math::{Aabb, Point};
use crate::topo::{Body, Chart, Edge, EdgeGeom, EdgeId, Face, FaceId, Loc, VertId};
use smallvec::{SmallVec, smallvec};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

/// A fast hasher for small integer keys.
#[derive(Default, Clone, Copy)]
pub struct IdHasher(u64);
impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 32;
    }
}
pub type IdMap<K, V> = HashMap<K, V, BuildHasherDefault<IdHasher>>;

pub const NONE: u32 = u32::MAX;

/// A face of either body that may touch the other body.
pub struct AFace<'a> {
    pub side: u8,
    pub id: FaceId,
    pub face: &'a Face,
    pub chart: &'a Arc<Chart>,
    pub bbox: Aabb,
    /// Nodes strictly inside the face.
    pub inner: SmallVec<[u32; 4]>,
    /// Loops that are cut or touched by a cut.
    pub cut: SmallVec<[u32; 2]>,
    /// Pieces that run through the inside of the face.
    pub cuts: SmallVec<[u32; 4]>,
}

/// An edge of either body that may touch the other body.
pub struct AEdge<'a> {
    pub side: u8,
    pub id: EdgeId,
    pub edge: &'a Edge,
    /// Faces of the other body whose surface contains this edge.
    pub on: SmallVec<[u32; 2]>,
    /// Nodes on the edge, by parameter.
    pub nodes: SmallVec<[(f64, u32); 4]>,
    /// Pieces in the direction of the curve, and whether each piece's own
    /// curve runs the same way.
    pub pieces: SmallVec<[(u32, bool); 4]>,
    /// The edge is not simply one piece of its own.
    pub changed: bool,
}

/// A point of the arrangement.
#[derive(Clone, Debug)]
pub struct Node {
    pub p: Point,
    pub tol: f64,
    /// Vertices of the two bodies that sit here.
    pub vert: [VertId; 2],
    /// Something of both bodies passes through this node.
    pub shared: bool,
}

/// Use of a piece by a face.
#[derive(Clone, Copy, Debug)]
pub struct PFin {
    /// Index into `faces`.
    pub face: u32,
    pub fwd: bool,
    /// The piece runs through the inside of the face.
    pub inner: bool,
}

/// A stretch of edge between two nodes. Coincident edges of both bodies share
/// one piece.
pub struct Piece {
    pub geom: Arc<EdgeGeom>,
    pub n: [u32; 2],
    pub fins: SmallVec<[PFin; 4]>,
    /// The edge of each body that this piece is part of.
    pub src: [EdgeId; 2],
    /// The edge of each body that this piece is all of, in its direction.
    pub whole: [EdgeId; 2],
}

impl Piece {
    fn new(geom: Arc<EdgeGeom>, n: [u32; 2]) -> Piece {
        Piece { geom, n, fins: smallvec![], src: [EdgeId::NONE; 2], whole: [EdgeId::NONE; 2] }
    }
}

pub struct Arrangement<'a> {
    pub bodies: [&'a Body; 2],
    pub tol: f64,
    pub faces: Vec<AFace<'a>>,
    pub face_ix: [IdMap<u32, u32>; 2],
    pub edges: Vec<AEdge<'a>>,
    pub edge_ix: [IdMap<u32, u32>; 2],
    pub nodes: Vec<Node>,
    /// Node of each vertex.
    pub vert_node: [IdMap<u32, u32>; 2],
    pub pieces: Vec<Piece>,
    /// Pairs of faces on the same surface, and whether their outward normals
    /// agree. Keyed by the face of the first body, then the second.
    pub same: IdMap<u64, bool>,
}

pub fn pair_key(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

/// An event waiting to become a node.
struct Event {
    p: Point,
    tol: f64,
    vert: Option<(u8, VertId)>,
    edges: SmallVec<[(u32, f64); 2]>,
    /// Faces that hold the point inside.
    faces: SmallVec<[u32; 2]>,
    shared: bool,
}

impl Event {
    fn new(p: Point, tol: f64) -> Event {
        Event { p, tol, vert: None, edges: smallvec![], faces: smallvec![], shared: true }
    }
}

pub fn arrange<'a>(a: &'a Body, b: &'a Body, tol: f64) -> Arrangement<'a> {
    let mut ar = Arrangement {
        bodies: [a, b],
        tol,
        faces: Vec::new(),
        face_ix: Default::default(),
        edges: Vec::new(),
        edge_ix: Default::default(),
        nodes: Vec::new(),
        vert_node: Default::default(),
        pieces: Vec::new(),
        same: Default::default(),
    };
    let pairs = ar.face_pairs();
    let met: Vec<SurfacePair> = map(&pairs, |&(x, y)| {
        let (f, g) = (&ar.faces[x as usize], &ar.faces[y as usize]);
        let region = f.bbox.grow(tol).intersection(g.bbox.grow(tol));
        intersect_surfaces(&f.face.surface, &g.face.surface, &region, tol)
    });
    for (&(x, y), m) in pairs.iter().zip(&met) {
        if let SurfacePair::Coincident(s) = m {
            let out = *s == (ar.faces[x as usize].face.sense == ar.faces[y as usize].face.sense);
            ar.same.insert(pair_key(x, y), out);
        }
    }
    let mut events = ar.edge_events(&pairs, &met);
    ar.singular_events(&pairs, &met, &mut events);
    ar.make_nodes(events);
    ar.close_edges();
    ar.cut_edges();
    ar.imprint_edges();
    ar.section_pieces(&pairs, &met);
    ar.find_cut_loops();
    ar
}

/// Maps in parallel when the list is long enough to pay for it.
pub fn map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync + Send) -> Vec<R> {
    #[cfg(feature = "parallel")]
    if items.len() >= 64 {
        use rayon::prelude::*;
        return items.par_iter().with_min_len(16).map(f).collect();
    }
    items.iter().map(f).collect()
}

/// A distance cannot change faster than the point moves, so a box whose centre
/// is far from a surface compared with its size does not touch the surface.
fn box_may_touch(s: &Surface, b: &Aabb, tol: f64) -> bool {
    s.dist(b.center()).abs() <= 0.5 * b.diagonal() + tol
}

impl<'a> Arrangement<'a> {
    fn add_face(&mut self, side: usize, id: FaceId) -> u32 {
        let body = self.bodies[side];
        let faces = &mut self.faces;
        *self.face_ix[side].entry(id.0).or_insert_with(|| {
            faces.push(AFace {
                side: side as u8,
                id,
                face: body.face(id),
                chart: body.chart(id),
                bbox: body.face_bbox(id),
                inner: smallvec![],
                cut: smallvec![],
                cuts: smallvec![],
            });
            faces.len() as u32 - 1
        })
    }

    fn add_edge(&mut self, side: usize, id: EdgeId) -> u32 {
        let body = self.bodies[side];
        let edges = &mut self.edges;
        *self.edge_ix[side].entry(id.0).or_insert_with(|| {
            edges.push(AEdge {
                side: side as u8,
                id,
                edge: body.edge(id),
                on: smallvec![],
                nodes: smallvec![],
                pieces: smallvec![],
                changed: false,
            });
            edges.len() as u32 - 1
        })
    }

    /// Pairs of faces that may touch, as indices into `faces`.
    fn face_pairs(&mut self) -> Vec<(u32, u32)> {
        let [a, b] = self.bodies;
        let tol = self.tol;
        let mut raw: Vec<(FaceId, FaceId)> = Vec::new();
        let abox = a.bbox();
        for (gid, g) in b.faces() {
            let gb = b.face_bbox(gid);
            if !boxes_meet(&abox, &gb, tol) {
                continue;
            }
            a.index.overlapping(a, &gb.grow(tol), |fid| {
                let fb = a.face_bbox(fid);
                let overlap = fb.grow(tol).intersection(gb.grow(tol));
                if box_may_touch(&a.face(fid).surface, &overlap, tol)
                    && box_may_touch(&g.surface, &overlap, tol)
                {
                    raw.push((fid, gid));
                }
            });
        }
        raw.sort_unstable();
        raw.dedup();
        raw.into_iter().map(|(f, g)| (self.add_face(0, f), self.add_face(1, g))).collect()
    }

    /// Crossings of edges with faces of the other body.
    fn edge_events(&mut self, pairs: &[(u32, u32)], met: &[SurfacePair]) -> Vec<Event> {
        let tol = self.tol;
        // Which edge has to be tested against which face, each once.
        let mut tests: Vec<(u32, u32, bool)> = Vec::new();
        for (&(x, y), m) in pairs.iter().zip(met) {
            let same = matches!(m, SurfacePair::Coincident(_));
            for (f, g) in [(x, y), (y, x)] {
                let side = self.faces[f as usize].side as usize;
                let face = self.faces[f as usize].face;
                let gb = self.faces[g as usize].bbox.grow(tol);
                let gs = &self.faces[g as usize].face.surface;
                for fin in face.fins() {
                    let bb = &self.bodies[side].edge(fin.edge).geom.bbox;
                    if bb.overlaps(&gb) && (same || box_may_touch(gs, bb, tol)) {
                        let e = self.add_edge(side, fin.edge);
                        tests.push((e, g, same));
                    }
                }
            }
        }
        tests.sort_unstable();
        // The same edge comes from both of its faces; keep the entry that
        // knows about coincidence.
        tests.dedup_by(|next, kept| {
            let dup = next.0 == kept.0 && next.1 == kept.1;
            if dup {
                kept.2 |= next.2;
            }
            dup
        });

        let found = map(&tests, |&(e, g, same)| self.edge_face(e, g, same));
        let mut events: Vec<Event> = Vec::new();
        for (&(e, g, _), hits) in tests.iter().zip(found) {
            match hits {
                None => self.edges[e as usize].on.push(g),
                Some(h) => events.extend(h),
            }
        }
        // Edges that lie in a face still have to be crossed with the edges of
        // that face, where the face beyond the edge does not do it for them.
        let mut coplanar: Vec<(u32, u32)> = Vec::new();
        for (e, ed) in self.edges.iter().enumerate() {
            for &g in &ed.on {
                coplanar.push((e as u32, g));
            }
        }
        for h in map(&coplanar, |&(e, g)| self.edge_edges(e, g)) {
            events.extend(h);
        }
        events
    }

    /// Events of one edge against one face, or `None` when the edge lies in
    /// the surface of the face.
    fn edge_face(&self, e: u32, g: u32, same: bool) -> Option<SmallVec<[Event; 2]>> {
        if same {
            return None;
        }
        let tol = self.tol;
        let ed = &self.edges[e as usize];
        let face = &self.faces[g as usize];
        let s = &face.face.surface;
        let geom = &ed.edge.geom;
        let (mut t0, mut t1) = (geom.t0, geom.t1);
        let ring = ed.edge.is_ring();
        if ring {
            // Start away from the surface, so that no crossing sits on the
            // arbitrary start of the ring.
            let period = t1 - t0;
            let k = (0..5)
                .map(|k| t0 + period * (0.0713 + 0.2 * k as f64))
                .max_by(|x, y| {
                    s.dist(geom.curve.eval(*x)).abs().total_cmp(&s.dist(geom.curve.eval(*y)).abs())
                })
                .unwrap();
            (t0, t1) = (k, k + period);
        }
        let zs = match curve_surface(&geom.curve, t0, t1, s, tol) {
            Zeros::Everywhere => return None,
            Zeros::At(z) => z,
        };
        let mut out = SmallVec::new();
        for z in zs {
            // An edge that only touches the face counts too: curves on both
            // sides of it may meet at that point.
            let at_end = z.before == 0 || z.after == 0;
            let (p, d) = geom.curve.d1(z.t);
            let sin = d.unit().dot(s.normal(p)).abs();
            let etol = tol / sin.clamp(0.05, 1.0);
            let mut ev = Event::new(p, etol);
            if at_end && !ring {
                // The end vertex is on the surface.
                let v = ed.edge.v[(z.after == 0) as usize];
                ev.p = self.bodies[ed.side as usize].vertex(v).p;
                ev.tol = tol;
            } else {
                ev.edges.push((e, z.t));
            }
            match face.chart.locate(ev.p, tol) {
                Loc::Out => continue,
                Loc::In => ev.faces.push(g),
                Loc::On { lp, fin, t } => {
                    let id = face.face.loops[lp as usize][fin as usize].edge;
                    if let Some(&k) = self.edge_ix[face.side as usize].get(&id.0) {
                        let gg = &self.edges[k as usize].edge.geom;
                        // Ends are found through their vertices.
                        let ends = [gg.t0, gg.t1].iter().any(|&u| gg.curve.eval(u).dist(ev.p) <= etol);
                        if !ends || self.edges[k as usize].edge.is_ring() {
                            ev.edges.push((k, t));
                        }
                    }
                }
            }
            out.push(ev);
        }
        Some(out)
    }

    /// Crossings of an edge with the boundary of a face it lies in, for the
    /// parts of the boundary where the next face continues smoothly.
    fn edge_edges(&self, e: u32, g: u32) -> SmallVec<[Event; 2]> {
        let tol = self.tol;
        let ed = &self.edges[e as usize];
        let geom = &ed.edge.geom;
        let face = &self.faces[g as usize];
        let body = self.bodies[face.side as usize];
        let mut out: SmallVec<[Event; 2]> = SmallVec::new();
        for fin in face.face.fins() {
            let other = body.edge(fin.edge);
            if !other.geom.bbox.grow(tol).overlaps(&geom.bbox) {
                continue;
            }
            let mate = other.mate(fin.fwd);
            let m = other.geom.mid();
            let n = face.face.surface.normal(m);
            let beyond = body.face(mate.face).surface.normal(m);
            let in_both = self.face_ix[face.side as usize]
                .get(&mate.face.0)
                .is_some_and(|&k| ed.on.contains(&k));
            if n.cross(beyond).norm() > 0.1 && !in_both {
                continue;
            }
            let Some(&k) = self.edge_ix[face.side as usize].get(&fin.edge.0) else { continue };
            for t in crossings(&geom.curve, geom.t0, geom.t1, &other.geom, &face.face.surface, tol) {
                let p = geom.curve.eval(t);
                let (u, d) = other.geom.nearest(p);
                if d <= tol {
                    let mut ev = Event::new(p, tol * 2.0);
                    ev.edges.push((e, t));
                    ev.edges.push((k, u));
                    out.push(ev);
                }
            }
        }
        out
    }

    /// Points where branches of a surface intersection cross or end.
    fn singular_events(&self, pairs: &[(u32, u32)], met: &[SurfacePair], events: &mut Vec<Event>) {
        for (&(x, y), m) in pairs.iter().zip(met) {
            let SurfacePair::Meets { singular, .. } = m else { continue };
            for &p in singular {
                let mut ev = Event::new(p, 2.0 * self.tol);
                let mut inside = true;
                for f in [x, y] {
                    match self.faces[f as usize].chart.locate(p, self.tol) {
                        Loc::In => ev.faces.push(f),
                        Loc::On { .. } => {}
                        Loc::Out => inside = false,
                    }
                }
                if inside {
                    events.push(ev);
                }
            }
        }
    }

    /// Joins events and vertices that are within tolerance into nodes.
    fn make_nodes(&mut self, mut events: Vec<Event>) {
        let mut seen: [IdMap<u32, ()>; 2] = Default::default();
        for ed in &self.edges {
            for v in ed.edge.v {
                if v.is_some() && seen[ed.side as usize].insert(v.0, ()).is_none() {
                    let vx = self.bodies[ed.side as usize].vertex(v);
                    let mut ev = Event::new(vx.p, self.tol.max(vx.tol));
                    ev.vert = Some((ed.side, v));
                    ev.shared = false;
                    events.push(ev);
                }
            }
        }
        let n = events.len();
        let mut order: Vec<u32> = (0..n as u32).collect();
        order.sort_unstable_by(|&i, &j| events[i as usize].p.x.total_cmp(&events[j as usize].p.x));
        let reach = events.iter().map(|e| e.tol).fold(0.0, f64::max);
        let mut up: Vec<u32> = (0..n as u32).collect();
        for (k, &i) in order.iter().enumerate() {
            let a = &events[i as usize];
            for &j in &order[k + 1..] {
                let b = &events[j as usize];
                if b.p.x - a.p.x > a.tol + reach {
                    break;
                }
                if a.p.dist(b.p) <= a.tol.max(b.tol) {
                    let (x, y) = (find(&mut up, i), find(&mut up, j));
                    up[x.max(y) as usize] = x.min(y);
                }
            }
        }
        // Pick the position of each node: a vertex if there is one, the best
        // conditioned event otherwise.
        let mut best: Vec<u32> = vec![NONE; n];
        let rank = |e: &Event| (e.vert.map_or(2, |v| v.0), e.tol);
        for i in 0..n as u32 {
            let r = find(&mut up, i) as usize;
            if best[r] == NONE
                || rank(&events[i as usize]).partial_cmp(&rank(&events[best[r] as usize]))
                    == Some(std::cmp::Ordering::Less)
            {
                best[r] = i;
            }
        }
        let mut number: Vec<u32> = vec![NONE; n];
        for i in 0..n as u32 {
            let r = find(&mut up, i) as usize;
            if number[r] == NONE {
                number[r] = self.nodes.len() as u32;
                self.nodes.push(Node {
                    p: events[best[r] as usize].p,
                    tol: self.tol,
                    vert: [VertId::NONE; 2],
                    shared: false,
                });
            }
            let k = number[r];
            let ev = &events[i as usize];
            let node = &mut self.nodes[k as usize];
            node.tol = node.tol.max(node.p.dist(ev.p) + self.tol);
            if let Some((s, v)) = ev.vert {
                if node.vert[s as usize].is_none() {
                    node.vert[s as usize] = v;
                }
                if node.vert[0].is_some() && node.vert[1].is_some() {
                    node.shared = true;
                }
                self.vert_node[s as usize].insert(v.0, k);
            }
            node.shared |= ev.shared;
            for &(e, t) in &ev.edges {
                self.edges[e as usize].nodes.push((t, k));
            }
            for &f in &ev.faces {
                let inner = &mut self.faces[f as usize].inner;
                if !inner.contains(&k) {
                    inner.push(k);
                }
            }
        }
    }

    /// Adds the end vertices of every edge, and every other node that lies on
    /// it, so that "node on edge" is one relation for the rest of the work.
    fn close_edges(&mut self) {
        let mut by_x: Vec<(f64, u32)> =
            self.nodes.iter().enumerate().map(|(i, n)| (n.p.x, i as u32)).collect();
        by_x.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let grow = self.nodes.iter().map(|n| n.tol).fold(self.tol, f64::max);
        #[allow(clippy::needless_range_loop)]
        for e in 0..self.edges.len() {
            let ed = &self.edges[e];
            let geom = &ed.edge.geom;
            let ring = ed.edge.is_ring();
            let mut list: SmallVec<[(f64, u32); 4]> = SmallVec::new();
            let ends = ed.edge.v.map(|v| {
                if v.is_none() { NONE } else { self.vert_node[ed.side as usize][&v.0] }
            });
            let mut push = |t: f64, k: u32| {
                if k != ends[0] && k != ends[1] && list.iter().all(|x| x.1 != k) {
                    list.push((t, k));
                }
            };
            for &(t, k) in &ed.nodes {
                let t = if ring { wrap(t, geom.t0, geom.t1 - geom.t0) } else { t };
                push(t, k);
            }
            let bb = geom.bbox.grow(grow);
            let from = by_x.partition_point(|x| x.0 < bb.min.x);
            for &(x, k) in &by_x[from..] {
                if x > bb.max.x {
                    break;
                }
                let node = &self.nodes[k as usize];
                // Vertices of the same body are where they are.
                if !bb.contains(node.p) || (node.vert[ed.side as usize].is_some() && !node.shared) {
                    continue;
                }
                let (t, d) = geom.nearest(node.p);
                if d <= node.tol && (ring || (t > geom.t0 && t < geom.t1)) {
                    push(t, k);
                }
            }
            if !ring {
                list.push((geom.t0, ends[0]));
                list.push((geom.t1, ends[1]));
            }
            list.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            for &(_, k) in &list {
                if self.touched_by(k, ed.side) {
                    self.nodes[k as usize].shared = true;
                }
            }
            self.edges[e].nodes = list;
        }
    }

    /// Whether a node already belongs to the body on the other side.
    fn touched_by(&self, k: u32, side: u8) -> bool {
        self.nodes[k as usize].vert[1 - side as usize].is_some()
    }

    /// The stretches of an edge between its nodes.
    fn spans(&self, e: usize) -> SmallVec<[(f64, f64, u32, u32); 4]> {
        let ed = &self.edges[e];
        let geom = &ed.edge.geom;
        let nodes = &ed.nodes;
        let mut spans = SmallVec::new();
        if ed.edge.is_ring() {
            let n = nodes.len();
            if n == 0 {
                spans.push((geom.t0, geom.t1, NONE, NONE));
            }
            for i in 0..n {
                let (t, k) = nodes[i];
                let (mut u, l) = nodes[(i + 1) % n];
                if i + 1 == n {
                    u += geom.t1 - geom.t0;
                }
                spans.push((t, u, k, l));
            }
        } else {
            for w in nodes.windows(2) {
                spans.push((w[0].0, w[1].0, w[0].1, w[1].1));
            }
        }
        spans
    }

    fn cut_edges(&mut self) {
        let mut index: IdMap<u64, SmallVec<[u32; 2]>> = Default::default();
        // Edges of the first body come first, so that a shared piece runs in
        // the direction of its edge and can stand for it in the result.
        for side in 0..2 {
            for e in 0..self.edges.len() {
                if self.edges[e].side == side {
                    self.cut_edge(e, &mut index);
                }
            }
        }
    }

    fn cut_edge(&mut self, e: usize, index: &mut IdMap<u64, SmallVec<[u32; 2]>>) {
        let spans = self.spans(e);
        let (side, id, edge) = (self.edges[e].side as usize, self.edges[e].id, self.edges[e].edge);
        let geom = &edge.geom;
        let mut mine: SmallVec<[(u32, bool); 4]> = SmallVec::new();
        let mut changed = spans.len() != 1;
        for (t0, t1, n0, n1) in spans {
            let whole = t0 == geom.t0 && t1 == geom.t1;
            let g = if whole {
                geom.clone()
            } else {
                Arc::new(EdgeGeom::new(geom.curve.clone(), t0, t1))
            };
            if n0 == n1 && n0 != NONE && g.bbox.diagonal() <= 4.0 * self.nodes[n0 as usize].tol {
                changed = true;
                continue;
            }
            changed |= !whole;
            let list = index.entry(pair_key(n0.min(n1), n0.max(n1))).or_default();
            let found = list
                .iter()
                .copied()
                .find(|&p| same_piece(&self.pieces[p as usize].geom, &g, 4.0 * self.tol));
            let (p, dir) = match found {
                Some(p) => {
                    let q = &self.pieces[p as usize];
                    let dir = if n0 != n1 {
                        q.n[0] == n0
                    } else {
                        let (x, d) = g.curve.d1(g.mid_param());
                        let (u, _) = q.geom.nearest(x);
                        q.geom.curve.d1(u).1.dot(d) > 0.0
                    };
                    (p, dir)
                }
                None => {
                    self.pieces.push(Piece::new(g, [n0, n1]));
                    let p = self.pieces.len() as u32 - 1;
                    list.push(p);
                    (p, true)
                }
            };
            let q = &mut self.pieces[p as usize];
            if q.src[side].is_some() {
                // Two edges of one body run together.
                changed = true;
            }
            q.src[side] = id;
            if whole && dir {
                q.whole[side] = id;
            }
            mine.push((p, dir));
        }
        self.edges[e].changed = changed;
        for u in &edge.uses {
            // Every face at a changed edge gets a new boundary.
            let f = match self.face_ix[side].get(&u.face.0) {
                Some(&f) => f,
                None if changed => self.add_face(side, u.face),
                None => continue,
            };
            for &(p, dir) in &mine {
                self.pieces[p as usize].fins.push(PFin {
                    face: f,
                    fwd: u.fwd == dir,
                    inner: false,
                });
            }
        }
        self.edges[e].pieces = mine;
    }

    /// Finds the loops that need a new boundary, and makes pieces for all of
    /// their edges.
    fn find_cut_loops(&mut self) {
        let mut touched: Vec<SmallVec<[u32; 4]>> = vec![smallvec![]; self.faces.len()];
        for (p, piece) in self.pieces.iter().enumerate() {
            for f in piece.fins.iter().filter(|f| f.inner && f.fwd) {
                self.faces[f.face as usize].cuts.push(p as u32);
                touched[f.face as usize].extend(piece.n.iter().copied().filter(|&n| n != NONE));
            }
        }
        // Edges whose loop has to be found, by face.
        let mut marked: Vec<SmallVec<[EdgeId; 4]>> = vec![smallvec![]; self.faces.len()];
        for ed in &self.edges {
            for u in &ed.edge.uses {
                let Some(&f) = self.face_ix[ed.side as usize].get(&u.face.0) else { continue };
                let at = &touched[f as usize];
                if ed.changed || ed.nodes.iter().any(|n| at.contains(&n.1)) {
                    marked[f as usize].push(ed.id);
                }
            }
        }
        for f in 0..self.faces.len() {
            if marked[f].is_empty() {
                continue;
            }
            let (side, face) = (self.faces[f].side as usize, self.faces[f].face);
            let mut cut: SmallVec<[u32; 2]> = SmallVec::new();
            if face.loops.len() == 1 {
                cut.push(0);
            } else {
                for &e in &marked[f] {
                    let bb = self.bodies[side].edge(e).geom.bbox;
                    for (i, l) in face.loops.iter().enumerate() {
                        if !cut.contains(&(i as u32))
                            && self.faces[f].chart.loops[i].bbox.overlaps(&bb)
                            && l.iter().any(|x| x.edge == e)
                        {
                            cut.push(i as u32);
                        }
                    }
                }
                cut.sort_unstable();
            }
            for &i in &cut {
                for fin in face.loops[i as usize].iter() {
                    if !self.edge_ix[side].contains_key(&fin.edge.0) {
                        self.keep_edge(side, fin.edge);
                    }
                }
            }
            self.faces[f].cut = cut;
        }
    }

    /// Adds an edge that nothing touches, as a single piece.
    pub fn keep_edge(&mut self, side: usize, id: EdgeId) -> u32 {
        let e = self.add_edge(side, id) as usize;
        let edge = self.edges[e].edge;
        let ends = edge.v.map(|v| if v.is_none() { NONE } else { self.node_of(side, v) });
        let geom = edge.geom.clone();
        if ends[0] != NONE {
            self.edges[e].nodes = smallvec![(geom.t0, ends[0]), (geom.t1, ends[1])];
        }
        let mut piece = Piece::new(geom, ends);
        piece.src[side] = id;
        piece.whole[side] = id;
        for u in &edge.uses {
            if let Some(&f) = self.face_ix[side].get(&u.face.0) {
                piece.fins.push(PFin { face: f, fwd: u.fwd, inner: false });
            }
        }
        self.edges[e].pieces = smallvec![(self.pieces.len() as u32, true)];
        self.pieces.push(piece);
        self.pieces.len() as u32 - 1
    }

    fn node_of(&mut self, side: usize, v: VertId) -> u32 {
        if let Some(&k) = self.vert_node[side].get(&v.0) {
            return k;
        }
        let vx = self.bodies[side].vertex(v);
        let mut vert = [VertId::NONE; 2];
        vert[side] = v;
        let k = self.nodes.len() as u32;
        self.nodes.push(Node { p: vx.p, tol: self.tol.max(vx.tol), vert, shared: false });
        self.vert_node[side].insert(v.0, k);
        k
    }

    /// Pieces of edges that run through the inside of a face of the other body.
    fn imprint_edges(&mut self) {
        for e in 0..self.edges.len() {
            for i in 0..self.edges[e].on.len() {
                let g = self.edges[e].on[i];
                for j in 0..self.edges[e].pieces.len() {
                    let p = self.edges[e].pieces[j].0 as usize;
                    if self.pieces[p].fins.iter().any(|f| f.face == g) {
                        continue;
                    }
                    let m = self.pieces[p].geom.mid();
                    if self.faces[g as usize].chart.locate(m, self.tol) == Loc::In {
                        for fwd in [true, false] {
                            self.pieces[p].fins.push(PFin { face: g, fwd, inner: true });
                        }
                    }
                }
            }
        }
    }

    /// Cuts the intersection curves of face pairs at the nodes on both faces.
    fn section_pieces(&mut self, pairs: &[(u32, u32)], met: &[SurfacePair]) {
        // Nodes on each face, boundary included.
        let mut on: Vec<SmallVec<[u32; 8]>> =
            self.faces.iter().map(|f| f.inner.iter().copied().collect()).collect();
        for ed in &self.edges {
            for u in &ed.edge.uses {
                if let Some(&f) = self.face_ix[ed.side as usize].get(&u.face.0) {
                    on[f as usize].extend(ed.nodes.iter().map(|n| n.1));
                }
            }
        }
        for l in &mut on {
            l.sort_unstable();
            l.dedup();
        }
        let jobs: Vec<(u32, u32, &SectionPiece)> = pairs
            .iter()
            .zip(met)
            .filter_map(|(&(x, y), m)| match m {
                SurfacePair::Meets { curves, .. } => Some(curves.iter().map(move |c| (x, y, c))),
                _ => None,
            })
            .flatten()
            .collect();
        let made = map(&jobs, |&(x, y, c)| self.cut_section(x, y, c, &on));
        for (&(x, y, _), pieces) in jobs.iter().zip(made) {
            for (g, n) in pieces {
                let mut piece = Piece::new(Arc::new(g), n);
                for face in [x, y] {
                    for fwd in [true, false] {
                        piece.fins.push(PFin { face, fwd, inner: true });
                    }
                }
                self.pieces.push(piece);
            }
        }
    }

    fn cut_section(
        &self,
        x: u32,
        y: u32,
        c: &SectionPiece,
        on: &[SmallVec<[u32; 8]>],
    ) -> SmallVec<[(EdgeGeom, [u32; 2]); 2]> {
        let (f, g) = (&self.faces[x as usize], &self.faces[y as usize]);
        let mut ts: SmallVec<[(f64, u32); 8]> = SmallVec::new();
        let whole = EdgeGeomRef { curve: &c.curve, t0: c.t0, t1: c.t1 };
        let (l, r) = (&on[x as usize], &on[y as usize]);
        let (mut i, mut j) = (0, 0);
        while i < l.len() && j < r.len() {
            match l[i].cmp(&r[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    let node = &self.nodes[l[i] as usize];
                    let (t, d) = whole.nearest(node.p, c.closed);
                    if d <= node.tol + 2.0 * self.tol {
                        ts.push((t, l[i]));
                    }
                    i += 1;
                    j += 1;
                }
            }
        }
        ts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let inside = |t: f64| {
            let m = c.curve.eval(t);
            f.bbox.grow(self.tol).contains(m)
                && g.bbox.grow(self.tol).contains(m)
                && f.chart.locate(m, self.tol) == Loc::In
                && g.chart.locate(m, self.tol) == Loc::In
        };
        let mut out = SmallVec::new();
        let n = ts.len();
        if n == 0 {
            if c.closed && inside(c.t0 + 0.4831 * (c.t1 - c.t0)) {
                out.push((EdgeGeom::new(c.curve.clone(), c.t0, c.t1), [NONE; 2]));
            }
            return out;
        }
        let period = c.t1 - c.t0;
        for i in 0..if c.closed { n } else { n - 1 } {
            let (a, k) = ts[i];
            let (mut b, l) = ts[(i + 1) % n];
            if i + 1 == n {
                b += period;
            }
            if k == l && n > 1 && c.curve.eval(a).dist(c.curve.eval(0.5 * (a + b))) < 4.0 * self.tol {
                continue;
            }
            if inside(a + 0.4831 * (b - a)) {
                out.push((EdgeGeom::new(c.curve.clone(), a, b), [k, l]));
            }
        }
        out
    }
}

struct EdgeGeomRef<'a> {
    curve: &'a Curve,
    t0: f64,
    t1: f64,
}

impl EdgeGeomRef<'_> {
    fn nearest(&self, p: Point, closed: bool) -> (f64, f64) {
        let mut t = self.curve.project(p, self.t0);
        if !closed {
            t = t.clamp(self.t0, self.t1);
        }
        (t, self.curve.eval(t).dist(p))
    }
}

pub fn find(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

fn wrap(t: f64, lo: f64, period: f64) -> f64 {
    t - ((t - lo) / period).floor() * period
}

/// Whether two pieces between the same nodes follow the same path.
fn same_piece(a: &EdgeGeom, b: &EdgeGeom, tol: f64) -> bool {
    if !a.bbox.grow(tol).overlaps(&b.bbox) {
        return false;
    }
    [0.4831, 0.2017, 0.7613].iter().all(|k| {
        let p = b.curve.eval(b.t0 + k * (b.t1 - b.t0));
        a.nearest(p).1 <= tol
    })
}

/// Parameters where a curve crosses an edge that lies in the same surface.
fn crossings(c: &Curve, t0: f64, t1: f64, e: &EdgeGeom, s: &Surface, tol: f64) -> Params {
    // A surface that stands on the edge, square to the face.
    let m = e.mid();
    let n = s.normal(m);
    let wall = match &e.curve {
        Curve::Line { d, .. } => Some(Surface::plane(m, d.cross(n))),
        curve => match curve.plane() {
            Some((o, z)) if z.cross(n).norm() > 0.1 || !s.is_plane() => Some(Surface::plane(o, z)),
            _ => match curve {
                Curve::Circle { f, r } => Some(Surface::Cylinder { f: *f, r: *r }),
                _ => None,
            },
        },
    };
    let z = match wall {
        Some(w) => curve_surface(c, t0, t1, &w, tol),
        None => {
            // Signed distance from the edge within the surface.
            let g = |t: f64| {
                let p = c.eval(t);
                let u = e.curve.project(p, e.t0);
                let (q, d) = e.curve.d1(u);
                (p - q).dot(s.normal(q).cross(d.unit()))
            };
            let mut turning = Params::new();
            let k = 6;
            for i in 0..k {
                let a = t0 + (t1 - t0) * i as f64 / k as f64;
                let b = t0 + (t1 - t0) * (i + 1) as f64 / k as f64;
                poly::turning_points_of(&g, a, b, tol, &mut turning);
                turning.push(b);
            }
            zeros(g, t0, t1, &turning, tol)
        }
    };
    z.points().iter().filter(|z| z.crosses()).map(|z| z.t).collect()
}

