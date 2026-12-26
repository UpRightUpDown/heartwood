// TEMPORARY
#[path = "../tests/common/mod.rs"]
#[allow(dead_code)]
mod common;
use heartwood::Body;
use heartwood::boolean::{intersect, subtract};
use heartwood::convert::to_nurbs;
use heartwood::mass::mass;
use heartwood::math::{Frame, vec::vec3};
use heartwood::primitives::{block, cone, cylinder, sphere};
use heartwood_step::{WriteOptions, read, write};

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &WriteOptions::default(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}
fn with_decimals(t: &str, n: usize) -> String {
    let short = |l: &str| {
        let (head, x) = l.split_once(",(")?;
        let x = x.trim_end_matches("));").split(',');
        let x: Vec<String> = x.map(|x| format!("{:.n$}", x.parse::<f64>().unwrap())).collect();
        Some(format!("{head},({}));\n", x.join(",")))
    };
    let point = |l: &str| l.contains("=CARTESIAN_POINT(") || l.contains("=DIRECTION(");
    t.lines().map(|l| if point(l) { short(l).unwrap() } else { format!("{l}\n") }).collect()
}
fn main() {
    let w = Frame::WORLD;
    let at = |x: f64, y: f64, z: f64| w.at(vec3(x, y, z));
    let corner = block(&at(0.0, 0.0, -9.0), vec3(9.0, 9.0, 18.0));
    let half = block(&at(0.0, -9.0, -9.0), vec3(9.0, 18.0, 18.0));
    let oct = block(&at(0.0, 0.0, 0.5), vec3(9.0, 9.0, 18.0));
    let mut parts: Vec<(String, Body)> = Vec::new();
    for (n, b) in [("ball", sphere(&w, 2.0)), ("cone", cone(&w, 2.0, 0.0, 3.0))] {
        parts.push((format!("{n} quarter"), intersect(&b, &corner).unwrap()));
        parts.push((format!("{n} without quarter"), subtract(&b, &corner).unwrap()));
        parts.push((format!("{n} eighth"), intersect(&b, &oct).unwrap()));
        parts.push((format!("{n} without eighth"), subtract(&b, &oct).unwrap()));
        parts.push((format!("{n} half"), intersect(&b, &half).unwrap()));
        parts.push((format!("{n} whole"), b.clone()));
        for (k, c) in [("window", at(0.7, 0.0, -9.0)), ("window beside", at(0.7001, 0.0, -9.0))] {
            match intersect(&b, &cylinder(&c, 0.7, 18.0)) {
                Ok(x) => parts.push((format!("{n} {k}"), x)),
                Err(e) => println!("{n} {k}: {e}"),
            }
        }
    }
    for e in [0.0015f64, 0.005, 0.02, 0.08, 0.3] {
        let r = 2.0 * e.cos();
        parts.push((format!("ball rod {e}"), intersect(&sphere(&w, 2.0), &cylinder(&at(0.0, 0.0, -9.0), r, 18.0)).unwrap()));
        parts.push((format!("rod slab {e}"), intersect(&cylinder(&w, 2.0, 3.0), &block(&at(-9.0, -9.0, -9.0), vec3(18.0, 9.0 + r, 18.0))).unwrap()));
        parts.push((format!("bent {e}"), intersect(&cylinder(&at(0.0, 0.0, -9.0), 2.0, 18.0), &cylinder(&Frame::from_zx(vec3(-9.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0)), r, 18.0)).unwrap()));
    }
    let only: Vec<String> = std::env::args().skip(1).collect();
    let mut jobs = Vec::new();
    for free in [true, false] {
        for (name, b) in &parts {
            if !only.is_empty() && !only.iter().any(|o| name.contains(o.as_str())) { continue }
            jobs.push((free, name.clone(), b.clone()));
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let lines = std::sync::Mutex::new(vec![String::new(); jobs.len()]);
    std::thread::scope(|s| for _ in 0..4 { s.spawn(|| loop {
        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(j) = jobs.get(i) else { break };
        let l = line(j);
        lines.lock().unwrap()[i] = l;
    }); });
    for l in lines.into_inner().unwrap() { println!("{l}") }
}
fn line((free, name, b): &(bool, String, Body)) -> String {
    let c = if *free { match to_nurbs(b) { Ok(c) => c, Err(e) => return format!("{name}: {e}") } } else { b.clone() };
    let mut s = format!("{:<22}{}", name, if *free { "free " } else { "exact" });
    let count = std::env::var("COUNT").map_or(12, |x| x.parse().unwrap());
    let mut rng = common::Rng(5);
    let made: Vec<_> = (0..count).map(|_| { let p = rng.pose(); (text(&c.transformed(&p)), mass(&b.transformed(&p))) }).collect();
    for n in [4, 5, 6, 7, 8, 9, 17] {
        let (mut wrong, mut out, mut warn, mut tol, mut worst) = (0, 0, 0, 0.0f64, 0.0f64);
        for (i, (t, m)) in made.iter().enumerate() {
            let t = with_decimals(t, n);
            let got = read(t.as_bytes()).unwrap();
            if got.bodies.is_empty() {
                if out == 0 && std::env::var("SHOW").is_ok() { println!("{name} {free} {n} {i} {:?}", got.warnings) }
                out += 1; continue }
            if !got.warnings.is_empty() { 
                if warn == 0 && std::env::var("SHOW").is_ok() { println!("{name} {free} {n} {i} {:?}", got.warnings) }
                warn += 1 }
            let v = mass(&got.bodies[0]).volume;
            let off = (v - m.volume).abs();
            if !(off <= 2.0 * 10f64.powi(-(n as i32)) * m.area + 1e-9 * m.volume) { 
                wrong += 1; worst = worst.max(off / m.volume);
                if let Ok(d) = std::env::var("SAVE") { std::fs::write(format!("{d}/{}-{free}-{n}-{i}.stp", name.replace(' ', "_")), &t).unwrap() }
            }
            tol = tol.max(got.tolerances[0]);
        }
        if wrong + out + warn > 0 { s += &format!(" | {n}: {wrong}w({worst:.0e}) {out}o {warn}? {tol:.0e}") } else { s += &format!(" | {n}: ok {tol:.0e}") }
    }
    s
}
