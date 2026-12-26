//! Random pairs of solids in special positions. fuzz <first> <count> [threads] | fuzz one <seed>
use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean};
use heartwood::math::{Frame, Vec3, sin_cos, vec::vec3};
use heartwood::topo::check;
mod lab;
use lab::{*, Prim::*};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

struct G { r: Rng }
impl G {
    fn u(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * self.r.unit() }
    fn k(&mut self, n: usize) -> usize { ((self.r.unit() * n as f64) as usize).min(n - 1) }
    fn one(&mut self, p: f64) -> bool { self.r.unit() < p }
    /// A length, round or not.
    fn len(&mut self) -> f64 { if self.one(0.5) { [0.5, 1.0, 1.5, 2.0, 2.5, 3.0][self.k(6)] } else { self.u(0.3, 3.0) } }
    /// Zero, or tiny either way.
    fn hair(&mut self) -> f64 {
        if self.one(0.15) { return 0.0; }
        let e = self.u(-12.0, -2.0);
        let e = if self.one(0.5) { e.round() } else { e };
        10f64.powf(e) * if self.one(0.5) { 1.0 } else { -1.0 }
    }
    fn dir(&mut self) -> Vec3 {
        loop { let v = vec3(self.u(-1., 1.), self.u(-1., 1.), self.u(-1., 1.)); let n = v.norm(); if n > 0.1 && n < 1.0 { return v / n; } }
    }
    fn angle(&mut self) -> f64 { if self.one(0.5) { [0.0, 0.25, 0.5, 0.75, 1.0, 1.5][self.k(6)] * PI } else { self.u(0.0, TAU) } }
    fn prim(&mut self, k: usize, s: f64) -> Prim {
        let f = Frame::WORLD;
        match k {
            0 => Block { f, s: vec3(self.len(), self.len(), self.len()) * s },
            1 => Cyl { f, r: self.len() * s, h: self.len() * 2.0 * s },
            2 => {
                let r0 = self.len() * s;
                let h = self.len() * 2.0 * s;
                let r1 = match self.k(5) { 0 => 0.0, 1 => r0 * (1.0 + self.u(0.1, 1.0)), 2 => r0 * self.u(0.1, 0.9), 3 => r0 + h * self.hair().abs().max(1e-9), _ => self.len() * s };
                let (r0, r1) = if self.one(0.3) { (r1, r0) } else { (r0, r1) };
                if r0 == r1 { Cone { f, r0, r1: r0 * 1.5, h } } else { Cone { f, r0, r1, h } }
            }
            3 => Ball { f, r: self.len() * s },
            _ => { let minor = self.len() * 0.4 * s; Torus { f, major: minor * (1.1 + self.len()), minor } }
        }
    }
    /// A point of the solid's surface with its normal and a direction in the surface, in its own frame.
    fn spot(&mut self, p: &Prim) -> (Vec3, Vec3, Vec3) {
        let polar = |u: f64| { let (s, c) = sin_cos(u); vec3(c, s, 0.0) };
        match *p {
            Block { s, .. } => {
                let c = vec3(s.x * self.u(0.1, 0.9), s.y * self.u(0.1, 0.9), s.z * self.u(0.1, 0.9));
                match self.k(3) { 0 => (vec3(s.x, c.y, c.z), Vec3::X, Vec3::Y), 1 => (vec3(c.x, s.y, c.z), Vec3::Y, Vec3::Z), _ => (vec3(c.x, c.y, 0.0), -Vec3::Z, Vec3::X) }
            }
            Cyl { r, h, .. } => {
                if self.one(0.2) { return (polar(self.angle()) * (r * self.u(0.0, 0.8)) + Vec3::Z * h, Vec3::Z, Vec3::X); }
                let e = polar(self.angle());
                (e * r + Vec3::Z * (h * self.u(0.2, 0.8)), e, Vec3::Z)
            }
            Cone { r0, r1, h, .. } => {
                let e = polar(self.angle());
                let t = self.u(0.2, 0.8);
                let w = (e * (r1 - r0) + Vec3::Z * h).unit();
                (e * (r0 + (r1 - r0) * t) + Vec3::Z * (h * t), e * w.z - Vec3::Z * w.dot(e), w)
            }
            Ball { r, .. } => { let n = self.dir(); (n * r, n, n.any_perp()) }
            Torus { major, minor, .. } => {
                let e = polar(self.angle());
                let (s, c) = sin_cos(self.angle());
                let n = e * c + Vec3::Z * s;
                (e * major + n * minor, n, Vec3::Z.cross(e))
            }
        }
    }
    fn frame(&mut self) -> Frame { if self.one(0.4) { Frame::WORLD } else { let z = self.dir(); Frame::from_zx(Vec3::ZERO, z, self.dir()) } }
}

