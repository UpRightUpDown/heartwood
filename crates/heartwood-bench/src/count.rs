//! What the cases cost in numbers that do not depend on the computer.
//!
//! ```text
//! heartwood-bench count C1 C4      allocations and bytes of each case
//! heartwood-bench once C1 3        runs one case three times, for valgrind
//! ```
//!
//! `bench/efficiency.py` runs the second one below callgrind, which counts only inside
//! [`measured_region`], and below dhat, which counts the bytes that are copied.

use crate::kernel::Heartwood;
use crate::mem;
use kernel_bench::case::Done;
use kernel_bench::{Case, Cases, folder};
use std::hint::black_box;

/// The part of a case that is timed. Callgrind finds it by its name.
#[inline(never)]
fn measured_region(c: &Case, on: &[heartwood::Placed]) -> Done<heartwood::Placed> {
    black_box(c).perform(&mut Heartwood, black_box(on))
}

/// Prints a line for each case. The case runs once before, so that what the program
/// sets up once does not count, and then on new solids. Says whether all of them ran.
pub fn table(only: &[String]) -> bool {
    println!("{:<26}{:>10}{:>14}{:>12}{:>12}", "case", "allocs", "bytes", "peak", "kept");
    let mut fine = true;
    for c in Cases::load(&folder()).list.iter().filter(|c| only.iter().any(|o| c.is(o))) {
        let run = || c.prepare(&mut Heartwood).map(|on| mem::count(|| measured_region(c, &on)));
        let ran = run().and_then(|(_, first)| first).and_then(|_| run());
        c.tidy();
        match ran {
            Ok((m, Ok(_))) => {
                println!("{:<26}{:>10}{:>14}{:>12}{:>12}", c.name, m.count, m.bytes, m.peak, m.kept)
            }
            _ => {
                println!("{:<26}{:>10}", c.name, "failed");
                fine = false;
            }
        }
    }
    fine
}

/// Prepares one case `n` times and runs it as often. With `n` = 0 it is only prepared, once.
pub fn once(name: &str, n: usize) -> bool {
    let cases = Cases::load(&folder());
    let c = cases.list.iter().find(|c| c.name == name).expect("name of a case");
    let fresh = || c.prepare(&mut Heartwood).expect("the solids of a case");
    let fine = match n {
        0 => {
            black_box(fresh());
            true
        }
        // What comes out is never freed, so that dhat can tell what a result holds.
        _ => (0..n).all(|_| {
            let (on, out) = (fresh(), &mut None);
            let fine = out.insert(measured_region(c, &on)).is_ok();
            std::mem::forget((on, out.take()));
            fine
        }),
    };
    c.tidy();
    fine
}
