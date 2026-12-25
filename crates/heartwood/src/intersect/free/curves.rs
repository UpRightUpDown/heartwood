//! Turns arcs between knots into curves with evenly spaced points.
//!
//! A first pass walks along the arcs and adds points until the curve turns
//! little from one to the next. That tells how sharply it bends everywhere. A
//! second pass then places the points that are handed out: closer together
//! where the curve bends, with spacing that changes slowly, and all solved for
//! afresh on the surfaces themselves.

use super::cells::{Fail, LINK, NODE, Tracer};
use super::other::Against;
use super::roots;
use super::side::{Cell, Side};
use super::{FreeCrossing, FreeLine, FreeTrace};
use crate::geom::section::{Node, cubic, mirror};
use crate::math::vec::vec2;
use crate::math::{Point, Vec2, Vec3, exp, ln};

/// The turn from one point to the next, in radian.
const TURN: f64 = 0.2;
/// The largest angle between the curve and a chord in the first pass.
const CHORD: f64 = 0.12;
/// A turn above this at one point is a kink. The curve is cut there.
const KINK: f64 = 0.1;

/// A point on both surfaces.
#[derive(Clone, Copy)]
pub struct Spot {
    /// Positions on both patches of a pair.
    x: [f64; 4],
    pub p: Point,
    /// The direction in which the curve runs, a unit vector.
    pub d: Vec3,
    /// Distance between the two surfaces.
    gap: f64,
    /// The sine of the angle between them.
    sine: f64,
}

impl Spot {
    /// `x`, the point, the unit normals of both surfaces, and the distance.
    fn new(x: [f64; 4], p: Point, na: Vec3, nb: Vec3, gap: f64) -> Spot {
        let d = na.cross(nb);
        Spot { x, p, d: d.unit(), gap, sine: d.norm() }
    }
}

/// A nearly straight stretch of a curve inside one pair, or between two of
/// them.
#[derive(Clone, Copy)]
pub struct Step {
    pub ends: [Spot; 2],
    /// The pair to which each end belongs.
    pub leaf: [u32; 2],
    /// It leads through a place of contact.
    pub link: bool,
}

impl Step {
    fn length(&self) -> f64 {
        self.ends[0].p.dist(self.ends[1].p)
    }
    /// How much the curve turns, as seen from its chord.
    fn turn(&self) -> f64 {
        let e = (self.ends[1].p - self.ends[0].p).unit();
        2.0 * (self.ends[0].d - e).norm().max((self.ends[1].d - e).norm())
    }
}

/// How the points of a step crowd towards its ends. The sharpness falls off
/// from each end as `k / (1 + GROW k x)`, so its sum over a way `x` is a
/// logarithm. Where a curve is very sharp in a very short piece, this keeps the
/// next steps, which may be long, from getting as many points as if they were
/// as sharp.
#[derive(Clone, Copy, Debug, Default)]
struct Crowd {
    /// The sharpness at both ends.
    ends: [f64; 2],
    len: f64,
    /// The sum of the sharpness over the part that belongs to each end.
    parts: [f64; 2],
    /// How much the step turns by itself, spread evenly over it.
    turn: f64,
}

/// How fast the sharpness falls off beside a bend.
const GROW: f64 = 0.4 / TURN;

impl Crowd {
    fn new(ends: [f64; 2], len: f64, turn: f64) -> Self {
        let [a, b] = ends;
        let mut out = Crowd { ends, len, parts: [0.0; 2], turn };
        if a > 0.0 && b > 0.0 {
            // Where both are the same.
            let x = (0.5 * (len + (1.0 / b - 1.0 / a) / GROW)).clamp(0.0, len);
            out.parts = [(a, x), (b, len - x)].map(|(k, x)| ln(1.0 + GROW * k * x) / GROW);
        }
        out
    }

    fn all(&self) -> f64 {
        self.turn.max(self.parts[0] + self.parts[1])
    }

    /// The place up to which the part `f` of the points come, as a part of the
    /// length.
    fn at(&self, f: f64) -> f64 {
        let all = self.parts[0] + self.parts[1];
        if self.turn >= all {
            return f;
        }
        let way = |sum: f64, k: f64| (exp(GROW * sum) - 1.0) / (GROW * k) / self.len;
        let sum = f * all;
        if sum <= self.parts[0] {
            way(sum, self.ends[0]).min(1.0)
        } else {
            (1.0 - way(all - sum, self.ends[1])).max(0.0)
        }
    }
}

/// The pair and the point at the joint before step `i`, or at the very end.
fn joint(steps: &[Step], i: usize) -> (u32, &Spot) {
    match steps.get(i) {
        Some(s) => (s.leaf[0], &s.ends[0]),
        None => (steps[i - 1].leaf[1], &steps[i - 1].ends[1]),
    }
}

/// A finished point with its parameters on both surfaces.
type Dot = (Point, [f64; 4]);

/// A point of a finished line.
#[derive(Clone, Copy)]
struct Mark {
    dot: Dot,
    /// The way to the next point leads through a place of contact.
    held: bool,
    /// The direction of the line at the ends of such ways, else zero.
    d: Vec3,
}

impl Mark {
    fn new(dot: Dot) -> Self {
        Mark { dot, held: false, d: Vec3::ZERO }
    }
}

/// Puts a line behind another one that ends where it begins.
fn join(line: &mut Vec<Mark>, next: &[Mark]) {
    if let (Some(a), Some(b)) = (line.last_mut(), next.first())
        && a.dot.0 == b.dot.0
    {
        a.held = b.held;
        if b.d != Vec3::ZERO {
            a.d = b.d;
        }
        line.extend_from_slice(&next[1..]);
    } else {
        line.extend_from_slice(next);
    }
}

