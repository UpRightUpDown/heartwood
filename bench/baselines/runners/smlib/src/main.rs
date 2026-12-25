//! SMLib, which NVIDIA released as part of usd-brep, as one of the measured
//! kernels, through the crate `smlib-rs`. SolidCraft's kernel is a port of it.
//!
//! Its booleans use their operands up, so they work on copies here, and the
//! copying does not count. The crate reads and writes no STEP files.

use kernel_bench::{Error, Frame, Kernel, Mesh, Res, Shape, Vec3, aside};
use smlib::{BooleanOp, Brep, CrossSection, EdgeHandle, FaceHandle, Tessellation};

struct Smlib;

fn to_frame(mut b: Brep, at: &Frame) -> Res<Brep> {
    b.transform(at.o, at.x, at.y)?;
    Ok(b)
}
fn copies(all: &[&Brep]) -> Res<Vec<Brep>> {
    aside(|| all.iter().map(|b| Ok(b.copy()?)).collect())
}
fn boolean(all: &[&Brep], op: BooleanOp) -> Res<Brep> {
    let mut all = copies(all)?;
    if all.len() > 2 {
        return smlib::merge_breps(all, op).map_err(|(e, _)| e.into());
    }
    let (Some(b), Some(a)) = (all.pop(), all.pop()) else {
        return Err(Error::Refused("two solids are needed".into()));
    };
    Ok(smlib::boolean(a, b, op)?)
}
/// The edges and one face beside each, for points on them.
fn edges(b: &Brep, points: &[Vec3]) -> (Vec<EdgeHandle>, Vec<FaceHandle>) {
    aside(|| {
        let all = b.edges();
        let far = |e: &smlib::Edge, p: Vec3| e.closest_point(p).map_or(f64::MAX, |c| c.2);
        let near = |p: &Vec3| {
            all.iter().min_by(|a, b| far(a, *p).total_cmp(&far(b, *p))).expect("a solid has edges")
        };
        points.iter().map(near).map(|e| (e.handle(), e.faces()[0].handle())).unzip()
    })
}

impl Kernel for Smlib {
    type Solid = Brep;

