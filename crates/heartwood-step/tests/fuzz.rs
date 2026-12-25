//! Damaged files must give an error or warnings, never a panic, a hang or a
//! need for much memory.
//!
//! `HEARTWOOD_FUZZ=100000 cargo test -p heartwood-step --release --test fuzz`
//! tries more of them, and `HEARTWOOD_FUZZ_SEED=1` other ones.
//! `HEARTWOOD_FUZZ_ROUND=7` repeats one round of these and keeps its file.
//! `HEARTWOOD_FUZZ_FILES=FOLDER` damages the files of a folder as well, such as
//! those that `tools/make_samples.py` makes with OpenCASCADE.

mod common;
mod memory;

use common::*;
use heartwood::Body;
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
    let more = std::env::var("HEARTWOOD_FUZZ_FILES").ok();
    let folders = [format!("{}/tests/data", env!("CARGO_MANIFEST_DIR"))];
    for e in folders.into_iter().chain(more).flat_map(|f| std::fs::read_dir(f).unwrap()) {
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
fn damaged_files_never_panic_or_hang_or_fill_the_memory() {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let rounds = number("HEARTWOOD_FUZZ").unwrap_or(3000);
    let seed = number("HEARTWOOD_FUZZ_SEED").unwrap_or(0);
    let only = number("HEARTWOOD_FUZZ_ROUND");
    let files = files();
    let kept = std::env::temp_dir().join("heartwood-step-fuzz.step");
    let (mut solids, mut errors) = (0, 0);
    let (mut slowest, mut largest) = ((Duration::ZERO, 0), (0, 0));
    for round in only.map_or(0..rounds, |n| n..n + 1) {
        let start = seed.wrapping_mul(1 << 32).wrapping_add(round) + 1;
        let mut rng = Rng(start.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut t = files[(rng.next() % files.len() as u64) as usize].clone();
        for _ in 0..1 + rng.next() % 3 {
            mutate(&mut t, &mut rng);
        }
        if only.is_some() {
            std::fs::write(&kept, &t).unwrap();
            println!("the file is {}", kept.display());
        }
        let clock = Instant::now();
        let (got, bytes) = memory::peak(|| {
            std::panic::catch_unwind(|| {
                let import = read(&t)?;
                // What could be read can be written, whatever it is.
                let bodies: Vec<&Body> = import.bodies.iter().take(1000).map(|b| &**b).collect();
                write(&bodies, &Default::default(), std::io::sink()).unwrap();
                Ok::<_, heartwood_step::StepError>(import)
            })
        });
        slowest = slowest.max((clock.elapsed(), round));
        largest = largest.max((bytes >> 10, round));
        let Ok(got) = got else {
            let _ = std::fs::write(&kept, &t);
            panic!("round {round} panicked; the file is {}", kept.display());
        };
        match got {
            Ok(i) => solids += i.bodies.len(),
            Err(e) => {
                assert!(e.line() >= 1 && !e.message().is_empty());
                errors += 1;
            }
        }
    }
    println!("{solids} solids, {errors} errors, slowest {slowest:?}, largest {largest:?} kB");
    // Most damage leaves something to read, and some of it none.
    let enough = solids > rounds as usize / 4 && errors > rounds as usize / 20;
    assert!(enough || only.is_some());
    let (took, round) = slowest;
    // A hang takes far longer than this, and a busy machine does not.
    assert!(took < Duration::from_secs(20), "round {round} took {took:?}");
    let (kilobytes, round) = largest;
    assert!(kilobytes < 1_000_000, "round {round} took {kilobytes} kB");
}
