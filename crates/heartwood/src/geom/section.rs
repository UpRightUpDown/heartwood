//! The exact intersection curve of two surfaces.
//!
//! The curve is stored as a short list of nodes that lie on both surfaces. A
//! cubic through the nodes gives a first guess; evaluation then slides the
//! guess onto both surfaces inside the plane normal to the cubic. The result is
//! a smooth, deterministic parametrisation of the true intersection, so there
//! is no approximation error for later operations to build on.

use super::free::between;
use super::{Mover, Surface};
use crate::intersect::free::FreeLine;
use crate::math::poly::{find_root, find_root_to};
use crate::math::{Aabb, Point, Transform, Vec2, Vec3, sin_cos, vec::vec2};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    /// Parameter: distance along the chords from the first node.
    pub t: f64,
    pub p: Point,
    /// Unit tangent.
    pub d: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionCurve {
    pub a: Surface,
    pub b: Surface,
    pub nodes: Vec<Node>,
    /// Where the nodes are on free-form surfaces. Empty when neither is one.
    pub(crate) feet: Vec<[Vec2; 2]>,
    /// The last node repeats the first.
    pub closed: bool,
    /// The pieces between nodes in which the cubic stands as it is, by the
    /// number of the node before, in rising order. The surfaces touch there or
    /// nearly do, so their normals say little about where the curve is.
    pub(crate) held: Vec<u32>,
}

impl SectionCurve {
    /// Builds the curve through `points`, which must lie on both surfaces and
    /// be close enough together that the tangent turns by well under a right
    /// angle between neighbours. A closed curve repeats its first point.
    pub fn new(a: Surface, b: Surface, points: &[Point], closed: bool) -> SectionCurve {
        SectionCurve::build(a, b, points, closed, |_| (None, None), &[])
    }

    /// The same for a branch that was traced on free-form surfaces.
    pub fn traced(a: Surface, b: Surface, l: &FreeLine) -> SectionCurve {
        let inside = |s: &Surface, uv: &[Vec2], i: usize| {
            s.free().map_or(vec2(0.0, 0.0), |s| s.surface().confine(uv[i]))
        };
        let feet: Vec<_> = (0..l.points.len())
            .map(|i| [inside(&a, &l.uv[0], i), inside(&b, &l.uv[1], i)])
            .collect();
        let toward = |i: usize| l.toward.get(i).copied().filter(|d| *d != Vec3::ZERO);
        SectionCurve::build(a, b, &l.points, l.closed, |i| (Some(feet[i]), toward(i)), &l.held)
    }

    /// `known` tells where a point is on free-form surfaces, and the direction of
    /// the curve where the normals do not give it.
    fn build(
        a: Surface,
        b: Surface,
        points: &[Point],
        closed: bool,
        known: impl Fn(usize) -> (Option<[Vec2; 2]>, Option<Vec3>),
        held: &[u32],
    ) -> SectionCurve {
        let n = points.len();
        assert!(n >= 2, "an intersection curve needs two points");
        let mut nodes = Vec::with_capacity(n);
        let mut t = 0.0;
        let free = a.free().is_some() || b.free().is_some();
        let mut feet = Vec::with_capacity(if free { n } else { 0 });
        let foot = |s: &Surface, p: Point, last: Option<Vec2>| {
            s.free().map_or(vec2(0.0, 0.0), |s| s.foot_of(p, last))
        };
        for i in 0..n {
            if i > 0 {
                t += points[i].dist(points[i - 1]);
            }
            let prev = if i > 0 {
                points[i - 1]
            } else if closed {
                points[n - 2]
            } else {
                points[0]
            };
            let next = if i + 1 < n {
                points[i + 1]
            } else if closed {
                points[1]
            } else {
                points[n - 1]
            };
            let chord = next - prev;
            let mut p = points[i];
            let (at, toward) = known(i);
            let x = if free {
                let last = feet.last().copied();
                let mut f = at.unwrap_or_else(|| {
                    [(&a, 0), (&b, 1)].map(|(s, k)| foot(s, p, last.map(|l: [Vec2; 2]| l[k])))
                });
                let normal = |s: &Surface, uv: Vec2| s.near_from(p, &mut Some(uv)).1;
                let mut x = normal(&a, f[0]).cross(normal(&b, f[1]));
                if i > 0 && i + 1 < n && x.norm() > 1e-6 && toward.is_none() {
                    let mut exact = Some(f);
                    let (q, na, nb) = slide(&a, &b, p, chord, chord.norm(), &mut exact);
                    if let Some(at) = exact {
                        (p, f, x) = (q, at, na.cross(nb));
                    }
                }
                feet.push(f);
                x
            } else if i > 0 && i + 1 < n {
                let (q, na, nb) = slide(&a, &b, p, chord, chord.norm(), &mut None);
                p = q;
                na.cross(nb)
            } else {
                a.normal(p).cross(b.normal(p))
            };
            let d = match toward {
                Some(d) => d,
                None if x.norm() > 1e-6 && x.dot(chord) < 0.0 => -x.unit(),
                None if x.norm() > 1e-6 => x.unit(),
                None => chord.unit(),
            };
            nodes.push(Node { t, p, d });
        }
        let mut c = SectionCurve { a, b, nodes, feet, closed, held: held.to_vec() };
        if !closed {
            for (last, given) in [(false, c.is_held(0)), (true, c.is_held(n - 2))] {
                let before = c.nodes.len();
                if !given && c.refine_end(last) {
                    let new = (c.nodes.len() - before) as u32;
                    let end = if last { c.nodes.len() as u32 - 2 } else { 0 };
                    if !last {
                        c.held.iter_mut().for_each(|k| *k += new);
                    }
                    if let Err(at) = c.held.binary_search(&end) {
                        c.held.insert(at, end);
                    }
                }
            }
        }
        c
    }

