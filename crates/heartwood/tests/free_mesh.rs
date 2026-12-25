//! Meshes of faces on free-form surfaces.

use heartwood::audit::Rng;
use heartwood::convert::to_nurbs;
use heartwood::geom::Surface;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::mass::volume;
use heartwood::math::{Point, Vec2, Vec3, vec::vec2, vec::vec3};
use heartwood::mesh::{Mesh, MeshOptions, mesh, mesh_serial};
use heartwood::sweep::extrude_surface;
use heartwood::topo::{Body, Face};

#[path = "parts/leaf.rs"]
mod leaf;
mod parts;
use leaf::{Kind, inside, leaf, piece, sound, surface};

fn opt(chord: f64) -> MeshOptions {
    MeshOptions { chord, ..Default::default() }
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
    if m.deviation > chord * (1.0 + 1e-9) {
        return Err(format!(
            "says itself that it is {} of the chord height off",
            m.deviation / chord
        ));
    }
    let mut rng = Rng::new(1);
    let few = samples as f64 / m.triangles.len() as f64;
    // Distances are not found more exactly than this.
    let most = m.deviation * (1.0 + 1e-7) + 1e-10;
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
                return Err(format!("{d} off at {p:?}, not {}, corners {c:?}", m.deviation));
            }
            let k = (3.0 * rng.unit()) as usize;
            let pole =
                f.surface.free().is_some_and(|s| s.poles().iter().any(|p| p.p.dist(c[k]) < 1e-6));
            let (off, want) = foot(f, c[k], 1e-9, &mut last.1);
            if !pole && (off > 1e-6 || n[k].dist(want) > 1e-5) {
                return Err(format!(
                    "normal {:?} instead of {want:?} at {:?}, {off} away",
                    n[k], c[k]
                ));
            }
        }
    }
    Ok(m)
}

/// The largest distance between a mesh and the surfaces of its faces, found by a
/// search on every triangle: a coarse grid, and from the best place there on with
/// steps that get shorter.
fn farthest(b: &Body, m: &Mesh) -> f64 {
    let mut most = 0f64;
    let mut last = (m.face_of_triangle[0], None);
    for i in 0..m.triangles.len() {
        let id = m.face_of_triangle[i];
        if last.0 != id {
            last = (id, None);
        }
        let c = m.corners(i);
        let mut off = |x: f64, y: f64| {
            let p = c[0] + (c[1] - c[0]) * x + (c[2] - c[0]) * y;
            foot(b.face(id), p, m.deviation, &mut last.1).0
        };
        const N: usize = 6;
        let mut best = (0.0, 0.0, 0.0);
        for (i, j) in (0..=N).flat_map(|i| (0..=N - i).map(move |j| (i, j))) {
            let (x, y) = (i as f64 / N as f64, j as f64 / N as f64);
            let d = off(x, y);
            if d > best.0 {
                best = (d, x, y);
            }
        }
        // The rest cannot be this much higher than the grid.
        if best.0 < 0.8 * m.deviation.max(most) {
            continue;
        }
        let mut step = 0.5 / N as f64;
        while step > 1e-5 {
            let from = best;
            for (a, b) in
                [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 1.0)]
            {
                let (x, y) = (from.1 + a * step, from.2 + b * step);
                if x < 0.0 || y < 0.0 || x + y > 1.0 {
                    continue;
                }
                let d = off(x, y);
                if d > best.0 {
                    best = (d, x, y);
                }
            }
            if best == from {
                step *= 0.5;
            }
        }
        most = most.max(best.0);
    }
    most
}

const KINDS: [Kind; 5] = [Kind::Sheet, Kind::Tube, Kind::Cap, Kind::Ball, Kind::Ring];

/// A random piece of a random surface, and the chord height for it. Nothing when
/// the surface has folds.
fn random_piece(seed: u64) -> Option<(Kind, NurbsSurface, Body, f64)> {
    let mut rng = Rng::new(seed);
    let kind = KINDS[(seed % 5) as usize];
    let rough = 1.2 * rng.unit();
    let uneven = if rng.unit() < 0.3 { 100.0 } else { 3.0 };
    let s = surface(&mut rng, kind, rough, uneven);
    if !sound(&s) {
        return None;
    }
    let b = leaf(&s, &piece(&mut rng, kind, &s));
    let chord = 0.1 * 0.01f64.powf(rng.unit());
    Some((kind, s, b, chord))
}

