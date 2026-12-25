//! remus as one of the measured kernels.
//!
//! A boolean that has no exact answer may come back as a mesh, and it says so.
//! Such a result is reported as an issue.

use kernel_bench::{Error, Frame, Kernel, Mesh, Res, Shape, Vec3, aside};
use remus::{
    BooleanOutcome, BooleanQuality, FaceId, Mat4, Model, OperationsError, Point3, SolidId, Topology,
};
use remus_math::vec::Point2;
use remus_operations::boolean::{BooleanOptions, compound_cut};
use remus_operations::classify::{PointClassification, classify_points};
use remus_operations::copy::copy_and_transform_solid;
use remus_operations::distance::{point_to_edge, point_to_face};
use remus_operations::draft::draft;
use remus_operations::loft::{loft, loft_smooth};
use remus_operations::offset_v2::{offset_solid_arc_v2, offset_solid_v2};
use remus_operations::projection::{project_edges, project_silhouettes};
use remus_operations::shell_op::shell;
use remus_topology::explorer::solid_faces;

struct Remus {
    /// All solids live in the model, and solids are numbers.
    model: Model,
}

#[derive(Clone, Copy)]
struct Solid {
    id: SolidId,
    exact: bool,
}

fn exact(id: SolidId) -> Solid {
    Solid { id, exact: true }
}
fn matrix(f: &Frame) -> Mat4 {
    let row = |i: usize| [f.x[i], f.y[i], f.z[i], f.o[i]];
    Mat4([row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]])
}
fn point(p: &Vec3) -> Point3 {
    Point3::new(p[0], p[1], p[2])
}
fn direction(p: &Vec3) -> remus::Vec3 {
    remus::Vec3::new(p[0], p[1], p[2])
}

/// How long some lines of a picture are.
fn length(lines: &[Vec<Point2>]) -> f64 {
    let far = |p: &[Point2]| (p[1].x() - p[0].x()).hypot(p[1].y() - p[0].y());
    lines.iter().flat_map(|l| l.windows(2)).map(far).sum()
}

impl Remus {
    /// The model with its topology taken out, for functions beside the facade.
    fn with<T>(&mut self, f: impl FnOnce(&mut Topology) -> T) -> T {
        let (mut t, context) = std::mem::take(&mut self.model).into_parts();
        let out = f(&mut t);
        self.model = Model::from_topology(t).with_operation_context(context);
        out
    }
    /// Nothing left is an answer, too. The kernel says so with an error when it cuts, and
    /// with a solid without faces when it intersects.
    fn outcome(&mut self, r: Result<BooleanOutcome, OperationsError>) -> Res<Solid> {
        match r {
            Err(OperationsError::EmptyResult { .. }) => {
                Ok(exact(self.with(Topology::add_empty_solid)))
            }
            r => r
                .map(|r| Solid { id: r.solid, exact: r.quality == BooleanQuality::Exact })
                .map_err(Error::from),
        }
    }
    fn is_empty(&self, a: &Solid) -> bool {
        self.model.topology().is_empty_solid(a.id)
    }
    fn edges(&mut self, a: &Solid, at: &[Vec3]) -> Res<Vec<remus::EdgeId>> {
        aside(|| {
            let all = self.model.solid_edges(a.id)?;
            Ok(self.with(|t| {
                let far = |e: remus::EdgeId, p: &Vec3| {
                    point_to_edge(t, point(p), e).map_or(f64::MAX, |d| d.distance)
                };
                let near = |p| {
                    all.iter()
                        .copied()
                        .min_by(|a, b| far(*a, p).total_cmp(&far(*b, p)))
                        .expect("a solid has edges")
                };
                at.iter().map(near).collect()
            }))
        })
    }
    fn faces(&mut self, a: &Solid, at: &[Vec3]) -> Res<Vec<FaceId>> {
        let found = aside(|| {
            self.with(|t| -> Result<Vec<_>, OperationsError> {
                let all = solid_faces(t, a.id)?;
                let far =
                    |f, p: &Vec3| point_to_face(t, point(p), f).map_or(f64::MAX, |d| d.distance);
                let near = |p| {
                    all.iter()
                        .copied()
                        .min_by(|a, b| far(*a, p).total_cmp(&far(*b, p)))
                        .expect("a solid has faces")
                };
                Ok(at.iter().map(near).collect())
            })
        })?;
        Ok(found)
    }
}

