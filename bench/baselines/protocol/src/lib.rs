//! Measures any kernel that has an adapter for the brep-conformance suite.
//!
//! Such an adapter implements the trait `Kernel` of the crate `brep-protocol`
//! and hands it to `serve`, which answers the suite. This crate takes the place
//! of `brep-protocol` when the adapter is built. All its types are the real ones,
//! but `serve` looks at the arguments of the program first: with a command of
//! `kernel-bench` it runs the cases, and without one it answers the suite. So the
//! adapters, which the authors of the suite wrote and reviewed, are used as they
//! are, and no kernel gets a runner that we could have written badly.

pub use real::*;

use kernel_bench as bench;
use model::{Primitive, Side};
use profile::{Profile, Seg};
use std::f64::consts::TAU;

/// Takes the place of `brep_protocol::serve`.
pub fn serve<K: Kernel>(kernel: &mut K) -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first() {
        None => real::serve(kernel),
        Some(a) if a == "version" => {
            println!("{} {}", kernel.name(), kernel.version());
            Ok(())
        }
        Some(_) => {
            let has = kernel.supports();
            bench::run(&mut Glue { kernel, has }, &args);
            Ok(())
        }
    }
}

struct Glue<'a, K> {
    kernel: &'a mut K,
    /// The functions that the adapter offers.
    has: Vec<String>,
}

fn frame(f: &bench::Frame) -> model::Frame {
    model::Frame { origin: f.o, x: f.x, y: f.y, z: f.z }
}

fn unit(v: bench::Vec3) -> bench::Vec3 {
    let l = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    v.map(|x| x / l)
}

/// A polygon, scaled about the origin.
fn polygon(outline: &[[f64; 2]], scale: f64) -> Profile {
    let corner = |i: usize| outline[i % outline.len()].map(|x| scale * x);
    let side = |i: usize| Seg::Line { a: corner(i), b: corner(i + 1) };
    Profile { loops: vec![(0..outline.len()).map(side).collect()] }
}

fn refused(e: Refusal) -> bench::Error {
    match e.kind {
        Kind::Unsupported => bench::Error::Unsupported,
        _ => bench::Error::Refused(e.to_string()),
    }
}

impl<K: Kernel> Glue<'_, K> {
    fn offers(&self, name: &str) -> bench::Res<()> {
        if self.has.iter().any(|h| h == name) { Ok(()) } else { Err(bench::Error::Unsupported) }
    }
}

/// Checks that the adapter offers a function and calls it.
macro_rules! call {
    ($self:ident . $name:ident ( $($arg:expr),* )) => {{
        $self.offers(stringify!($name))?;
        $self.kernel.$name($($arg),*).map_err(refused)
    }};
}

