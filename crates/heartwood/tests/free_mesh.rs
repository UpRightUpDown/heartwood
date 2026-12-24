//! Meshes of faces on free-form surfaces.

use heartwood::audit::Rng;
use heartwood::mesh::{Mesh, MeshOptions, mesh, mesh_serial};
use heartwood::topo::Body;

#[path = "parts/leaf.rs"]
mod leaf;
use leaf::{Kind, leaf, piece, sound, surface};

fn opt(chord: f64) -> MeshOptions {
    MeshOptions {
        chord,
        ..Default::default()
    }
}

/// Meshes a body and checks everything that can be said about the mesh. The
/// distance to the surface is looked up at about `samples` places.
fn verified(b: &Body, chord: f64, samples: usize) -> Result<Mesh, String> {
    let m = mesh_serial(b, &opt(chord));
    if !m.bad_faces.is_empty() {
        return Err(format!("bad faces {:?}", m.bad_faces));
    }
    if m.triangles.is_empty() || !m.is_closed() {
        return Err("not closed".into());
    }
    if m != mesh(b, &opt(chord)) {
        return Err("threads change the result".into());
    }
    let mut rng = Rng::new(1);
    let few = samples as f64 / m.triangles.len() as f64;
    for (i, _) in m.triangles.iter().enumerate() {
        let f = b.face(m.face_of_triangle[i]);
        let c = m.corners(i);
        let n = m.triangle_normals[i].map(|k| {
            let [x, y, z] = m.normals[k as usize].map(f64::from);
            heartwood::math::vec::vec3(x, y, z)
        });
        let up = (c[1] - c[0]).cross(c[2] - c[0]);
        let long = (0..3).map(|k| c[k].dist(c[(k + 1) % 3])).fold(0.0, f64::max);
        if up.norm() > 1e-9 * long * long && up.dot(n[0] + n[1] + n[2]) <= 0.0 {
            return Err(format!("turned over at {:?}", c[0]));
        }
        let mut left = few;
        while left > rng.unit() {
            left -= 1.0;
            let (x, y) = (rng.unit(), rng.unit());
            let (x, y) = if x + y > 1.0 { (1.0 - x, 1.0 - y) } else { (x, y) };
            let p = c[0] + (c[1] - c[0]) * x + (c[2] - c[0]) * y;
            let d = f.surface.dist(p).abs();
            if d > chord * 1.001 + 1e-9 {
                return Err(format!("{} of the chord height at {p:?}, corners {c:?}", d / chord));
            }
            let k = (3.0 * rng.unit()) as usize;
            let want = f.normal(c[k]);
            let pole = f.surface.free().is_some_and(|s| s.poles().iter().any(|p| p.p.dist(c[k]) < 1e-6));
            if !pole && n[k].dist(want) > 1e-5 {
                return Err(format!("normal {:?} instead of {want:?} at {:?}", n[k], c[k]));
            }
        }
    }
    Ok(m)
}

const KINDS: [Kind; 5] = [Kind::Sheet, Kind::Tube, Kind::Cap, Kind::Ball, Kind::Ring];

/// Random pieces of random surfaces. Returns the number of triangles.
fn random(seed: u64, samples: usize) -> usize {
    let mut rng = Rng::new(seed);
    let kind = KINDS[(seed % 5) as usize];
    let rough = 1.2 * rng.unit();
    let uneven = if rng.unit() < 0.3 { 100.0 } else { 3.0 };
    let s = surface(&mut rng, kind, rough, uneven);
    if !sound(&s) {
        return 0;
    }
    let loops = piece(&mut rng, kind, &s);
    let b = leaf(&s, &loops);
    let chord = 0.1 * 0.01f64.powf(rng.unit());
    match verified(&b, chord, samples) {
        Ok(m) => m.triangles.len(),
        Err(e) => panic!(
            "seed {seed}: {kind:?} of degrees {:?}, {} loops, chord {chord}: {e}",
            s.degrees(),
            loops.len()
        ),
    }
}

#[test]
fn random_pieces_of_random_surfaces() {
    let done = (0..200).filter(|&seed| random(seed, 200) > 0).count();
    println!("{done} faces");
}

/// A wider search, for work on the mesher. The variables `FROM` and `TO` give
/// the range of seeds.
#[test]
#[ignore = "a long search for faces that fail"]
fn many_random_pieces() {
    let get = |k: &str, or: u64| std::env::var(k).map_or(or, |x| x.parse().unwrap());
    let mut bad = 0;
    for seed in get("FROM", 0)..get("TO", 5000) {
        let start = std::time::Instant::now();
        bad += std::panic::catch_unwind(|| random(seed, 300)).is_err() as u32;
        let t = start.elapsed().as_secs_f64();
        if t > 0.5 {
            println!("seed {seed} took {t:.2} s");
        }
    }
    assert_eq!(bad, 0, "faces failed");
}
