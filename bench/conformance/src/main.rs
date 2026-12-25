//! Answers the requests of the brep-conformance suite with Heartwood.
//!
//! The suite starts this program and talks to it over standard input and
//! output. Its rule for adapters is strict: one call of the kernel for each
//! function, nothing put together from several calls, and no check or repair of
//! its own. What Heartwood has no call for is left out of [`SUPPORTED`], and the
//! suite then counts the cases that need it as unsupported.
//!
//! With `HEARTWOOD_PROBE=1` the adapter also offers the functions in [`PROBED`],
//! which it puts together from several calls. That breaks the rule, so such a
//! run gives no score. It reaches cases with free-form faces that the kernel
//! would otherwise never see, and only serves to find faults. In such a run
//! `HEARTWOOD_PROBE_CHECK` is the distance in mm that the check of a body
//! allows, to tell a STEP file with rounded coordinates from a wrong reading.
//!
//! To add a function to the adapter, implement its method of [`Kernel`] and put
//! its name into [`SUPPORTED`].

mod draw;
mod probe;
mod shapes;

use brep_protocol::model::{self, Primitive, Side};
use brep_protocol::{Display, Kernel, Mesh, Refusal};
use heartwood::boolean::{self, BooleanError};
use heartwood::mass::mass;
use heartwood::math::{Point, Transform, Vec3, powi, vec::vec3};
use heartwood::mesh::{MeshOptions, mesh};
use heartwood::query::{self, Entity};
use heartwood::relate::{self, RelateError};
use heartwood::topo::{Body, check};
use heartwood_step::{ErrorKind, ReadOptions, WriteOptions};

/// The tolerance that the suite asks every kernel for, which is also the one
/// that Heartwood always works with.
const TOLERANCE: f64 = heartwood::TOL;
/// How far a point may lie from the face that it names.
const NAMES: f64 = 10.0 * TOLERANCE;

const SUPPORTED: &[&str] = &[
    "box",
    "cylinder",
    "sphere",
    "torus",
    "cone",
    "extrude",
    "revolve",
    "sweep",
    "union",
    "intersection",
    "difference",
    "union_all",
    "difference_all",
    "volume",
    "area",
    "centroid",
    "inertia",
    "classify",
    "normal",
    "check",
    "bounding_box",
    "raycast",
    "mesh",
    "display",
    "transform",
    "write_step",
    "read_step",
    "distance",
    "split",
    "section_area",
];

/// Offered only when looking for faults.
const PROBED: &[&str] = &["slab", "closest"];

struct Heartwood {
    probe: bool,
    /// What the check allows.
    gap: f64,
}

pub fn point(p: model::Vec3) -> Point {
    vec3(p[0], p[1], p[2])
}
pub fn array(p: Vec3) -> model::Vec3 {
    [p.x, p.y, p.z]
}
pub fn refused(e: BooleanError) -> Refusal {
    match e {
        BooleanError::TooFar => Refusal::invalid(e.to_string()),
        _ => Refusal::failed(e.to_string()),
    }
}
fn unrelated(e: RelateError) -> Refusal {
    match e {
        RelateError::Empty
        | RelateError::TooFar
        | RelateError::BadNumber
        | RelateError::NoNormal => Refusal::invalid(e.to_string()),
        _ => Refusal::failed(e.to_string()),
    }
}
fn points(p: &[model::Vec3]) -> Vec<Point> {
    p.iter().map(|p| point(*p)).collect()
}
fn cloned(bodies: &[&Body]) -> Vec<Body> {
    bodies.iter().map(|b| (*b).clone()).collect()
}
fn closeness(tolerance: f64) -> MeshOptions {
    MeshOptions { chord: tolerance, ..MeshOptions::default() }
}

/// A similarity as the kernel writes it. The kernel has no other maps.
fn similarity(m: &[[f64; 4]; 3]) -> Result<Transform, Refusal> {
    let col = |k: usize| vec3(m[0][k], m[1][k], m[2][k]);
    let c = [col(0), col(1), col(2)];
    let scale = ((c[0].dot(c[0]) + c[1].dot(c[1]) + c[2].dot(c[2])) / 3.0).sqrt();
    let off = (0..3).flat_map(|i| (0..3).map(move |j| (i, j))).map(|(i, j)| {
        let want = if i == j { scale * scale } else { 0.0 };
        powi(c[i].dot(c[j]) - want, 2)
    });
    // The bound is the one that the suite's definition of `transform` gives.
    if !(scale > 0.0 && off.sum::<f64>().sqrt() <= 1e-8 * scale * scale) {
        return Err(Refusal::unsupported(
            "Heartwood moves, turns, mirrors and scales, but does not stretch",
        ));
    }
    Ok(Transform { cols: c.map(|c| c / scale), t: col(3), scale })
}

