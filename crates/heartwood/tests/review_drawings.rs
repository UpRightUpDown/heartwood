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

/// The lowest and the highest corner around a line, and places on it with their fraction of
/// the way.
type Known = (Vec2, Vec2, Vec<(f64, Vec2)>);

struct Judge<'a> {
    solids: &'a [Solid],
    /// Takes a point of the drawn bodies to where the formulas are, and its scale.
    back: (Transform, f64),
    d: &'a Drawing,
    size: f64,
    top: f64,
    known: Vec<Known>,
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
        bodies.push(if seed.is_multiple_of(3) {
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

// ------------------------------------------------------------------------- the findings

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame::WORLD.at(vec3(x, y, z))
}

fn drawn(b: Body, view: &View) -> Drawing {
    draw(&[b.into()], view, &Options::default()).unwrap()
}

/// Draws bodies that are given as formulas and asks the judge.
fn good(solids: &[Solid], view: View) {
    let b: Vec<Placed> = solids.iter().map(|s| s.body().unwrap().into()).collect();
    let d = draw(&b, &view, &Options::default()).unwrap();
    let judge = Judge::new(solids, &b, &Transform::IDENTITY, &d);
    let bad = judge.faults(&mut Rng::new(1), 400);
    assert!(bad.is_empty(), "{} faults, {}", bad.len(), bad[0]);
}

/// A ball above the rim of a round disc, seen from above. The ball hides the points of the
/// rim that are closer than its radius to its middle, and nothing else.
///
/// `Arc::off` divides by a slope that is zero in the middle of a circle. The rim passes the
/// middle of the ball, so the distance there is 1e15 and more, and `find_root` stops at once
/// at the wrong end. And in `general` a crossing where a circle starts is lost, because the
/// distance at 0 and at 2π differ in the last digit.
#[test]
#[ignore = "the rim of a disc is hidden or visible in the wrong places, or the drawing is refused"]
fn a_ball_hides_a_part_of_the_rim_below_it() {
    let far = 2.5f64;
    let mut wrong = vec![];
    for (x, y) in [(far, 0.0), (0.0, far), (-far, 0.0), (0.0, -far)] {
        let disc = cylinder(&Frame::WORLD, far, 1.0);
        let ball = sphere(&at(x, y, 3.0), 1.0);
        let all = [disc.into(), ball.into()];
        match draw(&all, &View::TOP, &Options { smooth: false, ..Options::default() }) {
            Err(e) => wrong.push(format!("ball at {x}, {y}: {e}")),
            Ok(d) => {
                let seen = d.lines.iter().filter(|l| l.visible && l.body == 0);
                let angle: f64 = seen.map(|l| (l.t1 - l.t0).abs()).sum();
                let want = std::f64::consts::TAU - 4.0 * (0.5f64 / far).asin();
                if (angle - want).abs() > 1e-6 {
                    wrong.push(format!("ball at {x}, {y}: {angle} visible instead of {want}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The same fault with an ellipse, in the view that is the default everywhere.
#[test]
#[ignore = "half of the rim of a cone is drawn hidden although nothing is in front of it"]
fn a_ball_over_the_base_of_a_cone() {
    let down = Frame { o: vec3(1.0, 1.0, -2.0), x: Vec3::X, y: -Vec3::Y, z: -Vec3::Z };
    good(&[Cone(down, 2.5, 0.0, 1.5), Ball(at(1.5, 0.0, 0.5), 1.0)], View::ISO);
}

/// The upper half of a ring is inside a block. Its outline goes into the block exactly where
/// one piece of it ends and the next begins. `pierce` throws away what it finds at the ends
/// of a piece, so the count of sheets is carried on into the block.
#[test]
#[ignore = "an outline inside a block is drawn visible"]
fn a_ring_that_goes_into_a_block() {
    let block = Block(at(-3.0, -3.0, 0.0), vec3(6.0, 6.0, 2.0));
    good(&[Ring(Frame::WORLD, 3.5, 1.5), block], View::along(vec3(0.0, -1.0, 1.0)));
}

/// The part of a ring inside a ball, a little off the view from the front. `turns` in `arc.rs`
/// follows a cubic that is off by 0.007 instead of the curve, finds that it has no turning
/// point, and concludes that the curve has none. Two crossings are missed.
#[test]
#[ignore = "1.6 mm of the border of the picture are drawn hidden"]
fn a_ring_inside_a_ball_from_nearly_the_front() {
    let ring =
        Ring(Frame { o: vec3(2.0, -0.5, 0.0), x: Vec3::Y, y: -Vec3::Z, z: -Vec3::X }, 2.0, 1.0);
    let both = And(Box::new(Ball(at(1.0, 1.0, 0.5), 3.5)), Box::new(ring));
    for tilt in [1e-7, 1e-6, 1e-5] {
        good(std::slice::from_ref(&both), View::along(vec3(-tilt, 1.0, -2.45 * tilt)));
    }
}

/// `Look::turning` takes the height of an edge for monotone when the directions at both ends
/// of a stretch agree. This edge bends to and fro in between, and both places where the face
/// turns are missed.
#[test]
#[ignore = "an edge that is behind its own face is drawn visible"]
fn an_edge_that_bends_to_and_fro() {
    let bad = judge(82639, 400).unwrap().unwrap();
    assert!(bad.is_empty(), "{} faults, {}", bad.len(), bad[0]);
}

/// A cone as a free-form surface, from the front: two circles from the side and two outlines.
/// One outline lies on the line between two patches. `without_pole` in `contour.rs` takes the
/// zeros there for a pole and divides them away.
#[test]
#[ignore = "one of the two outlines is missing, without an error"]
fn a_free_form_cone_has_two_outlines() {
    let b = cone(&Frame::WORLD, 11.55, 3.3, 8.91);
    let free = heartwood::convert::to_nurbs(&b).unwrap();
    let count = |b: &Body| {
        let d = draw(
            &[b.clone().into()],
            &View::FRONT,
            &Options { smooth: false, ..Options::default() },
        );
        d.unwrap().lines.len()
    };
    assert_eq!((count(&b), count(&free)), (4, 4));
}

/// Three blocks of one outline, each 0.8 millionths of a millimetre higher than the one before.
/// The first line gives way to the second because it is "level" with an earlier one, the second
/// one to the third, and the third to the first. "Level within ten tolerances" is no order.
#[test]
#[ignore = "the drawing is empty"]
fn three_blocks_that_are_nearly_equal() {
    let all =
        [0.0, 0.8e-6, 1.6e-6].map(|h| Placed::from(block(&Frame::WORLD, vec3(3.0, 4.0, 5.0 + h))));
    let d = draw(&all, &View::TOP, &Options::default()).unwrap();
    assert_eq!(d.lines.iter().filter(|l| l.visible).count(), 4);
}

/// One of the two wrong drawings that the note knows. The outline of the ring only touches the
/// end face of the rod. `Look::new` tilts the ring by the real angle of 1e-9 and not by `TILT`,
/// but the circles that are drawn belong to the angle zero.
#[test]
#[ignore = "an outline goes 2e-6 mm past the edge, which is twenty tolerances"]
fn an_outline_that_touches_an_edge() {
    let rod = Frame { o: vec3(1.0, 2.0, -1.0), x: Vec3::Z, y: -Vec3::X, z: -Vec3::Y };
    let ring = Frame { o: vec3(-2.0, -3.0, 0.0), x: -Vec3::Z, y: -Vec3::Y, z: -Vec3::X };
    let b = union(&cylinder(&rod, 2.0, 6.0), &torus(&ring, 5.0, 2.0)).unwrap();
    let d =
        drawn(b.clone(), &View::along(vec3(9.960724741630287e-10, 7.777393125477953e-10, -1.0)));
    for l in &d.lines {
        for i in 0..=100 {
            let p = d.point(l, i as f64 / 100.0);
            let off = heartwood::query::closest_point(&b, p).unwrap().dist;
            assert!(off < 2e-7, "{:?} is {off:e} away from the body at {p:?}", l.from);
        }
    }
}

/// A piece of an edge that is 2e-7 mm long in the picture runs backwards by rounding. `shape`
/// turns that into a whole circle.
#[test]
#[ignore = "a line of 2e-7 mm is drawn as a whole circle with a radius of 1.5 mm"]
fn a_short_line_is_no_circle() {
    let bad = judge(64440, 60).unwrap().unwrap();
    assert!(bad.is_empty(), "{} faults, {}", bad.len(), bad[0]);
}

/// A direction of view that was rounded to single precision is off an axis by about 5e-8.
/// Then the edges along the view are one to three tolerances long in the picture, and `see`
/// finds no place on them at which it can count.
#[test]
#[ignore = "one in twelve plain blocks is refused"]
fn a_block_from_nearly_the_front() {
    let mut rng = Rng::new(3);
    let mut refused = 0;
    for _ in 0..2000 {
        let mut u = |a: f64, b: f64| a + (b - a) * rng.unit();
        let b = block(&Frame::WORLD, vec3(u(1.0, 5.0), u(1.0, 5.0), u(1.0, 5.0)));
        let v = View::along(vec3(u(-6e-8, 6e-8), 1.0, u(-6e-8, 6e-8)));
        refused += draw(&[b.into()], &v, &Options::default()).is_err() as usize;
    }
    assert_eq!(refused, 0);
}

/// A free-form ball whose poles are in the outline.
#[test]
#[ignore = "refused in every view square to its axis when the radius is about 50 mm or more"]
fn a_free_form_ball_from_the_front() {
    let b = heartwood::convert::to_nurbs(&sphere(&Frame::WORLD, 95.92)).unwrap();
    for v in [View::FRONT, View::RIGHT, View::along(vec3(1.0, 1.0, 0.0))] {
        let d = draw(&[b.clone().into()], &v, &Options { smooth: false, ..Options::default() });
        assert_eq!(d.unwrap().lines.len(), 1);
    }
}

/// The header promises that chains of points and files are within the tolerance of the curve.
/// `Shape::outline` allows 64 points for each span of a spline.
#[test]
#[ignore = "with a tolerance of 0.01 the chain is off by 0.05 for a part of 5 m"]
fn chains_of_points_keep_the_tolerance() {
    let r = 1000.0;
    let a = cylinder(&at(0.0, 0.0, -2.0 * r), r, 4.0 * r);
    let b = cylinder(&Frame::from_zx(vec3(-2.0 * r, 0.0, 0.0), Vec3::X, Vec3::Y), 0.7 * r, 4.0 * r);
    let b = heartwood::convert::to_nurbs(&union(&a, &b).unwrap()).unwrap();
    let d = drawn(b, &View::along(vec3(-1.0, 1.3, -0.7)));
    let mut worst = 0.0f64;
    for l in &d.lines {
        let mut chain = vec![];
        l.shape.outline(0.01, &mut |p| chain.push(p));
        for i in 0..=2000 {
            let q = d.project(d.point(l, i as f64 / 2000.0));
            let off = chain.windows(2).map(|w| {
                let e = w[1] - w[0];
                let k = ((q - w[0]).dot(e) / e.dot(e).max(1e-300)).clamp(0.0, 1.0);
                (w[0] + e * k - q).norm()
            });
            worst = worst.max(off.fold(f64::MAX, f64::min));
        }
    }
    assert!(worst < 0.011, "{worst}");
}

/// Below the view from the front belongs the view from below with `x` still to the right, or
/// the parts of the drawing do not line up. Python has it so.
#[test]
#[ignore = "x runs to the left in the view from below, and Python and Rust differ"]
fn the_view_from_below_lines_up_with_the_front() {
    let [front, below] = [View::FRONT, View::BOTTOM].map(|v| v.frame().unwrap());
    assert!((front.x - below.x).norm() < 1e-12);
}

/// Dashes of 2.5 mm are longer than a part of 0.6 mm and invisible on one of 30 m. All layers
/// have one colour, so hidden lines look like visible ones there.
#[test]
#[ignore = "the dashes of a DXF file do not follow the size of the picture"]
fn dashes_of_a_dxf_file_follow_the_size() {
    let file = |s: f64| {
        let d = drawn(block(&Frame::WORLD, vec3(s, s, s)), &View::ISO);
        let text = heartwood::view::dxf(&d, 1e-3 * s);
        // The part of the file before the lines, which says how lines look.
        text.split("ENTITIES").next().unwrap().to_string()
    };
    assert_ne!(file(0.5), file(3e4));
}

/// The level that takes the place of zero can add a whole line and not only move one. This
/// stair has rounds below and above its wall, and the wall leans back by 1e-11, so every normal
/// points a little to the viewer above. A true outline does not exist, and one of 7 mm is
/// drawn. Nobody minds, because the wall is less than a tolerance wide in the picture. So this
/// test passes, and says what theorem 3 has to say.
#[test]
fn the_level_draws_an_outline_where_there_is_none() {
    use heartwood::sweep::{Profile, extrude};
    let side = Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Z, z: -Vec3::Y };
    let outlines = |lean: f64| {
        let x = 4.0 - 6.0 * lean;
        let mut d = Profile::on(side);
        d.move_to((0.0, 0.0)).line_to((10.0, 0.0)).line_to((10.0, 1.0)).line_to((5.0, 1.0));
        d.tangent_arc_to((4.0, 2.0)).line_to((x, 8.0)).tangent_arc_to((x - 1.0, 9.0));
        d.line_to((0.0, 9.0)).close();
        let b = extrude(&d.build().unwrap(), vec3(0.0, 7.0, 0.0)).unwrap();
        let least =
            b.faces().filter(|(_, f)| f.surface.is_plane()).map(|(_, f)| f.normal(Vec3::ZERO).z);
        let least = least.filter(|z| *z > 1e-15).fold(1.0, f64::min);
        let d = drawn(b, &View::TOP);
        (least, d.lines.iter().filter(|l| l.kind == Kind::Outline).count())
    };
    let (lean, count) = outlines(1e-11);
    assert!(lean > 0.5e-11 && lean < 2e-11 && count == 1);
    assert_eq!(outlines(1e-8).1, 0);
}

// ------------------------------------------- faults of the kernel that spoil drawings

/// A ring with a hole that touches the plane through its axis. In the column of that plane
/// `Chart::side_by_gap` finds the hole at a distance of zero and takes it for one ahead, but
/// the columns count it as passed. So half of a circle around the tube is "not in the face".
#[test]
#[ignore = "points of a ring are not on it, and edges behind it are drawn visible"]
fn a_hole_that_touches_the_middle_plane_of_a_ring() {
    let ring = subtract(&torus(&Frame::WORLD, 3.0, 2.0), &cylinder(&at(0.5, 3.0, -3.0), 0.5, 6.0))
        .unwrap();
    // On top of the ring, on its inner side.
    let up = (4.0f64 - 1.3 * 1.3).sqrt();
    let off = heartwood::query::closest_point(&ring, vec3(0.0, 1.7, up)).unwrap().dist;
    let below = block(&at(0.0, 1.5, -10.0), vec3(0.3, 0.4, 1.0));
    let d = draw(&[ring.into(), below.into()], &View::TOP, &Options::default()).unwrap();
    let seen = d.lines.iter().filter(|l| l.body == 1 && l.visible).count();
    assert!(off < 1e-9 && seen == 0, "{off} away, {seen} edges below are visible");
}

/// The same in one body, from the front.
#[test]
#[ignore = "the edges of a block behind a ring are drawn visible"]
fn a_block_half_way_through_a_ring() {
    let block = Block(at(-1.0, -1.5, 0.5), vec3(1.0, 3.5, 1.5));
    good(&[Or(Box::new(Ring(Frame::WORLD, 2.0, 1.5)), Box::new(block))], View::FRONT);
}

/// A quarter of a ring. After some moves a piece of its boundary with a length of zero comes
/// first, and `side_by_gap` decides from rounding. Then half of all points are on the wrong side.
#[test]
#[ignore = "after two of thirty moves half of the points beside the body are taken to be on it"]
fn a_quarter_of_a_ring_after_a_move() {
    let k = block(&at(-0.5, 0.5, -0.5), vec3(2.0, 2.0, 1.5));
    let b = intersect(&k, &torus(&at(-1.5, -0.5, -0.5), 2.0, 1.0)).unwrap();
    // On the ring, but far from the part that is left.
    let (u, v) = (0.001f64, 2.2628f64);
    let rho = 2.0 + v.cos();
    let p = vec3(-1.5 + rho * u.cos(), -0.5 + rho * u.sin(), -0.5 + v.sin());
    let mut rng = Rng::new(1);
    let mut wrong = 0;
    for k in 0..30 {
        let mut u = |x: f64| x * (2.0 * rng.unit() - 1.0);
        let turn = Transform::rotate(Vec3::ZERO, vec3(u(1.0), u(1.0), u(1.0)), u(3.0));
        let far = [0.0, 10.0, 1e3, 1e5][k % 4];
        let m = Transform::translate(vec3(u(far), u(far), u(far))).after(&turn);
        let d = heartwood::query::closest_point(&b.transformed(&m), m.point(p)).unwrap().dist;
        wrong += (d < 0.5) as usize;
    }
    assert_eq!(wrong, 0);
}

/// `chart::build` looks for turning points of an intersection curve only where the sign at two
/// neighbouring guide points differs. A curve that bends to and fro between them has two.
#[test]
#[ignore = "one ray in 150 is wrong, and one view in ten is refused"]
fn rays_through_a_ring_in_a_rod() {
    let ring =
        Ring(Frame { o: vec3(0.0, -0.5, 0.0), x: Vec3::Y, y: -Vec3::Z, z: -Vec3::X }, 2.5, 1.25);
    let rod =
        Rod(Frame { o: vec3(-1.0, 1.5, 1.0), x: Vec3::Z, y: -Vec3::X, z: -Vec3::Y }, 1.0, 5.25);
    let s = And(Box::new(ring), Box::new(rod));
    let b = s.body().unwrap();
    let mut rng = Rng::new(4);
    let mut wrong = 0;
    for _ in 0..4000 {
        let mut u = || 4.0 * (2.0 * rng.unit() - 1.0);
        let o = vec3(u(), u(), u());
        let d = (vec3(-1.0, -1.5, 1.0) + vec3(u(), u(), u()) * 0.3 - o).unit();
        let want: usize =
            s.spans(o, d).iter().map(|x| (x.0 > 0.0) as usize + (x.1 > 0.0) as usize).sum();
        wrong += (heartwood::query::ray(&b, o, d).len() != want) as usize;
    }
    assert_eq!(wrong, 0);
}

/// Two rings, one moved by 1 along its plane. The cut has a volume of 42.78.
#[test]
#[ignore = "the volume is 142.7, and `check` accepts the body"]
fn a_ring_less_a_ring() {
    let a = Frame { o: vec3(0.0, -1.5, -1.0), x: Vec3::X, y: -Vec3::Y, z: -Vec3::Z };
    let b = subtract(&torus(&a, 2.25, 1.5), &torus(&at(1.0, -1.5, -1.0), 2.25, 1.25)).unwrap();
    let v = heartwood::mass::volume(&b);
    assert!((v - 42.78).abs() < 0.05, "{v}");
}

#[test]
#[ignore = "an intersection curve needs two points"]
fn a_cone_less_a_ball_panics() {
    let f = Frame { o: vec3(-1.0, -1.5, -2.0), x: Vec3::Y, y: Vec3::Z, z: Vec3::X };
    let part = subtract(&cone(&f, 1.0, 0.0, 1.5), &sphere(&at(1.5, -0.5, -1.5), 1.5));
    let _ = part.and_then(|p| intersect(&p, &cylinder(&at(-1.0, 1.5, -0.5), 2.0, 4.5)));
}
