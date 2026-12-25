//! Times for finding the regions of a sketch and for offsets in the plane.
//!
//! `cargo run --release -p heartwood --example bench_sketch -- DIR [NAME...]` writes
//! the input of every case into DIR, where `bench/sketch/run.py` reads it to do the
//! same with OpenCASCADE and Clipper2, and prints one line for each case.

use heartwood::audit::Rng;
use heartwood::math::vec::vec2;
use heartwood::math::{Frame, Vec2, sin_cos};
use heartwood::sketch::{Combine, Corners, OffsetOptions, Sketch, combine, offset_with};
use heartwood::sweep::{Profile, Shape};
use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::TAU;
use std::fmt::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

/// Counts the memory in use and the most that there was.
struct Counted;
static NOW: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

// SAFETY: all calls go to the allocator of the system.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        MOST.fetch_max(NOW.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        // SAFETY: as asked of the caller.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW.fetch_sub(l.size(), Relaxed);
        // SAFETY: as asked of the caller.
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static COUNTED: Counted = Counted;

/// The most memory that `f` needs, in kilobytes.
fn memory<T>(f: impl FnOnce() -> T) -> usize {
    let before = NOW.load(Relaxed);
    MOST.store(before, Relaxed);
    drop(f());
    (MOST.load(Relaxed) - before) / 1024
}

/// A sketch, and the same as text: `L x y x y`, `A` with a third point in the middle,
/// `C x y r` and `B` with the four points of a Bézier curve.
struct Both {
    sketch: Sketch,
    text: String,
}

impl Both {
    fn new() -> Both {
        Both { sketch: Sketch::on(Frame::WORLD), text: String::new() }
    }
    fn write(&mut self, kind: char, p: &[Vec2]) {
        self.text.push(kind);
        for p in p {
            write!(self.text, " {:?} {:?}", p.x, p.y).unwrap();
        }
        self.text.push('\n');
    }
    fn line(&mut self, a: Vec2, b: Vec2) {
        self.sketch.line(a, b);
        self.write('L', &[a, b]);
    }
    fn arc(&mut self, a: Vec2, m: Vec2, b: Vec2) {
        self.sketch.arc_through(a, m, b);
        self.write('A', &[a, m, b]);
    }
    fn circle(&mut self, c: Vec2, r: f64) {
        self.sketch.circle(c, r);
        writeln!(self.text, "C {:?} {:?} {r:?}", c.x, c.y).unwrap();
    }
    fn bezier(&mut self, p: &[Vec2; 4]) {
        self.sketch.bezier(p);
        self.write('B', p);
    }
    fn ring(&mut self, p: &[Vec2]) {
        for k in 0..p.len() {
            self.line(p[k], p[(k + 1) % p.len()]);
        }
    }
}

fn sketches() -> Vec<(&'static str, Both)> {
    let mut rng = Rng::new(7);
    let mut all = Vec::new();
    // 70 by 70 lines across each other.
    let mut s = Both::new();
    for k in 0..70 {
        let t = k as f64 * 1.37;
        s.line(vec2(-1.0, t), vec2(100.0, t));
        s.line(vec2(t, -1.0), vec2(t, 100.0));
    }
    all.push(("grid-70x70", s));
    let mut s = Both::new();
    s.ring(&wavy(10_000));
    all.push(("one-ring-10000", s));
    let mut s = Both::new();
    for k in 0..2500 {
        let (x, y) = ((k % 50) as f64 * 3.0, (k / 50) as f64 * 3.0);
        s.ring(&[vec2(x, y), vec2(x + 2.0, y), vec2(x + 2.0, y + 1.0), vec2(x, y + 1.0)]);
    }
    all.push(("2500-rectangles", s));
    // Each short line crosses about two others.
    for (name, n, l) in [("random-lines-1000", 1000, 6.0), ("random-lines-10000", 10_000, 2.0)] {
        let mut s = Both::new();
        for _ in 0..n {
            let a = vec2(rng.unit() * 100.0, rng.unit() * 100.0);
            let (sn, cs) = sin_cos(rng.unit() * TAU);
            s.line(a, a + vec2(cs, sn) * l);
        }
        all.push((name, s));
    }
    let mut s = Both::new();
    for _ in 0..1000 {
        let c = vec2(rng.unit() * 100.0, rng.unit() * 100.0);
        s.circle(c, 0.5 + 2.0 * rng.unit());
    }
    all.push(("random-circles-1000", s));
    // Slots with round ends, as a person draws a plate.
    let mut s = Both::new();
    for k in 0..625 {
        let (x, y) = ((k % 25) as f64 * 5.0, (k / 25) as f64 * 5.0);
        let p = |a: f64, b: f64| vec2(x + a, y + b);
        s.line(p(1.0, 0.0), p(3.0, 0.0));
        s.arc(p(3.0, 0.0), p(4.0, 1.0), p(3.0, 2.0));
        s.line(p(3.0, 2.0), p(1.0, 2.0));
        s.arc(p(1.0, 2.0), p(0.0, 1.0), p(1.0, 0.0));
        s.circle(p(1.0, 1.0), 0.4);
    }
    all.push(("625-slots-with-holes", s));
    let mut s = Both::new();
    for _ in 0..200 {
        let a = vec2(rng.unit() * 100.0, rng.unit() * 100.0);
        let mut p = || a + vec2(rng.unit() * 24.0 - 12.0, rng.unit() * 24.0 - 12.0);
        s.bezier(&[p(), p(), p(), p()]);
    }
    all.push(("random-splines-200", s));
    all
}

