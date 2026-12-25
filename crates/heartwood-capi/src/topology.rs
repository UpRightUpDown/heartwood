//! Faces, edges and vertices.

use crate::args::*;
use crate::fail::{Answer, Fail, bad, call};
use crate::object::HwBody;
use crate::types::*;
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Aabb, Frame, Vec3};
use heartwood::topo::{Edge, EdgeId, Face, FaceId, Fin, VertId, Vertex};
use heartwood::{Body, Placed};
use heartwood::{TOL, query};
use std::collections::{HashMap, HashSet};

fn missing(what: &str, id: u32) -> Fail {
    Fail::new(HW_ERROR_NOT_FOUND, format_args!("the body has no {what} {id}"))
}
pub fn face_of(body: &Body, id: u32) -> Answer<&Face> {
    body.get_face(FaceId(id)).ok_or_else(|| missing("face", id))
}
pub fn edge_of(body: &Body, id: u32) -> Answer<&Edge> {
    body.get_edge(EdgeId(id)).ok_or_else(|| missing("edge", id))
}

/// The faces that a list names, all of them faces of the body.
///
/// # Safety
///
/// As for [`List::slice`].
pub unsafe fn faces_in(body: &Body, list: List<u32>, count: usize) -> Answer<Vec<FaceId>> {
    // SAFETY: the same promise.
    let list = unsafe { list.slice(count, "the array of faces")? };
    list.iter().map(|&f| face_of(body, f).map(|_| FaceId(f))).collect()
}

/// The edges that a list names, all of them edges of the body.
///
/// # Safety
///
/// As for [`List::slice`].
pub unsafe fn edges_in(body: &Body, list: List<u32>, count: usize) -> Answer<Vec<EdgeId>> {
    // SAFETY: the same promise.
    let list = unsafe { list.slice(count, "the array of edges")? };
    list.iter().map(|&e| edge_of(body, e).map(|_| EdgeId(e))).collect()
}

