//! Puts random solids of the kernel into Parasolid files with every mixture of senses,
//! reads them back and compares size, place and faces, and audits what comes out.
//!
//! `cargo run --release -p heartwood-xt --example review_round [count] [seed]`

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/review_writer/mod.rs"]
mod review_writer;

use heartwood::audit::{Rng, audit_body};
use heartwood::boolean::{Op, boolean};
use heartwood::mass::mass;
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform};
use heartwood::{Body, primitives as p};
use review_writer::*;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

fn shape(r: &mut Rng) -> Body {
    let f = if r.unit() < 0.4 {
        Frame::WORLD.at(vec3(r.unit(), r.unit(), r.unit()) * 4.0)
    } else {
        anywhere(r, 6.0)
    };
    let u = |r: &mut Rng, a: f64, b: f64| a + (b - a) * r.unit();
    match (r.unit() * 6.0) as usize {
        0 => p::block(&f, vec3(u(r, 1.0, 9.0), u(r, 1.0, 9.0), u(r, 1.0, 9.0))),
        1 | 2 => p::cylinder(&f, u(r, 0.5, 4.0), u(r, 1.0, 12.0)),
        3 => p::cone(
            &f,
            u(r, 0.5, 4.0),
            if r.unit() < 0.3 { 0.0 } else { u(r, 0.2, 5.0) },
            u(r, 1.0, 9.0),
        ),
        4 => p::sphere(&f, u(r, 0.5, 5.0)),
        _ => {
            let major = u(r, 1.5, 5.0);
            p::torus(&f, major, major * u(r, 0.1, 0.95))
        }
    }
}

fn main() {
    let args: Vec<u64> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    let (count, seed) = (args.first().copied().unwrap_or(2000), args.get(1).copied().unwrap_or(1));
    if let Ok(i) = std::env::var("ONE") {
        return println!("{}", one(i.parse().unwrap()));
    }
    let next = AtomicU64::new(0);
    let total: Mutex<BTreeMap<String, Vec<u64>>> = Mutex::default();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count {
                        return;
                    }
                    let what = one(seed * 1_000_000 + i);
                    total.lock().unwrap().entry(what).or_default().push(seed * 1_000_000 + i);
                }
            });
        }
    });
    for (k, v) in total.into_inner().unwrap() {
        println!("{:6}  {k}  {:?}", v.len(), &v[..v.len().min(6)]);
    }
}

fn general(m: &str) -> String {
    let mut out = String::new();
    for c in m.chars() {
        if !(c.is_ascii_digit() && out.ends_with('#')) {
            out.push(if c.is_ascii_digit() { '#' } else { c });
        }
    }
    out
}

fn one(seed: u64) -> String {
    let mut r = Rng::new(seed);
    let mut b = shape(&mut r);
    for _ in 0..(r.unit() * 4.0) as usize {
        let op = [Op::Subtract, Op::Subtract, Op::Union, Op::Intersect][(r.unit() * 4.0) as usize];
        if let Ok(x) = boolean(&b, &shape(&mut r), op)
            && !x.is_empty()
        {
            b = x;
        }
    }
    if std::env::var("ONE").is_ok() {
        println!("made");
    }
    // Sizes over some decades, and places near and far.
    let size = 10f64.powf(-1.0 + 4.0 * r.unit());
    let far = [0.0, 10.0, 1e5][(r.unit() * 3.0) as usize];
    let to = anywhere(&mut r, far);
    let t = Transform::to_frame(&to).after(&Transform::scale(vec3(0.0, 0.0, 0.0), size));
    let b = b.transformed(&t);
    if audit_body(&b).is_err() {
        return "the solid itself fails the audit".into();
    }
    let style = match std::env::var("STYLE").as_deref() {
        Ok("odd") => ODD,
        Ok("tolerant") => TOLERANT,
        _ => MIXED,
    };
    let doc = export(&b, &style, &mut r);
    let data = if r.unit() < 0.5 { doc.text() } else { doc.binary() };
    if std::env::var("KEEP").is_ok() {
        std::fs::write(format!("target/round-{seed}.x_t"), doc.text()).unwrap();
    }
    let x = match heartwood_xt::read(&data) {
        Ok(x) => x,
        Err(e) => return format!("REFUSED {}", general(&e.to_string())),
    };
    if std::env::var("ONE").is_ok() {
        for (_, f) in b.faces() {
            println!("{:?} {}", f.surface, f.loops.len());
        }
        for (_, e) in b.edges() {
            let g = &e.geom;
            let c = match &g.curve {
                heartwood::geom::Curve::Section(s) => format!("section {:?} {:?}", s.a, s.b),
                c => format!("{c:?}"),
            };
            println!("{c} {}..{} {:?} long {}", g.t0, g.t1, e.v, g.length_hint());
        }
        x.warnings.iter().for_each(|w| println!("{w}"));
        println!("{:?}", mass(&b));
        x.assembly
            .solids
            .iter()
            .for_each(|s| println!("{:?} {:?}", mass(&s.body), audit_body(&s.body)));
    }
    let warn: Vec<String> = x.warnings.iter().map(|w| general(&w.message)).collect();
    if x.assembly.solids.len() != 1 {
        return format!("REFUSED {warn:?}");
    }
    let s = &x.assembly.solids[0];
    let (m, n) = (mass(&b), mass(&s.body));
    let len = m.area.sqrt();
    let off = (n.volume / m.volume - 1.0)
        .abs()
        .max((n.area / m.area - 1.0).abs())
        .max(n.centroid.dist(m.centroid) / len);
    // Far away, a small solid has few digits left.
    let limit = 1e-7f64.max(1e-9 * far / len * 10.0);
    let head = if warn.is_empty() { "fine".to_string() } else { format!("said {warn:?}") };
    if off > limit {
        return format!("WRONG by {:.0e}, {head}", off);
    }
    if s.body.face_count() != b.face_count() {
        return format!("FACES {head}");
    }
    if let Err(e) = audit_body(&s.body) {
        return format!(
            "AUDIT {}, {head}",
            general(&format!("{e:?}")).chars().take(20).collect::<String>()
        );
    }
    head
}
