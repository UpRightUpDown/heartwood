//! Heartwood as one of the measured kernels.
//!
//! A new function of the kernel joins the cases with one line here: see
//! [`kernel_bench::Kernel`] for the names, such as `fillet` and `shell`.

use heartwood::Placed;
use heartwood::blend::{self, Chamfer};
use heartwood::boolean::{self, BooleanError};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::intersect::free::{Other, trace};
use heartwood::math::{self, Aabb, Point, Transform, vec::vec2, vec::vec3};
use heartwood::mesh::MeshOptions;
use heartwood::primitives as prim;
use heartwood::query::{Side, contains_many, nearest_on, rays_many};
use heartwood::relate::{Group, distance, section, split};
use heartwood::sweep::{Helix, Loft, Profile, coil, extrude, extrude_surface};
use heartwood::topo::{Body, EdgeId, check};
use heartwood::view::{self, View, draw};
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
fn slice(all: &[&Placed]) -> Vec<Body> {
    aside(|| all.iter().map(|b| b.body().clone()).collect())
}
fn done(r: Result<Body, BooleanError>) -> Res<Placed> {
    Ok(r?.into())
}

/// The edges nearest to some points, each with a size. A program knows its edges, so
/// the search does not count.
fn edges_at<T: Copy>(a: &Placed, points: &[Vec3], size: T) -> Vec<(EdgeId, T)> {
    let body = a.body();
    let far = |e: EdgeId, p: Vec3| nearest_on(body, e, point(p)).dist;
    aside(|| {
        let near = |p: &Vec3| {
            let all = body.edges().map(|(e, _)| (far(e, *p), e));
            all.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, e)| (e, size))
        };
        points.iter().filter_map(near).collect()
    })
}

/// A polygon on a frame, drawn `scale` times as large.
fn polygon(on: math::Frame, outline: &[[f64; 2]], scale: f64) -> Res<Profile> {
    let corners: Vec<_> = outline.iter().map(|q| (q[0] * scale, q[1] * scale)).collect();
    Ok(Profile::on(on).polygon(&corners).build()?)
}

/// The free-form surface of a shape, `height` above its frame.
fn surface(f: &math::Frame, heights: &[Vec<f64>]) -> Res<NurbsSurface> {
    // Control points run along the first parameter.
    let at = |i: usize, j: usize| f.to_world(vec3(station(i), station(j), heights[i][j]));
    let points = (0..64).map(|k| at(k % 8, k / 8)).collect();
    Ok(NurbsSurface::new(3, 3, KNOTS.to_vec(), KNOTS.to_vec(), points, None)?)
}

/// How long a line of a drawing is.
fn length(s: &view::Shape) -> f64 {
    let through = |n: usize| -> f64 {
        let at = |i: usize| s.at(i as f64 / n as f64);
        (0..n).map(|i| (at(i + 1) - at(i)).norm()).sum()
    };
    match s {
        view::Shape::Segment { .. } => through(1),
        view::Shape::Points(p) => through(p.len() - 1),
        // The error falls by 4 with twice the points, so this takes away most of it.
        _ => (4.0 * through(2048) - through(1024)) / 3.0,
    }
}

impl Kernel for Heartwood {
    /// A copy of a body with its place, which a program would keep for its parts.
    type Solid = Placed;

    fn make(&mut self, shape: &Shape) -> Res<Placed> {
        let made = match shape {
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
            Shape::Loft { at, outline, scales, heights, smooth } => {
                let f = frame(at);
                let mut l = Loft::new();
                for (scale, h) in scales.iter().zip(heights) {
                    l.profile(&polygon(f.at(f.o + f.z * *h), outline, *scale)?);
                }
                if !smooth {
                    l.ruled();
                }
                l.build()?
            }
            Shape::Screw { at, outline, rise, turns } => {
                let f = frame(at);
                let on = math::Frame { o: f.o, x: f.x, y: f.z, z: -f.y };
                // The radius of the helix has no say in where the polygon goes.
                coil(&polygon(on, outline, 1.0)?, &Helix::new(f, 1.0, *rise, *turns))?
            }
        };
        Ok(made.into())
    }