fn vertex((id, v): (VertId, &Vertex)) -> HwVertex {
    HwVertex { id: id.0, point: v.p.into(), tolerance: v.tol }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_counts(body: Handle<HwBody>, out: Out<HwCounts>) -> HwStatus {
    call(|| {
        // A copy has the numbers of the body that it shares, also below.
        let body = body.get("the body")?;
        let b = body.original();
        let counts = HwCounts {
            faces: b.face_count() as u32,
            edges: b.edge_count() as u32,
            vertices: b.vertex_count() as u32,
        };
        out.set(counts, "the place for the counts")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_faces(
    body: Handle<HwBody>,
    ids: OutList<u32>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        // SAFETY: the header asks for `capacity` entries.
        unsafe { ids.fill(capacity, count, body.original().faces().map(|f| f.0.0)) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_edges(
    body: Handle<HwBody>,
    ids: OutList<u32>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        // SAFETY: the header asks for `capacity` entries.
        unsafe { ids.fill(capacity, count, body.original().edges().map(|e| e.0.0)) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_vertices(
    body: Handle<HwBody>,
    out: OutList<HwVertex>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, body.vertices().map(vertex)) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_shells(
    body: Handle<HwBody>,
    shells: OutList<u32>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let body = body.original();
        let mut of_face: Vec<(FaceId, u32)> = Vec::with_capacity(body.face_count());
        for (i, shell) in body.shells().iter().enumerate() {
            of_face.extend(shell.iter().map(|&f| (f, i as u32)));
        }
        of_face.sort_unstable();
        // SAFETY: the header asks for `capacity` entries.
        unsafe { shells.fill(capacity, count, of_face.iter().map(|x| x.1)) }
    })
}

pub fn surface_kind(s: &Surface) -> i32 {
    match s {
        Surface::Plane(_) => HW_PLANE,
        Surface::Cylinder { .. } => HW_CYLINDER,
        Surface::Cone { .. } => HW_CONE,
        Surface::Sphere { .. } => HW_SPHERE,
        Surface::Torus { .. } => HW_TORUS,
        Surface::Nurbs(_) => HW_NURBS_SURFACE,
    }
}

pub fn curve_kind(c: &Curve) -> i32 {
    match c {
        Curve::Line { .. } => HW_LINE,
        Curve::Circle { .. } => HW_CIRCLE,
        Curve::Ellipse { .. } => HW_ELLIPSE,
        Curve::Parabola { .. } => HW_PARABOLA,
        Curve::Hyperbola { .. } => HW_HYPERBOLA,
        Curve::Section(_) => HW_INTERSECTION,
        Curve::Nurbs(_) => HW_NURBS_CURVE,
    }
}

fn surface(s: &Surface) -> HwSurface {
    let kind = surface_kind(s);
    let (radius, minor_radius, half_angle) = match s {
        Surface::Plane(_) => (0.0, 0.0, 0.0),
        Surface::Cylinder { r, .. } => (*r, 0.0, 0.0),
        Surface::Cone { r, sin, cos, .. } => (*r, 0.0, heartwood::math::atan2(*sin, *cos)),
        Surface::Sphere { r, .. } => (*r, 0.0, 0.0),
        Surface::Torus { major, minor, .. } => (*major, *minor, 0.0),
        Surface::Nurbs(_) => (0.0, 0.0, 0.0),
    };
    HwSurface { kind, frame: s.frame().into(), radius, minor_radius, half_angle }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_face(body: Handle<HwBody>, face: u32, out: Out<HwFace>) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let f = face_of(&body, face)?;
        let info = HwFace {
            surface: surface(&f.surface),
            outward: f.sense as i32,
            loops: f.loops.len() as u32,
            tag: f.tag,
            bounds: body.face_bbox(FaceId(face)).into(),
        };
        out.set(info, "the place for the face")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_face_area(body: Handle<HwBody>, face: u32, out: Out<f64>) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        face_of(&body, face)?;
        let area = heartwood::mass::face_mass(&body, FaceId(face)).area;
        out.set(area, "the place for the area")
    })
}

/// Keeps the nearer one of two faces or edges. When they are equally near it is
/// the one that points more the way that was asked for, and then the first one.
fn nearer(best: &mut Option<(f64, u32)>, far: f64, id: u32, aim: impl Fn(u32) -> f64) {
    let better =
        |&(d, other): &(f64, u32)| far < d - TOL || far <= d + TOL && aim(id) > aim(other) + 1e-9;
    if best.as_ref().is_none_or(better) {
        *best = Some((far, id));
    }
}

/// A face or edge points the way that was asked for when it is less than 45
/// degrees away from it. This is the cosine.
const AIM: f64 = std::f64::consts::FRAC_1_SQRT_2 + 1e-9;

/// The distance from a point to a box.
fn away(b: &Aabb, p: Vec3) -> f64 {
    p.max(b.min).min(b.max).dist(p)
}

fn none_found(what: &str) -> Fail {
    Fail::new(HW_ERROR_NOT_FOUND, format_args!("no {what}"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_find_face(
    body: Handle<HwBody>,
    at: In<HwVec3>,
    facing: In<HwVec3>,
    face: Out<u32>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let at = at.maybe("the point")?.map(|p| point(p, "the point")).transpose()?;
        let facing = facing.maybe("the direction")?;
        let facing = facing.map(|d| direction(d, "the direction")).transpose()?;
        let b = body.bbox();
        // Without a point it is the face that reaches farthest, which is the
        // closest one when seen from far away.
        let from = match (at, facing) {
            (Some(p), _) => p,
            (None, Some(d)) => b.center() + d * (1e3 * b.diagonal().max(1.0)),
            (None, None) => return bad("a point, a direction or both are needed to find a face"),
        };
        let aim = |f: u32| match (facing, body.chart(FaceId(f)).interior_point()) {
            (Some(d), Some(p)) => body.face(FaceId(f)).normal(p).dot(d),
            _ => 0.0,
        };
        let mut best = None;
        for (id, f) in body.faces() {
            let farther = |d| at.is_some() && away(&body.face_bbox(id), from) > d + TOL;
            if best.is_some_and(|(d, _)| farther(d)) {
                continue;
            }
            let Some(c) = query::closest_point(&alone(&body, id.0)?, from) else { continue };
            if facing.is_some_and(|d| f.normal(c.p).dot(d) <= AIM) {
                continue;
            }
            let far = match (at, facing) {
                (None, Some(d)) => (b.center() - c.p).dot(d),
                _ => c.dist,
            };
            nearer(&mut best, far, id.0, aim);
        }
        let (_, id) = best.ok_or_else(|| none_found("face of the body points that way"))?;
        face.set(id, "the place for the face")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_find_edge(
    body: Handle<HwBody>,
    at: In<HwVec3>,
    along: In<HwVec3>,
    edge: Out<u32>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let p = point(at.get("the point")?, "the point")?;
        let along = along.maybe("the direction")?;
        let along = along.map(|d| direction(d, "the direction")).transpose()?;
        // How well the edge follows the direction, either way around.
        let aim = |e: u32| {
            let c = query::nearest_on(&body, EdgeId(e), p);
            let g = &body.edge(EdgeId(e)).geom;
            along.map_or(1.0, |d| g.curve.tangent(g.curve.project(c.p, g.t0)).dot(d).abs())
        };
        let mut best = None;
        for (id, e) in body.edges() {
            if best.is_some_and(|(d, _)| away(&e.geom.bbox, p) > d + TOL) {
                continue;
            }
            if aim(id.0) > AIM {
                nearer(&mut best, query::nearest_on(&body, id, p).dist, id.0, aim);
            }
        }
        let (_, id) = best.ok_or_else(|| none_found("edge of the body runs that way"))?;
        edge.set(id, "the place for the edge")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_face_point(
    body: Handle<HwBody>,
    face: u32,
    out: Out<HwVec3>,
    normal: Out<HwVec3>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let f = face_of(&body, face)?;
        let Some(p) = body.chart(FaceId(face)).interior_point() else {
            return Err(Fail::new(
                HW_ERROR_INVALID,
                format_args!("found no point inside face {face}"),
            ));
        };
        out.set(p.into(), "the place for the point")?;
        normal.set(f.normal(p).into(), "the place for the normal")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_face_normal(
    body: Handle<HwBody>,
    face: u32,
    at: In<HwVec3>,
    normal: Out<HwVec3>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let f = face_of(&body, face)?;
        let p = point(at.get("the point")?, "the point")?;
        normal.set(f.normal(p).into(), "the place for the normal")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_face_edges(
    body: Handle<HwBody>,
    face: u32,
    out: OutList<HwFin>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let fins = face_of(&body, face)?.loops.iter().zip(0..).flat_map(|(l, i)| {
            l.iter().map(move |x| HwFin { edge: x.edge.0, r#loop: i, forward: x.fwd as i32 })
        });
        // SAFETY: the header asks for `capacity` entries.
        unsafe { out.fill(capacity, count, fins) }
    })
}

pub fn curve(c: &Curve) -> HwCurve {
    let none = HwVec3 { x: 0.0, y: 0.0, z: 0.0 };
    let mut out = HwCurve {
        kind: HW_INTERSECTION,
        frame: HwFrame { origin: none, z: none, x: none },
        radius: 0.0,
        minor_radius: 0.0,
        focal: 0.0,
    };
    match c {
        Curve::Line { o, d } => {
            (out.kind, out.frame) = (HW_LINE, (&Frame::from_z(*o, *d)).into());
        }
        Curve::Circle { f, r } => (out.kind, out.frame, out.radius) = (HW_CIRCLE, f.into(), *r),
        Curve::Ellipse { f, a, b } => {
            (out.kind, out.frame) = (HW_ELLIPSE, f.into());
            (out.radius, out.minor_radius) = (*a, *b);
        }
        Curve::Parabola { f, focal } => {
            (out.kind, out.frame, out.focal) = (HW_PARABOLA, f.into(), *focal);
        }
        Curve::Hyperbola { f, a, b } => {
            (out.kind, out.frame) = (HW_HYPERBOLA, f.into());
            (out.radius, out.minor_radius) = (*a, *b);
        }
        Curve::Section(_) => {}
        Curve::Nurbs(_) => out.kind = HW_NURBS_CURVE,
    }
    out
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_edge(body: Handle<HwBody>, edge: u32, out: Out<HwEdge>) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let e = edge_of(&body, edge)?;
        // The face that runs along the edge has it on its left.
        let side = |fwd| e.uses.iter().find(|u| u.fwd == fwd).map_or(HW_NONE, |u| u.face.0);
        let info = HwEdge {
            curve: curve(&e.geom.curve),
            start: e.geom.start().into(),
            end: e.geom.end().into(),
            vertices: e.v.map(|v| v.0),
            faces: [side(true), side(false)],
            bounds: e.geom.bbox.into(),
        };
        out.set(info, "the place for the edge")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_edge_length(body: Handle<HwBody>, edge: u32, out: Out<f64>) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let length = heartwood::mass::edge_length(&edge_of(&body, edge)?.geom);
        out.set(length, "the place for the length")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_edge_point(
    body: Handle<HwBody>,
    edge: u32,
    fraction: f64,
    out: Out<HwVec3>,
    tangent: Out<HwVec3>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let g = &edge_of(&body, edge)?.geom;
        if !(0.0..=1.0).contains(&fraction) {
            return bad(format_args!("the fraction is {fraction}, but must be from 0 to 1"));
        }
        let (p, d) = g.curve.d1(g.t0 + (g.t1 - g.t0) * fraction);
        out.set(p.into(), "the place for the point")?;
        tangent.offer(d.unit().into(), "the place for the tangent")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_vertex(body: Handle<HwBody>, id: u32, out: Out<HwVertex>) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let v = body.get_vertex(VertId(id)).ok_or_else(|| missing("vertex", id))?;
        out.set(vertex((VertId(id), v)), "the place for the vertex")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_tag_faces(
    body: Handle<HwBody>,
    faces: List<u32>,
    count: usize,
    tag: u64,
    out: OutHandle<HwBody>,
) -> HwStatus {
    make(out, || {
        let copy = body.get("the body")?;
        let (body, at) = (copy.original(), *copy.at());
        if faces.is_null() {
            return Ok(Placed::new(tagged(body, |_| true, tag), at));
        }
        // SAFETY: the header asks for `count` faces.
        let chosen = unsafe { faces_in(body, faces, count)? };
        let chosen: HashSet<FaceId> = chosen.into_iter().collect();
        Ok(Placed::new(tagged(body, |f| chosen.contains(&f), tag), at))
    })
}

/// Builds the body again, because the kernel has no way to change a tag. The
/// stores hand out rising numbers, so removing a filler at every gap keeps the
/// numbers as they were.
fn tagged(body: &Body, chosen: impl Fn(FaceId) -> bool, tag: u64) -> Body {
    let mut out = Body::new();
    let mut next = 0;
    for (id, v) in body.vertices() {
        while next < id.0 {
            let filler = out.add_vertex(v.p);
            out.remove_vertex(filler);
            next += 1;
        }
        out.add_vertex_tol(v.p, v.tol);
        next += 1;
    }
    next = 0;
    for (id, e) in body.edges() {
        while next < id.0 {
            let filler = out.add_edge(e.geom.clone(), e.v);
            out.remove_edge(filler);
            next += 1;
        }
        out.add_edge(e.geom.clone(), e.v);
        next += 1;
    }
    next = 0;
    for (id, f) in body.faces() {
        while next < id.0 {
            let filler = out.add_face(Face::new(f.surface.clone(), f.sense, []));
            out.remove_face(filler);
            next += 1;
        }
        let loops = f.loops.iter().cloned();
        let tag = if chosen(id) { tag } else { f.tag };
        out.add_face(Face::with_loops(f.surface.clone(), f.sense, loops).with_tag(tag));
        next += 1;
    }
    out
}

/// A body with one face of another body and its edges. It is open.
pub fn alone(body: &Body, face: u32) -> Answer<Body> {
    let f = face_of(body, face)?;
    let mut out = Body::new();
    let mut edges = HashMap::new();
    let mut vertices = HashMap::new();
    let mut loops = Vec::with_capacity(f.loops.len());
    for l in &f.loops {
        let mut fins = Vec::with_capacity(l.len());
        for x in l.iter() {
            let edge = *edges.entry(x.edge).or_insert_with(|| {
                let e = body.edge(x.edge);
                let v = e.v.map(|v| match v {
                    VertId::NONE => v,
                    _ => *vertices.entry(v).or_insert_with(|| {
                        let old = body.vertex(v);
                        out.add_vertex_tol(old.p, old.tol)
                    }),
                });
                out.add_edge(e.geom.clone(), v)
            });
            fins.push(Fin { edge, fwd: x.fwd });
        }
        loops.push(fins);
    }
    out.add_face(Face::new(f.surface.clone(), f.sense, loops));
    Ok(out)
}
