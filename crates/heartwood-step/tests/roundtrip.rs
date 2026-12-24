//! Bodies written to a file and read back.

mod common;

use common::*;
use heartwood::Body;
use heartwood::math::Transform;
use heartwood::topo::check;
use heartwood_step::{Schema, WriteOptions, read, write};

fn save(bodies: &[&Body]) -> Vec<u8> {
    let mut out = Vec::new();
    let opts = WriteOptions {
        time: Some("2026-01-01T00:00:00".into()),
        ..Default::default()
    };
    let messages = write(bodies, &opts, &mut out).unwrap();
    assert!(messages.is_empty(), "{messages:?}");
    out
}

fn there_and_back(name: &str, b: &Body) {
    let file = save(&[b]);
    let import = read(&file).unwrap();
    assert!(import.warnings.is_empty(), "{name}: {:?}", import.warnings);
    let mut all = Body::new();
    for b in &import.bodies {
        all.append(b);
    }
    if let Err(m) = same(b, &all, 1e-7) {
        panic!(
            "{name}: {m}\n{}",
            String::from_utf8_lossy(&file[..file.len().min(6000)])
        );
    }
}

#[test]
fn the_test_bodies_are_valid() {
    for (name, b, _) in all() {
        check(&b, 1e-9).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn every_body_comes_back_as_it_was() {
    for (name, b, _) in all() {
        there_and_back(name, &b);
    }
}

#[test]
fn every_body_comes_back_from_any_pose() {
    let mut rng = Rng(7);
    for (name, b, _) in all() {
        if b.face_count() > 20 {
            continue;
        }
        for i in 0..12 {
            there_and_back(&format!("{name}, pose {i}"), &b.transformed(&rng.pose()));
        }
    }
}

#[test]
fn several_bodies_keep_their_order_and_the_name_is_kept() {
    let list = all();
    let bodies: Vec<&Body> = list.iter().take(8).map(|b| &b.1).collect();
    for schema in [Schema::Ap214, Schema::Ap242] {
        let opts = WriteOptions {
            name: "Größe 5''".into(),
            schema,
            ..Default::default()
        };
        let mut file = Vec::new();
        write(&bodies, &opts, &mut file).unwrap();
        let import = read(&file).unwrap();
        assert_eq!(import.bodies.len(), 8);
        for (a, b) in bodies.iter().zip(&import.bodies) {
            same(a, b, 1e-7).unwrap();
        }
        assert!(import.names.iter().all(|n| n == "Größe 5''"));
    }
}

#[test]
fn the_same_body_gives_the_same_bytes() {
    let b = &all()[12].1;
    assert_eq!(save(&[b]), save(&[b]));
}

#[test]
fn a_body_with_a_broken_coordinate_is_refused() {
    let t = Transform::translate(heartwood::math::Vec3::new(f64::NAN, 0.0, 0.0));
    let b = all()[0].1.transformed(&t);
    assert!(write(&[&b], &WriteOptions::default(), Vec::new()).is_err());
}

#[test]
fn a_file_without_solids_says_so() {
    let import = read(&save(&[])).unwrap();
    assert!(import.bodies.is_empty());
    let [w] = &import.warnings[..] else { panic!("{:?}", import.warnings) };
    assert_eq!(w.to_string(), "the file holds no solids");
}
