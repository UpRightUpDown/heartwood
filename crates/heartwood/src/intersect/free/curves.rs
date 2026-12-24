//! Turns arcs between knots into curves with evenly spaced points.
//!
//! A first pass walks along the arcs and adds points until the curve turns
//! little from one to the next. That tells how sharply it bends everywhere. A
//! second pass then places the points that are handed out: closer together
//! where the curve bends, with spacing that changes slowly, and all solved for
//! afresh on the surfaces themselves.

use super::cells::{Fail, Tracer, ZONE};
use super::other::Against;
use super::roots;
use super::side::{Cell, Side};
use super::{FreeCrossing, FreeLine, FreeTrace};
use crate::math::vec::vec2;
use crate::math::{Point, Vec2, Vec3};

/// The turn from one point to the next, in radian.
const TURN: f64 = 0.2;
/// The largest angle between the curve and a chord in the first pass.
const CHORD: f64 = 0.12;
/// A turn above this at one point is a kink. The curve is cut there.
const KINK: f64 = 0.1;

/// A point on both surfaces.
#[derive(Clone, Copy)]
struct Spot {
    /// Positions on both patches of a pair.
    x: [f64; 4],
    p: Point,
    /// The direction in which the curve runs, a unit vector.
    d: Vec3,
    /// Distance between the two surfaces.
    gap: f64,
}