    /// Whether the cubic stands as it is after node `i`.
    fn is_held(&self, i: usize) -> bool {
        self.held.binary_search(&(i as u32)).is_ok()
    }

    /// Where the surfaces touch in an end node, takes the direction of the
    /// curve from their curvatures and adds a node close by. Returns whether it
    /// did.
    fn refine_end(&mut self, last: bool) -> bool {
        let n = self.nodes.len();
        let (i, j) = if last { (n - 1, n - 2) } else { (0, 1) };
        let p = self.nodes[i].p;
        let (na, nb) = self.normals(i);
        if na.cross(nb).norm() > 1e-6 {
            return false;
        }
        // The height of one surface over the other is a quadratic form in the
        // tangent plane, and the curve leaves along one of its zero directions.
        // Of two that are close together the right one is told by the next node. On an arc
        // the way between two places halves the angle between the directions there.
        let (c, there) = (self.nodes[i].d, self.nodes[j].d);
        let e = (c * (2.0 * c.dot(there)) - there).reject(na).unit();
        let f = na.cross(e);
        let side = if na.dot(nb) < 0.0 { -1.0 } else { 1.0 };
        let gap = |t: Vec3| self.a.normal_curvature(p, t) - side * self.b.normal_curvature(p, t);
        let (qe, qf) = (gap(e), gap(f));
        let qm = gap((e + f).unit()) - 0.5 * (qe + qf);
        let bend = self.a.max_curvature(p).max(self.b.max_curvature(p));
        let root = (qm * qm - qe * qf).max(0.0).sqrt();
        let turn = -qe / if qm < 0.0 { qm - root } else { qm + root };
        let mut reach = 2e-3 / bend * (root / bend).min(1.0);
        if root > 0.05 * bend && turn.abs() < 0.5 {
            self.nodes[i].d = (e + f * turn).unit();
        } else {
            // Contact of a higher order, as at the joint of two bends of a
            // pipe: measure at two distances which way the curve goes.
            reach = 2e-3 / bend;
            let way = |s: f64| self.way_out(p, e, f, s);
            let (Some(near), Some(far)) = (way(reach), way(2.0 * reach)) else { return false };
            let (sin, cos) = sin_cos(2.0 * near - far);
            let out = e * cos + f * sin;
            self.nodes[i].d = out;
        }
        // Where they miss each other by a little, the curve turns off before `p`.
        let miss = self.a.dist(p).abs() + self.b.dist(p).abs();
        let least = 8.0 * (2.0 * miss / bend).sqrt();
        reach = reach.max(least);
        // The cubic next to this end stands as it is, so the next node has to be
        // close enough for that. A cubic is off most near the middle, and 256
        // times less on a quarter of the way.
        let (end, next) = (self.nodes[i], self.nodes[j]);
        let len = (next.t - end.t).abs();
        let off = |n: &Node| {
            let (x, y) = if last { (n, &end) } else { (&end, n) };
            let far = |k: f64| {
                let p = cubic(x, y, k * (y.t - x.t)).0;
                self.a.dist(p).abs().max(self.b.dist(p).abs())
            };
            far(0.25).max(far(0.5)).max(far(0.75))
        };
        let good = 1e-3 * crate::TOL + miss;
        if len <= 2.0 * reach && (off(&next) <= good || len <= 2.0 * least) {
            return true;
        }
        reach = reach.min(0.25 * len).max(least);
        let mut found = None;
        for _ in 0..12 {
            let t = if last { end.t - reach } else { end.t + reach };
            let (h, dh, _) = self.guess(t);
            let mut feet = self.feet_at(t);
            let (q, na, nb) = slide(&self.a, &self.b, h, dh, len, &mut feet);
            let x = na.cross(nb).unit();
            let node = Node { t, p: q, d: if x.dot(dh) < 0.0 { -x } else { x } };
            let done = off(&node) <= good || reach <= least;
            found = Some((node, feet));
            if done {
                break;
            }
            reach = (0.25 * reach).max(least);
        }
        if let Some((node, feet)) = found {
            let at = if last { n - 1 } else { 1 };
            if !self.feet.is_empty() {
                let foot =
                    |s: &Surface| s.free().map_or(vec2(0.0, 0.0), |s| s.foot_of(node.p, None));
                self.feet.insert(at, feet.unwrap_or_else(|| [foot(&self.a), foot(&self.b)]));
            }
            self.nodes.insert(at, node);
        }
        true
    }

