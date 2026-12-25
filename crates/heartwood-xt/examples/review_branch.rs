//! Intersection curves whose two branches almost meet, read from charts with points as
//! far apart as real files have them.
#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/review_writer/mod.rs"]
mod review_writer;
use heartwood::audit::{Rng, audit_body};
use heartwood::boolean::{intersect, subtract};
use heartwood::mass::mass;
use heartwood::math::Frame;
use heartwood::math::vec::vec3;
use heartwood::primitives as p;
use review_writer::*;
use std::collections::BTreeMap;

/// The ring of radii 10 and 3 cut by a plane at 7 + off, with charts of several steps.
fn ring() {
    for k in -40..=40 {
        let off = 1e-5 * k as f64;
        let f = Frame::WORLD;
        let ring = p::torus(&f, 10.0, 3.0);
        let b = p::block(&Frame { o: vec3(7.0 + off, -30.0, -30.0), ..f }, vec3(60.0, 60.0, 60.0));
        let Ok(b) = intersect(&ring, &b) else { continue };
        if audit_body(&b).is_err() {
            println!("{off:.0e} the solid itself is wrong");
            continue;
        }
        for step in [0.15, 0.2, 0.25, 0.3, 0.35, 0.4] {
            let d = export(&b, &Style { chart: step, ..PLAIN }, &mut Rng::new(1));
            let x = heartwood_xt::read(&d.text()).unwrap();
            let Some(s) = x.assembly.solids.first() else { continue };
            let v = (mass(&s.body).volume, mass(&b).volume);
            if (v.0 / v.1 - 1.0).abs() > 1e-6 {
                let e = d.nodes.iter().filter(|n| n.kind == 40).map(|n| n.count.unwrap());
                println!(
                    "{off:.1e} step {step}: {} instead of {}, audit {:?}, {:?}, points {:?}, edges {}",
                    v.0,
                    v.1,
                    audit_body(&s.body).is_ok(),
                    x.warnings,
                    e.collect::<Vec<_>>(),
                    b.edge_count()
                );
            }
        }
    }
}

fn main() {
    if std::env::args().nth(1).is_some() {
        return ring();
    }
    let mut r = Rng::new(3);
    let mut sum: BTreeMap<(String, i32), BTreeMap<String, usize>> = BTreeMap::new();
    for e in 0..9 {
        for k in 0..12 {
            let off = 10f64.powf(-0.5 - 0.5 * e as f64) * (1.0 + 0.3 * r.unit());
            let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
            let size = [0.1, 1.0, 100.0][k % 3];
            let f = anywhere(&mut r, 10.0);
            let g = |x: f64, y: f64, z: f64, d: heartwood::math::Vec3| {
                Frame::from_z(f.to_world(vec3(x, y, z) * size), f.dir_to_world(d))
            };
            let (x, z) = (vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0));
            let can = |r: f64| p::cylinder(&g(0.0, 0.0, -20.0, z), r * size, 40.0 * size);
            let cross = |r: f64| p::cylinder(&g(-20.0, 0.0, 0.0, x), r * size, 40.0 * size);
            let ring = p::torus(&g(0.0, 0.0, 0.0, z), 10.0 * size, 3.0 * size);
            let ball = p::sphere(&g(0.0, 0.0, 0.0, z), 10.0 * size);
            let cut = |d: f64| {
                p::block(&Frame { o: g(d, -30.0, -30.0, z).o, ..f }, vec3(60.0, 60.0, 60.0) * size)
            };
            let cases = [
                ("two cans, holes", subtract(&can(10.0), &cross(10.0 - 3.0 * off))),
                ("two cans, common", intersect(&can(10.0), &cross(10.0 - 3.0 * off))),
                ("ring and plane", intersect(&ring, &cut(7.0 + 3.0 * sign * off))),
                (
                    "ball and can",
                    subtract(
                        &ball,
                        &p::cylinder(&g(5.0 + sign * off, 0.0, -20.0, z), 5.0 * size, 40.0 * size),
                    ),
                ),
            ];
            for (name, b) in cases {
                let Ok(b) = b else { continue };
                if audit_body(&b).is_err() {
                    continue;
                }
                let style = Style { chart: 0.15 + 0.25 * r.unit(), ..MIXED };
                let d = export(&b, &style, &mut r);
                let x = heartwood_xt::read(&d.binary()).unwrap();
                let what = match x.assembly.solids.first() {
                    None => format!(
                        "refused: {}",
                        &x.warnings[0].message[..60.min(x.warnings[0].message.len())]
                    ),
                    Some(s) => {
                        let v = (mass(&s.body).volume / mass(&b).volume - 1.0).abs();
                        let well = if x.warnings.is_empty() { "" } else { " (said)" };
                        if v < 1e-8 {
                            format!("right{well}")
                        } else {
                            format!("off by 1e{:.0}{well}", v.log10())
                        }
                    }
                };
                *sum.entry((name.into(), -e)).or_default().entry(what).or_default() += 1;
            }
        }
    }
    for ((n, e), m) in sum {
        println!("{n:18} 10^{:+.1}: {m:?}", -0.5 + 0.5 * e as f64);
    }
}
