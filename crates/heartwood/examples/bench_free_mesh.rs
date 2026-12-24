//! Times the mesher on free-form faces and compares it with the analytic faces
//! of the same shape. Run with
//! `cargo run --release -p heartwood --example bench_free_mesh`. Words after
//! `--` pick the bodies whose name contains one of them.
//!
//! For each body and chord height it prints the number of triangles and the
//! fastest run in microseconds, for the analytic and for the NURBS body, on one
//! thread and on all threads. The last column is the largest distance between
//! a mesh and the true surface at some random points, as a part of the chord
//! height.

use heartwood::Body;
use heartwood::audit::Rng;
use heartwood::convert::to_nurbs;
use heartwood::mesh::{Mesh, MeshOptions, mesh, mesh_into};
use std::hint::black_box;
use std::time::{Duration, Instant};

#[path = "../tests/parts/mod.rs"]
mod parts;

fn time(mut f: impl FnMut()) -> f64 {
    let mut best = f64::INFINITY;
    let end = Instant::now() + Duration::from_millis(120);
    let mut runs = 0;
    while runs < 5 || Instant::now() < end {
        let s = Instant::now();
        f();
        best = best.min(s.elapsed().as_secs_f64() * 1e6);
        runs += 1;
    }
    best
}

/// Largest distance from the surfaces at random points of the mesh.
fn worst(b: &Body, m: &Mesh, samples: usize) -> f64 {
    let mut rng = Rng::new(5);
    let mut worst: f64 = 0.0;
    for k in 0..samples {
        let t = if samples >= m.triangles.len() {
            k % m.triangles.len()
        } else {
            (rng.unit() * m.triangles.len() as f64) as usize
        };
        let [p, q, r] = m.corners(t);
        let (x, y) = (rng.unit(), rng.unit());
        let (x, y) = if x + y > 1.0 { (1.0 - x, 1.0 - y) } else { (x, y) };
        let at = p + (q - p) * x + (r - p) * y;
        let d = b.face(m.face_of_triangle[t]).surface.dist(at).abs();
        worst = worst.max(d);
    }
    worst
}

fn main() {
    let pick: Vec<String> = std::env::args().skip(1).collect();
    let wanted = |name: &str| pick.is_empty() || pick.iter().any(|p| name.contains(p.as_str()));
    let mut cases: Vec<(&str, Option<Body>, Body)> = Vec::new();
    for (name, b) in parts::parts() {
        if wanted(name) {
            let free = to_nurbs(&b).unwrap();
            cases.push((name, Some(b), free));
        }
    }
    if wanted("C13 slab") {
        cases.push(("C13 slab", None, parts::slab(1)));
    }
    println!(
        "{:<20}{:>7}{:>10}{:>10}{:>8}{:>10}{:>10}{:>8}{:>10}{:>8}",
        "body", "chord", "analytic", "NURBS", "ratio", "analytic", "NURBS", "ns/tri", "threads", "worst"
    );
    for (name, exact, free) in &cases {
        for chord in [0.01, 0.001] {
            let o = MeshOptions {
                chord,
                ..Default::default()
            };
            let (m, mut kept) = (mesh(free, &o).unwrap(), Mesh::default());
            if !m.is_closed() || !m.bad_faces.is_empty() {
                println!("{name}: closed {}, bad {:?}", m.is_closed(), m.bad_faces);
            }
            let n = m.triangles.len();
            let one = time(|| mesh_into(free, &o, black_box(&mut kept)).unwrap());
            let all = time(|| drop(black_box(mesh(free, &o))));
            let off = worst(free, &m, 4000) / chord;
            let (count, ratio, before) = match exact {
                Some(b) => {
                    let k = mesh(b, &o).unwrap().triangles.len();
                    let t = time(|| mesh_into(b, &o, black_box(&mut kept)).unwrap());
                    (k.to_string(), format!("{:.2}", n as f64 / k as f64), format!("{t:.1}"))
                }
                None => ("-".into(), "-".into(), "-".into()),
            };
            println!(
                "{name:<20}{chord:>7}{count:>10}{n:>10}{ratio:>8}{before:>10}{one:>10.1}{:>8.0}{all:>10.1}{off:>8.3}",
                one * 1e3 / n as f64
            );
        }
    }
}
