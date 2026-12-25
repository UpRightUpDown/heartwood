//! Reads damaged copies of real files: cut off, with numbers swapped, changed or made
//! huge, with bytes flipped, and with parts left out or there twice. None may panic,
//! and none may take much longer than its size explains.
//!
//! `cargo run --release -p heartwood-xt --example damage list.txt [copies] [seed]`
//!
//! Run it with a limit on memory, such as `ulimit -v 4000000`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) % n.max(1) as u64) as usize
    }
}

/// The numbers of a text, as ranges of bytes.
fn numbers(text: &[u8], from: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = from;
    while i < text.len() {
        let start = i;
        while i < text.len() && (text[i].is_ascii_digit() || b".-e".contains(&text[i])) {
            i += 1;
        }
        if i > start {
            out.push((start, i));
        }
        i += 1;
    }
    out
}

const STRANGE: [&[u8]; 14] = [
    b"0",
    b"1",
    b"-1",
    b"2147483647",
    b"999999999999",
    b"1e300",
    b"-1e-300",
    b"1e999",
    b"?",
    b"nan",
    b"32767",
    b"255",
    b"1000000",
    b"--5",
];

fn damage(data: &[u8], r: &mut Random) -> (Vec<u8>, String) {
    let end = b"**END_OF_HEADER";
    let from = data.windows(end.len()).position(|w| w == end).map_or(0, |i| i + 82).min(data.len());
    let mut out = data.to_vec();
    let binary = data[from..].starts_with(b"PS");
    let kind = r.below(6);
    let times = 1 + r.below(4);
    match kind {
        0 => out.truncate(from + r.below(data.len() - from)),
        1 => {
            for _ in 0..times {
                let i = from + r.below(out.len() - from);
                out[i] = r.below(256) as u8;
            }
        }
        2 => {
            let (a, n) = (from + r.below(out.len() - from), r.below(200));
            out.drain(a..(a + n).min(data.len()));
        }
        3 => {
            let (a, n) = (from + r.below(out.len() - from), r.below(400));
            let part = out[a..(a + n).min(data.len())].to_vec();
            out.splice(a..a, part);
        }
        _ if binary => {
            for _ in 0..times {
                let i = from + r.below(out.len() - from - 4);
                let n = [0, 1, 0x7fff, 0xffff, 0x7fffffff, 0xffffffffu32][r.below(6)];
                out[i..i + 4].copy_from_slice(&n.to_be_bytes());
            }
        }
        _ => {
            let list = numbers(data, from);
            let mut change: Vec<usize> = (0..times).map(|_| r.below(list.len())).collect();
            change.sort_unstable();
            change.dedup();
            for i in change.into_iter().rev() {
                let (a, b) = list[i];
                let new = if kind == 4 {
                    let (c, d) = list[r.below(list.len())];
                    data[c..d].to_vec()
                } else {
                    STRANGE[r.below(STRANGE.len())].to_vec()
                };
                out.splice(a..b, new);
            }
        }
    }
    let kinds = ["cut off", "bytes", "left out", "twice", "swapped", "strange"];
    (out, kinds[kind].into())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list = std::fs::read_to_string(&args[0]).expect("a list of paths");
    let copies: usize = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(20);
    let seed: u64 = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(1);
    let files: Vec<&str> =
        list.lines().filter_map(|l| l.split('\t').next()).filter(|l| !l.is_empty()).collect();
    let next = AtomicUsize::new(0);
    // Errors, files with something left out, whole ones, and the slowest.
    let total = Mutex::new((0, 0, 0, Vec::new()));
    std::panic::set_hook(Box::new(|i| eprintln!("{i}")));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = files.get(i / copies) else { return };
                    let Ok(data) = std::fs::read(path) else { continue };
                    let clock = Instant::now();
                    let _ = heartwood_xt::read(&data);
                    let sound = clock.elapsed().as_secs_f64();
                    let mut r = Random(seed.wrapping_mul(1 << 32).wrapping_add(i as u64));
                    let (bad, kind) = damage(&data, &mut r);
                    let clock = Instant::now();
                    let got = catch_unwind(AssertUnwindSafe(|| heartwood_xt::read(&bad)));
                    let time = clock.elapsed().as_secs_f64();
                    let mut t = total.lock().unwrap();
                    match got {
                        Err(_) => {
                            println!("PANIC {path} copy {i} ({kind})");
                            let _ = std::fs::write(format!("target/panic-{i}.xt"), &bad);
                        }
                        Ok(Err(_)) => t.0 += 1,
                        Ok(Ok(x)) if x.is_well() => t.2 += 1,
                        Ok(Ok(_)) => t.1 += 1,
                    }
                    t.3.push((time - sound, time, format!("{path} copy {i} ({kind})")));
                }
            });
        }
    });
    let (refused, partly, whole, mut times) = total.into_inner().unwrap();
    println!("refused {refused}, with something left out {partly}, still whole {whole}");
    times.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (more, time, m) in times.iter().take(4) {
        println!("{time:.2} s, {more:.2} s more than the sound file: {m}");
    }
}
