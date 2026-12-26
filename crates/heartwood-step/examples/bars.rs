// TEMPORARY: writes notched balls, rings and rods for OpenCASCADE to judge.
#[path = "../tests/common/mod.rs"]
#[allow(dead_code)]
mod common;
use heartwood::Body;
use heartwood::boolean::{Op, boolean, subtract_all};
use heartwood::convert::to_nurbs;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood_step::{WriteOptions, write};
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let kind = std::env::args().nth(2).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let mut list: Vec<(String, Body)> = Vec::new();
    let w = Frame::WORLD;
    let mut rng = common::Rng(11);
    match &kind[..] {
        "balls" | "freeballs" => {
            for r in [1.0, 2.0, 3.0, 5.0, 7.5, 10.0, 15.0, 20.0, 50.0, 90.0] {
                for k in 1..40 {
                    let x = r - 10.0 + k as f64 * 0.5;
                    if x <= 0.0 { continue }
                    for z in [0.0] {
                        let rod = cylinder(&w.at(vec3(x, z, -30.0)), r, 60.0);
                        if let Ok(b) = boolean(&sphere(&w, 10.0), &rod, Op::Subtract) { let b = if kind == "freeballs" { match to_nurbs(&b) { Ok(b) => b, Err(_) => continue } } else { b }; list.push((format!("ball_{r}_{x}_{z}"), b)); }
                    }
                }
            }
        }
        "rings" | "free" => {
            for n in 0..200 {
                let count = 6 + n % 24;
                let tools: Vec<Body> = (0..count).map(|_| {
                    let (u, v) = (6.283 * rng.unit(), 6.283 * rng.unit());
                    let out = vec3(u.cos(), u.sin(), 0.0);
                    let d = out * v.cos() + Vec3::Z * v.sin();
                    let p = out * 10.0 + d * 3.0;
                    cylinder(&Frame::from_z(p - d * 1.0, d), 0.6 + 1.9 * rng.unit(), 4.0)
                }).collect();
                if std::env::var("ONLY").is_ok_and(|x| x != n.to_string()) { continue }
                if let Ok(b) = subtract_all(&torus(&w, 10.0, 3.0), &tools) {
                    if kind == "free" { if let Ok(b) = to_nurbs(&b) { list.push((format!("free_{n}"), b)); } }
                    else { list.push((format!("ring_{n}"), b)); }
                }
            }
        }
        _ => panic!(),
    }
    let (mut n, mut failed) = (0, 0);
    for (name, b) in &list {
        let mut out = Vec::new();
        let m = write(&[b], &WriteOptions::default(), &mut out).unwrap();
        if !m.is_empty() { failed += 1; println!("{name} {m:?}") }
        std::fs::write(format!("{dir}/{name}.stp"), &out).unwrap();
        n += 1;
    }
    println!("{n} files, {failed} without a seam");
}
