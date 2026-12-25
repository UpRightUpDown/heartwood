//! A judge for drawings that shares no code with them.
//!
//! It knows the picture only through rays from the viewer into the bodies, which
//! `heartwood::query` answers. It asks two questions.
//!
//! - Is each line where it should be, and is it visible or hidden as the drawing says? Two
//!   rays right beside a point of the line tell how much lies in front of it.
//! - Is every line there? Two rays at a small distance from each other pass through the same
//!   faces, or there is a line between them. Halving the distance finds the place, and the
//!   drawing must have a line there, a visible one if the first face changes.
#![allow(dead_code)]

use heartwood::audit::Rng;
use heartwood::audit::winding;
use heartwood::math::{Vec2, Vec3, vec::vec2};
use heartwood::query::{closest_point, ray};
use heartwood::view::{Drawing, From, Line};
use heartwood::{Body, Placed};

/// What a ray meets, from the viewer inwards: body, face, whether it goes in, height.
type Hits = Vec<(usize, u32, bool, f64)>;

pub struct Judge<'a> {
    bodies: Vec<&'a Body>,
    d: &'a Drawing,
    lines: Vec<Known<'a>>,
    top: f64,
    size: f64,
    /// Bodies may reach into each other, so the order of hits can change anywhere.
    mixed: bool,
}

struct Known<'a> {
    line: &'a Line,
    lo: Vec2,
    hi: Vec2,
    points: Vec<Vec2>,
}

fn dist(a: Vec2, b: Vec2) -> f64 {
    (a - b).norm()
}

