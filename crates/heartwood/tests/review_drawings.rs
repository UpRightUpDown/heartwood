//! Tests from the review of drawings, see `docs/research/review-drawings.md`.
//!
//! The first part is a judge that shares no code with the kernel. It knows the bodies as
//! formulas: a ray meets a block, a rod, a cone, a ball or a ring in stretches, and unions
//! and cuts of bodies are unions and cuts of stretches. What the viewer sees at a place is
//! the top of the first stretch. So it does not depend on the rays, faces or charts of the
//! kernel, which are used by the drawing itself and by the judge of its builder.
//!
//! The second part holds a random test, and each finding with the few numbers that matter.
//! Findings are ignored with a word on what is wrong.

use heartwood::audit::Rng;
use heartwood::boolean::{intersect, subtract, union};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Transform, Vec2, Vec3};
use heartwood::primitives::*;
use heartwood::view::{Drawing, Kind, Line, Options, View, draw};
use heartwood::{Body, Placed};

// ------------------------------------------------------------------ bodies as formulas

/// A body as a formula. Every part stands in the frame of its own.
#[derive(Clone, Debug)]
enum Solid {
    Block(Frame, Vec3),
    Rod(Frame, f64, f64),
    Cone(Frame, f64, f64, f64),
    Ball(Frame, f64),
    Ring(Frame, f64, f64),
    Or(Box<Solid>, Box<Solid>),
    And(Box<Solid>, Box<Solid>),
    Less(Box<Solid>, Box<Solid>),
}
use Solid::*;

type Spans = Vec<(f64, f64)>;

/// The real roots of a polynomial with the coefficients `c`, the constant one first. Between
/// the roots of the derivative there is at most one, and its sign finds it.
fn roots(c: &[f64]) -> Vec<f64> {
    let n = c.len() - 1;
    if n == 0 {
        return vec![];
    }
    let top = c.iter().fold(0.0f64, |a, b| a.max(b.abs()));
    if c[n].abs() <= 1e-14 * top {
        return roots(&c[..n]);
    }
    if n == 1 {
        return vec![-c[0] / c[1]];
    }
    let f = |x: f64| c.iter().rev().fold(0.0, |a, b| a * x + b);
    let d: Vec<f64> = (1..=n).map(|k| k as f64 * c[k]).collect();
    let far = 1.0 + c[..n].iter().fold(0.0f64, |a, b| a.max((b / c[n]).abs()));
    let mut at = vec![-far];
    at.extend(roots(&d).into_iter().filter(|x| x.abs() < far));
    at.push(far);
    let mut out = vec![];
    for w in at.windows(2) {
        let (mut a, mut b) = (w[0], w[1]);
        let up = f(b) > 0.0;
        if (f(a) > 0.0) == up {
            continue;
        }
        for _ in 0..200 {
            let m = 0.5 * (a + b);
            if m <= a || m >= b {
                break;
            }
            if (f(m) > 0.0) == up { b = m } else { a = m }
        }
        out.push(0.5 * (a + b));
    }
    out
}

/// The stretch of a line within two parallel planes, `o + t d` between `0` and `h`.
fn slab(o: f64, d: f64, h: f64) -> (f64, f64) {
    if d == 0.0 {
        let all = o > 0.0 && o < h;
        return if all { (f64::NEG_INFINITY, f64::INFINITY) } else { (1.0, 0.0) };
    }
    let (a, b) = (-o / d, (h - o) / d);
    (a.min(b), a.max(b))
}

