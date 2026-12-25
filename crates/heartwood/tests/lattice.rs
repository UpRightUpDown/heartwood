//! Chains of booleans on solids with their corners on a lattice.
//!
//! In such parts faces, edges and corners meet in special places all the time,
//! as they do in real designs. Every volume is known without the kernel: from
//! counting small tetrahedra, or from integrals over slices when there are
//! rods.

use heartwood::audit::{Rng, audit_body};
use heartwood::boolean::{Op, boolean, union_all};
use heartwood::mass::volume;
use heartwood::math::{Frame, Transform, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use heartwood::topo::{Body, check};
use rayon::prelude::*;
use std::f64::consts::FRAC_PI_2;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The lattice has the points 0 to `N` in each direction.
const N: i32 = 6;

#[derive(Clone)]
enum Base {
    /// Convex, counter-clockwise.
    Polygon(Vec<(i32, i32)>),
    /// Centre and radius.
    Disc(i32, i32, i32),
}

/// A prism or rod along an axis, from `lo` to `hi`, and what is done with it.
#[derive(Clone)]
struct Step {
    op: Op,
    axis: usize,
    lo: i32,
    hi: i32,
    base: Base,
}

/// Two bodies, each made step by step, and what is done with the two.
#[derive(Clone)]
struct Case {
    a: Vec<Step>,
    b: Vec<Step>,
    op: Op,
    /// Number of the position and size, see [`place`].
    place: usize,
}

/// Turns, distances from the origin and sizes in which every case has to work.
fn place(k: usize) -> Transform {
    let turn = Transform::rotate(vec3(1.0, 2.0, 0.5), vec3(0.3, -0.5, 0.8).unit(), 0.777);
    let go = |x: f64| Transform::translate(vec3(x, -0.7 * x, 0.4 * x));
    let size = |s: f64| Transform::scale(Vec3::ZERO, s);
    match k {
        0 => go(0.0),
        1 => turn,
        2 => go(1e4).after(&turn),
        3 => go(1e5).after(&turn),
        4 => go(1e6).after(&turn),
        5 => size(1e-3),
        6 => turn.after(&size(1e-3)),
        7 => turn.after(&size(1e4)),
        8 => go(1e6).after(&size(1e4)),
        9 => go(1e4).after(&turn.after(&size(1e-3))),
        _ => size(0.5),
    }
}
const PLACES: u64 = 11;

fn sign(op: Op) -> char {
    match op {
        Op::Union => '+',
        Op::Subtract => '-',
        Op::Intersect => '*',
    }
}
fn from_sign(c: &str) -> Op {
    match c {
        "+" => Op::Union,
        "-" => Op::Subtract,
        _ => Op::Intersect,
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} {} {} {}", sign(self.op), ["x", "y", "z"][self.axis], self.lo, self.hi)?;
        match &self.base {
            Base::Polygon(p) => p.iter().try_for_each(|p| write!(f, " {},{}", p.0, p.1)),
            Base::Disc(x, y, r) => write!(f, " disc {x} {y} {r}"),
        }
    }
}

/// The same text that [`Case::read`] takes.
impl fmt::Display for Case {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let list = |l: &[Step]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>().join("; ");
        write!(f, "{} | {} | {} | {}", self.place, list(&self.a), sign(self.op), list(&self.b))
    }
}

impl Case {
    fn read(text: &str) -> Case {
        let step = |s: &str| {
            let w: Vec<&str> = s.split_whitespace().collect();
            let int = |s: &str| s.parse::<i32>().unwrap();
            let base = if w[4] == "disc" {
                Base::Disc(int(w[5]), int(w[6]), int(w[7]))
            } else {
                let point = |p: &&str| p.split_once(',').map(|(x, y)| (int(x), int(y))).unwrap();
                Base::Polygon(w[4..].iter().map(point).collect())
            };
            let axis = ["x", "y", "z"].iter().position(|a| *a == w[1]).unwrap();
            Step { op: from_sign(w[0]), axis, lo: int(w[2]), hi: int(w[3]), base }
        };
        let list = |s: &str| s.split(';').filter(|s| !s.trim().is_empty()).map(step).collect();
        let p: Vec<&str> = text.split('|').map(str::trim).collect();
        Case { place: p[0].parse().unwrap(), a: list(p[1]), op: from_sign(p[2]), b: list(p[3]) }
    }

