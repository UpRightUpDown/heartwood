//! Drawings of random bodies, compared with rays by a judge that shares no code with them.

use crate::fuzz::{pairs, solid};
use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean};
use heartwood::math::{Transform, vec::vec3};
use heartwood::view::{Options, View, draw, svg};
use heartwood::{Body, Placed};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[path = "../../heartwood/tests/drawing_judge/mod.rs"]
mod judge;

/// What came of some drawings.
#[derive(Default)]
struct Tally {
    drawings: usize,
    lines: usize,
    refused: usize,
    wrong: usize,
    /// Drawings whose bodies the kernel answers rays wrongly for.
    kernel: usize,
    time: Duration,
    notes: Vec<String>,
}

/// The bodies with a number: results of the fixed pairs, some of them free-form, turned
/// or far from the origin.
fn body(pairs: &[serde_json::Value], n: usize) -> Option<(String, Vec<Placed>)> {
    let i = n % pairs.len();
    let round = n / pairs.len();
    let (a, b) = (solid(&pairs[i]["a"]), solid(&pairs[i]["b"]));
    let made = |op| boolean(&a, &b, op).ok().filter(|b| !b.is_empty());
    let mut rng = Rng::new(n as u64);
    let mut r = || 2.0 * rng.unit() - 1.0;
    let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(r(), r(), r()), 3.0 * r());
    let out = |name: &str, b: Body| Some((format!("{i} {name}"), vec![Placed::from(b)]));
    match round {
        0 => out("subtract", made(Op::Subtract)?),
        1 => out("union", made(Op::Union)?),
        2 => out("intersect", made(Op::Intersect)?),
        3 => out("turned", made(Op::Subtract)?.transformed(&turn)),
        4 => {
            let far = Transform::translate(vec3(1e5 * r(), 1e5 * r(), 1e5 * r()));
            out("far", made(Op::Union)?.transformed(&far.after(&turn)))
        }
        5 => out("free", heartwood::convert::to_nurbs(&made(Op::Subtract)?).ok()?),
        6 => {
            // Two bodies that may reach into each other, one of them a mirrored copy.
            let m = Transform::mirror(vec3(0.0, 0.0, 0.0), vec3(r(), r(), r()));
            Some((format!("{i} both"), vec![a.into(), Placed::new(b, m.after(&turn))]))
        }
        _ => None,
    }
}

/// Draws the bodies `from..to` from some sides each. A file of a drawing that is wrong
/// goes into `folder`, if there is one.
pub fn run(from: usize, to: usize, asks: usize, folder: Option<&str>) -> bool {
    let pairs = pairs();
    let next = AtomicUsize::new(from);
    let all: Mutex<BTreeMap<usize, Tally>> = Mutex::new(BTreeMap::new());
    let work = || {
        loop {
            let n = next.fetch_add(1, Ordering::Relaxed);
            if n >= to {
                return;
            }
            let Some((name, b)) = body(&pairs, n) else { continue };
            let mut t = Tally::default();
            one(&name, &b, n, 2, asks, folder, &mut t);
            all.lock().unwrap().insert(n, t);
        }
    };
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            s.spawn(work);
        }
    });
    finish(all.into_inner().unwrap().into_values())
}

fn finish(all: impl Iterator<Item = Tally>) -> bool {
    let mut sum = Tally::default();
    for t in all {
        t.notes.iter().for_each(|n| println!("{n}"));
        sum.drawings += t.drawings;
        sum.lines += t.lines;
        sum.refused += t.refused;
        sum.wrong += t.wrong;
        sum.kernel += t.kernel;
        sum.time += t.time;
    }
    println!(
        "{} drawings with {} lines in {:.3} s, {} refused, {} wrong, {} with wrong rays",
        sum.drawings,
        sum.lines,
        sum.time.as_secs_f64(),
        sum.refused,
        sum.wrong,
        sum.kernel
    );
    sum.wrong == 0 && sum.refused == 0
}