fn both(a: &Spans, b: &Spans) -> Spans {
    let mut out = vec![];
    for x in a {
        for y in b {
            let (lo, hi) = (x.0.max(y.0), x.1.min(y.1));
            if hi > lo {
                out.push((lo, hi));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn outside(a: &Spans) -> Spans {
    let mut out = vec![];
    let mut from = f64::NEG_INFINITY;
    for x in a {
        if x.0 > from {
            out.push((from, x.0));
        }
        from = from.max(x.1);
    }
    out.push((from, f64::INFINITY));
    out
}

impl Solid {
    /// Where the line `o + t d` is inside.
    fn spans(&self, o: Vec3, d: Vec3) -> Spans {
        let local = |f: &Frame| {
            let q = o - f.o;
            (vec3(q.dot(f.x), q.dot(f.y), q.dot(f.z)), vec3(d.dot(f.x), d.dot(f.y), d.dot(f.z)))
        };
        let one = |r: (f64, f64)| if r.1 > r.0 { vec![r] } else { vec![] };
        // Where a square polynomial is below zero.
        let below = |a: f64, b: f64, c: f64| -> Spans {
            let r = roots(&[c, b, a]);
            match (&r[..], a > 0.0) {
                ([x, y], true) => vec![(*x, *y)],
                ([x, y], false) => vec![(f64::NEG_INFINITY, *x), (*y, f64::INFINITY)],
                ([x], _) if b > 0.0 => vec![(f64::NEG_INFINITY, *x)],
                ([x], _) => vec![(*x, f64::INFINITY)],
                _ if c < 0.0 => vec![(f64::NEG_INFINITY, f64::INFINITY)],
                _ => vec![],
            }
        };
        match self {
            Block(f, s) => {
                let (o, d) = local(f);
                let r = [slab(o.x, d.x, s.x), slab(o.y, d.y, s.y), slab(o.z, d.z, s.z)];
                one((r[0].0.max(r[1].0).max(r[2].0), r[0].1.min(r[1].1).min(r[2].1)))
            }
            Rod(f, r, h) => {
                let (o, d) = local(f);
                let a = below(
                    d.x * d.x + d.y * d.y,
                    2.0 * (o.x * d.x + o.y * d.y),
                    o.x * o.x + o.y * o.y - r * r,
                );
                both(&a, &one(slab(o.z, d.z, *h)))
            }
            Cone(f, r0, r1, h) => {
                let (o, d) = local(f);
                let k = (r1 - r0) / h;
                let (p, q) = (r0 + k * o.z, k * d.z);
                let a = below(
                    d.x * d.x + d.y * d.y - q * q,
                    2.0 * (o.x * d.x + o.y * d.y - p * q),
                    o.x * o.x + o.y * o.y - p * p,
                );
                both(&a, &one(slab(o.z, d.z, *h)))
            }
            Ball(f, r) => {
                let (o, d) = local(f);
                below(d.dot(d), 2.0 * o.dot(d), o.dot(o) - r * r)
            }
            Ring(f, major, minor) => {
                let (o, d) = local(f);
                // From the closest point, for accuracy.
                let mid = -o.dot(d) / d.dot(d);
                let (o, big) = ((o + d * mid) / *major, minor / major);
                let d = d / *major;
                let (dd, oo) = (d.dot(d), o.dot(o));
                let k = oo + 1.0 - big * big;
                // (|p|² + 1 - r²)² = 4 (x² + y²)
                let c = [
                    k * k - 4.0 * (o.x * o.x + o.y * o.y),
                    -8.0 * (o.x * d.x + o.y * d.y),
                    2.0 * k * dd - 4.0 * (d.x * d.x + d.y * d.y),
                    0.0,
                    dd * dd,
                ];
                // In units of the wide radius along the line.
                let u = dd.sqrt();
                let c: Vec<f64> = c.iter().enumerate().map(|(i, x)| x / u.powi(i as i32)).collect();
                roots(&c)
                    .chunks(2)
                    .filter(|w| w.len() == 2)
                    .map(|w| (mid + w[0] / u, mid + w[1] / u))
                    .collect()
            }
            And(a, b) => both(&a.spans(o, d), &b.spans(o, d)),
            Less(a, b) => both(&a.spans(o, d), &outside(&b.spans(o, d))),
            Or(a, b) => {
                let mut all = a.spans(o, d);
                all.extend(b.spans(o, d));
                all.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut out: Spans = vec![];
                for x in all {
                    match out.last_mut() {
                        Some(l) if x.0 <= l.1 => l.1 = l.1.max(x.1),
                        _ => out.push(x),
                    }
                }
                out
            }
        }
    }

    /// The same body in the kernel. `None` when a boolean refuses.
    fn body(&self) -> Option<Body> {
        Some(match self {
            Block(f, s) => block(f, *s),
            Rod(f, r, h) => cylinder(f, *r, *h),
            Cone(f, a, b, h) => cone(f, *a, *b, *h),
            Ball(f, r) => sphere(f, *r),
            Ring(f, a, b) => torus(f, *a, *b),
            Or(a, b) => union(&a.body()?, &b.body()?).ok()?,
            And(a, b) => intersect(&a.body()?, &b.body()?).ok()?,
            Less(a, b) => subtract(&a.body()?, &b.body()?).ok()?,
        })
    }
}

// --------------------------------------------------------------------------- the judge

struct Judge<'a> {
    solids: &'a [Solid],
    /// Takes a point of the drawn bodies to where the formulas are, and its scale.
    back: (Transform, f64),
    d: &'a Drawing,
    size: f64,
    top: f64,
    /// Around each line, and places on it with their fraction of the way.
    known: Vec<(Vec2, Vec2, Vec<(f64, Vec2)>)>,
}

impl<'a> Judge<'a> {
    /// `moved` is what was done to the bodies after they were made.
    fn new(solids: &'a [Solid], bodies: &[Placed], moved: &Transform, d: &'a Drawing) -> Judge<'a> {
        let (mut size, mut top) = (0.0f64, f64::NEG_INFINITY);
        for b in bodies {
            let bb = b.body().bbox();
            size = size.max(bb.diagonal());
            top = bb.corners().iter().fold(top, |t, c| t.max(c.dot(d.frame.z)));
        }
        let known = d
            .lines
            .iter()
            .map(|l| {
                // An outline of a ring can run around half of the tube within a millionth of
                // its parameter, so the places follow the picture.
                let at = |x: f64| (x, d.project(d.point(l, x)));
                let mut p: Vec<(f64, Vec2)> = (0..=48).map(|i| at(i as f64 / 48.0)).collect();
                let mut i = 0;
                while i + 1 < p.len() {
                    let (a, b) = (p[i], p[i + 1]);
                    if (a.1 - b.1).norm() > 0.03 * size && b.0 - a.0 > 1e-15 {
                        p.insert(i + 1, at(0.5 * (a.0 + b.0)));
                    } else {
                        i += 1;
                    }
                }
                let step = p.windows(2).map(|w| (w[0].1 - w[1].1).norm()).fold(0.0, f64::max);
                let (mut lo, mut hi) = (p[0].1, p[0].1);
                for (_, q) in &p {
                    lo = vec2(lo.x.min(q.x), lo.y.min(q.y));
                    hi = vec2(hi.x.max(q.x), hi.y.max(q.y));
                }
                (lo - vec2(step, step), hi + vec2(step, step), p)
            })
            .collect();
        let back = moved.inverse();
        Judge { solids, back: (back, moved.scale), d, size, top: top + 0.1 * size, known }
    }

    /// Heights at which the line of sight goes into matter and out of it, for one body or all.
    fn hits_of(&self, q: Vec2, one: Option<usize>) -> Vec<(f64, f64)> {
        let f = &self.d.frame;
        let o = self.back.0.point(f.x * q.x + f.y * q.y + f.z * self.top);
        let dir = self.back.0.dir(-f.z);
        let dir = dir / dir.norm();
        let mut all: Spans = vec![];
        for (k, s) in self.solids.iter().enumerate() {
            if one.is_none_or(|o| o == k) {
                all.extend(s.spans(o, dir));
            }
        }
        // Rounding between equal planes leaves matter that is none.
        all.retain(|s| s.1 - s.0 > 1e-9 * self.size / self.back.1);
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.iter().map(|s| (self.top - s.0 * self.back.1, self.top - s.1 * self.back.1)).collect()
    }

    fn hits(&self, q: Vec2) -> Vec<(f64, f64)> {
        self.hits_of(q, None)
    }

    fn first_of(&self, q: Vec2, one: Option<usize>) -> f64 {
        self.hits_of(q, one).iter().fold(f64::NEG_INFINITY, |t, h| t.max(h.0))
    }

    fn first(&self, q: Vec2) -> f64 {
        self.first_of(q, None)
    }

    /// Distance from a place to the closest line of the drawing that `wanted` takes.
    fn closest(&self, q: Vec2, within: f64, wanted: impl Fn(usize, &Line) -> bool) -> f64 {
        let mut best = f64::INFINITY;
        for (i, (lo, hi, p)) in self.known.iter().enumerate() {
            let l = &self.d.lines[i];
            let far = q.x < lo.x - within
                || q.y < lo.y - within
                || q.x > hi.x + within
                || q.y > hi.y + within;
            if far || !wanted(i, l) {
                continue;
            }
            let mut order: Vec<(f64, usize)> = (0..p.len() - 1)
                .map(|k| {
                    let (a, e) = (p[k].1, p[k + 1].1 - p[k].1);
                    let x = ((q - a).dot(e) / e.dot(e).max(1e-300)).clamp(0.0, 1.0);
                    ((a + e * x - q).norm(), k)
                })
                .collect();
            order.sort_by(|a, b| a.0.total_cmp(&b.0));
            for &(_, k) in order.iter().take(3) {
                let at = |x: f64| (self.d.project(self.d.point(l, x)) - q).norm();
                let (mut a, mut b) = (p[k].0, p[k + 1].0);
                for _ in 0..70 {
                    let (x, y) = (a + 0.382 * (b - a), a + 0.618 * (b - a));
                    if at(x) < at(y) { b = y } else { a = x }
                }
                best = best.min(at(0.5 * (a + b))).min(at(a)).min(at(b));
            }
        }
        best
    }

    /// Whether the line of sight beside a line is covered above the height `h`. A sheet of
    /// the line itself comes down to `h` as the ray comes closer. Any other one stays.
    fn covered(&self, q: Vec2, side: Vec2, h: f64, body: usize) -> Option<bool> {
        let s = self.size;
        // Another body has to be clearly above or below.
        for k in (0..self.solids.len()).filter(|k| *k != body) {
            let gap = self.first_of(q + side * (1e-7 * s), Some(k)) - h;
            if gap > 1e-3 * s {
                return Some(true);
            }
            if gap > -1e-3 * s {
                return None;
            }
        }
        let [far, near, next] =
            [1e-6, 1e-7, 1e-8].map(|k| self.first_of(q + side * (k * s), Some(body)) - h);
        if near <= 1e-7 * s.max(1.0) {
            return Some(false);
        }
        // As the root of the distance a tangent sheet comes down by three, and as the third
        // root beside a cusp by two.
        if near < 0.6 * far && next < 0.6 * near {
            Some(false)
        } else if near > 0.9 * far && near < 1.1 * far && near > 1e-3 * s {
            Some(true)
        } else {
            None
        }
    }

    fn faults(&self, rng: &mut Rng, asks: usize) -> Vec<String> {
        let mut bad = vec![];
        let s = self.size;
        // Is each line visible or hidden as it says?
        for (i, l) in self.d.lines.iter().enumerate() {
            for _ in 0..(asks / self.d.lines.len()).clamp(1, 12) {
                let x = 0.03 + 0.94 * rng.unit();
                let p = self.d.point(l, x);
                let (q, h) = (self.d.project(p), p.dot(self.d.frame.z));
                let e = self.d.project(self.d.point(l, x + 1e-5))
                    - self.d.project(self.d.point(l, x - 1e-5));
                if e.norm() < 1e-9 * s || self.closest(q, 1e-3 * s, |k, _| k != i) < 3e-4 * s {
                    continue;
                }
                let side = vec2(-e.y, e.x) / e.norm();
                let want = match [side, side * -1.0].map(|n| self.covered(q, n, h, l.body)) {
                    [Some(false), _] | [_, Some(false)] => true,
                    [Some(true), Some(true)] => false,
                    _ => continue,
                };
                if want != l.visible {
                    let say = |v: bool| if v { "visible" } else { "hidden" };
                    bad.push(format!(
                        "{:?} {:?} of body {} is drawn {} and is {} at {q:?} height {h}, first {} {}",
                        l.kind, l.from, l.body, say(l.visible), say(want),
                        self.first(q + side * (1e-6 * s)), self.first(q - side * (1e-6 * s))
                    ));
                }
            }
        }
        // Is a line at each place where what the viewer sees jumps, and a line of any kind
        // where the number of sheets changes?
        let (mut lo, mut hi) = (vec2(f64::MAX, f64::MAX), vec2(f64::MIN, f64::MIN));
        for (a, b, _) in &self.known {
            lo = vec2(lo.x.min(a.x), lo.y.min(a.y));
            hi = vec2(hi.x.max(b.x), hi.y.max(b.y));
        }
        if self.known.is_empty() {
            return vec!["the drawing is empty".into()];
        }
        for _ in 0..asks {
            let a = vec2(lo.x + (hi.x - lo.x) * rng.unit(), lo.y + (hi.y - lo.y) * rng.unit());
            let turn = 6.3 * rng.unit();
            let b = a + vec2(turn.cos(), turn.sin()) * (s * 10f64.powf(-0.3 - 2.5 * rng.unit()));
            for all in [false, true] {
                let (mut p, mut q) = (a, b);
                let low = self.top - 3.0 * s;
                let see =
                    |x: Vec2| if all { self.hits(x).len() as f64 } else { self.first(x).max(low) };
                let least = if all { 0.5 } else { 1e-3 * s };
                let (mut zp, mut zq) = (see(p), see(q));
                while (p - q).norm() > 2e-9 * s.max(1.0) {
                    let m = (p + q) * 0.5;
                    let z = see(m);
                    if (z - zp).abs() >= (z - zq).abs() {
                        (q, zq) = (m, z)
                    } else {
                        (p, zp) = (m, z)
                    }
                }
                if (zp - zq).abs() < least {
                    continue;
                }
                let more = self.hits(if zp > zq { p } else { q });
                // Matter or a gap thinner than the tolerance is nothing.
                if more.iter().any(|h| h.0 - h.1 < 1e-5 * s)
                    || more.windows(2).any(|w| w[0].1 - w[1].0 < 1e-5 * s)
                {
                    continue;
                }
                let near = 1e-6 * s.max(0.5);
                let off = self.closest(p, near, |_, l| l.visible || all);
                if off > near {
                    bad.push(format!(
                        "no {}line at {p:?}, where {zp} jumps to {zq}, closest {off:e}",
                        if all { "" } else { "visible " }
                    ));
                }
            }
        }
        // Does the shape say the same as the exact curve? And is any line drawn twice?
        for (i, l) in self.d.lines.iter().enumerate() {
            for x in [0.0, 1.0] {
                let off = (l.shape.at(x) - self.d.project(self.d.point(l, x))).norm();
                if off > 1e-7 * s.max(1.0) {
                    bad.push(format!("the end of the shape of {:?} is off by {off:e}", l.from));
                }
            }
            let off = self.closest(l.shape.at(0.37), 1.0 * s, |k, _| k == i);
            if off > 0.011 {
                bad.push(format!("the shape of {:?} is off by {off:e}", l.from));
            }
            let twice = [0.31, 0.473, 0.73].iter().all(|x| {
                let q = self.d.project(self.d.point(l, *x));
                self.closest(q, 1e-8 * s, |k, _| k < i) < 1e-8
            });
            let long =
                self.d.project(self.d.point(l, 0.31)) - self.d.project(self.d.point(l, 0.73));
            if twice && long.norm() > 1e-2 * s {
                bad.push(format!(
                    "{:?} {:?} of body {} lies on another line",
                    l.kind, l.from, l.body
                ));
            }
        }
        bad
    }
}

// --------------------------------------------------------------------- the random test

/// A frame with its axes along those of space, or any other one.
fn frame(rng: &mut Rng, o: Vec3, straight: bool) -> Frame {
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    if straight {
        let k = (3.0 * rng.unit()) as usize;
        let sign = if rng.unit() < 0.5 { 1.0 } else { -1.0 };
        return Frame::from_zx(o, axes[k] * sign, axes[(k + 1) % 3]);
    }
    let mut r = || 2.0 * rng.unit() - 1.0;
    let (z, x) = (vec3(r(), r(), r()), vec3(r(), r(), r()));
    Frame::from_zx(o, z.unit(), x)
}

fn part(rng: &mut Rng, grid: bool) -> Solid {
    let mut n = |lo: i32, hi: i32| {
        let x = lo as f64 + (hi - lo) as f64 * rng.unit();
        if grid { (2.0 * x).round() / 2.0 } else { x }
    };
    let o = vec3(n(-2, 2), n(-2, 2), n(-2, 2));
    let (a, b, c) = (n(1, 4), n(1, 4), n(1, 4));
    let small = n(1, 3) * 0.5;
    let kind = (6.0 * rng.unit()) as usize;
    let straight = grid || rng.unit() < 0.3;
    let f = frame(rng, o, straight);
    match kind {
        0 | 5 => Block(f, vec3(a, b, c)),
        1 => Rod(f, 0.5 * a, 1.5 * b),
        2 => Cone(f, a, if c < 2.0 { 0.0 } else { 0.5 * b }, c),
        3 => Ball(f, a),
        _ => Ring(f, small + 0.5 * a, small),
    }
}

fn direction(rng: &mut Rng) -> Vec3 {
    let mut r = || 2.0 * rng.unit() - 1.0;
    let any = vec3(r(), r(), r());
    let special = [
        vec3(0.0, 0.0, -1.0),
        vec3(0.0, 1.0, 0.0),
        vec3(-1.0, 0.0, 0.0),
        vec3(-1.0, 1.0, -1.0),
        vec3(1.0, 1.0, 0.0),
        vec3(0.0, -1.0, 1.0),
    ];
    let k = (6.0 * rng.unit()) as usize;
    match (3.0 * rng.unit()) as usize {
        0 => any,
        1 => special[k],
        // A little beside, by any power of ten.
        _ => special[k] + any * 10f64.powf(-12.0 + 9.0 * rng.unit()),
    }
}

struct Case {
    solids: Vec<Solid>,
    moved: Transform,
    view: View,
    free: bool,
}

fn case(seed: u64) -> Case {
    let mut rng = Rng::new(seed.wrapping_mul(7919) ^ 0xD4A3);
    let r = &mut rng;
    let grid = r.unit() < 0.6;
    let count = 1 + (3.0 * r.unit()) as usize;
    let mut s = part(r, grid);
    for _ in 1..count {
        let o = Box::new(part(r, grid));
        s = match (4.0 * r.unit()) as usize {
            0 | 1 => Less(Box::new(s), o),
            2 => Or(Box::new(s), o),
            _ => And(Box::new(s), o),
        };
    }
    let mut solids = vec![s];
    if r.unit() < 0.2 {
        solids.push(part(r, grid));
    }
    let mut u = |k: f64| k * (2.0 * r.unit() - 1.0);
    let any = Transform::rotate(Vec3::ZERO, vec3(u(1.0), u(1.0), u(1.0)), u(3.0));
    let far = 10f64.powf(3.0 + u(3.0));
    let shift = Transform::translate(vec3(u(far), u(far), u(far)));
    let scale = Transform::scale(Vec3::ZERO, 10f64.powf(u(2.0) + 0.5));
    let mirror = Transform::mirror(Vec3::ZERO, vec3(u(1.0), u(1.0), u(1.0)));
    let moved = match seed % 10 {
        0..=3 => Transform::IDENTITY,
        4 => any,
        5 => shift,
        6 => shift.after(&any),
        7 => scale,
        8 => scale.after(&any),
        _ => mirror,
    };
    let view = View::along(direction(r));
    Case { solids, moved, view, free: seed % 17 == 16 }
}

/// What is wrong with a case: `Err` for a refusal of the drawing, and `None` when there is no
/// body to draw.
fn judge(seed: u64, asks: usize) -> Option<Result<Vec<String>, String>> {
    let c = case(seed);
    let mut bodies: Vec<Placed> = vec![];
    for s in &c.solids {
        let mut b = s.body()?;
        if b.is_empty() || heartwood::topo::check(&b, 1e-6).is_err() {
            return None;
        }
        if c.free {
            b = heartwood::convert::to_nurbs(&b).ok()?;
        }
        bodies.push(if seed % 3 == 0 {
            Placed::new(b, c.moved)
        } else {
            b.transformed(&c.moved).into()
        });
    }
    let d = match draw(&bodies, &c.view, &Options::default()) {
        Ok(d) => d,
        Err(e) => return Some(Err(e.to_string())),
    };
    let judge = Judge::new(&c.solids, &bodies, &c.moved, &d);
    Some(Ok(judge.faults(&mut Rng::new(seed), asks)))
}

/// Many cases at once. `HEARTWOOD_FROM` and `HEARTWOOD_COUNT` choose others.
#[test]
fn random_bodies_against_formulas() {
    let number =
        |name: &str, or: u64| std::env::var(name).ok().and_then(|x| x.parse().ok()).unwrap_or(or);
    let (from, count) = (number("HEARTWOOD_FROM", 0), number("HEARTWOOD_COUNT", 1500));
    let next = std::sync::atomic::AtomicU64::new(from);
    let all = std::sync::Mutex::new(std::collections::BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if n >= from + count {
                        return;
                    }
                    let got = std::panic::catch_unwind(|| judge(n, 60));
                    let got = got.unwrap_or_else(|_| Some(Ok(vec!["PANIC".into()])));
                    all.lock().unwrap().insert(n, got);
                }
            });
        }
    });
    let (mut drawn, mut refused, mut wrong) = (0, 0, vec![]);
    for (n, r) in all.into_inner().unwrap() {
        match r {
            None => {}
            Some(Err(e)) => {
                refused += 1;
                println!("{n} refused: {e}");
            }
            Some(Ok(bad)) => {
                drawn += 1;
                if let Some(b) = bad.first() {
                    let c = case(n);
                    println!(
                        "{n} WRONG ({}): {b}\n    {:?} {:?} along {:?}",
                        bad.len(),
                        c.solids,
                        c.moved,
                        c.view.direction
                    );
                    wrong.push(n);
                }
            }
        }
    }
    println!("{drawn} drawn, {refused} refused, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{wrong:?}");
}