impl Kernel for Heartwood {
    type Solid = Body;

    fn name(&self) -> String {
        "heartwood".into()
    }
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }
    fn supports(&self) -> Vec<String> {
        let more: &[&str] = if self.probe { PROBED } else { &[] };
        SUPPORTED.iter().chain(more).map(|s| s.to_string()).collect()
    }
    fn tolerance(&self) -> f64 {
        TOLERANCE
    }
    fn configuration(&self) -> String {
        let probe =
            if self.probe { "; PROBE: some functions are put together by the adapter" } else { "" };
        format!("STEP writer tolerance 1e-7 (default 1e-6){probe}")
    }

    fn make(&mut self, p: &Primitive) -> Result<Body, Refusal> {
        match p {
            Primitive::Slab { .. } if self.probe => probe::slab(p),
            _ => shapes::make(p),
        }
    }

    fn union(&mut self, a: &Body, b: &Body) -> Result<Body, Refusal> {
        boolean::union(a, b).map_err(refused)
    }
    fn intersection(&mut self, a: &Body, b: &Body) -> Result<Body, Refusal> {
        boolean::intersect(a, b).map_err(refused)
    }
    fn difference(&mut self, a: &Body, b: &Body) -> Result<Body, Refusal> {
        boolean::subtract(a, b).map_err(refused)
    }
    fn union_all(&mut self, solids: &[&Body]) -> Result<Body, Refusal> {
        boolean::union_all(&cloned(solids)).map_err(refused)
    }
    fn difference_all(&mut self, target: &Body, tools: &[&Body]) -> Result<Body, Refusal> {
        boolean::subtract_all(target, &cloned(tools)).map_err(refused)
    }

    fn volume(&mut self, s: &Body) -> Result<f64, Refusal> {
        Ok(mass(s).volume)
    }
    fn area(&mut self, s: &Body) -> Result<f64, Refusal> {
        Ok(mass(s).area)
    }
    fn centroid(&mut self, s: &Body) -> Result<Option<model::Vec3>, Refusal> {
        Ok((!s.is_empty()).then(|| array(mass(s).centroid)))
    }
    fn inertia(&mut self, s: &Body) -> Result<[[f64; 3]; 3], Refusal> {
        Ok(if s.is_empty() { [[0.0; 3]; 3] } else { mass(s).inertia })
    }
    fn check(&mut self, s: &Body) -> Result<Vec<String>, Refusal> {
        Ok(check(s, self.gap).err().iter().map(|e| e.to_string()).collect())
    }

    fn classify(&mut self, s: &Body, at: &[model::Vec3]) -> Result<Vec<Side>, Refusal> {
        let sides = query::contains_many(s, &points(at), TOLERANCE);
        Ok(sides
            .into_iter()
            .map(|side| match side {
                query::Side::In => Side::In,
                query::Side::Out => Side::Out,
                query::Side::On(_) => Side::On,
            })
            .collect())
    }

    /// The kernel gives the normal of one face. A point names the face through
    /// the kernel's own search for the closest point, and a point on an edge
    /// names several, which the suite does not let an adapter choose from.
    fn normal(
        &mut self,
        s: &Body,
        at: &[model::Vec3],
    ) -> Result<Vec<Option<model::Vec3>>, Refusal> {
        let at = points(at);
        let near = query::closest_many(s, &at);
        at.iter()
            .zip(near)
            .map(|(p, c)| match c {
                Some(c) if c.dist <= NAMES => match c.on {
                    Entity::Face(f) => Ok(Some(array(s.face(f).normal(*p)))),
                    _ => Err(Refusal::unsupported(
                        "a point on an edge or a corner, where several faces meet",
                    )),
                },
                _ => Ok(None),
            })
            .collect()
    }

    fn bounding_box(&mut self, s: &Body) -> Result<[model::Vec3; 2], Refusal> {
        let b = s.bbox();
        Ok([array(b.min), array(b.max)])
    }

    fn raycast(&mut self, s: &Body, o: model::Vec3, d: model::Vec3) -> Result<Vec<f64>, Refusal> {
        let long = point(d).norm();
        Ok(query::ray(s, point(o), point(d)).iter().map(|h| h.t * long).collect())
    }
    fn raycasts(
        &mut self,
        s: &Body,
        rays: &[(model::Vec3, model::Vec3)],
    ) -> Result<Vec<Vec<f64>>, Refusal> {
        let list: Vec<(Point, Vec3)> = rays.iter().map(|(o, d)| (point(*o), point(*d))).collect();
        let hits = query::rays_many(s, &list);
        Ok(hits
            .iter()
            .zip(&list)
            .map(|(h, (_, d))| h.iter().map(|h| h.t * d.norm()).collect())
            .collect())
    }

    fn mesh(&mut self, s: &Body, tolerance: f64) -> Result<Mesh, Refusal> {
        let m = mesh(s, &closeness(tolerance));
        Ok(Mesh::new(m.positions, m.triangles))
    }
    fn display(&mut self, s: &Body, tolerance: f64) -> Result<Display, Refusal> {
        Ok(draw::display(s, &closeness(tolerance)))
    }

    fn transform(&mut self, s: &Body, matrix: [[f64; 4]; 3]) -> Result<Body, Refusal> {
        Ok(s.transformed(&similarity(&matrix)?))
    }

    fn write_step(&mut self, s: &Body) -> Result<String, Refusal> {
        let mut out = Vec::new();
        let opts = WriteOptions { tolerance: TOLERANCE, ..WriteOptions::default() };
        heartwood_step::write(&[s], &opts, &mut out).map_err(|e| e.to_string())?;
        String::from_utf8(out).map_err(|e| e.to_string().into())
    }
    fn read_step(&mut self, text: &str) -> Result<Body, Refusal> {
        let got = heartwood_step::read_with(text.as_bytes(), &ReadOptions::default())
            .map_err(|e| Refusal::invalid(e.to_string()))?;
        // The reader gives what it can read and warns of the rest. The rest is mostly loose curves
        // and open surfaces. An assembly that lacks a part is refused, as its caller would do.
        if let Some(w) = got.warnings.iter().find(|w| w.kind == ErrorKind::Missing) {
            return Err(Refusal::failed(w.message.clone()));
        }
        let Some(first) = got.bodies.first() else {
            let why =
                got.warnings.first().map_or("the file has no solid".into(), |w| w.message.clone());
            return Err(Refusal::failed(why));
        };
        // Several solids of a file make one set. Each may be a body or a copy that shares one.
        let first: &Body = first;
        let mut all = first.clone();
        got.bodies.iter().skip(1).for_each(|b| all.append(b));
        Ok(all)
    }

    fn closest(&mut self, s: &Body, at: &[model::Vec3]) -> Result<Vec<model::Vec3>, Refusal> {
        if self.probe {
            Ok(probe::closest(s, &points(at)))
        } else {
            Err(Refusal::unsupported("closest"))
        }
    }
    fn distance(&mut self, a: &Body, b: &Body) -> Result<f64, Refusal> {
        relate::distance(a, b).map(|d| d.dist).map_err(unrelated)
    }
    fn split(&mut self, s: &Body, o: model::Vec3, n: model::Vec3) -> Result<(Body, Body), Refusal> {
        // What holds for a solid without faces is up to the adapter, by the rules of the suite.
        if s.is_empty() {
            return Ok((Body::new(), Body::new()));
        }
        relate::split(s, point(o), point(n)).map(|p| (p.above, p.below)).map_err(unrelated)
    }
    fn section_area(&mut self, s: &Body, o: model::Vec3, n: model::Vec3) -> Result<f64, Refusal> {
        if s.is_empty() {
            return Ok(0.0);
        }
        relate::section(s, point(o), point(n)).map(|s| s.area()).map_err(unrelated)
    }
}

fn main() -> std::io::Result<()> {
    let probe = std::env::var("HEARTWOOD_PROBE").is_ok_and(|v| v == "1");
    let gap =
        std::env::var("HEARTWOOD_PROBE_CHECK").ok().filter(|_| probe).and_then(|v| v.parse().ok());
    brep_protocol::serve(&mut Heartwood { probe, gap: gap.unwrap_or(TOLERANCE) })
}
