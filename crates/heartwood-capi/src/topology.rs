//! Faces, edges and vertices.

use crate::args::*;
use crate::fail::{Answer, Fail, bad, call};
use crate::object::HwBody;
use crate::types::*;
use heartwood::Body;
use heartwood::geom::{Curve, Surface};
use heartwood::math::Frame;
use heartwood::topo::{Edge, EdgeId, Face, FaceId, Fin, VertId, Vertex};

fn missing(what: &str, id: u32) -> Fail {
    Fail::new(HW_ERROR_NOT_FOUND, format_args!("the body has no {what} {id}"))
}
pub fn face_of(body: &Body, id: u32) -> Answer<&Face> {
    body.get_face(FaceId(id)).ok_or_else(|| missing("face", id))
}
pub fn edge_of(body: &Body, id: u32) -> Answer<&Edge> {
    body.get_edge(EdgeId(id)).ok_or_else(|| missing("edge", id))
}
fn vertex((id, v): (VertId, &Vertex)) -> HwVertex {
    HwVertex { id: id.0, point: v.p.into(), tolerance: v.tol }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_counts(body: Handle<HwBody>, out: Out<HwCounts>) -> HwStatus {
    call(|| {
        let b = body.get("the body")?;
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
        unsafe { ids.fill(capacity, count, body.faces().map(|f| f.0.0)) }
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
        unsafe { ids.fill(capacity, count, body.edges().map(|e| e.0.0)) }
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
        let mut of_face: Vec<(FaceId, u32)> = Vec::with_capacity(body.face_count());
        for (i, shell) in body.shells().iter().enumerate() {
            of_face.extend(shell.iter().map(|&f| (f, i as u32)));
        }
        of_face.sort_unstable();
        // SAFETY: the header asks for `capacity` entries.
        unsafe { shells.fill(capacity, count, of_face.iter().map(|x| x.1)) }
    })
}

fn surface(s: &Surface) -> HwSurface {
    let (kind, radius, minor_radius, half_angle) = match s {
        Surface::Plane(_) => (HW_PLANE, 0.0, 0.0, 0.0),
        Surface::Cylinder { r, .. } => (HW_CYLINDER, *r, 0.0, 0.0),
        Surface::Cone { r, sin, cos, .. } => (HW_CONE, *r, 0.0, heartwood::math::atan2(*sin, *cos)),
        Surface::Sphere { r, .. } => (HW_SPHERE, *r, 0.0, 0.0),
        Surface::Torus { major, minor, .. } => (HW_TORUS, *major, *minor, 0.0),
        Surface::Nurbs(_) => (HW_NURBS_SURFACE, 0.0, 0.0, 0.0),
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

fn curve(c: &Curve) -> HwCurve {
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
        // The kernel has no lookup that allows for a missing vertex.
        let v = body.vertices().find(|v| v.0.0 == id).ok_or_else(|| missing("vertex", id))?;
        out.set(vertex(v), "the place for the vertex")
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
        let body = body.get("the body")?;
        if faces.is_null() {
            return Ok(tagged(&body, |_| true, tag));
        }
        // SAFETY: the header asks for `count` faces.
        let faces = unsafe { faces.slice(count, "the array of faces")? };
        let mut chosen = std::collections::HashSet::with_capacity(count);
        for &f in faces {
            face_of(&body, f)?;
            chosen.insert(f);
        }
        Ok(tagged(&body, |f| chosen.contains(&f), tag))
    })
}

/// Builds the body again, because the kernel has no way to change a tag. The
/// stores hand out rising numbers, so removing a filler at every gap keeps the
/// numbers as they were.
fn tagged(body: &Body, chosen: impl Fn(u32) -> bool, tag: u64) -> Body {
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
        let tag = if chosen(id.0) { tag } else { f.tag };
        out.add_face(Face::with_loops(f.surface.clone(), f.sense, loops).with_tag(tag));
        next += 1;
    }
    out
}

/// A body with one face of another body and its edges. It is open.
pub fn alone(body: &Body, face: u32) -> Answer<Body> {
    let f = face_of(body, face)?;
    let mut out = Body::new();
    let mut edges = std::collections::HashMap::new();
    let mut vertices = std::collections::HashMap::new();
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
