//! Runs the cases of `bench/baselines/cases.json` on any solid modelling kernel.
//!
//! A kernel takes part by implementing [`Kernel`] and calling [`run`] from the
//! `main` of a small program. The same code then measures every one of them.
//! The program understands these commands and answers with one line of JSON for
//! each case:
//!
//! ```text
//! PROGRAM time [CASE...]      time of each case, or of those that start so
//! PROGRAM memory CASE         memory of one case, in a process of its own
//! PROGRAM fuzz FROM [TO]      the random pairs of pairs.json
//! PROGRAM clock               checks that the clock sees all threads
//! ```
//!
//! `bench/baselines/run_all.py` calls these programs one after another.

pub mod case;
pub mod clock;
mod fuzz;
mod kernel;
pub mod measure;
pub mod memory;
pub mod random;
pub mod sketch;

pub use case::{Case, Cases, Out};
pub use kernel::{Error, Frame, KNOTS, Kernel, Mesh, Res, Shape, Sheet, Vec3, station};
pub use measure::Times;
pub use measure::aside;

use serde_json::json;
use std::path::PathBuf;

/// The folder with the cases: `BENCH_DIR`, or the one in this repository.
pub fn folder() -> PathBuf {
    std::env::var_os("BENCH_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../bench/baselines"),
        PathBuf::from,
    )
}

/// Answers the command in `args`. Panics of the kernel become rows with an error.
pub fn run<K: Kernel>(k: &mut K, args: &[String]) {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    // With `BENCH_LOUD`, a panic of the kernel says where it happened.
    let loud = std::panic::take_hook();
    let show = std::env::var_os("BENCH_LOUD").is_some();
    std::panic::set_hook(Box::new(move |p| {
        if show {
            loud(p)
        }
    }));
    match words[..] {
        ["time", ..] => {
            let cases = Cases::load(&folder());
            for c in
                cases.list.iter().filter(|c| words.len() == 1 || words[1..].iter().any(|w| c.is(w)))
            {
                println!("{}", json!({"start": c.name}));
                // Who waits in vain can tell from this line whether the solids or the
                // case took so long.
                let ready = || println!("{}", json!({"prepared": c.name}));
                println!("{}", measure::time(k, c, ready));
            }
        }
        ["memory", name] => {
            let cases = Cases::load(&folder());
            let c = cases.list.iter().find(|c| c.name == name).expect("name of a case");
            println!("{}", measure::memory(k, c));
        }
        ["fuzz", from, ..] => {
            let number = |s: &str| s.parse().expect("number of a pair");
            fuzz::run(k, number(from), words.get(2).map_or(usize::MAX, |s| number(s)));
        }
        ["clock"] => println!("{}", clock::test()),
        _ => eprintln!("use: time [CASE...] | memory CASE | fuzz FROM [TO] | clock"),
    }
    drop(std::panic::take_hook());
}
