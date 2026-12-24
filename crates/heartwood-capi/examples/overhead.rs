//! Times the same calls as overhead.c and python/overhead.py, in Rust alone.

use heartwood::boolean::union;
use heartwood::math::Frame;
use heartwood::math::vec::vec3;
use heartwood::primitives::block;
use std::hint::black_box;
use std::time::Instant;

/// The fastest of many rounds, which is the one that nothing disturbed.
fn measure<T>(name: &str, calls: u32, f: impl Fn() -> T) {
    let round = || {
        let start = Instant::now();
        (0..calls).for_each(|_| drop(black_box(f())));
        start.elapsed() / calls
    };
    let best = (0..200).map(|_| round()).min().unwrap();
    println!("{name:<10} {:9.3} us", 1e6 * best.as_secs_f64());
}

fn main() {
    let a = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
    let b = block(&Frame::WORLD.at(vec3(1.0, 1.0, 1.0)), vec3(2.0, 2.0, 2.0));
    measure("counts", 10_000, || black_box(&a).face_count());
    measure("copy", 10_000, || a.clone());
    measure("union", 100, || union(&a, &b).unwrap());
}
