//! keel as one of the measured kernels.
//!
//! Its function for a cone always ends in a point. For a cut cone its documentation
//! names the solid of revolution, so the runner turns the outline. A boolean can come
//! back with a list of places that it could not work out. Such a result is reported as
//! an issue.

use keel_geom::surface::{Frame3, Plane3, Surface3};
use keel_math::mat::Mat3;
use keel_math::transform::Transform3;
use keel_math::vec::Vec3 as V;
use keel_topo::Body;
use keel_topo::body::TopoError;
use keel_topo::boolean::{BoolOp, boolean, boolean_multi};
use keel_topo::entity::{EdgeKey, FaceKey, SurfaceGeom};
use keel_topo::pmc::Containment;
use kernel_bench::{Error, Frame, Kernel, Mesh, Res, Shape, Vec3, aside};
use std::fmt::Debug;

struct Keel;

struct Solid {
    body: Body,
    fault: Option<String>,
}

fn v(p: &Vec3) -> V {
    V::new(p[0], p[1], p[2])
}
fn frame(f: &Frame) -> Frame3 {
    Frame3 { origin: v(&f.o), x: v(&f.x), y: v(&f.y), z: v(&f.z) }
}
fn refused(e: impl Debug) -> Error {
    Error::Refused(format!("{e:?}"))
}
/// Lengths agree to a tenth of a micron, as in the examples of keel.
const TOLERANCE: f64 = 1e-7;

fn both(a: &Solid, b: &Solid, op: BoolOp) -> Res<Solid> {
    let r = boolean(&a.body, &b.body, op, TOLERANCE).map_err(refused)?;
    Ok(Solid { body: r.body, fault: r.faults.first().map(|f| format!("{f:?}")) })
}

/// The flat faces in whose planes these points lie.
fn flat(body: &Body, at: &[Vec3]) -> Res<Vec<FaceKey>> {
    aside(|| {
        let mut planes = Vec::new();
        for f in body.face_keys() {
            let surface = body.face(f).and_then(|f| f.surface).and_then(|s| body.surface(s.0));
            if let Some(SurfaceGeom::Analytic(Surface3::Plane(p))) = surface {
                planes.push((f, p.frame.origin, p.frame.z));
            }
        }
        let far = |(_, o, z): &(FaceKey, V, V), p: V| z.dot(p - *o).abs();
        let near = |p: &Vec3| planes.iter().min_by(|a, b| far(a, v(p)).total_cmp(&far(b, v(p))));
        at.iter().map(|p| Ok(near(p).ok_or(Error::Unsupported)?.0)).collect()
    })
}
fn one_by_one(
    a: &Solid,
    at: &[Vec3],
    f: impl Fn(&Body, EdgeKey) -> Result<Body, TopoError>,
) -> Res<Solid> {
    let mut body = None;
    for p in at {
        let from = body.as_ref().unwrap_or(&a.body);
        let edge = aside(|| from.nearest_edge(v(p))).ok_or(Error::Unsupported)?;
        body = Some(f(from, edge).map_err(refused)?);
    }
    let body = body.ok_or_else(|| Error::Refused("no edge was named".into()))?;
    Ok(Solid { body, fault: None })
}

impl Kernel for Keel {
    type Solid = Solid;

