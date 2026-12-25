//! Damages the structure of Parasolid files, not only their bytes: pointers lead to
//! other nodes, to themselves or in circles, counts and sizes lie, lists become huge,
//! shapes are nested deeply. Counts panics, hangs, memory and wrong solids.
//!
//! `cargo run --release --no-default-features -p heartwood-xt --example review_fuzz \
//!  SECONDS SEED OUTPUT_FOLDER [list of real files]`
//!
//! Without the feature `parallel` a file is read by one thread, so what it takes of
//! memory can be counted per thread.

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/review_writer/mod.rs"]
mod review_writer;

use common::Val::*;
use common::*;
use heartwood::audit::{Rng, audit_body};
use heartwood::math::Frame;
use heartwood::math::vec::vec3;
use heartwood::primitives as p;
use review_writer::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const THREADS: usize = 1;
struct Count;
thread_local! {
    static LIVE: Cell<i64> = const { Cell::new(0) };
    static PEAK: Cell<i64> = const { Cell::new(0) };
}
fn add_live(n: i64) {
    let _ = LIVE.try_with(|l| {
        l.set(l.get() + n);
        let _ = PEAK.try_with(|p| p.set(p.get().max(l.get())));
    });
}
// SAFETY: hands everything to the allocator of the system and only counts.
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        add_live(l.size() as i64);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        add_live(-(l.size() as i64));
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static COUNT: Count = Count;

fn below(r: &mut Rng, n: usize) -> usize {
    (r.unit() * n.max(1) as f64) as usize
}

fn number(r: &mut Rng, old: f64) -> f64 {
    match below(r, 16) {
        0 => 0.0,
        1 => -old,
        2 => old * (1.0 + 1e-6),
        3 => old * (1.0 + 1e-3),
        4 => old * 1e3,
        5 => old * 1e-3,
        6 => 1e300,
        7 => -1e300,
        8 => 1e-300,
        9 => 1e9 * r.unit(),
        10 => old + (r.unit() - 0.5) * 1e-5,
        11 => old + (r.unit() - 0.5) * 1e-2,
        12 => 1.0,
        13 => 1e-9,
        14 => 5e8,
        _ => old * (0.5 + r.unit()),
    }
}

fn mutate(d: &mut Doc, r: &mut Rng) {
    let n = d.nodes.len();
    let at = below(r, n);
    match below(r, 13) {
        // A pointer leads somewhere else.
        0..=2 => {
            let own = d.nodes[at].index;
            let kinds: Vec<(u16, u32)> = d.nodes.iter().map(|n| (n.kind, n.index)).collect();
            let node = &mut d.nodes[at];
            let list: Vec<usize> =
                (0..node.values.len()).filter(|&i| matches!(node.values[i], P(_))).collect();
            if list.is_empty() {
                return;
            }
            let i = list[below(r, list.len())];
            let P(old) = node.values[i] else { return };
            let kind = kinds.iter().find(|k| k.1 == old).map(|k| k.0);
            let same: Vec<u32> =
                kinds.iter().filter(|k| Some(k.0) == kind).map(|k| k.1).collect();
            node.values[i] = P(match below(r, 6) {
                0 => 0,
                1 => own,
                2 => 999_999,
                3 => kinds[below(r, n)].1,
                _ if !same.is_empty() => same[below(r, same.len())],
                _ => 1,
            });
        }
        // A number of any type changes.
        3..=6 => {
            let node = &mut d.nodes[at];
            if node.values.is_empty() {
                return;
            }
            let i = below(r, node.values.len());
            node.values[i] = match node.values[i].clone() {
                F(x) if r.unit() < 0.05 => {
                    let _ = x;
                    NoF
                }
                F(x) => F(number(r, x)),
                V(_) if r.unit() < 0.05 => NoV,
                V(mut v) => {
                    let k = below(r, 3);
                    v[k] = number(r, v[k]);
                    V(v)
                }
                D(x) => D([0, 1, -1, x + 1, x - 1, 2_000_000_000, 100_000][below(r, 7)]),
                N(x) => N([0, 1, -1, x + 1, x - 1, 32_000, 300][below(r, 7)]),
                U(_) => U(below(r, 256) as i64),
                C(_) => C(b"+-SVTLHBRE?x"[below(r, 12)]),
                L(x) => L(!x),
                x => x,
            };
        }
        // Lists become shorter, longer or huge.
        7 | 8 => {
            let lists: Vec<usize> = (0..n).filter(|&i| d.nodes[i].count.is_some()).collect();
            if lists.is_empty() {
                return;
            }
            let node = &mut d.nodes[lists[below(r, lists.len())]];
            let Some(count) = node.count else { return };
            let head = node.values.len() - count;
            match below(r, 4) {
                0 => {
                    let k = below(r, count + 1);
                    node.values.truncate(head + k);
                }
                1 => {
                    let part = node.values[head..].to_vec();
                    node.values.extend(part);
                }
                2 if count > 0 => {
                    let times = 4_000 / count;
                    let part = node.values[head..].to_vec();
                    (0..times).for_each(|_| node.values.extend(part.iter().cloned()));
                }
                _ if count > 1 => {
                    let (i, j) = (head + below(r, count), head + below(r, count));
                    node.values.swap(i, j);
                }
                _ => {}
            }
            node.count = Some(node.values.len() - head);
        }
        9 => {
            d.nodes.remove(at);
        }
        10 => {
            let mut copy = d.nodes[at].clone();
            copy.index = d.nodes.iter().map(|n| n.index).max().unwrap_or(1) + 1;
            d.nodes.push(copy);
        }
        // A shape of another type in the place of one, with fields that fit it.
        11 => {
            let shapes: Vec<usize> =
                (0..n).filter(|&i| (30..=68).contains(&d.nodes[i].kind)).collect();
            if shapes.len() < 2 {
                return;
            }
            let (i, j) = (shapes[below(r, shapes.len())], shapes[below(r, shapes.len())]);
            let new = d.nodes[j].clone();
            let index = d.nodes[i].index;
            d.nodes[i] = common::Node { index, ..new };
        }
        // Shapes nested in each other.
        _ => {
            let shapes: Vec<(u16, u32)> = d
                .nodes
                .iter()
                .filter(|n| matches!(n.kind, 30..=38 | 50..=56 | 124 | 134))
                .map(|n| (n.kind, n.index))
                .collect();
            if shapes.is_empty() {
                return;
            }
            let (kind, old) = shapes[below(r, shapes.len())];
            let mut top = old;
            for _ in 0..1 + below(r, 14) {
                let mut v = vec![D(0), P(0), P(0), P(0), P(0), P(0), C(b"+-"[below(r, 2)])];
                let new = d.nodes.iter().map(|n| n.index).max().unwrap_or(1) + 1;
                let is_curve = kind < 50 || kind == 134;
                let k = if is_curve {
                    v.extend([P(top), NoV, NoV, F(0.0), F(1.0)]);
                    133
                } else {
                    v.extend([C(b'V'), L(true), P(top), F(1e-3 * (r.unit() - 0.4)), F(1.0)]);
                    60
                };
                d.nodes.push(common::Node { kind: k, index: new, count: None, values: v });
                top = new;
            }
            for n in &mut d.nodes {
                if matches!(n.kind, 14 | 16 | 17 | 56 | 38 | 67 | 68) {
                    for v in &mut n.values {
                        if matches!(v, P(i) if *i == old) {
                            *v = P(top);
                        }
                    }
                }
            }
        }
    }
}

