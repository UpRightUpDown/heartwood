//! brepkit as one of the measured kernels.
//!
//! Its volumes come from exact integrals where it has them, and otherwise from a
//! mesh with a chord of 0.001 mm.

use brepkit_io::step::{read_step, write_step};
use brepkit_math::mat::Mat4;
use brepkit_math::vec::Point3;
use brepkit_operations::OperationsError;
use brepkit_operations::blend_ops::{chamfer_v2, fillet_v2};
use brepkit_operations::boolean::{BooleanOp, BooleanOptions, boolean, compound_cut};
use brepkit_operations::classify::{PointClassification, classify_point};
use brepkit_operations::copy::copy_and_transform_solid;
use brepkit_operations::distance::{point_to_edge, point_to_face};
use brepkit_operations::extrude::extrude;
use brepkit_operations::measure::solid_volume;
use brepkit_operations::primitives as prim;
use brepkit_operations::shell_op::shell;
use brepkit_operations::tessellate::tessellate_solid_with_tolerance;
use brepkit_operations::transform::transform_solid;
use brepkit_operations::validate::validate_solid;
use brepkit_topology::Topology;
use brepkit_topology::builder::make_planar_face;
use brepkit_topology::edge::EdgeId;
use brepkit_topology::explorer::{solid_edges, solid_faces};
use brepkit_topology::solid::SolidId;
use kernel_bench::{Error, Frame, Kernel, Mesh, Res, Shape, Vec3, aside};

struct Brepkit {
    /// All solids live here, and solids are numbers.
    t: Topology,
}

fn matrix(f: &Frame) -> Mat4 {
    let row = |i: usize| [f.x[i], f.y[i], f.z[i], f.o[i]];
    Mat4([row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]])
}
fn point(p: &Vec3) -> Point3 {
    Point3::new(p[0], p[1], p[2])
}

impl Brepkit {
    fn edges(&self, a: SolidId, at: &[Vec3]) -> Res<Vec<EdgeId>> {
        aside(|| {
            let all = solid_edges(&self.t, a)?;
            let far = |e: EdgeId, p: &Vec3| point_to_edge(&self.t, point(p), e).map_or(f64::MAX, |d| d.distance);
            let near = |p| all.iter().copied().min_by(|a, b| far(*a, p).total_cmp(&far(*b, p))).expect("a solid has edges");
            Ok(at.iter().map(near).collect())
        })
    }
}

impl Kernel for Brepkit {
    type Solid = SolidId;

