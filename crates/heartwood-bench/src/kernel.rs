//! Heartwood as one of the measured kernels.
//!
//! A new function of the kernel joins the cases with one line here: see
//! [`kernel_bench::Kernel`] for the names, such as `fillet` and `shell`.

use heartwood::boolean::{self, BooleanError};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::intersect::free::{Other, trace};
use heartwood::math::{self, Aabb, Point, Transform, vec::vec2, vec::vec3};
use heartwood::mesh::{MeshOptions, mesh};
use heartwood::primitives as prim;
use heartwood::query::{Side, contains_many, rays_many};
use heartwood::relate::{Group, distance, section, split};
use heartwood::sweep::{Profile, extrude, extrude_surface};
use heartwood::topo::{Body, check};
use heartwood_step::{ReadOptions, WriteOptions};
use kernel_bench::{Error, Frame, KNOTS, Kernel, Mesh, Res, Shape, Sheet, Vec3, aside, station};

pub struct Heartwood;

fn point(p: Vec3) -> Point {
    vec3(p[0], p[1], p[2])
}
fn frame(f: &Frame) -> math::Frame {
    math::Frame { o: point(f.o), x: point(f.x), y: point(f.y), z: point(f.z) }
}
/// The kernel takes its tools as one slice of bodies, which a program has.
fn slice(all: &[&Body]) -> Vec<Body> {
    aside(|| all.iter().map(|b| (*b).clone()).collect())
}
fn done(r: Result<Body, BooleanError>) -> Res<Body> {
    Ok(r?)
}

/// The free-form surface of a shape, `height` above its frame.
fn surface(f: &math::Frame, heights: &[Vec<f64>]) -> Res<NurbsSurface> {
    // Control points run along the first parameter.
    let at = |i: usize, j: usize| f.to_world(vec3(station(i), station(j), heights[i][j]));
    let points = (0..64).map(|k| at(k % 8, k / 8)).collect();
    Ok(NurbsSurface::new(3, 3, KNOTS.to_vec(), KNOTS.to_vec(), points, None)?)
}

impl Kernel for Heartwood {
    type Solid = Body;

    fn make(&mut self, shape: &Shape) -> Res<Body> {
        Ok(match shape {
            Shape::Block { at, size } => prim::block(&frame(at), point(*size)),
            Shape::Cylinder { at, r, h } => prim::cylinder(&frame(at), *r, *h),
            Shape::Cone { at, r0, r1, h } => prim::cone(&frame(at), *r0, *r1, *h),
            Shape::Sphere { at, r } => prim::sphere(&frame(at), *r),
            Shape::Torus { at, major, minor } => prim::torus(&frame(at), *major, *minor),
            Shape::Prism { at, outline, h } => {
                let f = frame(at);
                let mut p = Profile::on(f);
                p.move_to(vec2(outline[0][0], outline[0][1]));
                for q in &outline[1..] {
                    p.line_to(vec2(q[0], q[1]));
                }
                p.close();
                extrude(&p.build()?, f.z * *h)?
            }
            Shape::Slab { at, heights, depth } => {
                let f = frame(at);
                extrude_surface(&surface(&f, heights)?, f.z * -depth)?
            }
            Shape::Field { at, heights } => {
                // The surface pushed down through the floor, and what stays above it.
                let f = frame(at);
                let top = heights.iter().flatten().fold(0.0f64, |a, b| a.max(*b));
                let deep = extrude_surface(&surface(&f, heights)?, f.z * (-2.0 * top))?;
                boolean::intersect(&deep, &prim::block(&f, vec3(40.0, 40.0, 2.0 * top)))?
            }
            // These wait for the functions of the kernel.
            Shape::Loft { .. } | Shape::Screw { .. } => return Err(Error::Unsupported),
        })
    }

