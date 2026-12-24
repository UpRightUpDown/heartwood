//! What meets at a vertex, in order.

use super::IdMap;
use super::strip::FLAT;
use crate::math::Vec3;
use crate::topo::{Body, Edge, EdgeId, FaceId, Fin, VertId};
use smallvec::SmallVec;

/// An edge seen from a vertex at one of its ends: 0 for the start of its curve
/// and 1 for the end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spoke {
    pub edge: EdgeId,
    pub end: usize,
}

impl Spoke {
    /// The use that runs away from the vertex.
    fn out(self) -> Fin {
        Fin { edge: self.edge, fwd: self.end == 0 }
    }
}

/// The edges and faces around a vertex, counter-clockwise seen from outside.
/// `faces[i]` lies between `spokes[i]` and the next spoke.
#[derive(Clone, Debug, Default)]
pub struct Star {
    pub vert: VertId,
    pub spokes: SmallVec<[Spoke; 6]>,
    pub faces: SmallVec<[FaceId; 6]>,
    /// Edges, vertices and faces that were drawn into the vertex.
    pub gone_edges: SmallVec<[EdgeId; 4]>,
    pub gone_verts: SmallVec<[VertId; 2]>,
    pub gone_faces: SmallVec<[FaceId; 2]>,
}

impl Star {
    pub fn new(body: &Body, first: Spoke) -> Option<Star> {
        let vert = body.edge(first.edge).v[first.end];
        let mut star = Star { vert, gone_verts: SmallVec::from_slice(&[vert]), ..Star::default() };
        let mut at = first;
        loop {
            let fin = at.out();
            let e = body.edge(at.edge);
            let face = e.uses.iter().find(|u| u.fwd == fin.fwd)?.face;
            star.spokes.push(at);
            star.faces.push(face);
            let prev = before(body, face, fin)?;
            at = Spoke { edge: prev.edge, end: prev.fwd as usize };
            if at == first {
                return Some(star);
            }
            if star.spokes.len() > 1000 {
                return None;
            }
        }
    }

    pub fn len(&self) -> usize {
        self.spokes.len()
    }

    /// The same star with spoke `i` first.
    pub fn turned(&self, i: usize) -> Star {
        let mut s = self.clone();
        s.spokes.rotate_left(i);
        s.faces.rotate_left(i);
        s
    }

    /// Shrinks the edge of spoke `i` to nothing, so that its far vertex joins
    /// this one. Spoke 0 has to stay.
    pub fn draw_in(&mut self, body: &Body, i: usize) -> Option<()> {
        let s = self.spokes[i];
        let far = Star::new(body, Spoke { edge: s.edge, end: 1 - s.end })?;
        if self.gone_verts.contains(&far.vert) || far.vert.is_none() {
            return None;
        }
        self.gone_edges.push(s.edge);
        self.gone_verts.push(far.vert);
        self.spokes.remove(i);
        self.spokes.insert_many(i, far.spokes[1..].iter().copied());
        self.faces.insert_many(i, far.faces[1..far.len() - 1].iter().copied());
        if far.len() == 1 {
            return None;
        }
        // An edge with both ends in the vertex and only one face between them
        // encloses that face, which is then gone as well.
        let mut j = 1;
        while j + 1 < self.len() {
            if self.spokes[j].edge == self.spokes[j + 1].edge {
                let face = self.faces[j];
                if body.face(face).loops.len() != 1 || self.faces[j - 1] != self.faces[j + 1] {
                    return None;
                }
                self.gone_faces.push(face);
                self.gone_edges.push(self.spokes[j].edge);
                self.spokes.drain(j..j + 2);
                self.faces.drain(j..j + 2);
                j = j.saturating_sub(1).max(1);
            } else {
                j += 1;
            }
        }
        Some(())
    }
}

/// The fin before `fin` in its loop.
fn before(body: &Body, face: FaceId, fin: Fin) -> Option<Fin> {
    for l in &body.face(face).loops {
        if let Some(i) = l.iter().position(|x| *x == fin) {
            return Some(l[(i + l.len() - 1) % l.len()]);
        }
    }
    None
}

/// Unit direction in which an edge leaves its end.
pub fn leaves(e: &Edge, end: usize) -> Vec3 {
    let g = &e.geom;
    if end == 0 { g.curve.tangent(g.t0) } else { -g.curve.tangent(g.t1) }
}

/// Outward normals at an end of an edge, on the faces before and after it.
pub fn normals(body: &Body, s: Spoke) -> [Vec3; 2] {
    let e = body.edge(s.edge);
    let p = if s.end == 0 { e.geom.start() } else { e.geom.end() };
    let of = |fwd: bool| {
        let u = e.uses.iter().find(|u| u.fwd == fwd);
        u.map_or(Vec3::ZERO, |u| body.face(u.face).normal(p))
    };
    [of(s.end != 0), of(s.end == 0)]
}

/// Whether two edges that end at one vertex continue each other: the same line
/// and the same faces, or faces that join smoothly.
pub fn continues(body: &Body, a: Spoke, b: Spoke) -> bool {
    let (d, e) = (leaves(body.edge(a.edge), a.end), leaves(body.edge(b.edge), b.end));
    if d.dot(e) > 0.0 || d.cross(e).norm() > FLAT {
        return false;
    }
    let ([a0, a1], [b0, b1]) = (normals(body, a), normals(body, b));
    let same = |x: Vec3, y: Vec3| x.dot(y) > 0.0 && x.cross(y).norm() <= FLAT;
    same(a0, b1) && same(a1, b0)
}

/// Whether the body is convex along an edge, near one of its ends.
pub fn is_convex(body: &Body, s: Spoke) -> bool {
    let [before, after] = normals(body, s);
    after.cross(leaves(body.edge(s.edge), s.end)).dot(before) < 0.0
}

/// Whether the two faces of an edge meet at an angle.
fn is_sharp(body: &Body, s: Spoke) -> bool {
    let [m, n] = normals(body, s);
    m.dot(n) < 0.0 || m.cross(n).norm() > FLAT
}

/// The given edges and all edges that continue them smoothly, such as the whole
/// outline of a plate with rounded corners. In the order in which they are
/// found, without repeats.
pub fn smooth_chain(body: &Body, edges: &[EdgeId]) -> Vec<EdgeId> {
    let mut out: Vec<EdgeId> = Vec::new();
    let mut seen: IdMap<()> = IdMap::default();
    for &e in edges {
        if seen.insert(e.0, ()).is_none() {
            out.push(e);
        }
    }
    let mut i = 0;
    while i < out.len() {
        let e = out[i];
        i += 1;
        if body.get_edge(e).is_none_or(|x| x.is_ring()) {
            continue;
        }
        for end in 0..2 {
            let me = Spoke { edge: e, end };
            let Some(star) = Star::new(body, me) else { continue };
            if !is_sharp(body, me) {
                continue;
            }
            for &s in &star.spokes[1..] {
                if continues(body, me, s) && seen.insert(s.edge.0, ()).is_none() {
                    out.push(s.edge);
                }
            }
        }
    }
    out
}
