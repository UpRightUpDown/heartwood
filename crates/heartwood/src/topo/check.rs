//! Validity checks.

use super::body::{Body, EdgeId, Face, FaceId, VertId};
use crate::geom::{Curve, Surface};
use crate::math::Point;
use crate::par;
use std::collections::{HashMap, HashSet};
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
    /// A vertex has a smaller radius than the gap of an edge that ends there.
    VertexInEdge(VertId, EdgeId),
    /// The loops of a face do not bound one region.
    Loops(FaceId),
    /// A face without a boundary on a surface that is not closed.
    Unbounded(FaceId),
    /// An edge without vertices does not end where it starts, by this distance.
    OpenEdge(EdgeId, f64),
    /// An edge refers to a face that does not use it.
    StrayUse(EdgeId),
    /// No edge ends at this vertex.
    LooseVertex(VertId),
    /// A vertex stands for a ball of this radius, which is far too large.
    WideVertex(VertId, f64),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use CheckError::*;
        match self {
            EdgeUses(e, n) => {
                write!(f, "edge {} is used {n} times instead of once in each direction", e.0)
            }
            OpenLoop(x, l) => write!(f, "loop {l} of face {} is not closed", x.0),
            EdgeOffFace(e, x, d) => write!(f, "edge {} is {d:.1e} off face {}", e.0, x.0),
            VertexOffEdge(e, d) => write!(f, "a vertex is {d:.1e} off the end of edge {}", e.0),
            VertexInEdge(v, e) => {
                write!(f, "vertex {} is smaller than the gap of edge {}", v.0, e.0)
            }
            Loops(x) => write!(f, "the loops of face {} do not bound one region", x.0),
            Unbounded(x) => write!(f, "face {} has no boundary, and its surface has no end", x.0),
            OpenEdge(e, d) => {
                write!(f, "edge {} has no vertices, but its ends are {d:.1e} apart", e.0)
            }
            StrayUse(e) => {
                write!(f, "edge {} and the faces beside it do not refer to each other", e.0)
            }
            LooseVertex(v) => write!(f, "no edge ends at vertex {}", v.0),
            WideVertex(v, r) => {
                write!(f, "the edges at vertex {} only meet to within {r:.1e}", v.0)
            }
        }
    }
}
impl std::error::Error for CheckError {}

/// Checks topology and geometry. Gaps up to `tol` are accepted, on top of what an
/// edge or a vertex says about its own. For a vertex that can be up to 100,000 times
/// `tol`, which is as much as parts from other programs need.
pub fn check(b: &Body, tol: f64) -> Result<(), CheckError> {
    // Every use of an edge has to be found in its face. When every fin is one
    // of the uses, and none comes twice, it is enough to count them.
    let mut uses = 0;
    for (id, e) in b.edges() {
        if e.uses.len() != 2 || e.uses[0].fwd == e.uses[1].fwd {
            return Err(CheckError::EdgeUses(id, e.uses.len()));
        }
        uses += 2;
        for (v, p) in [(e.v[0], e.geom.start()), (e.v[1], e.geom.end())] {
            if v.is_some() {
                let x = b.vertex(v);
                let d = x.p.dist(p);
                if d.is_nan() || d > tol + x.tol {
                    return Err(CheckError::VertexOffEdge(id, d));
                }
                if x.tol < e.geom.gap {
                    return Err(CheckError::VertexInEdge(v, id));
                }
            }
        }
        if e.v[0].is_none() {
            let d = e.geom.start().dist(e.geom.end());
            if d.is_nan() || d > tol {
                return Err(CheckError::OpenEdge(id, d));
            }
        }
    }
    let mut seen = HashSet::new();
    for (id, f) in b.faces() {
        for x in f.fins() {
            let owner =
                b.get_edge(x.edge).map(|e| e.uses.iter().any(|u| u.face == id && u.fwd == x.fwd));
            if owner != Some(true) || !seen.insert((x.edge, x.fwd)) {
                return Err(CheckError::StrayUse(x.edge));
            }
        }
    }
    if seen.len() != uses {
        let lost = |id: &EdgeId| !seen.contains(&(*id, true)) || !seen.contains(&(*id, false));
        let id = b.edges().map(|e| e.0).find(lost).expect("an edge without a fin");
        return Err(CheckError::StrayUse(id));
    }
    let mut ends: HashMap<VertId, u32> = HashMap::new();
    for v in b.edges().flat_map(|(_, e)| e.v) {
        *ends.entry(v).or_default() += 1;
    }
    if let Some((v, _)) = b.vertices().find(|(id, v)| v.ends == 0 || ends.get(id) != Some(&v.ends))
    {
        return Err(CheckError::LooseVertex(v));
    }
    if let Some((id, v)) = b.vertices().find(|(_, v)| !(v.tol <= 1.001e5 * tol)) {
        return Err(CheckError::WideVertex(id, v.tol));
    }
    let faces: Vec<(FaceId, &Face)> = b.faces().collect();
    par::map(&faces, 3_000, |&(id, f)| check_face(b, id, f, tol)).into_iter().collect()
}

fn check_face(b: &Body, id: FaceId, f: &Face, tol: f64) -> Result<(), CheckError> {
    for (li, l) in f.loops.iter().enumerate() {
        let n = l.len();
        for i in 0..n {
            let (x, y) = (l[i], l[(i + 1) % n]);
            let end = b.edge(x.edge).v[x.fwd as usize];
            let start = b.edge(y.edge).v[!y.fwd as usize];
            if end != start || (end.is_none() && n != 1) {
                return Err(CheckError::OpenLoop(id, li));
            }
        }
        for x in l.iter() {
            let g = &b.edge(x.edge).geom;
            let most = 4.0 * tol + g.gap;
            if g.gap > 0.0 {
                // It says how far it is off, and that has to hold all along.
                let d = g.off(&f.surface);
                if d.is_nan() || d > most {
                    return Err(CheckError::EdgeOffFace(x.edge, id, d));
                }
                continue;
            }
            // Points that follow each other are close to each other on the
            // surface, too.
            let mut at = None;
            let mut dist = |t: f64, p: Point| match &f.surface {
                Surface::Nurbs(s) => {
                    let known =
                        if let Curve::Section(c) = &g.curve { c.foot_near(s, t) } else { None };
                    let near = known
                        .or(at)
                        .map(|h| s.foot(p, Some(h)))
                        .filter(|uv| s.eval(*uv).dist(p) <= most);
                    let uv = near.unwrap_or_else(|| s.foot(p, None));
                    at = Some(uv);
                    s.near_at(p, uv).0
                }
                s => s.dist(p),
            };
            for k in 0..=6 {
                let t = g.t0 + (g.t1 - g.t0) * k as f64 / 6.0;
                let d = dist(t, g.curve.eval(t)).abs();
                if d.is_nan() || d > most {
                    return Err(CheckError::EdgeOffFace(x.edge, id, d));
                }
            }
        }
    }
    if f.loops.is_empty() {
        if !f.surface.is_closed() {
            return Err(CheckError::Unbounded(id));
        }
    } else if f.loops.len() > 1 {
        match b.chart(id).regions() {
            Some(r) if r.iter().all(|&g| g == r[0]) => {}
            _ => return Err(CheckError::Loops(id)),
        }
    }
    Ok(())
}