/// A closed wavy line around the origin.
fn wavy(n: usize) -> Vec<Vec2> {
    let at = |k: usize| {
        let a = TAU * k as f64 / n as f64;
        let r = 50.0 + 8.0 * sin_cos(23.0 * a).0 + 3.0 * sin_cos(7.0 * a).1;
        let (s, c) = sin_cos(a);
        vec2(r * c, r * s)
    };
    (0..n).map(at).collect()
}

/// Profiles with the distances that their boundaries are moved by.
fn profiles() -> Vec<(&'static str, Profile, Vec<f64>)> {
    let on = || Profile::on(Frame::WORLD);
    let mut all = Vec::new();
    all.push(("ring-1000", on().polygon(&wavy(1000)).build().unwrap(), vec![1.0, 5.0, -1.0, -5.0]));
    all.push(("ring-10000", on().polygon(&wavy(10_000)).build().unwrap(), vec![1.0, -1.0, -5.0]));
    let mut d = on();
    d.rectangle((0.0, 0.0), (100.0, 100.0));
    for k in 0..400 {
        d.circle(((k % 20) as f64 * 5.0 + 2.5, (k / 20) as f64 * 5.0 + 2.5), 1.0);
    }
    all.push(("plate-400-holes", d.build().unwrap(), vec![0.5, -0.5, -1.45]));
    // A gear with round tips and roots.
    let mut d = on();
    let n = 120;
    let at = |k: f64, r: f64| {
        let (s, c) = sin_cos(TAU * k / n as f64);
        vec2(r * c, r * s)
    };
    d.move_to(at(0.0, 60.0));
    for k in 0..n {
        let k = k as f64;
        d.arc_through(at(k + 0.15, 60.0), at(k + 0.3, 60.0)).line_to(at(k + 0.4, 55.0));
        d.arc_through(at(k + 0.65, 55.0), at(k + 0.9, 55.0)).line_to(at(k + 1.0, 60.0));
    }
    d.close();
    all.push(("gear-120", d.build().unwrap(), vec![0.3, 2.0, -0.3, -2.0]));
    let mut d = on();
    let p = wavy(161);
    d.move_to(p[0]);
    for k in 0..40 {
        d.bezier_to(&[p[4 * k + 1], p[4 * k + 2], p[4 * k + 4]]);
    }
    d.close();
    all.push(("40-splines", d.build().unwrap(), vec![1.0, -1.0]));
    all
}

/// Pairs of profiles for booleans.
fn pairs() -> Vec<(&'static str, Profile, Profile)> {
    let find = |name: &str| profiles().into_iter().find(|p| p.0 == name).unwrap().1;
    let shifted = |p: &Profile, by: (f64, f64)| {
        let mut f = Frame::WORLD;
        (f.o.x, f.o.y) = by;
        p.placed(f)
    };
    let one = |name: &str, by: (f64, f64)| {
        let p = find(name);
        let q = shifted(&p, by);
        (p, q)
    };
    let (a, b) = one("ring-1000", (3.1, 2.3));
    let (c, d) = one("ring-10000", (3.1, 2.3));
    let (e, f) = one("gear-120", (3.1, 2.3));
    vec![("two-rings-1000", a, b), ("two-rings-10000", c, d), ("two-gears-120", e, f)]
}