impl Kernel for Remus {
    type Solid = Solid;

    fn make(&mut self, shape: &Shape) -> Res<Solid> {
        let m = &mut self.model;
        let (at, id) = match shape {
            Shape::Block { at, size } => (at, m.make_box(size[0], size[1], size[2])?),
            Shape::Cylinder { at, r, h } => (at, m.make_cylinder(*r, *h)?),
            Shape::Cone { at, r0, r1, h } => (at, m.make_cone(*r0, *r1, *h)?),
            Shape::Sphere { at, r } => (at, m.make_sphere(*r, 32)?),
            Shape::Torus { at, major, minor } => (at, m.make_torus(*major, *minor, 32)?),
            Shape::Prism { at, outline, h } => {
                let p: Vec<Point3> = outline.iter().map(|p| Point3::new(p[0], p[1], 0.0)).collect();
                let face = m.make_planar_face(&p)?;
                (at, m.extrude(face, remus::Vec3::new(0.0, 0.0, 1.0), *h)?)
            }
            Shape::Loft { at, outline, scales, heights, smooth } => {
                let mut sections = Vec::new();
                for (f, z) in scales.iter().zip(heights) {
                    let p: Vec<Point3> =
                        outline.iter().map(|p| Point3::new(f * p[0], f * p[1], *z)).collect();
                    sections.push(m.make_planar_face(&p)?);
                }
                let way = if *smooth { loft_smooth } else { loft };
                (at, self.with(|t| way(t, &sections))?)
            }
            // It keeps the profile of a screw square to the helix, which gives another solid.
            _ => return Err(Error::Unsupported),
        };
        self.model.transform(id, &matrix(at))?;
        Ok(exact(id))
    }
    fn union(&mut self, a: &Solid, b: &Solid) -> Res<Solid> {
        let r = self.model.fuse(a.id, b.id);
        self.outcome(r)
    }
    fn common(&mut self, a: &Solid, b: &Solid) -> Res<Solid> {
        let r = self.model.intersect(a.id, b.id);
        self.outcome(r)
    }
    fn cut(&mut self, a: &Solid, b: &Solid) -> Res<Solid> {
        let r = self.model.cut(a.id, b.id);
        self.outcome(r)
    }
    fn cut_all(&mut self, a: &Solid, tools: &[&Solid]) -> Res<Solid> {
        let tools: Vec<SolidId> = tools.iter().map(|t| t.id).collect();
        Ok(exact(self.with(|t| compound_cut(t, a.id, &tools, BooleanOptions::default()))?))
    }
    fn fillet(&mut self, a: &Solid, at: &[Vec3], r: f64) -> Res<Solid> {
        let edges = self.edges(a, at)?;
        let out = self.model.fillet(a.id, &edges, r)?;
        if let Some((_, e)) = out.failed.first() {
            return Err(Error::Refused(format!("an edge was left out: {e}")));
        }
        Ok(exact(out.solid))
    }
    fn chamfer(&mut self, a: &Solid, at: &[Vec3], d: f64) -> Res<Solid> {
        let edges = self.edges(a, at)?;
        let out = self.model.chamfer(a.id, &edges, d, d)?;
        if let Some((_, e)) = out.failed.first() {
            return Err(Error::Refused(format!("an edge was left out: {e}")));
        }
        Ok(exact(out.solid))
    }
    fn shell(&mut self, a: &Solid, open: &[Vec3], thick: f64) -> Res<Solid> {
        let faces = self.faces(a, open)?;
        Ok(exact(self.with(|t| shell(t, a.id, thick, &faces))?))
    }
    fn offset(&mut self, a: &Solid, d: f64) -> Res<Solid> {
        Ok(exact(self.with(|t| offset_solid_arc_v2(t, a.id, d))?))
    }
    fn offset_faces(&mut self, a: &Solid, faces: &[Vec3], d: f64) -> Res<Solid> {
        // It moves all faces of a solid or none.
        if aside(|| self.with(|t| solid_faces(t, a.id)))?.len() != faces.len() {
            return Err(Error::Unsupported);
        }
        Ok(exact(self.with(|t| offset_solid_v2(t, a.id, d))?))
    }
    fn draft(&mut self, a: &Solid, at: &[Vec3], o: Vec3, pull: Vec3, angle: f64) -> Res<Solid> {
        let faces = self.faces(a, at)?;
        let id = self.with(|t| draft(t, a.id, &faces, direction(&pull), point(&o), angle))?;
        Ok(exact(id))
    }
    fn drawing(&mut self, a: &Solid, way: Vec3, chord: f64) -> Res<[f64; 2]> {
        let (o, across) = (point(&[0.0; 3]), way[0].abs() < 0.5 * direction(&way).length());
        let x = direction(&if across { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
        let way = direction(&way);
        let edges = self.with(|t| project_edges(t, a.id, o, way, x, true, chord))?;
        let round = self.with(|t| project_silhouettes(t, a.id, o, way, x, true, chord))?;
        if let Some(f) = round.unsupported.first() {
            return Err(Error::Refused(format!("a face has no outline: {f:?}")));
        }
        Ok(aside(|| {
            [
                length(&edges.visible) + length(&round.visible),
                length(&edges.hidden) + length(&round.hidden),
            ]
        }))
    }
    fn place(&mut self, a: &Solid, to: &Frame) -> Res<Solid> {
        let id = self.with(|t| copy_and_transform_solid(t, a.id, &matrix(to)))?;
        Ok(Solid { id, exact: a.exact })
    }
    fn volume(&mut self, a: &Solid) -> Res<f64> {
        // It refuses to measure a solid without faces.
        if self.is_empty(a) { Ok(0.0) } else { Ok(self.model.mass_properties(a.id)?.mass) }
    }
    fn check(&mut self, a: &Solid) -> Res<Option<String>> {
        if !a.exact {
            return Ok(Some("the boolean fell back to a mesh".into()));
        }
        if self.is_empty(a) {
            return Ok(None);
        }
        let r = self.model.validate(a.id)?;
        Ok((!r.is_valid()).then(|| format!("{:?}", r.issues.first())))
    }
    fn mesh(&mut self, a: &Solid, chord: f64, angle: f64) -> Res<Mesh> {
        let m = self.model.tessellate_with_tolerance(a.id, chord, angle)?;
        let points = m.positions.iter().map(|p| [p.x(), p.y(), p.z()]).collect();
        Ok(Mesh { points, triangles: m.indices.as_chunks::<3>().0.to_vec() })
    }
    fn inside(&mut self, a: &Solid, points: &[Vec3]) -> Res<usize> {
        let p: Vec<Point3> = points.iter().map(point).collect();
        let sides = self.with(|t| classify_points(t, a.id, &p, 0.1, 1e-7))?;
        Ok(sides.iter().filter(|s| matches!(s, PointClassification::Inside)).count())
    }
    fn write_step(&mut self, a: &Solid) -> Res<Vec<u8>> {
        Ok(self.model.write_step(&[a.id])?.into_bytes())
    }
    fn read_step(&mut self, text: &[u8]) -> Res<Solid> {
        match self.model.read_step(std::str::from_utf8(text)?)?[..] {
            [id] => Ok(exact(id)),
            ref all => Err(Error::Refused(format!("{} solids instead of one", all.len()))),
        }
    }
    fn reset(&mut self) {
        self.model = Model::new();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    kernel_bench::run(&mut Remus { model: Model::new() }, &args);
}
