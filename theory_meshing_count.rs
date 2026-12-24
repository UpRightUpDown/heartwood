//! Triangles of our meshes against the least number that theory allows, and
//! the true error by dense sampling. Run: t_meshing_count [chord ...]
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::geom::Surface;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::mesh::{Mesh, MeshOptions, mesh_serial};
use heartwood::primitives::*;
use heartwood::sweep::extrude_surface;
use heartwood::topo::Body;

/// A bicubic patch over [-1,1]^2 with the heights of a cubic polynomial, exact.
fn patch(f: impl Fn(f64, f64) -> f64) -> NurbsSurface {
    let n = 4;
    let at = |i: usize| -1.0 + 2.0 * i as f64 / 3.0;
    // Interpolate at 4 x 4 even places, then change to Bezier points.
    let m = [[1.0, 0.0, 0.0, 0.0], [-5.0 / 6.0, 3.0, -1.5, 1.0 / 3.0], [1.0 / 3.0, -1.5, 3.0, -5.0 / 6.0], [0.0, 0.0, 0.0, 1.0]];
    let mut p = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let mut z = 0.0;
            for a in 0..4 {
                for b in 0..4 {
                    z += m[i][a] * m[j][b] * f(at(a), at(b));
                }
            }
            p.push(vec3(at(i), at(j), z));
        }
    }
    let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    NurbsSurface::new(3, 3, k.clone(), k, p, None).unwrap()
}

fn gauss(s: &Surface, p: Vec3) -> f64 {
    let d = s.d2(s.invert(p));
    let n = d.du.cross(d.dv);
    let a2 = n.norm2();
    let n = n / a2.sqrt();
    (d.duu.dot(n) * d.dvv.dot(n) - d.duv.dot(n).powi(2)) / a2
}

/// Least number of triangles with their corners on the surface, from the
/// integral of the root of the curvature: positive part and negative part.
fn least(b: &Body, chord: f64, pick: impl Fn(&Surface) -> bool) -> (f64, f64) {
    let m = mesh_serial(b, &MeshOptions { chord: 2e-4, angle: 0.05 });
    let (mut pos, mut neg) = (0.0, 0.0);
    for t in 0..m.triangles.len() {
        let s = &b.face(m.face_of_triangle[t]).surface;
        if !pick(s) { continue; }
        let [p, q, r] = m.corners(t);
        let a = 0.5 * (q - p).cross(r - p).norm();
        let k = gauss(s, (p + q + r) / 3.0);
        if k > 0.0 { pos += a * k.sqrt() } else { neg += a * (-k).sqrt() }
    }
    (pos / (27f64.sqrt() / 2.0 * chord), neg / (20f64.sqrt() * chord))
}

/// Largest distance over all triangles of the chosen faces, by a net of 91
/// places in each triangle (fewer triangles are looked at in large meshes).
fn worst(b: &Body, m: &Mesh, pick: impl Fn(&Surface) -> bool) -> f64 {
    let step = (m.triangles.len() / 3000).max(1);
    let mut out = 0f64;
    for t in (0..m.triangles.len()).step_by(step) {
        let s = &b.face(m.face_of_triangle[t]).surface;
        if !pick(s) { continue; }
        let [p, q, r] = m.corners(t);
        for i in 0..=12 {
            for j in 0..=12 - i {
                let x = p + (q - p) * (i as f64 / 12.0) + (r - p) * (j as f64 / 12.0);
                out = out.max(s.dist(x).abs());
            }
        }
    }
    out
}

fn main() {
    let chords: Vec<f64> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect();
    let chords = if chords.is_empty() { vec![1e-2, 1e-3, 1e-4] } else { chords };
    let w = Frame::WORLD;
    let up = vec3(0.0, 0.0, -4.0);
    let free = |f: &dyn Fn(f64, f64) -> f64| extrude_surface(&patch(f), up).unwrap();
    let bodies: Vec<(&str, Body, bool)> = vec![
        ("sphere 1", sphere(&w, 1.0), false),
        ("torus 3 1", torus(&w, 3.0, 1.0), false),
        ("torus 1.5 1", torus(&w, 1.5, 1.0), false),
        ("bowl x2+y2", free(&|x, y| 0.3 * (x * x + y * y)), true),
        ("bowl 9x2+y2", free(&|x, y| 0.45 * x * x + 0.05 * y * y), true),
        ("saddle x2-y2", free(&|x, y| 0.3 * (x * x - y * y)), true),
        ("saddle xy", free(&|x, y| 0.6 * x * y), true),
        ("saddle 30 deg", free(&|x, y| 0.3 * (x * x - y * y) + 0.52 * x * y), true),
        ("saddle 9x2-y2", free(&|x, y| 0.45 * x * x - 0.05 * y * y), true),
        ("monkey", free(&|x, y| 0.3 * (x * x * x - 3.0 * x * y * y)), true),
        ("wave", free(&|x, y| 0.4 * (x * x * x - x) * (y * y * y - y) * 4.0), true),
    ];
    println!("{:<16}{:>8}{:>9}{:>10}{:>7}{:>8}{:>7}", "body", "chord", "ours", "least", "ratio", "worst", "neg%");
    for (n, b, f) in &bodies {
        let pick = |s: &Surface| if *f { s.free().is_some() && s.free().unwrap().frame().z.z.abs() > 0.5 } else { true };
        for &c in &chords {
            let m = mesh_serial(b, &MeshOptions { chord: c, angle: 1.5 });
            let ours = m.face_of_triangle.iter().filter(|f| pick(&b.face(**f).surface)).count();
            let (p, q) = least(b, c, pick);
            println!("{n:<16}{c:>8.0e}{ours:>9}{:>10.0}{:>7.2}{:>8.3}{:>6.0}%  bad {}", p + q, ours as f64 / (p + q), worst(b, &m, pick) / c, 100.0 * q / (p + q), m.bad_faces.len());
        }
    }
    // Faces that bend one way only: two triangles for each step at least.
    for (n, b, r) in [("cylinder 1 3", cylinder(&w, 1.0, 3.0), 1.0f64), ("cone 1 0.4 3", cone(&w, 1.0, 0.4, 3.0), 1.0)] {
        for &c in &chords {
            let m = mesh_serial(&b, &MeshOptions { chord: c, angle: 1.5 });
            let pick = |s: &Surface| !s.is_plane();
            let ours = m.face_of_triangle.iter().filter(|f| pick(&b.face(**f).surface)).count();
            let steps = |r: f64| (std::f64::consts::PI / (1.0 - c / r).acos()).ceil();
            let l = steps(r) + if n.starts_with("cone") { steps(0.4) } else { steps(r) };
            println!("{n:<16}{c:>8.0e}{ours:>9}{l:>10.0}{:>7.2}{:>8.3}", ours as f64 / l, worst(&b, &m, pick) / c);
        }
    }
}
