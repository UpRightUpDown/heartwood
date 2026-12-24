//! Times the mesher on a few bodies. Run with
//! `cargo run --release -p heartwood --example bench_mesh`. Words after `--`
//! pick the bodies whose name contains one of them.
//!
//! Prints the median and the fastest run in microseconds: on one thread, on one
//! thread in the memory of the last mesh, and on all threads.

use heartwood::Body;
use heartwood::geom::{Curve, Surface};
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Vec3};
use heartwood::mesh::{Mesh, MeshOptions, mesh, mesh_into, mesh_serial};
use heartwood::primitives::{block, cone, cylinder, sphere, torus};
use heartwood::topo::{EdgeGeom, Face, Fin, VertId};
use std::f64::consts::TAU;
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A plate with `n` by `n` round holes, made from a block by hand.
fn plate(n: usize, r: f64, pitch: f64, h: f64) -> Body {
    let s = n as f64 * pitch;
    let mut b = block(&Frame::WORLD, vec3(s, s, h));
    let (mut bottom, mut top) = (Vec::new(), Vec::new());
    for i in 0..n * n {
        let c = vec3((i % n) as f64 + 0.5, (i / n) as f64 + 0.5, 0.0) * pitch;
        let f = Frame::WORLD.at(c);
        let mut ring = |z: f64| {
            let g = EdgeGeom::new(Curve::circle(f.at(c + Vec3::Z * z), r), 0.0, TAU);
            b.add_edge(Arc::new(g), [VertId::NONE; 2])
        };
        let (lo, hi) = (ring(0.0), ring(h));
        bottom.push(vec![Fin {
            edge: lo,
            fwd: true,
        }]);
        top.push(vec![Fin {
            edge: hi,
            fwd: false,
        }]);
        let wall = [
            vec![Fin {
                edge: lo,
                fwd: false,
            }],
            vec![Fin {
                edge: hi,
                fwd: true,
            }],
        ];
        b.add_face(Face::new(Surface::Cylinder { f, r }, false, wall));
    }
    for (z, holes) in [(-1.0, bottom), (1.0, top)] {
        let id = b
            .faces()
            .find(|(_, f)| f.normal(Vec3::ZERO).z == z)
            .unwrap()
            .0;
        let f = b.remove_face(id).unwrap();
        let loops = f.loops.iter().map(|l| l.to_vec()).chain(holes);
        b.add_face(Face::new(f.surface.clone(), true, loops));
    }
    b
}

fn time(mut f: impl FnMut()) -> (f64, f64) {
    let mut t = Vec::new();
    let end = Instant::now() + Duration::from_millis(400);
    while t.len() < 15 || (Instant::now() < end && t.len() < 20_000) {
        let s = Instant::now();
        f();
        t.push(s.elapsed().as_secs_f64() * 1e6);
    }
    t.sort_by(f64::total_cmp);
    (t[t.len() / 2], t[0])
}

fn main() {
    let f = Frame::WORLD;
    let opt = |chord| MeshOptions {
        chord,
        ..Default::default()
    };
    let cases = [
        ("block", block(&f, vec3(10.0, 20.0, 30.0)), 0.01),
        ("cylinder r5", cylinder(&f, 5.0, 20.0), 0.01),
        ("cone r5", cone(&f, 5.0, 0.0, 20.0), 0.01),
        ("sphere r5", sphere(&f, 5.0), 0.01),
        ("torus 10/3", torus(&f, 10.0, 3.0), 0.01),
        ("plate 1024 holes r3", plate(32, 3.0, 10.0, 5.0), 0.01),
        ("plate 1024 holes r1", plate(32, 1.0, 10.0, 5.0), 0.01),
        ("plate 10000 holes r3", plate(100, 3.0, 10.0, 5.0), 0.01),
    ];
    let pick: Vec<String> = std::env::args().skip(1).collect();
    println!(
        "{:<22}{:>10}{:>10}{:>10}{:>10}{:>10}{:>10}{:>10}",
        "body", "triangles", "1 thread", "fastest", "reused", "fastest", "threads", "fastest"
    );
    for (name, body, chord) in &cases {
        if !pick.is_empty() && !pick.iter().any(|p| name.contains(p.as_str())) {
            continue;
        }
        let m = mesh(body, &opt(*chord)).unwrap();
        assert!(m.is_closed() && m.bad_faces.is_empty(), "{name}");
        let o = opt(*chord);
        let mut kept = Mesh::default();
        let times = [
            time(|| drop(black_box(mesh_serial(body, &o)))),
            time(|| mesh_into(body, &o, black_box(&mut kept)).unwrap()),
            time(|| drop(black_box(mesh(body, &o)))),
        ];
        print!("{name:<22}{:>10}", m.triangles.len());
        for t in times {
            print!("{:>10.1}{:>10.1}", t.0, t.1);
        }
        println!();
    }
}
