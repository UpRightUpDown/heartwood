//! Solids with free-form faces, written and read back.

mod common;

use common::free::*;
use heartwood::Body;
use heartwood::audit::audit_body;
use heartwood::geom::Surface;
use heartwood::mass::mass;
use heartwood::math::Vec3;
use heartwood_step::{WriteOptions, read, write};

fn save(name: &str, b: &Body) -> Vec<u8> {
    let mut out = Vec::new();
    let opts = WriteOptions {
        time: Some("2026-01-01T00:00:00".into()),
        ..Default::default()
    };
    let messages = write(&[b], &opts, &mut out).unwrap();
    assert!(messages.is_empty(), "{name}: {messages:?}");
    out
}

fn free_faces(b: &Body) -> usize {
    let free = |s: &Surface| s.free().is_some();
    b.faces().filter(|f| free(&f.1.surface)).count()
}

/// Every free-form surface has come back with the same control points.
fn same_nets(a: &Body, b: &Body) {
    let nets = |b: &Body| -> Vec<Vec<[f64; 4]>> {
        let free = |s: &Surface| Some(s.free()?.surface().control_points().to_vec());
        b.faces().filter_map(|f| free(&f.1.surface)).collect()
    };
    let near = |a: &[[f64; 4]], b: &[[f64; 4]]| {
        let all = || a.iter().flatten().zip(b.iter().flatten());
        a.len() == b.len() && all().all(|(x, y)| (x - y).abs() < 1e-12 * (1.0 + x.abs()))
    };
    let new = nets(b);
    for net in nets(a) {
        assert!(new.iter().any(|n| near(n, &net)));
    }
}

/// Writes and reads a body and compares the faces and edges that come back.
fn back(name: &str, a: &Body) -> Body {
    let file = save(name, a);
    let import = read(&file).unwrap();
    assert!(import.warnings.is_empty(), "{name}: {:?}", import.warnings);
    assert_eq!(import.bodies.len(), 1, "{name}");
    let b = import.bodies.into_iter().next().unwrap();
    let count = |b: &Body| (b.face_count(), b.edge_count(), b.vertex_count());
    assert_eq!(count(a), count(&b), "{name}");
    b
}

/// The same, and compares the solids too.
fn there_and_back(name: &str, a: &Body) -> Body {
    let b = back(name, a);
    let (m, n) = (mass(a), mass(&b));
    let off = |x: f64, y: f64| (x - y).abs() / x.abs();
    assert!(
        off(m.volume, n.volume) < 1e-9,
        "{name}: {} {}",
        m.volume,
        n.volume
    );
    assert!(off(m.area, n.area) < 1e-9, "{name}: {} {}", m.area, n.area);
    assert!(m.centroid.dist(n.centroid) < 1e-7, "{name}");
    audit_body(&b).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    b
}

#[test]
fn nurbs_bodies_come_back_with_the_same_volume_and_area() {
    for (name, b) in nurbs_parts() {
        // `mass` still adds up rounding along an edge that runs down a column
        // into a pole, and may take minutes for a wrong answer.
        if name == "notched sphere" {
            back(name, &b);
        } else {
            there_and_back(name, &b);
        }
    }
}

#[test]
fn free_faces_stay_free() {
    for seed in 0..4 {
        let a = slab(seed, Vec3::new(0.0, 0.0, 5.0));
        let b = there_and_back("slab", &a);
        assert_eq!(free_faces(&b), 2);
        same_nets(&a, &b);
    }
}

#[test]
fn a_quilt_of_patches_comes_back() {
    let a = quilt(3);
    assert!((mass(&a).volume / 13500.0 - 1.0).abs() < 1e-12);
    let b = there_and_back("quilt", &a);
    assert_eq!(free_faces(&b), 18);
    same_nets(&a, &b);
}