    /// The angle from `e` towards `f` at which the surfaces, which touch at
    /// `p`, pass through each other at the distance `s` from it.
    fn way_out(&self, p: Point, e: Vec3, f: Vec3, s: f64) -> Option<f64> {
        const N: i32 = 8;
        // Nodes run forward, so the curve leaves the last one backwards.
        let s = if p == self.nodes[0].p { s } else { -s };
        let gap = |x: f64| {
            let (sin, cos) = sin_cos(x);
            self.b.dist(self.a.closest(p + (e * cos + f * sin) * s))
        };
        let at = |k: i32| 0.5 * k as f64 / N as f64;
        let mut best: Option<f64> = None;
        for k in -N..N {
            let (x, y) = (at(k), at(k + 1));
            let (g, h) = (gap(x), gap(y));
            if (g > 0.0) != (h > 0.0) {
                let r = find_root(gap, x, g, y, h);
                if best.is_none_or(|b| r.abs() < b.abs()) {
                    best = Some(r);
                }
            }
        }
        best
    }

    /// Whether the curve ends at `t` in a point where its surfaces touch and
    /// open so slowly that the direction there is lost in rounding.
    pub fn is_loose_at(&self, t: f64) -> bool {
        let last = 2.0 * t > self.domain().1;
        let end = &self.nodes[if last { self.nodes.len() - 1 } else { 0 }];
        !self.closed
            && !self.is_held(if last { self.nodes.len() - 2 } else { 0 })
            && (t - end.t).abs() < 1e-6
            && self.a.normal(end.p).cross(self.b.normal(end.p)).norm() <= 1e-6
    }

    pub fn domain(&self) -> (f64, f64) {
        (0.0, self.nodes[self.nodes.len() - 1].t)
    }

    fn locate(&self, t: f64) -> usize {
        let i = self.nodes.partition_point(|n| n.t <= t);
        i.clamp(1, self.nodes.len() - 1) - 1
    }

    fn wrap(&self, t: f64) -> f64 {
        let len = self.domain().1;
        if self.closed && !(0.0..=len).contains(&t) { t - (t / len).floor() * len } else { t }
    }

    /// The guess and its first two derivatives.
    fn guess(&self, t: f64) -> (Point, Vec3, Vec3) {
        let i = self.locate(t);
        self.guess_in(i, t - self.nodes[i].t)
    }

    /// The same at the parameter `t` past the node `i`.
    fn guess_in(&self, i: usize, t: f64) -> (Point, Vec3, Vec3) {
        cubic(&self.nodes[i], &self.nodes[i + 1], t)
    }

    /// The normals of the two surfaces at a node.
    fn normals(&self, k: usize) -> (Vec3, Vec3) {
        let p = self.nodes[k].p;
        let normal = |s: &Surface, j: usize| match s.free() {
            Some(f) if !self.feet.is_empty() => f.near_at(p, self.feet[k][j]).1,
            _ => s.normal(p),
        };
        (normal(&self.a, 0), normal(&self.b, 1))
    }

    /// How far rounding can move the points between the two nodes around `t`.
    /// It is more where the surfaces cross at a small angle.
    pub(crate) fn noise(&self, t: f64) -> f64 {
        let i = self.locate(self.wrap(t));
        if self.is_held(i) {
            return 0.0;
        }
        let at = |k: usize| {
            let (na, nb) = self.normals(k);
            (rounding(self.nodes[k].p) / na.cross(nb).norm().max(1e-7)).min(crate::TOL)
        };
        at(i).max(at(i + 1))
    }

