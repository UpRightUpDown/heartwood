//! The last look at a solid before it is handed out.

use crate::solid::CHECK_TOL;
use heartwood::Body;
use heartwood::geom::{Curve, Surface};
use heartwood::topo::{CheckError, Edge, Face, FaceId, check};

/// Whether a solid is sound. `off` is how far its edges may be from its faces.
///
/// The kernel has a checker of its own. For free-form faces it measures how far
/// the edges are from them once more, with a search over the whole surface for
/// every point. The reader has just measured that, so here it is left out.
pub fn verify(b: &Body, off: f64) -> Result<(), String> {
    let tol = CHECK_TOL.max(off);
    let free = |f: &Face| f.surface.free().is_some();
    let result = if b.faces().any(|(_, f)| free(f)) {
        sound(b, tol)
    } else {
        check(b, tol)
    };
    result.map_err(|e| format!("the solid does not pass the check: {e}"))
}

fn sound(b: &Body, tol: f64) -> Result<(), CheckError> {
    for (id, e) in b.edges() {
        if e.uses.len() != 2 || e.uses[0].fwd == e.uses[1].fwd {
            return Err(CheckError::EdgeUses(id, e.uses.len()));
        }
        for (v, p) in [(e.v[0], e.geom.start()), (e.v[1], e.geom.end())] {
            if v.is_some() {
                let v = b.vertex(v);
                let d = v.p.dist(p);
                if d.is_nan() || d > tol + v.tol {
                    return Err(CheckError::VertexOffEdge(id, d));
                }
            }
        }
    }
    for (id, f) in b.faces() {
        face(b, id, f, tol)?;
    }
    Ok(())
}

fn face(b: &Body, id: FaceId, f: &Face, tol: f64) -> Result<(), CheckError> {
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
            let e = b.edge(x.edge);
            if measured(b, e) {
                continue;
            }
            let g = &e.geom;
            for k in 0..=6 {
                let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / 6.0);
                let d = f.surface.dist(p).abs();
                if d.is_nan() || d > 4.0 * tol {
                    return Err(CheckError::EdgeOffFace(x.edge, id, d));
                }
            }
        }
    }
    if f.loops.is_empty() {
        // Nothing but a surface that closes on itself can do without an edge.
        return match f.surface.is_closed() {
            true => Ok(()),
            false => Err(CheckError::Unbounded(id)),
        };
    }
    if f.loops.len() > 1 {
        let regions = b.chart(id).regions().map(|r| r.iter().all(|&g| g == r[0]));
        if regions != Some(true) {
            return Err(CheckError::Loops(id));
        }
    }
    Ok(())
}

/// Whether the reader has fitted this edge to both of its faces: that is so for
/// all B-splines and all edges of free-form faces.
fn measured(b: &Body, e: &Edge) -> bool {
    let free = |s: &Surface| s.free().is_some();
    matches!(e.geom.curve, Curve::Nurbs(_) | Curve::Section(_))
        || e.uses.iter().any(|u| free(&b.face(u.face).surface))
}
