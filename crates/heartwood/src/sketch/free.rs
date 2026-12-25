//! Contacts that have no closed form: those of splines and ellipses with
//! everything, and of a spline with itself.
//!
//! Both curves are cut into ever smaller pieces, and each pair of pieces ends in
//! one of these ways:
//!
//! - The hulls are more than the tolerance apart. There is no contact.
//! - No direction of one piece is a direction of the other. Then they cross at most
//!   once. If Newton's method finds a crossing within both, it is the only one, and
//!   if an end of one curve is known to lie on the other here, that is the only one.
//! - Both start at a common end and leave to opposite sides. That end is the only
//!   contact.
//! - Both run along one direction, and the differences of their control points show
//!   that they are apart, or together, all the way.
//! - Both are straight to a small part of the tolerance. For two straight pieces the
//!   stretch in which they are together has a formula.
//!
//! So nothing is sampled, and no small loop between two crossings is missed.
//! Stretches that go on from one pair of pieces to the next are joined at the end.

use super::curve::{closest, noise};
use super::meet::{BOTH, FAR, Hit, NO_END, Touch};
use super::{Fault, SketchError};
use crate::TOL;
use crate::math::poly::find_root;
use crate::math::vec::vec2;
use crate::math::{Vec2, atan2, powf, powi, sin_cos};
use crate::sweep::profile::{Segment, Shape, dist, norm2, perp};
use crate::sweep::spline::{self, Fan, Net, halves, place};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::PI;

/// Directions within a fan of this width all go forward along its middle.
const NARROW: f64 = 2.0;

/// A piece that strays from its chord by less than this counts as straight.
const STRAIGHT: f64 = 0.05 * TOL;

/// Pieces of this size are not cut any further.
const SMALL: f64 = 0.01 * TOL;

/// Two curves that are together for longer than this without an end share a piece,
/// and shorter ones a point. Circles with a radius of 1 m that touch are together for
/// about 0.03 mm.
const LONG: f64 = 0.1;

/// Pairs of pieces that may be looked at for two curves. A crossing takes about ten
/// and a touch a few hundred. Only curves that run side by side take more.
const PAIRS: usize = 60_000;

/// A piece of a curve, from the parameter `t0` to `t1`. All of the curve goes from
/// 0 to 1.
#[derive(Clone, Debug)]
struct Bit {
    net: Net,
    t0: f64,
    t1: f64,
    lo: Vec2,
    hi: Vec2,
    fan: Fan,
    /// How far the piece strays from its chord.
    off: f64,
}

impl Bit {
    fn new(net: Net, t0: f64, t1: f64) -> Bit {
        let (a, b) = (place(&net[0]), place(&net[net.len() - 1]));
        let (mut lo, mut hi) = (vec2(a.x.min(b.x), a.y.min(b.y)), vec2(a.x.max(b.x), a.y.max(b.y)));
        let mut off = 0.0f64;
        for h in &net[1..net.len() - 1] {
            let p = place(h);
            lo = vec2(lo.x.min(p.x), lo.y.min(p.y));
            hi = vec2(hi.x.max(p.x), hi.y.max(p.y));
            off = off.max(dist(p, on_chord(p, a, b).1));
        }
        let fan = Fan::of(&net);
        Bit { net, t0, t1, lo, hi, fan, off }
    }
    fn split(&self) -> [Bit; 2] {
        let [l, r] = halves(&self.net);
        let m = 0.5 * (self.t0 + self.t1);
        [Bit::new(l, self.t0, m), Bit::new(r, m, self.t1)]
    }
    fn size(&self) -> f64 {
        dist(self.lo, self.hi)
    }
    fn ends(&self) -> [Vec2; 2] {
        [place(&self.net[0]), place(&self.net[self.net.len() - 1])]
    }
    #[inline]
    fn has(&self, t: f64) -> bool {
        t >= self.t0 && t <= self.t1
    }
    #[inline]
    fn at(&self, x: f64) -> f64 {
        self.t0 + (self.t1 - self.t0) * x
    }
    /// The piece between two of its parameters.
    fn clip(&self, a: f64, b: f64) -> Bit {
        let l = self.t1 - self.t0;
        let mut net = self.net.clone();
        let x1 = (b - self.t0) / l;
        if b < self.t1 {
            net = cut(&net, x1)[0].clone();
        }
        if a > self.t0 {
            net = cut(&net, (a - self.t0) / l / if b < self.t1 { x1 } else { 1.0 })[1].clone();
        }
        Bit::new(net, a, b)
    }
}

/// Both parts of a piece.
fn cut(net: &Net, x: f64) -> [Net; 2] {
    let n = net.len();
    let mut right = net.clone();
    let mut left: Net = SmallVec::with_capacity(n);
    for k in 0..n {
        left.push(right[0]);
        for i in 0..n - 1 - k {
            let (a, b) = (right[i], right[i + 1]);
            right[i] = std::array::from_fn(|l| a[l] * (1.0 - x) + b[l] * x);
        }
    }
    [left, right]
}