    /// About where the curve is on free-form surfaces.
    fn feet_at(&self, t: f64) -> Option<[Vec2; 2]> {
        if self.feet.is_empty() {
            return None;
        }
        let i = self.locate(t);
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
        let k = (t - a.t) / (b.t - a.t).max(1e-300);
        let (f, g) = (self.feet[i], self.feet[i + 1]);
        let go =
            |s: &Surface, j: usize| s.free().map_or(f[j], |s| between(s.surface(), f[j], g[j], k));
        Some([go(&self.a, 0), go(&self.b, 1)])
    }

    /// Which of the two surfaces is this one.
    fn side_of(&self, s: &super::Free) -> Option<usize> {
        let mine = |o: &Surface| o.free().is_some_and(|o| std::ptr::eq(o, s) || o == s);
        if mine(&self.a) {
            Some(0)
        } else if mine(&self.b) {
            Some(1)
        } else {
            None
        }
    }

    /// About where the curve is on a free-form surface that it was made from.
    /// This takes next to no time.
    pub(crate) fn foot_near(&self, s: &super::Free, t: f64) -> Option<Vec2> {
        let side = self.side_of(s)?;
        self.feet_at(self.wrap(t)).map(|f| f[side])
    }

    /// The point and the direction, and where exactly the point is on a
    /// free-form surface that the curve was made from.
    pub(crate) fn on_free(&self, s: &super::Free, t: f64) -> Option<(Point, Vec3, Vec2)> {
        let side = self.side_of(s)?;
        let (p, d, feet) = self.place(t);
        Some((p, d, feet?[side]))
    }

    pub fn eval(&self, t: f64) -> Point {
        self.d1(t).0
    }

    pub fn d1(&self, t: f64) -> (Point, Vec3) {
        let (p, d, _) = self.place(t);
        (p, d)
    }

    /// A cubic that is close to the curve, and its direction. It costs a tenth
    /// of the exact ones.
    pub(crate) fn rough(&self, t: f64) -> (Point, Vec3) {
        let (p, d, _) = self.guess(self.wrap(t));
        (p, d)
    }

    /// Where a distance `f` is zero between `t0` and `t1`, at which it has
    /// different signs, and the point there. The nodes and the cubic between two
    /// of them lead so close to it that two exact points are enough.
    pub(crate) fn cross(&self, t0: f64, t1: f64, f: impl Fn(Point) -> f64) -> Option<(f64, Point)> {
        let (n, len) = (self.nodes.len() - 1, self.domain().1);
        let turn = if self.closed { (t0 / len).floor() } else { 0.0 };
        // Nodes, counted on over the end of a closed curve.
        let node =
            |k: usize| (self.nodes[k % n].t + (turn + (k / n) as f64) * len, self.nodes[k % n].p);
        let below = |t: f64| {
            let round = if self.closed { (t / len).floor() } else { 0.0 };
            self.locate(t - round * len) + (round - turn) as usize * n
        };
        let (mut lo, mut hi) = (below(t0), below(t1) + 1);
        let up = f(self.guess(self.wrap(t1)).0) > 0.0;
        while hi - lo > 1 {
            let k = (lo + hi) / 2;
            if (f(node(k).1) > 0.0) == up { hi = k } else { lo = k }
        }
        let from = node(lo).0;
        let cubic = |t: f64| f(self.guess_in(lo % n, t - from).0);
        let (a, b) =
            (from.max(t0), (from + self.nodes[lo % n + 1].t - self.nodes[lo % n].t).min(t1));
        let (fa, fb) = (cubic(a), cubic(b));
        if !(b > a) || (fa > 0.0) == (fb > 0.0) {
            return None;
        }
        let mut t = find_root_to(cubic, a, fa, b, fb, 1e-7 * (b - a));
        let (mut last, reach) = (f64::INFINITY, (t1 - t0).min(b - a));
        for _ in 0..5 {
            let (p, d, _) = self.place(t);
            // The curve is as good as straight on the short way that is left.
            let (mut step, mut fs) = (0.0, f(p));
            let mut slope = f64::NAN;
            for _ in 0..3 {
                let next = if slope.is_nan() { 1e-6 * reach } else { step - fs / slope };
                if next == step || fs == 0.0 {
                    break;
                }
                let g = f(p + d * next);
                slope = (g - fs) / (next - step);
                (step, fs) = (next, g);
            }
            if !(step.abs() < 0.1 * last) || !(t0..=t1).contains(&(t + step)) {
                return None;
            }
            if step.abs() <= 1e-8 * reach {
                return Some((t + step, p + d * step));
            }
            (t, last) = (t + step, step.abs());
        }
        None
    }

