//! Cases that do something else than a boolean of simple solids: free-form
//! solids, meshes, queries and files.

use crate::cases::{block, holes, plate, plate_volume};
use crate::report::Report;
use heartwood::boolean::{intersect, subtract, subtract_all, union};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::mass::volume;
use heartwood::math::{Point, Vec3, vec::vec3};
use heartwood::mesh::{MeshOptions, mesh};
use heartwood::query::{Side, contains, contains_many, ray, rays_many};
use heartwood::sweep::extrude_surface;
use heartwood::topo::Body;
use heartwood_step::{ReadOptions, WriteOptions};
use serde_json::json;
use std::f64::consts::PI;

/// The generator of `cases.md`.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

pub fn slab(seed: u64, shift: Vec3) -> Body {
    let mut r = Random(seed);
    let knots = vec![0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0];
    let at = [0.0, 8.0 / 3.0, 8.0, 16.0, 24.0, 32.0, 112.0 / 3.0, 40.0];
    let heights: Vec<f64> = (0..64).map(|_| 10.0 + 6.0 * (r.next() - 0.5)).collect();
    // The heights come row by row, and control points run along the columns.
    let points = (0..64).map(|k| vec3(at[k % 8], at[k / 8], heights[k % 8 * 8 + k / 8]) + shift).collect();
    let s = NurbsSurface::new(3, 3, knots.clone(), knots, points, None).expect("surface of a slab");
    extrude_surface(&s, vec3(0.0, 0.0, -20.0)).expect("slab")
}

pub fn drilled(n: usize) -> Body {
    subtract_all(&plate(n), &holes(n)).expect("plate with holes")
}

/// 100000 points around a part, and a direction for each.
fn questions(size: Vec3) -> (Vec<Point>, Vec<(Point, Vec3)>) {
    const N: usize = 100_000;
    let mut r = Random(16);
    let mut at = |s: f64| -0.05 * s + r.next() * 1.1 * s;
    let points: Vec<Point> = (0..N).map(|_| vec3(at(size.x), at(size.y), at(size.z))).collect();
    let mut way = || {
        let (z, a) = (2.0 * r.next() - 1.0, 2.0 * PI * r.next());
        let q = (1.0 - z * z).sqrt();
        vec3(q * a.cos(), q * a.sin(), z)
    };
    let rays = points.iter().map(|p| (*p, way())).collect();
    (points, rays)
}

pub fn run(r: &mut Report) {
    free_form(r);
    meshes(r);
    queries(r);
    files(r);
}

fn free_form(r: &mut Report) {
    let (common, overlap) = (2051.4710275222556, 72.6232471);
    r.body(
        "C13/slab-box",
        Some(32000.0 - common),
        || (slab(1, Vec3::ZERO), block([10.0, 10.0, 5.0], [30.0, 30.0, 40.0])),
        |(a, b)| subtract(&a, &b),
    );
    let two = || (slab(1, Vec3::ZERO), slab(2, vec3(15.0, 12.0, 22.0)));
    r.body("C13/slab-slab", Some(32000.0 - overlap), two, |(a, b)| subtract(&a, &b));
    r.body("C13/slab+slab", Some(64000.0 - overlap), two, |(a, b)| union(&a, &b));
    r.body("C13/slab*slab", Some(overlap), two, |(a, b)| intersect(&a, &b));
}

fn meshes(r: &mut Report) {
    let opt = MeshOptions { chord: 0.01, angle: 0.5 };
    r.other("C15/plate32", || drilled(32), |b| mesh(&b, &opt).unwrap(), |m| {
        json!({"triangles": m.triangles.len(), "volume": m.volume(), "bad_faces": m.bad_faces.len()})
    });
    r.other("C15/slab", || slab(1, Vec3::ZERO), |b| mesh(&b, &opt).unwrap(), |m| {
        json!({"triangles": m.triangles.len(), "volume": m.volume(), "bad_faces": m.bad_faces.len()})
    });
}

fn queries(r: &mut Report) {
    r.other("C16/mass/plate32", || drilled(32), |b| volume(&b), |v| {
        json!({"volume": v, "rel_volume_error": (v / plate_volume(32) - 1.0).abs()})
    });
    for (name, size, make) in [("plate10", vec3(100.0, 100.0, 5.0), || drilled(10))] {
        // Every repeat asks a body that has never been asked before.
        let points = format!("C16/points/{name}");
        let rays = format!("C16/rays/{name}");
        if !r.wants(&points) && !r.wants(&rays) {
            continue;
        }
        let (p, d) = questions(size);
        let inside = |s: &Vec<Side>| json!({"queries": s.len(), "inside": s.iter().filter(|s| **s == Side::In).count()});
        r.other(&points, make, |b| p.iter().map(|p| contains(&b, *p, 1e-7)).collect(), inside);
        r.other(&format!("{points}/batch"), make, |b| contains_many(&b, &p, 1e-7), inside);
        let hits = |n: &usize| json!({"queries": d.len(), "hits": n});
        r.other(&rays, make, |b| d.iter().map(|(o, d)| ray(&b, *o, *d).len()).sum(), hits);
        r.other(&format!("{rays}/batch"), make, |b| rays_many(&b, &d).all().len(), hits);
    }
}

fn files(r: &mut Report) {
    if !r.wants("C17") && !r.wants("C17/export") && !r.wants("C17/import") {
        return;
    }
    let path = std::env::temp_dir().join(format!("heartwood-plate-{}.step", std::process::id()));
    let save = |b: Body| {
        let f = std::fs::File::create(&path).expect("new file");
        heartwood_step::write(&[&b], &WriteOptions::default(), f).expect("written file");
    };
    save(drilled(32));
    let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
    r.other("C17/export", || drilled(32), save, |_| json!({"bytes": bytes}));
    for (case, check) in [("C17/import", false), ("C17/import/checked", true)] {
        let load = |()| {
            let text = std::fs::read(&path).expect("file");
            heartwood_step::read_with(&text, &ReadOptions { check }).expect("STEP file")
        };
        r.other(case, || (), load, |i| {
            let v: f64 = i.bodies.iter().map(volume).sum();
            json!({"volume": v, "faces": i.bodies[0].face_count(), "warnings": i.warnings.len(),
                "rel_volume_error": (v / plate_volume(32) - 1.0).abs()})
        });
    }
    std::fs::remove_file(&path).ok();
}
