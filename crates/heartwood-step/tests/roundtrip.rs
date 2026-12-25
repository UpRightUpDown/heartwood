//! Bodies written to a file and read back.

mod common;

use common::*;
use heartwood::Body;
use heartwood::boolean::{subtract, union};
use heartwood::mass::volume;
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform};
use heartwood::primitives::{block, cylinder};
use heartwood::sweep::{Helix, Profile, coil};
use heartwood::topo::check;
use heartwood_step::{Schema, WriteOptions, read, write};
use std::f64::consts::TAU;

fn save(bodies: &[&Body]) -> Vec<u8> {
    let mut out = Vec::new();
    let opts = WriteOptions { time: Some("2026-01-01T00:00:00".into()), ..Default::default() };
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
        panic!("{name}: {m}\n{}", String::from_utf8_lossy(&file[..file.len().min(6000)]));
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

/// A hole that breaks through a wall by about the tolerance of the kernel. Its circle
/// then has a vertex that lies beside it, where the seam of the hole starts as well.
#[test]
fn a_hole_a_hair_from_a_wall_comes_back() {
    let mut rng = Rng(5);
    let mut count = 0;
    for k in 0..400 {
        let mut d = || vec3(rng.unit() - 0.5, rng.unit() - 0.5, rng.unit() - 0.5);
        let f = Frame::from_zx(d() * 200.0, d(), d());
        let at = |x: f64, y: f64, z: f64| f.at(f.o + f.x * x + f.y * y + f.z * z);
        let hair = [1e-6, 1.0001e-6, 9.9e-7, 2e-6, 1e-7, 3e-7][k % 6];
        let block = block(&f, vec3(20.0, 20.0, 10.0));
        let (one, two) = if k % 4 < 2 { (5.0 - hair, 9.0) } else { (5.0 - hair, 5.0 + hair) };
        let tool = cylinder(&at(one, two, -1.0), 5.0, 12.0);
        let made = if k % 2 == 0 { subtract(&block, &tool) } else { union(&block, &tool) };
        let Ok(b) = made else { continue };
        count += 1;
        let mut out = Vec::new();
        write(&[&b], &WriteOptions::default(), &mut out).unwrap();
        let import = read(&out).unwrap();
        assert!(import.warnings.is_empty(), "{k}: {:?}", import.warnings);
        let (got, want) = (volume(&import.bodies[0]), volume(&b));
        assert!((got - want).abs() < 1e-7 * want, "{k}: {got} instead of {want}");
    }
    assert!(count > 300, "{count}");
}

/// The first line that tells the inside of this body from its outside runs through the
/// place where two holes touch, and meets both there within 1e-6 mm.
#[test]
fn a_line_through_two_holes_that_touch_proves_nothing() {
    let f = Frame::from_zx(
        vec3(53.74242802734685, 60.84128328186134, -74.47654321034295),
        vec3(-0.9077947717012199, 0.3974046292159455, -0.13408285926868843),
        vec3(-0.1643866307553866, -0.6312437931574443, -0.757963263772786),
    );
    let at = |x: f64| f.at(f.o + f.x * x + f.y * 9.0 - f.z);
    let block = block(&f, vec3(20.0, 20.0, 10.0));
    let one = subtract(&block, &cylinder(&at(6.0), 5.0, 12.0)).unwrap();
    let two = subtract(&one, &cylinder(&at(16.0 - 1e-6), 5.0, 12.0)).unwrap();
    there_and_back("touching holes", &two);
}

#[test]
fn several_bodies_keep_their_order_and_the_name_is_kept() {
    let list = all();
    let bodies: Vec<&Body> = list.iter().take(8).map(|b| &b.1).collect();
    for schema in [Schema::Ap214, Schema::Ap242] {
        let opts = WriteOptions { name: "Größe 5''".into(), schema, ..Default::default() };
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

/// The two caps of a coil that almost comes round are close together. Where the gap is a
/// thousandth of the radius or less, the reader takes the sliver between the caps for the
/// solid. It only warns that a face and a shell were turned over. A ring with a wall that
/// is a torus comes back right.
#[test]
#[ignore = "the STEP reader takes the sliver in the gap of a coil for the solid"]
fn a_coil_that_almost_comes_round_comes_back() {
    for (radius, gap) in [(10.0, 1e-2), (100.0, 1.0), (10.0, 1e-3), (100.0, 1e-3), (100.0, 0.1)] {
        let h = Helix::new(Frame::WORLD, radius, 0.0, 1.0 - gap / (TAU * radius));
        let p = Profile::on(h.start_frame()).circle((0.0, 0.0), 0.1 * radius).build().unwrap();
        let ring = coil(&p, &h).unwrap();
        there_and_back(&format!("radius {radius}, gap {gap}"), &ring);
    }
}