    /// The point, the direction, and the place on free-form surfaces where that
    /// is known exactly.
    fn place(&self, t: f64) -> (Point, Vec3, Option<[Vec2; 2]>) {
        let t = self.wrap(t);
        let n = self.nodes.len();
        let i = self.locate(t);
        // The nodes are on the curve already, and are asked for most often.
        for k in [i, i + 1] {
            if self.nodes[k].t == t {
                let exact = !loose(&self.held, self.closed, n, k);
                return (
                    self.nodes[k].p,
                    self.nodes[k].d,
                    self.feet.get(k).copied().filter(|_| exact),
                );
            }
        }
        let (h, dh, ddh) = self.guess(t);
        if self.is_held(i) {
            return (h, dh, None);
        }
        let mut feet = self.feet_at(t);
        let apart = self.nodes[i + 1].t - self.nodes[i].t;
        let (p, na, nb) = slide(&self.a, &self.b, h, dh, apart, &mut feet);
        // Differentiate (p(t) - h(t)) . h'(t) = 0 along the known direction.
        let x = na.cross(nb);
        let along = x.dot(dh);
        if along.abs() < 1e-9 * dh.norm() {
            return (p, dh, feet);
        }
        let speed = (dh.norm2() - (p - h).dot(ddh)) / along;
        (p, x * speed, feet)
    }

    pub fn transformed(&self, tr: &Transform) -> SectionCurve {
        self.moved(&mut Mover::new(tr))
    }

    /// The same, sharing free-form surfaces with everything else that goes
    /// through this mover.
    pub(crate) fn moved(&self, m: &mut Mover) -> SectionCurve {
        let (a, b, tr) = (self.a.moved(m).0, self.b.moved(m).0, m.t);
        SectionCurve {
            a,
            b,
            nodes: self
                .nodes
                .iter()
                .map(|n| Node { t: n.t * tr.scale, p: tr.point(n.p), d: tr.dir(n.d) })
                .collect(),
            feet: self.feet.clone(),
            closed: self.closed,
            held: self.held.clone(),
        }
    }

    /// The axis and the half angle of a cone that holds all tangents between `t0` and
    /// `t1`, or `None` when that cone would be wider than a right angle to its axis.
    pub(crate) fn tangent_cone(&self, t0: f64, t1: f64) -> Option<(Vec3, f64)> {
        // A curve that keeps to the pad of its box, and has the place and the direction of
        // the cubic at both nodes, is not farther than this from its direction in between.
        const PAD: f64 = 0.08;
        let axis = self.rough(0.5 * (t0 + t1)).1.try_unit()?;
        let len = self.domain().1;
        let mut half = 0.0f64;
        let mut add = |d: Vec3| half = half.max(d.angle(axis));
        // The derivative of a cubic is a positive combination of those at its ends and of
        // a third vector.
        let mut cover = |a: f64, b: f64| {
            for i in self.locate(a)..self.nodes.len() - 1 {
                let (n0, n1) = (self.nodes[i].t, self.nodes[i + 1].t);
                let (x, y) = (a.max(n0), b.min(n1));
                if x >= y {
                    break;
                }
                let ((p, d, _), (q, e, _)) = (self.guess_in(i, x - n0), self.guess_in(i, y - n0));
                [d, (q - p) * (3.0 / (y - x)) - d - e, e].into_iter().for_each(&mut add);
            }
        };
        let turn = if self.closed { (t0 / len).floor() * len } else { 0.0 };
        let (a, b) = (t0 - turn, t1 - turn);
        cover(a, b.min(len));
        if self.closed && b > len {
            cover(0.0, (b - len).min(len));
        }
        (half + PAD < 0.5 * PI).then_some((axis, half + PAD))
    }