fn put(p: &Prim, g: Frame) -> Prim {
    let mut q = *p;
    match &mut q { Block { f, .. } | Cyl { f, .. } | Cone { f, .. } | Ball { f, .. } | Torus { f, .. } => *f = g }
    q
}
fn go(f: &Frame, v: Vec3) -> Vec3 { f.x * v.x + f.y * v.y + f.z * v.z }
fn turn(f: &Frame, axis: Vec3, a: f64) -> Frame { heartwood::math::Transform::rotate(f.o, axis, a).frame_of(f) }
trait FrameOf { fn frame_of(&self, f: &Frame) -> Frame; }
impl FrameOf for heartwood::math::Transform { fn frame_of(&self, f: &Frame) -> Frame { let (x, z) = (self.dir(f.x), self.dir(f.z)); Frame { o: self.point(f.o), x, y: z.cross(x), z } } }

const NAMES: [&str; 5] = ["block", "cylinder", "cone", "ball", "torus"];
const MODES: [&str; 5] = ["general", "tangent", "coaxial", "parallel", "crossing"];

pub fn case(seed: u64) -> (Prim, Prim, String, bool) {
    let mut g = G { r: Rng::new(seed.wrapping_mul(0x9E3779B97F4A7C15) ^ 0x5bd1e995) };
    for _ in 0..3 { g.r.unit(); }
    let (ka, kb) = (g.k(5), g.k(5));
    let mode = [0, 1, 1, 1, 2, 3, 4][g.k(7)];
    // From a million on: cylinders and cones that touch along a line, or nearly.
    let line = seed >= 1_000_000;
    let (ka, kb, mode) = if line { (1 + ka % 2, 1 + kb % 2, 1) } else { (ka, kb, mode) };
    let size = if g.one(0.15) { 10f64.powf(g.u(-3.0, 3.0)) } else { 1.0 };
    let far = if g.one(0.1) { let d = g.dir(); d * 10f64.powf(g.u(1.0, 4.0)) } else { Vec3::ZERO };
    let (a, b) = (g.prim(ka, 1.0), g.prim(kb, size));
    let mut f = g.frame();
    f.o = far;
    let a = put(&a, f);
    let g2 = match mode {
        0 => {
            let ((p, r), (_, s)) = (a.hull(), b.hull());
            let mut h = g.frame();
            let c = put(&b, h).hull().0;
            h.o = p + g.dir() * (g.u(0.0, 0.9) * r.max(s)) - c;
            h
        }
        1 => {
            let (p, n, t) = g.spot(&a);
            let (q, m, e) = g.spot(&b);
            let gap = g.hair() * if g.one(0.5) { 1.0 } else { size.min(1.0) };
            let phi = if g.one(0.6) { g.angle() } else { g.hair() + g.angle() };
            let phi = if line { g.hair() + if g.one(0.5) { PI } else { 0.0 } } else { phi };
            let s = if g.one(0.5) { 1.0 } else { -1.0 };
            let (p, n, t) = (f.o + go(&f, p), go(&f, n), go(&f, t));
            let (n, t) = (n * s, { let (sn, cs) = sin_cos(phi); t * cs + n.cross(t) * sn });
            let me = m.cross(e);
            let map = |v: Vec3| t * v.dot(e) + n.cross(t) * v.dot(me) + n * v.dot(m);
            let (x, z) = (map(Vec3::X).unit(), map(Vec3::Z).unit());
            let h = Frame { o: Vec3::ZERO, x: (x - z * x.dot(z)).unit(), y: Vec3::ZERO, z };
            let h = Frame { y: h.z.cross(h.x), ..h };
            Frame { o: p + n * gap - go(&h, q), ..h }
        }
        2 | 3 | 4 => {
            let mut h = f;
            if g.one(0.3) { h = Frame { o: h.o, x: h.x, y: -h.y, z: -h.z }; }
            let along = if g.one(0.3) { 0.0 } else { g.len() * if g.one(0.5) { 1.0 } else { -1.0 } };
            let side = f.x * { let (s, c) = sin_cos(g.angle()); c } + f.y * 1e-300;
            let side = if side.norm() > 0.1 { side.unit() } else { f.y };
            h.o = h.o + f.z * along;
            match mode {
                2 => { h.o = h.o + side * if g.one(0.5) { g.hair() } else { 0.0 }; if g.one(0.5) { let ax = if g.one(0.5) { f.x } else { f.y }; let k = g.hair(); h = turn(&h, ax, k); } }
                3 => { let d = g.len() * size.max(1.0); h.o = h.o + side * d; if g.one(0.6) { let ax = if g.one(0.5) { f.x } else { f.y }; let k = g.hair(); h = turn(&h, ax, k); } }
                _ => {
                    let k = if g.one(0.6) { 0.5 * PI } else { g.u(0.1, 1.5) };
                    h = turn(&h, side, k);
                    h.o = h.o + side * g.hair() - h.z * (b.hull().0.norm());
                }
            }
            h
        }
        _ => unreachable!(),
    };
    let b = put(&b, g2);
    let name = format!("{}-{} {}", NAMES[ka.min(kb)], NAMES[ka.max(kb)], MODES[mode]);
    if g.one(0.5) { (a, b, name, size != 1.0) } else { (b, a, name, size != 1.0) }
}

