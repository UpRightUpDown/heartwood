//! Offsets and booleans of lines and arcs with Cavalier Contours, on the inputs that the
//! example `bench_sketch` writes. It offers round corners only.
//!
//! `cargo run --release --manifest-path bench/sketch/cavalier/Cargo.toml -- DIR`

use cavalier_contours::polyline::{BooleanOp, PlineSource, PlineSourceMut, Polyline};
use cavalier_contours::shape_algorithms::{Shape, ShapeOffsetOptions};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Counted;
static NOW: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        MOST.fetch_max(NOW.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW.fetch_sub(l.size(), Relaxed);
        System.dealloc(p, l)
    }
}
#[global_allocator]
static COUNTED: Counted = Counted;

const DISTANCES: [(&str, &[f64]); 4] = [
    ("ring-1000", &[1.0, 5.0, -1.0, -5.0]),
    ("ring-10000", &[1.0, -1.0, -5.0]),
    ("plate-400-holes", &[0.5, -0.5, -1.45]),
    ("gear-120", &[0.3, 2.0, -0.3, -2.0]),
];

/// The wires of a file. `None` when one has a spline.
fn read(path: &str) -> Option<Vec<Polyline<f64>>> {
    let mut out: Vec<Polyline<f64>> = Vec::new();
    for line in std::fs::read_to_string(path).ok()?.lines() {
        let mut words = line.split(' ');
        let kind = words.next()?;
        let v: Vec<f64> = words.map(|w| w.parse().unwrap()).collect();
        match kind {
            "W" => out.push(Polyline::new_closed()),
            "L" => out.last_mut()?.add(v[0], v[1], 0.0),
            "C" => {
                // Holes run clockwise, and only the first wire is none.
                let b = if out.len() > 1 { -1.0 } else { 1.0 };
                out.last_mut()?.add(v[0] + v[2], v[1], b);
                out.last_mut()?.add(v[0] - v[2], v[1], b);
            }
            "A" => {
                // The bulge is the height of the arc over half its chord, positive to
                // the left turn.
                let (a, m, b) = ((v[0], v[1]), (v[2], v[3]), (v[4], v[5]));
                let (d, e) = ((b.0 - a.0, b.1 - a.1), (m.0 - a.0, m.1 - a.1));
                let l = d.0.hypot(d.1);
                let h = (e.0 * d.1 - e.1 * d.0) / l;
                out.last_mut()?.add(a.0, a.1, 2.0 * h / l);
            }
            _ => return None,
        }
    }
    Some(out)
}

fn best<T>(mut f: impl FnMut() -> T) -> (f64, T, usize) {
    let start = Instant::now();
    let mut least = f64::INFINITY;
    loop {
        let before = NOW.load(Relaxed);
        MOST.store(before, Relaxed);
        let t = Instant::now();
        let out = f();
        least = least.min(t.elapsed().as_secs_f64() * 1e3);
        let kb = (MOST.load(Relaxed) - before) / 1024;
        if start.elapsed().as_millis() > 500 {
            return (least, out, kb);
        }
    }
}

fn main() {
    let dir = std::env::args().nth(1).expect("the directory with the inputs");
    println!("case\tdistance\tms\twires\tarea\tkB");
    for (name, distances) in DISTANCES {
        let Some(wires) = read(&format!("{dir}/{name}.profile")) else { continue };
        for &d in distances {
            // To the left is inwards for it. With holes it takes a shape.
            let one = wires.len() == 1;
            let (ms, (count, area), kb) = best(|| {
                if one {
                    let out = wires[0].parallel_offset(-d);
                    (out.len(), out.iter().map(|p| p.area()).sum::<f64>())
                } else {
                    let s = Shape::from_plines(wires.iter().cloned());
                    let o = s.parallel_offset(-d, &ShapeOffsetOptions::new());
                    let all = o.ccw_plines.iter().chain(&o.cw_plines);
                    (o.ccw_plines.len() + o.cw_plines.len(), all.map(|p| p.polyline.area()).sum())
                }
            });
            println!("{name}\t{d}\t{ms:.3}\t{count}\t{area:.9}\t{kb}");
        }
    }
    println!("case\toperation\tms\twires\tarea\tkB");
    for name in ["two-rings-1000", "two-rings-10000", "two-gears-120"] {
        let Some(wires) = read(&format!("{dir}/{name}.pair")) else { continue };
        let mut moved = wires[0].clone();
        moved.translate_mut(3.1, 2.3);
        for (kind, how) in [("union", BooleanOp::Or), ("intersection", BooleanOp::And)] {
            let (ms, r, kb) = best(|| wires[0].boolean(&moved, how));
            let area: f64 = r.pos_plines.iter().map(|p| p.pline.area()).sum();
            let holes: f64 = r.neg_plines.iter().map(|p| p.pline.area().abs()).sum();
            let count = r.pos_plines.len() + r.neg_plines.len();
            println!("{name}\t{kind}\t{ms:.3}\t{count}\t{:.9}\t{kb}", area - holes);
        }
    }
}