    fn make(&mut self, shape: &Shape) -> Res<Brep> {
        let o = [0.0; 3];
        let (at, b) = match shape {
            Shape::Block { at, size } => (at, smlib::create_box(o, size[0], size[1], size[2])?),
            Shape::Cylinder { at, r, h } => (at, smlib::create_cylinder(o, *r, *h)?),
            Shape::Cone { at, r0, r1, h } => (at, smlib::create_cone(o, *r0, *r1, *h)?),
            Shape::Sphere { at, r } => (at, smlib::create_sphere(o, *r)?),
            Shape::Torus { at, major, minor } => (at, smlib::create_torus(o, *major, *minor)?),
            Shape::Prism { at, outline, h } => {
                let p =
                    |i: usize| [outline[i % outline.len()][0], outline[i % outline.len()][1], 0.0];
                let sides = (0..outline.len()).map(|i| smlib::create_line_segment(p(i), p(i + 1)));
                (
                    at,
                    smlib::linear_sweep(
                        &sides.collect::<Result<Vec<_>, _>>()?,
                        [0.0, 0.0, 1.0],
                        *h,
                        true,
                    )?,
                )
            }
            Shape::Loft { at, outline, scales, heights, smooth } => {
                let mut sides = Vec::new();
                for (f, z) in scales.iter().zip(heights) {
                    let p = |i: usize| {
                        let p = outline[i % outline.len()];
                        [f * p[0], f * p[1], *z]
                    };
                    for i in 0..outline.len() {
                        sides.push(smlib::create_line_segment(p(i), p(i + 1))?);
                    }
                }
                let counts = vec![outline.len() as u32; heights.len()];
                // The degree across the sections. Of degree 1 it is straight between them.
                let degree = if *smooth { 3.min(heights.len() as u32 - 1) } else { 1 };
                (at, smlib::skin(&counts, &sides, degree, true)?)
            }
            _ => return Err(Error::Unsupported),
        };
        to_frame(b, at)
    }
    fn union(&mut self, a: &Brep, b: &Brep) -> Res<Brep> {
        boolean(&[a, b], BooleanOp::Union)
    }
    fn common(&mut self, a: &Brep, b: &Brep) -> Res<Brep> {
        boolean(&[a, b], BooleanOp::Intersection)
    }
    fn cut(&mut self, a: &Brep, b: &Brep) -> Res<Brep> {
        boolean(&[a, b], BooleanOp::Difference)
    }
    fn union_all(&mut self, all: &[&Brep]) -> Res<Brep> {
        boolean(all, BooleanOp::Union)
    }
    fn cut_all(&mut self, a: &Brep, tools: &[&Brep]) -> Res<Brep> {
        // Its difference of many bodies is not the first one without the rest.
        let tools = if tools.len() > 1 {
            boolean(tools, BooleanOp::Union)?
        } else {
            copies(tools)?.remove(0)
        };
        let a = copies(&[a])?.remove(0);
        Ok(smlib::boolean(a, tools, BooleanOp::Difference)?)
    }
    fn fillet(&mut self, a: &Brep, at: &[Vec3], r: f64) -> Res<Brep> {
        let mut a = aside(|| a.copy())?;
        let (edges, _) = edges(&a, at);
        a.fillet_edges(&edges, r, CrossSection::Circular, 1, 0.0)?;
        Ok(a)
    }
    fn chamfer(&mut self, a: &Brep, at: &[Vec3], d: f64) -> Res<Brep> {
        let mut a = aside(|| a.copy())?;
        let (edges, faces) = edges(&a, at);
        let d = vec![d; edges.len()];
        a.chamfer_two_distances(&edges, &faces, &d, &d)?;
        Ok(a)
    }
    fn shell(&mut self, a: &Brep, open: &[Vec3], t: f64) -> Res<Brep> {
        let faces: Vec<FaceHandle> = aside(|| {
            let all = a.faces();
            let far = |f: &smlib::Face, p: Vec3| f.closest_point(p).map_or(f64::MAX, |c| c.1);
            let near = |p: &Vec3| {
                all.iter()
                    .min_by(|a, b| far(a, *p).total_cmp(&far(b, *p)))
                    .expect("a solid has faces")
            };
            open.iter().map(|p| near(p).handle()).collect()
        });
        Ok(a.shell(-t, true, true, true, &faces)?)
    }
    fn offset(&mut self, a: &Brep, d: f64) -> Res<Brep> {
        Ok(a.offset(d, false, true)?)
    }
    fn offset_faces(&mut self, a: &Brep, faces: &[Vec3], d: f64) -> Res<Brep> {
        // It moves all faces of a solid or none.
        if aside(|| a.faces().len()) != faces.len() {
            return Err(Error::Unsupported);
        }
        Ok(a.offset(d, true, true)?)
    }
    fn place(&mut self, a: &Brep, to: &Frame) -> Res<Brep> {
        to_frame(a.copy()?, to)
    }
    fn volume(&mut self, a: &Brep) -> Res<f64> {
        // It gives up on some solids when asked for more than it can do.
        Ok(a.volume(1e-9).or_else(|_| a.volume(1e-6)).or_else(|_| a.volume(1e-4))?)
    }
    fn check(&mut self, a: &Brep) -> Res<Option<String>> {
        // Nothing is the right answer for the common part of two solids apart.
        let fine = a.face_count() == 0 || a.is_manifold_solid();
        Ok((!fine).then(|| "is_manifold_solid says no".into()))
    }
    fn counts(&mut self, a: &Brep) -> Option<[usize; 3]> {
        Some([a.face_count(), a.edge_count(), a.vertex_count()])
    }
    fn mesh(&mut self, a: &Brep, chord: f64, angle: f64) -> Res<Mesh> {
        let angle = angle.to_degrees();
        let m = a.tessellate(&Tessellation {
            chord,
            curve_angle_deg: angle,
            surface_angle_deg: angle,
            ..Tessellation::default()
        })?;
        // The stream has the corners of each face, ended by a negative number.
        let points = m.points().as_chunks::<3>().0.iter().map(|p| p.map(f64::from)).collect();
        let faces = m.stream().split(|i| *i < 0).filter(|f| f.len() == 3);
        Ok(Mesh {
            points,
            triangles: faces.map(|f| [f[0] as u32, f[1] as u32, f[2] as u32]).collect(),
        })
    }
}

fn main() {
    smlib::thread::start();
    let args: Vec<String> = std::env::args().skip(1).collect();
    kernel_bench::run(&mut Smlib, &args);
}
