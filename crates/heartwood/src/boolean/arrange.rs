//! Nodes and edge pieces: everything the two boundaries have in common.

use super::loose::{WIDE, lies};
use super::{BooleanError, boxes_meet};
use crate::bvh::Bvh;
use crate::geom::{Curve, Surface};
use crate::intersect::{SectionPiece, SurfacePair, curve_surface, intersect_surfaces};
use crate::math::poly::{self, Params, Zeros, zeros};
use crate::math::vec::vec3;
use crate::math::{Aabb, Point, Vec3};
use crate::par::{gather, map};
use crate::topo::{Body, Chart, Edge, EdgeGeom, EdgeId, Face, FaceId, Loc, Loop, VertId};
use smallvec::{SmallVec, smallvec};
use std::collections::HashMap;
use std::f64::consts::SQRT_2;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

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
#[derive(Clone)]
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
    /// An edge or a vertex of the face near the other body is loose.
    pub loose: bool,
    /// Loop of each edge, made for faces with many loops.
    loop_ix: OnceLock<IdMap<u32, u32>>,
}

impl AFace<'_> {
    /// The loop that holds an edge of the face.
    pub fn loop_of(&self, e: EdgeId) -> Option<u32> {
        let loops = &self.face.loops;
        if loops.len() <= 4 {
            return loops.iter().position(|l| l.iter().any(|x| x.edge == e)).map(|l| l as u32);
        }
        let ix = self.loop_ix.get_or_init(|| {
            let of = |(i, l): (usize, &Loop)| {
                l.iter().map(|x| (x.edge.0, i as u32)).collect::<SmallVec<[_; 4]>>()
            };
            loops.iter().enumerate().flat_map(of).collect()
        });
        ix.get(&e.0).copied()
    }
}

/// An edge of either body that may touch the other body.
#[derive(Clone)]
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
    /// The edge has a gap, or ends at a vertex that reaches far.
    pub loose: bool,
}

/// A point of the arrangement.
#[derive(Clone, Debug)]
pub struct Node {
    pub p: Point,
    /// Everything within this distance touches the node.
    pub tol: f64,
    /// Vertices of the two bodies that sit here.
    pub vert: [VertId; 2],
    /// Something of both bodies passes through this node.
    pub shared: bool,
    /// The edge that pierces a face of the other body here, if nothing else
    /// happens at this node, and whether it is inside just before and after.
    pub pierce: u32,
    pub sides: [bool; 2],
}

/// Use of a piece by a face.
#[derive(Clone, Copy, Debug)]
pub struct PFin {
    /// Index into `faces`.
    pub face: u32,
    pub fwd: bool,
    /// The piece runs through the inside of the face.
    pub inner: bool,
    /// The edge of the face that the piece is part of. Not always the `src` of
    /// the piece, as two edges of one body can run together.
    pub edge: EdgeId,
}

/// A stretch of edge between two nodes. Coincident edges of both bodies share
/// one piece.
#[derive(Clone)]
pub struct Piece {
    pub geom: Arc<EdgeGeom>,
    pub n: [u32; 2],
    pub fins: SmallVec<[PFin; 4]>,
    /// The edge of each body that this piece is part of.
    pub src: [EdgeId; 2],
    /// The edge of each body that this piece is all of, in its direction.
    pub whole: [EdgeId; 2],
    /// How far apart the faces at this piece may be, for loose edges.
    pub room: f64,
}

impl Piece {
    /// A piece of an edge with a gap.
    fn new(geom: Arc<EdgeGeom>, n: [u32; 2], gap: f64) -> Piece {
        let none = [EdgeId::NONE; 2];
        let room = (1.0 + WIDE) * gap;
        Piece { geom, n, fins: smallvec![], src: none, whole: none, room }
    }

    /// Lets the piece run through the inside of a face, if it is not at the face
    /// already.
    fn cut(&mut self, face: u32) {
        if self.fins.iter().all(|f| f.face != face) {
            let edge = EdgeId::NONE;
            self.fins.extend([true, false].map(|fwd| PFin { face, fwd, inner: true, edge }));
        }
    }
}

#[derive(Clone)]
pub struct Arrangement<'a> {
    pub bodies: [&'a Body; 2],
    pub tol: f64,
    /// Something in one of the bodies is loose. Without that the numbers below
    /// have no say.
    pub loose: bool,
    /// How far boxes have to reach. An edge may be some tolerances off its faces,
    /// and boxes are made of edges, so with `tol` alone they can miss a contact.
    /// More if something is loose.
    pub slack: f64,
    /// Reach of the vertices that are loose, or at loose edges.
    pub balls: [IdMap<u32, f64>; 2],
    /// Larger gaps for the edges of faces that are flush with another one.
    pub raised: [IdMap<u32, f64>; 2],
    /// Those faces, by index, with the same gap.
    pub flush: IdMap<u32, f64>,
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
    /// Those of them where no single surface can carry both faces, because the
    /// surfaces end at different places or drift apart beyond the contact.
    pub apart: IdMap<u64, ()>,
    /// Those that can become one face although their surfaces differ. The one
    /// that stays has to be chosen.
    pub unlike: IdMap<u64, ()>,
    /// Pieces between each pair of nodes.
    between: IdMap<u64, SmallVec<[u32; 2]>>,
}

