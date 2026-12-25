//! Times writing and reading: a plate with 32 by 32 holes, quilts of free-form
//! patches, or solids with every kind of free-form face. With a path, the file
//! is kept.
//!
//! `cargo run --release -p heartwood-step --example bench_step
//! [plate|quilt|mixed] [size] [file.step]`

#[path = "../tests/common/mod.rs"]
mod common;

use heartwood::Body;
use heartwood_step::part21::File;
use heartwood_step::{ReadOptions, read, read_with, write};
use std::hint::black_box;
use std::time::Instant;

/// Best and median time in milliseconds, without freeing the result.
fn time<T>(name: &str, mut f: impl FnMut() -> T) {
    let start = Instant::now();
    let mut all = Vec::new();
    while all.len() < 10 || start.elapsed().as_secs_f64() < 4.0 {
        let clock = Instant::now();
        let got = black_box(f());
        all.push(clock.elapsed().as_secs_f64() * 1e3);
        drop(got);
    }
    all.sort_by(f64::total_cmp);
    println!(
        "{name:40} best {:7.3} ms   median {:7.3} ms",
        all[0],
        all[all.len() / 2]
    );
}

/// The bodies that are written to one file, and a name for them.
fn bodies(kind: &str, n: Option<usize>) -> (String, Vec<Body>) {
    match kind {
        "quilt" => {
            let n = n.unwrap_or(12);
            let name = format!("quilts of {n} x {n} free-form patches");
            (name, vec![common::free::quilt(n)])
        }
        "mixed" => {
            let n = n.unwrap_or(8);
            let name = format!("free-form parts in {n} places each");
            (name, common::free::mixed(n))
        }
        _ => {
            let n = n.unwrap_or(32);
            let name = format!("plate with {n} x {n} holes");
            (name, vec![common::plate(n)])
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let kind = args.first().map_or("plate", |x| x);
    let (name, bodies) = bodies(kind, args.iter().find_map(|n| n.parse().ok()));
    let refs: Vec<&Body> = bodies.iter().collect();
    let mut file = Vec::new();
    write(&refs, &Default::default(), &mut file).unwrap();
    // For a comparison with other systems on the same file.
    if let Some(path) = args.iter().find(|x| x.ends_with(".step")) {
        std::fs::write(path, &file).unwrap();
    }
    let instances = File::parse(&file).unwrap().entities().len();
    let count = |f: fn(&Body) -> usize| bodies.iter().map(f).sum::<usize>();
    println!(
        "{name}: {} solids, {} faces, {} of them free-form, {} edges",
        bodies.len(),
        count(|b| b.face_count()),
        count(|b| b.faces().filter(|f| f.1.surface.free().is_some()).count()),
        count(|b| b.edge_count())
    );
    println!(
        "file: {:.2} MB, {instances} instances",
        file.len() as f64 / 1e6
    );
    let mut out = Vec::with_capacity(file.len());
    time("write", || {
        out.clear();
        write(&refs, &Default::default(), &mut out).unwrap()
    });
    time("index the text", || File::parse(&file).unwrap());
    time("read without the final check", || {
        read_with(&file, &ReadOptions { check: false }).unwrap()
    });
    time("read", || read(&file).unwrap());
    let import = read(&file).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    assert_eq!(import.bodies.len(), bodies.len());
    for (a, b) in bodies.iter().zip(&import.bodies) {
        assert_eq!(a.face_count(), b.face_count());
        if kind == "plate" {
            common::same(a, b, 1e-7).unwrap();
        }
    }
    // The checker keeps the face layouts it makes in the body, and a moved body
    // starts without any.
    let still = heartwood::math::Transform::IDENTITY;
    let mut checked = Vec::new();
    for _ in 0..12 {
        let moved = import.bodies.iter().map(|b| b.transformed(&still));
        let moved: Vec<Body> = moved.collect();
        let clock = Instant::now();
        moved
            .iter()
            .for_each(|b| heartwood::topo::check(b, 1e-6).unwrap());
        checked.push(clock.elapsed().as_secs_f64() * 1e3);
    }
    println!(
        "{:40} best {:7.3} ms",
        "the kernel's check alone",
        checked.iter().fold(f64::MAX, |a, b| a.min(*b))
    );
}