/// Checks the mesh of a random piece. Returns the number of triangles.
fn random(seed: u64, samples: usize) -> usize {
    let Some((kind, s, b, chord)) = random_piece(seed) else {
        return 0;
    };
    let m = verified(&b, chord, samples).unwrap_or_else(|e| {
        panic!("seed {seed}: {kind:?} of degrees {:?}, chord {chord}: {e}", s.degrees())
    });
    let (v, w, most) = (m.volume(), volume(&b), 1.01 * m.deviation * m.area());
    assert!((v - w).abs() <= most + 1e-9, "seed {seed}: volume {v}, not {w} give or take {most}");
    m.triangles.len()
}

/// Checks that the mesh is within the chord height everywhere, and that it does
/// not say it is closer to the surface than it is.
fn held(b: &Body, chord: f64, name: &str) {
    let m = verified(b, chord, 200).unwrap_or_else(|e| panic!("{name}, chord {chord}: {e}"));
    let most = farthest(b, &m);
    let says = m.deviation;
    assert!(most <= says * (1.0 + 1e-7) + 1e-10, "{name}, chord {chord}: {most} off, not {says}");
}

#[test]
fn no_triangle_is_further_off_than_the_chord() {
    // These had triangles that were too high while the mesher looked at a few
    // places only. The first two were up to 1.028 chord heights off, and the
    // others came up while a bound took the place of that.
    for seed in [2889, 3334, 94, 158, 464, 519, 534, 629, 729] {
        let (kind, _, b, chord) = random_piece(seed).unwrap();
        held(&b, chord, &format!("seed {seed}, {kind:?}"));
    }
}

/// The same body on a surface whose control points are moved by up to `most`. The
/// edges stay where they are, as in files that other programs write.
fn moved(b: &Body, s: &NurbsSurface, most: f64) -> Body {
    let mut rng = Rng::new(7);
    let off = |rng: &mut Rng| most * (2.0 * rng.unit() - 1.0) / 3f64.sqrt();
    let points = s.control_points().iter().map(|h| {
        let p = vec3(h[0], h[1], h[2]) / h[3];
        p + vec3(off(&mut rng), off(&mut rng), off(&mut rng))
    });
    let weights = s.control_points().iter().map(|h| h[3]).collect();
    let ((p, q), (ku, kv)) = (s.degrees(), s.knots());
    let s =
        NurbsSurface::new(p, q, ku.to_vec(), kv.to_vec(), points.collect(), Some(weights)).unwrap();
    let s = Surface::nurbs(&s).unwrap();
    let mut b = b.clone();
    let faces: Vec<_> = b.faces().map(|(id, _)| id).collect();
    for id in faces {
        let f = b.remove_face(id).unwrap();
        b.add_face(Face::new(
            s.clone(),
            f.sense,
            f.loops.iter().map(|l| l.to_vec()).collect::<Vec<_>>(),
        ));
    }
    b
}

#[test]
fn edges_beside_their_surface() {
    let mut tried = 0;
    // A closed surface would come open.
    for seed in (0..100).step_by(5) {
        let Some((kind, s, b, _)) = random_piece(seed) else { continue };
        tried += 1;
        for (off, chord) in [(1e-5, 0.01), (0.003, 0.03), (0.003, 0.001)] {
            let c = moved(&b, &s, off);
            let (m, k) = (mesh_serial(&c, &opt(chord)), mesh_serial(&b, &opt(chord)));
            let name = format!("seed {seed}, {kind:?}, {off} off, chord {chord}");
            assert_eq!(m.bad_faces, vec![], "{name}");
            assert!(m.is_closed(), "{name}");
            let (says, most) = (m.deviation, farthest(&c, &m));
            assert!(most <= says * (1.0 + 1e-7) + 1e-10, "{name}: {most} off, not {says}");
            assert!(says <= chord * (1.0 + 1e-9) + 4.0 * off, "{name}: {says} off");
            if off <= 0.001 * chord {
                assert!(says <= chord * (1.0 + 1e-9), "{name}: {says} off");
            }
            // More points do not bring the edges closer.
            let (n, most) = (m.triangles.len(), 2 * k.triangles.len() + 50);
            assert!(n <= most, "{name}: {n} triangles, not {most} at most");
        }
    }
    assert!(tried > 10);
}

