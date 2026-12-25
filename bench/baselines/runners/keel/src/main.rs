//! keel as one of the measured kernels.
//!
//! Its function for a cone always ends in a point. For a cut cone its documentation
//! names the solid of revolution, so the runner turns the outline. A boolean can come
//! back with a list of places that it could not work out. Such a result is reported as
//! an issue.

use keel_geom::surface::Frame3;
use keel_math::vec::Vec3 as V;
use keel_topo::Body;
use keel_topo::boolean::{BoolOp, boolean, boolean_multi};
use keel_topo::pmc::Containment;
use kernel_bench::{Error, Frame, Kernel, Res, Shape, Vec3};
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