fn test(a: &Prim, b: &Prim, seed: u64) -> (Vec<String>, [Option<f64>; 3]) {
    let (x, y) = (a.body(), b.body());
    let (va, vb) = (heartwood::mass::volume(&x), heartwood::mass::volume(&y));
    let area = heartwood::mass::mass(&x).area.min(heartwood::mass::mass(&y).area);
    let mut bad = vec![];
    let mut v = [None; 3];
    let t = std::time::Instant::now();
    for (i, op) in [Op::Union, Op::Intersect, Op::Subtract].into_iter().enumerate() {
        let c = match std::panic::catch_unwind(|| boolean(&x, &y, op)) { Err(_) => { bad.push(format!("panic {op:?}")); continue } Ok(Err(e)) => { bad.push(format!("refused {:?}", format!("{e:?}").split(['(', ' ']).next().unwrap())); continue } Ok(Ok(c)) => c };
        if let Err(e) = check(&c, 2e-5) { bad.push(format!("check {op:?} {e}")); }
        let mut off = 0.0f64;
        for (_, f) in c.faces() { for w in f.fins() {
            let g = &c.edge(w.edge).geom;
            for k in 0..=50 { let d = f.surface.dist(g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / 50.0)).abs(); off = if d.is_nan() { f64::INFINITY } else { off.max(d) }; }
        } }
        if off > 1.1e-5 { bad.push(format!("off {op:?} {off:.1e}")); } else if off > 1.2e-6 { bad.push(format!("loose {op:?} {off:.1e}")); }
        v[i] = Some(heartwood::mass::volume(&c));
    }
    let took = t.elapsed().as_secs_f64();
    if took > 1.0 { bad.push(format!("slow {took:.1} s")); }
    if let [Some(u), Some(i), _] = v { let e = (va + vb - u - i).abs(); if e > 1e-8 * (va + vb) + 2e-7 * area { bad.push(format!("union law {e:.1e} of {:.1e}", va + vb)); } }
    if let [_, Some(i), Some(s)] = v { let e = (va - s - i).abs(); if e > 1e-8 * va + 2e-7 * area { bad.push(format!("difference law {e:.1e} of {va:.1e}")); } }
    if let Some(i) = v[1] {
        let small = va.min(vb);
        let (c, e) = count(a, b, 40, seed);
        if (c - i).abs() > 4.0 * e + 1e-3 * small {
            let (c, e) = count(a, b, 1000, seed + 1);
            if (c - i).abs() > 6.0 * e + 2e-4 * small { bad.push(format!("VOLUME {i:.6} count {c:.6}±{e:.6}")); }
        }
    }
    (bad, v)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::panic::set_hook(Box::new(|_| {}));
    if args[0] == "one" {
        for s in &args[1..] {
            let s: u64 = s.parse().unwrap();
            let (a, b, name, _) = case(s);
            let r = test(&a, &b, s);
            println!("{s} {name}\n  {a:?}\n  {b:?}\n  {r:?}");
        }
        return;
    }
    let (from, n): (u64, u64) = (args[0].parse().unwrap(), args[1].parse().unwrap());
    let threads: usize = args.get(2).map_or(3, |x| x.parse().unwrap());
    let next = AtomicU64::new(from);
    let kinds: Mutex<BTreeMap<String, (usize, Vec<u64>)>> = Default::default();
    let start = std::time::Instant::now();
    std::thread::scope(|sc| { for _ in 0..threads { sc.spawn(|| loop {
        let s = next.fetch_add(1, Ordering::Relaxed);
        if s >= from + n { break; }
        let (a, b, name, _) = case(s);
        let (bad, _) = test(&a, &b, s);
        let mut m = kinds.lock().unwrap();
        for x in &bad {
            let what = x.split(' ').take(2).collect::<Vec<_>>().join(" ");
            let what = if x.starts_with("off") || x.starts_with("loose") || x.starts_with("check") || x.starts_with("slow") || x.starts_with("VOLUME") { x.split(' ').next().unwrap().to_string() } else { what };
            let k = m.entry(format!("{what} | {name}")).or_default();
            k.0 += 1;
            if k.1.last() != Some(&s) && k.1.len() < 6 { k.1.push(s); }
        }
    }); } });
    let done = next.load(Ordering::Relaxed).min(from + n) - from;
    println!("{done} pairs, {} booleans, {:.0} s", 3 * done, start.elapsed().as_secs_f64());
    for (k, (c, s)) in kinds.lock().unwrap().iter() { println!("{c:5} {k}: {s:?}"); }
}