pub fn pair_key(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

/// An event waiting to become a node.
pub struct Event {
    pub p: Point,
    /// Another event within this distance is the same one.
    pub tol: f64,
    /// How far the node has to reach at least.
    pub room: f64,
    pub vert: Option<(u8, VertId)>,
    /// The vertex of each body that this event is at, however far away it is.
    pub joins: [VertId; 2],
    pub edges: SmallVec<[(u32, f64); 2]>,
    /// Faces that hold the point inside.
    pub faces: SmallVec<[u32; 2]>,
    pub shared: bool,
    /// Whether the first of `edges` is inside the other body before and after.
    pub inside: Option<[bool; 2]>,
}

pub fn arrange<'a>(a: &'a Body, b: &'a Body, tol: f64) -> Result<Arrangement<'a>, BooleanError> {
    let loose = a.loose.max(b.loose) > 0.0;
    let slack = tol + 8.0 * crate::TOL + (1.0 + 2.0 * WIDE) * (a.loose + b.loose);
    let mut ar = Arrangement {
        bodies: [a, b],
        tol,
        loose,
        slack,
        balls: Default::default(),
        raised: Default::default(),
        flush: Default::default(),
        faces: Vec::new(),
        face_ix: Default::default(),
        edges: Vec::new(),
        edge_ix: Default::default(),
        nodes: Vec::new(),
        vert_node: Default::default(),
        pieces: Vec::new(),
        same: Default::default(),
        apart: Default::default(),
        unlike: Default::default(),
        between: Default::default(),
    };
    let pairs = ar.face_pairs();
    let met: Vec<SurfacePair> = map(&pairs, 100, |&(x, y)| {
        let (f, g) = (&ar.faces[x as usize], &ar.faces[y as usize]);
        let region = ar.overlap(x, y);
        if loose && let Some(same) = ar.flush(x, y) {
            return SurfacePair::Coincident(same);
        }
        intersect_surfaces(&f.face.surface, &g.face.surface, &region, tol)
    });
    for (&(x, y), m) in pairs.iter().zip(&met) {
        match m {
            SurfacePair::Coincident(s) => {
                let sense = |f: u32| ar.faces[f as usize].face.sense;
                let out = *s == (sense(x) == sense(y));
                ar.same.insert(pair_key(x, y), out);
                let free = |f: u32| ar.faces[f as usize].face.surface.free();
                let apart = match (free(x), free(y)) {
                    (Some(a), Some(b)) => !a.ends_with(b, tol),
                    (a, b) => a.is_some() || b.is_some(),
                };
                // Coincidence is decided where the faces are near each other, but
                // one surface has to serve both of them as a whole.
                let off = if apart { f64::INFINITY } else { ar.stray(x, y).max(ar.stray(y, x)) };
                let fits = || loose && !apart && ar.fits(x, y) && ar.fits(y, x);
                if off > crate::TOL && !fits() {
                    ar.apart.insert(pair_key(x, y), ());
                } else if off > 0.0 {
                    ar.unlike.insert(pair_key(x, y), ());
                }
            }
            SurfacePair::Unknown => return Err(BooleanError::Surfaces),
            SurfacePair::Meets { .. } => {}
        }
    }
    let mut events = ar.edge_events(&pairs, &met);
    ar.singular_events(&pairs, &met, &mut events);
    ar.make_nodes(events)?;
    ar.close_edges();
    ar.cut_edges();
    ar.imprint_edges();
    ar.section_pieces(&pairs, &met)?;
    ar.find_cut_loops();
    Ok(ar)
}

/// A distance cannot change faster than the point moves, so a box whose centre
/// is far from a surface compared with its size does not touch the surface.
fn box_may_touch(s: &Surface, b: &Aabb, tol: f64) -> bool {
    if let Some(s) = s.free() {
        return s.may_reach(&b.grow(tol));
    }
    s.dist(b.center()).abs() <= 0.5 * b.diagonal() + tol
}

impl<'a> Arrangement<'a> {
    /// How far face `x` gets from its surface if it takes on that of face `y`.
    /// Zero if the two surfaces are the same but for rounding.
    ///
    /// On planes the distance is largest at an edge. On curved faces the edges do
    /// not show it, so there the surfaces have to agree over the whole face.
    pub fn stray(&self, x: u32, y: u32) -> f64 {
        let (f, s) = (&self.faces[x as usize], &self.faces[y as usize].face.surface);
        let own = &f.face.surface;
        // A thousand of these add up to a tolerance.
        if own.free().is_some() || own.coincides(s, &f.bbox, 1e-3 * crate::TOL).is_some() {
            return 0.0;
        }
        if !own.is_plane() && own.coincides(s, &f.bbox, crate::TOL).is_none() {
            return f64::INFINITY;
        }
        let far = |g: &EdgeGeom| {
            // Along a line the distance is largest at an end.
            let n = if matches!(g.curve, Curve::Line { .. }) { 1 } else { 8 };
            let at = |i: i32| {
                let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / n as f64);
                let d = s.dist(p).abs();
                // An edge that comes no farther from its face does not count.
                if d <= own.dist(p).abs() { 0.0 } else { d }
            };
            (0..=n).map(at).fold(0.0, f64::max)
        };
        let body = self.bodies[f.side as usize];
        f.face.fins().map(|fin| far(&body.edge(fin.edge).geom)).fold(0.0, f64::max)
    }

    /// Whether face `x` can take on the surface of face `y`. Loose edges have room for
    /// one that is as close to them as they say.
    pub fn fits(&self, x: u32, y: u32) -> bool {
        let (f, g) = (&self.faces[x as usize], &self.faces[y as usize]);
        self.stray(x, y) <= crate::TOL
            || (self.loose && lies(self.bodies[f.side as usize], f, g, self.tol))
    }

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
                loose: false,
                loop_ix: OnceLock::new(),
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
                loose: false,
            });
            edges.len() as u32 - 1
        })
    }

    /// Pairs of faces that may touch, as indices into `faces`.
    fn face_pairs(&mut self) -> Vec<(u32, u32)> {
        let [a, b] = self.bodies;
        let tol = self.slack;
        let abox = a.bbox();
        let theirs: Vec<(FaceId, &Face)> = b
            .faces()
            .filter(|x| boxes_meet(&abox, &b.face_bbox(x.0), tol))
            .collect();
        let mut raw: Vec<(FaceId, FaceId)> = gather(&theirs, 500, |&(gid, g), raw| {
            let gb = b.face_bbox(gid);
            a.index.overlapping(a, &gb.grow(tol), |fid| {
                let fb = a.face_bbox(fid);
                let overlap = fb.grow(tol).intersection(gb.grow(tol));
                if box_may_touch(&a.face(fid).surface, &overlap, tol)
                    && box_may_touch(&g.surface, &overlap, tol)
                {
                    raw.push((fid, gid));
                }
            });
        });
        raw.sort_unstable();
        raw.dedup();
        raw.into_iter().map(|(f, g)| (self.add_face(0, f), self.add_face(1, g))).collect()
    }

    /// Crossings of edges with faces of the other body.
    fn edge_events(&mut self, pairs: &[(u32, u32)], met: &[SurfacePair]) -> Vec<Event> {
        let tol = self.slack;
        // Which edge has to be tested against which face, each once.
        let mut asks = vec![0; self.faces.len()];
        for &(x, y) in pairs {
            asks[x as usize] += 1;
            asks[y as usize] += 1;
        }
        let numbers: Vec<u32> = (0..pairs.len() as u32).collect();
        let near = gather(&numbers, 400, |&i, near| {
            let (x, y) = pairs[i as usize];
            let same = matches!(met[i as usize], SurfacePair::Coincident(_));
            for (f, g) in [(x, y), (y, x)] {
                let (f, g) = (f as usize, &self.faces[g as usize]);
                let (gb, gs) = (g.bbox.grow(tol), &g.face.surface);
                let f = (&self.faces[f], asks[f]);
                f.0.chart.fins_near(&gb, f.1, |lp, fin, bb| {
                    if same || box_may_touch(gs, bb, tol) {
                        near.push((
                            f.0.side,
                            f.0.face.loops[lp as usize][fin as usize].edge,
                            i,
                            same,
                        ));
                    }
                });
            }
        });
        let mut tests: Vec<(u32, u32, bool)> = near
            .into_iter()
            .map(|(side, e, i, same)| {
                let (x, y) = pairs[i as usize];
                (self.add_edge(side as usize, e), if side == 0 { y } else { x }, same)
            })
            .collect();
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
        let mut loose = Vec::new();
        if self.loose {
            self.find_loose(pairs, met);
            loose = self.loose_vertices(&tests);
        }

        let (tests, on): (Vec<_>, Vec<_>) = tests.into_iter().partition(|t| !t.2);
        let lies = Mutex::new(on.into_iter().map(|t| (t.0, t.1)).collect::<Vec<_>>());
        let mut events = gather(&tests, 300, |&(e, g, _), out| {
            if !self.edge_face(e, g, out) {
                lies.lock().unwrap().push((e, g));
            }
        });
        events.extend(gather(&loose, 300, |&(side, v, g), out| {
            self.vertex_face(side as usize, v, g, out)
        }));
        let mut lies = lies.into_inner().unwrap();
        lies.sort_unstable();
        for (e, g) in lies {
            self.edges[e as usize].on.push(g);
        }
        // Edges that lie in a face still have to be crossed with the edges of
        // that face, where the face beyond the edge does not do it for them.
        let mut coplanar: Vec<(u32, u32)> = Vec::new();
        let mut asks = vec![0; self.faces.len()];
        for (e, ed) in self.edges.iter().enumerate() {
            for &g in &ed.on {
                coplanar.push((e as u32, g));
                asks[g as usize] += 1;
            }
        }
        events.extend(gather(&coplanar, 400, |&(e, g), out| {
            self.edge_edges(e, g, asks[g as usize], out)
        }));
        events
    }

    /// The loose vertices at the ends of the edges, each with the faces that its
    /// edges are tested against.
    #[cold]
    fn loose_vertices(&self, tests: &[(u32, u32, bool)]) -> Vec<(u8, VertId, u32)> {
        let mut out = Vec::new();
        for &(e, g, _) in tests {
            let ed = &self.edges[e as usize];
            let balls = &self.balls[ed.side as usize];
            let ends = ed.edge.v.iter().filter(|v| balls.contains_key(&v.0));
            out.extend(ends.map(|&v| (ed.side, v, g)));
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Events of one edge against one face. Returns `false` when the edge lies
    /// in the surface of the face.
    fn edge_face(&self, e: u32, g: u32, out: &mut Vec<Event>) -> bool {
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
        let zs = match curve_surface(&geom.curve, t0, t1, s, self.width(ed)) {
            Zeros::Everywhere => return false,
            Zeros::At(z) => z,
        };
        let loose = ed.loose || face.loose;
        for z in zs {
            // An edge that only touches the face counts too: curves on both
            // sides of it may meet at that point.
            let at_end = z.before == 0 || z.after == 0;
            let (p, d) = geom.curve.d1(z.t);
            let sin = d.unit().dot(s.normal(p)).abs();
            let etol = tol / sin.clamp(0.05, 1.0);
            let mut ev = Event::new(p, etol);
            if loose {
                // One of many edges with this end. All of them leave it to the
                // vertex.
                let held = [0, 1].map(|k| !ring && self.held_by_end(e, k, z.t, s));
                for (v, _) in ed.edge.v.iter().zip(held).filter(|x| x.1) {
                    if !self.balls[ed.side as usize].contains_key(&v.0) {
                        self.vertex_face(ed.side as usize, *v, g, out);
                    }
                }
                if held[0] || held[1] {
                    continue;
                }
                if self.edge_rim(e, z.t, g, sin, out) {
                    continue;
                }
            }
            if at_end && !ring {
                // The end vertex is on the surface.
                let v = ed.edge.v[(z.after == 0) as usize];
                ev.p = self.bodies[ed.side as usize].vertex(v).p;
                ev.tol = tol;
            } else {
                ev.edges.push((e, z.t));
            }
            let loc = match loose {
                true if face.chart.contains(p) => Loc::In,
                true => Loc::Out,
                false => face.chart.locate(ev.p, tol),
            };
            match loc {
                Loc::Out => continue,
                Loc::In => {
                    ev.faces.push(g);
                    if z.before != 0 && z.after != 0 {
                        ev.inside = Some([z.before, z.after].map(|b| (b > 0) != face.face.sense));
                    }
                }
                Loc::On { lp, fin, t } => {
                    let id = face.face.loops[lp as usize][fin as usize].edge;
                    if let Some(&k) = self.edge_ix[face.side as usize].get(&id.0) {
                        let gg = &self.edges[k as usize].edge.geom;
                        // Ends are found through their vertices.
                        let ends =
                            [gg.t0, gg.t1].iter().any(|&u| gg.curve.eval(u).dist(ev.p) <= etol);
                        if !ends || self.edges[k as usize].edge.is_ring() {
                            ev.edges.push((k, t));
                        }
                    }
                }
            }
            out.push(ev);
        }
        true
    }

    /// Crossings of an edge with the boundary of a face it lies in, for the
    /// parts of the boundary where the next face continues smoothly. `asks` is
    /// how many edges lie in the face.
    fn edge_edges(&self, e: u32, g: u32, asks: usize, out: &mut Vec<Event>) {
        let tol = self.tol;
        let ed = &self.edges[e as usize];
        let geom = &ed.edge.geom;
        let face = &self.faces[g as usize];
        let body = self.bodies[face.side as usize];
        let mut near: SmallVec<[(u32, u32); 16]> = SmallVec::new();
        face.chart.fins_near(&geom.bbox.grow(self.slack), asks, |lp, fin, _| near.push((lp, fin)));
        // The order does not depend on whether the face has a tree.
        near.sort_unstable();
        for (lp, fin) in near {
            let fin = face.face.loops[lp as usize][fin as usize];
            let other = body.edge(fin.edge);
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
            for t in crossings(&geom.curve, geom.t0, geom.t1, &other.geom, &face.face.surface, tol)
            {
                if self.loose && (ed.loose || self.edges[k as usize].loose) {
                    out.extend(self.edge_edge(e, t, k, 1.0));
                    continue;
                }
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
    }

    /// Points where branches of a surface intersection cross or end.
    fn singular_events(&self, pairs: &[(u32, u32)], met: &[SurfacePair], events: &mut Vec<Event>) {
        for (&(x, y), m) in pairs.iter().zip(met) {
            let SurfacePair::Meets { singular, .. } = m else { continue };
            for &p in singular {
                let mut ev = Event::new(p, 2.0 * self.tol);
                let mut inside = true;
                for f in [x, y] {
                    match self.faces[f as usize].chart.locate_wide(p, self.tol, WIDE) {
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

    /// Joins events and vertices that are within tolerance into nodes. Fails if a row
    /// of them, each within the tolerance of the next, reaches farther than that.
    fn make_nodes(&mut self, mut events: Vec<Event>) -> Result<(), BooleanError> {
        events.reserve(self.edges.len());
        let mut seen: [IdMap<u32, ()>; 2] = Default::default();
        for ed in &self.edges {
            for v in ed.edge.v {
                if v.is_some() && seen[ed.side as usize].insert(v.0, ()).is_none() {
                    let vx = self.bodies[ed.side as usize].vertex(v);
                    let mut ev = Event::new(vx.p, self.tol.max(vx.tol));
                    if let Some(&r) = self.balls[ed.side as usize].get(&v.0) {
                        // What touches it has been found already.
                        (ev.tol, ev.room) = (self.tol, r);
                    }
                    ev.vert = Some((ed.side, v));
                    ev.shared = false;
                    events.push(ev);
                }
            }
        }
        let n = events.len();
        // Sorted along a direction in which the points of regular patterns do
        // not line up.
        let skew = vec3(0.6172, 0.5383, 0.5738).unit();
        let key: Vec<f64> = events.iter().map(|e| e.p.dot(skew)).collect();
        let mut order: Vec<u32> = (0..n as u32).collect();
        order.sort_unstable_by(|&i, &j| key[i as usize].total_cmp(&key[j as usize]));
        let reach = events.iter().map(|e| e.tol).fold(0.0, f64::max);
        // Loose things have met already, within the sum of what both may be off, and
        // name each other. What is left are exact points. They have to agree with
        // the test for faces on one surface, so there is one tolerance for both.
        let mut up: Vec<u32> = (0..n as u32).collect();
        for (k, &i) in order.iter().enumerate() {
            let a = &events[i as usize];
            for &j in &order[k + 1..] {
                let b = &events[j as usize];
                if key[j as usize] - key[i as usize] > a.tol + reach {
                    break;
                }
                if a.p.dist(b.p) <= a.tol.max(b.tol) {
                    let (x, y) = (find(&mut up, i), find(&mut up, j));
                    up[x.max(y) as usize] = x.min(y);
                }
            }
        }
        if self.loose {
            let mut at: [IdMap<u32, u32>; 2] = Default::default();
            for (i, e) in events.iter().enumerate() {
                if let Some((s, v)) = e.vert {
                    at[s as usize].insert(v.0, i as u32);
                }
            }
            for (i, e) in events.iter().enumerate() {
                for (at, v) in at.iter().zip(e.joins) {
                    let Some(&j) = at.get(&v.0) else { continue };
                    let (x, y) = (find(&mut up, i as u32), find(&mut up, j));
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
            let (ev, at) = (&events[i as usize], &events[best[r] as usize]);
            if ev.p.dist(at.p) > ev.tol.max(at.tol).max(ev.room + at.room) {
                return Err(BooleanError::Crowded);
            }
            let first = number[r] == NONE;
            if first {
                number[r] = self.nodes.len() as u32;
                self.nodes.push(Node {
                    p: events[best[r] as usize].p,
                    tol: self.tol,
                    vert: [VertId::NONE; 2],
                    shared: false,
                    pierce: NONE,
                    sides: [false; 2],
                });
            }
            let k = number[r];
            let ev = &events[i as usize];
            let node = &mut self.nodes[k as usize];
            // Only where nothing else happens.
            match ev.inside {
                Some(inside) if first => (node.pierce, node.sides) = (ev.edges[0].0, inside),
                _ => node.pierce = NONE,
            }
            node.tol = node.tol.max(node.p.dist(ev.p) + self.tol.max(ev.room));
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
                self.faces[f as usize].inner.push(k);
            }
        }
        for f in &mut self.faces {
            f.inner.sort_unstable();
            f.inner.dedup();
        }
        Ok(())
    }

    /// Adds the end vertices of every edge, and every other node that lies on
    /// it, so that "node on edge" is one relation for the rest of the work.
    fn close_edges(&mut self) {
        let points = self.nodes.iter().enumerate();
        let points = points.map(|(i, n)| (Aabb { min: n.p, max: n.p }, i as u32)).collect();
        let tree = Bvh::new(points);
        let grow = self.nodes.iter().map(|n| n.tol).fold(self.tol, f64::max);
        let grow = if self.loose { grow + self.slack } else { grow };
        let lists = map(&self.edges, 300, |ed| {
            let mut near: SmallVec<[u32; 16]> = SmallVec::new();
            let geom = &ed.edge.geom;
            let ring = ed.edge.is_ring();
            let mut list: SmallVec<[(f64, u32); 4]> = SmallVec::new();
            let ends = ed
                .edge
                .v
                .map(|v| if v.is_none() { NONE } else { self.vert_node[ed.side as usize][&v.0] });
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
            tree.visit(|b| b.overlaps(&bb), |k| near.push(k));
            near.sort_unstable();
            for &k in &near {
                let node = &self.nodes[k as usize];
                // Vertices of the same body are where they are.
                if k == ends[0]
                    || k == ends[1]
                    || (node.vert[ed.side as usize].is_some() && !node.shared)
                {
                    continue;
                }
                let (t, d) = geom.nearest(node.p);
                if d <= node.tol + WIDE * self.gap(ed) && (ring || (t > geom.t0 && t < geom.t1)) {
                    push(t, k);
                }
            }
            if !ring {
                list.push((geom.t0, ends[0]));
                list.push((geom.t1, ends[1]));
            }
            list.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            list
        });
        for (e, list) in lists.into_iter().enumerate() {
            let side = self.edges[e].side;
            for &(_, k) in &list {
                if self.touched_by(k, side) {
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
        // At least one for each edge. A short list still ends at the size to which
        // it would have grown.
        self.pieces.reserve(self.edges.len().next_multiple_of(8));
        // Edges of the first body come first, so that a shared piece runs in
        // the direction of its edge and can stand for it in the result.
        for side in 0..2 {
            for e in 0..self.edges.len() {
                if self.edges[e].side == side {
                    self.cut_edge(e);
                }
            }
        }
        // Every face at a changed edge gets a new boundary. All of them have to
        // be known before the first piece hears about its faces.
        for e in 0..self.edges.len() {
            let AEdge { side, edge, changed, .. } = self.edges[e];
            for u in edge.uses.iter().filter(|_| changed) {
                self.add_face(side as usize, u.face);
            }
        }
        for side in 0..2 {
            for e in 0..self.edges.len() {
                if self.edges[e].side == side {
                    self.note_faces(e);
                }
            }
        }
    }

    /// How far it is from the middle of a piece in the direction `into` to another
    /// piece that lies on both faces.
    pub fn meet_again(&self, piece: &Piece, into: Vec3, f: u32, g: u32) -> f64 {
        let m = piece.geom.mid();
        let cuts = |f: u32| self.faces[f as usize].cuts.iter().map(|&p| &self.pieces[p as usize]);
        let on = |p: &Piece, f: u32| p.fins.iter().any(|x| x.face == f);
        let both = cuts(f).chain(cuts(g)).filter(|p| on(p, f) && on(p, g));
        both.filter(|p| !Arc::ptr_eq(&p.geom, &piece.geom))
            .map(|p| p.geom.curve.eval(p.geom.nearest(m).0) - m)
            .filter(|d| d.dot(into) > 0.0)
            .map(Vec3::norm)
            .fold(f64::INFINITY, f64::min)
    }

    /// The piece between two nodes that follows an edge with a gap, if there is one.
    fn piece_along(&self, n: [u32; 2], g: &EdgeGeom, gap: f64) -> Option<u32> {
        let list = self.between.get(&pair_key(n[0].min(n[1]), n[0].max(n[1])))?;
        list.iter().copied().find(|&p| {
            let q = &self.pieces[p as usize];
            same_piece(&q.geom, g, 4.0 * self.tol + q.room + WIDE * gap)
        })
    }

    /// The piece between two nodes that runs where two faces meet along `g`, if there
    /// is one.
    fn piece_on_both(&self, n: [u32; 2], g: &EdgeGeom, x: u32, y: u32) -> Option<u32> {
        let [s, o] = [x, y].map(|f| &self.faces[f as usize].face.surface);
        let near = 4.0 * self.tol / steep(s, o, g.mid(), self.tol);
        let list = self.between.get(&pair_key(n[0].min(n[1]), n[0].max(n[1])))?;
        list.iter().copied().find(|&p| {
            let Piece { geom: q, room, .. } = &self.pieces[p as usize];
            let on = |s: &Surface| between(q).iter().all(|&p| s.dist(p).abs() <= self.tol + room);
            let same = |near: f64| same_piece(q, g, near + room);
            same(near) && (same(4.0 * self.tol) || (on(s) && on(o)))
        })
    }

    fn add_piece(&mut self, piece: Piece) -> u32 {
        let (p, n) = (self.pieces.len() as u32, piece.n);
        self.between.entry(pair_key(n[0].min(n[1]), n[0].max(n[1]))).or_default().push(p);
        self.pieces.push(piece);
        p
    }

    fn cut_edge(&mut self, e: usize) {
        let spans = self.spans(e);
        let (side, id, edge) = (self.edges[e].side as usize, self.edges[e].id, self.edges[e].edge);
        let (geom, gap) = (&edge.geom, self.gap(&self.edges[e]));
        let mut mine: SmallVec<[(u32, bool); 4]> = SmallVec::new();
        // A ring with a node is no longer a ring, also if the node is where the
        // ring starts.
        let mut changed = spans.len() != 1 || (edge.is_ring() && spans[0].2 != NONE);
        for (t0, t1, n0, n1) in spans {
            let whole = t0 == geom.t0 && t1 == geom.t1;
            let g = if whole {
                geom.clone()
            } else {
                let g = EdgeGeom::new(geom.curve.clone(), t0, t1);
                Arc::new(if geom.gap > 0.0 { g.with_gap(geom.gap) } else { g })
            };
            if n0 == n1
                && n0 != NONE
                && g.bbox.diagonal() <= 4.0 * (self.nodes[n0 as usize].tol + gap)
            {
                changed = true;
                continue;
            }
            changed |= !whole;
            let found = self.piece_along([n0, n1], &g, gap);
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
                None => (self.add_piece(Piece::new(g, [n0, n1], gap)), true),
            };
            let q = &mut self.pieces[p as usize];
            if found.is_some() {
                q.room += (1.0 + WIDE) * gap;
            }
            if q.src[side].is_some() {
                // Two edges of one body run together. The piece stands for the
                // first one, and the faces at both get new boundaries.
                changed = true;
                self.edges[self.edge_ix[side][&q.src[side].0] as usize].changed = true;
            } else {
                q.src[side] = id;
                if whole && dir {
                    q.whole[side] = id;
                }
            }
            mine.push((p, dir));
        }
        self.edges[e].changed |= changed;
        self.edges[e].pieces = mine;
    }

    /// Tells the pieces of an edge about the faces beside it.
    fn note_faces(&mut self, e: usize) {
        let AEdge { side, id, edge, .. } = self.edges[e];
        for u in &edge.uses {
            let Some(&face) = self.face_ix[side as usize].get(&u.face.0) else { continue };
            for &(p, dir) in &self.edges[e].pieces {
                let fin = PFin { face, fwd: u.fwd == dir, inner: false, edge: id };
                self.pieces[p as usize].fins.push(fin);
            }
        }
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
        for l in &mut touched {
            l.sort_unstable();
        }
        // Edges whose loop has to be found, by face.
        let mut marked: Vec<SmallVec<[EdgeId; 4]>> = vec![smallvec![]; self.faces.len()];
        for ed in &self.edges {
            for u in &ed.edge.uses {
                let Some(&f) = self.face_ix[ed.side as usize].get(&u.face.0) else { continue };
                let at = &touched[f as usize];
                if ed.changed || ed.nodes.iter().any(|n| at.binary_search(&n.1).is_ok()) {
                    marked[f as usize].push(ed.id);
                }
            }
        }
        for f in 0..self.faces.len() {
            if marked[f].is_empty() {
                continue;
            }
            let (side, face) = (self.faces[f].side as usize, self.faces[f].face);
            let mut cut: SmallVec<[u32; 2]> =
                marked[f].iter().map(|&e| self.faces[f].loop_of(e).unwrap()).collect();
            cut.sort_unstable();
            cut.dedup();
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
        let gap = geom.gap;
        let mut piece = Piece::new(geom, ends, gap);
        piece.src[side] = id;
        piece.whole[side] = id;
        for u in &edge.uses {
            if let Some(&f) = self.face_ix[side].get(&u.face.0) {
                piece.fins.push(PFin { face: f, fwd: u.fwd, inner: false, edge: id });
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
        let tol = self.tol.max(vx.tol);
        self.nodes.push(Node { p: vx.p, tol, vert, shared: false, pierce: NONE, sides: [false; 2] });
        self.vert_node[side].insert(v.0, k);
        k
    }

    /// Pieces of edges that run through the inside of a face of the other body.
    fn imprint_edges(&mut self) {
        let inside = gather(&self.edges, 100, |ed, out| {
            for &g in &ed.on {
                for &(p, _) in &ed.pieces {
                    let piece = &self.pieces[p as usize];
                    let tol = self.tol + piece.room + WIDE * self.flush.get(&g).copied().unwrap_or(0.0);
                    if piece.fins.iter().all(|f| f.face != g)
                        && self.faces[g as usize].chart.locate_wide(piece.geom.mid(), tol, WIDE)
                            == Loc::In
                    {
                        out.push((p, g));
                    }
                }
            }
        });
        for (p, face) in inside {
            self.pieces[p as usize].cut(face);
        }
        // Where a body touches itself, one of its edges can lie inside another
        // of its faces. That face matters where the edge meets the other body.
        let numbers: Vec<u32> = (0..self.pieces.len() as u32).collect();
        let own = gather(&numbers, 300, |&p, out| {
            let piece = &self.pieces[p as usize];
            let has = |s: usize| piece.fins.iter().any(|f| self.faces[f.face as usize].side == s as u8);
            for s in (0..2).filter(|&s| piece.src[s].is_some() && has(1 - s)) {
                self.around(s, piece.geom.mid(), |f| {
                    let lies = |k: f64| {
                        let g = &piece.geom;
                        let q = g.curve.eval(g.t0 + k * (g.t1 - g.t0));
                        self.faces[f as usize].face.surface.dist(q).abs() <= self.tol + piece.room
                    };
                    if piece.fins.iter().all(|x| x.face != f)
                        && lies(0.2017)
                        && lies(0.7613)
                        && self.holds(f, piece.geom.mid(), self.tol + piece.room)
                    {
                        out.push((p, f));
                    }
                });
            }
        });
        for (p, face) in own {
            self.pieces[p as usize].cut(face);
        }
    }

    /// Faces of a body whose box is at a point.
    fn around(&self, side: usize, p: Point, mut visit: impl FnMut(u32)) {
        let body = self.bodies[side];
        body.index.overlapping(body, &Aabb { min: p, max: p }.grow(self.slack), |f| {
            if let Some(&f) = self.face_ix[side].get(&f.0) {
                visit(f);
            }
        });
    }

    /// Whether a point is inside a face, if it reaches as far as `r`.
    fn holds(&self, f: u32, p: Point, r: f64) -> bool {
        let f = &self.faces[f as usize];
        f.face.surface.dist(p).abs() <= r && f.chart.locate(p, r) == Loc::In
    }

    /// Cuts the intersection curves of face pairs at the nodes on both faces.
    fn section_pieces(
        &mut self,
        pairs: &[(u32, u32)],
        met: &[SurfacePair],
    ) -> Result<(), BooleanError> {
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
        // Where a body touches itself, a point of one edge can lie inside
        // another face.
        let numbers: Vec<u32> = (0..self.nodes.len() as u32).collect();
        let own = gather(&numbers, 300, |&k, out| {
            let node = &self.nodes[k as usize];
            let r = if self.loose { node.tol } else { self.tol };
            for s in (0..2).filter(|_| node.shared) {
                self.around(s, node.p, |f| {
                    if on[f as usize].binary_search(&k).is_err() && self.holds(f, node.p, r) {
                        out.push((f, k));
                    }
                });
            }
        });
        for (f, k) in own {
            let list = &mut on[f as usize];
            if let Err(i) = list.binary_search(&k) {
                list.insert(i, k);
            }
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
        // Edges that lie on each face of the other body.
        let mut lying: Vec<SmallVec<[u32; 4]>> = Vec::new();
        if self.loose {
            lying.resize(self.faces.len(), smallvec![]);
            for (e, ed) in self.edges.iter().enumerate() {
                ed.on.iter().for_each(|&g| lying[g as usize].push(e as u32));
            }
        }
        let made = map(&jobs, 600, |&(x, y, c)| self.cut_section(x, y, c, &on, &lying));
        for (&(x, y, _), pieces) in jobs.iter().zip(made) {
            for (g, n, cut) in pieces? {
                // The curve may end a little beside its nodes.
                for (k, q) in n.into_iter().zip([g.start(), g.end()]).filter(|x| x.0 != NONE) {
                    let node = &mut self.nodes[k as usize];
                    node.tol = node.tol.max(node.p.dist(q));
                }
                // Where a body touches itself, one of its edges can already run
                // along here.
                let p = match self.piece_on_both(n, &g, x, y) {
                    Some(p) => p,
                    None if cut == [true; 2] => self.add_piece(Piece::new(Arc::new(g), n, 0.0)),
                    None => continue,
                };
                let p = &mut self.pieces[p as usize];
                for (f, cut) in [x, y].into_iter().zip(cut) {
                    if cut && p.fins.iter().all(|x| x.face != f) {
                        p.cut(f);
                    }
                }
            }
        }
        Ok(())
    }

    fn cut_section(
        &self,
        x: u32,
        y: u32,
        c: &SectionPiece,
        on: &[SmallVec<[u32; 8]>],
        lying: &[SmallVec<[u32; 4]>],
    ) -> Result<Cuts, BooleanError> {
        let (f, g) = (&self.faces[x as usize], &self.faces[y as usize]);
        let (s, o) = (&f.face.surface, &g.face.surface);
        let mut ts: SmallVec<[(f64, u32); 8]> = SmallVec::new();
        let mut far: SmallVec<[(f64, f64, u32, f64); 2]> = SmallVec::new();
        let whole = EdgeGeomRef { curve: &c.curve, t0: c.t0, t1: c.t1 };
        let (l, r) = (&on[x as usize], &on[y as usize]);
        // A loop of a curve that crosses itself starts and ends at one node.
        let ends = [c.t0, c.t1].map(|t| c.curve.eval(t));
        let knot = !c.closed && ends[0].dist(ends[1]) <= 2.0 * self.tol;
        // Where the two ends touch each other, the place at which they do is known less
        // well along them than across. So a node there can be a little way up both.
        let strands = |p: Point, near: f64| -> Option<[f64; 2]> {
            let m = 0.5 * (c.t0 + c.t1);
            let ts = [(c.t0, c.t0, m), (c.t1, m, c.t1)].map(|(mut t, lo, hi)| {
                for _ in 0..4 {
                    let (q, d) = c.curve.d1(t);
                    t = (t + (p - q).dot(d) / d.norm2()).clamp(lo, hi);
                }
                t
            });
            let on = |t: f64| c.curve.eval(t).dist(p) <= near;
            (knot && ts[0] < m && m < ts[1] && ts.into_iter().all(on)).then_some(ts)
        };
        let (mut i, mut j) = (0, 0);
        while i < l.len() && j < r.len() {
            match l[i].cmp(&r[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    let node = &self.nodes[l[i] as usize];
                    let (t, d) = whole.nearest(node.p, c.closed);
                    let mut near = node.tol + 2.0 * self.tol;
                    if self.loose && d > near {
                        near += self.drift(s, o, node.p, c.curve.eval(t));
                    }
                    if knot && node.p.dist(ends[0]) <= near {
                        ts.extend([(c.t0, l[i]), (c.t1, l[i])]);
                    } else if let Some(two) = strands(node.p, near) {
                        ts.extend(two.map(|t| (t, l[i])));
                    } else if d <= near {
                        ts.push((t, l[i]));
                    } else {
                        let [s, o] = [f, g].map(|f| &f.face.surface);
                        let sine = steep(s, o, c.curve.eval(t), self.tol);
                        let near = node.tol + 2.0 * self.tol / sine;
                        if d <= near {
                            far.push((d, t, l[i], near));
                        }
                    }
                    i += 1;
                    j += 1;
                }
            }
        }
        // Faces that meet at a small angle can both hold a corner that is far from
        // their curve. It ends the curve if no other node there does.
        far.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        for (_, t, k, near) in far {
            let p = c.curve.eval(t);
            if ts.iter().all(|x| c.curve.eval(x.0).dist(p) > near) {
                ts.push((t, k));
            }
        }
        ts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        // An edge that lies on the other face is the cut itself. Where it is loose
        // the curve runs beside it.
        let edges: SmallVec<[u32; 4]> = [(x, y), (y, x)]
            .into_iter()
            .filter(|_| self.loose)
            .flat_map(|(x, y)| lying[y as usize].iter().map(move |&e| (e, x)))
            .filter(|&(e, x)| {
                let (id, ed) = (self.faces[x as usize].id, &self.edges[e as usize]);
                ed.side == self.faces[x as usize].side && ed.edge.uses.iter().any(|u| u.face == id)
            })
            .map(|x| x.0)
            .collect();
        let beside = |m: Point, room: f64| {
            edges.iter().any(|&e| {
                let ed = &self.edges[e as usize];
                let geom = &ed.edge.geom;
                let (u, d) = geom.nearest(m);
                d <= room * self.width(ed) || d <= room * self.drift(s, o, geom.curve.eval(u), m)
            })
        };
        // The boundary is at the nodes, so a curve that misses them a little is
        // looked at as if it went through them.
        let shift = |m: Point, (a, k): (f64, u32), (b, l): (f64, u32)| {
            let off = |t: f64, k: u32| self.nodes[k as usize].p - c.curve.eval(t);
            if self.loose { m + off(a, k) * (1.0 - 0.4831) + off(b, l) * 0.4831 } else { m }
        };
        // Whether the curve is inside each face at `m`, or `None` if it is outside of
        // one. It can also run along the boundary. `at` is the point of the curve.
        let inside = |m: Point, at: Point| {
            if ![f, g].iter().all(|f| f.bbox.grow(self.slack).contains(m)) {
                return None;
            }
            let locs = [f, g].map(|f| f.chart.locate_wide(m, self.tol, 0.0));
            (!locs.contains(&Loc::Out) && !beside(at, 1.0)).then(|| locs.map(|l| l == Loc::In))
        };
        let mut out = SmallVec::new();
        let n = ts.len();
        if n == 0 || (n == 1 && !c.closed) {
            // A curve cannot leave both faces without crossing an edge. When the edges
            // tell something else than the surfaces, no solid is right.
            let nodes = if let Curve::Section(s) = &c.curve { &s.nodes[..] } else { &[] };
            let clear = |t: f64| {
                let m = c.curve.eval(t);
                inside(m, m) == Some([true; 2])
            };
            if clear(c.t0 + 0.4831 * (c.t1 - c.t0)) {
                if !c.closed {
                    return Err(BooleanError::Surfaces);
                }
                out.push((EdgeGeom::new(c.curve.clone(), c.t0, c.t1), [NONE; 2], [true; 2]));
            } else if nodes.iter().any(|n| clear(n.t) && !beside(c.curve.eval(n.t), 4.0)) {
                // Where the surfaces almost touch, a curve strays up to twice as far
                // from a loose edge as `drift` says.
                return Err(BooleanError::Surfaces);
            }
            return Ok(out);
        }
        let period = c.t1 - c.t0;
        for i in 0..if c.closed { n } else { n - 1 } {
            let (a, k) = ts[i];
            let (mut b, l) = ts[(i + 1) % n];
            if i + 1 == n {
                b += period;
            }
            let short = if self.loose { self.nodes[k as usize].tol } else { self.tol };
            if k == l && n > 1 && c.curve.eval(a).dist(c.curve.eval(0.5 * (a + b))) < 4.0 * short {
                continue;
            }
            if self.loose && k == l && self.one_touch(s, o, &self.nodes[k as usize], |w| c.curve.eval(a + w * (b - a))) {
                continue;
            }
            let m = c.curve.eval(a + 0.4831 * (b - a));
            let Some(at) = inside(shift(m, (a, k), (b, l)), m) else { continue };
            let along = |f: u32, p: u32| {
                self.pieces[p as usize].fins.iter().any(|x| x.face == f)
            };
            let mut near = self.between.get(&pair_key(k.min(l), k.max(l))).into_iter().flatten();
            if at != [true; 2] && near.all(|&p| along(x, p) && along(y, p)) {
                continue;
            }
            let curve = EdgeGeom::new(c.curve.clone(), a, b);
            let mut cut = at;
            if at != [true; 2] {
                // The curve runs along an edge that is close to the other face for a
                // part of its length, and nothing before has told its piece about
                // that face. The piece can also be close to an edge of that face, with
                // which it does not run together.
                let Some(p) = self.piece_on_both([k, l], &curve, x, y) else { continue };
                let m = self.pieces[p as usize].geom.mid();
                for (i, (f, h)) in [(x, f), (y, g)].into_iter().enumerate() {
                    cut[i] = !along(f, p) && (at[i] || h.chart.contains(m));
                }
            }
            out.push((curve, [k, l], cut));
        }
        Ok(out)
    }
}

/// The sine of the angle at which two surfaces cross, as far as it can be used
/// to tell how far a point near both of them is from their curve.
///
/// A point at the distances `a` and `b` from two planes is at most
/// `(a + b) / sine` from their line. With a curvature of `k` that holds, but for
/// a factor of three, while `k * sqrt(a * a + b * b) <= sine * sine / 6`. For
/// `a` and `b` of one tolerance that gives the least sine below. At smaller
/// angles the surfaces almost touch, and there may be no curve near the point.
/// Flat faces have a limit too, or a corner could be anywhere.
fn steep(s: &Surface, o: &Surface, p: Point, tol: f64) -> f64 {
    let sine = s.normal(p).cross(o.normal(p)).norm();
    let bend = s.max_curvature(p).max(o.max_curvature(p));
    sine.max((6.0 * SQRT_2 * bend * tol).sqrt()).clamp(1e-3, 1.0)
}

/// Parts of a curve with the nodes at their ends, and which of the two faces they cut.
type Cuts = SmallVec<[(EdgeGeom, [u32; 2], [bool; 2]); 2]>;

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
    between(b).iter().all(|&p| a.nearest(p).1 <= tol)
}

/// Points between the ends of a piece.
fn between(g: &EdgeGeom) -> [Point; 3] {
    [0.4831, 0.2017, 0.7613].map(|k| g.curve.eval(g.t0 + k * (g.t1 - g.t0)))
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
