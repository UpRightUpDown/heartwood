//! Meshes of faces on free-form surfaces.

use heartwood::audit::Rng;
use heartwood::convert::to_nurbs;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::math::{Point, Vec2, Vec3, vec::vec2, vec::vec3};
use heartwood::mesh::{Mesh, MeshOptions, mesh, mesh_serial};
use heartwood::topo::{Body, Face};

#[path = "parts/leaf.rs"]
mod leaf;
mod parts;
use leaf::{Kind, inside, leaf, piece, sound, surface};

fn opt(chord: f64) -> MeshOptions {
    MeshOptions {
        chord,
        ..Default::default()
    }
}

/// The foot of a point on a face: how far away it is, and the outward normal
/// there. A search that starts from `last`, the parameters of the foot before,
/// is much faster than one over the whole surface, which follows when that ends
/// more than `most` away.
fn foot(f: &Face, p: Point, most: f64, last: &mut Option<Vec2>) -> (f64, Vec3) {
    let Some(s) = f.surface.free() else {
        return (f.surface.dist(p).abs(), f.normal(p));
    };
    let at = |uv: Vec2| {
        let n = s.surface().normal(uv.x, uv.y);
        (s.eval(uv).dist(p), if f.sense { n } else { -n })
    };
    // Each search takes a few steps only.
    for _ in 0..5 {
        let Some(from) = *last else { break };
        let uv = s.foot(p, Some(from));
        *last = Some(uv);
        if at(uv).0 <= most {
            return at(uv);
        }
    }
    let uv = s.foot(p, None);
    *last = Some(uv);
    at(uv)
}

