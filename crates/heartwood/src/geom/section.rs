//! The exact intersection curve of two surfaces.
//!
//! The curve is stored as a short list of nodes that lie on both surfaces. A
//! cubic through the nodes gives a first guess; evaluation then slides the
//! guess onto both surfaces inside the plane normal to the cubic. The result is
//! a smooth, deterministic parametrisation of the true intersection, so there
//! is no approximation error for later operations to build on.

use super::{Mover, Surface};
use crate::math::poly::{find_root, find_root_to};
use super::free::between;
use crate::intersect::free::FreeLine;
use crate::intersect::{Place, follows};
use crate::math::{Aabb, Point, Transform, Vec2, Vec3, sin_cos, sq, vec::vec2};
use smallvec::SmallVec;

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
    /// Pieces between two nodes on which the cubic is the curve, by the number of
    /// the first node. The surfaces touch there, or almost, so that the normals
    /// say little about where they meet. Empty when there are none.
    pub(crate) own: Vec<bool>,
}

impl SectionCurve {
    /// Builds the curve through `points`, which must lie on both surfaces and
    /// be close enough together that the tangent turns by well under a right
    /// angle between neighbours. A closed curve repeats its first point.
    pub fn new(a: Surface, b: Surface, points: &[Point], closed: bool) -> SectionCurve {
        SectionCurve::build(a, b, points, closed, &[], [false; 2], |_| None)
    }

    /// The same for a branch of which some points are to stay as they are, with
    /// the directions in `fixed`, and with ends where the surfaces touch.
    pub(crate) fn between(
        a: Surface,
        b: Surface,
        points: &[Point],
        closed: bool,
        fixed: &[Option<Vec3>],
        touch: [bool; 2],
    ) -> SectionCurve {
        let mut c = SectionCurve::build(a, b, points, closed, fixed, touch, |_| None);
        c.settle();
        c
    }

    /// Leaves out nodes that rounding put in the wrong order. Along two surfaces that
    /// stand at a small angle it moves them by its size over the sine.
    fn put_in_order(&mut self) {
        let (mut i, before) = (0, self.nodes.len());
        while i + 1 < self.nodes.len() && self.nodes.len() > 4 {
            if !self.turns_back(i) || self.nodes[i].p.dist(self.nodes[i + 1].p) > self.unsure(i) {
                i += 1;
                continue;
            }
            // The ends stay.
            let k = if i + 2 == self.nodes.len() { i } else { i + 1 };
            self.nodes.remove(k);
            if !self.own.is_empty() {
                self.own.remove(k);
                self.own[k - 1] = true;
            }
            i = k - 1;
        }
        if self.nodes.len() < before {
            for i in 1..self.nodes.len() {
                self.nodes[i].t = self.nodes[i - 1].t + self.nodes[i].p.dist(self.nodes[i - 1].p);
            }
        }
    }

