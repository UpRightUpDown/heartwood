//! Random bodies, random edges and random sizes. Every result has to be sound
//! and close to the input, or be refused.
//!
//! `BLEND_CASES=20000 cargo test --release --test blend_random -- --nocapture`
//! runs more cases and lists why blends were refused.

use heartwood::audit::{Rng, audit_body, winding};
use heartwood::blend::{BlendError, Chamfer, chamfer, fillet, smooth_chain};
use heartwood::boolean::{subtract, union};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Transform, Vec2, Vec3, sin_cos};
use heartwood::primitives::*;
use heartwood::topo::{Body, EdgeId, check};
use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

struct Dice {
    r: Rng,
    /// Sizes from a coarse lattice, so that things line up and touch.
    lattice: bool,
}

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        (self.r.next_u64() % n as u64) as usize
    }
    fn size(&mut self, lo: f64, hi: f64) -> f64 {
        let x = lo + (hi - lo) * self.r.unit();
        if self.lattice { x.round().max(lo.ceil()) } else { x }
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

fn polygon(d: &mut Dice) -> Vec<Vec2> {
    match d.below(4) {
        0 => {
            let n = 3 + d.below(5);
            let r = d.size(8.0, 16.0);
            (0..n)
                .map(|i| {
                    let (s, c) = sin_cos(std::f64::consts::TAU * (i as f64 + 0.31) / n as f64);
                    vec2(c, s) * r
                })
                .collect()
        }
        1 => {
            let (a, b) = (d.size(14.0, 26.0), d.size(14.0, 26.0));
            let (s, t) = (d.size(3.0, 10.0), d.size(3.0, 10.0));
            [(0.0, 0.0), (a, 0.0), (a, s), (t, s), (t, b), (0.0, b)]
                .map(|p| vec2(p.0, p.1))
                .to_vec()
        }
        2 => {
            let (a, b) = (d.size(18.0, 30.0), d.size(10.0, 18.0));
            let (s, t) = (d.size(4.0, 7.0), d.size(3.0, 8.0));
            [(0.0, 0.0), (a, 0.0), (a, b), (a - s, b), (a - s, b - t), (s, b - t), (s, b), (0.0, b)]
                .map(|p| vec2(p.0, p.1))
                .to_vec()
        }
        _ => {
            let (a, b) = (d.size(12.0, 26.0), d.size(10.0, 20.0));
            let s = d.size(1.0, 6.0);
            [(0.0, 0.0), (a, 0.0), (a, b), (s, b)].map(|p| vec2(p.0, p.1)).to_vec()
        }
    }
}

fn body(d: &mut Dice) -> Option<Body> {
    let mut b = if d.one_in(3) {
        let s = vec3(d.size(10.0, 30.0), d.size(10.0, 30.0), d.size(4.0, 20.0));
        block(&Frame::WORLD, s)
    } else {
        let h = d.size(4.0, 20.0);
        prism(&Frame::WORLD, &polygon(d), h)
    };
    let trace = std::env::var("BLEND_TRACE").is_ok();
    if trace {
        let v: Vec<_> = b.vertices().map(|v| v.1.p).collect();
        eprintln!("base {v:?}");
    }
    for _ in 0..d.below(4) {
        let bb = b.bbox();
        let s = bb.size();
        let at = |d: &mut Dice, i: usize| {
            let x = bb.min[i] + s[i] * d.r.unit();
            if d.lattice { x.round() } else { x }
        };
        let (x, y) = (at(d, 0), at(d, 1));
        let top = bb.max.z;
        let kind = d.below(6);
        let cylinder = |o: &Frame, r: f64, h: f64| {
            if trace {
                eprintln!("step {kind}: cylinder at {:?} along {:?}, r {r}, h {h}", o.o, o.z);
            }
            cylinder(o, r, h)
        };
        let block = |o: &Frame, s: Vec3| {
            if trace {
                eprintln!("step {kind}: block at {:?}, size {s:?}", o.o);
            }
            block(o, s)
        };
        b = match kind {
            0 | 1 => {
                // A hole, right through or blind.
                let r = d.size(1.0, 5.0);
                let z = if d.one_in(2) { bb.min.z - 1.0 } else { top - d.size(1.0, s.z) };
                let o = Frame::WORLD.at(vec3(x, y, z));
                subtract(&b, &cylinder(&o, r, top - z + 1.0)).ok()?
            }
            2 => {
                let r = d.size(1.0, 5.0);
                let o = Frame::WORLD.at(vec3(x, y, top - 1.0));
                union(&b, &cylinder(&o, r, 1.0 + d.size(1.0, 8.0))).ok()?
            }
            3 => {
                let (w, l) = (d.size(2.0, 9.0), d.size(2.0, 9.0));
                let o = Frame::WORLD.at(vec3(x, y, top - 1.0));
                union(&b, &block(&o, vec3(w, l, 1.0 + d.size(1.0, 8.0)))).ok()?
            }
            4 => {
                let (w, l) = (d.size(2.0, 9.0), d.size(2.0, 9.0));
                let h = d.size(1.0, s.z);
                let o = Frame::WORLD.at(vec3(x, y, top - h));
                subtract(&b, &block(&o, vec3(w, l, h + 1.0))).ok()?
            }
            _ => {
                // A hole from the side.
                let r = d.size(1.0, 3.0);
                let z = at(d, 2);
                let o = Frame::from_z(vec3(x, bb.min.y - 1.0, z), Vec3::Y);
                subtract(&b, &cylinder(&o, r, s.y + 2.0)).ok()?
            }
        };
        if b.is_empty() {
            return None;
        }
    }
    if d.one_in(3) {
        let axis = vec3(d.r.unit() - 0.5, d.r.unit() - 0.5, d.r.unit() - 0.4);
        b = b.transformed(&Transform::rotate(vec3(3.0, 1.0, -2.0), axis, 6.0 * d.r.unit()));
    }
    check(&b, 1e-6).ok()?;
    audit_body(&b).ok()?;
    Some(b)
}

fn pick(d: &mut Dice, b: &Body) -> Vec<EdgeId> {
    let all: Vec<EdgeId> = b.edges().map(|e| e.0).collect();
    let one = all[d.below(all.len())];
    match d.below(6) {
        0 | 1 => smooth_chain(b, &[one]),
        2 => {
            let two = all[d.below(all.len())];
            smooth_chain(b, &[one, two])
        }
        3 => {
            // All edges of one face.
            let f = b.edge(one).uses[0].face;
            let list: Vec<EdgeId> = b.face(f).fins().map(|x| x.edge).collect();
            smooth_chain(b, &list)
        }
        4 => {
            let v = b.edge(one).v[0];
            let list: Vec<EdgeId> =
                b.edges().filter(|(_, e)| v.is_some() && e.v.contains(&v)).map(|e| e.0).collect();
            smooth_chain(b, if list.is_empty() { &all[..1] } else { &list })
        }
        _ => all,
    }
}

/// Outcome of one case: nothing to do, a good result, or the refusal.
enum Ran {
    Skipped,
    /// The boolean that makes the body panicked.
    Unbuilt,
    Good,
    Refused(BlendError, bool),
}

fn run(seed: u64) -> Ran {
    let mut d = Dice { r: Rng::new(seed), lattice: seed % 2 == 0 };
    let trace = std::env::var("BLEND_TRACE").is_ok();
    let Ok(b) = std::panic::catch_unwind(AssertUnwindSafe(|| body(&mut d))) else {
        return Ran::Unbuilt;
    };
    let Some(b) = b else { return Ran::Skipped };
    if trace {
        for (id, f) in b.faces() {
            eprintln!("face {} {} {:?}", id.0, f.sense, f.surface);
            for l in &f.loops {
                eprintln!("   {:?}", l.iter().map(|x| (x.edge.0, x.fwd)).collect::<Vec<_>>());
            }
        }
        for (id, e) in b.edges() {
            eprintln!("edge {} {:?} {:?} {:?}", id.0, e.geom.start(), e.geom.end(), e.v);
        }
    }
    let edges = pick(&mut d, &b);
    let size = d.size(0.3, 4.0) * if d.lattice { 1.0 } else { 0.7 };
    let flat = d.one_in(3);
    if trace {
        eprintln!(
            "edges {:?} size {size} flat {flat}",
            edges.iter().map(|e| e.0).collect::<Vec<_>>()
        );
    }
    let got = if flat {
        let c = if d.one_in(2) { Chamfer::Equal(size) } else { Chamfer::Angle(size, 0.6) };
        chamfer(&b, &edges.iter().map(|&e| (e, c)).collect::<Vec<_>>())
    } else {
        fillet(&b, &edges.iter().map(|&e| (e, size)).collect::<Vec<_>>())
    };
    let what = || format!("seed {seed}, {} edges, size {size}, flat {flat}", edges.len());
    if trace {
        eprintln!("{:?}", got.as_ref().map(|c| (c.face_count(), c.edge_count())));
    }
    let c = match got {
        Err(e) => return Ran::Refused(e, flat),
        Ok(c) => c,
    };
    if trace {
        for (id, f) in c.faces() {
            eprint!("new face {} {} {:?}", id.0, f.sense, f.surface);
            eprintln!(
                "   {:?}",
                f.loops
                    .iter()
                    .map(|l| l.iter().map(|x| (x.edge.0, x.fwd)).collect::<Vec<_>>())
                    .collect::<Vec<_>>()
            );
        }
        for (id, e) in c.edges() {
            let kind = format!("{:?}", e.geom.curve);
            let g = &e.geom;
            eprintln!(
                "new edge {} {} {:.3}..{:.3} {:?} {:?} {:?}",
                id.0,
                kind.split(' ').next().unwrap(),
                g.t0,
                g.t1,
                g.start(),
                g.end(),
                e.v
            );
        }
        for (id, e) in c.edges() {
            if let heartwood::geom::Curve::Section(sc) = &e.geom.curve {
                eprintln!("section {} {:?} {:?} nodes", id.0, sc.a, sc.b);
                for n in &sc.nodes {
                    eprintln!("   {:?}", n);
                }
                let g = &e.geom;
                for k in 0..12 {
                    let h = 0.1f64.powi(k);
                    for t in [g.t0 + h * 0.1 * (g.t1 - g.t0), g.t1 - 0.1 * h * (g.t1 - g.t0)] {
                        let (p, d) = sc.d1(t);
                        eprintln!("   t {t:.12} d {:?} |d| {}", d.unit(), d.norm());
                        let _ = p;
                    }
                }
            }
        }
        for (id, _) in c.faces() {
            let t = Instant::now();
            let m = heartwood::mass::face_mass(&c, id);
            eprintln!("mass of face {}: {:e} {:?}", id.0, m.error, t.elapsed());
        }
    }
    if let Err(e) = check(&c, 1e-7) {
        panic!("{}: {e}", what());
    }
    if let Err(e) = audit_body(&c) {
        panic!("{}: {e}", what());
    }
    // Far from the edges nothing may change.
    let bb = b.bbox();
    let s = bb.size();
    for _ in 0..60 {
        let p = bb.min + vec3(s.x * d.r.unit(), s.y * d.r.unit(), s.z * d.r.unit());
        let near = edges.iter().any(|&e| b.edge(e).geom.nearest(p).1 < 4.0 * size);
        if !near && (winding(&b, p) - winding(&c, p)).abs() > 1e-3 {
            panic!("{}: changed far away at {p:?}", what());
        }
    }
    Ran::Good
}

#[test]
fn random_blends_are_sound_or_refused() {
    let cases: u64 = std::env::var("BLEND_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
    let from: u64 = std::env::var("BLEND_FROM").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).max(1) as u64;
    type Kinds = BTreeMap<String, (usize, Vec<u64>)>;
    // A case that takes long is as bad as a wrong one, so say which it is.
    let at: Vec<AtomicU64> = (0..threads).map(|_| AtomicU64::new(u64::MAX)).collect();
    let done = AtomicBool::new(false);
    let work = |k: u64| {
        let (mut good, mut bad, mut kinds) = (0, Vec::new(), Kinds::new());
        for seed in (from..from + cases).filter(|s| s % threads == k) {
            at[k as usize].store(seed, Ordering::Relaxed);
            match std::panic::catch_unwind(|| run(seed)) {
                Ok(Ran::Skipped) => {}
                Ok(Ran::Unbuilt) => {
                    let k = kinds.entry("not built".to_string()).or_default();
                    k.0 += 1;
                    k.1.push(seed);
                }
                Ok(Ran::Good) => good += 1,
                Ok(Ran::Refused(e, flat)) => {
                    let name = format!("{e:?}");
                    let name = name.split(['(', ' ']).next().unwrap().to_string();
                    let k = kinds
                        .entry(format!("refused as {name}{}", if flat { " (flat)" } else { "" }))
                        .or_default();
                    k.0 += 1;
                    k.1.push(seed);
                }
                Err(_) => bad.push(seed),
            }
        }
        at[k as usize].store(u64::MAX, Ordering::Relaxed);
        (good, bad, kinds)
    };
    let watch = || {
        let mut last: Vec<(u64, Instant)> = vec![(u64::MAX, Instant::now()); at.len()];
        while !done.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
            for (l, a) in last.iter_mut().zip(&at) {
                let seed = a.load(Ordering::Relaxed);
                if seed != l.0 {
                    *l = (seed, Instant::now());
                } else if seed != u64::MAX && l.1.elapsed() > Duration::from_secs(5) {
                    eprintln!("seed {seed} does not finish");
                    std::process::exit(3);
                }
            }
        }
    };
    let parts: Vec<_> = std::thread::scope(|s| {
        let work = &work;
        s.spawn(watch);
        let list: Vec<_> = (0..threads).map(|k| s.spawn(move || work(k))).collect();
        let parts = list.into_iter().map(|h| h.join().unwrap()).collect();
        done.store(true, Ordering::Relaxed);
        parts
    });
    let (mut good, mut bad, mut kinds) = (0, Vec::new(), Kinds::new());
    for (g, b, k) in parts {
        good += g;
        bad.extend(b);
        for (name, (n, seeds)) in k {
            let e = kinds.entry(name).or_default();
            e.0 += n;
            e.1.extend(seeds);
        }
    }
    println!("{good} good");
    for (name, (n, seeds)) in &mut kinds {
        seeds.sort();
        println!("{n:6} {name}, for example {:?}", &seeds[..seeds.len().min(12)]);
    }
    bad.sort();
    assert!(bad.is_empty(), "{} wrong results: {:?}", bad.len(), &bad[..bad.len().min(40)]);
    assert!(good * 3 >= cases as usize, "only {good} of {cases} went through");
}