/// Bytes of a real file with numbers swapped or strange, or parts moved.
fn bytes(data: &[u8], r: &mut Rng) -> Vec<u8> {
    let from = data.windows(8).position(|w| w == b"TRANSMIT").map_or(0, |i| i + 60);
    let mut out = data.to_vec();
    for _ in 0..1 + below(r, 6) {
        let i = from + below(r, out.len().saturating_sub(from + 8));
        if i + 8 >= out.len() {
            return out;
        }
        match below(r, 5) {
            0 => out[i] = r.next_u64() as u8,
            1 => out[i] = b"0123456789?-+.eTF "[below(r, 18)],
            2 => {
                let end = (i + below(r, 60)).min(out.len());
                out.drain(i..end);
            }
            3 => {
                let end = (i + below(r, 60)).min(out.len());
                let part = out[i..end].to_vec();
                let j = from + below(r, out.len() - from);
                out.splice(j..j, part);
            }
            _ => {
                let x = [0u32, 1, 0x7fff, 0xffff, 0x7fff_ffff, 0xffff_ffff][below(r, 6)];
                out[i..i + 4].copy_from_slice(&x.to_be_bytes());
            }
        }
    }
    out
}

fn seeds() -> Vec<Doc> {
    let mut r = Rng::new(99);
    let f = Frame::from_z(vec3(0.3, 0.2, 0.1), vec3(0.1, 0.2, 1.0));
    let g = Frame::from_z(vec3(1.0, 0.4, 1.5), vec3(1.0, 0.1, 0.3));
    let sub = |a: &heartwood::Body, b: &heartwood::Body| heartwood::boolean::subtract(a, b).unwrap();
    let list = [
        p::block(&f, vec3(4.0, 3.0, 2.0)),
        sub(&p::cylinder(&f, 3.0, 9.0), &p::cylinder(&g.at(vec3(-8.0, 0.0, 3.0)), 1.0, 20.0)),
        sub(&p::block(&f, vec3(9.0, 9.0, 9.0)), &p::sphere(&f.at(f.to_world(vec3(4.0, 4.0, 4.0))), 2.0)),
        sub(&p::sphere(&f, 5.0), &p::cone(&g, 1.0, 3.0, 9.0)),
        sub(&p::torus(&f, 5.0, 2.0), &p::cylinder(&g, 1.0, 9.0)),
        p::cone(&f, 2.0, 0.0, 4.0),
    ];
    let mut out = Vec::new();
    for style in [MIXED, ODD, ODD, ODD, TOLERANT, TOLERANT] {
        out.extend(list.iter().map(|b| export(b, &style, &mut r)));
    }
    out.extend([rolled(10.0, 20.0, 0.5, 1.0), rolled(10.0, 20.0, 0.1, 3.0), nested(3), nested(12)]);
    out
}

