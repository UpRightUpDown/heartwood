//! How time and memory grow with the size of a file, for ordinary parts and for files
//! that are made to waste work.
//!
//! `cargo run --release -p heartwood-xt --example review_growth [family]`

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/review_writer/mod.rs"]
mod review_writer;

use common::Val::*;
use common::*;
use heartwood::audit::Rng;
use heartwood::boolean::subtract_all;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::math::Frame;
use heartwood::math::vec::vec3;
use heartwood::primitives as p;
use review_writer::*;
use std::f64::consts::{PI, TAU};
use std::time::Instant;

fn peak() -> f64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let l = s.lines().find(|l| l.starts_with("VmHWM")).unwrap_or("");
    l.split_whitespace().nth(1).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0
}

fn show(name: &str, n: usize, data: &[u8]) -> f64 {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let clock = Instant::now();
    let x = heartwood_xt::read(data);
    let t = clock.elapsed().as_secs_f64();
    let what = match &x {
        Ok(x) => format!("{} solids, {} warnings", x.assembly.solids.len(), x.warnings.len()),
        Err(e) => e.to_string().chars().take(70).collect(),
    };
    println!(
        "{name:10} {n:7} {:9} kB {:9.1} ms {:6.0} MB  {what}",
        data.len() / 1024,
        t * 1e3,
        peak()
    );
    t
}

/// A plate with holes, drilled askew so that every rim is an intersection curve.
fn plate(n: usize, askew: bool) -> Doc {
    let k = (n as f64).sqrt().ceil();
    let b = p::block_between(vec3(0.0, 0.0, 0.0), vec3(5.0 * k, 5.0 * k, 3.0));
    let d = if askew { vec3(0.2, 0.1, 1.0) } else { vec3(0.0, 0.0, 1.0) };
    let tools: Vec<_> = (0..n)
        .map(|i| {
            let o = vec3(2.3 + 5.0 * (i as f64 % k), 2.3 + 5.0 * (i as f64 / k).floor(), -5.0);
            p::cylinder(&Frame::from_z(o - d * 1.0 + vec3(0.0, 0.0, 1.0), d), 1.0, 15.0)
        })
        .collect();
    export(&subtract_all(&b, &tools).unwrap(), &PLAIN, &mut Rng::new(1))
}