    pub fn bbox(&self, t0: f64, t1: f64) -> Aabb {
        let mut bb = Aabb::EMPTY;
        let len = self.domain().1;
        let mut cover = |a: f64, b: f64| {
            let (i, j) = (self.locate(a), self.locate(b));
            // A place between two nodes counts as a node of its own.
            let at = |t: f64, n: &Node| {
                if t == n.t {
                    return (n.t, n.p, n.d);
                }
                let (p, d) = self.d1(t);
                (t, p, d)
            };
            let mut p = at(a, &self.nodes[i]);
            for k in i..=j {
                let n = &self.nodes[k + 1];
                let q = if k < j { (n.t, n.p, n.d) } else { at(b, n) };
                let h = (q.0 - p.0) / 3.0;
                // Hull of the cubic, padded for its distance from the curve.
                let s = Aabb::from_points([p.1, q.1, p.1 + p.2 * h, q.1 - q.2 * h]);
                bb = bb.union(s.grow(0.02 * h));
                p = (n.t, n.p, n.d);
            }
        };
        let turn = if self.closed { (t0 / len).floor() * len } else { 0.0 };
        let (t0, t1) = (t0 - turn, t1 - turn);
        if self.closed && t1 > len {
            cover(t0, len);
            cover(0.0, (t1 - len).min(len));
        } else {
            cover(t0, t1);
        }
        bb
    }
}

/// The direction at one end of a parabola with this chord that has the direction
/// `d` at the other end.
pub(crate) fn mirror(chord: Vec3, d: Vec3) -> Vec3 {
    chord.try_unit().map_or(d, |e| e * (2.0 * e.dot(d)) - d)
}

/// Whether the node `i` of `n` has nothing but held pieces beside it.
fn loose(held: &[u32], closed: bool, n: usize, i: usize) -> bool {
    let is = |k: usize| held.binary_search(&(k as u32)).is_ok();
    if held.is_empty() {
        return false;
    }
    let before = if i > 0 { is(i - 1) } else { !closed || is(n - 2) };
    let after = if i + 1 < n { is(i) } else { !closed || is(0) };
    before && after
}

/// The cubic between two nodes at the parameter `t` past the first one, and its
/// first two derivatives.
pub(crate) fn cubic(a: &Node, b: &Node, t: f64) -> (Point, Vec3, Vec3) {
    let h = (b.t - a.t).max(1e-300);
    let s = t / h;
    let (d0, d1) = (a.d * h, b.d * h);
    let c2 = (b.p - a.p) * 3.0 - d0 * 2.0 - d1;
    let c3 = (a.p - b.p) * 2.0 + d0 + d1;
    (
        a.p + (d0 + (c2 + c3 * s) * s) * s,
        (d0 + (c2 * 2.0 + c3 * (3.0 * s)) * s) / h,
        (c2 * 2.0 + c3 * (6.0 * s)) / (h * h),
    )
}

/// How far off a distance from a surface near `p` can be from rounding.
fn rounding(p: Point) -> f64 {
    4e-16 * (25.0 + p.abs().max_elem())
}

/// Moves `h` onto both surfaces inside the plane through `h` normal to `dir`.
/// Returns the point and the two surface normals there. `feet` says about where
/// that is on free-form surfaces, and is brought up to date. `apart` is the
/// distance between the nodes around `h`.
pub fn slide(
    a: &Surface,
    b: &Surface,
    h: Point,
    dir: Vec3,
    apart: f64,
    feet: &mut Option<[Vec2; 2]>,
) -> (Point, Vec3, Vec3) {
    let dir = dir.unit();
    let step = |p: Point, da: f64, na: Vec3, db: f64, nb: Vec3| {
        let x = na.cross(nb);
        let det = x.dot(dir);
        if det.abs() > 1e-7 {
            (nb.cross(dir) * da + dir.cross(na) * db + x * (p - h).dot(dir)) / det
        } else {
            // Surfaces touch here: settle for the middle between them.
            (na * da + nb * db) * 0.5
        }
    };
    if a.free().is_some() || b.free().is_some() {
        let known = feet.is_some();
        for global in [!known, true] {
            let [f, g] = feet.unwrap_or_default();
            let mut sides = [Side::new(a, f, h, global), Side::new(b, g, h, global)];
            if let Some(found) = slide_free(&mut sides, h, apart, &step) {
                *feet = Some(sides.map(|s| s.uv));
                return found;
            }
        }
        // Next to a pole the parameters are of little help: search anew for the
        // closest points in every step.
        *feet = None;
    }
    let noise = rounding(h);
    let mut p = h;
    let (mut da, mut na) = a.near(p);
    let (mut db, mut nb) = b.near(p);
    for _ in 0..8 {
        let err = da.abs().max(db.abs());
        if err < noise {
            break;
        }
        let q = p - step(p, da, na, db, nb);
        let (da2, na2) = a.near(q);
        let (db2, nb2) = b.near(q);
        if da2.abs().max(db2.abs()) >= err {
            break;
        }
        (p, da, na, db, nb) = (q, da2, na2, db2, nb2);
    }
    (p, na, nb)
}

