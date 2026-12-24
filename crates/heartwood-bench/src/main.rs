//! Runs the cases of `bench/baselines/cases.md` with Heartwood.
//!
//! ```text
//! cargo run --release -p heartwood-bench            all cases
//! cargo run --release -p heartwood-bench C4 C9      some cases
//! RAYON_NUM_THREADS=1 cargo run ...                 on one thread
//! cargo run --release -p heartwood-bench fuzz       the 500 random pairs
//! cargo run --release -p heartwood-bench fuzz 17    one pair, in detail
//! cargo run --release -p heartwood-bench digest     fingerprints of the results
//! cargo run --release -p heartwood-bench count C1   allocations and bytes of some cases
//! ```
//!
//! The table and `fuzz` end with a failing exit code when an answer is wrong. For the
//! comparison with other kernels, `bench/baselines/run_all.py` calls the program
//! with `rows` and the commands of the crate `kernel-bench`.

mod count;
mod digest;
mod fuzz;
mod kernel;
mod mem;
#[cfg(feature = "profile")]
mod prof;
mod table;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let fine = match args.first().map(String::as_str) {
        Some("rows") => {
            kernel_bench::run(&mut kernel::Heartwood, &args[1..]);
            true
        }
        Some("digest") => {
            digest::run(args.get(1).is_some_and(|a| a == "each"));
            true
        }
        Some("count") => count::table(&args[1..]),
        Some("once") => {
            count::once(&args[1], args.get(2).map_or(1, |n| n.parse().expect("number of runs")))
        }
        Some("fuzz") => fuzz::run(args.get(1).map(|a| a.parse().expect("number of a pair"))),
        _ => table::run(&args),
    };
    if fine { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