fn main() {
    let only = std::env::args().nth(1);
    let on = |s: &str| only.as_ref().is_none_or(|o| o == s);
    let sizes = |a: usize, b: usize| {
        std::iter::successors(Some(a), move |n| (*n * 2 <= b).then_some(n * 2))
    };
    if on("plate") {
        for n in sizes(64, 4096) {
            show("plate", n, &plate(n, false).binary());
        }
    }
    if on("askew") {
        for n in sizes(64, 2048) {
            show("askew", n, &plate(n, true).binary());
        }
    }
    // Hollows in one lump, or lumps in one body.
    for (name, inside) in [("hollows", true), ("lumps", false)] {
        if !on(name) {
            continue;
        }
        for n in sizes(32, 1024) {
            let mut m = Model::new(Pose::HOME);
            m.block([-1.0; 3], [2.0 * n as f64, 5.0, 5.0], false);
            for i in 0..n {
                m.shells.push((if inside { 0 } else { i + 1 }, Vec::new()));
                let (x, y) = (2.0 * i as f64, if inside { 1.0 } else { 9.0 });
                m.block([x, y, y], [x + 1.0, y + 1.0, y + 1.0], inside);
            }
            let d = m.finish();
            show(name, n, &d.binary());
            if show("  old", n, &old(&d)) > 10.0 {
                break;
            }
        }
    }
    if on("chain") {
        // One attribute list that every face asks for a colour, without having one.
        for n in sizes(500, 16_000) {
            let mut m = Model::new(Pose::HOME);
            m.block([0.0; 3], [1.0; 3], false);
            m.finish();
            let mut d = plate(n / 8, false);
            let def = d.nodes.iter().map(|x| x.index).max().unwrap();
            let base = def + 1;
            for i in 0..1000u32 {
                let next = if i < 999 { base + i + 1 } else { 0 };
                let v = vec![D(0), P(0), P(0), P(next), P(0), P(0), P(0), P(0)];
                d.nodes.push(common::Node { kind: 81, index: base + i, count: Some(1), values: v });
            }
            d.nodes.iter_mut().filter(|x| x.kind == 14).for_each(|x| x.values[1] = P(base));
            show("chain", n, &d.binary());
        }
    }
    if on("offsets") {
        // Bodies that share one surface that nothing can follow.
        for n in sizes(1, 8) {
            let mut m = Model::new(Pose::HOME);
            let f = Frame::WORLD;
            let ball = NurbsSurface::sphere_patch(&f, 2.0, (0.0, TAU), (-PI / 2.0, PI / 2.0));
            let ball = b_surface(&mut m, &ball.unwrap());
            let s = m.shape(60, vec![C(b'V'), L(true), P(ball), F(-1.8e-4), F(1.0)]);
            let s = m.shape(60, vec![C(b'V'), L(true), P(s), F(4.2e-4), F(1.0)]);
            for _ in 0..n {
                m.shells = vec![(0, Vec::new())];
                m.face(s, true, vec![]);
                m.body();
            }
            show("offsets", n, &m.doc.binary());
        }
    }
    if on("chart") {
        // A ring with very many points, in a solid whose loops contradict a normal.
        for n in sizes(1000, 16_000) {
            let mut m = Model::new(Pose::HOME);
            let side = m.cylinder([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 10.0);
            let up = [0.0, 0.0, 1.0];
            let x = [1.0, 0.0, 0.0];
            let (low, top) = (m.plane([0.0; 3], up, x), m.plane([0.0, 0.0, 20.0], up, x));
            let ring = |m: &mut Model, z: f64, p: u32| {
                let at = |i: usize| {
                    let (s, c) = (TAU * (i % n) as f64 / n as f64).sin_cos();
                    [10.0 * c, 10.0 * s, z]
                };
                let points: Vec<V3> = (0..=n).map(at).collect();
                let c = m.ring_between(p, side, &points);
                m.ring(c)
            };
            let (a, b) = (ring(&mut m, 0.0, low), ring(&mut m, 20.0, top));
            m.face(side, true, vec![vec![(a, false)], vec![(b, true)]]);
            m.face(low, false, vec![vec![(a, true)]]);
            m.face(top, false, vec![vec![(b, false)]]);
            show("chart", n, &m.finish().binary());
        }
    }
    if on("nested") {
        // Assemblies in each other, each with two places for the one below it.
        for n in [10, 20, 40, 63, 80] {
            let mut m = Model::new(Pose::HOME);
            m.block([0.0; 3], [1.0; 3], false);
            let mut inner = m.body();
            let mut d = m.doc;
            for _ in 0..n {
                let (top, one, two) = (d.later(), d.later(), d.later());
                for (i, next) in [(one, two), (two, 0)] {
                    let v =
                        vec![D(0), P(0), U(1), P(inner), P(0), P(top), P(next), P(0), P(0), P(0)];
                    d.fill(i, 11, v);
                }
                let mut v = vec![D(1)];
                v.extend((0..7).map(|_| P(0)));
                v.extend([F(1e3), F(1e-8), P(0), P(0), P(0), U(1), P(0), U(1), P(one)]);
                d.fill(top, 10, v);
                inner = top;
            }
            let data = d.binary();
            show("nested", n, &data);
            let x = heartwood_xt::read(&data).unwrap();
            let clock = Instant::now();
            let len = x.assembly.placed().len();
            println!("           placed {len} of {} in {:?}", x.assembly.count(), clock.elapsed());
        }
    }
}
