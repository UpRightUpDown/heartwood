//! Solids in terms of NURBS alone, for systems that know nothing else.

use crate::TOL;
use crate::geom::nurbs::{NurbsCurve, NurbsError, NurbsSurface};
use crate::geom::{Curve, FreeError, Surface};
use crate::math::{Aabb, Point, Vec3, atan2};
use crate::topo::{Body, Edge, EdgeGeom, EdgeId, Face, FaceId, Fin, VertId, work_surface};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt;
use std::sync::Arc;

/// Why a face could not be written as a NURBS surface.
#[derive(Clone, Debug, PartialEq)]
pub enum ConvertError {
    /// A torus that crosses its own axis is not one smooth surface.
    Torus(FaceId),
    Nurbs(FaceId, NurbsError),
    Free(FaceId, FreeError),
}

impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ConvertError::Torus(id) => {
                write!(f, "face {} is on a torus that crosses its axis", id.0)
            }
            ConvertError::Nurbs(id, e) => write!(f, "face {}: {e}", id.0),
            ConvertError::Free(id, e) => write!(f, "face {}: {e}", id.0),
        }
    }
}
impl std::error::Error for ConvertError {}

/// The same solid with NURBS surfaces and curves throughout. The shape does not
/// change: planes, cylinders, cones, spheres, tori and conics all have an exact
/// form as rational splines. Intersection curves stay what they are.
pub fn to_nurbs(b: &Body) -> Result<Body, ConvertError> {
    to_nurbs_where(b, |_| true)
}

/// The same for the faces that `pick` chooses, and their edges.
pub fn to_nurbs_where(b: &Body, pick: impl Fn(FaceId) -> bool) -> Result<Body, ConvertError> {
    let mut out = Body::new();
    let mut vmap = vec![VertId::NONE; b.verts.capacity()];
    for (id, v) in b.vertices() {
        vmap[id.0 as usize] = out.add_vertex_tol(v.p, v.tol);
    }
    let mut emap = vec![EdgeId::NONE; b.edges.capacity()];
    for (id, e) in b.edges() {
        let v = e.v.map(|v| if v.is_none() { v } else { vmap[v.0 as usize] });
        let geom = match curve(&e.geom) {
            Some(c) if e.uses.iter().any(|u| pick(u.face)) => {
                let (t0, t1) = c.domain();
                Arc::new(EdgeGeom::new(Curve::Nurbs(Arc::new(c)), t0, t1).with_gap(e.geom.gap))
            }
            _ => e.geom.clone(),
        };
        emap[id.0 as usize] = out.add_edge(geom, v);
    }
    for (id, f) in b.faces() {
        let loops = f.loops.iter().map(|l| {
            l.iter().map(|x| Fin { edge: emap[x.edge.0 as usize], fwd: x.fwd }).collect::<Vec<_>>()
        });
        let (s, same) = if pick(id) {
            // An edge that passes over a pole has no direction there. On a ball the poles
            // can be anywhere.
            let edges = f.fins().map(|x| b.edge(x.edge));
            let over = |e: &Edge| match &f.surface {
                Surface::Sphere { f, r } => [*r, -r].map(|r| f.o + f.z * r).iter().any(|&p| {
                    let apart = |q: Point| e.is_ring() || q.dist(p) > TOL;
                    e.geom.nearest(p).1 < TOL && apart(e.geom.start()) && apart(e.geom.end())
                }),
                _ => false,
            };
            let turned = edges.clone().any(over);
            let turned = turned.then(|| work_surface(&f.surface, edges.map(|e| &*e.geom)));
            surface(turned.as_ref().unwrap_or(&f.surface), &b.face_bbox(id), id)?
        } else {
            (f.surface.clone(), true)
        };
        out.add_face(Face::new(s, f.sense == same, loops).with_tag(f.tag));
    }
    Ok(out)
}

/// The curve of an edge, for the curves that have such a form.
fn curve(g: &EdgeGeom) -> Option<NurbsCurve> {
    let (a, b) = (g.t0, g.t1);
    match &g.curve {
        Curve::Line { .. } => NurbsCurve::line(g.start(), g.end(), a, b),
        Curve::Circle { f, r } => NurbsCurve::arc(f, *r, a, b),
        Curve::Ellipse { f, a: x, b: y } => NurbsCurve::ellipse_arc(f, *x, *y, a, b),
        Curve::Parabola { f, focal } => NurbsCurve::parabola_arc(f, *focal, a, b),
        Curve::Hyperbola { f, a: x, b: y } => NurbsCurve::hyperbola_arc(f, *x, *y, a, b),
        Curve::Section(_) | Curve::Nurbs(_) => return None,
    }
    .ok()
}

/// A patch of the surface with room around a box, and whether its normals agree
/// with those of the surface.
fn surface(s: &Surface, near: &Aabb, id: FaceId) -> Result<(Surface, bool), ConvertError> {
    let f = s.frame();
    let range = |d: Vec3| {
        let (lo, hi) = near
            .corners()
            .iter()
            .map(|&p| (p - f.o).dot(d))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| (r.0.min(x), r.1.max(x)));
        let pad = 0.05 * near.diagonal();
        (lo - pad, hi + pad)
    };
    let turn = (0.0, TAU);
    let patch = match s {
        Surface::Plane(_) => NurbsSurface::plane_patch(f, range(f.x), range(f.y)),
        Surface::Cylinder { r, .. } => NurbsSurface::cylinder_patch(f, *r, turn, range(f.z)),
        Surface::Cone { r, sin, cos, .. } => {
            let (lo, hi) = range(f.z);
            // Not beyond the apex.
            let v = (lo.max(-r * cos / sin), hi);
            NurbsSurface::cone_patch(f, *r, atan2(*sin, *cos), turn, v)
        }
        Surface::Sphere { r, .. } => {
            NurbsSurface::sphere_patch(f, *r, turn, (-FRAC_PI_2, FRAC_PI_2))
        }
        Surface::Torus { major, minor, .. } if major > minor => {
            NurbsSurface::torus_patch(f, *major, *minor, turn, turn)
        }
        Surface::Torus { .. } => return Err(ConvertError::Torus(id)),
        Surface::Nurbs(_) => return Ok((s.clone(), true)),
    };
    let patch = patch.map_err(|e| ConvertError::Nurbs(id, e))?;
    let new = Surface::nurbs(&patch).map_err(|e| ConvertError::Free(id, e))?;
    let frame = new.frame();
    let same = s.normal(frame.o).dot(frame.z) > 0.0;
    Ok((new, same))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::intersect;
    use crate::mass::volume;
    use crate::math::{Frame, vec::vec3};
    use crate::primitives::{cylinder, sphere};

    /// The rod goes through both poles of the ball, and through none of the second one.
    #[test]
    fn edges_may_pass_over_the_poles_of_a_ball() {
        let w = Frame::WORLD;
        for x in [0.7, 0.75] {
            let rod = cylinder(&w.at(vec3(x, 0.0, -9.0)), 0.7, 18.0);
            let b = intersect(&sphere(&w, 2.0), &rod).unwrap();
            let (got, want) = (volume(&to_nurbs(&b).unwrap()), volume(&b));
            assert!((got - want).abs() < 1e-9 * want, "{got} instead of {want}");
        }
    }
}