impl<K: Kernel> bench::Kernel for Glue<'_, K> {
    type Solid = K::Solid;

    fn make(&mut self, shape: &bench::Shape) -> bench::Res<K::Solid> {
        use bench::Shape as S;
        let (name, p) = match shape {
            S::Block { at, size } => ("box", Primitive::Box { frame: frame(at), size: *size }),
            S::Cylinder { at, r, h } => {
                ("cylinder", Primitive::Cylinder { frame: frame(at), radius: *r, height: *h })
            }
            S::Cone { at, r0, r1, h } => {
                ("cone", Primitive::Cone { frame: frame(at), bottom: *r0, top: *r1, height: *h })
            }
            S::Sphere { at, r } => ("sphere", Primitive::Sphere { frame: frame(at), radius: *r }),
            S::Torus { at, major, minor } => {
                ("torus", Primitive::Torus { frame: frame(at), major: *major, minor: *minor })
            }
            S::Prism { at, outline, h } => {
                let profile = polygon(outline, 1.0);
                ("extrude", Primitive::Extrude { frame: frame(at), profile, height: *h })
            }
            S::Field { at, heights } => {
                let knots: Vec<f64> = bench::KNOTS.iter().map(|k| k / 40.0).collect();
                let (frame, size) = (frame(at), [40.0, 40.0]);
                (
                    "slab",
                    Primitive::Slab {
                        frame,
                        size,
                        knots_u: knots.clone(),
                        knots_v: knots,
                        heights: heights.clone(),
                    },
                )
            }
            S::Slab { .. } => return Err(bench::Error::Unsupported),
            S::Loft { at, outline, scales, heights, smooth } => {
                let sections: Vec<Profile> = scales.iter().map(|f| polygon(outline, *f)).collect();
                if *smooth {
                    return call!(self.loft_through(&frame(at), &sections, heights));
                }
                // The suite has the straight way for two sections, the first one at the bottom.
                let ([1.0, scale], [0.0, height]) = (&scales[..], &heights[..]) else {
                    return Err(bench::Error::Unsupported);
                };
                let [profile, top] = [&sections[0], &sections[1]].map(Clone::clone);
                let loft = Primitive::Loft {
                    frame: frame(at),
                    profile,
                    scale: *scale,
                    height: *height,
                    top,
                };
                ("loft", loft)
            }
            S::Screw { at, outline, rise, turns } => {
                let (rise, angle) = (rise / TAU, turns * TAU);
                let profile = polygon(outline, 1.0);
                ("screw", Primitive::Screw { frame: frame(at), profile, rise, angle })
            }
        };
        if self.offers(name).is_ok() {
            return self.kernel.make(&p).map_err(refused);
        }
        // The suite, too, sends an extrusion or a revolution to a kernel without the primitive.
        let other = p.stand_in().ok_or(bench::Error::Unsupported)?;
        self.offers(other.kind())?;
        self.kernel.make(&other).map_err(refused)
    }

    fn union(&mut self, a: &K::Solid, b: &K::Solid) -> bench::Res<K::Solid> {
        call!(self.union(a, b))
    }
    fn common(&mut self, a: &K::Solid, b: &K::Solid) -> bench::Res<K::Solid> {
        call!(self.intersection(a, b))
    }
    fn cut(&mut self, a: &K::Solid, b: &K::Solid) -> bench::Res<K::Solid> {
        call!(self.difference(a, b))
    }
    fn union_all(&mut self, all: &[&K::Solid]) -> bench::Res<K::Solid> {
        call!(self.union_all(all))
    }
    fn cut_all(&mut self, a: &K::Solid, tools: &[&K::Solid]) -> bench::Res<K::Solid> {
        call!(self.difference_all(a, tools))
    }
    fn fillet(&mut self, a: &K::Solid, edges: &[bench::Vec3], r: f64) -> bench::Res<K::Solid> {
        call!(self.fillet(a, edges, r))
    }
    fn chamfer(&mut self, a: &K::Solid, edges: &[bench::Vec3], d: f64) -> bench::Res<K::Solid> {
        call!(self.chamfer(a, edges, d))
    }
    fn shell(&mut self, a: &K::Solid, open: &[bench::Vec3], t: f64) -> bench::Res<K::Solid> {
        call!(self.shell(a, open, t))
    }
    fn offset(&mut self, a: &K::Solid, d: f64) -> bench::Res<K::Solid> {
        call!(self.offset(a, d))
    }
    fn offset_faces(
        &mut self,
        a: &K::Solid,
        faces: &[bench::Vec3],
        d: f64,
    ) -> bench::Res<K::Solid> {
        call!(self.offset_faces(a, faces, d))
    }
    fn draft(
        &mut self,
        a: &K::Solid,
        faces: &[bench::Vec3],
        o: bench::Vec3,
        pull: bench::Vec3,
        angle: f64,
    ) -> bench::Res<K::Solid> {
        call!(self.draft(a, faces, o, pull, angle))
    }
    fn drawing(&mut self, a: &K::Solid, way: bench::Vec3, chord: f64) -> bench::Res<[f64; 2]> {
        let drawn = call!(self.project(a, unit(way), chord))?;
        let far = |p: &[[f64; 2]]| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
        let long = |all: &[Vec<[f64; 2]>]| all.iter().flat_map(|l| l.windows(2)).map(far).sum();
        Ok(bench::aside(|| [long(&drawn.visible), long(&drawn.hidden)]))
    }
    fn place(&mut self, a: &K::Solid, to: &bench::Frame) -> bench::Res<K::Solid> {
        let row = |i: usize| [to.x[i], to.y[i], to.z[i], to.o[i]];
        call!(self.transform(a, [row(0), row(1), row(2)]))
    }

    fn volume(&mut self, a: &K::Solid) -> bench::Res<f64> {
        call!(self.volume(a))
    }
    fn check(&mut self, a: &K::Solid) -> bench::Res<Option<String>> {
        call!(self.check(a)).map(|found| found.into_iter().next())
    }
    fn distance(&mut self, a: &K::Solid, b: &K::Solid) -> bench::Res<f64> {
        call!(self.distance(a, b))
    }
    /// The suite has no call for this. Boxes find the pairs that can be close,
    /// which does not count, and each of those is one distance.
    fn clashes(&mut self, all: &[&K::Solid], d: f64) -> bench::Res<usize> {
        self.offers("distance")?;
        self.offers("bounding_box")?;
        let boxes = bench::aside(|| {
            all.iter().map(|s| self.kernel.bounding_box(s)).collect::<Result<Vec<_>, _>>()
        });
        let boxes = boxes.map_err(refused)?;
        let mut n = 0;
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                let near = |k: usize| {
                    boxes[i][0][k] <= boxes[j][1][k] + d && boxes[j][0][k] <= boxes[i][1][k] + d
                };
                if (0..3).all(near) && self.kernel.distance(all[i], all[j]).map_err(refused)? < d {
                    n += 1;
                }
            }
        }
        Ok(n)
    }
    fn section(&mut self, a: &K::Solid, o: bench::Vec3, n: bench::Vec3) -> bench::Res<f64> {
        call!(self.section_area(a, o, unit(n)))
    }
    fn split(&mut self, a: &K::Solid, o: bench::Vec3, n: bench::Vec3) -> bench::Res<[K::Solid; 2]> {
        call!(self.split(a, o, unit(n))).map(|(p, q)| [p, q])
    }
    fn mesh(&mut self, a: &K::Solid, chord: f64, _: f64) -> bench::Res<bench::Mesh> {
        call!(self.mesh(a, chord))
            .map(|m| bench::Mesh { points: m.positions, triangles: m.triangles })
    }
    fn inside(&mut self, a: &K::Solid, points: &[bench::Vec3]) -> bench::Res<usize> {
        call!(self.classify(a, points))
            .map(|sides| sides.iter().filter(|s| **s == Side::In).count())
    }
    fn hits(&mut self, a: &K::Solid, rays: &[(bench::Vec3, bench::Vec3)]) -> bench::Res<usize> {
        self.offers("raycast")?;
        self.kernel.raycasts(a, rays).map(|all| all.iter().map(Vec::len).sum()).map_err(refused)
    }
    fn write_step(&mut self, a: &K::Solid) -> bench::Res<Vec<u8>> {
        call!(self.write_step(a)).map(String::into_bytes)
    }
    fn read_step(&mut self, text: &[u8]) -> bench::Res<K::Solid> {
        let text = std::str::from_utf8(text)?;
        call!(self.read_step(text))
    }
    fn reset(&mut self) {
        self.kernel.reset();
    }
}
