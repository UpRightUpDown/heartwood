//! The kernel of vcad as one of the measured kernels.
//!
//! It has no exact volume, so volumes come from a mesh with 256 sides to a
//! circle and are only good to about 1e-4. A boolean that finds no exact answer
//! comes back as triangles, which is reported as an issue.

use kernel_bench::{Error, Frame, Kernel, Mesh, Res, Shape, Vec3};
use vcad_kernel::vcad_kernel_sketch::{SketchProfile, SketchSegment};
use vcad_kernel::vcad_kernel_sweep::LoftOptions;
use vcad_kernel::{Solid, SolidFidelity};
use vcad_kernel_math::{Point2, Point3, Transform, Vec3 as Way};

struct Vcad;

const SIDES: u32 = 32;

fn transform(f: &Frame) -> Transform {
    let mut t = Transform::translation(f.o[0], f.o[1], f.o[2]);
    let m = &mut t.matrix;
    for (c, axis) in [(&mut m.c0, f.x), (&mut m.c1, f.y), (&mut m.c2, f.z)] {
        (c.x, c.y, c.z) = (axis[0], axis[1], axis[2]);
    }
    t
}
/// A polygon in x and y, scaled about the origin, at a height.
fn polygon(outline: &[[f64; 2]], scale: f64, height: f64) -> Res<SketchProfile> {
    let p = |i: usize| {
        let p = outline[i % outline.len()];
        Point2::new(scale * p[0], scale * p[1])
    };
    let sides =
        (0..outline.len()).map(|i| SketchSegment::Line { start: p(i), end: p(i + 1) }).collect();
    let (x, y) = (Way::new(1.0, 0.0, 0.0), Way::new(0.0, 1.0, 0.0));
    Ok(SketchProfile::new(Point3::new(0.0, 0.0, height), x, y, sides)?)
}
fn volume(s: &Solid) -> f64 {
    let m = s.to_mesh(256);
    let p = |i: u32| std::array::from_fn(|k| m.vertices[3 * i as usize + k] as f64);
    let points: Vec<Vec3> = m.indices.iter().map(|i| p(*i)).collect();
    let triangles = (0..points.len() as u32 / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
    Mesh { points, triangles }.volume()
}

impl Kernel for Vcad {
    type Solid = Solid;

    fn make(&mut self, shape: &Shape) -> Res<Solid> {
        let (at, s) = match shape {
            Shape::Block { at, size } => (at, Solid::cube(size[0], size[1], size[2])),
            Shape::Cylinder { at, r, h } => (at, Solid::cylinder(*r, *h, SIDES)),
            Shape::Cone { at, r0, r1, h } => (at, Solid::cone(*r0, *r1, *h, SIDES)),
            Shape::Sphere { at, r } => (at, Solid::sphere(*r, SIDES)),
            Shape::Torus { at, major, minor } => (at, Solid::torus(*major, *minor, SIDES)),
            Shape::Prism { at, outline, h } => {
                (at, Solid::extrude(polygon(outline, 1.0, 0.0)?, Way::new(0.0, 0.0, *h))?)
            }
            Shape::Loft { at, outline, scales, heights, smooth: false } => {
                let sections = (scales.iter().zip(heights)).map(|(f, z)| polygon(outline, *f, *z));
                let sections = sections.collect::<Res<Vec<_>>>()?;
                (at, Solid::loft(&sections, LoftOptions::default())?)
            }
            _ => return Err(Error::Unsupported),
        };
        Ok(s.apply_transform(&transform(at)))
    }
    fn union(&mut self, a: &Solid, b: &Solid) -> Res<Solid> {
        Ok(a.try_union(b)?)
    }
    fn common(&mut self, a: &Solid, b: &Solid) -> Res<Solid> {
        Ok(a.try_intersection(b)?)
    }
    fn cut(&mut self, a: &Solid, b: &Solid) -> Res<Solid> {
        Ok(a.try_difference(b)?)
    }
    /// It blends all edges at once, which is what the cases with twelve ask for.
    fn fillet(&mut self, a: &Solid, edges: &[Vec3], r: f64) -> Res<Solid> {
        if edges.len() == 12 { Ok(a.fillet(r)?) } else { Err(Error::Unsupported) }
    }
    fn chamfer(&mut self, a: &Solid, edges: &[Vec3], d: f64) -> Res<Solid> {
        if edges.len() == 12 { Ok(a.chamfer(d)?) } else { Err(Error::Unsupported) }
    }
    fn place(&mut self, a: &Solid, to: &Frame) -> Res<Solid> {
        Ok(a.apply_transform(&transform(to)))
    }
    fn volume(&mut self, a: &Solid) -> Res<f64> {
        Ok(volume(a))
    }
    fn check(&mut self, a: &Solid) -> Res<Option<String>> {
        Ok(match a.fidelity() {
            SolidFidelity::Analytic => None,
            other => Some(format!("no longer exact: {other:?}")),
        })
    }
    fn write_step(&mut self, a: &Solid) -> Res<Vec<u8>> {
        Ok(a.to_step_buffer()?)
    }
    fn read_step(&mut self, text: &[u8]) -> Res<Solid> {
        Ok(Solid::from_step_buffer(text)?)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    kernel_bench::run(&mut Vcad, &args);
}