    fn random(seed: u64) -> Case {
        let r = &mut Rng::new(seed);
        fn int(r: &mut Rng, lo: i32, hi: i32) -> i32 {
            lo + (r.next_u64() % (hi - lo + 1) as u64) as i32
        }
        fn step(r: &mut Rng, kind: u64) -> Step {
            let op = [Op::Union, Op::Union, Op::Subtract, Op::Subtract, Op::Intersect];
            let op = op[int(r, 0, 4) as usize];
            let axis = if kind == 0 { int(r, 0, 2) as usize } else { 2 };
            let lo = int(r, 0, N - 1);
            let hi = int(r, lo + 1, N);
            let base = match int(r, 0, 5) {
                0..=3 if kind == 1 => {
                    let r0 = int(r, 1, 2);
                    Base::Disc(int(r, r0, N - r0), int(r, r0, N - r0), r0)
                }
                0..=2 => {
                    let (x0, y0) = (int(r, 0, N - 1), int(r, 0, N - 1));
                    let (x1, y1) = (int(r, x0 + 1, N), int(r, y0 + 1, N));
                    Base::Polygon(vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
                }
                3 | 4 => {
                    let l = int(r, 1, N - 1);
                    let (x, y) = (int(r, 0, N - l), int(r, 0, N - l));
                    let c = [(x, y), (x + l, y), (x + l, y + l), (x, y + l)];
                    let gone = int(r, 0, 3) as usize;
                    Base::Polygon((0..4).filter(|&i| i != gone).map(|i| c[i]).collect())
                }
                _ => {
                    let l = int(r, 1, N / 2);
                    let (x, y) = (int(r, l, N - l), int(r, l, N - l));
                    Base::Polygon(vec![(x - l, y), (x, y - l), (x + l, y), (x, y + l)])
                }
            };
            Step { op, axis, lo, hi, base }
        }
        let kind = seed % 4;
        let mut list = |n: i32| (0..n).map(|_| step(r, kind)).collect::<Vec<_>>();
        let (a, b) = (list(1 + (seed / 4 % 5) as i32), list(1 + (seed / 20 % 5) as i32));
        let op = [Op::Union, Op::Subtract, Op::Intersect][int(r, 0, 2) as usize];
        Case { a, b, op, place: (r.next_u64() % PLACES) as usize }
    }

    fn has_discs(&self) -> bool {
        self.a.iter().chain(&self.b).any(|s| matches!(s.base, Base::Disc(..)))
    }

    /// Whether a point is in the result of the first `i` steps of `a` and the
    /// first `j` of `b`, and after `op` if that is given.
    fn holds(&self, i: usize, j: usize, op: Op, p: [f64; 3]) -> bool {
        let run = |l: &[Step]| {
            l.iter().enumerate().fold(false, |inside, (k, s)| {
                if k == 0 { s.holds(p) } else { s.op.keeps(inside, s.holds(p)) }
            })
        };
        op.keeps(run(&self.a[..i]), run(&self.b[..j]))
    }

    /// The exact volume of the same.
    fn volume(&self, i: usize, j: usize, op: Op) -> f64 {
        if self.has_discs() {
            return self.volume_of_slices(i, j, op);
        }
        // The planes of all faces cut each cube of the lattice in the same way
        // into 48 equal tetrahedra. These are the middles of six of them; the
        // others are their mirror images.
        let mut count = 0;
        for c in 0..(N * N * N) {
            let cube = [c % N, c / N % N, c / N / N].map(f64::from);
            for k in [[1, 2, 3], [1, 3, 2], [2, 1, 3], [2, 3, 1], [3, 1, 2], [3, 2, 1]] {
                for m in 0..8 {
                    let p = [0, 1, 2].map(|d| {
                        let x = k[d] as f64 / 8.0;
                        cube[d] + if m >> d & 1 == 0 { x } else { 1.0 - x }
                    });
                    count += self.holds(i, j, op, p) as u32;
                }
            }
        }
        count as f64 / 48.0
    }

    /// For prisms and rods along z.
    fn volume_of_slices(&self, i: usize, j: usize, op: Op) -> f64 {
        let steps = || self.a[..i].iter().chain(&self.b[..j]);
        // Lines and circles of all outlines, and where any two of them meet.
        let mut lines: Vec<[(f64, f64); 2]> = Vec::new();
        let mut rings: Vec<(f64, f64, f64)> = Vec::new();
        for s in steps() {
            match &s.base {
                Base::Disc(x, y, r) => rings.push((*x as f64, *y as f64, *r as f64)),
                Base::Polygon(p) => {
                    let at = |k: usize| (p[k % p.len()].0 as f64, p[k % p.len()].1 as f64);
                    lines.extend((0..p.len()).map(|k| [at(k), at(k + 1)]));
                }
            }
        }
        let mut stops: Vec<f64> = (0..=2 * N).map(|x| 0.5 * x as f64).collect();
        for (k, a) in rings.iter().enumerate() {
            for b in &rings[..k] {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let d2 = dx * dx + dy * dy;
                if d2 > 0.0 {
                    let t = 0.5 + (a.2 * a.2 - b.2 * b.2) / (2.0 * d2);
                    let h = (a.2 * a.2 / d2 - t * t).max(0.0).sqrt();
                    stops.extend([a.0 + t * dx - h * dy, a.0 + t * dx + h * dy]);
                }
            }
            for [p, q] in &lines {
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                let d2 = dx * dx + dy * dy;
                let t = ((a.0 - p.0) * dx + (a.1 - p.1) * dy) / d2;
                let off = (a.0 - p.0) * dy - (a.1 - p.1) * dx;
                let h = (a.2 * a.2 / d2 - off * off / (d2 * d2)).max(0.0).sqrt();
                stops.extend([p.0 + (t - h) * dx, p.0 + (t + h) * dx]);
            }
        }
        stops.retain(|x| (0.0..=N as f64).contains(x));
        stops.sort_by(f64::total_cmp);
        let mut sum = 0.0;
        for z in 0..N {
            let z = z as f64 + 0.5;
            // How much of the line at `x` is inside.
            let width = |x: f64| {
                let mut ys: Vec<f64> = steps().filter_map(|s| s.span(x)).flatten().collect();
                ys.sort_by(f64::total_cmp);
                let inside = |w: &&[f64]| self.holds(i, j, op, [x, 0.5 * (w[0] + w[1]), z]);
                ys.windows(2).filter(inside).map(|w| w[1] - w[0]).sum::<f64>()
            };
            for w in stops.windows(2).filter(|w| w[1] - w[0] > 1e-9) {
                let (m, h) = (0.5 * (w[0] + w[1]), 0.5 * (w[1] - w[0]));
                // The steps get ever smaller towards the ends, where `width` can
                // start like a square root.
                for k in -34..=34 {
                    let t = 0.1 * k as f64;
                    let u = FRAC_PI_2 * t.sinh();
                    let dx = 0.1 * FRAC_PI_2 * t.cosh() / u.cosh().powi(2);
                    sum += h * dx * width(m + h * u.tanh());
                }
            }
        }
        sum
    }

    /// Makes the bodies and says what is wrong with them, if anything.
    fn run(&self) -> Result<(), String> {
        let go = AssertUnwindSafe(|| self.run_steps());
        catch_unwind(go).unwrap_or_else(|e| {
            let text = e.downcast_ref::<String>().cloned();
            Err(format!("panic: {}", text.unwrap_or_else(|| "?".into())))
        })
    }

    fn run_steps(&self) -> Result<(), String> {
        let t = place(self.place);
        let far = matches!(self.place, 3 | 4 | 8 | 9);
        let test = |what: &str, x: &Body, y: &Body, op: Op, want: f64| {
            let c = boolean(x, y, op).map_err(|e| format!("refused: {what}: {e}"))?;
            let v = if c.is_empty() { 0.0 } else { volume(&c) } / (t.scale * t.scale * t.scale);
            if (v - want).abs() > if far { 1e-5 } else { 1e-9 } * (1.0 + want) {
                return Err(format!("volume: {what}: {v} and not {want}"));
            }
            check(&c, 1e-7).map_err(|e| format!("check: {what}: {e}"))?;
            Ok(c)
        };
        let make = |name: &str, l: &[Step], upto: &dyn Fn(usize) -> f64| {
            l.iter().enumerate().try_fold(Body::new(), |b, (k, s)| {
                let op = if k == 0 { Op::Union } else { s.op };
                test(&format!("{name}{k}"), &b, &s.body(&t), op, upto(k + 1))
            })
        };
        let (n, m) = (self.a.len(), self.b.len());
        let a = make("a", &self.a, &|k| self.volume(k, 0, Op::Union))?;
        let b = make("b", &self.b, &|k| self.volume(0, k, Op::Union))?;
        let want = self.volume(n, m, self.op);
        let c = test("both", &a, &b, self.op, want)?;
        if !far {
            audit_body(&c).map_err(|e| format!("audit: {e}"))?;
        }
        if self.op != Op::Subtract {
            let d = test("swapped", &b, &a, self.op, want)?;
            let parts = |x: &Body| [x.face_count(), x.edge_count(), x.vertex_count()];
            if parts(&c) != parts(&d) {
                return Err(format!("order: {:?} parts and swapped {:?}", parts(&c), parts(&d)));
            }
        }
        Ok(())
    }

    /// Leaves out steps as long as the case fails in the same way.
    fn shrink(mut self) -> Case {
        let kind = |c: &Case| c.run().err().map(|e| e.split(':').next().unwrap().to_string());
        let Some(want) = kind(&self) else { return self };
        loop {
            let n = self.a.len();
            let without = (0..n + self.b.len()).map(|i| {
                let mut c = self.clone();
                if i < n {
                    c.a.remove(i)
                } else {
                    c.b.remove(i - n)
                };
                c
            });
            let still = (self.place != 0).then(|| Case { place: 0, ..self.clone() });
            match without.chain(still).find(|c| kind(c).as_ref() == Some(&want)) {
                Some(c) => self = c,
                None => return self,
            }
        }
    }
}

impl Step {
    fn body(&self, t: &Transform) -> Body {
        let dirs = [Vec3::X, Vec3::Y, Vec3::Z];
        let (z, x) = (dirs[self.axis], dirs[(self.axis + 1) % 3]);
        let h = (self.hi - self.lo) as f64;
        let at = |o: Vec3| Frame::from_zx(t.point(o + z * self.lo as f64), t.dir(z), t.dir(x));
        match &self.base {
            Base::Polygon(p) => {
                let p = p.iter().map(|p| vec2(p.0 as f64, p.1 as f64) * t.scale);
                prism(&at(Vec3::ZERO), &p.collect::<Vec<_>>(), h * t.scale)
            }
            Base::Disc(u, v, r) => {
                let y = dirs[(self.axis + 2) % 3];
                let o = x * *u as f64 + y * *v as f64;
                cylinder(&at(o), *r as f64 * t.scale, h * t.scale)
            }
        }
    }

