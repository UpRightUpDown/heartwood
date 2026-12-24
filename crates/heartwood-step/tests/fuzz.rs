//! Damaged files must give an error or warnings, never a panic or a hang.
//!
//! `HEARTWOOD_FUZZ=100000 cargo test -p heartwood-step --release --test fuzz`
//! tries more of them, and `HEARTWOOD_FUZZ_SEED=1` other ones.

mod common;

use common::*;
use heartwood_step::{read, write};
use std::time::{Duration, Instant};

fn files() -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for (name, b, _) in all() {
        if name != "plate" {
            let mut f = Vec::new();
            write(&[&b], &Default::default(), &mut f).unwrap();
            out.push(f);
        }
    }
    for e in std::fs::read_dir(format!("{}/tests/data", env!("CARGO_MANIFEST_DIR"))).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_some_and(|x| x == "step") {
            out.push(std::fs::read(path).unwrap());
        }
    }
    // The order of a directory listing is not the same everywhere.
    out.sort();
    out
}

/// Start and end of every run of bytes for which `f` holds.
fn runs(t: &[u8], f: impl Fn(u8) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let from = i;
        while i < t.len() && f(t[i]) {
            i += 1;
        }
        if i > from {
            out.push((from, i));
        }
        i += 1;
    }
    out
}

fn mutate(t: &mut Vec<u8>, rng: &mut Rng) {
    if t.len() < 8 {
        return;
    }
    let mut pick = |n: usize| (rng.next() % n.max(1) as u64) as usize;
    let at = pick(t.len());
    match pick(9) {
        0 => t[at] = b"()',;#$*.=/\\\"0-E "[pick(17)],
        1 => t[at] = pick(256) as u8,
        2 => {
            let end = (at + 1 + pick(60)).min(t.len());
            t.drain(at..end);
        }
        3 => {
            let end = (at + 1 + pick(200)).min(t.len());
            let copy = t[at..end].to_vec();
            let to = pick(t.len());
            t.splice(to..to, copy);
        }
        4 => t.truncate(at),
        5 | 6 => {
            // A number or reference becomes another one from the file.
            let n = runs(t, |b| b.is_ascii_digit() || matches!(b, b'#' | b'.' | b'-'));
            let (a, b) = (n[pick(n.len())], n[pick(n.len())]);
            let copy = t[b.0..b.1].to_vec();
            t.splice(a.0..a.1, copy);
        }
        7 => {
            let n = runs(t, |b| b.is_ascii_digit() || matches!(b, b'.' | b'-'));
            let a = n[pick(n.len())];
            let odd = [
                "0.",
                "-1.",
                "1.E300",
                "1.E-300",
                "1.E11",
                "-0.",
                "1.E999",
                "99999999999999999999",
                "3",
                "6.283185307179586",
            ];
            let odd = odd[pick(odd.len())];
            t.splice(a.0..a.1, odd.bytes());
        }
        _ => {
            let n = runs(t, |b| b.is_ascii_uppercase() || b == b'_');
            let (a, b) = (n[pick(n.len())], n[pick(n.len())]);
            let copy = t[b.0..b.1].to_vec();
            t.splice(a.0..a.1, copy);
        }
    }
}

#[test]
fn damaged_files_never_panic_or_hang() {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let rounds = number("HEARTWOOD_FUZZ").unwrap_or(1500);
    let seed = number("HEARTWOOD_FUZZ_SEED").unwrap_or(0);
    let files = files();
    let (mut solids, mut errors) = (0, 0);
    let mut slowest = (Duration::ZERO, 0);
    for round in 0..rounds {
        let start = seed.wrapping_mul(1 << 32).wrapping_add(round) + 1;
        let mut rng = Rng(start.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut t = files[(rng.next() % files.len() as u64) as usize].clone();
        for _ in 0..1 + rng.next() % 3 {
            mutate(&mut t, &mut rng);
        }
        let clock = Instant::now();
        let got = std::panic::catch_unwind(|| read(&t));
        let took = clock.elapsed();
        if took > slowest.0 {
            slowest = (took, round);
        }
        let Ok(got) = got else {
            let path = std::env::temp_dir().join("heartwood-step-fuzz.step");
            let _ = std::fs::write(&path, &t);
            panic!(
                "round {round}: the reader panicked; the file is {}",
                path.display()
            );
        };
        match got {
            Ok(i) => solids += i.bodies.len(),
            Err(e) => {
                assert!(e.line() >= 1 && !e.message().is_empty());
                errors += 1;
            }
        }
    }
    println!("{solids} solids, {errors} errors, slowest {slowest:?}");
    // Most damage leaves something to read, and some of it none.
    assert!(solids > rounds as usize / 4 && errors > rounds as usize / 20);
    assert!(
        slowest.0 < Duration::from_secs(2),
        "round {} took {:?}",
        slowest.1,
        slowest.0
    );
}