    /// Makes sure that Newton's method stays on one branch between the nodes. A piece
    /// for which this is not proved is halved a few times. Two proofs in a row are one
    /// for both pieces, so a node on another branch does no harm. Where none is found
    /// the cubic is the curve: next to a contact, or closer together than rounding can
    /// tell, the curve could jump to another branch and back.
    fn settle(&mut self) {
        if self.own.is_empty() {
            self.put_in_order();
        }
        let (a, b) = (self.a.clone(), self.b.clone());
        let place = |n: &Node| {
            let ((da, na), (db, nb)) = (a.near(n.p), b.near(n.p));
            let bend = a.max_curvature(n.p) + b.max_curvature(n.p);
            // The proof is for ends on the curve, and has room for a little less.
            let sine = na.cross(nb).norm();
            let off = da.abs().max(db.abs());
            let fixed = off > 100.0 * rounding(n.p) && off * bend > 0.05 * sq(sine);
            Place { p: n.p, d: n.d, sine, bend, fixed }
        };
        let mut last = place(&self.nodes[0]);
        // The end of the piece that is being halved, and how far that goes.
        let (mut until, mut least) = (0.0, 0.0);
        let (mut i, mut halved) = (0, false);
        while i + 1 < self.nodes.len() {
            let next = place(&self.nodes[i + 1]);
            let (s, t) = (self.nodes[i].t, self.nodes[i + 1].t);
            if s >= until {
                (until, least) = (t, ((t - s) / 100.0).max(1e-6));
            }
            let own = self.own.get(i).is_some_and(|own| *own);
            let fixed = last.fixed || next.fixed;
            if !own && (fixed || self.turns_back(i) || last.hides(&next, (&a, &b))) {
                if !fixed && t - s > least.max(noise(last.p, last.sine)).max(noise(next.p, next.sine)) {
                    self.add_node(0.5 * (s + t));
                    if !self.own.is_empty() {
                        self.own.insert(i, false);
                    }
                    halved = true;
                    continue;
                }
                self.own.resize(self.nodes.len() - 1, false);
                self.own[i] = true;
            }
            last = next;
            i += 1;
        }
        if halved {
            self.put_in_order();
        }
    }

    /// The same for a branch that was traced on free-form surfaces.
    pub fn traced(a: Surface, b: Surface, l: &FreeLine) -> SectionCurve {
        let inside = |s: &Surface, uv: &[Vec2], i: usize| {
            s.free().map_or(vec2(0.0, 0.0), |s| s.surface().confine(uv[i]))
        };
        let feet: Vec<_> = (0..l.points.len())
            .map(|i| [inside(&a, &l.uv[0], i), inside(&b, &l.uv[1], i)])
            .collect();
        SectionCurve::build(a, b, &l.points, l.closed, &[], [false; 2], |i| Some(feet[i]))
    }

