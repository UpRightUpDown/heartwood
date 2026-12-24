//! Times writing and reading a plate with 32 by 32 holes.
//!
//! `cargo run --release -p heartwood-step --example bench_step`

#[path = "../tests/common/mod.rs"]
mod common;

use heartwood_step::part21::File;
use heartwood_step::{ReadOptions, read, read_with, write};
use std::hint::black_box;
use std::time::Instant;

/// Best and median time in milliseconds.
fn time<T>(name: &str, mut f: impl FnMut() -> T) {
    let mut all: Vec<f64> = (0..60)
        .map(|_| {
            let clock = Instant::now();
            black_box(f());
            clock.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    all.sort_by(f64::total_cmp);
    println!("{name:40} best {:7.3} ms   median {:7.3} ms", all[0], all[all.len() / 2]);
}

fn main() {
    let n = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(32);
    let body = common::plate(n);
    let mut file = Vec::new();
    write(&[&body], &Default::default(), &mut file).unwrap();
    let instances = File::parse(&file).unwrap().entities().len();
    println!("plate with {n} x {n} holes: {} faces, {} edges", body.face_count(), body.edge_count());
    println!("file: {:.2} MB, {instances} instances", file.len() as f64 / 1e6);
    let mut out = Vec::with_capacity(file.len());
    time("write", || {
        out.clear();
        write(&[&body], &Default::default(), &mut out).unwrap()
    });
    time("index the text", || File::parse(&file).unwrap());
    time("read without the final check", || {
        read_with(&file, &ReadOptions { check: false }).unwrap()
    });
    time("read", || read(&file).unwrap());
    let import = read(&file).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    common::same(&body, &import.bodies[0], 1e-7).unwrap();
    // The checker keeps the face layouts it makes, so each run gets a new body.
    let mut fresh = (0..60).map(|_| read_with(&file, &ReadOptions { check: false }).unwrap()).collect::<Vec<_>>();
    time("the kernel's check alone", || {
        let i = fresh.pop().unwrap();
        heartwood::topo::check(&i.bodies[0], 1e-6).unwrap();
        i
    });
}