    fn holds(&self, p: [f64; 3]) -> bool {
        let (x, y, z) = (p[(self.axis + 1) % 3], p[(self.axis + 2) % 3], p[self.axis]);
        let left = |a: (i32, i32), b: (i32, i32)| {
            let (dx, dy) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
            dx * (y - a.1 as f64) > dy * (x - a.0 as f64)
        };
        z > self.lo as f64
            && z < self.hi as f64
            && match &self.base {
                Base::Polygon(p) => (0..p.len()).all(|i| left(p[i], p[(i + 1) % p.len()])),
                Base::Disc(u, v, r) => {
                    let (dx, dy) = (x - *u as f64, y - *v as f64);
                    dx * dx + dy * dy < (r * r) as f64
                }
            }
    }

    /// Where the line at `x` enters and leaves the outline.
    fn span(&self, x: f64) -> Option<[f64; 2]> {
        match &self.base {
            Base::Disc(u, v, r) => {
                let d = x - *u as f64;
                let h = ((r * r) as f64 - d * d).sqrt();
                (h > 0.0).then_some([*v as f64 - h, *v as f64 + h])
            }
            Base::Polygon(p) => {
                let mut y = Vec::new();
                for i in 0..p.len() {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    let (ax, bx) = (a.0 as f64, b.0 as f64);
                    if (ax > x) != (bx > x) {
                        y.push(a.1 as f64 + (x - ax) / (bx - ax) * (b.1 - a.1) as f64);
                    }
                }
                (y.len() == 2).then(|| [y[0].min(y[1]), y[0].max(y[1])])
            }
        }
    }
}

/// Runs the cases with these numbers. Returns those that fail, each cut down to
/// the steps that matter.
fn failures(seeds: std::ops::Range<u64>) -> Vec<String> {
    let say = |seed: u64| {
        let c = Case::random(seed);
        c.run().err().map(|e| {
            let small = c.shrink();
            format!("{seed}: {e}\n    \"{small}\" -> {}", small.run().unwrap_err())
        })
    };
    seeds.into_par_iter().filter_map(say).collect()
}

#[test]
fn random_chains() {
    let bad = failures(0..400);
    assert!(bad.is_empty(), "{} bad\n{}", bad.len(), bad.join("\n"));
}

/// Chains that went wrong at some point, cut down to what matters.
#[test]
fn chains_that_went_wrong() {
    // Each one in place, turned, far from the origin, and both large and far.
    let run = |text: &&str| {
        [0, 1, 4, 8].into_iter().find_map(|place| {
            let case = Case { place, ..Case::read(text) };
            case.run().err().map(|e| format!("\"{case}\" -> {e}"))
        })
    };
    let bad: Vec<String> = WENT_WRONG.par_iter().filter_map(run).collect();
    assert!(bad.is_empty(), "{} bad\n{}", bad.len(), bad.join("\n"));
}

const WENT_WRONG: &[&str] = &[
    // An edge of the second body gave way to one with other parameters.
    "0 | + z 2 3 0,4 5,4 5,5 0,5; + z 3 4 1,1 5,1 5,4 1,4 | + | + z 3 5 0,1 3,1 3,4",
    "0 | + z 1 3 0,2 3,2 3,5 0,5; + z 3 4 0,1 3,1 3,2 0,2 | - | + z 0 5 1,2 3,0 5,2 3,4",
    // Two edges of one body along one line.
    "0 | + z 3 4 5,2 5,5 2,5; + z 3 4 1,4 2,4 2,5 | + | + z 3 4 0,4 5,4 5,5 0,5",
    "0 | + z 0 5 0,0 5,0 5,5 0,5; - z 3 5 1,1 2,1 2,2 1,2 | - | + z 3 5 2,2 3,2 3,3 2,3",
    "0 | + z 0 5 0,0 5,0 5,5 0,5; - z 3 5 1,1 2,1 2,2 1,2 | - | + z 2 5 2,2 3,2 3,3 2,3",
    "0 | + z 2 3 0,1 5,6 0,6; + z 3 5 2,3 5,3 5,6; + z 1 3 3,2 4,1 5,2 4,3 | - | ",
    // A vertex that only some of its faces lose.
    "0 | + z 0 1 0,0 1,0 1,1 0,1; + z 1 2 1,1 2,1 2,2 1,2 | - | + z 0 1 0,0 1,0 1,1 0,1",
    // A cut that runs into a face without cutting it in two.
    "0 | + z 0 3 1,3 5,3 5,5 1,5 | - | + z 1 2 0,3 2,1 4,3 2,5",
    "0 | + z 0 3 1,3 5,3 5,5 1,5 | + | + z 1 2 0,3 2,1 4,3 2,5",
    // An edge of a body inside another of its faces.
    "0 | + z 2 4 0,2 4,2 4,3 0,3; - z 1 3 3,2 5,4 3,4 | * | + z 1 3 3,1 5,1 5,3 3,3",
    "0 | + z 1 4 0,0 3,0 3,4 0,4; - z 2 5 1,1 4,1 1,4 | + | + z 2 4 1,4 2,4 1,5",
    "0 | + x 2 5 1,3 5,3 5,5 1,5 | * | + y 1 5 1,3 2,2 3,3 2,4; + y 0 3 3,0 4,0 4,4 3,4",
    "0 | + z 4 5 3,4 6,4 6,5 3,5 | - | * z 0 5 6,0 6,5 1,5; - z 2 5 3,3 5,3 5,5",
    "0 | - z 0 3 1,0 5,0 1,4; - z 1 3 0,3 3,0 6,3 3,6 | - | + z 1 6 0,0 4,0 4,4",
    "0 | + z 1 6 0,1 5,6 0,6; - z 2 6 0,2 3,2 3,5 | + | - z 2 6 0,0 3,0 3,5 0,5",
    // Two faces of one body that leave an edge in the same direction.
    "0 | + z 2 5 disc 3 2 2; - z 0 4 0,3 3,0 6,3 3,6; - z 1 3 disc 3 2 2 | * | ",
    "0 | - z 0 5 3,3 4,2 5,3 4,4 | + | + z 2 4 disc 4 4 2; - z 0 5 disc 4 3 1",
    "0 | + z 3 4 4,2 5,1 6,2 5,3 | * | + z 2 4 1,1 6,1 1,6; - z 3 5 disc 5 2 1",
    // A slit: two edges of one face that run together.
    "0 | + z 1 5 1,1 5,1 5,5; - z 3 4 3,0 4,0 4,5 3,5 | + | + z 2 4 0,1 4,1 0,5",
    "0 | + z 3 6 1,1 3,1 1,3 | + | - z 3 6 0,1 5,1 0,6; - z 4 5 0,1 3,1 3,5 0,5",
    "0 | - z 4 6 0,0 4,0 0,4; - z 4 6 0,3 3,0 6,3 3,6; + z 2 4 0,1 4,1 0,5; + y 0 6 0,3 3,0 6,3 3,6 | * | ",
    // A hole in line with a corner of the cut.
    "8 |  | - | - z 5 6 2,3 3,3 2,4; + z 4 5 0,3 3,0 6,3 3,6; * z 1 5 1,0 6,0 6,5",
    // A ring that is touched where it starts.
    "0 | + z 4 6 disc 3 2 2 | + | * z 2 6 disc 4 2 1",
    // A face that goes on past an edge which cuts the other faces there.
    "0 | + z 0 6 5,1 6,1 6,6 5,6; + z 1 5 3,4 4,3 5,4 4,5; - z 3 4 6,3 6,4 5,4 | - | ",
    // Two faces of one body that become one through a face of the other.
    "0 | + z 3 5 2,4 4,6 2,6; + y 3 5 0,1 1,1 1,6 0,6; - z 1 6 0,3 3,0 6,3 3,6 | + | \
     + x 2 4 1,5 4,5 4,6 1,6; + x 2 5 4,2 6,2 6,5 4,5; + y 3 6 4,4 6,4 6,5 4,5",
    // Three curves that leave a point in one direction.
    "0 | - z 0 4 disc 5 2 1; + z 2 3 6,2 6,4 4,4 | - | + z 2 6 disc 4 2 2",
];

#[test]
#[ignore = "takes minutes"]
fn many_random_chains() {
    let bad = failures(1000..31_000);
    assert!(bad.is_empty(), "{} bad\n{}", bad.len(), bad.join("\n"));
}

/// Unit cubes, many of which only touch along an edge or in a corner.
#[test]
fn cubes_in_one_union() {
    let mut r = Rng::new(5);
    for _ in 0..300 {
        let mut set: Vec<u64> = (0..2 + r.next_u64() % 12).map(|_| r.next_u64() % 27).collect();
        set.sort_unstable();
        set.dedup();
        let cube = |i: &u64| {
            let o = vec3((i % 3) as f64, (i / 3 % 3) as f64, (i / 9) as f64);
            block(&Frame::WORLD.at(o), vec3(1.0, 1.0, 1.0))
        };
        let b = union_all(&set.iter().map(cube).collect::<Vec<_>>());
        let b = b.unwrap_or_else(|e| panic!("{set:?}: {e}"));
        check(&b, 1e-7).unwrap_or_else(|e| panic!("{set:?}: {e}"));
        audit_body(&b).unwrap_or_else(|e| panic!("{set:?}: {e}"));
        assert!((volume(&b) - set.len() as f64).abs() < 1e-9, "{set:?}");
    }
}
