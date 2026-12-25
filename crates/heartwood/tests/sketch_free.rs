//! Ellipses and free-form curves next to lines and circles that touch them or nearly do,
//! against formulas that share no code with the kernel.
//!
//! Every piece of a sketch has to lie on all curves that it is said to come from. For
//! booleans and offsets of profiles, points say whether they are inside: from formulas for
//! ellipses and circles, and from fine chords for Bézier curves. The areas of a union and
//! an intersection add up to those of both profiles.
//!
//! `HEARTWOOD_SKETCH_SECONDS` makes the run longer and changes the seeds.

use heartwood::math::Frame;
use heartwood::sketch::{Combine, Sketch, combine, offset};
use heartwood::sweep::{Profile, Shape};
use std::f64::consts::TAU;

type P = (f64, f64);

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn half(&mut self, n: u64) -> f64 {
        self.below(n) as f64 * 0.5
    }
    /// Nothing, or a little of any size from 1e-9 to 1e-4.
    fn hair(&mut self) -> f64 {
        if self.below(2) == 0 {
            return 0.0;
        }
        let size = 10f64.powf(-9.0 + 5.0 * self.unit());
        if self.below(2) == 0 { size } else { -size }
    }
}

/// A closed curve that a formula knows.
#[derive(Clone, Debug)]
enum Known {
    /// Middle, half axes.
    Ellipse(P, P),
    Block(P, P),
    /// A line, for sketches only.
    Line(P, P),
    /// Bézier curves of degree three, one after another.
    Loop(Vec<[P; 4]>),
}

fn bezier(c: &[P; 4], t: f64) -> P {
    let s = 1.0 - t;
    let w = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
    let at = |f: fn(&P) -> f64| w.iter().zip(c).map(|(w, p)| w * f(p)).sum();
    (at(|p| p.0), at(|p| p.1))
}

impl Known {
    /// Corners of a chain of chords that is within about 1e-6.
    fn chords(&self) -> Vec<P> {
        match self {
            Known::Ellipse(m, r) => (0..6000)
                .map(|k| (k as f64 / 6000.0 * TAU).sin_cos())
                .map(|(s, c)| (m.0 + r.0 * c, m.1 + r.1 * s))
                .collect(),
            Known::Block(a, b) => vec![*a, (b.0, a.1), *b, (a.0, b.1)],
            Known::Line(a, b) => vec![*a, *b],
            Known::Loop(c) => c
                .iter()
                .flat_map(|c| (0..1500).map(move |k| bezier(c, k as f64 / 1500.0)))
                .collect(),
        }
    }
    /// How far a point is from the curve, for points that are close to it.
    fn off(&self, p: P) -> f64 {
        match self {
            Known::Ellipse(m, r) => {
                let (x, y) = ((p.0 - m.0) / r.0, (p.1 - m.1) / r.1);
                (x * x + y * y - 1.0).abs() / (2.0 * (x / r.0).hypot(y / r.1))
            }
            Known::Line(a, b) => {
                let (d, e) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
                (d.0 * e.1 - d.1 * e.0).abs() / d.0.hypot(d.1)
            }
            _ => distance(&self.chords(), p),
        }
    }
    fn draw(&self, s: &mut Sketch) {
        match self {
            Known::Ellipse(m, r) if r.0 == r.1 => {
                s.circle(*m, r.0);
            }
            Known::Ellipse(m, r) => {
                s.ellipse(*m, *r, 0.0);
            }
            Known::Line(a, b) => {
                s.line(*a, *b);
            }
            _ => unreachable!("sketches have no others"),
        }
    }
    fn profile(&self, place: &Place) -> Option<Profile> {
        let mut d = Profile::on(Frame::WORLD);
        match self {
            Known::Ellipse(m, r) if r.0 == r.1 => d.circle(place.to(*m), r.0),
            Known::Ellipse(m, r) => d.ellipse(place.to(*m), *r, place.angle),
            Known::Block(a, b) => {
                let c = [*a, (b.0, a.1), *b, (a.0, b.1)].map(|p| place.to(p));
                d.polygon(&c)
            }
            Known::Loop(c) => {
                d.move_to(place.to(c[0][0]));
                for c in c {
                    d.bezier_to(&[place.to(c[1]), place.to(c[2]), place.to(c[3])]);
                }
                d.close()
            }
            Known::Line(..) => unreachable!("a line is no profile"),
        };
        d.build().ok()
    }
}