    fn make(&mut self, shape: &Shape) -> Res<SolidId> {
        let t = &mut self.t;
        let (at, id) = match shape {
            Shape::Block { at, size } => (at, prim::make_box(t, size[0], size[1], size[2])?),
            Shape::Cylinder { at, r, h } => (at, prim::make_cylinder(t, *r, *h)?),
            Shape::Cone { at, r0, r1, h } => (at, prim::make_cone(t, *r0, *r1, *h)?),
            Shape::Sphere { at, r } => (at, prim::make_sphere(t, *r, 32)?),
            Shape::Torus { at, major, minor } => (at, prim::make_torus(t, *major, *minor, 32)?),
            Shape::Prism { at, outline, h } => {
                let p: Vec<Point3> = outline.iter().map(|p| Point3::new(p[0], p[1], 0.0)).collect();
                let face = make_planar_face(t, &p, 1e-7)?;
                (at, extrude(t, face, brepkit_math::vec::Vec3::new(0.0, 0.0, 1.0), *h)?)
            }
            _ => return Err(Error::Unsupported),
        };
        transform_solid(t, id, &matrix(at))?;
        Ok(id)
    }
    fn union(&mut self, a: &SolidId, b: &SolidId) -> Res<SolidId> {
        Ok(boolean(&mut self.t, BooleanOp::Fuse, *a, *b)?)
    }
    fn common(&mut self, a: &SolidId, b: &SolidId) -> Res<SolidId> {
        Ok(boolean(&mut self.t, BooleanOp::Intersect, *a, *b)?)
    }
    fn cut(&mut self, a: &SolidId, b: &SolidId) -> Res<SolidId> {
        Ok(boolean(&mut self.t, BooleanOp::Cut, *a, *b)?)
    }
    fn cut_all(&mut self, a: &SolidId, tools: &[&SolidId]) -> Res<SolidId> {
        let tools: Vec<SolidId> = tools.iter().map(|t| **t).collect();
        Ok(compound_cut(&mut self.t, *a, &tools, BooleanOptions::default())?)
    }
    fn fillet(&mut self, a: &SolidId, at: &[Vec3], r: f64) -> Res<SolidId> {
        let edges = self.edges(*a, at)?;
        let out = fillet_v2(&mut self.t, *a, &edges, r)?;
        match out.failed.first() {
            Some((_, e)) => Err(Error::Refused(format!("an edge was left out: {e}"))),
            None => Ok(out.solid),
        }
    }
    fn chamfer(&mut self, a: &SolidId, at: &[Vec3], d: f64) -> Res<SolidId> {
        let edges = self.edges(*a, at)?;
        let out = chamfer_v2(&mut self.t, *a, &edges, d, d)?;
        match out.failed.first() {
            Some((_, e)) => Err(Error::Refused(format!("an edge was left out: {e}"))),
            None => Ok(out.solid),
        }
    }
    fn shell(&mut self, a: &SolidId, open: &[Vec3], thick: f64) -> Res<SolidId> {
        let faces = aside(|| -> Result<Vec<_>, OperationsError> {
            let all = solid_faces(&self.t, *a)?;
            let far = |f, p: &Vec3| point_to_face(&self.t, point(p), f).map_or(f64::MAX, |d| d.distance);
            let near = |p| all.iter().copied().min_by(|a, b| far(*a, p).total_cmp(&far(*b, p))).expect("a solid has faces");
            Ok(open.iter().map(near).collect())
        })?;
        Ok(shell(&mut self.t, *a, thick, &faces)?)
    }
    fn place(&mut self, a: &SolidId, to: &Frame) -> Res<SolidId> {
        Ok(copy_and_transform_solid(&mut self.t, *a, &matrix(to))?)
    }
    fn volume(&mut self, a: &SolidId) -> Res<f64> {
        Ok(solid_volume(&self.t, *a, 1e-3)?)
    }
    fn check(&mut self, a: &SolidId) -> Res<Option<String>> {
        let r = validate_solid(&self.t, *a)?;
        Ok((!r.is_valid()).then(|| format!("{:?}", r.issues.first())))
    }
    fn mesh(&mut self, a: &SolidId, chord: f64, angle: f64) -> Res<Mesh> {
        let m = tessellate_solid_with_tolerance(&self.t, *a, chord, angle)?;
        let points = m.positions.iter().map(|p| [p.x(), p.y(), p.z()]).collect();
        Ok(Mesh { points, triangles: m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect() })
    }
    fn inside(&mut self, a: &SolidId, points: &[Vec3]) -> Res<usize> {
        let mut n = 0;
        for p in points {
            n += usize::from(matches!(classify_point(&self.t, *a, point(p), 0.1, 1e-7)?, PointClassification::Inside));
        }
        Ok(n)
    }
    fn write_step(&mut self, a: &SolidId) -> Res<Vec<u8>> {
        Ok(write_step(&self.t, &[*a])?.into_bytes())
    }
    fn read_step(&mut self, text: &[u8]) -> Res<SolidId> {
        match read_step(std::str::from_utf8(text)?, &mut self.t)?[..] {
            [id] => Ok(id),
            ref all => Err(Error::Refused(format!("{} solids instead of one", all.len()))),
        }
    }
    fn reset(&mut self) {
        self.t = Topology::new();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    kernel_bench::run(&mut Brepkit { t: Topology::new() }, &args);
}