/// Meshes a body and checks everything that can be said about the mesh. The
/// distance to the surface is looked up at about `samples` places.
fn verified(b: &Body, chord: f64, samples: usize) -> Result<Mesh, String> {
    let m = mesh_serial(b, &opt(chord)).map_err(|e| e.to_string())?;
    if !m.bad_faces.is_empty() {
        return Err(format!("bad faces {:?}", m.bad_faces));
    }
    if m.triangles.is_empty() || !m.is_closed() {
        return Err("not closed".into());
    }
    if m != mesh(b, &opt(chord)).unwrap() {
        return Err("threads change the result".into());
    }
    let mut rng = Rng::new(1);
    let few = samples as f64 / m.triangles.len() as f64;
    let most = chord * 1.001 + 1e-9;
    let mut last = (m.face_of_triangle[0], None);
    for i in 0..m.triangles.len() {
        let id = m.face_of_triangle[i];
        let f = b.face(id);
        if last.0 != id {
            last = (id, None);
        }
        let c = m.corners(i);
        let n = m.triangle_normals[i].map(|k| {
            let [x, y, z] = m.normals[k as usize].map(f64::from);
            vec3(x, y, z)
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
            let d = foot(f, p, most, &mut last.1).0;
            if d > most {
                return Err(format!("{} of the chord height at {p:?}, corners {c:?}", d / chord));
            }
            let k = (3.0 * rng.unit()) as usize;
            let pole = f.surface.free().is_some_and(|s| s.poles().iter().any(|p| p.p.dist(c[k]) < 1e-6));
            let (off, want) = foot(f, c[k], 1e-9, &mut last.1);
            if !pole && (off > 1e-6 || n[k].dist(want) > 1e-5) {
                return Err(format!("normal {:?} instead of {want:?} at {:?}, {off} away", n[k], c[k]));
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
fn parts_look_the_same_as_nurbs() {
    for (name, exact) in parts::parts() {
        let free = to_nurbs(&exact).unwrap();
        for chord in [0.03, 0.004] {
            let m = verified(&free, chord, 1500).unwrap_or_else(|e| panic!("{name}, chord {chord}: {e}"));
            let k = mesh(&exact, &opt(chord)).unwrap();
            let (n, most) = (m.triangles.len(), k.triangles.len() * 3 / 2);
            assert!(n <= most, "{name}, chord {chord}: {n} triangles, not {most} at most");
            // Both meshes are within the chord height of the same surface.
            let area = k.area();
            let (v, w) = (m.volume(), k.volume());
            assert!((v - w).abs() <= chord * area, "{name}, chord {chord}: volume {v}, not {w}");
            let a = m.area();
            assert!((a - area).abs() <= 0.02 * area, "{name}, chord {chord}: area {a}, not {area}");
        }
    }
}

#[test]
fn a_bumpy_slab_takes_few_triangles() {
    let b = parts::slab(1);
    for (chord, most) in [(0.1, 1300), (0.01, 9700)] {
        let m = verified(&b, chord, 4000).unwrap();
        let (n, v) = (m.triangles.len(), m.volume());
        assert!(n <= most, "chord {chord}: {n} triangles");
        assert!((v - 32000.0).abs() <= chord * m.area(), "chord {chord}: volume {v}");
    }
}

/// A rectangle in parts of the domain, anticlockwise.
fn rectangle(x: [f64; 2], y: [f64; 2]) -> Vec<Vec2> {
    vec![vec2(x[0], y[0]), vec2(x[1], y[0]), vec2(x[1], y[1]), vec2(x[0], y[1])]
}

/// Two polygons once around a closed direction, with the face between them.
fn belts(low: f64, high: f64) -> Vec<Vec<Vec2>> {
    let row = |y: f64| (0..4).map(move |i| vec2(0.1 + 0.25 * i as f64, y));
    vec![row(low).collect(), row(high).rev().collect()]
}

#[test]
fn faces_of_all_shapes() {
    let hole = |x: [f64; 2], y: [f64; 2]| {
        let mut l = rectangle(x, y);
        l.reverse();
        l
    };
    let turned = |l: Vec<Vec2>| l.into_iter().map(|q| vec2(q.y, q.x)).rev().collect::<Vec<_>>();
    let cases: Vec<(&str, Kind, Vec<Vec<Vec2>>)> = vec![
        ("a whole patch", Kind::Sheet, vec![rectangle([0.0, 1.0], [0.0, 1.0])]),
        (
            "a patch with two holes",
            Kind::Sheet,
            vec![
                rectangle([0.0, 1.0], [0.0, 1.0]),
                hole([0.2, 0.4], [0.3, 0.6]),
                hole([0.6, 0.9], [0.5, 0.7]),
            ],
        ),
        ("a whole tube", Kind::Tube, belts(0.0, 1.0)),
        ("a patch across the seam", Kind::Tube, vec![rectangle([0.8, 1.2], [0.2, 0.7])]),
        ("a cap with its pole inside", Kind::Cap, vec![belts(0.0, 1.0).swap_remove(1)]),
        (
            "a cap with its pole inside and a hole",
            Kind::Cap,
            vec![belts(0.0, 0.9).swap_remove(1), hole([0.3, 0.5], [0.4, 0.6])],
        ),
        // The side in the pole is a point, which leaves three.
        ("three sides with a pole", Kind::Cap, vec![rectangle([0.1, 0.4], [0.0, 0.8])]),
        ("three sides, most of the way round", Kind::Cap, vec![rectangle([0.1, 0.55], [0.0, 0.8])]),
        ("two sides between poles", Kind::Ball, vec![rectangle([0.1, 0.45], [0.0, 1.0])]),
        ("a whole ball", Kind::Ball, vec![]),
        ("a ball with a hole", Kind::Ball, vec![hole([0.3, 0.6], [0.4, 0.6])]),
        ("a whole ring", Kind::Ring, vec![]),
        ("a ring with a hole", Kind::Ring, vec![hole([0.7, 1.1], [0.8, 1.1])]),
        ("a piece of a ring", Kind::Ring, belts(0.3, 1.1)),
        (
            "a piece of a ring the other way",
            Kind::Ring,
            belts(0.3, 1.1).into_iter().map(turned).collect(),
        ),
    ];
    for (i, (name, kind, loops)) in cases.iter().enumerate() {
        for uneven in [3.0, 100.0] {
            // The first surface from here on that has no folds.
            let (s, _) = (100 * i as u64..)
                .map(|seed| (surface(&mut Rng::new(seed), *kind, 0.5, uneven), seed))
                .find(|(s, _)| sound(s))
                .unwrap();
            let loops: Vec<Vec<Vec2>> = loops
                .iter()
                .map(|l| l.iter().map(|&q| inside(&s, q)).collect())
                .collect();
            let b = leaf(&s, &loops);
            for chord in [0.05, 0.01] {
                verified(&b, chord, 300).unwrap_or_else(|e| panic!("{name}, chord {chord}: {e}"));
            }
        }
    }
}

/// A bumpy patch whose parameters run `k` times as fast at one end as at the
/// other. The shape is the same for every `k`.
fn hurried(k: f64) -> NurbsSurface {
    let z = [[0.0, 2.0, -1.0, 1.0], [1.0, 3.0, 0.0, -2.0], [2.0, -1.0, 2.0, 0.0], [0.0, 1.0, 3.0, 1.0]];
    let mut points = Vec::new();
    let mut weights = Vec::new();
    for (j, row) in z.iter().enumerate() {
        for (i, z) in row.iter().enumerate() {
            points.push(vec3(3.0 * i as f64, 3.0 * j as f64, *z));
            weights.push(k.powf(0.5 * (i + j) as f64));
        }
    }
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    NurbsSurface::new(3, 3, knots.clone(), knots, points, Some(weights)).unwrap()
}

#[test]
fn uneven_parameters_cost_no_triangles() {
    for chord in [0.02, 0.002] {
        let count = |k: f64| {
            let s = hurried(k);
            assert!(s.eval(0.0, 1.0).dist(vec3(0.0, 9.0, 0.0)) < 1e-12);
            let b = leaf(&s, &[rectangle([0.0, 1.0], [0.0, 1.0])]);
            let m = verified(&b, chord, 2000).unwrap_or_else(|e| panic!("speed {k}, chord {chord}: {e}"));
            m.triangles.len()
        };
        let (even, uneven) = (count(1.0), count(100.0));
        assert!(4 * uneven <= 5 * even, "chord {chord}: {uneven} triangles instead of {even}");
    }
}

#[test]
fn random_pieces_of_random_surfaces() {
    let done = (0..160).filter(|&seed| random(seed, 150) > 0).count();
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
