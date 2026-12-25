//! Cuts a rounded block whose faces are a little off their edges with random
//! tools, and compares every result with the same cut on the exact block.
//!
//! `loose_edges [CUTS] [GAP]...` prints one line for each gap. `SEED` in the
//! environment changes the tools, `SHOW=1` prints every bad cut, with `SECRET=1`
//! the edges claim to be exact, and with `FLUSH=1` the tools share faces with the
//! block.

#[path = "../tests/common/loose.rs"]
mod loose;

use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean};
use heartwood::mass::mass;
use heartwood::topo::check;
use loose::*;
use rayon::prelude::*;
use std::time::Instant;

#[derive(Default, Clone, Copy)]
struct Tally {
    cuts: usize,
    wrong: usize,
    refused: usize,
    invalid: usize,
    faces: usize,
    worst: f64,
}

fn main() {
    let args: Vec<f64> = std::env::args().skip(1).map(|x| x.parse().unwrap()).collect();
    let cuts = args.first().map_or(2000, |&n| n as usize);
    let gaps =
        args.get(1..).filter(|g| !g.is_empty()).unwrap_or(&[0.0, 5e-8, 5e-7, 5e-6, 5e-5, 5e-4]);
    let var = |n: &str| std::env::var(n).ok().and_then(|s| s.parse::<u64>().ok());
    let (seed, show, only) = (var("SEED").unwrap_or(1), var("SHOW").is_some(), var("ONLY"));
    let (secret, flush) = (var("SECRET").is_some(), var("FLUSH").is_some());
    let exact = rounded_block();
    println!(
        "{:>8} {:>6} {:>6} {:>8} {:>8} {:>6} {:>10}",
        "gap", "cuts", "wrong", "refused", "invalid", "faces", "worst"
    );
    for &off in gaps {
        let start = Instant::now();
        let list: Vec<usize> = match only {
            Some(i) => vec![i as usize],
            None => (0..cuts).collect(),
        };
        let all: Vec<Tally> = list
            .into_par_iter()
            .map(|i| {
                let mut rng = Rng::new(seed.wrapping_mul(1_000_003).wrapping_add(i as u64));
                let mut t = Tally { cuts: 1, ..Tally::default() };
                let kind = [0, 0, 0, 1, 2, 3][i % 6];
                let op = [Op::Subtract, Op::Subtract, Op::Union, Op::Intersect][i / 6 % 4];
                let tool = if flush { flush_tool(i % 3, &mut rng) } else { tool(kind, &mut rng) };
                let loose = shifted(&exact, off, &mut rng);
                let loose = if secret { loose } else { honest(&loose) };
                let Ok(want) = boolean(&exact, &tool, op) else {
                    // Not a question of gaps.
                    return Tally::default();
                };
                match boolean(&loose, &tool, op) {
                    Err(e) => {
                        t.refused = 1;
                        if show {
                            println!("{i}: {op:?} kind {kind}: refused, {e}");
                        }
                    }
                    Ok(got) => {
                        let mut d = excess(&exact, &loose, &got, &tool, op, off);
                        if flush {
                            // What lies between two flush faces goes either way.
                            d -= 2.0 * off * mass(&tool).area;
                        }
                        t.worst = d;
                        t.wrong = !(d <= 1e-3) as usize;
                        t.faces = (got.face_count() != want.face_count()) as usize;
                        let bad = check(&got, 1e-6f64.max(4.0 * off));
                        t.invalid = bad.is_err() as usize;
                        if show && (t.wrong + t.invalid + t.faces > 0) {
                            println!(
                                "{i}: {op:?} kind {kind}: off by {d:.3e}, faces {} for {}, {bad:?}",
                                got.face_count(),
                                want.face_count()
                            );
                        }
                    }
                }
                t
            })
            .collect();
        let sum = all.iter().fold(Tally::default(), |a, t| Tally {
            cuts: a.cuts + t.cuts,
            wrong: a.wrong + t.wrong,
            refused: a.refused + t.refused,
            invalid: a.invalid + t.invalid,
            faces: a.faces + t.faces,
            worst: a.worst.max(t.worst),
        });
        println!(
            "{off:>8.0e} {:>6} {:>6} {:>8} {:>8} {:>6} {:>10.3e}   {:.1} s",
            sum.cuts,
            sum.wrong,
            sum.refused,
            sum.invalid,
            sum.faces,
            sum.worst,
            start.elapsed().as_secs_f64()
        );
    }
}
