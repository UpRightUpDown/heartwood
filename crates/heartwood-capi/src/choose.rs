//! Choosing faces and edges by what they are, for the operations that work on some of them.

use crate::args::*;
use crate::fail::{Answer, bad, call};
use crate::object::HwBody;
use crate::topology::{curve_kind, faces_in, surface_kind};
use crate::types::*;
use heartwood::Body;
use heartwood::geom::{Curve, Surface};
use heartwood::math::Vec3;
use heartwood::query;
use heartwood::topo::{Edge, EdgeId, Face, FaceId, Loc};
use std::collections::HashSet;

/// How far two directions may be apart that count as one, in radians. It bounds what
/// rounding does to directions in files with six digits, and is less than the slope of any
/// face that is not meant to be level.
const SAME_WAY: f64 = 1e-5;

/// How far a point may be from the face or edge that it touches, in millimetres. A point
/// that somebody typed with six digits is that close.
const TOUCH: f64 = 1e-6;

/// `None` for the zero vector, which stands for any direction.
fn way(d: HwVec3, what: &str) -> Answer<Option<Vec3>> {
    if (d.x, d.y, d.z) == (0.0, 0.0, 0.0) { Ok(None) } else { direction(d, what).map(Some) }
}
fn same(a: Vec3, b: Vec3) -> bool {
    a.dot(b) > 0.0 && a.cross(b).norm() <= SAME_WAY
}
fn parallel(a: Vec3, b: Vec3) -> bool {
    a.cross(b).norm() <= SAME_WAY
}
fn known(kind: i32, most: i32, what: &str) -> Answer {
    match (HW_ANY..=most).contains(&kind) {
        true => Ok(()),
        false => bad(format_args!("there is no {what} {kind}")),
    }
}
/// `None` for 0, which stands for any radius.
fn radius_of(r: f64) -> Answer<Option<f64>> {
    if r == 0.0 { Ok(None) } else { size(r, "the radius").map(Some) }
}
fn same_size(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOUCH * b.max(1.0)
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_find_faces(
    body: Handle<HwBody>,
    filter: In<HwFaceFilter>,
    ids: OutList<u32>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let f = filter.get("the filter")?;
        known(f.kind, HW_NURBS_SURFACE, "kind of surface")?;
        known(f.outward, 1, "side")?;
        let (normal, axis) = (way(f.normal, "the normal")?, way(f.axis, "the axis")?);
        let radius = radius_of(f.radius)?;
        let at = f.touching.maybe("the point")?.map(|p| point(p, "the point")).transpose()?;
        let tag = f.tag.maybe("the tag")?;
        let fits = |id: FaceId, face: &Face| {
            (f.kind == HW_ANY || surface_kind(&face.surface) == f.kind)
                && (f.outward == HW_ANY || face.sense as i32 == f.outward)
                && tag.is_none_or(|t| face.tag == t)
                && normal.is_none_or(|n| match &face.surface {
                    Surface::Plane(p) => same(if face.sense { p.z } else { -p.z }, n),
                    _ => false,
                })
                && axis.is_none_or(|a| match &face.surface {
                    Surface::Cylinder { f, .. }
                    | Surface::Cone { f, .. }
                    | Surface::Torus { f, .. } => parallel(f.z, a),
                    _ => false,
                })
                && radius.is_none_or(|want| match &face.surface {
                    Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => same_size(*r, want),
                    Surface::Torus { minor, .. } => same_size(*minor, want),
                    _ => false,
                })
                && at.is_none_or(|p| {
                    body.face_bbox(id).grow(TOUCH).contains(p)
                        && face.surface.dist(p).abs() <= TOUCH
                        && !matches!(body.chart(id).locate(p, TOUCH), Loc::Out)
                })
        };
        let found: Vec<u32> = body.faces().filter(|(i, x)| fits(*i, x)).map(|x| x.0.0).collect();
        // SAFETY: the header asks for `capacity` entries.
        unsafe { ids.fill(capacity, count, found) }
    })
}

/// Whether the material fills less than a half turn around an edge, more than that, or
/// goes on smoothly. `None` where the two faces lie back to back.
fn bend(body: &Body, e: &Edge) -> Option<i32> {
    let g = &e.geom;
    let (p, t) = g.curve.d1(g.mid_param());
    let normal = |fwd: bool| {
        let face = e.uses.iter().find(|u| u.fwd == fwd)?.face;
        Some(body.face(face).normal(p))
    };
    let (left, right) = (normal(true)?, normal(false)?);
    // Into the face on the left, which lies below the other one where the edge sticks out.
    let up = left.cross(t.try_unit()?).dot(right);
    Some(match up {
        _ if up.abs() <= SAME_WAY && left.dot(right) > 0.0 => HW_SMOOTH,
        _ if up.abs() <= SAME_WAY => return None,
        _ if up < 0.0 => HW_CONVEX,
        _ => HW_CONCAVE,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_find_edges(
    body: Handle<HwBody>,
    filter: In<HwEdgeFilter>,
    ids: OutList<u32>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let f = filter.get("the filter")?;
        known(f.kind, HW_NURBS_CURVE, "kind of curve")?;
        known(f.bend, HW_SMOOTH, "bend")?;
        let (line, axis) = (way(f.parallel, "the direction")?, way(f.axis, "the axis")?);
        let radius = radius_of(f.radius)?;
        let at = f.touching.maybe("the point")?.map(|p| point(p, "the point")).transpose()?;
        let around: Option<HashSet<FaceId>> = match f.faces.is_null() {
            true => None,
            // SAFETY: the header asks for `face_count` faces.
            false => Some(unsafe { faces_in(&body, f.faces, f.face_count)? }.into_iter().collect()),
        };
        let fits = |id: EdgeId, e: &Edge| {
            let curve = &e.geom.curve;
            (f.kind == HW_ANY || curve_kind(curve) == f.kind)
                && line.is_none_or(|d| matches!(curve, Curve::Line { d: x, .. } if parallel(*x, d)))
                && axis.is_none_or(|a| match curve {
                    Curve::Circle { f, .. } | Curve::Ellipse { f, .. } => parallel(f.z, a),
                    _ => false,
                })
                && radius.is_none_or(
                    |want| matches!(curve, Curve::Circle { r, .. } if same_size(*r, want)),
                )
                && around.as_ref().is_none_or(|list| {
                    let mut sides = e.uses.iter().map(|u| list.contains(&u.face));
                    if f.both != 0 { sides.all(|x| x) } else { sides.any(|x| x) }
                })
                && at.is_none_or(|p| {
                    e.geom.bbox.grow(TOUCH).contains(p)
                        && query::nearest_on(&body, id, p).dist <= TOUCH
                })
                && (f.bend == HW_ANY || bend(&body, e) == Some(f.bend))
        };
        let found: Vec<u32> = body.edges().filter(|(i, x)| fits(*i, x)).map(|x| x.0.0).collect();
        // SAFETY: the header asks for `capacity` entries.
        unsafe { ids.fill(capacity, count, found) }
    })
}