static PANICS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let time: u64 = args[0].parse().unwrap();
    let seed: u64 = args[1].parse().unwrap();
    let to = args[2].clone();
    let real: Vec<Vec<u8>> = args.get(3).map_or(Vec::new(), |l| {
        let l = std::fs::read_to_string(l).unwrap();
        let l = l.lines().filter_map(|l| std::fs::read(l.split('\t').next()?).ok());
        l.filter(|d| d.len() < 200_000).collect()
    });
    let docs = seeds();
    std::panic::set_hook(Box::new(|i| {
        let at = i.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        *PANICS.lock().unwrap().entry(at).or_default() += 1;
    }));
    let end = Instant::now() + Duration::from_secs(time);
    let next = AtomicU64::new(0);
    let sum: Mutex<BTreeMap<&str, u64>> = Mutex::default();
    // The slowest, those with most memory for their size, both with their cases.
    let worst: Mutex<(Vec<(f64, u64)>, Vec<(f64, u64)>)> = Mutex::default();
    std::thread::scope(|s| {
        for w in 0..THREADS {
            let (docs, real, next, sum, worst, to) = (&docs, &real, &next, &sum, &worst, &to);
            s.spawn(move || {
                while Instant::now() < end {
                    let i = seed * 1_000_000_000 + next.fetch_add(1, Ordering::Relaxed);
                    let mut r = Rng::new(i);
                    let data = if !real.is_empty() && r.unit() < 0.3 {
                        bytes(&real[below(&mut r, real.len())], &mut r)
                    } else {
                        let mut d = docs[below(&mut r, docs.len())].clone();
                        for _ in 0..1 + below(&mut r, 3) {
                            mutate(&mut d, &mut r);
                        }
                        let t = match r.unit() {
                            x if x < 0.15 && d.nodes.iter().any(|n| n.kind == 13) => old(&d),
                            x if x < 0.5 => d.text(),
                            _ => d.binary(),
                        };
                        if r.unit() < 0.1 { bytes(&t, &mut r) } else { t }
                    };
                    // If the process dies or hangs, this file is the one.
                    let _ = std::fs::write(format!("{to}/now-{w}"), &data);
                    let clock = Instant::now();
                    let before = LIVE.get();
                    PEAK.set(before);
                    let got = catch_unwind(AssertUnwindSafe(|| heartwood_xt::read(&data)));
                    let took = clock.elapsed().as_secs_f64();
                    let mem = (PEAK.get() - before) as f64;
                    let mut keep = |what: &str| {
                        let _ = std::fs::write(format!("{to}/{what}-{i}.x_t"), &data);
                    };
                    let what = match &got {
                        Err(_) => {
                            keep("panic");
                            "panic"
                        }
                        Ok(Err(_)) => "file refused",
                        Ok(Ok(x)) if x.assembly.solids.is_empty() => "bodies left out",
                        Ok(Ok(x)) => {
                            let bad = x.assembly.solids.iter().any(|s| {
                                s.body.faces().all(|f| f.1.surface.free().is_none())
                                    && s.body.face_count() < 50
                                    && catch_unwind(AssertUnwindSafe(|| audit_body(&s.body)))
                                        .is_ok_and(|a| a.is_err())
                            });
                            match (bad, x.is_well()) {
                                (true, true) => {
                                    keep("wrong");
                                    "WRONG without a word"
                                }
                                (true, false) => "wrong, but with warnings",
                                (false, true) => "well",
                                _ => "solids with warnings",
                            }
                        }
                    };
                    *sum.lock().unwrap().entry(what).or_default() += 1;
                    let ratio = mem / (data.len() as f64 + 20_000.0);
                    if took > 5.0 {
                        keep("slow");
                    }
                    if ratio > 300.0 {
                        keep("large");
                    }
                    let mut worst = worst.lock().unwrap();
                    worst.0.push((took, i));
                    worst.1.push((ratio, i));
                    if worst.0.len() > 2000 {
                        for l in [0, 1] {
                            let l = if l == 0 { &mut worst.0 } else { &mut worst.1 };
                            l.sort_by(|a, b| b.0.total_cmp(&a.0));
                            l.truncate(5);
                        }
                    }
                }
            });
        }
    });
    println!("{:?}\n{:?}", sum.into_inner().unwrap(), PANICS.lock().unwrap());
    let (mut a, mut b) = worst.into_inner().unwrap();
    a.sort_by(|a, b| b.0.total_cmp(&a.0));
    b.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("slowest {:?}\nmemory by size {:?}", &a[..a.len().min(5)], &b[..b.len().min(5)]);
}
