//! Counts the memory of a body: per face, for what queries keep, and for a clone
//! with a small edit. Run with
//! `cargo run --release -p heartwood --example memory`.
//!
//! The numbers are the bytes that the kernel asks for. The system adds a few
//! bytes to each block, so the number of blocks is printed too.
//!
//! With `-- hold 2 12` it makes the plate twice and then up to 12 times, and
//! waits for a line of input each time, so that another program can look at the
//! memory of the process. `bench/baselines/memory.py` does that.

mod common;

use heartwood::Body;
use heartwood::boolean::subtract_all;
use heartwood::mass::mass;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::{block, cylinder};
use heartwood::query::{closest_many, contains_many, rays_many};
use heartwood::topo::FaceId;
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

struct Counting;

static BYTES: AtomicIsize = AtomicIsize::new(0);
static BLOCKS: AtomicIsize = AtomicIsize::new(0);

// SAFETY: every call goes to the system unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        BYTES.fetch_add(l.size() as isize, Relaxed);
        BLOCKS.fetch_add(1, Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        BYTES.fetch_sub(l.size() as isize, Relaxed);
        BLOCKS.fetch_sub(1, Relaxed);
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        BYTES.fetch_add(n as isize - l.size() as isize, Relaxed);
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The result of some work, with the bytes and blocks that it left behind.
fn held<T>(f: impl FnOnce() -> T) -> (T, isize, isize) {
    let (bytes, blocks) = (BYTES.load(Relaxed), BLOCKS.load(Relaxed));
    let out = f();
    (out, BYTES.load(Relaxed) - bytes, BLOCKS.load(Relaxed) - blocks)
}

fn line(what: &str, bytes: isize, blocks: isize, faces: usize) {
    let each = bytes as f64 / faces as f64;
    println!("{what:<44}{bytes:>12}{each:>12.1}{blocks:>10}");
}

/// The plate of case C4, cut out of a block.
fn cut_plate(n: usize) -> Body {
    let w = 10.0 * n as f64;
    let at = |k: usize| vec3(10.0 * (k / n) as f64 + 5.0, 10.0 * (k % n) as f64 + 5.0, -1.0);
    let tools: Vec<Body> =
        (0..n * n).map(|k| cylinder(&Frame::WORLD.at(at(k)), 3.0, 7.0)).collect();
    subtract_all(&block(&Frame::WORLD, vec3(w, w, 5.0)), &tools).unwrap()
}

/// Makes plates until there are as many as each count says, and waits.
fn hold(counts: impl Iterator<Item = usize>) {
    let mut all = Vec::new();
    for n in counts {
        while all.len() < n {
            all.push(cut_plate(32));
        }
        println!("{n} plates, {} faces each", all[0].face_count());
        std::io::stdin().read_line(&mut String::new()).unwrap();
    }
}

fn main() {
    let mut words = std::env::args().skip(1);
    if words.next().as_deref() == Some("hold") {
        return hold(words.map(|w| w.parse().expect("a number of plates")));
    }
    // Fill the tables and pools that are made once.
    let b = cut_plate(12);
    rays_many(&b, &[(Vec3::ZERO, Vec3::X)]);
    mass(&b);
    drop(b);

    println!("{:<44}{:>12}{:>12}{:>10}", "", "bytes", "per face", "blocks");
    type Make = fn() -> Body;
    let bodies = [
        ("plate32, cut out of a block", (|| cut_plate(32)) as Make),
        ("plate32, made by hand", || common::plate(32)),
        ("bracket2", common::bracket),
    ];
    for (name, make) in bodies {
        let (b, bytes, blocks) = held(make);
        let n = b.face_count();
        println!("{name}: {n} faces, {} edges, {} vertices", b.edge_count(), b.vertex_count());
        line("  the body", bytes, blocks, n);
        let (_, bytes, blocks) = held(|| mass(&b));
        line("  kept by mass properties", bytes, blocks, n);
        let (points, dirs) = common::queries(&b, 100_000);
        let rays: Vec<_> = points.iter().copied().zip(dirs).collect();
        let (_, bytes, blocks) = held(|| drop(contains_many(&b, &points, 1e-7)));
        line("  kept by 100000 points", bytes, blocks, n);
        let (_, bytes, blocks) = held(|| drop(rays_many(&b, &rays)));
        line("  kept by 100000 rays", bytes, blocks, n);
        let (_, bytes, blocks) = held(|| drop(closest_many(&b, &points)));
        line("  kept by 100000 closest points", bytes, blocks, n);

        // The first body stays, so only what the second one does not share counts.
        let (c, bytes, blocks) = held(|| b.clone());
        line("  a clone", bytes, blocks, n);
        drop(c);
        let small = b.faces().map(|f| f.0).nth(n / 2).unwrap_or(FaceId(0));
        let (c, bytes, blocks) = held(|| {
            let mut c = b.clone();
            c.remove_face(small);
            c
        });
        line("  a clone without one face", bytes, blocks, n);
        drop(c);
        let (c, bytes, blocks) = held(|| common::drilled(&b));
        line("  a clone with one more hole", bytes, blocks, n);
        drop(c);
        black_box(b);
    }
}