fn one(
    name: &str,
    b: &[Placed],
    n: usize,
    views: usize,
    asks: usize,
    folder: Option<&str>,
    t: &mut Tally,
) {
    let mut rng = Rng::new(n as u64 ^ 0x5EED);
    for k in 0..views {
        let view = View::along(judge::direction(&mut rng, 3 * n + k * 5));
        let start = Instant::now();
        let got = std::panic::catch_unwind(|| draw(b, &view, &Options::default()));
        t.time += start.elapsed();
        if start.elapsed().as_millis() > 300 {
            // SLOW
            println!("{n}/{k} {name} {:?} took {:?}", view.direction, start.elapsed());
        }
        t.drawings += 1;
        let d = match got {
            Ok(Ok(d)) => d,
            Ok(Err(e)) => {
                t.refused += 1;
                t.notes.push(format!("{n}/{k} {name}: refused {:?}: {e}", view.direction));
                continue;
            }
            Err(_) => {
                t.wrong += 1;
                t.notes.push(format!("{n}/{k} {name}: panic {:?}", view.direction));
                continue;
            }
        };
        t.lines += d.lines.len();
        if std::env::var("SHOW").is_ok() {
            for (id, f) in b[0].body().faces() {
                println!("face {} {:?} sense {} loops {:?}", id.0, f.surface, f.sense, f.loops.iter().map(|l| l.iter().map(|x| (x.edge.0, x.fwd)).collect::<Vec<_>>()).collect::<Vec<_>>());
            }
            for l in &d.lines {
                let (p, q, m) = (d.point(l, 0.0), d.point(l, 1.0), d.point(l, 0.5));
                println!("{:?} {:?} vis {} t {}..{}\n    {p:?}\n    {m:?}\n    {q:?}\n   {:?} {:?}", l.kind, l.from, l.visible, l.t0, l.t1, d.project(p), d.project(q));
            }
        }
        let mut bad = judge::Judge::new(b, &d).faults(&mut rng, asks);
        let all = bad.len();
        bad.retain(|b| !b.starts_with("KERNEL"));
        if bad.len() < all {
            t.kernel += 1;
            t.notes.push(format!("{n}/{k} {name} {:?}: the kernel is wrong about rays", view.direction));
        }
        if std::env::var("SHOW").is_ok() {
            bad.iter().for_each(|b| println!("BAD {b}"));
        }
        if let Some(first) = bad.first() {
            t.wrong += 1;
            t.notes.push(format!(
                "{n}/{k} {name} {:?}: {} faults, {first}",
                view.direction,
                bad.len()
            ));
            if let Some(f) = folder {
                let _ = std::fs::write(format!("{f}/{n}-{k}.svg"), svg(&d));
            }
        }
    }
}

/// Draws the bodies of files in the format of Heartwood, from all sides of a cube and some
/// others.
pub fn files(names: &[String], asks: usize, folder: Option<&str>) -> bool {
    let mut out = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let bytes = std::fs::read(name).expect("a file to read");
        let b = heartwood_step::read(&bytes).expect("a STEP file");
        let b: Vec<Placed> = b.bodies.into_iter().map(Placed::from).collect();
        let mut t = Tally::default();
        let short = name.rsplit('/').next().unwrap_or(name);
        one(short, &b, n * 8, 8, asks, folder, &mut t);
        println!(
            "{short} {} lines {:.2} ms each",
            t.lines,
            t.time.as_secs_f64() * 1e3 / t.drawings as f64
        );
        out.push(t);
    }
    finish(out.into_iter())
}

/// Prints how long a drawing of each file takes from two sides: the first one of a body
/// that was just read, and the fastest of the next ones.
pub fn times(names: &[String]) -> bool {
    for name in names {
        let bytes = std::fs::read(name).expect("a file to read");
        for (side, view) in [("top", View::TOP), ("iso", View::ISO)] {
            let file = heartwood_step::read(&bytes).expect("a STEP file");
            let b: Vec<Placed> = file.bodies.into_iter().map(Placed::from).collect();
            let mut all = Vec::new();
            let mut lines = (0, 0);
            while all.len() < 3 || all.len() < 30 && all.iter().sum::<f64>() < 1.0 {
                let start = Instant::now();
                match draw(&b, &view, &Options::default()) {
                    Ok(d) => {
                        let seen = d.lines.iter().filter(|l| l.visible).count();
                        lines = (seen, d.lines.len() - seen);
                    }
                    Err(e) => println!("{name} {side}: {e}"),
                }
                all.push(start.elapsed().as_secs_f64() * 1e3);
            }
            let best = all[1..].iter().copied().fold(f64::INFINITY, f64::min);
            let short = name.rsplit('/').next().unwrap_or(name);
            println!("{short} {side} first {:.3} best {best:.3} visible {} hidden {}", all[0], lines.0, lines.1);
        }
    }
    true
}