    fn union(&mut self, a: &Placed, b: &Placed) -> Res<Placed> {
        done(boolean::union(a.body(), b.body()))
    }
    fn common(&mut self, a: &Placed, b: &Placed) -> Res<Placed> {
        done(boolean::intersect(a.body(), b.body()))
    }
    fn cut(&mut self, a: &Placed, b: &Placed) -> Res<Placed> {
        done(boolean::subtract(a.body(), b.body()))
    }
    fn union_all(&mut self, all: &[&Placed]) -> Res<Placed> {
        done(boolean::union_all(&slice(all)))
    }
    fn cut_all(&mut self, a: &Placed, tools: &[&Placed]) -> Res<Placed> {
        done(boolean::subtract_all(a.body(), &slice(tools)))
    }
    fn fillet(&mut self, a: &Placed, edges: &[Vec3], r: f64) -> Res<Placed> {
        Ok(blend::fillet(a.body(), &edges_at(a, edges, r))?.into())
    }
    fn chamfer(&mut self, a: &Placed, edges: &[Vec3], d: f64) -> Res<Placed> {
        Ok(blend::chamfer(a.body(), &edges_at(a, edges, Chamfer::Equal(d)))?.into())
    }
    fn place(&mut self, a: &Placed, to: &Frame) -> Res<Placed> {
        Ok(a.moved(&Transform::to_frame(&frame(to))))
    }

    fn volume(&mut self, a: &Placed) -> Res<f64> {
        Ok(a.mass().volume)
    }
    fn check(&mut self, a: &Placed) -> Res<Option<String>> {
        Ok(check(a.body(), 1e-6).err().map(|e| e.to_string()))
    }
    fn counts(&mut self, a: &Placed) -> Option<[usize; 3]> {
        let a = a.original();
        Some([a.face_count(), a.edge_count(), a.vertex_count()])
    }
    fn mesh(&mut self, a: &Placed, chord: f64, angle: f64) -> Res<Mesh> {
        let m = a.mesh(&MeshOptions { chord, angle });
        // Points are three numbers in both, so this hands the memory over.
        Ok(Mesh { points: m.positions, triangles: m.triangles })
    }
    fn inside(&mut self, a: &Placed, points: &[Vec3]) -> Res<usize> {
        let p: Vec<Point> = points.iter().map(|p| point(*p)).collect();
        Ok(contains_many(a.body(), &p, 1e-7).iter().filter(|s| **s == Side::In).count())
    }
    fn hits(&mut self, a: &Placed, rays: &[(Vec3, Vec3)]) -> Res<usize> {
        let r: Vec<(Point, math::Vec3)> =
            rays.iter().map(|(o, d)| (point(*o), point(*d))).collect();
        Ok(rays_many(a.body(), &r).all().len())
    }
    fn distance(&mut self, a: &Placed, b: &Placed) -> Res<f64> {
        Ok(distance(a.body(), b.body())?.dist)
    }
    fn clashes(&mut self, all: &[&Placed], d: f64) -> Res<usize> {
        let all: Vec<Placed> = aside(|| all.iter().map(|b| (*b).clone()).collect());
        let found = Group::of_copies(&all)?.clashes(d)?;
        if found.unclear.is_empty() {
            Ok(found.pairs.len())
        } else {
            Err(Error::Refused("some pairs are unclear".into()))
        }
    }
    fn section(&mut self, a: &Placed, o: Vec3, n: Vec3) -> Res<f64> {
        let s = section(a.body(), point(o), point(n))?;
        Ok(aside(|| s.area()))
    }
    fn split(&mut self, a: &Placed, o: Vec3, n: Vec3) -> Res<[Placed; 2]> {
        let two = split(a.body(), point(o), point(n))?;
        Ok([two.below.into(), two.above.into()])
    }
    fn drawing(&mut self, a: &Placed, way: Vec3, chord: f64) -> Res<[f64; 2]> {
        // Without the edges at which a face goes on smoothly, as the case wants it.
        let opt = view::Options { tolerance: chord, hidden: true, smooth: false };
        let all = draw(std::slice::from_ref(a), &View::along(point(way)), &opt)?;
        let sum = |visible: bool| {
            all.lines.iter().filter(|l| l.visible == visible).map(|l| length(&l.shape)).sum()
        };
        Ok(aside(|| [sum(true), sum(false)]))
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
    fn write_step(&mut self, a: &Placed) -> Res<Vec<u8>> {
        let mut out = Vec::new();
        heartwood_step::write(&[a.body()], &WriteOptions::default(), &mut out)?;
        Ok(out)
    }
    fn read_step(&mut self, text: &[u8]) -> Res<Placed> {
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