impl Tracer<'_> {
    pub fn curves(&self, tiny: f64) -> Result<FreeTrace, Fail> {
        let mut out = FreeTrace::default();
        for n in &self.nodes {
            if self.region.grow(self.tol).contains(n.p) {
                let uv = [vec2(n.at[0], n.at[1]), vec2(n.at[2], n.at[3])];
                out.crossings.push(FreeCrossing { p: n.p + self.a.origin(), uv });
            }
        }
        let mut done = self.idle.clone();
        done.resize(self.arcs.len(), false);
        // Curves with ends first, and then what is left: closed ones.
        for pass in 0..2 {
            for i in 0..self.arcs.len() {
                if done[i] {
                    continue;
                }
                let start = if pass == 0 {
                    let free = |e: usize| {
                        let k = self.arcs[i].ends[e].knot;
                        k & NODE != 0 || self.knots[k as usize].arcs.len() == 1
                    };
                    if free(0) {
                        0
                    } else if free(1) {
                        1
                    } else {
                        continue;
                    }
                } else {
                    0
                };
                let (arcs, closed) = self.walk(i, start, &mut done);
                self.draw(&arcs, closed, tiny, &mut out.lines)?;
            }
        }
        Ok(out)
    }

    /// Follows arcs from end `from` of arc `i`. Each comes with the end at
    /// which it is entered.
    pub fn walk(&self, i: usize, from: usize, done: &mut [bool]) -> (Vec<(usize, usize)>, bool) {
        let mut out = Vec::new();
        let (mut arc, mut e) = (i, from);
        loop {
            done[arc] = true;
            out.push((arc, e));
            let knot = self.arcs[arc].ends[1 - e].knot;
            if knot & NODE != 0 {
                return (out, false);
            }
            let came = (2 * arc + 1 - e) as u32;
            let Some(next) = self.knots[knot as usize].arcs.iter().find(|&&a| a != came) else {
                return (out, false);
            };
            (arc, e) = (*next as usize / 2, *next as usize % 2);
            if arc == i {
                return (out, true);
            }
        }
    }

    fn draw(
        &self,
        arcs: &[(usize, usize)],
        closed: bool,
        tiny: f64,
        out: &mut Vec<FreeLine>,
    ) -> Result<(), Fail> {
        let mut steps: Vec<Step> = Vec::with_capacity(2 * arcs.len());
        // Crossings at which the curve starts and ends.
        let mut stops = [None; 2];
        for (n, &(i, e)) in arcs.iter().enumerate() {
            let arc = &self.arcs[i];
            if arc.leaf == LINK {
                let [from, to] = [e, 1 - e].map(|e| self.beyond(i, e));
                steps.push(Step { ends: [from.1, to.1], leaf: [from.0, to.0], link: true });
                continue;
            }
            if arc.leaf & NODE != 0 {
                stops[usize::from(n > 0)] = Some((arc.leaf & !NODE) as usize);
                continue;
            }
            let ends = [self.spot(arc.leaf, arc.ends[e].x), self.spot(arc.leaf, arc.ends[1 - e].x)];
            self.refine(Step { ends, leaf: [arc.leaf; 2], link: false }, 0, &mut steps)?;
        }
        if steps.is_empty() {
            return Ok(());
        }
        // Curves run along the cross product of the normals.
        let along: f64 =
            steps.iter().map(|s| (s.ends[1].p - s.ends[0].p).dot(s.ends[0].d + s.ends[1].d)).sum();
        if along < 0.0 {
            // The directions are those of the cross product already.
            steps.reverse();
            for s in &mut steps {
                s.ends.reverse();
                s.leaf.reverse();
            }
            stops.reverse();
        }
        if !closed {
            self.trim(&mut steps, &mut stops);
        } else if !steps.iter().any(|s| self.near_region(s)) {
            return Ok(());
        }
        if steps.is_empty() || steps.iter().map(Step::length).sum::<f64>() <= self.tol {
            return Ok(());
        }
        // Cut at kinks. Very short steps have no reliable direction.
        let real: Vec<usize> = (0..steps.len()).filter(|&i| steps[i].length() > tiny).collect();
        let bent = |a: usize, b: usize| (steps[a].ends[1].d - steps[b].ends[0].d).norm() > KINK;
        let mut cuts: Vec<usize> =
            real.windows(2).filter(|w| bent(w[0], w[1])).map(|w| w[1]).collect();
        let mut closed = closed;
        if closed && !real.is_empty() {
            if bent(real[real.len() - 1], real[0]) {
                cuts.insert(0, real[0]);
            }
            if let Some(&first) = cuts.first() {
                steps.rotate_left(first);
                cuts.iter_mut().for_each(|c| *c -= first);
                cuts.remove(0);
                closed = false;
            }
        }
        let mut from = 0;
        cuts.push(steps.len());
        let last = cuts.len() - 1;
        for (n, &to) in cuts.iter().enumerate() {
            let ends = [stops[0].filter(|_| n == 0), stops[1].filter(|_| n == last)];
            self.place_points(&steps[from..to], closed, ends, tiny, out)?;
            from = to;
        }
        Ok(())
    }

    /// The pair on the other side of a knot at the end of a link, and the place of
    /// the knot in it.
    fn beyond(&self, link: usize, end: usize) -> (u32, Spot) {
        let knot = &self.knots[self.arcs[link].ends[end].knot as usize];
        let i = knot.arcs.iter().find(|&&a| a as usize / 2 != link).copied().unwrap_or(0) as usize;
        let arc = &self.arcs[i / 2];
        (arc.leaf, self.spot(arc.leaf, arc.ends[i % 2].x))
    }

    /// Whether a step may touch the region.
    fn near_region(&self, s: &Step) -> bool {
        let b = crate::math::Aabb::from_points([s.ends[0].p, s.ends[1].p]);
        b.grow(0.2 * s.length() + self.tol).overlaps(&self.region)
    }

    /// Drops the parts at both ends that lie outside the region.
    fn trim(&self, steps: &mut Vec<Step>, stops: &mut [Option<usize>; 2]) {
        let inside = |s: &Step| self.near_region(s);
        let Some(first) = steps.iter().position(inside) else {
            steps.clear();
            return;
        };
        let last = steps.iter().rposition(inside).unwrap_or(first);
        if last + 1 < steps.len() {
            steps.truncate(last + 1);
            stops[1] = None;
        }
        if first > 0 {
            steps.drain(..first);
            stops[0] = None;
        }
    }

    /// The point at known positions on the patches of a pair.
    pub fn spot(&self, leaf: u32, x: [f64; 4]) -> Spot {
        let c = &self.leaves[leaf as usize];
        let (p, au, av) = self.a.d1(c.a.patch, x[0], x[1]);
        let na = self.normal(&self.a, &c.a, &x[..2], au.cross(av));
        match &self.b {
            Against::Smooth(b) => {
                let (f, nb) = b.s.near(p + self.shift);
                Spot::new(x, p, na, nb, f.abs())
            }
            Against::Patches(b) => {
                let (q, bu, bv) = b.d1(c.b.patch, x[2], x[3]);
                let nb = self.normal(b, &c.b, &x[2..], bu.cross(bv));
                Spot::new(x, p.lerp(q, 0.5), na, nb, p.dist(q))
            }
        }
    }

    /// The unit normal of a surface at a position in a cell, given the cross
    /// product of the derivatives there.
    fn normal(&self, side: &Side, c: &Cell, x: &[f64], n: Vec3) -> Vec3 {
        let size = side.patches[c.patch as usize].size;
        if n.norm() > 1e-4 * size[0] * size[1] {
            n.unit()
        } else {
            side.normal(c.patch, x[0], x[1]).unwrap_or(c.n)
        }
    }

    /// Halves a step until the curve and its chord have nearly the same
    /// direction.
    fn refine(&self, s: Step, depth: u32, out: &mut Vec<Step>) -> Result<(), Fail> {
        let e = s.ends[1].p - s.ends[0].p;
        let len = e.norm();
        let sure = self.leaves[s.leaf[0] as usize].turn < 0.5 || depth > 0;
        let flat = |d: Vec3| d.cross(e).norm() <= CHORD * d.dot(e).abs();
        if depth > 14
            || len <= 1e-12 * self.region.diagonal()
            || (sure && s.ends.iter().all(|x| flat(x.d)) && s.ends[0].d.dot(s.ends[1].d) > 0.9)
        {
            out.push(s);
            return Ok(());
        }
        let m = self.between(&s, 0.5, true)?;
        self.refine(Step { ends: [s.ends[0], m], ..s }, depth + 1, out)?;
        self.refine(Step { ends: [m, s.ends[1]], ..s }, depth + 1, out)
    }

    /// The point of a branch at a fraction of the way through a step, measured
    /// by the parameter over which the branch is a graph. It lies on the moved
    /// surfaces or on the unmoved ones.
    pub fn between(&self, s: &Step, f: f64, moved: bool) -> Result<Spot, Fail> {
        if s.link {
            // The way is short and within tolerance, but no graph is known.
            return Ok(s.ends[0]);
        }
        let (a, b) = (&s.ends[0].x, &s.ends[1].x);
        let guess = std::array::from_fn(|k| a[k] * (1.0 - f) + b[k] * f);
        let leaf = s.leaf[0];
        let c = &self.leaves[leaf as usize];
        let spot = self.land(leaf, guess, c.folded.then(|| self.rises(c, a)))?;
        Ok(if moved { spot } else { self.unmoved(leaf, spot) })
    }

    /// Solves for the point of a branch where the parameter over which it is a
    /// graph has the value that it has in `x`. In a folded pair `rises` tells
    /// which branch.
    ///
    /// For each value there is just one such point in the pair. So a solution
    /// inside is the right one, whatever way led to it.
    fn land(&self, leaf: u32, x: [f64; 4], rises: Option<bool>) -> Result<Spot, Fail> {
        let c = &self.leaves[leaf as usize];
        let axis = c.axis;
        let count = if matches!(self.b, Against::Smooth(_)) { 2 } else { 4 };
        // The room is for rounding error only. Beside the tip of a narrow tongue that
        // can move the point much farther than usual, and across the side of the pair.
        let inside = |x: &[f64; 4], room: &[f64; 4]| {
            (0..count).all(|k| x[k] >= c.part[k].0 - room[k] && x[k] <= c.part[k].1 + room[k])
                && rises.is_none_or(|r| self.rises(c, x) == r)
        };
        if let Some(s) = self.newton(leaf, x, axis, self.shift)
            && inside(&s.x, &[1e-9; 4])
        {
            return Ok(s);
        }
        // Search the whole patch side instead, which cannot miss the point.
        let k = axis % 2;
        let whole = [(0.0, 1.0); 3];
        let (shift, noise) = (self.shift, self.noise);
        let found = match (&self.b, axis) {
            (Against::Smooth(b), _) => {
                roots::on_smooth(&self.a.thread(c.a.patch, k, x[k]), b, shift, noise)
            }
            (Against::Patches(b), 0 | 1) => {
                let t = self.a.thread(c.a.patch, k, x[k]);
                roots::on_patch(&t, b, c.b.patch, shift, noise, whole)
            }
            (Against::Patches(b), _) => {
                let t = b.thread(c.b.patch, k, x[axis]);
                roots::on_patch(&t, &self.a, c.a.patch, -shift, noise, whole)
            }
        }?;
        let place = |r: &roots::Root| {
            let (mut y, mut room) = ([0.0; 4], [1e-9; 4]);
            let own = axis - k;
            (y[axis], y[own + 1 - k]) = (x[axis], r.t);
            (y[2 - own], y[3 - own]) = (r.x[0], r.x[1]);
            for (at, slack) in [(own + 1 - k, 0), (2 - own, 1), (3 - own, 2)] {
                room[at] += r.slack[slack];
            }
            (y, room)
        };
        let all = found.iter().filter(|r| !r.vague).map(place);
        let mut good = all.filter(|(y, room)| inside(y, room));
        let (Some((y, room)), None) = (good.next(), good.next()) else { return Err(Fail::Again) };
        let s = self.newton(leaf, y, axis, shift).ok_or(Fail::Again)?;
        if inside(&s.x, &room) { Ok(s) } else { Err(Fail::Again) }
    }

    /// The point of a branch on the unmoved surfaces that belongs to one on the
    /// moved ones.
    ///
    /// Taking the shift back moves the point along the curve of constant
    /// parameter, by about the shift over the sine of the angle at which that
    /// curve meets the other surface. A solution farther off belongs to another
    /// branch, and where the surfaces touch there may be none. The point on the
    /// moved surfaces is good as it is, because the shift is far below the
    /// tolerance.
    fn unmoved(&self, leaf: u32, s: Spot) -> Spot {
        let c = &self.leaves[leaf as usize];
        let sine = self.sine(leaf, &s.x, c.axis);
        let room = 4.5 * self.shift.norm() / sine + 64.0 * self.noise;
        match self.newton(leaf, s.x, c.axis, Vec3::ZERO) {
            Some(n) if n.p.dist(s.p) <= room => n,
            _ => self.spot(leaf, s.x),
        }
    }

    /// The sine of the angle between the curve along which parameter `axis` is
    /// constant and the other surface.
    fn sine(&self, leaf: u32, x: &[f64; 4], axis: usize) -> f64 {
        let c = &self.leaves[leaf as usize];
        let (p, au, av) = self.a.d1(c.a.patch, x[0], x[1]);
        let (d, n) = match &self.b {
            Against::Smooth(b) => ([av, au][axis], b.s.near(p).1),
            Against::Patches(b) => {
                let (_, bu, bv) = b.d1(c.b.patch, x[2], x[3]);
                match axis {
                    0 | 1 => ([av, au][axis], bu.cross(bv)),
                    _ => ([bv, bu][axis - 2], au.cross(av)),
                }
            }
        };
        (d.dot(n) / (d.norm() * n.norm()).max(1e-300)).abs().max(1e-300)
    }

    fn newton(&self, leaf: u32, mut x: [f64; 4], axis: usize, shift: Vec3) -> Option<Spot> {
        let c = &self.leaves[leaf as usize];
        let mut last = f64::INFINITY;
        for _ in 0..12 {
            let (p, au, av) = self.a.d1(c.a.patch, x[0], x[1]);
            let mut size = 0.0f64;
            let (gap, q, nb);
            match &self.b {
                Against::Smooth(b) => {
                    let (f, n) = b.s.near(p + shift);
                    let o = 1 - axis;
                    let step = -f / n.dot(if o == 0 { au } else { av });
                    size = step.abs();
                    (gap, q, nb) = (f.abs(), p, n);
                    x[o] += step;
                }
                Against::Patches(b) => {
                    let (r, bu, bv) = b.d1(c.b.patch, x[2], x[3]);
                    let g = p - r + shift;
                    let cols = [au, av, -bu, -bv];
                    let mut free = [0; 3];
                    let mut n = 0;
                    for k in 0..4 {
                        if k != axis {
                            free[n] = k;
                            n += 1;
                        }
                    }
                    let [i, j, k] = free;
                    let rows =
                        [cols[j].cross(cols[k]), cols[k].cross(cols[i]), cols[i].cross(cols[j])];
                    let inv = 1.0 / cols[i].dot(rows[0]);
                    for (row, at) in rows.iter().zip(free) {
                        let step = -g.dot(*row) * inv;
                        size = size.max(step.abs());
                        x[at] += step;
                    }
                    (gap, q, nb) = (g.norm(), r, bu.cross(bv));
                }
            }
            if !(size < 0.5) {
                return None;
            }
            if size <= 1e-15 || (size >= 0.25 * last && (size <= 1e-10 || gap <= self.noise)) {
                let na = self.normal(&self.a, &c.a, &x[..2], au.cross(av));
                let nb = match &self.b {
                    Against::Smooth(_) => nb,
                    Against::Patches(b) => self.normal(b, &c.b, &x[2..], nb),
                };
                return Some(Spot::new(x, p.lerp(q, 0.5), na, nb, gap));
            }
            last = size;
        }
        None
    }

    /// The exact point near a spot, on the unmoved surfaces and inside both
    /// domains, with its parameters.
    fn finish(&self, leaf: u32, s: Spot) -> Result<Dot, Fail> {
        let c = &self.leaves[leaf as usize];
        let range = |k: usize| match (&self.b, k) {
            (Against::Patches(b), 2 | 3) => {
                (b.patches[c.b.patch as usize].range[k - 2], b.domain(k - 2), b.closed[k - 2])
            }
            _ => (
                self.a.patches[c.a.patch as usize].range[k % 2],
                self.a.domain(k % 2),
                self.a.closed[k % 2],
            ),
        };
        let count = if matches!(self.b, Against::Smooth(_)) { 2 } else { 4 };
        let mut s = s;
        for k in 0..count {
            let ((a, b), (lo, hi), closed) = range(k);
            let t = a + (b - a) * s.x[k];
            if closed || (t >= lo && t <= hi) {
                continue;
            }
            let edge = (t.clamp(lo, hi) - a) / (b - a);
            let mut x = s.x;
            x[k] = edge;
            // Along the border itself there is no better point than this one.
            s = match self.newton(leaf, x, k, Vec3::ZERO) {
                Some(n) if (0..4).all(|i| (n.x[i] - x[i]).abs() < 1e-6) => n,
                _ => self.spot(leaf, x),
            };
        }
        if s.gap > 1e-3 * self.tol + 64.0 * (self.shift.norm() + self.noise) {
            return Err(Fail::Again);
        }
        let mut uv = [0.0; 4];
        for k in 0..count {
            let ((a, b), (lo, hi), _) = range(k);
            // Exactly the knot at the end of a patch.
            let t = if s.x[k] == 1.0 { b } else { a + (b - a) * s.x[k] };
            uv[k] = t.clamp(lo, hi);
        }
        Ok((s.p + self.a.origin(), uv))
    }

    /// Hands out the points of a smooth curve.
    fn place_points(
        &self,
        steps: &[Step],
        closed: bool,
        stops: [Option<usize>; 2],
        tiny: f64,
        out: &mut Vec<FreeLine>,
    ) -> Result<(), Fail> {
        let n = steps.len();
        let length: f64 = steps.iter().map(Step::length).sum();
        if length <= self.tol {
            return Ok(());
        }
        // How sharply the curve bends at the joints between steps, spread so
        // that the spacing grows slowly on both sides of a bend.
        let mut sharp = vec![0.0f64; n + 1];
        let len: Vec<f64> = steps.iter().map(Step::length).collect();
        for (i, s) in steps.iter().enumerate() {
            if len[i] > tiny {
                let k = s.turn() / len[i];
                sharp[i] = sharp[i].max(k);
                sharp[i + 1] = sharp[i + 1].max(k);
            }
        }
        if closed {
            sharp[0] = sharp[0].max(sharp[n]);
        }
        let spread = |k: f64, l: f64| k / (1.0 + GROW * k * l);
        for _ in 0..if closed { 2 } else { 1 } {
            for i in 0..n {
                sharp[i + 1] = sharp[i + 1].max(spread(sharp[i], len[i]));
            }
            for i in (0..n).rev() {
                sharp[i] = sharp[i].max(spread(sharp[i + 1], len[i]));
            }
            if closed {
                let m = sharp[0].max(sharp[n]);
                (sharp[0], sharp[n]) = (m, m);
            }
        }
        let crowds: Vec<Crowd> = (0..n)
            .map(|i| match len[i] > tiny {
                true => Crowd::new([sharp[i], sharp[i + 1]], len[i], steps[i].turn()),
                false => Crowd::default(),
            })
            .collect();
        let share: Vec<f64> = crowds.iter().map(|c| c.all() / TURN).collect();
        // Poles stay points of the curve, and so do the places where it passes
        // from one patch to the next, where the surface is less smooth, and the
        // ends of a way through a place of contact.
        let is_link = |i: usize| steps[i].link && len[i] > tiny;
        let mut marks: Vec<(usize, Option<Dot>)> = vec![(0, None)];
        for i in 0..=n {
            let pole = self.pole(steps, i, 64.0 * (self.shift.norm() + self.noise));
            let mut dot = pole.or_else(|| self.passage(steps, i, closed, tiny));
            if dot.is_none() && (i < n && is_link(i) || i > 0 && is_link(i - 1)) {
                dot = Some(self.at_joint(steps, i)?);
            }
            let Some(dot) = dot else {
                continue;
            };
            match marks.last_mut() {
                Some(m) if len[m.0..i].iter().sum::<f64>() <= tiny => m.1 = m.1.or(Some(dot)),
                _ => marks.push((i, Some(dot))),
            }
        }
        match marks.last_mut() {
            Some(m) if m.0 > 0 && len[m.0..].iter().sum::<f64>() <= tiny => m.0 = n,
            _ => marks.push((n, None)),
        }
        let mut ends: Vec<Dot> = Vec::with_capacity(marks.len());
        for (m, &(i, dot)) in marks.iter().enumerate() {
            ends.push(match dot {
                _ if closed && m > 0 && m + 1 == marks.len() => ends[0],
                Some(d) => d,
                None => self.at_joint(steps, i)?,
            });
        }
        let mut dots: Vec<Mark> = Vec::with_capacity(32);
        for (m, w) in marks.windows(2).enumerate() {
            let (from, to) = (w[0].0, w[1].0);
            if (from..to).any(is_link) {
                // Everything else between these marks is far too short to matter.
                join(&mut dots, &self.way(ends[m], ends[m + 1], false)?);
                continue;
            }
            let total: f64 = share[from..to].iter().sum();
            let least = if closed { (8 / (marks.len() - 1)).max(1) } else { 1 };
            let count = (total.ceil() as usize).max(least);
            // A straight closed part does not exist, but steps without any turn
            // still need places to put the least number of points.
            let even = total < 1e-9;
            let mut sums = vec![0.0];
            for i in from..to {
                sums.push(sums[i - from] + if even { len[i] } else { share[i] });
            }
            let total = sums[to - from];
            let at = |want: f64| {
                let i = sums[1..to - from].partition_point(|&x| x < want);
                let f = ((want - sums[i]) / (sums[i + 1] - sums[i]).max(1e-300)).clamp(0.0, 1.0);
                let f = if even { f } else { crowds[from + i].at(f) };
                let s = self.between(&steps[from + i], f, false)?;
                self.finish(steps[from + i].leaf[0], s)
            };
            let mut line = vec![(0.0, ends[m])];
            for k in 1..count {
                let want = total * k as f64 / count as f64;
                line.push((want, at(want)?));
            }
            line.push((total, ends[m + 1]));
            // The smallest angle between the surfaces on the way, by its sine.
            let least = |a: f64, b: f64| {
                let first = sums[1..to - from].partition_point(|&x| x <= a);
                let ends = (first..to - from).take_while(|&i| i == first || sums[i] < b);
                ends.fold(1.0, |s: f64, i| {
                    steps[from + i].ends.iter().fold(s, |s, e| s.min(e.sine))
                })
            };
            // Where the cubic over two ways is good, those over one are better. It
            // is off by about sixteen times as much.
            let mut good = vec![false; count];
            for k in (1..count).step_by(2).chain((count > 1).then_some(count - 1)) {
                if !good[k - 1] || !good[k] {
                    let [a, m, b] = [k - 1, k, k + 1].map(|k| &line[k]);
                    let ok = self.leads(&a.1, &m.1, &b.1, least(a.0, b.0));
                    good[k - 1..=k].iter_mut().for_each(|g| *g |= ok);
                }
            }
            for (w, good) in line.windows(2).zip(good) {
                join(&mut dots, &[Mark::new(w[0].1)]);
                if !good {
                    self.fill((&at, &least), w[0], w[1], tiny, 12, &mut dots)?;
                }
            }
        }
        join(&mut dots, &[Mark::new(ends[marks.len() - 1])]);
        // Points that fell together say nothing.
        let end = dots.len() - 1;
        let mut i = 0;
        dots.dedup_by(|b, a| {
            i += 1;
            let same = i < end && a.dot.0.dist(b.dot.0) <= tiny;
            if same {
                (a.held, a.d) = (b.held, b.d);
            }
            same
        });
        if let Some(z) = stops[0] {
            let mut way = self.way(self.crossing(z), dots[0].dot, true)?;
            join(&mut way, &dots);
            dots = way;
        }
        if let Some(z) = stops[1] {
            let mut way = self.way(self.crossing(z), dots[dots.len() - 1].dot, true)?;
            // It has to run the other way round.
            way.reverse();
            let last = way.len() - 1;
            way.iter_mut().enumerate().for_each(|(i, m)| (m.held, m.d) = (i < last, -m.d));
            join(&mut dots, &way);
        }
        out.push(self.hand_out(dots, closed));
        Ok(())
    }

    /// Adds points between two until the cubic between neighbours leads to the
    /// right branch. `at` gives the point of the branch at a place between them,
    /// and `least` the smallest sine of the angle between the surfaces on a way.
    fn fill(
        &self,
        (at, least): (&impl Fn(f64) -> Result<Dot, Fail>, &impl Fn(f64, f64) -> f64),
        from: (f64, Dot),
        to: (f64, Dot),
        tiny: f64,
        depth: u32,
        out: &mut Vec<Mark>,
    ) -> Result<(), Fail> {
        if from.1.0.dist(to.1.0) <= tiny {
            return Ok(());
        }
        let want = 0.5 * (from.0 + to.0);
        let m = (want, at(want)?);
        if self.leads(&from.1, &m.1, &to.1, least(from.0, to.0)) {
            return Ok(());
        }
        if depth == 0 {
            return Err(Fail::Again);
        }
        self.fill((at, least), from, m, tiny, depth - 1, out)?;
        out.push(Mark::new(m.1));
        self.fill((at, least), m, to, tiny, depth - 1, out)
    }

    /// Whether the cubic between two points of a branch comes so close to the
    /// branch that Newton's method finds the branch from there, and no other
    /// one. `m` is the point of the branch about half way.
    ///
    /// The cubic has the right place and direction at both ends. What it is off by
    /// then follows from how far it is off in the middle, and in which direction it
    /// passes there. The second shows a cubic that is off to one side before the
    /// middle and to the other side after it.
    ///
    /// Across the branch the height of one surface over the other is a slope
    /// times the distance, plus what the slope changes on the way. Another
    /// branch can only be where the slope has changed by twice itself. So the
    /// method gets ten times closer with its first step when the slope has
    /// changed by a tenth from the branch to the cubic. The slope is the sine of
    /// the angle between the surfaces, and `least` is the smallest one on the way.
    /// It is known at the ends of all pairs, and those are small where another
    /// branch comes near.
    fn leads(&self, a: &Dot, m: &Dot, b: &Dot, least: f64) -> bool {
        let chord = b.0 - a.0;
        let len = chord.norm();
        let (Some(d), Some(e)) =
            (self.ahead(&self.towards(a, m), chord), self.ahead(&self.towards(b, m), chord))
        else {
            return true;
        };
        let (from, to) = (Node { t: 0.0, p: a.0, d }, Node { t: len, p: b.0, d: e });
        let (x, y) = (m.0.dist(a.0), m.0.dist(b.0));
        let mut t = len * x / (x + y);
        for _ in 0..2 {
            let (c, d, _) = cubic(&from, &to, t);
            t = (t + (m.0 - c).dot(d) / d.norm2()).clamp(0.0, len);
        }
        let (c, run, _) = cubic(&from, &to, t);
        let mut off = c - m.0;
        let Some(here) = self.across(m, Vec3::ZERO) else {
            return off.norm() <= 0.0025 * len;
        };
        if here.norm() > 1e-6 {
            // The smallest polynomial with no value and no slope at both ends that
            // has a slope in the middle rises to a seventh of slope times length.
            let d = here.unit();
            let aside = run.unit() - d * d.dot(run.unit());
            let s = aside * (len / 7.0);
            off += if s.dot(off) < 0.0 { -s } else { s };
        }
        if off.norm() <= 64.0 * self.noise {
            return true;
        }
        // The box around a piece of a curve allows for a little more than this.
        if off.norm() > 0.0025 * len {
            return false;
        }
        let Some(there) = self.across(m, off) else {
            return true;
        };
        (there - here).norm() <= 0.1 * here.norm().min(least)
    }

    /// The same point with parameters a very little on the way to another one.
    ///
    /// At a knot this picks the patch on that side, whose normal can be another
    /// one, and at a pole it picks the column. The direction changes by a millionth
    /// of the turn between the points.
    fn towards(&self, dot: &Dot, to: &Dot) -> Dot {
        let mut at: [f64; 4] = std::array::from_fn(|k| dot.1[k] + 1e-6 * (to.1[k] - dot.1[k]));
        let p = dot.0 - self.a.origin();
        let sides = [Some(&self.a), if let Against::Patches(b) = &self.b { Some(b) } else { None }];
        for (n, side) in sides.into_iter().enumerate() {
            if let Some(e) = side.and_then(|s| s.pole_at(p, self.tol)) {
                at[2 * n + e.axis] = to.1[2 * n + e.axis];
            }
        }
        (dot.0, at)
    }

    /// The direction at a point of a line that runs along `way`. The finished
    /// curve makes the same choice.
    fn ahead(&self, dot: &Dot, way: Vec3) -> Option<Vec3> {
        let x = self.across(dot, Vec3::ZERO)?;
        let d = if x.norm() > 1e-6 { x.unit() } else { way.unit() };
        Some(if d.dot(way) < 0.0 { -d } else { d })
    }

    /// The cross product of the unit normals of both surfaces, next to a point
    /// that is a little off from a known one. `None` where the parameters give
    /// no normal.
    fn across(&self, dot: &Dot, off: Vec3) -> Option<Vec3> {
        let x = dot.1;
        let na = self.normal_at(&self.a, [x[0], x[1]], off)?;
        let nb = match &self.b {
            Against::Smooth(b) => b.s.near(dot.0 + off - self.a.origin()).1,
            Against::Patches(b) => self.normal_at(b, [x[2], x[3]], off)?,
        };
        Some(na.cross(nb))
    }

    /// The unit normal of a surface at a little way `off` from known parameters.
    fn normal_at(&self, s: &Side, at: [f64; 2], off: Vec3) -> Option<Vec3> {
        let [u, v] = into(s, at);
        let (p, mut du, mut dv) = s.s.d1(u, v);
        if off != Vec3::ZERO {
            let (e, f, g) = (du.norm2(), du.dot(dv), dv.norm2());
            let (x, y, det) = (off.dot(du), off.dot(dv), e * g - f * f);
            let to = [u + (x * g - y * f) / det, v + (y * e - x * f) / det];
            if !to.iter().all(|x| x.is_finite()) {
                return None;
            }
            let to = s.s.confine(vec2(to[0], to[1]));
            (_, du, dv) = s.s.d1(to.x, to.y);
        }
        // At a pole one of the derivatives is nothing but rounding.
        let (n, least) = (du.cross(dv), 1e-13 * s.origin().dist(p).max(p.abs().max_elem()));
        let ((u0, u1), (v0, v1)) = s.s.domain();
        let short = (du.norm() * (u1 - u0)).min(dv.norm() * (v1 - v0));
        (short > least && n.norm() > 1e-9 * du.norm() * dv.norm()).then(|| n.unit())
    }

    fn crossing(&self, node: usize) -> Dot {
        let z = &self.nodes[node];
        (z.p + self.a.origin(), z.at)
    }

    /// The points of a way through a place where the surfaces are within
    /// tolerance, from `start` to `next`. They include the places where it passes
    /// from one patch to another, and enough others for the cubic between
    /// neighbours to stay within tolerance of both surfaces. `node` says that the
    /// way starts in the middle of the place and not at a point of a branch.
    fn way(&self, start: Dot, next: Dot, node: bool) -> Result<Vec<Mark>, Fail> {
        let mut at = start.1;
        let mut sides = vec![(&self.a, 0)];
        if let Against::Patches(b) = &self.b {
            sides.push((b, 2));
        }
        // Counted from the parameters at the crossing, without a jump at a seam.
        let mut to = next.1;
        let mut knots: Vec<(f64, usize, f64)> = Vec::new();
        for &(side, from) in &sides {
            if let Some(e) = side.pole_at(start.0 - self.a.origin(), self.tol) {
                // This parameter has no effect at the pole.
                at[from + e.axis] = to[from + e.axis];
            }
            for axis in 0..2 {
                let k = from + axis;
                let (lo, hi) = side.domain(axis);
                let round = if side.closed[axis] { hi - lo } else { 0.0 };
                if round > 0.0 {
                    to[k] = crate::math::unwrap_near(to[k], at[k], round);
                }
                let breaks = if axis == 0 { side.s.breaks().0 } else { side.s.breaks().1 };
                for &b in breaks {
                    for b in [b - round, b, b + round] {
                        let f = (b - at[k]) / (to[k] - at[k]);
                        if f > 0.0 && f < 1.0 && knots.iter().all(|o| (o.1, o.2) != (k, b)) {
                            knots.push((f, k, b));
                        }
                    }
                }
            }
        }
        knots.sort_by(|a, b| a.0.total_cmp(&b.0));
        let first = (start.0, at);
        let chord = next.0 - start.0;
        let len = chord.norm();
        let end = self.ahead(&next, chord).unwrap_or(chord.unit());
        let begin = match node {
            true => mirror(chord, end),
            false => self.ahead(&start, chord).unwrap_or(chord.unit()),
        };
        let (from, to_node) =
            (Node { t: 0.0, p: start.0, d: begin }, Node { t: len, p: next.0, d: end });
        let mut marks = vec![Mark { dot: first, held: true, d: self.level(&first, begin) }];
        for (f, k, b) in knots {
            let mut x = std::array::from_fn(|i| at[i] * (1.0 - f) + to[i] * f);
            x[k] = b;
            let (near, d, _) = cubic(&from, &to_node, f * len);
            // Surfaces that only nearly touch have branches that pass by the
            // middle of the crossing. Then the way there leaves them, within
            // tolerance.
            let good = |d: &Dot| d.0.dist(near) <= 0.1 * len;
            let dot = self.at_knot(x, k).filter(good).or_else(|| self.nearly_at(x, k));
            if let Some(dot) = dot
                && [marks[marks.len() - 1].dot, next].iter().all(|o| o.0.dist(dot.0) > self.tol)
            {
                marks.push(Mark { dot, held: true, d: self.level(&dot, d) });
            }
        }
        marks.push(Mark { dot: next, held: false, d: end });
        let mut out = Vec::with_capacity(marks.len());
        for w in marks.windows(2) {
            self.hold(w[0], w[1], 12, &mut out)?;
        }
        out.push(marks[marks.len() - 1]);
        Ok(out)
    }

    /// Adds the first of two points of a way, and points between them until the
    /// cubic between neighbours is within tolerance of both surfaces.
    fn hold(&self, x: Mark, y: Mark, depth: u32, out: &mut Vec<Mark>) -> Result<(), Fail> {
        let o = self.a.origin();
        let len = x.dot.0.dist(y.dot.0);
        let (a, b) = (Node { t: 0.0, p: x.dot.0, d: x.d }, Node { t: len, p: y.dot.0, d: y.d });
        let close = |f: f64| {
            let p = cubic(&a, &b, f * len).0;
            let near = |s: &Side| {
                let at = s.s.project(p, None);
                s.s.eval(at.x, at.y).dist(p) <= self.tol
            };
            near(&self.a)
                && match &self.b {
                    Against::Patches(b) => near(b),
                    Against::Smooth(b) => b.s.dist(p - o).abs() <= self.tol,
                }
        };
        if len <= self.tol || [0.25, 0.5, 0.75].into_iter().all(close) {
            out.push(x);
            return Ok(());
        }
        let (c, d, _) = cubic(&a, &b, 0.5 * len);
        let middle = self.touches_at(c - o).filter(|_| depth > 0).ok_or(Fail::Again)?;
        let dot = (middle.p + o, middle.at);
        let m = Mark { dot, held: true, d: self.level(&dot, d) };
        self.hold(x, m, depth - 1, out)?;
        self.hold(m, y, depth - 1, out)
    }

    /// The part of a direction in the tangent plane, as a unit vector.
    fn level(&self, dot: &Dot, d: Vec3) -> Vec3 {
        match self.normal_at(&self.a, [dot.1[0], dot.1[1]], Vec3::ZERO) {
            Some(n) => d.reject(n).try_unit().unwrap_or(d),
            None => d.unit(),
        }
    }

    /// The middle between the surfaces at the parameters that `x` has on the
    /// surface to which `axis` belongs, if they are within tolerance there.
    fn nearly_at(&self, mut x: [f64; 4], axis: usize) -> Option<Dot> {
        let [u, v] = into(&self.a, [x[0], x[1]]);
        let b = match &self.b {
            Against::Patches(b) => b,
            Against::Smooth(b) => {
                let p = self.a.s.eval(u, v);
                let (gap, _) = b.s.near(p - self.a.origin());
                return (gap.abs() <= self.tol).then_some((p, x));
            }
        };
        let [s, t] = into(b, [x[2], x[3]]);
        let (from, to) = (2 * (axis / 2), 2 - 2 * (axis / 2));
        let (p, on, hint) = if from == 0 {
            (self.a.s.eval(u, v), b, [s, t])
        } else {
            (b.s.eval(s, t), &self.a, [u, v])
        };
        let foot = on.s.project(p, Some(vec2(hint[0], hint[1])));
        let q = on.s.eval(foot.x, foot.y);
        x[to] += foot.x - hint[0];
        x[to + 1] += foot.y - hint[1];
        (p.dist(q) <= self.tol).then_some((p.lerp(q, 0.5), x))
    }

    /// The common point near the parameters `x` at which parameter `axis` has
    /// just the value it has there.
    fn at_knot(&self, mut x: [f64; 4], axis: usize) -> Option<Dot> {
        for _ in 0..12 {
            let [u, v] = into(&self.a, [x[0], x[1]]);
            let (p, au, av) = self.a.s.d1(u, v);
            let mut size = 0.0f64;
            let gap;
            match &self.b {
                Against::Smooth(b) => {
                    let (f, n) = b.s.near(p - self.a.origin());
                    let own = if axis == 0 { av } else { au };
                    let step = -f / n.dot(own);
                    x[1 - axis] += step;
                    gap = f.abs();
                    size = size.max((own * step).norm());
                }
                Against::Patches(b) => {
                    let [s, t] = into(b, [x[2], x[3]]);
                    let (q, bu, bv) = b.s.d1(s, t);
                    let cols = [au, av, -bu, -bv];
                    let g = p - q;
                    let free: [usize; 3] =
                        std::array::from_fn(|i| if i < axis { i } else { i + 1 });
                    let [i, j, k] = free.map(|k| cols[k]);
                    let inv = 1.0 / i.dot(j.cross(k));
                    for (at, row) in free.into_iter().zip([j.cross(k), k.cross(i), i.cross(j)]) {
                        let step = -g.dot(row) * inv;
                        x[at] += step;
                        size = size.max((cols[at] * step).norm());
                    }
                    gap = g.norm();
                }
            }
            if !size.is_finite() {
                return None;
            }
            if size <= 1e-3 * self.tol && gap <= 1e-3 * self.tol + self.noise {
                return Some((p, x));
            }
        }
        None
    }

    /// The exact point at the joint before step `i`.
    fn at_joint(&self, steps: &[Step], i: usize) -> Result<Dot, Fail> {
        let (leaf, s) = joint(steps, i);
        self.finish(leaf, self.unmoved(leaf, *s))
    }

    /// The exact point at the joint before step `i` when the curve passes from
    /// one patch to the next there, on either surface.
    fn passage(&self, steps: &[Step], i: usize, closed: bool, tiny: f64) -> Option<Dot> {
        let n = steps.len();
        let before = match i {
            0 if closed => n - 1,
            0 => return None,
            _ if i == n => return None,
            _ => i - 1,
        };
        let (from, to) = (&steps[before], &steps[i]);
        let (x, y) = (&self.leaves[from.leaf[1] as usize], &self.leaves[to.leaf[0] as usize]);
        let s = &to.ends[0];
        let new = [x.a.patch != y.a.patch, x.b.patch != y.b.patch];
        let axis = (0..4).find(|&k| new[k / 2] && (s.x[k] == 0.0 || s.x[k] == 1.0))?;
        // Where the curve runs along the line between the patches, there is no
        // one place at which it passes.
        let dot = self.newton(to.leaf[0], s.x, axis, Vec3::ZERO)?;
        let room = tiny.max(0.1 * from.length().min(to.length()));
        if dot.p.dist(s.p) > room {
            return None;
        }
        self.finish(to.leaf[0], dot).ok()
    }

    /// The pole that the curve goes through at the joint before step `i`.
    fn pole(&self, steps: &[Step], i: usize, r: f64) -> Option<Dot> {
        let (leaf, s) = joint(steps, i);
        let c = &self.leaves[leaf as usize];
        let mut dot = None;
        let mut found = [false; 2];
        let mut uv = [0.0; 4];
        let mut look = |side: &Side, patch: u32, k: usize| {
            let own = &side.patches[patch as usize];
            for a in 0..2 {
                let (r0, r1) = own.range[a];
                let (lo, hi) = side.domain(a);
                uv[k + a] = (r0 + (r1 - r0) * s.x[k + a]).clamp(lo, hi);
            }
            if let Some((p, axis, far)) = side.pole_near(patch, s.p, r) {
                let (lo, hi) = own.range[axis];
                uv[k + axis] = if far { hi } else { lo };
                (dot, found[k / 2]) = (Some(p), true);
            }
        };
        look(&self.a, c.a.patch, 0);
        if let Against::Patches(b) = &self.b {
            look(b, c.b.patch, 2);
        }
        let p = dot? + self.a.origin();
        // The other surface passes close by, so look for its closest point.
        if let Against::Patches(b) = &self.b {
            for (k, side) in [(0, &self.a), (2, b)] {
                if !found[k / 2] {
                    let foot = side.s.project(p, Some(vec2(uv[k], uv[k + 1])));
                    (uv[k], uv[k + 1]) = (foot.x, foot.y);
                }
            }
        }
        Some((p, uv))
    }

    fn hand_out(&self, marks: Vec<Mark>, closed: bool) -> FreeLine {
        let held: Vec<u32> =
            (0..marks.len() as u32 - 1).filter(|&i| marks[i as usize].held).collect();
        let toward = if held.is_empty() { vec![] } else { marks.iter().map(|m| m.d).collect() };
        let dots: Vec<Dot> = marks.into_iter().map(|m| m.dot).collect();
        let points = dots.iter().map(|d| d.0).collect();
        let track = |k: usize, periods: [f64; 2]| {
            let mut out: Vec<Vec2> = Vec::with_capacity(dots.len());
            for d in &dots {
                let mut q = [d.1[k], d.1[k + 1]];
                if let Some(last) = out.last() {
                    // In a closed direction go on past the seam.
                    for (q, (l, p)) in q.iter_mut().zip([last.x, last.y].into_iter().zip(periods)) {
                        if p > 0.0 {
                            *q = crate::math::unwrap_near(*q, l, p);
                        }
                    }
                }
                out.push(vec2(q[0], q[1]));
            }
            out
        };
        let periods = |s: &Side| {
            [0, 1].map(|k: usize| {
                let (a, b) = s.domain(k);
                if s.closed[k] { b - a } else { 0.0 }
            })
        };
        let uv = [
            track(0, periods(&self.a)),
            match &self.b {
                Against::Patches(b) => track(2, periods(b)),
                Against::Smooth(_) => Vec::new(),
            },
        ];
        FreeLine { points, uv, closed, held, toward }
    }
}

/// Parameters inside the domain of a surface that is closed.
fn into(side: &Side, x: [f64; 2]) -> [f64; 2] {
    std::array::from_fn(|k| {
        let ((lo, hi), t) = (side.domain(k), x[k]);
        if !side.closed[k] || (lo..=hi).contains(&t) {
            t
        } else {
            t - ((t - lo) / (hi - lo)).floor() * (hi - lo)
        }
    })
}