/// How often the chords go around a point.
fn inside(c: &[P], p: P) -> bool {
    let mut turns = 0;
    for (k, &a) in c.iter().enumerate() {
        let b = c[(k + 1) % c.len()];
        if (a.1 > p.1) != (b.1 > p.1) {
            let side = (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
            if b.1 > a.1 && side > 0.0 {
                turns += 1;
            }
            if b.1 < a.1 && side < 0.0 {
                turns -= 1;
            }
        }
    }
    turns != 0
}

fn distance(c: &[P], p: P) -> f64 {
    let mut least = f64::INFINITY;
    for (k, &a) in c.iter().enumerate() {
        let b = c[(k + 1) % c.len()];
        let (d, e) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
        let t = ((d.0 * e.0 + d.1 * e.1) / (d.0 * d.0 + d.1 * d.1)).clamp(0.0, 1.0);
        least = least.min((e.0 - t * d.0).hypot(e.1 - t * d.1));
    }
    least
}

struct Place {
    angle: f64,
    o: P,
}

impl Place {
    fn to(&self, p: P) -> P {
        let (s, c) = self.angle.sin_cos();
        (self.o.0 + p.0 * c - p.1 * s, self.o.1 + p.0 * s + p.1 * c)
    }
}

/// The result as a profile of its own chords, by counting how often they go around.
fn holds(p: &Profile, wires: &[Vec<P>], x: P) -> bool {
    let holes: Vec<bool> = p.wires().map(|w| w.1).collect();
    let mut sum = 0;
    for (w, hole) in wires.iter().zip(holes) {
        if inside(w, x) {
            sum += if hole { -1 } else { 1 };
        }
    }
    sum > 0
}

fn wires(p: &Profile) -> Vec<Vec<P>> {
    let mut all = Vec::new();
    for (segs, _) in p.wires() {
        let mut out = Vec::new();
        for s in segs {
            match &s.shape {
                Shape::Line => out.push((s.a.x, s.a.y)),
                Shape::Arc { c, r, sweep } => {
                    let from = (s.a.y - c.y).atan2(s.a.x - c.x);
                    let n = 1 + (sweep.abs() * 800.0) as usize;
                    out.extend((0..n).map(|k| {
                        let (y, x) = (from + sweep * k as f64 / n as f64).sin_cos();
                        (c.x + r * x, c.y + r * y)
                    }));
                }
                Shape::Ellipse { c, u, a, b, from, sweep } => {
                    let n = 1 + (sweep.abs() * 800.0) as usize;
                    out.extend((0..n).map(|k| {
                        let (y, x) = (from + sweep * k as f64 / n as f64).sin_cos();
                        let (x, y) = (a * x, b * y);
                        (c.x + u.x * x - u.y * y, c.y + u.y * x + u.x * y)
                    }));
                }
                Shape::Spline(c) => {
                    let (t0, t1) = c.domain();
                    out.extend((0..1500).map(|k| {
                        let q = c.eval(t0 + (t1 - t0) * k as f64 / 1500.0);
                        (q.x, q.y)
                    }));
                }
            }
        }
        all.push(out);
    }
    all
}

#[derive(Default)]
struct Count {
    done: usize,
    refused: Vec<(u64, String)>,
    wrong: Vec<(u64, String)>,
}

/// An ellipse, and lines and circles that touch it, all of them moved by a hair.
fn touching(seed: u64, count: &mut Count) {
    let mut dice = Dice(seed << 24);
    let r = (0.5 + dice.half(12), 0.5 + dice.half(12));
    let r = if dice.below(8) == 0 { (r.0 * 1000.0, r.1 * 1000.0) } else { r };
    let mut all = vec![Known::Ellipse((0.0, 0.0), r)];
    for _ in 0..1 + dice.below(4) {
        let (s, c) = match dice.below(3) {
            0 => (dice.below(4) as f64 * 0.25 * TAU).sin_cos(),
            _ => (dice.unit() * TAU).sin_cos(),
        };
        let at = (r.0 * c, r.1 * s);
        // The direction away from the ellipse there.
        let n = (c / r.0, s / r.1);
        let n = (n.0 / n.0.hypot(n.1), n.1 / n.0.hypot(n.1));
        let (h, l) = (dice.hair(), 1.0 + dice.half(20));
        let at = (at.0 + n.0 * h, at.1 + n.1 * h);
        if dice.below(2) == 0 {
            let (tilt, k) = (dice.hair() / l, dice.unit());
            let d = (-n.1 + n.0 * tilt, n.0 + n.1 * tilt);
            let end = |k: f64| (at.0 + d.0 * l * k, at.1 + d.1 * l * k);
            all.push(Known::Line(end(-k), end(1.0 - 0.9 * k)));
        } else {
            let side = if dice.below(2) == 0 { l } else { -l };
            let m = (at.0 + n.0 * side, at.1 + n.1 * side);
            all.push(Known::Ellipse(m, (l, l)));
        }
    }
    let mut s = Sketch::on(Frame::WORLD);
    all.iter().for_each(|k| k.draw(&mut s));
    count.done += 1;
    let regions = match s.regions() {
        Ok(r) => r,
        Err(e) => return count.refused.push((seed, e.to_string())),
    };
    for p in regions.pieces() {
        let s = p.segment;
        let mut places = vec![(s.a.x, s.a.y), (s.b.x, s.b.y)];
        let w = |t: f64| match &s.shape {
            Shape::Line => (s.a.x + (s.b.x - s.a.x) * t, s.a.y + (s.b.y - s.a.y) * t),
            Shape::Arc { c, r, sweep } => {
                let from = (s.a.y - c.y).atan2(s.a.x - c.x);
                let (y, x) = (from + sweep * t).sin_cos();
                (c.x + r * x, c.y + r * y)
            }
            Shape::Ellipse { c, u, a, b, from, sweep } => {
                let (y, x) = (from + sweep * t).sin_cos();
                (c.x + u.x * a * x - u.y * b * y, c.y + u.y * a * x + u.x * b * y)
            }
            Shape::Spline(c) => {
                let (t0, t1) = c.domain();
                let q = c.eval(t0 + (t1 - t0) * t);
                (q.x, q.y)
            }
        };
        places.extend([0.25, 0.5, 0.75].map(w));
        for f in p.from {
            let off = places.iter().map(|&p| all[f.curve as usize].off(p)).fold(0.0, f64::max);
            if off > 7e-7 {
                count.wrong.push((seed, format!("a piece is {off} from curve {}", f.curve)));
                return;
            }
        }
    }
}

/// Two profiles, at least one of them with an ellipse or a free-form side.
fn joined(seed: u64, count: &mut Count) {
    let mut dice = Dice(!seed << 24);
    let mut shape = |free: bool| {
        let m = (dice.half(9) + dice.hair(), dice.half(9) + dice.hair());
        let r = (0.5 + dice.half(6) + dice.hair(), 0.5 + dice.half(6) + dice.hair());
        match dice.below(if free { 2 } else { 4 }) {
            0 => Known::Ellipse(m, r),
            1 => {
                // Corners on the grid, with sides that bulge.
                let c = [(m.0 - r.0, m.1), (m.0, m.1 - r.1), (m.0 + r.0, m.1), (m.0, m.1 + r.1)];
                let k = 0.2 + 0.6 * dice.unit();
                let mut out = Vec::new();
                for i in 0..4 {
                    let (a, b) = (c[i], c[(i + 1) % 4]);
                    let corner = if i % 2 == 0 { (a.0, b.1) } else { (b.0, a.1) };
                    let to = |p: P| (p.0 + (corner.0 - p.0) * k, p.1 + (corner.1 - p.1) * k);
                    out.push([a, to(a), to(b), b]);
                }
                Known::Loop(out)
            }
            2 => Known::Ellipse(m, (r.0, r.0)),
            _ => Known::Block((m.0 - r.0, m.1 - r.1), (m.0 + r.0, m.1 + r.1)),
        }
    };
    let (a, b) = (shape(true), shape(false));
    let place = match dice.below(3) {
        0 => Place { angle: 0.0, o: (0.0, 0.0) },
        1 => Place { angle: TAU * dice.unit(), o: (0.0, 0.0) },
        _ => Place { angle: TAU * dice.unit(), o: (-3e4, 2e5) },
    };
    let (Some(p), Some(q)) = (a.profile(&place), b.profile(&place)) else { return };
    let (ca, cb) = (a.chords(), b.chords());
    count.done += 1;
    let mut areas = [0.0; 3];
    let ways = [Combine::Union, Combine::Intersect, Combine::Subtract];
    let mut results: Vec<(Option<Profile>, Option<f64>)> = Vec::new();
    for (k, how) in ways.into_iter().enumerate() {
        match combine(&p, &q, how) {
            Ok(r) => {
                areas[k] = r.as_ref().map_or(0.0, |r| r.area());
                results.push((r, None));
            }
            Err(e) => return count.refused.push((seed, format!("{how:?}: {e}"))),
        }
    }
    let sum = (areas[0] + areas[1] - p.area() - q.area()).abs();
    let rest = (areas[2] + areas[1] - p.area()).abs();
    if sum.max(rest) > 2e-5 {
        return count.wrong.push((seed, format!("areas {areas:?} of {} {}", p.area(), q.area())));
    }
    let d = [0.25, 0.5, 1.0][dice.below(3) as usize] * if dice.below(2) == 0 { 1.0 } else { -1.0 };
    let d = d + dice.hair();
    match offset(&p, d) {
        Ok(r) => results.push((r, Some(d))),
        Err(e) => return count.refused.push((seed, format!("offset by {d}: {e}"))),
    }
    let seen: Vec<_> = results.iter().map(|r| r.0.as_ref().map(|p| (p, wires(p)))).collect();
    for _ in 0..12 {
        let x = (10.0 * dice.unit() - 3.0, 10.0 * dice.unit() - 3.0);
        let (da, db) = (distance(&ca, x), distance(&cb, x));
        let (ia, ib) = (inside(&ca, x), inside(&cb, x));
        for (k, (r, (_, d))) in seen.iter().zip(&results).enumerate() {
            let (clear, want) = match (d, k) {
                (Some(d), _) if *d > 0.0 => ((da - d).abs().min(da), ia || da < *d),
                (Some(d), _) => ((da + d).abs().min(da), ia && da > -d),
                (None, 0) => (da.min(db), ia || ib),
                (None, 1) => (da.min(db), ia && ib),
                _ => (da.min(db), ia && !ib),
            };
            if clear < 2e-5 {
                continue;
            }
            let got = r.as_ref().is_some_and(|(p, w)| holds(p, w, place.to(x)));
            if got != want {
                return count.wrong.push((seed, format!("{x:?} in result {k}: {got}")));
            }
        }
    }
}

fn run(one: fn(u64, &mut Count), chains: u64) {
    let seconds: Option<u64> =
        std::env::var("HEARTWOOD_SKETCH_SECONDS").ok().and_then(|s| s.parse().ok());
    let from: u64 = std::env::var("HEARTWOOD_SKETCH_FROM").map_or(0, |s| s.parse().unwrap());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
    let start = std::time::Instant::now();
    let mut all = Count::default();
    std::thread::scope(|s| {
        let work = |t: u64| {
            let mut count = Count::default();
            let mut seed = from + t;
            let more = |seed: u64| match seconds {
                Some(limit) => start.elapsed().as_secs() < limit,
                None => seed < from + chains,
            };
            while more(seed) {
                one(seed, &mut count);
                seed += threads;
            }
            count
        };
        let jobs: Vec<_> = (0..threads).map(|t| s.spawn(move || work(t))).collect();
        for c in jobs.into_iter().map(|j| j.join().unwrap()) {
            all.done += c.done;
            all.refused.extend(c.refused);
            all.wrong.extend(c.wrong);
        }
    });
    all.wrong.sort();
    all.refused.sort();
    println!("{} done, {} refused, {} wrong", all.done, all.refused.len(), all.wrong.len());
    println!("{:?}", &all.refused[..all.refused.len().min(12)]);
    assert!(all.wrong.is_empty(), "{:?}", &all.wrong[..all.wrong.len().min(8)]);
    assert!(all.refused.len() * 200 <= all.done, "{:?}", all.refused);
}

#[test]
fn pieces_lie_on_the_curves_that_they_come_from() {
    run(touching, 4000);
}

#[test]
fn booleans_and_offsets_with_free_sides_keep_to_points() {
    run(joined, 800);
}