/// One of the two surfaces of a section curve, with the place on it that
/// belongs to the current point. The place is improved together with the point,
/// which takes a third of the time of a search for the closest point in every
/// step.
struct Side<'a> {
    s: &'a Surface,
    uv: Vec2,
    at: (Point, Vec3, Vec3),
}

impl<'a> Side<'a> {
    fn new(s: &'a Surface, uv: Vec2, p: Point, global: bool) -> Side<'a> {
        let uv = s.free().filter(|_| global).map_or(uv, |s| s.foot(p, None));
        Side { s, uv, at: Default::default() }
    }
    /// Distance from the tangent plane, the normal, and the whole error.
    fn look(&mut self, p: Point) -> (f64, Vec3, f64) {
        let Some(s) = self.s.free() else {
            let (d, n) = self.s.near(p);
            return (d, n, d.abs());
        };
        self.at = s.surface().d1(self.uv.x, self.uv.y);
        let (n, w) = (s.normal_from(self.uv, &self.at), p - self.at.0);
        (w.dot(n), n, w.norm())
    }
    /// Moves the place to where `p` is in the tangent plane. False where the
    /// parameters do not span it.
    fn follow(&mut self, p: Point) -> bool {
        let Some(s) = self.s.free() else { return true };
        let (q, du, dv) = self.at;
        let w = p - q;
        let (e, f, g) = (du.norm2(), du.dot(dv), dv.norm2());
        let det = e * g - f * f;
        if det <= 1e-10 * e * g {
            return false;
        }
        let (a, b) = (w.dot(du), w.dot(dv));
        let to = vec2((a * g - b * f) / det, (b * e - a * f) / det);
        let ((u0, u1), (v0, v1)) = s.surface().domain();
        // A step across much of the surface is a sign that this went astray.
        let far = to.x.abs() > 0.25 * (u1 - u0) || to.y.abs() > 0.25 * (v1 - v0);
        self.uv = s.surface().confine(vec2(self.uv.x + to.x, self.uv.y + to.y));
        !far
    }
}

/// Newton's method for the point and its places on both surfaces at once.
fn slide_free(
    [a, b]: &mut [Side; 2],
    h: Point,
    apart: f64,
    step: &impl Fn(Point, f64, Vec3, f64, Vec3) -> Vec3,
) -> Option<(Point, Vec3, Vec3)> {
    let noise = 1e-15 * (10.0 + h.abs().max_elem());
    let mut p = h;
    let (mut x, mut y) = (a.look(p), b.look(p));
    // The places are only about right at first, much less so than the point. A
    // wrong place gives a wrong height, and where the surfaces cross at a small
    // angle a small height is a long way. That can end on another branch which
    // runs beside this one, so the places come first there.
    for _ in 0..4 {
        let aside = |s: &(f64, Vec3, f64)| (s.2 * s.2 - s.0 * s.0).max(0.0).sqrt();
        if aside(&x).max(aside(&y)) <= 0.05 * x.1.cross(y.1).norm() * apart + noise {
            break;
        }
        if !(a.follow(h) && b.follow(h)) {
            return None;
        }
        (x, y) = (a.look(h), b.look(h));
    }
    for _ in 0..12 {
        let err = x.2.max(y.2);
        if err <= noise {
            break;
        }
        let old = (a.uv, b.uv);
        let q = p - step(p, x.0, x.1, y.0, y.1);
        if !(a.follow(q) && b.follow(q)) {
            return None;
        }
        let (x2, y2) = (a.look(q), b.look(q));
        let left = x2.2.max(y2.2);
        if left.is_nan() || left >= err {
            (a.uv, b.uv) = old;
            break;
        }
        (p, x, y) = (q, x2, y2);
    }
    (x.2.max(y.2) < 1e4 * noise).then_some((p, x.1, y.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Curve;
    use crate::intersect::{SurfacePair, intersect_surfaces};
    use crate::math::{Frame, sin_cos, vec::vec3};
    use std::f64::consts::TAU;

    /// The curve of Viviani: a sphere, and a cylinder of half its radius that
    /// touches it from inside at (2, 0, 0). The half above the equator begins
    /// and ends there.
    fn viviani(n: usize) -> SectionCurve {
        let a = Surface::Sphere { f: Frame::WORLD, r: 2.0 };
        let b = Surface::Cylinder { f: Frame::WORLD.at(vec3(1.0, 0.0, 0.0)), r: 1.0 };
        let at = |k: usize| {
            let u = TAU * k as f64 / n as f64;
            let ((s, c), h) = (sin_cos(u), sin_cos(0.5 * u).0);
            vec3(1.0 + c, s, 2.0 * h)
        };
        let points: Vec<_> = (0..=n).map(at).collect();
        SectionCurve::new(a, b, &points, false)
    }

    #[test]
    fn a_curve_that_ends_where_its_surfaces_touch() {
        let diagonal = 0.5f64.sqrt();
        for n in [12, 40, 4000] {
            let c = viviani(n);
            let len = c.domain().1;
            // The directions follow from the derivative of the curve.
            for (t, want) in
                [(0.0, vec3(0.0, diagonal, diagonal)), (len, vec3(0.0, diagonal, -diagonal))]
            {
                let (p, d) = c.d1(t);
                assert!(p.dist(vec3(2.0, 0.0, 0.0)) < 1e-12, "{n}: {p:?}");
                assert!((d.unit() - want).norm() < 1e-9, "{n}: {d:?}");
            }
            // Close to the ends, where the surfaces are almost parallel, and in
            // between.
            let near = (0..60).map(|k| len * 0.5f64.powi(k));
            for t in near.clone().chain(near.map(|t| len - t)) {
                let (p, d) = c.d1(t);
                let off = c.a.dist(p).abs().max(c.b.dist(p).abs());
                assert!(off < 1e-9, "{n}: {off:e} off at {t:e}");
                // On the curve itself, not only close to both surfaces.
                let half = (0.5 * p.z).clamp(0.0, 1.0);
                assert!((p.x - 2.0 * (1.0 - half * half)).abs() < 1e-8, "{n}: {p:?} at {t:e}");
                let h = 1e-5;
                if t > h && t < len - h {
                    let slope = (c.eval(t + h) - c.eval(t - h)) / (2.0 * h);
                    assert!((slope - d).norm() < 1e-4, "{n}: {slope:?} {d:?} at {t:e}");
                }
            }
        }
    }

    /// Two tubes of one radius that lie on the same plane. Their lines of
    /// contact with it cross at a small angle, and the tubes touch there.
    #[test]
    fn tubes_that_touch_at_a_small_angle() {
        let (r, ra, rb) = (1.25, 2.0, 4.5);
        for angle in [0.5, 0.1, 0.03, 0.01] {
            // The distance between the centres, from the law of cosines.
            let (s, c) = sin_cos(angle);
            let far = (ra * ra + rb * rb - 2.0 * ra * rb * c).sqrt();
            let torus = |x: f64, major: f64| {
                let f = Frame::WORLD.at(vec3(x, 0.0, r));
                Surface::Torus { f, major, minor: r }
            };
            let (a, b) = (torus(0.0, ra), torus(far, rb));
            // Where the lines of contact cross, and the way between them.
            let y = ra * rb * s / far;
            let x = (far * far + ra * ra - rb * rb) / (2.0 * far);
            let p = vec3(x, y, 0.0);
            let way = (vec3(-y, x, 0.0) / ra + vec3(-y, x - far, 0.0) / rb).unit();
            let region = Aabb::from_points([p]).grow(2.0);
            let SurfacePair::Meets { curves, .. } = intersect_surfaces(&a, &b, &region, 1e-7)
            else {
                panic!("they are different surfaces");
            };
            let mut seen = 0;
            for c in &curves {
                let Curve::Section(s) = &c.curve else { continue };
                let len = s.domain().1;
                for (t, h) in [(0.0, 1.0), (len, -1.0)] {
                    let (q, d) = s.d1(t);
                    if q.dist(p) > 1e-6 {
                        continue;
                    }
                    seen += 1;
                    assert!(!s.is_loose_at(t));
                    // One curve leaves between the lines, the other one across.
                    let along = d.unit().dot(way).abs();
                    assert!(along.min((along - 1.0).abs()) < 1e-6, "{angle}: {d:?} {way:?}");
                    for k in 2..9 {
                        let step = 10f64.powi(-k);
                        let turn = (s.d1(t + h * step).1 - d).norm();
                        assert!(turn < 2.0 * step / angle + 1e-9, "{angle}: {turn:e} in {step:e}");
                    }
                }
            }
            assert!(seen >= 2, "{angle}: {seen}");
        }
    }

    #[test]
    fn a_touching_end_moves_with_the_curve() {
        let c = viviani(24);
        let m = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(0.3, -0.2, 0.4), 0.7);
        let moved = c.transformed(&m);
        for k in 0..=50 {
            let t = c.domain().1 * k as f64 / 50.0;
            assert!(moved.eval(t).dist(m.point(c.eval(t))) < 1e-11);
        }
    }
}