impl<'a> Judge<'a> {
    pub fn new(bodies: &'a [Placed], d: &'a Drawing) -> Judge<'a> {
        let bodies: Vec<&Body> = bodies.iter().map(|b| b.body()).collect();
        let (mut top, mut size) = (f64::NEG_INFINITY, 0.0f64);
        for b in &bodies {
            let bb = b.bbox();
            for c in bb.corners() {
                top = top.max(c.dot(d.frame.z));
            }
            size = size.max(bb.diagonal());
        }
        let lines = d
            .lines
            .iter()
            .map(|line| {
                let points: Vec<Vec2> =
                    (0..=64).map(|i| d.project(d.point(line, i as f64 / 64.0))).collect();
                let step = points.windows(2).map(|w| dist(w[0], w[1])).fold(0.0, f64::max);
                let mut k = Known { line, lo: points[0], hi: points[0], points };
                for p in &k.points {
                    k.lo = vec2(k.lo.x.min(p.x), k.lo.y.min(p.y));
                    k.hi = vec2(k.hi.x.max(p.x), k.hi.y.max(p.y));
                }
                k.lo -= vec2(step, step);
                k.hi += vec2(step, step);
                k
            })
            .collect();
        let mixed = bodies.len() > 1;
        Judge { bodies, d, lines, top: top + 1.0 + 0.1 * size, size, mixed }
    }

    fn hits(&self, q: Vec2) -> Hits {
        let f = &self.d.frame;
        let o = f.x * q.x + f.y * q.y + f.z * self.top;
        let mut out: Hits = Vec::new();
        for (k, b) in self.bodies.iter().enumerate() {
            out.extend(ray(b, o, -f.z).iter().map(|h| (k, h.face.0, h.enters, self.top - h.t)));
        }
        out.sort_by(|a, b| b.3.total_cmp(&a.3).then(a.0.cmp(&b.0)));
        out
    }

    /// Whether the solid angle agrees with a ray about what is inside. The kernel answers
    /// rays, so it can be wrong about them, and then the drawing is not to blame.
    fn sure(&self, q: Vec2) -> bool {
        let f = &self.d.frame;
        let at = |h: f64| f.x * q.x + f.y * q.y + f.z * h;
        let o = at(self.top);
        self.bodies.iter().all(|b| {
            let hits = ray(b, o, -f.z);
            let low = self.top - 4.0 * (self.size + 1.0) - 2.0 * self.top.abs();
            let mut all = vec![self.top];
            all.extend(hits.iter().map(|h| self.top - h.t));
            all.push(low);
            // Rays can also miss a part completely.
            let (hi, lo) =
                b.bbox().corners().iter().fold((f64::NEG_INFINITY, f64::INFINITY), |r, c| {
                    (r.0.max(c.dot(f.z)), r.1.min(c.dot(f.z)))
                });
            let missed = (0..60).any(|k| {
                let h = lo + (hi - lo) * (k as f64 + 0.4831) / 60.0;
                let inside = hits.iter().filter(|x| self.top - x.t > h).count() % 2 == 1;
                let close = hits.iter().any(|x| (self.top - x.t - h).abs() < 1e-3 * self.size);
                !close && (winding(b, at(h)) > 0.5) != inside
            });
            if missed {
                return false;
            }
            all.windows(2).enumerate().all(|(i, w)| {
                // The middle, and two places off it, of each stretch between two hits.
                w[0] - w[1] < 1e-6 * self.size
                    || [0.5, 0.21, 0.83].iter().all(|x| {
                        let inside = winding(b, at(w[0] + (w[1] - w[0]) * x)) > 0.5;
                        inside == (i % 2 == 1)
                    })
            })
        })
    }

    /// Solid angles at both places, halfway between the hits.
    fn between(&self, p: Vec2, q: Vec2) -> Vec<f64> {
        let f = &self.d.frame;
        let mut all: Vec<f64> = self.hits(p).iter().chain(&self.hits(q)).map(|h| h.3).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        let at = |x: Vec2, h: f64| f.x * x.x + f.y * x.y + f.z * h;
        let sum = |p| self.bodies.iter().map(|b| winding(b, p)).sum::<f64>();
        all.windows(2).flat_map(|w| [p, q].map(|x| sum(at(x, 0.5 * (w[0] + w[1]))))).collect()
    }

    /// The same for two rays next to each other: what one of them finds between two of its
    /// hits, the solid angle has to find at the other one, if the other one finds it, too.
    fn sure_pair(&self, p: Vec2, q: Vec2) -> bool {
        let f = &self.d.frame;
        let (hp, hq) = (self.hits(p), self.hits(q));
        let mut all: Vec<f64> = hp.iter().chain(&hq).map(|h| h.3).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        all.windows(2).filter(|w| w[0] - w[1] > 1e-5 * self.size).all(|w| {
            let h = 0.5 * (w[0] + w[1]);
            [(p, &hp), (q, &hq)].iter().all(|(x, hits)| {
                let at = f.x * x.x + f.y * x.y + f.z * h;
                self.bodies.iter().enumerate().all(|(k, b)| {
                    let n = hits.iter().filter(|t| t.0 == k && t.3 > h).count();
                    (winding(b, at) > 0.5) == (n % 2 == 1)
                })
            })
        })
    }

    /// Distance from a point of the picture to the closest line.
    fn closest(&self, q: Vec2, within: f64, wanted: impl Fn(&Line) -> bool) -> f64 {
        let mut best = f64::INFINITY;
        for k in self.lines.iter().filter(|k| wanted(k.line)) {
            let out = q.x < k.lo.x - within
                || q.y < k.lo.y - within
                || q.x > k.hi.x + within
                || q.y > k.hi.y + within;
            if out {
                continue;
            }
            // Refine around the closest stretches between known points.
            let n = k.points.len() - 1;
            let mut order: Vec<(f64, usize)> = (0..n)
                .map(|i| {
                    let (a, b) = (k.points[i], k.points[i + 1]);
                    let e = b - a;
                    let x = ((q - a).dot(e) / e.dot(e).max(1e-300)).clamp(0.0, 1.0);
                    (dist(a + e * x, q), i)
                })
                .collect();
            order.sort_by(|a, b| a.0.total_cmp(&b.0));
            for &(_, i) in order.iter().take(4) {
                let (mut a, mut b) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
                let at = |x: f64| dist(self.d.project(self.d.point(k.line, x)), q);
                for _ in 0..60 {
                    let (x, y) = (a + 0.382 * (b - a), a + 0.618 * (b - a));
                    if at(x) < at(y) { b = y } else { a = x }
                }
                best = best.min(at(0.5 * (a + b)));
            }
        }
        best
    }

    /// Whether something lies in front of the height `h` beside a line. What belongs to the
    /// line itself comes closer to it as the ray does. Another sheet can touch the line in a
    /// point, and close to that nothing can be said.
    fn covered(&self, l: &Line, p: Vec2, side: Vec2, h: f64, near: f64) -> Option<bool> {
        let own = |body: usize, face: u32| {
            body == l.body
                && match l.from {
                    From::Edge(e) => {
                        self.bodies[body].edge(e).uses.iter().any(|u| u.face.0 == face)
                    }
                    From::Face(f) => f.0 == face,
                }
        };
        // Heights of the places where the rays go into matter, above the line.
        let above = |d: f64| -> Hits {
            let mut h1 = self.hits(p + side * d);
            h1.retain(|t| t.2 && t.3 - h > 1e-9 * self.size.max(1.0));
            h1
        };
        let (far, close) = (above(0.1 * near), above(0.01 * near));
        let mut clear = true;
        for c in &close {
            // The same sheet ten times farther away.
            let gap = c.3 - h;
            let same = far.iter().filter(|b| (b.0, b.1) == (c.0, c.1)).map(|b| gap / (b.3 - h));
            let k =
                same.fold(0.0, |a: f64, k| if (k - 1.0).abs() < (a - 1.0).abs() { k } else { a });
            if (0.7..1.4).contains(&k) {
                return Some(true);
            }
            clear &= k > 0.0 && k < 0.5 && own(c.0, c.1);
        }
        clear.then_some(false)
    }

    /// Everything that is wrong, as text, up to a few entries. `asks` is the number of rays
    /// beside lines and of pairs of rays anywhere.
    pub fn faults(&self, rng: &mut Rng, asks: usize) -> Vec<String> {
        let mut bad = Vec::new();
        self.beside(rng, asks, &mut bad);
        self.anywhere(rng, asks, &mut bad);
        bad
    }

    fn beside(&self, rng: &mut Rng, asks: usize, bad: &mut Vec<String>) {
        if self.lines.is_empty() {
            return;
        }
        let near = 1e-5 * self.size;
        let each = (asks / self.lines.len()).max(1);
        for k in &self.lines {
            for _ in 0..each {
                let x = 0.02 + 0.96 * rng.unit();
                let p = self.d.point(k.line, x);
                let q = self.d.project(p);
                let h = p.dot(self.d.frame.z);
                let body = self.bodies[k.line.body];
                if !closest_point(body, p).is_some_and(|c| c.dist < 1e-6) {
                    bad.push(format!("a point {p:?} of {:?} is not on its body", k.line.from));
                }
                if let From::Face(f) = k.line.from {
                    let s = body.face(f).normal(p).dot(self.d.frame.z).abs();
                    if s > 1e-5 {
                        bad.push(format!("the outline of {f:?} at {p:?} has the slope {s:e}"));
                    }
                }
                let step = 1e-6;
                let along = self.d.project(self.d.point(k.line, x + step))
                    - self.d.project(self.d.point(k.line, x - step));
                if along.norm() < 1e-9 * self.size * step.max(1e-6) {
                    continue;
                }
                let side = vec2(-along.y, along.x) / along.norm();
                // Close to another line two rays say nothing about this one.
                let me: *const Line = k.line;
                if self.closest(q, 3.0 * near, |l| !std::ptr::eq(l, me)) < 3.0 * near {
                    continue;
                }
                let two = [side, side * -1.0].map(|s| self.covered(k.line, q, s, h, near));
                let want = match two {
                    [Some(false), _] | [_, Some(false)] => true,
                    [Some(true), Some(true)] => false,
                    _ => continue,
                };
                let near_by = [side, side * -1.0, side * 0.1, side * -0.1].map(|s| q + s * near);
                if want != k.line.visible && !near_by.iter().all(|q| self.sure(*q)) {
                    bad.push("KERNEL: rays and solid angles differ".into());
                } else if want != k.line.visible {
                    let say = |v: bool| if v { "visible" } else { "hidden" };
                    bad.push(format!(
                        "{:?} {:?} is {} at {x:.3} {q:?} height {h:.4}, drawn as {} (body {} t {}..{} hits {:?} {:?})",
                        k.line.kind,
                        k.line.from,
                        say(want),
                        say(k.line.visible),
                        k.line.body,
                        k.line.t0,
                        k.line.t1,
                        self.hits(q + side * (0.01 * near)),
                        self.hits(q - side * (0.01 * near))
                    ));
                }
            }
        }
    }

    fn anywhere(&self, rng: &mut Rng, asks: usize, bad: &mut Vec<String>) {
        let (lo, hi) = {
            let mut b =
                (vec2(f64::INFINITY, f64::INFINITY), vec2(f64::NEG_INFINITY, f64::NEG_INFINITY));
            for body in &self.bodies {
                for c in body.bbox().corners() {
                    let q = self.d.project(c);
                    b.0 = vec2(b.0.x.min(q.x), b.0.y.min(q.y));
                    b.1 = vec2(b.1.x.max(q.x), b.1.y.max(q.y));
                }
            }
            b
        };
        let names = |h: &Hits| h.iter().map(|x| (x.0, x.1, x.2)).collect::<Vec<_>>();
        let first = |h: &Hits| h.first().map(|x| (x.0, x.1));
        for _ in 0..asks {
            let a = vec2(lo.x + (hi.x - lo.x) * rng.unit(), lo.y + (hi.y - lo.y) * rng.unit());
            let far = self.size * 10f64.powf(-0.5 - 2.5 * rng.unit());
            let t = rng.unit() * 6.3;
            let b = a + vec2(t.cos(), t.sin()) * far;
            let (ha, hb) = (self.hits(a), self.hits(b));
            for visible in [false, true] {
                let same = |x: &Hits, y: &Hits| {
                    if visible { first(x) == first(y) } else { names(x) == names(y) }
                };
                if self.mixed || same(&ha, &hb) {
                    continue;
                }
                let (mut p, mut q, hp) = (a, b, &ha);
                for _ in 0..60 {
                    let m = (p + q) * 0.5;
                    if same(hp, &self.hits(m)) {
                        p = m
                    } else {
                        q = m
                    }
                    if dist(p, q) < 1e-9 {
                        break;
                    }
                }
                // A sheet of matter thinner than the kernel can tell ends where the rays lose
                // it, and not at its border.
                let (one, two) = (self.hits(p), self.hits(q));
                let more = if one.len() > two.len() { &one } else { &two };
                if more.windows(2).any(|w| (w[0].3 - w[1].3).abs() < 1e-6) {
                    continue;
                }
                let d = self.closest(q, 3e-6, |l| l.visible || !visible);
                if d > 3e-6
                    && !(self.sure_pair(p, q)
                        && self.sure(p)
                        && self.sure(q)
                        && self.sure(a)
                        && self.sure(b))
                {
                    bad.push("KERNEL: rays and solid angles differ".into());
                } else if d > 3e-6 {
                    let kind = if visible { "visible " } else { "" };
                    bad.push(format!(
                        "no {kind}line at {q:?} between {:?} and {:?} (closest {d:e}) heights {:?} solid angles {:?}",
                        names(&self.hits(p)),
                        names(&self.hits(q)),
                        self.hits(p).iter().chain(&self.hits(q)).map(|h| h.3).collect::<Vec<_>>(),
                        self.between(p, q)
                    ));
                }
            }
            if bad.len() > 20 {
                return;
            }
        }
    }
}

/// A direction from a list that mixes special ones with any.
pub fn direction(rng: &mut Rng, k: usize) -> Vec3 {
    let r = |rng: &mut Rng| 2.0 * rng.unit() - 1.0;
    let any = Vec3::new(r(rng), r(rng), r(rng));
    match k % 8 {
        0 => Vec3::new(0.0, 0.0, -1.0),
        1 => Vec3::new(0.0, 1.0, 0.0),
        2 => Vec3::new(-1.0, 0.0, 0.0),
        3 => Vec3::new(-1.0, 1.0, -1.0),
        4 => Vec3::new(0.0, 1.0, 0.0) + any * 1e-6,
        5 => Vec3::new(0.0, 0.0, -1.0) + any * 1e-9,
        _ => any,
    }
}
