//! Validity checks.

use super::body::{Body, EdgeId, FaceId, VertId};
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum CheckError {
    /// The edge does not have exactly one use in each direction.
    EdgeUses(EdgeId, usize),
    /// The fins of a loop do not follow each other.
    OpenLoop(FaceId, usize),
    /// An edge is off one of its faces, by this much.
    EdgeOffFace(EdgeId, FaceId, f64),
    /// A vertex is off the end of its edge, by this much.
    VertexOffEdge(EdgeId, f64),
    /// The loops of a face do not bound one region.
    Loops(FaceId),
    /// A face without a boundary on a surface that is not closed.
    Unbounded(FaceId),
    /// An edge refers to a face that does not use it.
    StrayUse(EdgeId),
    /// No edge ends at this vertex.
    LooseVertex(VertId),
    /// An edge ends at a vertex that the body does not have.
    NoVertex(EdgeId),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for CheckError {}

/// Checks topology and geometry. Gaps up to `tol` plus the recorded vertex
/// tolerance are accepted.
pub fn check(b: &Body, tol: f64) -> Result<(), CheckError> {
    for (id, e) in b.edges() {
        if e.uses.len() != 2 || e.uses[0].fwd == e.uses[1].fwd {
            return Err(CheckError::EdgeUses(id, e.uses.len()));
        }
        for u in &e.uses {
            let Some(f) = b.get_face(u.face) else { return Err(CheckError::StrayUse(id)) };
            if !f.fins().any(|x| x.edge == id && x.fwd == u.fwd) {
                return Err(CheckError::StrayUse(id));
            }
        }
        for (v, p) in [(e.v[0], e.geom.start()), (e.v[1], e.geom.end())] {
            if v.is_some() {
                let Some(v) = b.verts.get(v.0) else { return Err(CheckError::NoVertex(id)) };
                let d = v.p.dist(p);
                if d > tol + v.tol {
                    return Err(CheckError::VertexOffEdge(id, d));
                }
            }
        }
    }
    let ends: std::collections::HashSet<VertId> = b.edges().flat_map(|(_, e)| e.v).collect();
    if let Some((v, _)) = b.vertices().find(|(v, _)| !ends.contains(v)) {
        return Err(CheckError::LooseVertex(v));
    }
    for (id, f) in b.faces() {
        for (li, l) in f.loops.iter().enumerate() {
            let n = l.len();
            for i in 0..n {
                let (x, y) = (l[i], l[(i + 1) % n]);
                let (Some(ex), Some(ey)) = (b.get_edge(x.edge), b.get_edge(y.edge)) else {
                    return Err(CheckError::OpenLoop(id, li));
                };
                let end = ex.v[x.fwd as usize];
                let start = ey.v[!y.fwd as usize];
                if end != start || (end.is_none() && n != 1) {
                    return Err(CheckError::OpenLoop(id, li));
                }
            }
            for x in l.iter() {
                let g = &b.edge(x.edge).geom;
                for k in 0..=6 {
                    let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / 6.0);
                    let d = f.surface.dist(p).abs();
                    if d > 4.0 * tol {
                        return Err(CheckError::EdgeOffFace(x.edge, id, d));
                    }
                }
            }
        }
        if f.loops.is_empty() {
            use crate::geom::Surface;
            if !matches!(f.surface, Surface::Sphere { .. } | Surface::Torus { .. }) {
                return Err(CheckError::Unbounded(id));
            }
        } else if f.loops.len() > 1 {
            match b.chart(id).regions() {
                Some(r) if r.iter().all(|&g| g == r[0]) => {}
                _ => return Err(CheckError::Loops(id)),
            }
        }
    }
    Ok(())
}