/// The point at a fraction of a piece, with two derivatives by the fraction.
fn jet(net: &Net, x: f64) -> [Vec2; 3] {
    let n = net.len();
    let p = (n - 1) as f64;
    let mut w = net.clone();
    let mut second = [0.0; 3];
    let mut first = [0.0; 3];
    for k in 1..n {
        let left = n - k;
        if left == 2 {
            second = std::array::from_fn(|l| p * (p - 1.0) * (w[2][l] - 2.0 * w[1][l] + w[0][l]));
        }
        if left == 1 {
            first = std::array::from_fn(|l| p * (w[1][l] - w[0][l]));
        }
        for i in 0..left {
            let (a, b) = (w[i], w[i + 1]);
            w[i] = std::array::from_fn(|l| a[l] * (1.0 - x) + b[l] * x);
        }
    }
    let h = w[0];
    let at = vec2(h[0], h[1]) / h[2];
    let d = (vec2(first[0], first[1]) - at * first[2]) / h[2];
    let dd = (vec2(second[0], second[1]) - d * (2.0 * first[2]) - at * second[2]) / h[2];
    [at, d, dd]
}

/// The place on a chord that is closest to `p`, as a fraction and a point.
fn on_chord(p: Vec2, a: Vec2, b: Vec2) -> (f64, Vec2) {
    let d = b - a;
    let l2 = norm2(d);
    let k = if l2 > 0.0 { ((p - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (k, a + d * k)
}

/// The pieces of the free-form curves and ellipses among the segments.
pub(super) struct Pool(Vec<Vec<Bit>>);

impl Pool {
    pub fn new(segs: &[Segment]) -> Pool {
        let free = |s: &Segment| matches!(s.shape, Shape::Spline(_) | Shape::Ellipse { .. });
        if !segs.iter().any(free) {
            return Pool(Vec::new());
        }
        Pool(crate::par::map(segs, 300, |s| if free(s) { bits(s) } else { Vec::new() }))
    }
}

fn bits(s: &Segment) -> Vec<Bit> {
    let nets = spline::nets_of(s);
    if let Shape::Spline(c) = &s.shape {
        let (a, b) = c.domain();
        let t = |t: f64| if t >= b { 1.0 } else { (t - a) / (b - a) };
        return nets
            .into_iter()
            .zip(c.breaks().windows(2))
            .map(|(n, w)| Bit::new(n, t(w[0]), t(w[1])))
            .collect();
    }
    let n = nets.len() as f64;
    let part = |(k, net)| Bit::new(net, k as f64 / n, (k + 1) as f64 / n);
    nets.into_iter().enumerate().map(part).collect()
}

/// Between shares of a segment and the parameters of its pieces. They differ for
/// arcs, whose pieces are fractions of polynomials.
struct Scale {
    pieces: f64,
    /// The tangent of a quarter of the angle of a piece, or zero.
    half: f64,
}

impl Scale {
    fn new(s: &Segment, pieces: usize) -> Scale {
        let sweep = match s.shape {
            Shape::Arc { sweep, .. } | Shape::Ellipse { sweep, .. } => sweep.abs(),
            _ => 0.0,
        };
        let pieces = pieces as f64;
        let (sn, cs) = sin_cos(0.25 * sweep / pieces);
        Scale { pieces, half: sn / cs }
    }
    fn convert(&self, t: f64, f: impl Fn(f64) -> f64) -> f64 {
        if self.half == 0.0 {
            return t;
        }
        let k = (t * self.pieces).floor().min(self.pieces - 1.0);
        // From -1 to 1 along the piece.
        let x = 2.0 * (t * self.pieces - k) - 1.0;
        (k + 0.5 * (f(x) + 1.0)) / self.pieces
    }
    fn to_share(&self, t: f64) -> f64 {
        self.convert(t, |x| atan2(self.half * x, 1.0) / atan2(self.half, 1.0))
    }
    fn to_param(&self, u: f64) -> f64 {
        self.convert(u, |x| {
            let (s, c) = sin_cos(atan2(self.half, 1.0) * x);
            s / c / self.half
        })
    }
}

/// A connected part of both curves in which they are together.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    t: [f64; 2],
    s: [f64; 2],
    /// The best place in it, and whether nothing better can come: the curves cross or
    /// are parallel there.
    best: [f64; 2],
    at: Vec2,
    gap: f64,
    sure: bool,
}

impl Stretch {
    fn meets(&self, o: &Stretch) -> bool {
        let near = |a: [f64; 2], b: [f64; 2]| {
            let pad = 1e-12 + 0.02 * (a[1] - a[0]).min(b[1] - b[0]);
            a[0] <= b[1] + pad && b[0] <= a[1] + pad
        };
        near(self.t, o.t) && near(self.s, o.s)
    }
    fn join(&mut self, o: &Stretch) {
        if (o.sure, -o.gap) > (self.sure, -self.gap) {
            (self.best, self.at, self.gap, self.sure) = (o.best, o.at, o.gap, o.sure);
        }
        self.t = [self.t[0].min(o.t[0]), self.t[1].max(o.t[1])];
        self.s = [self.s[0].min(o.s[0]), self.s[1].max(o.s[1])];
    }
}

/// An end on the other curve, in parameters. `both` when it is an end of both.
#[derive(Clone, Copy, Debug)]
struct Known {
    t: f64,
    s: f64,
    both: bool,
}

/// Finds the contacts of two curves of which at least one is a spline or an
/// ellipse, except for the ends that are known already.
pub(super) fn meet(
    segs: &[Segment],
    pool: &Pool,
    i: u32,
    j: u32,
    touches: &[Touch],
    out: &mut Vec<Hit>,
) -> Result<(), SketchError> {
    let (p, q) = (&segs[i as usize], &segs[j as usize]);
    let (mut made_p, mut made_q) = (Vec::new(), Vec::new());
    let pieces = |k: u32, s: &Segment, made: &mut Vec<Bit>| {
        if pool.0[k as usize].is_empty() {
            *made = bits(s);
        }
    };
    pieces(i, p, &mut made_p);
    pieces(j, q, &mut made_q);
    let mut a: &[Bit] = if made_p.is_empty() { &pool.0[i as usize] } else { &made_p };
    let mut b: &[Bit] = if made_q.is_empty() { &pool.0[j as usize] } else { &made_q };
    let (sp, sq) = (Scale::new(p, a.len()), Scale::new(q, b.len()));
    let known: SmallVec<[Known; 4]> = touches
        .iter()
        .map(|x| Known {
            t: sp.to_param(x.u),
            s: sq.to_param(x.v),
            both: (x.u == 0.0 || x.u == 1.0) && (x.v == 0.0 || x.v == 1.0),
        })
        .collect();
    let runs = shared_runs(p, q, a, b, &known);
    let (cut_a, cut_b);
    if !runs.is_empty() {
        cut_a = cut_at(a, runs.iter().flat_map(|r| r[0]));
        cut_b = cut_at(b, runs.iter().flat_map(|r| r[1]));
        (a, b) = (&cut_a, &cut_b);
    }
    let shared = |a: &Bit, b: &Bit| {
        let within = |r: [f64; 2], x: &Bit| r[0].min(r[1]) <= x.t0 && x.t1 <= r[0].max(r[1]);
        runs.iter().any(|r| within(r[0], a) && within(r[1], b))
    };
    let mut todo: Vec<(Bit, Bit)> = Vec::new();
    for x in a {
        for y in b {
            if gap(x, y) <= TOL && !shared(x, y) {
                todo.push((x.clone(), y.clone()));
            }
        }
    }
    let mut found: Vec<Stretch> = Vec::new();
    let mut looks = 0;
    while let Some((x, y)) = todo.pop() {
        looks += 1;
        if looks > PAIRS {
            return Err(SketchError::SideBySide(p.id.wire, q.id.wire));
        }
        look(x, y, &known, &mut todo, &mut found);
    }
    for x in joined(found) {
        let inside = |r: [f64; 2], t: f64| t >= r[0] - 1e-12 && t <= r[1] + 1e-12;
        if known.iter().any(|k| inside(x.t, k.t) && inside(x.s, k.s)) {
            // The contact at that end has its stretch from here.
            let ends = x.t.map(|t| p.point_at(sp.to_share(t.clamp(0.0, 1.0))));
            let wide = dist(ends[0], ends[1]);
            if wide > FAR {
                for (k, touch) in known.iter().zip(touches) {
                    if !(inside(x.t, k.t) && inside(x.s, k.s)) {
                        continue;
                    }
                    let (u, v, at) = (touch.u, touch.v, touch.at);
                    out.push(Hit { i, j, u, v, at, wide, off: 0.0, end: BOTH });
                }
            }
            continue;
        }
        let (u, v) = (sp.to_share(x.best[0]), sq.to_share(x.best[1]));
        let ends = x.t.map(|t| p.point_at(sp.to_share(t.clamp(0.0, 1.0))));
        let wide = 0.5 * dist(ends[0], ends[1]);
        if wide > 0.5 * LONG {
            // They run together for a while. Each end of the stretch gets a node, and
            // what is between becomes one piece.
            let same = {
                let q = |k: usize| q.point_at(sq.to_share(x.s[k].clamp(0.0, 1.0)));
                dist(ends[0], q(0)) <= dist(ends[0], q(1))
            };
            // The ends of the stretch are known for each curve on its own, and they can
            // differ along the curves. So the place on the second one is the closest to
            // that on the first. Where that is farther away than two that are together
            // can be, there is no such stretch, and one contact has to do.
            let nodes = [0, 1].map(|k| {
                let u = sp.to_share(x.t[k].clamp(0.0, 1.0));
                let a = p.point_at(u);
                let guess = sq.to_share(x.s[if same { k } else { 1 - k }].clamp(0.0, 1.0));
                let (v, b) = [(guess, q.point_at(guess)), closest(q, a)]
                    .into_iter()
                    .min_by(|x, y| dist(x.1, a).total_cmp(&dist(y.1, a)))
                    .expect("two places");
                let off = 0.5 * dist(a, b);
                Hit { i, j, u, v, at: a.lerp(b, 0.5), wide: TOL, off, end: NO_END }
            });
            if nodes.iter().all(|h| h.off <= TOL) {
                out.extend(nodes);
                continue;
            }
        }
        // Where they only touch, the place is known along each curve no better than the
        // stretch is long. The closest place on the second one belongs to that on the first.
        let (a, b) = (p.point_at(u), q.point_at(v));
        if dist(a, b) > TOL || dist(a, x.at) > TOL {
            let (v, b) = closest(q, a);
            let gap = dist(a, b);
            // It is farther only if the stretch came from rounding. The first guess is as
            // good then, and the piece that has to follow it is looked at once more.
            if gap <= TOL {
                let at = a.lerp(b, 0.5);
                out.push(Hit { i, j, u, v, at, wide, off: 0.5 * gap, end: NO_END });
                continue;
            }
        }
        out.push(Hit { i, j, u, v, at: x.at, wide, off: 0.5 * x.gap, end: NO_END });
    }
    Ok(())
}

/// Finds where a spline runs into itself.
pub(super) fn alone(
    segs: &[Segment],
    pool: &Pool,
    i: u32,
    out: &mut Vec<Hit>,
) -> Result<(), SketchError> {
    let s = &segs[i as usize];
    if !matches!(s.shape, Shape::Spline(_)) {
        return Ok(());
    }
    let all = &pool.0[i as usize];
    // Nothing turns far enough to come back.
    let round = all[1..].iter().fold(all[0].fan, |f, b| f.with(&b.fan));
    if round.width() <= NARROW {
        return Ok(());
    }
    let ring = s.is_ring();
    let mut todo: Vec<(Bit, Bit)> = Vec::new();
    let mut single: Vec<Bit> = Vec::new();
    for (k, x) in all.iter().enumerate() {
        single.push(x.clone());
        if all.get(k + 1).is_some_and(|y| turns_back(x, y)) {
            return Err(SketchError::Curve(s.id.wire, Fault::Cusp));
        }
        for y in &all[k + 1..] {
            if gap(x, y) <= TOL {
                todo.push((x.clone(), y.clone()));
            }
        }
    }
    while let Some(x) = single.pop() {
        if x.fan.width() <= NARROW {
            continue;
        }
        if x.size() <= SMALL {
            return Err(SketchError::Curve(s.id.wire, Fault::Cusp));
        }
        let [l, r] = x.split();
        if turns_back(&l, &r) {
            return Err(SketchError::Curve(s.id.wire, Fault::Cusp));
        }
        todo.push((l.clone(), r.clone()));
        single.extend([l, r]);
    }
    let mut found: Vec<Stretch> = Vec::new();
    let mut looks = 0;
    while let Some((x, y)) = todo.pop() {
        looks += 1;
        if looks > PAIRS {
            return Err(SketchError::SideBySide(s.id.wire, s.id.wire));
        }
        // Where one goes on from the other they are together, of course.
        let next = x.t1 == y.t0 && x.fan.with(&y.fan).width() <= NARROW;
        let around = ring && x.t0 == 0.0 && y.t1 == 1.0 && y.fan.with(&x.fan).width() <= NARROW;
        if next || around {
            continue;
        }
        look(x, y, &[], &mut todo, &mut found);
    }
    for x in joined(found) {
        let pad = 1e-12;
        let start = x.t[0] <= pad;
        let end = x.s[1] >= 1.0 - pad;
        if x.t[1] + pad >= x.s[0] || start && end {
            // The two sides of a hairpin that is narrower than the tolerance.
            let ends = [x.t[0], x.s[1]].map(|t| s.point_at(t.clamp(0.0, 1.0)));
            let middle = s.point_at(if start && end { 0.0 } else { x.s[0].clamp(0.0, 1.0) });
            if !(start && end) && ends.iter().all(|&e| dist(e, middle) > 100.0 * TOL) {
                return Err(SketchError::Curve(s.id.wire, Fault::Cusp));
            }
            continue;
        }
        let (mut hit, wide) = {
            let ends = x.t.map(|t| s.point_at(t.clamp(0.0, 1.0)));
            let wide = 0.5 * dist(ends[0], ends[1]);
            (
                Hit { i, j: i, u: x.best[0], v: x.best[1], at: x.at, wide, off: 0.0, end: NO_END },
                wide,
            )
        };
        hit.off = 0.5 * x.gap;
        // An end that lies on the curve itself.
        for (is, e, k) in [(start, s.a, 0u8), (end, s.b, 1)] {
            if is {
                let other = if k == 0 { x.best[1] } else { x.best[0] };
                hit = Hit { u: k as f64, v: other, at: e, end: k, off: TOL, wide, ..hit };
            }
        }
        out.push(hit);
    }
    Ok(())
}

/// Whether the second piece goes back the way that the first one came.
fn turns_back(x: &Bit, y: &Bit) -> bool {
    let n = x.net.len();
    let d = place(&x.net[n - 1]) - place(&x.net[n - 2]);
    let e = place(&y.net[1]) - place(&y.net[0]);
    d.dot(e) <= 0.0
}

/// Decides about two pieces, or cuts one of them.
fn look(x: Bit, y: Bit, known: &[Known], todo: &mut Vec<(Bit, Bit)>, found: &mut Vec<Stretch>) {
    if gap(&x, &y) > TOL {
        return;
    }
    let (p, q) = (x.ends(), y.ends());
    let (apart, _) = between(p, q);
    if apart > TOL + x.off + y.off {
        return;
    }
    let here = || known.iter().filter(|k| x.has(k.t) && y.has(k.s));
    // Neither goes along a direction of the other. Turning one of them around
    // makes no difference.
    let (lo, hi) = (y.fan.lo - x.fan.hi, y.fan.hi - x.fan.lo);
    let lo_turned = lo - (lo / PI).floor() * PI;
    if lo_turned > 1e-9 && lo_turned + (hi - lo) < PI - 1e-9 {
        if let Some(k) = here().next() {
            // Around that end they are together, perhaps up to the next piece.
            let sine = sin_cos(lo_turned.min(PI - lo_turned - (hi - lo))).0;
            let r = 2.0 * TOL / sine;
            let part = |x: &Bit, y: &Bit, t: f64| {
                let l = x.t1 - x.t0;
                stretch(x, y, (t - x.t0) / l, r / x.size().max(TOL)).map(|k| x.at(k))
            };
            let at = p[0];
            let (t, s) = (part(&x, &y, k.t), part(&y, &x, k.s));
            found.push(Stretch { t, s, best: [k.t, k.s], at, gap: 0.0, sure: true });
            return;
        }
        if let Some((a, b, at)) = crossing(&x, &y) {
            let ([_, d, _], [_, e, _]) = (jet(&x.net, a), jet(&y.net, b));
            let sine = d.cross(e).abs() / (d.norm() * e.norm());
            let (r, w) = (TOL / (sine * d.norm()), TOL / (sine * e.norm()));
            found.push(Stretch {
                t: stretch(&x, &y, a, r).map(|k| x.at(k)),
                s: stretch(&y, &x, b, w).map(|k| y.at(k)),
                best: [x.at(a), y.at(b)],
                at,
                gap: 0.0,
                sure: true,
            });
            return;
        }
    } else {
        let mut joints = here().filter(|k| k.both).peekable();
        if joints.peek().is_some()
            && here().count() == 1
            && joints.all(|k| {
                let out = |f: Fan, t: f64| if t == 1.0 { f.turned(PI) } else { f };
                let (f, g) = (out(x.fan, k.t), out(y.fan, k.s));
                f.with(&g.turned(PI)).width() <= NARROW
            })
        {
            return;
        }
    }
    if x.off.max(y.off) <= STRAIGHT {
        found.extend(side_by_side(&x, &y));
        return;
    }
    match along(&x, &y) {
        Along::Apart => return,
        Along::Together(s) => {
            found.push(s);
            return;
        }
        Along::Unknown => {}
    }
    let (m, n) = (x.size(), y.size());
    if m.max(n) <= SMALL {
        let at = p[0].lerp(q[0], 0.5);
        found.push(Stretch {
            t: [x.t0, x.t1],
            s: [y.t0, y.t1],
            best: [x.at(0.5), y.at(0.5)],
            at,
            gap: apart,
            sure: false,
        });
        return;
    }
    // A straight piece need not get shorter for the other to become straight, but
    // it has to for the hulls to come apart.
    if m >= n {
        x.split().into_iter().for_each(|x| todo.push((x, y.clone())));
    } else {
        y.split().into_iter().for_each(|y| todo.push((x.clone(), y)));
    }
}

/// The part of `x` around the fraction `a` that is within the tolerance of `y`, if it
/// reaches about `r` to both sides. The two have no direction in common.
///
/// The guess is right for straight lines. Next to a place where the curves are nearly
/// parallel it is far too long. But the distance grows all the way from `a`: it would
/// only stop growing where both go in one direction. So halving finds where it ends.
fn stretch(x: &Bit, y: &Bit, a: f64, r: f64) -> [f64; 2] {
    let ends = [(a - r).max(0.0), (a + r).min(1.0)];
    if r <= 1e-3 {
        return ends;
    }
    let far = |k: f64| !near(&y.net, jet(&x.net, k)[0], 1.01 * TOL);
    ends.map(|end| {
        if !far(end) {
            return end;
        }
        let (mut lo, mut hi) = (a, end);
        for _ in 0..40 {
            let m = 0.5 * (lo + hi);
            if far(m) { hi = m } else { lo = m }
        }
        hi
    })
}

/// Whether a piece comes closer to `p` than `r`, up to a thousandth of `r`.
fn near(net: &Net, p: Vec2, r: f64) -> bool {
    let mut todo: SmallVec<[Net; 8]> = smallvec![net.clone()];
    while let Some(net) = todo.pop() {
        let ends = [place(&net[0]), place(&net[net.len() - 1])];
        if ends.iter().any(|&e| dist(e, p) <= r) {
            return true;
        }
        let (mut lo, mut hi) = (ends[0], ends[0]);
        for q in net.iter().map(place) {
            lo = vec2(lo.x.min(q.x), lo.y.min(q.y));
            hi = vec2(hi.x.max(q.x), hi.y.max(q.y));
        }
        let x = (lo.x - p.x).max(p.x - hi.x).max(0.0);
        let y = (lo.y - p.y).max(p.y - hi.y).max(0.0);
        if vec2(x, y).norm() <= r && dist(lo, hi) > 1e-3 * r {
            todo.extend(halves(&net));
        }
    }
    false
}

enum Along {
    Apart,
    Together(Stretch),
    Unknown,
}

/// Compares two pieces that run along one direction `e`, as graphs over it.
///
/// Both are cut to the range that they share. With as many control points each and
/// the same weights, the difference of the heights is a mean of the differences of
/// the control points. A shift along `e` between two points that belong together
/// adds the shift times the slope, and different weights add their difference times
/// the size.
fn along(x: &Bit, y: &Bit) -> Along {
    let [a, b] = x.ends();
    let l = dist(a, b);
    let (fx, fy) = (x.fan, y.fan);
    if l == 0.0 || fx.width() > 0.5 {
        return Along::Unknown;
    }
    let e = (b - a) / l;
    // The other one may run backwards.
    let [c, d] = y.ends();
    let back = (d - c).dot(e) < 0.0;
    let fy = if back { fy.turned(PI) } else { fy };
    let both = fx.with(&fy);
    if both.width() > 0.6 {
        return Along::Unknown;
    }
    let slope = {
        let own = atan2(e.y, e.x);
        let f = both.near(&Fan { lo: own, hi: own });
        (f.hi - own).max(own - f.lo)
    };
    let (sn, cs) = sin_cos(slope);
    let (c, d) = if back { (d, c) } else { (c, d) };
    let (lo, hi) = ((c - a).dot(e).max(0.0), (d - a).dot(e).min(l));
    if lo > hi + TOL {
        return Along::Apart;
    }
    if hi - lo < 0.05 * l.min((d - c).dot(e)) {
        return Along::Unknown;
    }
    // The fraction at which a piece reaches the height `h` along `e`.
    let reach = |net: &Net, h: f64| {
        let at = |k: f64| jet(net, k);
        let [p, q] = [at(0.0)[0], at(1.0)[0]].map(|p| (p - a).dot(e) - h);
        // Within rounding of an end, that end.
        for (v, k) in [(p, 0.0), (q, 1.0)] {
            if v.abs() <= 1e-3 * STRAIGHT {
                return k;
            }
        }
        if p * q > 0.0 {
            return if p.abs() < q.abs() { 0.0 } else { 1.0 };
        }
        find_root(|k| (at(k)[0] - a).dot(e) - h, 0.0, p, 1.0, q)
    };
    let part = |z: &Bit| {
        let (k0, k1) = (reach(&z.net, lo), reach(&z.net, hi));
        (k0 != k1).then(|| z.clip(z.at(k0.min(k1)), z.at(k0.max(k1))))
    };
    let (Some(p), Some(q)) = (part(x), part(y)) else { return Along::Unknown };
    let (mut f, mut g) = (p.net.clone(), q.net.clone());
    if back {
        g.reverse();
    }
    while f.len() < g.len() {
        f = raised(&f);
    }
    while g.len() < f.len() {
        g = raised(&g);
    }
    let (wf, wg) = (even_weights(&f), even_weights(&g));
    let n = perp(e);
    let (mut low, mut high, mut shift, mut heavy) = (f64::INFINITY, f64::NEG_INFINITY, 0.0, 0.0);
    for i in 0..f.len() {
        let d = place(&f[i]) - place(&g[i]);
        let h = d.dot(n);
        (low, high) = (h.min(low), h.max(high));
        shift = d.dot(e).abs().max(shift);
        heavy = (wf[i] / wg[i] - 1.0).abs().max(heavy);
    }
    let slack = shift * sn / cs + 2.0 * heavy * p.size().max(q.size());
    if (low - slack).max(-high - slack) * cs > TOL {
        return Along::Apart;
    }
    if (high + slack).max(slack - low) > TOL {
        return Along::Unknown;
    }
    let (u, v) = (jet(&p.net, 0.5)[0], jet(&q.net, 0.5)[0]);
    let (k, w) = on_chord(u, q.ends()[0], q.ends()[1]);
    let near = if q.off <= TOL { w } else { v };
    Along::Together(Stretch {
        t: [p.t0, p.t1],
        s: [q.t0, q.t1],
        best: [p.at(0.5), q.at(if q.off <= TOL { k } else { 0.5 })],
        at: u.lerp(near, 0.5),
        gap: high.max(-low),
        sure: false,
    })
}

/// The weights of a piece after a change of its parameter that makes the first and
/// the last one equal to 1. The curve stays what it is.
fn even_weights(net: &Net) -> SmallVec<[f64; 6]> {
    let n = net.len() - 1;
    let (a, b) = (net[0][2], net[n][2]);
    if a == b {
        return net.iter().map(|h| h[2] / a).collect();
    }
    let k = powf(a / b, 1.0 / n as f64);
    net.iter().enumerate().map(|(i, h)| h[2] / a * powi(k, i as u32)).collect()
}

/// The crossing of two pieces that cross at most once, as fractions of them.
fn crossing(x: &Bit, y: &Bit) -> Option<(f64, f64, Vec2)> {
    let ([a, b], [c, d]) = (x.ends(), y.ends());
    let (e, f) = (b - a, d - c);
    let den = e.cross(f);
    let (mut s, mut t) =
        if den != 0.0 { ((c - a).cross(f) / den, (c - a).cross(e) / den) } else { (0.5, 0.5) };
    (s, t) = (s.clamp(0.0, 1.0), t.clamp(0.0, 1.0));
    let small = 0.1 * noise(x.lo).max(noise(x.hi));
    let mut last = f64::INFINITY;
    for _ in 0..30 {
        let ([p, dp, _], [q, dq, _]) = (jet(&x.net, s), jet(&y.net, t));
        let r = q - p;
        let den = dp.cross(dq);
        let off = r.norm();
        if off >= last && off <= 10.0 * small || den == 0.0 {
            break;
        }
        last = off;
        let (ds, dt) = (r.cross(dq) / den, r.cross(dp) / den);
        // The curves go on past the ends of the pieces, but not far enough to
        // follow them there.
        (s, t) = ((s + ds).clamp(-0.1, 1.1), (t + dt).clamp(-0.1, 1.1));
        if off <= 1e-3 * small {
            break;
        }
    }
    let within = |x: f64| (-1e-9..=1.0 + 1e-9).contains(&x);
    if !(within(s) && within(t)) {
        return None;
    }
    let (s, t) = (s.clamp(0.0, 1.0), t.clamp(0.0, 1.0));
    let (p, q) = (jet(&x.net, s)[0], jet(&y.net, t)[0]);
    (dist(p, q) <= 0.1 * TOL).then(|| (s, t, p.lerp(q, 0.5)))
}

/// The stretch in which two straight pieces are together.
fn side_by_side(x: &Bit, y: &Bit) -> Option<Stretch> {
    let (p, q) = (x.ends(), y.ends());
    // The part of one chord that is close to the other one.
    let part = |[a, b]: [Vec2; 2], [c, d]: [Vec2; 2]| -> Option<[f64; 2]> {
        let (e, l) = (d - c, dist(c, d));
        if l == 0.0 {
            return Some([0.0, 1.0]);
        }
        let n = e / l;
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        let mut clip = |f0: f64, f1: f64, min: f64, max: f64| {
            // The part of [0, 1] where a line from f0 to f1 is in the range.
            let slope = f1 - f0;
            if slope == 0.0 {
                if f0 < min || f0 > max {
                    hi = -1.0;
                }
                return;
            }
            let (r, s) = ((min - f0) / slope, (max - f0) / slope);
            lo = lo.max(r.min(s));
            hi = hi.min(r.max(s));
        };
        clip(n.cross(a - c), n.cross(b - c), -TOL, TOL);
        clip(n.dot(a - c), n.dot(b - c), -TOL, l + TOL);
        (lo <= hi).then_some([lo, hi])
    };
    let (t, s) = (part(p, q)?, part(q, p)?);
    let (apart, crosses) = between(p, q);
    if apart > TOL {
        return None;
    }
    // The best place: where they cross, or next to the end that is closest.
    let (d, e) = (p[1] - p[0], q[1] - q[0]);
    let (a, b) = if crosses {
        let den = d.cross(e);
        let w = q[0] - p[0];
        ((w.cross(e) / den).clamp(0.0, 1.0), (w.cross(d) / den).clamp(0.0, 1.0))
    } else {
        let mut best = (f64::INFINITY, 0.0, 0.0);
        for k in 0..2 {
            let (b, r) = on_chord(p[k], q[0], q[1]);
            let (a, w) = on_chord(q[k], p[0], p[1]);
            for x in [(dist(p[k], r), k as f64, b), (dist(q[k], w), a, k as f64)] {
                if x.0 < best.0 {
                    best = x;
                }
            }
        }
        (best.1, best.2)
    };
    let (a, b, crosses) = refined(x, y, a, b, crosses);
    let (u, v) = (jet(&x.net, a)[0], jet(&y.net, b)[0]);
    Some(Stretch {
        t: t.map(|k| x.at(k)),
        s: s.map(|k| y.at(k)),
        best: [x.at(a), y.at(b)],
        at: u.lerp(v, 0.5),
        gap: dist(u, v),
        sure: crosses,
    })
}

/// Moves the best place of two nearly parallel pieces to where they are parallel,
/// if that is within both.
fn refined(x: &Bit, y: &Bit, a: f64, b: f64, crosses: bool) -> (f64, f64, bool) {
    let (mut s, mut t) = (a, b);
    for _ in 0..12 {
        let ([p, d, dd], [q, e, ee]) = (jet(&x.net, s), jet(&y.net, t));
        let r = p - q;
        // Square to the first curve, and parallel.
        let (f, g) = (r.dot(d), d.cross(e));
        let (fs, ft) = (d.dot(d) + r.dot(dd), -e.dot(d));
        let (gs, gt) = (dd.cross(e), d.cross(ee));
        let den = fs * gt - ft * gs;
        if den == 0.0 {
            return (a, b, crosses);
        }
        let (ds, dt) = ((g * ft - f * gt) / den, (f * gs - g * fs) / den);
        (s, t) = (s + ds, t + dt);
        if !((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)) {
            return (a, b, crosses);
        }
        if ds.abs().max(dt.abs()) < 1e-10 {
            let gap = dist(jet(&x.net, s)[0], jet(&y.net, t)[0]);
            // Deeper than the tolerance they cross on both sides of this place.
            return if gap <= TOL { (s, t, true) } else { (a, b, crosses) };
        }
    }
    (a, b, crosses)
}

fn joined(mut found: Vec<Stretch>) -> Vec<Stretch> {
    found.sort_by(|a, b| a.t[0].total_cmp(&b.t[0]).then(a.s[0].total_cmp(&b.s[0])));
    let mut out: Vec<Stretch> = Vec::new();
    for mut x in found {
        while let Some(k) = out.iter().position(|o| o.meets(&x)) {
            x.join(&out.swap_remove(k));
        }
        out.push(x);
    }
    out.sort_by(|a, b| a.t[0].total_cmp(&b.t[0]).then(a.s[0].total_cmp(&b.s[0])));
    out
}

/// Distance between the boxes of two pieces.
fn gap(a: &Bit, b: &Bit) -> f64 {
    let x = (a.lo.x - b.hi.x).max(b.lo.x - a.hi.x).max(0.0);
    let y = (a.lo.y - b.hi.y).max(b.lo.y - a.hi.y).max(0.0);
    vec2(x, y).norm()
}

/// Distance between two chords, and whether they cross.
fn between(p: [Vec2; 2], q: [Vec2; 2]) -> (f64, bool) {
    let (d, e) = (p[1] - p[0], q[1] - q[0]);
    let (h0, h1) = (e.cross(p[0] - q[0]), e.cross(p[1] - q[0]));
    let (k0, k1) = (d.cross(q[0] - p[0]), d.cross(q[1] - p[0]));
    if h0 * h1 < 0.0 && k0 * k1 < 0.0 {
        return (0.0, true);
    }
    let to = |p: Vec2, [a, b]: [Vec2; 2]| dist(p, on_chord(p, a, b).1);
    (to(p[0], q).min(to(p[1], q)).min(to(q[0], p)).min(to(q[1], p)), false)
}

/// The pieces, cut at more parameters.
fn cut_at(all: &[Bit], at: impl Iterator<Item = f64>) -> Vec<Bit> {
    let mut at: SmallVec<[f64; 8]> = at.collect();
    at.sort_by(f64::total_cmp);
    let mut out = Vec::with_capacity(all.len() + at.len());
    for x in all {
        let mut from = x.t0;
        for &t in at.iter().filter(|&&t| t > x.t0 && t < x.t1) {
            if t > from {
                out.push(x.clip(from, t));
                from = t;
            }
        }
        out.push(if from == x.t0 { x.clone() } else { x.clip(from, x.t1) });
    }
    out
}

/// The ranges in which two splines are one curve, as pairs of ranges of their
/// parameters. The second range runs backwards when the curves do.
///
/// Such a range ends at ends of the curves. Between two of them the control points
/// are compared, which bounds the distance everywhere.
fn shared_runs(
    p: &Segment,
    q: &Segment,
    a: &[Bit],
    b: &[Bit],
    known: &[Known],
) -> SmallVec<[[[f64; 2]; 2]; 2]> {
    let mut out: SmallVec<[[[f64; 2]; 2]; 2]> = smallvec![];
    if !(p.is_spline() && q.is_spline()) || known.len() < 2 {
        return out;
    }
    for (n, x) in known.iter().enumerate() {
        for y in &known[n + 1..] {
            let (x, y) = if x.t <= y.t { (x, y) } else { (y, x) };
            let (t, s) = ([x.t, y.t], [x.s, y.s]);
            if t[1] - t[0] > 1e-12 && (s[1] - s[0]).abs() > 1e-12 && one_curve(a, b, t, s) {
                out.push([t, s]);
            }
        }
    }
    out
}

fn one_curve(a: &[Bit], b: &[Bit], t: [f64; 2], s: [f64; 2]) -> bool {
    let k = (s[1] - s[0]) / (t[1] - t[0]);
    let back = |x: f64| t[0] + (x - s[0]) / k;
    let inner = |x: f64| x > t[0] + 1e-9 && x < t[1] - 1e-9;
    let mut at: SmallVec<[f64; 16]> = smallvec![t[0]];
    at.extend(a.iter().map(|x| x.t0).filter(|&x| inner(x)));
    at.extend(b.iter().map(|x| back(x.t0)).filter(|&x| inner(x)));
    at.push(t[1]);
    at.sort_by(f64::total_cmp);
    at.dedup_by(|x, y| *x - *y <= 1e-9);
    let find = |all: &[Bit], from: f64, to: f64| {
        let mid = 0.5 * (from + to);
        let x = all.iter().find(|x| x.has(mid))?;
        Some(x.clip(from.max(x.t0), to.min(x.t1)).net)
    };
    at.windows(2).all(|w| {
        let (c, d) = (s[0] + (w[0] - t[0]) * k, s[0] + (w[1] - t[0]) * k);
        let (Some(mut f), Some(mut g)) = (find(a, w[0], w[1]), find(b, c.min(d), c.max(d))) else {
            return false;
        };
        if k < 0.0 {
            g.reverse();
        }
        while f.len() < g.len() {
            f = raised(&f);
        }
        while g.len() < f.len() {
            g = raised(&g);
        }
        let (u, v) = (f[0][2], g[0][2]);
        let far = f.iter().map(|h| dist(place(h), place(&f[0]))).fold(0.0, f64::max);
        f.iter().zip(&g).all(|(x, y)| {
            let weight = (x[2] / u - y[2] / v).abs() / (x[2] / u);
            dist(place(x), place(y)) + weight * far <= 0.25 * TOL
        })
    })
}

/// The same piece with one more control point.
fn raised(net: &Net) -> Net {
    let n = net.len();
    let mut out: Net = SmallVec::with_capacity(n + 1);
    out.push(net[0]);
    for i in 1..n {
        let k = i as f64 / n as f64;
        out.push(std::array::from_fn(|l| net[i - 1][l] * k + net[i][l] * (1.0 - k)));
    }
    out.push(net[n - 1]);
    out
}
