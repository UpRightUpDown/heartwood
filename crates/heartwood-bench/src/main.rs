//! Runs the cases of `bench/baselines/cases.md` with Heartwood, and the fuzz
//! pairs in `bench/baselines/pairs.json`.
//!
//! ```text
//! cargo run --release -p heartwood-bench            all cases
//! cargo run --release -p heartwood-bench C4 C9      some cases
//! cargo run --release -p heartwood-bench fuzz       the 500 fixed pairs
//! cargo run --release -p heartwood-bench fuzz 17    one pair, in detail
//! ```

mod cases;
mod fuzz;
mod mem;
#[cfg(feature = "profile")]
mod prof;
mod report;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "fuzz") {
        return fuzz::run(args.get(1).map(|a| a.parse().expect("number of a pair")));
    }
    cases::run(&args);
}