/// A nearly straight stretch of a curve inside one pair.
#[derive(Clone, Copy)]
struct Step {
    leaf: u32,
    ends: [Spot; 2],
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

/// A finished point with its parameters on both surfaces.
type Dot = (Point, [f64; 4]);

impl Tracer<'_> {
    pub fn curves(&self, tiny: f64) -> Result<FreeTrace, Fail> {
        let mut out = FreeTrace::default();
        for z in &self.zones {
            if z.crossing && self.region.grow(self.tol).contains(z.p) {
                let uv = [vec2(z.at[0], z.at[1]), vec2(z.at[2], z.at[3])];
                out.crossings.push(FreeCrossing { p: z.p + self.a.origin(), uv });
            }
        }
        let mut done = vec![false; self.arcs.len()];
        // Curves with ends first, and then what is left: closed ones.
        for pass in 0..2 {
            for i in 0..self.arcs.len() {
                if done[i] {
                    continue;
                }
                let start = if pass == 0 {
                    let free = |e: usize| {
                        let k = self.arcs[i].ends[e].knot;
                        k & ZONE != 0 || self.knots[k as usize].arcs.len() == 1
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
                let before = out.lines.len();
                self.draw(&arcs, closed, tiny, &mut out.lines)?;
                // Between places of contact, lines can be left that shrink to a
                // point on the unmoved surfaces.
                let long = |l: &FreeLine| l.points.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>();
                if !closed
                    && self.fades(&arcs)
                    && out.lines[before..].iter().map(long).sum::<f64>() <= 10.0 * self.tol
                {
                    out.lines.truncate(before);
                }
            }
        }
        Ok(out)
    }

    /// Whether both ends of a chain of arcs are at places of contact.
    fn fades(&self, arcs: &[(usize, usize)]) -> bool {
        let at = |i: usize, e: usize| {
            let knot = self.arcs[i].ends[e].knot;
            knot & ZONE == 0 && !self.knots[knot as usize].border
        };
        let (Some(&(i, e)), Some(&(j, f))) = (arcs.first(), arcs.last()) else { return false };
        !self.grazing.is_empty() && at(i, e) && at(j, 1 - f)
    }

    /// Follows arcs from end `from` of arc `i`. Each comes with the end at
    /// which it is entered.
    fn walk(&self, i: usize, from: usize, done: &mut [bool]) -> (Vec<(usize, usize)>, bool) {
        let mut out = Vec::new();
        let (mut arc, mut e) = (i, from);
        loop {
            done[arc] = true;
            out.push((arc, e));
            let knot = self.arcs[arc].ends[1 - e].knot;
            if knot & ZONE != 0 {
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
            if arc.leaf & ZONE != 0 {
                stops[usize::from(n > 0)] = Some((arc.leaf & !ZONE) as usize);
                continue;
            }
            let ends = [self.spot(arc.leaf, arc.ends[e].x), self.spot(arc.leaf, arc.ends[1 - e].x)];
            self.refine(Step { leaf: arc.leaf, ends }, 0, &mut steps)?;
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
            steps.iter_mut().for_each(|s| s.ends.reverse());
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
    fn spot(&self, leaf: u32, x: [f64; 4]) -> Spot {
        let c = &self.leaves[leaf as usize];
        let (p, au, av) = self.a.d1(c.a.patch, x[0], x[1]);
        let na = self.normal(&self.a, &c.a, &x[..2], au.cross(av));
        match &self.b {
            Against::Smooth(b) => {
                let (f, nb) = b.s.near(p + self.shift);
                Spot { x, p, d: na.cross(nb).unit(), gap: f.abs() }
            }
            Against::Patches(b) => {
                let (q, bu, bv) = b.d1(c.b.patch, x[2], x[3]);
                let nb = self.normal(b, &c.b, &x[2..], bu.cross(bv));
                Spot { x, p: p.lerp(q, 0.5), d: na.cross(nb).unit(), gap: p.dist(q) }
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
        let sure = self.leaves[s.leaf as usize].turn < 0.5 || depth > 0;
        let flat = |d: Vec3| d.cross(e).norm() <= CHORD * d.dot(e).abs();
        if depth > 14
            || len <= 1e-12 * self.region.diagonal()
            || (sure && s.ends.iter().all(|x| flat(x.d)) && s.ends[0].d.dot(s.ends[1].d) > 0.9)
        {
            out.push(s);
            return Ok(());
        }
        let m = self.between(&s, 0.5, self.shift)?;
        self.refine(Step { ends: [s.ends[0], m], ..s }, depth + 1, out)?;
        self.refine(Step { ends: [m, s.ends[1]], ..s }, depth + 1, out)
    }

    /// The point of a branch at a fraction of the way through a step, measured
    /// by the parameter over which the branch is a graph.
    fn between(&self, s: &Step, f: f64, shift: Vec3) -> Result<Spot, Fail> {
        let axis = self.leaves[s.leaf as usize].axis.unwrap_or(0) as usize;
        let (a, b) = (&s.ends[0].x, &s.ends[1].x);
        let guess = std::array::from_fn(|k| a[k] * (1.0 - f) + b[k] * f);
        self.land(s.leaf, guess, axis, shift)
    }

    /// Solves for the point of a branch where the position `axis` has the value
    /// it has in `x`.
    fn land(&self, leaf: u32, x: [f64; 4], axis: usize, shift: Vec3) -> Result<Spot, Fail> {
        let c = &self.leaves[leaf as usize];
        if let Some(s) = self.newton(leaf, x, axis, shift) {
            let slack = |lo: f64, hi: f64, x: f64| {
                let e = 0.05 * (hi - lo) + 1e-6;
                x >= lo - e && x <= hi + e
            };
            let ok = |k: usize| match k {
                0 | 1 => slack(c.a.lo(k), c.a.hi(k), s.x[k]),
                _ => {
                    matches!(self.b, Against::Smooth(_))
                        || slack(c.b.lo(k - 2), c.b.hi(k - 2), s.x[k])
                }
            };
            if (0..4).all(ok) {
                return Ok(s);
            }
        }
        // Search the whole patch side instead, which cannot miss the point.
        let k = axis % 2;
        let found = match (&self.b, axis) {
            (Against::Smooth(b), _) => {
                roots::on_smooth(&self.a.thread(c.a.patch, k, x[k]), b, shift, self.noise)
            }
            (Against::Patches(b), 0 | 1) => {
                let t = self.a.thread(c.a.patch, k, x[k]);
                roots::on_patch(&t, b, c.b.patch, shift, self.noise, [(0.0, 1.0); 3])
            }
            (Against::Patches(b), _) => {
                let t = b.thread(c.b.patch, k, x[axis]);
                roots::on_patch(&t, &self.a, c.a.patch, -shift, self.noise, [(0.0, 1.0); 3])
            }
        }?;
        let mut best: Option<(f64, [f64; 4])> = None;
        for r in found.into_iter().filter(|r| !r.vague) {
            let mut y = [0.0; 4];
            let own = axis - k;
            y[axis] = x[axis];
            y[own + 1 - k] = r.t;
            y[2 - own] = r.x[0];
            y[3 - own] = r.x[1];
            let far = (0..4).map(|i| (y[i] - x[i]).abs()).fold(0.0, f64::max);
            let out = (0..2)
                .map(|i| (c.a.lo(i) - y[i]).max(y[i] - c.a.hi(i)).max(0.0))
                .chain((0..2).map(|i| match self.b {
                    Against::Smooth(_) => 0.0,
                    _ => (c.b.lo(i) - y[i + 2]).max(y[i + 2] - c.b.hi(i)).max(0.0),
                }))
                .fold(0.0, f64::max);
            let score = far + 1e6 * if out > 1e-9 { out } else { 0.0 };
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, y));
            }
        }
        let (_, y) = best.ok_or(Fail::Again)?;
        self.newton(leaf, y, axis, shift).ok_or(Fail::Again)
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
                return Some(Spot { x, p: p.lerp(q, 0.5), d: na.cross(nb).unit(), gap });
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
        const GROW: f64 = 0.4 / TURN;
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
        let share: Vec<f64> =
            (0..n)
                .map(|i| {
                    if len[i] > tiny {
                        0.5 * (sharp[i] + sharp[i + 1]) * len[i] / TURN
                    } else {
                        0.0
                    }
                })
                .collect();
        // Poles stay points of the curve, and so do the places where it passes
        // from one patch to the next. The surface is less smooth there.
        let mut marks: Vec<(usize, Option<Dot>)> = vec![(0, None)];
        for i in 0..=n {
            let pole = self.pole(steps, i, 64.0 * (self.shift.norm() + self.noise));
            let Some(dot) = pole.or_else(|| self.passage(steps, i, closed, tiny)) else {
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
        let mut dots: Vec<Dot> = Vec::with_capacity(32);
        for (m, w) in marks.windows(2).enumerate() {
            let ((from, dot), to) = (w[0], w[1].0);
            let total: f64 = share[from..to].iter().sum();
            let least = if closed { (8 / (marks.len() - 1)).max(1) } else { 1 };
            let count = (total.ceil() as usize).max(least);
            // A straight closed part does not exist, but steps without any turn
            // still need places to put the least number of points.
            let even = total < 1e-9;
            let part = |i: usize| if even { len[i] } else { share[i] };
            let total = if even { len[from..to].iter().sum() } else { total };
            match dot {
                Some(d) => dots.push(d),
                None if m == 0 => dots.push(self.at_joint(steps, 0)?),
                None => dots.push(self.at_joint(steps, from)?),
            }
            let (mut i, mut before) = (from, 0.0);
            for k in 1..count {
                let want = total * k as f64 / count as f64;
                while i + 1 < to && before + part(i) < want {
                    before += part(i);
                    i += 1;
                }
                let f = ((want - before) / part(i).max(1e-300)).clamp(0.0, 1.0);
                let s = self.between(&steps[i], f, Vec3::ZERO)?;
                dots.push(self.finish(steps[i].leaf, s)?);
            }
        }
        if closed {
            dots.push(dots[0]);
        } else {
            let (_, dot) = marks[marks.len() - 1];
            dots.push(match dot {
                Some(d) => d,
                None => self.at_joint(steps, n)?,
            });
        }
        // Points that fell together say nothing.
        let end = dots.len() - 1;
        let mut i = 0;
        dots.dedup_by(|b, a| {
            i += 1;
            i < end && a.0.dist(b.0) <= tiny
        });
        if let Some(z) = stops[0] {
            let way = self.leave_crossing(z, dots[0]);
            dots.splice(0..0, way);
        }
        if let Some(z) = stops[1] {
            let way = self.leave_crossing(z, dots[dots.len() - 1]);
            dots.extend(way.into_iter().rev());
        }
        out.push(self.hand_out(dots, closed));
        Ok(())
    }

    /// The middle of a crossing and the places where the branch from there to
    /// the point `next` passes from one patch to another.
    fn leave_crossing(&self, zone: usize, next: Dot) -> Vec<Dot> {
        let z = &self.zones[zone];
        let mut at = z.at;
        let mut sides = vec![(&self.a, 0)];
        if let Against::Patches(b) = &self.b {
            sides.push((b, 2));
        }
        // Counted from the parameters at the crossing, without a jump at a seam.
        let mut to = next.1;
        let mut knots: Vec<(f64, usize, f64)> = Vec::new();
        for &(side, from) in &sides {
            if let Some(e) = side.pole_at(z.p, self.tol) {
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
        let first = (z.p + self.a.origin(), at);
        let mut out = vec![first];
        for (f, k, b) in knots {
            let mut x = std::array::from_fn(|i| at[i] * (1.0 - f) + to[i] * f);
            x[k] = b;
            let near = first.0.lerp(next.0, f);
            // Surfaces that only nearly touch have branches that pass by the
            // middle of the crossing. Then the way there leaves them, within
            // tolerance.
            let good = |d: &Dot| d.0.dist(near) <= 0.05 * first.0.dist(next.0);
            let dot = self.at_knot(x, k).filter(good).or_else(|| self.nearly_at(x, k));
            if let Some(dot) = dot
                && [out[out.len() - 1], next].iter().all(|o| o.0.dist(dot.0) > self.tol)
            {
                out.push(dot);
            }
        }
        out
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
        let (step, s) = if i < steps.len() {
            (&steps[i], steps[i].ends[0])
        } else {
            (&steps[i - 1], steps[i - 1].ends[1])
        };
        let axis = self.leaves[step.leaf as usize].axis.unwrap_or(0) as usize;
        // Points on the side of a cell stay on that side when they can.
        let s = self.land(step.leaf, s.x, axis, Vec3::ZERO)?;
        self.finish(step.leaf, s)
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
        let (x, y) = (&self.leaves[from.leaf as usize], &self.leaves[to.leaf as usize]);
        let s = &to.ends[0];
        let new = [x.a.patch != y.a.patch, x.b.patch != y.b.patch];
        let axis = (0..4).find(|&k| new[k / 2] && (s.x[k] == 0.0 || s.x[k] == 1.0))?;
        // Where the curve runs along the line between the patches, there is no
        // one place at which it passes.
        let dot = self.newton(to.leaf, s.x, axis, Vec3::ZERO)?;
        let room = tiny.max(0.1 * from.length().min(to.length()));
        if dot.p.dist(s.p) > room {
            return None;
        }
        self.finish(to.leaf, dot).ok()
    }

    /// The pole that the curve goes through at the joint before step `i`.
    fn pole(&self, steps: &[Step], i: usize, r: f64) -> Option<Dot> {
        let (step, s) = if i < steps.len() {
            (&steps[i], &steps[i].ends[0])
        } else {
            (&steps[i - 1], &steps[i - 1].ends[1])
        };
        let c = &self.leaves[step.leaf as usize];
        let mut dot = None;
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
                dot = Some(p);
            }
        };
        look(&self.a, c.a.patch, 0);
        if let Against::Patches(b) = &self.b {
            look(b, c.b.patch, 2);
        }
        dot.map(|p| (p + self.a.origin(), uv))
    }

    fn hand_out(&self, dots: Vec<Dot>, closed: bool) -> FreeLine {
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
        FreeLine { points, uv, closed }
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
