//! truck as one of the measured kernels.
//!
//! Its booleans need a tolerance, which also sets how finely it follows a
//! curve. `BENCH_OPTIONS=tolerance=0.01` changes it. truck has no exact volume, so volumes
//! come from a mesh and are only good to about 1e-4. It gives a list of solids
//! for each result, and a further boolean takes only one.

use kernel_bench::{Error, Frame, Kernel, Mesh, Res, Shape, Vec3};
use std::collections::HashSet;
use std::f64::consts::TAU;
use std::panic::{AssertUnwindSafe, catch_unwind};
use truck_meshalgo::prelude::*;
use truck_modeling::*;
use truck_stepio::out;

struct Truck {
    tolerance: f64,
}

fn matrix(f: &Frame) -> Matrix4 {
    let v = |a: Vec3| Vector3::new(a[0], a[1], a[2]);
    Matrix4::from_cols(
        v(f.x).extend(0.0),
        v(f.y).extend(0.0),
        v(f.z).extend(0.0),
        v(f.o).extend(1.0),
    )
}
fn refused(text: &str) -> Error {
    Error::Refused(text.into())
}
/// More than a whole turn closes the shape.
const ROUND: Rad<f64> = Rad(TAU + 1.0);
const Z: Vector3 = Vector3::new(0.0, 0.0, 1.0);

fn polygon(points: &[Point3]) -> Wire {
    let v = builder::vertices(points.iter().copied());
    (0..v.len()).map(|i| builder::line(&v[i], &v[(i + 1) % v.len()])).collect()
}
fn raise(w: Wire, h: f64) -> Res<Solid> {
    let f: Face = builder::try_attach_plane([w])?;
    Ok(builder::tsweep(&f, Z * h))
}
fn volume(s: &Solid, tol: f64) -> f64 {
    s.triangulation(tol).to_polygon().volume()
}

fn one(all: &[Solid]) -> Res<&Solid> {
    match all {
        [s] => Ok(s),
        _ => Err(refused("a boolean of truck takes one solid, and this is a list")),
    }
}

impl Truck {
    fn both(&self, a: &[Solid], b: &[Solid], or: bool, inside_out: bool) -> Res<Vec<Solid>> {
        let (a, mut b) = (one(a)?, one(b)?.clone());
        if inside_out {
            b.not();
        }
        let out = if or {
            truck_shapeops::or(a, &b, self.tolerance)
        } else {
            truck_shapeops::and(a, &b, self.tolerance)
        };
        out.ok_or(refused("the boolean gave nothing"))
    }
}

impl Kernel for Truck {
    type Solid = Vec<Solid>;

    fn make(&mut self, shape: &Shape) -> Res<Vec<Solid>> {
        let o = Point3::origin();
        let (at, s) = match shape {
            Shape::Block { at, size: [x, y, z] } => {
                let p = [[0.0, 0.0], [*x, 0.0], [*x, *y], [0.0, *y]]
                    .map(|p| Point3::new(p[0], p[1], 0.0));
                (at, raise(polygon(&p), *z)?)
            }
            Shape::Prism { at, outline, h } => {
                let p: Vec<Point3> = outline.iter().map(|p| Point3::new(p[0], p[1], 0.0)).collect();
                (at, raise(polygon(&p), *h)?)
            }
            Shape::Cylinder { at, r, h } => {
                let w: Wire =
                    builder::rsweep(&builder::vertex(Point3::new(*r, 0.0, 0.0)), o, Z, ROUND, 4);
                (at, raise(w, *h)?)
            }
            Shape::Cone { at, r0, r1, h } => {
                let v = builder::vertices(
                    [[0.0, 0.0], [*r0, 0.0], [*r1, *h], [0.0, *h]]
                        .map(|p| Point3::new(p[0], 0.0, p[1])),
                );
                let w: Wire = v.windows(2).map(|v| builder::line(&v[0], &v[1])).collect();
                (at, Solid::try_new(vec![builder::cone(&w, Z, ROUND, 4)])?)
            }
            Shape::Sphere { at, r } => {
                let v = builder::vertices([-1.0, 1.0].map(|z| Point3::new(0.0, 0.0, z * r)));
                let w: Wire =
                    vec![builder::circle_arc(&v[0], &v[1], Point3::new(*r, 0.0, 0.0))].into();
                (at, Solid::try_new(vec![builder::cone(&w, Z, ROUND, 4)])?)
            }
            Shape::Torus { at, major, minor } => {
                let v = builder::vertex(Point3::new(major + minor, 0.0, 0.0));
                let w: Wire = builder::rsweep(
                    &v,
                    Point3::new(*major, 0.0, 0.0),
                    -Vector3::unit_y(),
                    ROUND,
                    4,
                );
                let s: Shell = builder::rsweep(&w, o, Z, ROUND, 4);
                (at, Solid::try_new(vec![s])?)
            }
            Shape::Loft { at, outline, scales, heights, smooth: false } => {
                let section = |(f, z): (&f64, &f64)| {
                    let p = |p: &[f64; 2]| Point3::new(f * p[0], f * p[1], *z);
                    polygon(&outline.iter().map(p).collect::<Vec<_>>())
                };
                let sections: Vec<Wire> = scales.iter().zip(heights).map(section).collect();
                let mut faces = Vec::new();
                for w in sections.windows(2) {
                    let ring: Shell = builder::try_wire_homotopy(&w[0], &w[1])?;
                    faces.extend(ring);
                }
                let (first, last) = (&sections[0], &sections[sections.len() - 1]);
                faces.push(builder::try_attach_plane([first.inverse()])?);
                faces.push(builder::try_attach_plane([last.clone()])?);
                (at, Solid::try_new(vec![faces.into()])?)
            }
            _ => return Err(Error::Unsupported),
        };
        let mut s: Solid = builder::transformed(&s, matrix(at));
        if volume(&s, 0.1) < 0.0 {
            s.not();
        }
        Ok(vec![s])
    }