/// A patch of degree 7 that bends like a bowl at the ends, in the middle and in
/// the quarters of its parameters, and in quite another way in between.
fn wiggly(bowl: f64, wiggle: f64) -> NurbsSurface {
    // The second derivative x (x - 1/4) (x - 1/2) (x - 3/4) (x - 1), by powers.
    let mut bend = vec![1.0];
    for zero in [0.0, 0.25, 0.5, 0.75, 1.0] {
        bend.push(0.0);
        for k in (0..bend.len()).rev() {
            bend[k] = if k > 0 { bend[k - 1] } else { 0.0 } - zero * bend[k];
        }
    }
    let mut h = [0.0; 8];
    for (k, x) in bend.iter().enumerate() {
        h[k + 2] = wiggle * x / ((k + 1) * (k + 2)) as f64;
    }
    h[1] -= h.iter().sum::<f64>();
    for (h, x) in h.iter_mut().zip([bowl, -4.0 * bowl, 4.0 * bowl]) {
        *h += x;
    }
    // From powers to Bezier heights.
    let choose = |n: usize, k: usize| (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64);
    let z = |i: usize| (0..=i).map(|k| choose(i, k) / choose(7, k) * h[k]).sum::<f64>();
    let at = |i: usize| 10.0 * i as f64 / 7.0;
    let points = (0..64).map(|k| vec3(at(k % 8), at(k / 8), z(k % 8) + z(k / 8))).collect();
    let knots = [vec![0.0; 8], vec![1.0; 8]].concat();
    NurbsSurface::new(7, 7, knots.clone(), knots, points, None).unwrap()
}

#[test]
fn a_wiggle_between_the_places_that_are_looked_at() {
    for (bowl, wiggle) in [(0.4, 0.0), (0.4, 1500.0), (0.4, 4000.0), (0.8, 4000.0)] {
        let b = leaf(&wiggly(bowl, wiggle), &[rectangle([0.0, 1.0], [0.0, 1.0])]);
        for chord in [0.05, 0.02, 0.01, 0.003] {
            held(&b, chord, &format!("bowl {bowl}, wiggle {wiggle}"));
        }
    }
}

#[test]
fn parts_look_the_same_as_nurbs() {
    for (name, exact) in parts::parts() {
        let free = to_nurbs(&exact).unwrap();
        for chord in [0.03, 0.004] {
            let m = verified(&free, chord, 1500)
                .unwrap_or_else(|e| panic!("{name}, chord {chord}: {e}"));
            let k = mesh(&exact, &opt(chord));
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
fn a_cone_with_a_notch_takes_no_more_points_than_the_exact_one() {
    let cone = parts::parts().into_iter().find(|x| x.0 == "notched cone").unwrap().1;
    let free = to_nurbs(&cone).unwrap();
    for chord in [0.01, 0.003, 0.001, 0.0001] {
        let [a, b] = [&cone, &free].map(|b| mesh(b, &opt(chord)));
        let [m, n] = [&a, &b].map(|m| m.positions.len());
        assert!(b.bad_faces.is_empty() && n <= m + 2, "{n} points for {m} at {chord}");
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
            let loops: Vec<Vec<Vec2>> =
                loops.iter().map(|l| l.iter().map(|&q| inside(&s, q)).collect()).collect();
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
    let z =
        [[0.0, 2.0, -1.0, 1.0], [1.0, 3.0, 0.0, -2.0], [2.0, -1.0, 2.0, 0.0], [0.0, 1.0, 3.0, 1.0]];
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
            let m = verified(&b, chord, 2000)
                .unwrap_or_else(|e| panic!("speed {k}, chord {chord}: {e}"));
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

/// A gable roof whose ridge stands three times in a row in the net, which is the
/// usual way to draw a corner without a multiple knot. The surface has a slope of
/// zero along the ridge, and turns there by 0.93 radians at once.
fn pinched_roof() -> NurbsSurface {
    let row = [
        (0.0, 0.0),
        (3.0, 1.5),
        (6.0, 3.0),
        (10.0, 5.0),
        (10.0, 5.0),
        (10.0, 5.0),
        (14.0, 3.0),
        (17.0, 1.5),
        (20.0, 0.0),
    ];
    let points = [0.0, 20.0].iter().flat_map(|&y| row.map(|(x, z)| vec3(x, y, z))).collect();
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 6.0, 6.0, 6.0];
    NurbsSurface::new(3, 1, knots, vec![0.0, 0.0, 20.0, 20.0], points, None).unwrap()
}

#[test]
fn a_ridge_from_equal_control_points_ends() {
    // A surface like this may be refused one day, which is as good.
    let Ok(b) = extrude_surface(&pinched_roof(), Vec3::Z * -10.0) else { return };
    let m = mesh(&b, &MeshOptions::default());
    assert!(m.is_closed() && m.triangles.len() < 100, "{} triangles", m.triangles.len());
    assert!((m.volume() - 4000.0).abs() < 1.0, "{}", m.volume());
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