    fn make(&mut self, shape: &Shape) -> Res<Solid> {
        let mut b = Body::new();
        match shape {
            Shape::Block { at, size } => {
                let f = frame(at);
                let p = [[0.0, 0.0], [size[0], 0.0], [size[0], size[1]], [0.0, size[1]]];
                b.prism(&p.map(|p| f.origin + f.x * p[0] + f.y * p[1]), f.z * size[2])
            }
            Shape::Prism { at, outline, h } => {
                let f = frame(at);
                let p: Vec<V> =
                    outline.iter().map(|p| f.origin + f.x * p[0] + f.y * p[1]).collect();
                b.prism(&p, f.z * *h)
            }
            Shape::Cylinder { at, r, h } => b.cylinder(frame(at), *r, *h),
            Shape::Cone { at, r0, r1, h } => {
                b.revolve(frame(at), &[(0.0, 0.0), (*r0, 0.0), (*r1, *h), (0.0, *h)])
            }
            Shape::Sphere { at, r } => b.sphere(frame(at), *r),
            Shape::Torus { at, major, minor } => b.torus(frame(at), *major, *minor),
            Shape::Loft { at, outline, scales, heights, smooth: false } => {
                let f = frame(at);
                let sections: Vec<Vec<V>> = (scales.iter().zip(heights))
                    .map(|(s, z)| {
                        let at = |p: &[f64; 2]| f.origin + f.x * (s * p[0]) + f.y * (s * p[1]);
                        outline.iter().map(|p| at(p) + f.z * *z).collect()
                    })
                    .collect();
                b.loft_sections(&sections.iter().map(Vec::as_slice).collect::<Vec<_>>())
            }
            _ => return Err(Error::Unsupported),
        }
        .map_err(refused)?;
        Ok(Solid { body: b, fault: None })
    }
    fn union(&mut self, a: &Solid, b: &Solid) -> Res<Solid> {
        both(a, b, BoolOp::Union)
    }
    fn common(&mut self, a: &Solid, b: &Solid) -> Res<Solid> {
        both(a, b, BoolOp::Intersection)
    }
    fn cut(&mut self, a: &Solid, b: &Solid) -> Res<Solid> {
        both(a, b, BoolOp::Difference)
    }
    fn cut_all(&mut self, a: &Solid, tools: &[&Solid]) -> Res<Solid> {
        let tools: Vec<&Body> = tools.iter().map(|t| &t.body).collect();
        let r = boolean_multi(&a.body, &tools, BoolOp::Difference, TOLERANCE).map_err(refused)?;
        Ok(Solid { body: r.body, fault: r.faults.first().map(|f| format!("{f:?}")) })
    }
    // It rounds one edge at a time, so the next one is looked up in the new body.
    fn fillet(&mut self, a: &Solid, at: &[Vec3], r: f64) -> Res<Solid> {
        one_by_one(a, at, |body, edge| body.fillet_edge(edge, r))
    }
    fn chamfer(&mut self, a: &Solid, at: &[Vec3], d: f64) -> Res<Solid> {
        one_by_one(a, at, |body, edge| body.chamfer_edge(edge, d))
    }
    fn shell(&mut self, a: &Solid, open: &[Vec3], thick: f64) -> Res<Solid> {
        let open = flat(&a.body, open)?;
        let body = a.body.hollow_pierce(thick, |f| open.contains(&f)).map_err(refused)?;
        Ok(Solid { body, fault: None })
    }
    fn offset_faces(&mut self, a: &Solid, faces: &[Vec3], d: f64) -> Res<Solid> {
        // It moves all faces of a solid or none, and it changes the solid itself.
        let (mut body, all) = aside(|| (a.body.clone(), a.body.face_keys().len()));
        if all != faces.len() {
            return Err(Error::Unsupported);
        }
        body.offset_body(d).map_err(refused)?;
        Ok(Solid { body, fault: None })
    }
    fn draft(&mut self, a: &Solid, at: &[Vec3], o: Vec3, pull: Vec3, angle: f64) -> Res<Solid> {
        let mut body = aside(|| a.body.clone());
        let neutral = Plane3 { frame: Frame3::from_z(v(&o), v(&pull)).map_err(refused)? };
        for p in at {
            let face = flat(&body, std::slice::from_ref(p))?[0];
            body.draft_face(face, &neutral, angle).map_err(refused)?;
        }
        Ok(Solid { body, fault: None })
    }
    fn place(&mut self, a: &Solid, to: &Frame) -> Res<Solid> {
        let linear = Mat3 { cols: [v(&to.x), v(&to.y), v(&to.z)] };
        let to = Transform3 { linear, translation: v(&to.o) };
        Ok(Solid { body: a.body.transformed(&to).map_err(refused)?, fault: a.fault.clone() })
    }
    fn split(&mut self, a: &Solid, o: Vec3, n: Vec3) -> Res<[Solid; 2]> {
        let (back, front) = a.body.split_by_plane(v(&o), v(&n)).map_err(refused)?;
        Ok([front, back].map(|body| Solid { body, fault: None }))
    }
    fn mesh(&mut self, a: &Solid, chord: f64, _: f64) -> Res<Mesh> {
        let all = a.body.facets(Some(chord));
        let points = all.iter().flatten().map(|p| [p.x, p.y, p.z]).collect();
        let triangles = (0..all.len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
        Ok(Mesh { points, triangles })
    }
    fn volume(&mut self, a: &Solid) -> Res<f64> {
        // It refuses to measure a body without faces, which is what is left of two solids apart.
        if a.body.face_keys().is_empty() {
            return Ok(0.0);
        }
        Ok(a.body.mass_properties().map_err(refused)?.volume)
    }
    fn check(&mut self, a: &Solid) -> Res<Option<String>> {
        let bad = a.body.validate().err().map(|e| format!("{:?}", e.first()));
        Ok(a.fault.clone().or(bad))
    }
    fn inside(&mut self, a: &Solid, points: &[Vec3]) -> Res<usize> {
        let mut n = 0;
        for p in points {
            n += usize::from(matches!(
                a.body.classify_point(v(p)).map_err(refused)?,
                Containment::In(_)
            ));
        }
        Ok(n)
    }
    fn write_step(&mut self, a: &Solid) -> Res<Vec<u8>> {
        Ok(keel_topo::step_export::to_step_string(&a.body).map_err(refused)?.into_bytes())
    }
    fn read_step(&mut self, text: &[u8]) -> Res<Solid> {
        let body = keel_topo::step_import::from_step_string(std::str::from_utf8(text)?, TOLERANCE)
            .map_err(refused)?;
        Ok(Solid { body, fault: None })
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    kernel_bench::run(&mut Keel, &args);
}