fn text(p: &Profile) -> String {
    let mut b = Both::new();
    for (segs, _) in p.wires() {
        b.text.push_str("W\n");
        for s in segs {
            match &s.shape {
                Shape::Line => b.write('L', &[s.a, s.b]),
                Shape::Arc { c, r, sweep } if s.a == s.b => {
                    let _ = sweep;
                    writeln!(b.text, "C {:?} {:?} {r:?}", c.x, c.y).unwrap();
                }
                Shape::Arc { c, sweep, .. } => {
                    let (sn, cs) = sin_cos(0.5 * sweep);
                    let d = s.a - *c;
                    b.write('A', &[s.a, *c + d * cs + vec2(-d.y, d.x) * sn, s.b]);
                }
                Shape::Spline(c) => {
                    let p: Vec<Vec2> =
                        c.control_points().iter().map(|h| vec2(h[0] / h[3], h[1] / h[3])).collect();
                    b.write('B', &p);
                }
                Shape::Ellipse { .. } => unreachable!("no case has one"),
            }
        }
    }
    b.text
}

/// The shortest time in milliseconds of some runs in half a second.
fn best<T>(mut f: impl FnMut() -> T) -> (f64, T) {
    let start = Instant::now();
    let mut least = f64::INFINITY;
    loop {
        let t = Instant::now();
        let out = f();
        least = least.min(t.elapsed().as_secs_f64() * 1e3);
        if start.elapsed().as_millis() > 500 {
            return (least, out);
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("a directory for the inputs");
    let names: Vec<String> = args.collect();
    let wanted = |n: &str| names.is_empty() || names.iter().any(|x| n.contains(x.as_str()));
    println!("case\tms\tms with profiles\tregions\tarea");
    for (name, b) in sketches().into_iter().filter(|x| wanted(x.0)) {
        std::fs::write(format!("{dir}/{name}.sketch"), &b.text).unwrap();
        let (ms, r) = best(|| b.sketch.regions().unwrap());
        let (all, area) = best(|| {
            let r = b.sketch.regions().unwrap();
            (0..r.len()).map(|i| r.profile(i).unwrap().area()).sum::<f64>()
        });
        println!("{name}\t{ms:.3}\t{all:.3}\t{}\t{area:.9}", r.len());
    }
    println!("case\tdistance\tcorners\tms\twires\tarea\tkB");
    for (name, p, distances) in profiles().into_iter().filter(|x| wanted(x.0)) {
        std::fs::write(format!("{dir}/{name}.profile"), text(&p)).unwrap();
        for d in distances {
            for (kind, corners) in
                [("round", Corners::Round), ("sharp", Corners::Sharp { limit: 10.0 })]
            {
                let options = OffsetOptions { corners, ..OffsetOptions::default() };
                let (ms, q) = best(|| offset_with(&p, d, &options).unwrap());
                let (wires, area) = q.map_or((0, 0.0), |q| (q.wires().count(), q.area()));
                let kb = memory(|| offset_with(&p, d, &options).unwrap());
                println!("{name}\t{d}\t{kind}\t{ms:.3}\t{wires}\t{area:.9}\t{kb}");
            }
        }
    }
    println!("case\toperation\tms\twires\tarea\tkB");
    for (name, p, q) in pairs().into_iter().filter(|x| wanted(x.0)) {
        // The second one is the first one, moved by (3.1, 2.3).
        std::fs::write(format!("{dir}/{name}.pair"), text(&p)).unwrap();
        for (kind, how) in [("union", Combine::Union), ("intersection", Combine::Intersect)] {
            let (ms, r) = best(|| combine(&p, &q, how).unwrap());
            let (wires, area) = r.map_or((0, 0.0), |r| (r.wires().count(), r.area()));
            let kb = memory(|| combine(&p, &q, how).unwrap());
            println!("{name}\t{kind}\t{ms:.3}\t{wires}\t{area:.9}\t{kb}");
        }
    }
}