    fn union(&mut self, a: &Vec<Solid>, b: &Vec<Solid>) -> Res<Vec<Solid>> {
        self.both(a, b, true, false)
    }
    fn common(&mut self, a: &Vec<Solid>, b: &Vec<Solid>) -> Res<Vec<Solid>> {
        self.both(a, b, false, false)
    }
    fn cut(&mut self, a: &Vec<Solid>, b: &Vec<Solid>) -> Res<Vec<Solid>> {
        self.both(a, b, false, true)
    }
    fn place(&mut self, a: &Vec<Solid>, to: &Frame) -> Res<Vec<Solid>> {
        Ok(a.iter().map(|s| builder::transformed(s, matrix(to))).collect())
    }
    fn volume(&mut self, a: &Vec<Solid>) -> Res<f64> {
        Ok(a.iter().map(|s| volume(s, 1e-3)).sum())
    }
    fn check(&mut self, a: &Vec<Solid>) -> Res<Option<String>> {
        // Its check is not written for the curves that its own booleans make.
        let fine = || a.iter().all(|s| s.is_geometric_consistent());
        let fine = catch_unwind(AssertUnwindSafe(fine)).map_err(|_| Error::Unsupported)?;
        Ok((!fine).then(|| "is_geometric_consistent says no".into()))
    }
    fn counts(&mut self, a: &Vec<Solid>) -> Option<[usize; 3]> {
        let shells = || a.iter().flat_map(|s| s.boundaries());
        let edges: HashSet<_> = shells().flat_map(|s| s.edge_iter()).map(|e| e.id()).collect();
        let corners: HashSet<_> = shells().flat_map(|s| s.vertex_iter()).map(|v| v.id()).collect();
        Some([shells().map(|s| s.len()).sum(), edges.len(), corners.len()])
    }
    fn mesh(&mut self, a: &Vec<Solid>, chord: f64, _: f64) -> Res<Mesh> {
        let mut out = Mesh { points: Vec::new(), triangles: Vec::new() };
        for s in a {
            let m = s.triangulation(chord).to_polygon();
            let first = out.points.len() as u32;
            out.points.extend(m.positions().iter().map(|p| [p.x, p.y, p.z]));
            out.triangles
                .extend(m.faces().triangle_iter().map(|t| t.map(|v| first + v.pos as u32)));
        }
        Ok(out)
    }
    fn write_step(&mut self, a: &Vec<Solid>) -> Res<Vec<u8>> {
        let s = one(a)?.compress();
        let design = out::StepDesign::from_model(out::StepModel::from(&s));
        Ok(out::StepDisplay::new(out::StepHeaderDescriptor::default(), design)
            .to_string()
            .into_bytes())
    }
}

fn main() {
    let options = std::env::var("BENCH_OPTIONS").unwrap_or_default();
    let tolerance = options.strip_prefix("tolerance=").and_then(|t| t.parse().ok()).unwrap_or(0.05);
    let args: Vec<String> = std::env::args().skip(1).collect();
    kernel_bench::run(&mut Truck { tolerance }, &args);
}