    /// `known` tells where a point is on free-form surfaces.
    fn build(
        a: Surface,
        b: Surface,
        points: &[Point],
        closed: bool,
        fixed: &[Option<Vec3>],
        touch: [bool; 2],
        known: impl Fn(usize) -> Option<[Vec2; 2]>,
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
        let given = |i: usize| fixed.get(i).copied().flatten();
        for i in 0..n {
            if i > 0 {
                t += points[i].dist(points[i - 1]);
            }
            if let Some(d) = given(i) {
                nodes.push(Node { t, p: points[i], d });
                continue;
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
            let x = if free {
                let last = feet.last().copied();
                let mut f = known(i).unwrap_or_else(|| {
                    [(&a, 0), (&b, 1)].map(|(s, k)| foot(s, p, last.map(|l: [Vec2; 2]| l[k])))
                });
                let normal = |s: &Surface, uv: Vec2| s.near_from(p, &mut Some(uv)).1;
                let mut x = normal(&a, f[0]).cross(normal(&b, f[1]));
                if i > 0 && i + 1 < n && x.norm() > 1e-6 {
                    let mut exact = Some(f);
                    let (q, na, nb) = slide(&a, &b, p, chord, &mut exact);
                    if let Some(at) = exact {
                        (p, f, x) = (q, at, na.cross(nb));
                    }
                }
                feet.push(f);
                x
            } else if i > 0 && i + 1 < n {
                let (q, na, nb) = slide(&a, &b, p, chord, &mut None);
                p = q;
                na.cross(nb)
            } else {
                a.normal(p).cross(b.normal(p))
            };
            let d = if x.norm() > telling(&a, &b, p) {
                if x.dot(chord) < 0.0 { -x.unit() } else { x.unit() }
            } else {
                // The way of the circle through three points, inside the surface.
                // Two chords of different length count by the other's.
                let (e, f) = (p - prev, next - p);
                let (l, m) = (e.norm(), f.norm());
                let way = if l.min(m) > 0.0 { e * (m / l) + f * (l / m) } else { chord };
                // At a pole of a free-form surface the normal can be anything.
                let way = if free { way } else { way.reject(a.normal(p)) };
                way.try_unit().unwrap_or(chord.unit())
            };
            nodes.push(Node { t, p, d });
        }
        let mut c = SectionCurve { a, b, nodes, feet, closed, own: Vec::new() };
        if !fixed.is_empty() {
            // Next to a point that is a little off the surfaces the cubic leads to
            // the first that is not.
            let off = |k: usize| given(k).is_some() && c.gap(c.nodes[k].p) > 100.0 * rounding(c.nodes[k].p);
            let both = |i: usize| given(i).is_some() && given(i + 1).is_some();
            c.own = (0..n - 1).map(|i| both(i) || off(i) || off(i + 1)).collect();
        } else if !closed {
            let ends = [c.refine_end(false, touch[0]), c.refine_end(true, touch[1])];
            if ends != [false; 2] {
                let last = c.nodes.len() - 2;
                c.own = (0..=last).map(|i| i == 0 && ends[0] || i == last && ends[1]).collect();
            }
        }
        c
    }

    /// How far a point is off the surfaces.
    fn gap(&self, p: Point) -> f64 {
        self.a.dist(p).abs().max(self.b.dist(p).abs())
    }

    /// Where the surfaces touch in an end node, takes the direction of the
    /// curve from their curvatures and adds a node close by. Returns whether it
    /// did. Within a known distance they do even if the normals differ a little.
    fn refine_end(&mut self, last: bool, touch: bool) -> bool {
        let k = if last { self.nodes.len() - 1 } else { 0 };
        let (p, (na, nb)) = (self.nodes[k].p, self.normals(k));
        if !touch && na.cross(nb).norm() > 1e-6 {
            return false;
        }
        let gap = self.gap(p);
        let first = touch_zone(&self.a, &self.b, p, gap);
        if !touch {
            return self.end_within(last, false, first);
        }
        let clear = self.clear(last, first, gap, na.cross(nb).norm());
        // One cubic does not go far on a curve that bends, so shorter ones come
        // next. Longer ones help where the branch is not yet clear of others.
        let shorter = std::iter::successors(Some(clear), |r| (*r > first).then(|| (r / 1.5).max(first)));
        let most = 0.25 * self.domain().1;
        let longer = std::iter::successors(Some(1.5 * clear), |r| Some(1.5 * r)).take_while(|r| *r < most);
        let nodes = self.nodes.clone();
        let mut best = (f64::INFINITY, Vec::new());
        for reach in shorter.chain(longer) {
            self.nodes.clone_from(&nodes);
            self.leave_zone(last, reach);
            let piece = |c: &Self| if last { c.nodes.len() - 2 } else { 0 };
            let end = |c: &Self| if last { c.nodes.len() - 1 } else { 0 };
            let way = self.nodes[end(self)].d;
            self.end_within(last, true, reach);
            if reach <= first {
                // So close to another contact the way that was measured can be that of
                // another branch. Then the way to the next node is better.
                let (k, off) = (end(self), self.strays(piece(self)));
                let measured = std::mem::replace(&mut self.nodes[k].d, way);
                if self.strays(piece(self)) >= off {
                    self.nodes[k].d = measured;
                }
            }
            if self.fits(last, 2.0 * gap + 1e-8) {
                return true;
            }
            let off = self.strays(piece(self));
            if off < best.0 {
                best = (off, self.nodes.clone());
            }
        }
        self.nodes = best.1;
        true
    }

    /// How far the cubic between two nodes goes off the surfaces. Beside an apex it can
    /// do so close to an end.
    fn strays(&self, i: usize) -> f64 {
        let (a, b) = (self.nodes[i].t, self.nodes[i + 1].t);
        [0.03, 0.1, 0.3, 0.5, 0.7, 0.9, 0.97].iter().fold(0.0, |m, k| self.gap(self.guess(a + k * (b - a)).0).max(m))
    }

    /// How far off the surfaces the curve is at its nodes, and where a cubic stands
    /// for it. Whoever found the nodes solved some equation, and this does not ask
    /// which one.
    pub(crate) fn astray(&self) -> f64 {
        let off = self.nodes.iter().fold(0.0, |m, n| self.gap(n.p).max(m));
        let own = (0..self.own.len()).filter(|&i| self.own[i]);
        let astray = |i: usize| {
            // A cubic that turns back goes up to 4/27 of its length out of its way.
            let way = 0.15 * (self.nodes[i + 1].t - self.nodes[i].t);
            let lost = self.turns_back(i) && way > self.unsure(i);
            self.strays(i).max(if lost { way } else { 0.0 })
        };
        own.fold(off, |m, i| astray(i).max(m))
    }

    /// How far rounding can move either end of a piece along the curve.
    fn unsure(&self, i: usize) -> f64 {
        let end = |n: &Node| noise(n.p, self.a.normal(n.p).cross(self.b.normal(n.p)).norm());
        end(&self.nodes[i]).max(end(&self.nodes[i + 1]))
    }

    /// Whether the curve leaves a node or gets to the next one the wrong way. Then
    /// they are closer together than they are known, or on both sides of a hairpin.
    fn turns_back(&self, i: usize) -> bool {
        let (x, y) = (&self.nodes[i], &self.nodes[i + 1]);
        let e = y.p - x.p;
        x.d.dot(e).min(y.d.dot(e)) <= 0.0
    }

    /// Whether the cubic at an end stays that close to both surfaces, and the next
    /// one leads to the same branch.
    fn fits(&self, last: bool, off: f64) -> bool {
        let n = self.nodes.len();
        if n < 3 {
            return true;
        }
        let (i, j) = if last { (n - 2, n - 3) } else { (0, 1) };
        let node = |k: usize| (self.nodes[k].p, self.nodes[k].d);
        self.strays(i) <= off
            && follows((&self.a, &self.b), node(j), node(j + 1)).is_some()
    }

    /// The same with a zone of a given size.
    fn end_within(&mut self, last: bool, touch: bool, reach: f64) -> bool {
        let p = self.nodes[if last { self.nodes.len() - 1 } else { 0 }].p;
        let n = self.nodes.len();
        let (i, j) = if last { (n - 1, n - 2) } else { (0, 1) };
        let (na, nb) = self.normals(i);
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
        if root > 0.05 * bend && turn.abs() < 0.5 {
            self.nodes[i].d = (e + f * turn).unit();
        } else {
            // Contact of a higher order, as at the joint of two bends of a
            // pipe: measure at two distances which way the curve goes.
            let way = |s: f64| self.way_out(p, e, f, s);
            match (way(reach), way(2.0 * reach)) {
                (Some(near), Some(far)) => {
                    let (sin, cos) = sin_cos(2.0 * near - far);
                    self.nodes[i].d = e * cos + f * sin;
                }
                // Two branches can leave at so small an angle that both are
                // missed. The way to the next node will do for a known touch.
                _ if touch => {}
                _ => return false,
            }
        }
        let len = (self.nodes[j].t - self.nodes[i].t).abs();
        if len > 2.0 * reach {
            self.add_node(if last { self.nodes[i].t - reach } else { reach });
        }
        true
    }

    /// How far from an end, at least `reach`, the branch can be told from others.
    /// What is left of a `gap` between the surfaces at the end moves it by the gap
    /// over the sine of their angle. That has to be little compared with the way
    /// to another branch, which is about the sine over the curvature. The sine of
    /// what is left of an angle at the end, `twist`, counts as well.
    ///
    /// Two surfaces that are almost the same are nowhere clear of each other. Then
    /// it is no use to go far.
    fn clear(&self, last: bool, first: f64, gap: f64, twist: f64) -> f64 {
        let mut reach = first;
        while 4.0 * reach < self.domain().1 {
            let (sine, bend) = self.sine_at(last, reach);
            // Beyond a tenth nothing is in doubt.
            if sine >= ((32.0 * gap * bend).sqrt() + 8.0 * twist).min(0.1) {
                return reach;
            }
            reach *= 1.5;
        }
        first
    }

    /// The sine of the angle between the surfaces about `s` away from an end, and
    /// the larger curvature there.
    fn sine_at(&self, last: bool, s: f64) -> (f64, f64) {
        let t = if last { self.domain().1 - s } else { s };
        let (h, dh, _) = self.guess(t);
        let (p, na, nb) = slide(&self.a, &self.b, h, dh, &mut self.feet_at(t));
        (na.cross(nb).norm(), self.a.max_curvature(p).max(self.b.max_curvature(p)))
    }

    /// Adds a node to an open curve.
    fn add_node(&mut self, t: f64) {
        let (h, dh, _) = self.guess(t);
        let mut feet = self.feet_at(t);
        let (p, na, nb) = slide(&self.a, &self.b, h, dh, &mut feet);
        let x = na.cross(nb);
        let d = if x.norm() > telling(&self.a, &self.b, p) { x } else { dh.reject(na) };
        let d = d.unit();
        let at = self.locate(t) + 1;
        self.nodes.insert(at, Node { t, p, d: if d.dot(dh) < 0.0 { -d } else { d } });
        if let Some(f) = feet {
            self.feet.insert(at, f);
        }
    }

    /// Puts one node at the distance `reach` from an end in place of all that
    /// are closer, and takes the direction at the end from it. So close to a
    /// touch the nodes can belong to any of the branches that cross there.
    fn leave_zone(&mut self, last: bool, reach: f64) {
        let n = self.nodes.len();
        let p = self.nodes[if last { n - 1 } else { 0 }].p;
        // Index of the node that is `k` nodes away from the end.
        let from = |k: usize| if last { n - 1 - k } else { k };
        let far = (1..n - 1).find(|&k| self.nodes[from(k)].p.dist(p) >= reach).unwrap_or(n - 1);
        let (mut a, mut b) = (self.nodes[from(far - 1)].t, self.nodes[from(far)].t);
        let next = if self.nodes[from(far)].p.dist(p) > 2.0 * reach && far > 1 {
            for _ in 0..30 {
                let m = 0.5 * (a + b);
                if self.guess(m).0.dist(p) < reach { a = m } else { b = m }
            }
            self.add_node(b);
            // The new node comes after those that go, seen from the end.
            1
        } else {
            0
        };
        let gone = if last { n - far + next..n - 1 + next } else { 1..far };
        self.nodes.drain(gone);
        let n = self.nodes.len();
        let (end, by) = if last { (n - 1, n - 2) } else { (0, 1) };
        let chord = self.nodes[by].p - p;
        let d = chord.unit();
        // The way over the nodes that are gone may have been longer.
        let more = chord.norm() - (self.nodes[by].t - self.nodes[end].t).abs();
        self.nodes[if last { end..n } else { by..n }].iter_mut().for_each(|x| x.t += more);
        // The direction of a parabola with that chord and the direction there.
        self.nodes[end].d = (d * if last { -2.0 } else { 2.0 } - self.nodes[by].d).unit();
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

    pub fn domain(&self) -> (f64, f64) {
        (0.0, self.nodes[self.nodes.len() - 1].t)
    }

    /// The parameters of the nodes between two others. On a closed curve these can be
    /// some turns away from the first one.
    pub(crate) fn nodes_in(&self, t0: f64, t1: f64) -> impl Iterator<Item = f64> {
        let len = self.domain().1;
        let turn = |t: f64| if self.closed { (t / len).floor() as i64 } else { 0 };
        // The first node of a closed curve is the last one as well.
        let nodes = &self.nodes[self.closed as usize..];
        let all = (turn(t0)..=turn(t1)).flat_map(move |k| nodes.iter().map(move |n| n.t + k as f64 * len));
        all.filter(move |t| *t > t0 && *t < t1)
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
        let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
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

    /// About where the curve is nearest to a point. The two sides of a thin
    /// crescent are closer to each other than the curve is to its chords, so
    /// chords only say which cubics are too far away.
    pub(crate) fn nearest(&self, p: Point) -> f64 {
        // The square of the distance from every chord, and the place on it.
        let chords: SmallVec<[(f64, f64); 64]> = self.nodes.windows(2).map(|w| {
            let e = w[1].p - w[0].p;
            let k = ((p - w[0].p).dot(e) / e.norm2().max(1e-300)).clamp(0.0, 1.0);
            ((w[0].p + e * k).dist2(p), k)
        }).collect();
        let first = (0..chords.len()).min_by(|&i, &j| chords[i].0.total_cmp(&chords[j].0)).unwrap();
        let on_cubic = |i: usize| {
            let h = self.nodes[i + 1].t - self.nodes[i].t;
            let mut t = chords[i].1 * h;
            for _ in 0..2 {
                let (q, d, _) = self.guess_in(i, t);
                t = (t + (p - q).dot(d) / d.norm2().max(1e-300)).clamp(0.0, h);
            }
            (self.guess_in(i, t).0.dist(p), self.nodes[i].t + t)
        };
        let mut best = on_cubic(first);
        for (i, c) in chords.iter().enumerate() {
            // A cubic stays within a fifth of its length from its chord.
            let reach = best.0 + 0.2 * (self.nodes[i + 1].t - self.nodes[i].t);
            if i != first && c.0 <= reach * reach {
                let next = on_cubic(i);
                if next.0 < best.0 {
                    best = next;
                }
            }
        }
        best.1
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
        if self.own.get(i) == Some(&true) {
            return 0.0;
        }
        let at = |k: usize| {
            // An apex has no normal, and nothing is moved there.
            let tip = |s: &Surface| s.apex().is_some_and(|x| x.dist(self.nodes[k].p) < 1e-9);
            if tip(&self.a) || tip(&self.b) {
                return 0.0;
            }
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
        let go = |s: &Surface, j: usize| s.free().map_or(f[j], |s| between(s.surface(), f[j], g[j], k));
        Some([go(&self.a, 0), go(&self.b, 1)])
    }

    /// Which of the two surfaces is this one.
    fn side_of(&self, s: &super::Free) -> Option<usize> {
        let mine = |o: &Surface| o.free().is_some_and(|o| std::ptr::eq(o, s) || o == s);
        if mine(&self.a) { Some(0) } else if mine(&self.b) { Some(1) } else { None }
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
        let node = |k: usize| (self.nodes[k % n].t + (turn + (k / n) as f64) * len, self.nodes[k % n].p);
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
        let (a, b) = (from.max(t0), (from + self.nodes[lo % n + 1].t - self.nodes[lo % n].t).min(t1));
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
                let end = k == 0 && self.own.first() == Some(&true)
                    || k + 1 == n && self.own.last() == Some(&true);
                return (self.nodes[k].p, self.nodes[k].d, self.feet.get(k).copied().filter(|_| !end));
            }
        }
        let (h, dh, ddh) = self.guess(t);
        if self.own.get(i) == Some(&true) {
            return (h, dh, None);
        }
        let mut feet = self.feet_at(t);
        let (p, na, nb) = slide(&self.a, &self.b, h, dh, &mut feet);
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
            own: self.own.clone(),
        }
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

/// The sine between two surfaces below which their normals say nothing about the
/// direction in which they meet. Rounding moves a point by its size over the sine,
/// and the normals turn by that times the curvature.
pub(crate) fn telling(a: &Surface, b: &Surface, p: Point) -> f64 {
    let bend = if a.free().is_some() || b.free().is_some() {
        0.0
    } else {
        a.max_curvature(p).max(b.max_curvature(p)).min(1e3)
    };
    (10.0 * (rounding(p) * bend).sqrt()).max(1e-6)
}

/// How far off a distance from a surface near `p` can be from rounding.
pub(crate) fn rounding(p: Point) -> f64 {
    4e-16 * (25.0 + p.abs().max_elem())
}

/// How far apart points of a curve have to be for their order to be certain, where the
/// surfaces stand at an angle with this sine. Rounding moves them by its size over that.
pub(crate) fn noise(p: Point, sine: f64) -> f64 {
    64.0 * rounding(p) / sine.max(1e-9)
}

/// How far around a point where two surfaces touch within `tol` a curve that
/// they have in common is to be told from the curvatures there. Closer than this
/// they are so near to each other that rounding, or what is left of the gap,
/// decides where they meet.
pub(crate) fn touch_zone(a: &Surface, b: &Surface, p: Point, tol: f64) -> f64 {
    let (na, nb) = (a.normal(p), b.normal(p));
    let e = na.any_perp();
    let f = na.cross(e);
    let side = if na.dot(nb) < 0.0 { -1.0 } else { 1.0 };
    let gap = |t: Vec3| a.normal_curvature(p, t) - side * b.normal_curvature(p, t);
    let (qe, qf) = (gap(e), gap(f));
    let qm = gap((e + f).unit()) - 0.5 * (qe + qf);
    let bend = a.max_curvature(p).max(b.max_curvature(p));
    let root = (qm * qm - qe * qf).max(0.0).sqrt();
    // Contact of a higher order says nothing about how fast they part.
    let plain = root > 0.05 * bend;
    let (short, part) = if plain { ((root / bend).min(1.0), root) } else { (1.0, 0.05 * bend) };
    (2e-3 / bend * short).max(4.0 * (2.0 * tol / part).sqrt())
}

/// Moves `h` onto both surfaces inside the plane through `h` normal to `dir`.
/// Returns the point and the two surface normals there. `feet` says about where
/// that is on free-form surfaces, and is brought up to date.
pub fn slide(
    a: &Surface,
    b: &Surface,
    h: Point,
    dir: Vec3,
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
            if let Some(found) = slide_free(&mut sides, h, &step) {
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
        // A full step can be too long where the surfaces almost touch. Where the
        // distances do not say clearly that it helped, what tells is whether the same
        // equations ask for a shorter step from there. The distances can grow in a
        // good step along two surfaces that are nearly the same.
        let way = step(p, da, na, db, nb);
        let better = [1.0, 0.5, 0.25, 0.125, 0.0625].into_iter().find_map(|k| {
            let q = p - way * k;
            let ((dx, nx), (dy, ny)) = (a.near(q), b.near(q));
            let good = dx.abs().max(dy.abs()) < 0.25 * err || step(q, dx, na, dy, nb).norm2() < way.norm2();
            good.then_some((q, dx, nx, dy, ny))
        });
        let Some(next) = better else { break };
        (p, da, na, db, nb) = next;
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
        let (q, du, dv) = self.at;
        let (n, w) = (du.cross(dv).unit(), p - q);
        (w.dot(n), n, w.norm())
    }
    /// The normal in the end. Next to a pole the product of the derivatives is nothing
    /// but rounding, which does no harm to the point.
    fn settled(&self, n: Vec3) -> Vec3 {
        let (_, du, dv) = self.at;
        match self.s.free() {
            Some(s) if du.norm2().min(dv.norm2()) < 1e-10 * du.norm2().max(dv.norm2()) => {
                s.surface().normal(self.uv.x, self.uv.y)
            }
            _ => n,
        }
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
    step: &impl Fn(Point, f64, Vec3, f64, Vec3) -> Vec3,
) -> Option<(Point, Vec3, Vec3)> {
    let noise = 1e-15 * (10.0 + h.abs().max_elem());
    let mut p = h;
    let (mut x, mut y) = (a.look(p), b.look(p));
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
    (x.2.max(y.2) < 1e4 * noise).then(|| (p, a.settled(x.1), b.settled(y.1)))
}