    fn union(&mut self, a: &Body, b: &Body) -> Res<Body> {
        done(boolean::union(a, b))
    }
    fn common(&mut self, a: &Body, b: &Body) -> Res<Body> {
        done(boolean::intersect(a, b))
    }
    fn cut(&mut self, a: &Body, b: &Body) -> Res<Body> {
        done(boolean::subtract(a, b))
    }
    fn union_all(&mut self, all: &[&Body]) -> Res<Body> {
        done(boolean::union_all(&slice(all)))
    }
    fn cut_all(&mut self, a: &Body, tools: &[&Body]) -> Res<Body> {
        done(boolean::subtract_all(a, &slice(tools)))
    }
    fn place(&mut self, a: &Body, to: &Frame) -> Res<Body> {
        Ok(a.transformed(&Transform::to_frame(&frame(to))))
    }

    fn volume(&mut self, a: &Body) -> Res<f64> {
        Ok(heartwood::mass::volume(a))
    }
    fn check(&mut self, a: &Body) -> Res<Option<String>> {
        Ok(check(a, 1e-6).err().map(|e| e.to_string()))
    }
    fn counts(&mut self, a: &Body) -> Option<[usize; 3]> {
        Some([a.face_count(), a.edge_count(), a.vertex_count()])
    }
    fn mesh(&mut self, a: &Body, chord: f64, angle: f64) -> Res<Mesh> {
        let m = mesh(a, &MeshOptions { chord, angle });
        // Points are three numbers in both, so this hands the memory over.
        Ok(Mesh { points: m.positions, triangles: m.triangles })
    }
    fn inside(&mut self, a: &Body, points: &[Vec3]) -> Res<usize> {
        let p: Vec<Point> = points.iter().map(|p| point(*p)).collect();
        Ok(contains_many(a, &p, 1e-7).iter().filter(|s| **s == Side::In).count())
    }
    fn hits(&mut self, a: &Body, rays: &[(Vec3, Vec3)]) -> Res<usize> {
        let r: Vec<(Point, math::Vec3)> =
            rays.iter().map(|(o, d)| (point(*o), point(*d))).collect();
        Ok(rays_many(a, &r).all().len())
    }
    fn distance(&mut self, a: &Body, b: &Body) -> Res<f64> {
        Ok(distance(a, b)?.dist)
    }
    fn clashes(&mut self, all: &[&Body], d: f64) -> Res<usize> {
        let all = slice(all);
        let found = Group::new(&all)?.clashes(d)?;
        if found.unclear.is_empty() {
            Ok(found.pairs.len())
        } else {
            Err(Error::Refused("some pairs are unclear".into()))
        }
    }
    fn section(&mut self, a: &Body, o: Vec3, n: Vec3) -> Res<f64> {
        let s = section(a, point(o), point(n))?;
        Ok(aside(|| s.area()))
    }
    fn split(&mut self, a: &Body, o: Vec3, n: Vec3) -> Res<[Body; 2]> {
        let two = split(a, point(o), point(n))?;
        Ok([two.below, two.above])
    }
    fn cross(&mut self, a: &Sheet, b: &Sheet) -> Res<Vec<Vec<Vec3>>> {
        let s = surface(&frame(&a.at), &a.heights)?;
        let t = surface(&frame(&b.at), &b.heights)?;
        let all = Aabb { min: vec3(-1e3, -1e3, -1e3), max: vec3(1e3, 1e3, 1e3) };
        let found = trace(&s, Other::Nurbs(&t), &all, heartwood::TOL)?;
        Ok(found
            .lines
            .into_iter()
            .map(|l| l.points.iter().map(|p| [p.x, p.y, p.z]).collect())
            .collect())
    }
    fn write_step(&mut self, a: &Body) -> Res<Vec<u8>> {
        let mut out = Vec::new();
        heartwood_step::write(&[a], &WriteOptions::default(), &mut out)?;
        Ok(out)
    }
    fn read_step(&mut self, text: &[u8]) -> Res<Body> {
        let mut found = heartwood_step::read_with(text, &ReadOptions::default())?;
        match (found.bodies.pop(), found.bodies.len()) {
            (Some(b), 0) => Ok(b),
            (_, n) => Err(Error::Refused(format!(
                "not one solid but {n} more; {:?}",
                found.warnings.first()
            ))),
        }
    }
}
