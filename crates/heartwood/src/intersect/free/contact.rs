//! Places where the surfaces touch.
//!
//! Where the normals of both surfaces are parallel, no pair of cells can be
//! settled. The search stops at pairs that are within tolerance there. Those
//! that hang together make up one place, and the branches that run into it are
//! its arms.
//!
//! Two surfaces that are given to within a tolerance meet for certain only
//! where one gets to both sides of the other by more than that. So a place
//! without arms counts as a meeting only when it borders on both sides. Then
//! there has to be a branch in it, and a closer look has to find one. On one
//! side the surfaces merely touch, in a point, along a curve or over an area,
//! and nothing is reported but a point of it.
//!
//! A place with arms is replaced by something simple when the surfaces are
//! within tolerance all the way: two arms that go straight on are joined, and
//! others meet in one node. This covers crossings, cusps, tips and contact of
//! any order, without telling them apart. A loop that leaves the place and
//! comes back, and has nothing beyond the tolerance inside it, belongs to the
//! place and is dropped. Where nothing simple fits, the pairs are looked at
//! more closely. In the end that means down to rounding error. There the moved
//! surfaces only touch by accident, and another small shift takes them apart.

use super::cells::{Arc, End, FINEST, Fail, LINK, Level, NODE, Node, Pair, Tracer, overlaps};
use super::curves::Step;
use super::gap::Gap;
use super::other::Against;
use super::side::{Cell, Side};
use crate::geom::{Surface, section as curve};
use crate::math::{Aabb, Point, Vec3, vec::vec2};
use smallvec::SmallVec;

/// How far an arm may be from its node, as a part of the radius of curvature
/// and of the size of a patch. A step of this length on a curve turns by less
/// than one from point to point does anyway.
const ARM: f64 = 0.15;
/// Next to the tip of a cone the radius goes to zero. Arms this many times the
/// tolerance long are always short enough.
const SHORT: f64 = 100.0;
/// An arm goes straight on when it is within this angle of the way to its node
/// or to another arm, given by its cosine: 0.2 radian.
pub const STRAIGHT: f64 = 0.98;

/// How the surfaces lie to each other where their normals nearly agree.
#[derive(Clone, Copy, Debug)]
struct Facing {
    /// Signed distance of the first surface from the second.
    height: f64,
    /// The point on the first surface.
    p: Point,
    /// Principal directions as steps in `u` and `v` of unit length in space.
    /// The first is the one in which the gap bends more.
    way: [[f64; 2]; 2],
    /// Slope and second derivative of the gap along each.
    slope: [f64; 2],
    bend: [f64; 2],
    /// Largest curvature of either surface.
    curved: f64,
    /// How far the place lies outside either surface.
    past: f64,
}

/// Eigenvalues of `[a b; b c]`, the larger by size first, and the eigenvector
/// of that one.
fn principal(a: f64, b: f64, c: f64) -> ([f64; 2], [f64; 2]) {
    let (mid, half) = (0.5 * (a + c), 0.5 * (a - c));
    let r = (half * half + b * b).sqrt();
    // The vector for `mid + r`, from the longer of two equal forms.
    let (x, y) = if half >= 0.0 { (half + r, b) } else { (b, r - half) };
    let l = (x * x + y * y).sqrt();
    let v = if l > 0.0 { [x / l, y / l] } else { [1.0, 0.0] };
    if mid >= 0.0 { ([mid + r, mid - r], v) } else { ([mid - r, mid + r], [-v[1], v[0]]) }
}

impl Tracer<'_> {
    /// Measures how the surfaces lie to each other at parameters `u` and `v` of
    /// the first one. The other two parameters are a guess for the foot on the
    /// second one and are corrected.
    fn facing(&mut self, at: &mut [f64; 4]) -> Option<Facing> {
        let (a, past) = self.a.d2(at[0], at[1])?;
        let own = a.du.cross(a.dv).try_unit()?;
        let (height, n, h, curved, past) = match &mut self.b {
            Against::Smooth(b) => {
                let (f, n) = b.s.near(a.p);
                let second = |x: Vec3, y: Vec3| b.second(a.p, n, x, y);
                let h = [
                    n.dot(a.duu) + second(a.du, a.du),
                    n.dot(a.duv) + second(a.du, a.dv),
                    n.dot(a.dvv) + second(a.dv, a.dv),
                ];
                (f, n, h, b.s.max_curvature(a.p), past)
            }
            Against::Patches(b) => {
                let (mut s, mut out) = b.d2(at[2], at[3])?;
                let mut inv = [0.0; 3];
                for _ in 0..12 {
                    let r = a.p - s.p;
                    let (e, f, g) = (s.du.norm2(), s.du.dot(s.dv), s.dv.norm2());
                    let det = e * g - f * f;
                    if !(det > 1e-14 * e * g) {
                        return None;
                    }
                    inv = [g / det, -f / det, e / det];
                    let (x, y) = (r.dot(s.du), r.dot(s.dv));
                    let (dx, dy) = (inv[0] * x + inv[1] * y, inv[1] * x + inv[2] * y);
                    let step = (s.du * dx + s.dv * dy).norm();
                    if step <= 1e-3 * self.tol {
                        break;
                    }
                    (at[2], at[3]) = (at[2] + dx, at[3] + dy);
                    (s, out) = b.d2(at[2], at[3])?;
                }
                let n = s.du.cross(s.dv).try_unit()?;
                // Steps on the second surface that go with those on the first.
                let foot = |d: Vec3| {
                    let (x, y) = (d.dot(s.du), d.dot(s.dv));
                    [inv[0] * x + inv[1] * y, inv[1] * x + inv[2] * y]
                };
                let (c, d) = (foot(a.du), foot(a.dv));
                let own = [n.dot(s.duu), n.dot(s.duv), n.dot(s.dvv)];
                let form = |x: [f64; 2], y: [f64; 2]| {
                    own[0] * x[0] * y[0]
                        + own[1] * (x[0] * y[1] + x[1] * y[0])
                        + own[2] * x[1] * y[1]
                };
                let h = [
                    n.dot(a.duu) - form(c, c),
                    n.dot(a.duv) - form(c, d),
                    n.dot(a.dvv) - form(d, d),
                ];
                (n.dot(a.p - s.p), n, h, curvature(s.du, s.dv, own), past.max(out))
            }
        };
        // Steps of unit length along `du` and across it.
        let l = a.du.norm();
        let e1 = a.du / l;
        let e2 = own.cross(e1);
        let (x, y) = (a.dv.dot(e1), a.dv.dot(e2));
        let steps = [[1.0 / l, 0.0], [-x / (y * l), 1.0 / y]];
        let form = |s: [f64; 2], t: [f64; 2]| {
            h[0] * s[0] * t[0] + h[1] * (s[0] * t[1] + s[1] * t[0]) + h[2] * s[1] * t[1]
        };
        let (bend, v) =
            principal(form(steps[0], steps[0]), form(steps[0], steps[1]), form(steps[1], steps[1]));
        let to = |v: [f64; 2]| {
            [v[0] * steps[0][0] + v[1] * steps[1][0], v[0] * steps[0][1] + v[1] * steps[1][1]]
        };
        let way = [to(v), to([-v[1], v[0]])];
        let slope = way.map(|w| n.dot(a.du * w[0] + a.dv * w[1]));
        let own_bend = [own.dot(a.duu), own.dot(a.duv), own.dot(a.dvv)];
        Some(Facing {
            height,
            p: a.p,
            way,
            slope,
            bend,
            curved: curved.max(curvature(a.du, a.dv, own_bend)),
            past,
        })
    }

    /// Whether the surfaces are the same all around the middle of a pair, as far
    /// as some places on two circles tell.
    ///
    /// This only saves work. Pairs that coincide would all be split until they
    /// are small enough to be within tolerance for certain. The caller proves
    /// what it makes of the answer.
    pub fn same_area(&mut self, c: &Pair) -> Option<Point> {
        const W: f64 = std::f64::consts::FRAC_1_SQRT_2;
        const ROUND: [[f64; 2]; 8] =
            [[1.0, 0.0], [W, W], [0.0, 1.0], [-W, W], [-1.0, 0.0], [-W, -W], [0.0, -1.0], [W, -W]];
        // Parameters give no directions at a pole.
        if !self.stop_at_area || self.poles_in(c).next().is_some() {
            return None;
        }
        let mut at = self.middle(c);
        let g = self.facing(&mut at)?;
        let l = (0.05 / g.curved.max(1e-300)).min(0.1 * self.size(c));
        if g.past > self.tol || g.height.abs() + g.slope[0].abs() * l > 4.0 * self.tol {
            return None;
        }
        let mut seen = [false; 8];
        for (k, [x, y]) in ROUND.into_iter().enumerate() {
            for r in [0.5 * l, l] {
                let step = [0, 1].map(|i: usize| r * (x * g.way[0][i] + y * g.way[1][i]));
                let mut q = [at[0] + step[0], at[1] + step[1], at[2], at[3]];
                // Beyond the border of a surface there is nothing to compare.
                if let Some(o) = self.facing(&mut q)
                    && o.past <= self.tol
                {
                    if o.height.abs() > self.tol {
                        return None;
                    }
                    seen[k] = true;
                }
            }
        }
        (0..8).any(|k| seen[k] && seen[(k + 1) % 8]).then_some(g.p)
    }

    /// The parameters in the middle of both cells.
    fn middle(&self, c: &Pair) -> [f64; 4] {
        let of = |s: &Side, c: &Cell, k: usize| {
            let (lo, hi) = s.patches[c.patch as usize].range[k];
            lo + (hi - lo) * c.mid[k]
        };
        let mut at = [of(&self.a, &c.a, 0), of(&self.a, &c.a, 1), 0.0, 0.0];
        if let Against::Patches(b) = &self.b {
            (at[2], at[3]) = (of(b, &c.b, 0), of(b, &c.b, 1));
        }
        at
    }

    /// The size of the smaller patch.
    fn size(&self, c: &Pair) -> f64 {
        let of =
            |s: &Side, c: &Cell| s.patches[c.patch as usize].size.into_iter().fold(0.0, f64::max);
        match &self.b {
            Against::Patches(b) => of(&self.a, &c.a).min(of(b, &c.b)),
            Against::Smooth(_) => of(&self.a, &c.a),
        }
    }

    /// The poles of either surface that a pair reaches.
    fn poles_in<'s>(&'s self, c: &'s Pair) -> impl Iterator<Item = Point> + 's {
        let of = |s: &'s Side, c: &'s Cell| {
            s.poles_of(c.patch).filter(|p| c.reaches(p)).map(|p| p.point)
        };
        let second = match &self.b {
            Against::Patches(b) => Some(of(b, &c.b)),
            Against::Smooth(_) => None,
        };
        of(&self.a, &c.a).chain(second.into_iter().flatten())
    }

    /// Decides about all places where the surfaces touch. Returns the pairs that
    /// have to be looked at more closely first.
    pub fn contacts(&mut self) -> Result<Vec<Pair>, Fail> {
        let (place, count) = self.places();
        let mut arms: Vec<SmallVec<[u32; 4]>> = vec![SmallVec::new(); count];
        // Every knot that a pair asked for has an arc on both sides, unless the
        // branch ends there. Others lie inside a cell that was not cut at their
        // place. Outside the region there may be nothing on one side.
        let region = self.region.grow(-self.noise);
        for (i, k) in self.knots.iter().enumerate() {
            let want = if k.border { 1 } else { 2 };
            if k.arcs.len() > want {
                return Err(Fail::Again);
            }
            if k.arcs.is_empty() || k.arcs.len() == want {
                continue;
            }
            match (0..self.near.len()).find(|&j| self.holds(&self.near[j], &k.at, k.slack())) {
                Some(j) => arms[place[j] as usize].push(i as u32),
                None if region.contains(k.p) => return Err(Fail::Again),
                None => {}
            }
        }
        let mut cells: Vec<Vec<usize>> = vec![Vec::new(); count];
        place.iter().enumerate().for_each(|(i, &p)| cells[p as usize].push(i));
        let base = self.arcs.len();
        let mut idle = vec![false; base];
        for (cells, arms) in cells.iter().zip(&mut arms).filter(|x| x.1.len() > 1) {
            self.trim_loops(cells, arms, &mut idle);
        }
        // Which of the places that border on both sides have shown a branch, and in
        // which of them something is left without an answer. Where nothing is left,
        // it is proved that no branch is there.
        let mut shown = vec![false; self.owed.len() + 1];
        let mut vague = vec![false; self.owed.len() + 1];
        for (arc, &idle) in self.arcs.iter().zip(&idle) {
            let place = self.leaves[arc.leaf as usize].place as usize;
            if idle { vague[place] = true } else { shown[place] = true }
        }
        self.near.iter().for_each(|c| vague[c.place as usize] = true);
        let mut closer = vec![None; count];
        for n in 0..count {
            let Pair { level, place, .. } = self.near[cells[n][0]];
            if arms[n].is_empty() {
                let sides = cells[n].iter().map(|&i| self.sides(&self.near[i]));
                if level == Level::Rough
                    && sides.fold((false, false), |s, t| (s.0 || t.0, s.1 || t.1)) == (true, true)
                {
                    self.owed.push(!cells[n].iter().any(|&i| self.is_open(&self.near[i])));
                    let number = self.owed.len() as u32;
                    cells[n].iter().for_each(|&i| self.near[i].place = number);
                    closer[n] = Some(Level::Close);
                }
                if level == Level::Close && place > 0 && !shown[place as usize] {
                    closer[n] = Some(Level::Exact);
                }
                continue;
            }
            let (arcs, nodes) = (self.arcs.len(), self.nodes.len());
            let met = self.meet(&cells[n], &arms[n], level);
            if !met {
                self.unlink(arcs);
                self.nodes.truncate(nodes);
                closer[n] = match level {
                    Level::Rough => Some(Level::Close),
                    Level::Close => Some(Level::Exact),
                    Level::Exact => return Err(Fail::Again),
                };
            }
        }
        let near = std::mem::take(&mut self.near);
        let mut again = Vec::new();
        for (c, &n) in near.into_iter().zip(&place) {
            match closer[n as usize] {
                Some(level) => again.push(Pair { level, ..c }),
                None => self.near.push(c),
            }
        }
        if again.is_empty() {
            let mut places = self.owed.iter().zip(shown.iter().zip(&vague).skip(1));
            if places.any(|(&owed, (&shown, &vague))| owed && vague && !shown) {
                return Err(Fail::Again);
            }
            self.idle = idle;
            // Only places without arms are left as such.
            let mut keep = place.iter().map(|&n| arms[n as usize].is_empty());
            self.near.retain(|_| keep.next().unwrap());
        } else {
            self.unlink(base);
            self.nodes.clear();
        }
        Ok(again)
    }

    /// The part of both surfaces that a pair stands for, counted in patches.
    fn boxed(&self, c: &Pair) -> [(f64, f64); 4] {
        let a = self.a.patches[c.a.patch as usize].at;
        let b = match &self.b {
            Against::Patches(b) => b.patches[c.b.patch as usize].at,
            Against::Smooth(_) => [0, 0],
        };
        let from = [a[0], a[1], b[0], b[1]].map(|i| i as f64);
        std::array::from_fn(|k| (from[k] + c.part[k].0, from[k] + c.part[k].1))
    }

    /// Whether two such parts touch, round closed directions if need be.
    fn overlap(&self, x: &[(f64, f64); 4], y: &[(f64, f64); 4]) -> bool {
        (0..2).all(|k| overlaps(&self.a, k, x[k], y[k]))
            && match &self.b {
                Against::Patches(b) => (0..2).all(|k| overlaps(b, k, x[k + 2], y[k + 2])),
                Against::Smooth(_) => true,
            }
    }

    fn holds(&self, c: &Pair, at: &[f64; 4], slack: f64) -> bool {
        self.overlap(&self.boxed(c), &at.map(|x| (x - slack, x + slack)))
    }

    /// Which pairs hang together: a number for each, and how many there are.
    fn places(&self) -> (Vec<u32>, usize) {
        let n = self.near.len();
        let boxes: Vec<_> = self.near.iter().map(|c| self.boxed(c)).collect();
        let mut up: Vec<usize> = (0..n).collect();
        fn root(up: &mut [usize], mut i: usize) -> usize {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_unstable_by(|&i, &j| boxes[i][0].0.total_cmp(&boxes[j][0].0).then(i.cmp(&j)));
        // Once round a closed direction, the end meets the start again.
        let turn = self.a.closed[0].then_some(self.a.spans[0] as f64);
        for shift in [Some(0.0), turn].into_iter().flatten() {
            for (m, &i) in order.iter().enumerate() {
                let x = boxes[i].map(|r| (r.0 - FINEST, r.1 + FINEST));
                for &j in &order[if shift == 0.0 { m + 1 } else { 0 }..] {
                    if boxes[j][0].0 + shift > x[0].1 {
                        break;
                    }
                    if self.overlap(&x, &boxes[j]) {
                        let (p, q) = (root(&mut up, i), root(&mut up, j));
                        up[p.max(q)] = p.min(q);
                    }
                }
            }
        }
        // Numbers in the order of the first pair of each.
        let mut number = vec![u32::MAX; n];
        let mut count = 0;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let r = root(&mut up, i);
            if number[r] == u32::MAX {
                number[r] = count;
                count += 1;
            }
            out.push(number[r]);
        }
        (out, count as usize)
    }

    /// Whether the first surface goes more than the tolerance above the second
    /// one in a pair, and whether it goes below it, within both borders.
    fn sides(&self, c: &Pair) -> (bool, bool) {
        let room = 0.9 * self.tol;
        // The part of a cell within the border, in positions from -1 to 1.
        let inside = |s: &Side, c: &Cell| {
            let own = &s.patches[c.patch as usize];
            [0, 1].map(|k: usize| {
                let (a, b) = own.range[k];
                let at = |x: f64| ((x - a) / (b - a) - c.mid[k]) / c.half[k];
                let (from, to) = s.ends(k);
                (at(from).max(-1.0), at(to).min(1.0))
            })
        };
        // Without a second order the pair is within tolerance as a whole.
        let look = |g: Option<Gap>, part| {
            g.map(|g| {
                let [low, high] = g.range_in(part);
                (high.0 > room * g.long, low.0 < -room * g.long)
            })
        };
        let part = inside(&self.a, &c.a);
        match &self.b {
            Against::Smooth(b) => {
                let g = Gap::smooth(&c.a, b, self.shift, self.noise);
                look(g, part).unwrap_or((false, false))
            }
            Against::Patches(b) => {
                let r = c.a.p - c.b.p + self.shift;
                let one = look(Gap::patch(&c.a, &c.b, r, self.tol, self.noise), part);
                let part = inside(b, &c.b);
                let two = look(Gap::patch(&c.b, &c.a, -r, self.tol, self.noise), part);
                let (Some(one), Some(two)) = (one, two) else { return (false, false) };
                let two = if c.a.n.dot(c.b.n) > 0.0 { (two.1, two.0) } else { two };
                (one.0 && two.0, one.1 && two.1)
            }
        }
    }

    /// Whether branches may leave a pair without a knot: at the border of a
    /// surface, or out of the region.
    fn is_open(&self, c: &Pair) -> bool {
        let at = self.boxed(c);
        let ends = |s: &Side, k: usize, r: (f64, f64)| s.is_border(k, r.0) || s.is_border(k, r.1);
        let reach = c.a.d[0].abs() + c.a.d[1].abs() + c.a.off_axes();
        !(self.region.contains(c.a.p - reach) && self.region.contains(c.a.p + reach))
            || (0..2).any(|k| ends(&self.a, k, at[k]))
            || match &self.b {
                Against::Patches(b) => (0..2).any(|k| ends(b, k, at[k + 2])),
                Against::Smooth(_) => false,
            }
    }

    /// Replaces a place by links and nodes. `false` when nothing simple fits.
    fn meet(&mut self, cells: &[usize], arms: &[u32], level: Level) -> bool {
        let open = cells.iter().any(|&i| self.is_open(&self.near[i]));
        let tips = self.tips_in(cells);
        let mut curved = 0.0f64;
        for &k in arms {
            let mut at = self.params(&self.knots[k as usize].at);
            if let Some(g) = self.facing(&mut at) {
                curved = curved.max(g.curved);
            }
        }
        let size = cells.iter().map(|&i| self.size(&self.near[i])).fold(f64::INFINITY, f64::min);
        let l = (ARM / curved.max(1e-300)).min(ARM * size).max(SHORT * self.tol);
        let straight = if level == Level::Rough { STRAIGHT } else { self.straight };
        let all = |t: &mut Self, groups: &[SmallVec<[u32; 4]>]| {
            groups.iter().all(|g| {
                // Two arms may be one branch that a closer look can follow, or
                // the end of a loop that it can round. One may go on to the
                // border.
                if level == Level::Rough && g.len() <= 2 && tips.is_empty() {
                    return false;
                }
                if let [i, j] = g[..]
                    && t.goes_on(i, j, l, straight)
                {
                    let ends = [i, j].map(|knot| End { knot, x: [0.0; 4] });
                    t.link(Arc { leaf: LINK, ends });
                    return true;
                }
                if !(open || g.len() % 2 == 0) {
                    return false;
                }
                let Some(node) = t.centre(g, &tips, l, straight) else { return false };
                let leaf = NODE | t.nodes.len() as u32;
                t.nodes.push(node);
                for &knot in g {
                    let ends = [knot, leaf].map(|knot| End { knot, x: [0.0; 4] });
                    t.link(Arc { leaf, ends });
                }
                true
            })
        };
        let (arcs, nodes) = (self.arcs.len(), self.nodes.len());
        if all(self, &[arms.into()]) {
            return true;
        }
        if level == Level::Rough || arms.len() < 3 {
            return false;
        }
        // A long place may have its arms in more than one spot.
        self.unlink(arcs);
        self.nodes.truncate(nodes);
        let mut groups: Vec<SmallVec<[u32; 4]>> = Vec::new();
        for &k in arms {
            let p = self.knots[k as usize].p;
            let near = |g: &SmallVec<[u32; 4]>| {
                g.iter().any(|&j| {
                    let way = self.knots[j as usize].p - p;
                    self.is_way(p, self.knots[j as usize].p, [way.unit(); 2], l)
                })
            };
            let (with, mut rest): (Vec<_>, Vec<_>) = groups.into_iter().partition(near);
            let mut own: SmallVec<[u32; 4]> = with.into_iter().flatten().collect();
            own.push(k);
            rest.push(own);
            groups = rest;
        }
        groups.len() > 1 && all(self, &groups)
    }

    /// Parameters from positions counted in patches.
    fn params(&self, at: &[f64; 4]) -> [f64; 4] {
        std::array::from_fn(|k| match &self.b {
            Against::Patches(b) if k > 1 => b.param(k - 2, at[k]),
            _ if k > 1 => 0.0,
            _ => self.a.param(k, at[k]),
        })
    }

    /// The points without a normal in some pairs: poles, and tips of an analytic
    /// surface.
    fn tips_in(&self, cells: &[usize]) -> SmallVec<[Point; 2]> {
        let mut out: SmallVec<[Point; 2]> = SmallVec::new();
        let mut add = |p: Point| {
            if out.iter().all(|o| o.dist(p) > self.tol) {
                out.push(p);
            }
        };
        for &i in cells {
            self.poles_in(&self.near[i]).for_each(&mut add);
        }
        let Against::Smooth(b) = &self.b else { return out };
        let mut tips: SmallVec<[Point; 2]> = SmallVec::new();
        match &b.s {
            Surface::Cone { .. } => tips.extend(b.s.apex()),
            Surface::Torus { f, major, minor } if major <= minor => {
                let h = (minor * minor - major * major).max(0.0).sqrt();
                tips.extend([f.o + f.z * h, f.o - f.z * h]);
            }
            _ => {}
        }
        for tip in tips {
            let near = |&i: &usize| {
                let c = &self.near[i].a;
                c.p.dist(tip) <= c.radius() + self.tol
            };
            if cells.iter().any(near) {
                add(tip);
            }
        }
        out
    }

    /// Whether the surfaces are within tolerance all the way between two points
    /// no more than `l` apart, along the cubic with the directions `ends`. This
    /// is the way that the finished curve takes.
    fn is_way(&self, p: Point, q: Point, ends: [Vec3; 2], l: f64) -> bool {
        let len = p.dist(q);
        let (a, b) =
            (curve::Node { t: 0.0, p, d: ends[0] }, curve::Node { t: len, p: q, d: ends[1] });
        len <= l
            && (1..8)
                .all(|k| self.touches_at(curve::cubic(&a, &b, 0.125 * k as f64 * len).0).is_some())
    }

    /// The parameters on both surfaces next to a point, and the middle between
    /// them, if the surfaces are within tolerance there.
    pub fn touches_at(&self, q: Point) -> Option<Node> {
        let o = self.a.origin();
        let uv = self.a.s.project(q + o, None);
        let p = self.a.s.eval(uv.x, uv.y);
        let (st, r) = match &self.b {
            Against::Smooth(b) => {
                let (d, n) = b.s.near(p - o);
                (vec2(0.0, 0.0), p - n * d)
            }
            Against::Patches(b) => {
                let st = b.s.project(p, None);
                (st, b.s.eval(st.x, st.y))
            }
        };
        (p.dist(r) <= self.tol)
            .then_some(Node { at: [uv.x, uv.y, st.x, st.y], p: p.lerp(r, 0.5) - o })
    }

    /// Whether a branch goes on from one knot to another in about the same
    /// direction.
    fn goes_on(&self, i: u32, j: u32, l: f64, least: f64) -> bool {
        let (p, q) = (self.knots[i as usize].p, self.knots[j as usize].p);
        let (way, len) = (q - p, p.dist(q));
        let [d, e] = [i, j].map(|k| self.heading(k));
        let along = [d, e].map(|d| d.dot(way) / len);
        let straight = if len <= self.tol {
            d.dot(e) >= least
        } else {
            along[0] * along[1] > 0.0 && along.iter().all(|c| c.abs() >= least)
        };
        let toward = |d: Vec3| if d.dot(way) < 0.0 { -d } else { d };
        straight && self.is_way(p, q, [toward(d), toward(e)], l)
    }

    /// The direction of the branch at a knot with one arc.
    fn heading(&self, k: u32) -> Vec3 {
        let arc = self.knots[k as usize].arcs[0];
        let own = &self.arcs[arc as usize / 2];
        self.spot(own.leaf, own.ends[arc as usize % 2].x).d
    }

    /// The way along which the branch at a knot with one arc runs into a place.
    fn inwards(&self, k: u32) -> Vec3 {
        let arc = self.knots[k as usize].arcs[0];
        let own = &self.arcs[arc as usize / 2];
        let [p, q] = [0, 1].map(|e: usize| self.spot(own.leaf, own.ends[e].x).p);
        let d = self.heading(k);
        if (d.dot(q - p) > 0.0) == (arc % 2 == 1) { d } else { -d }
    }

    /// The point where some arms meet: a tip, or else where the gap has no
    /// slope, or else the middle between them, or the end of a narrow tongue, or one
    /// of the arms.
    fn centre(&mut self, arms: &[u32], tips: &[Point], l: f64, least: f64) -> Option<Node> {
        let ends: SmallVec<[Point; 4]> = arms.iter().map(|&k| self.knots[k as usize].p).collect();
        let good = |t: &Self, n: &Node| {
            arms.iter().zip(&ends).all(|(&k, &e)| {
                let (way, d) = (e - n.p, -t.inwards(k));
                // Within a few times the tolerance directions mean little. But a node
                // behind the arm would make the curve run back over itself.
                let along = d.dot(way);
                along >= 0.0
                    && along + 10.0 * t.tol >= least * way.norm()
                    && t.is_way(n.p, e, [curve::mirror(way, d), d], l)
            })
        };
        for &tip in tips {
            if let Some(n) = self.touches_at(tip)
                && good(self, &n)
            {
                return Some(Node { p: tip, ..n });
            }
        }
        let mean = ends.iter().fold(Vec3::ZERO, |a, &p| a + p) / ends.len() as f64;
        let middle = self.touches_at(mean);
        if let Some(from) = middle
            && let Some(n) = self.flat_place(from, l)
            && good(self, &n)
        {
            return Some(n);
        }
        if let Some(n) = middle.filter(|n| good(self, n)) {
            return Some(n);
        }
        // Two branches that run side by side turn into each other farther on.
        if let [i, j] = arms[..] {
            let (d, e) = (self.inwards(i), self.inwards(j));
            // From there both have about the same direction.
            let far = (ends[0].dist(ends[1]) / (1.0 - STRAIGHT * STRAIGHT).sqrt()).max(self.tol);
            if d.dot(e) >= STRAIGHT
                && let Some(n) = self.touches_at(mean + (d + e).unit() * far)
                && good(self, &n)
            {
                return Some(n);
            }
        }
        // A branch that turns round close to an arm, where a cell could still
        // follow it.
        arms.iter().zip(&ends).find_map(|(&k, &e)| {
            self.touches_at(e + self.inwards(k) * self.tol).filter(|n| good(self, n))
        })
    }

    /// The place next to `from` where the gap has no slope, if the surfaces are
    /// within tolerance there.
    fn flat_place(&mut self, from: Node, l: f64) -> Option<Node> {
        let mut at = from.at;
        // Where the gap does not bend at the place itself, as at a cusp, each
        // step only halves the distance.
        for _ in 0..40 {
            let g = self.facing(&mut at)?;
            // Along a direction in which the gap stays within tolerance there
            // is nothing to gain.
            let flat = 2.0 * self.tol / (l * l);
            let mut step = [0.0; 2];
            let mut len = 0.0;
            for k in 0..2 {
                if g.bend[k].abs() > flat {
                    let s = -g.slope[k] / g.bend[k];
                    len += s * s;
                    step = [step[0] + s * g.way[k][0], step[1] + s * g.way[k][1]];
                }
            }
            if !(len.sqrt() <= l) || g.p.dist(from.p) > l {
                return None;
            }
            if len.sqrt() <= 1e-3 * self.tol {
                let good = g.past.max(g.height.abs()) <= self.tol;
                return good.then_some(Node { at, p: g.p });
            }
            at = [at[0] + step[0], at[1] + step[1], at[2], at[3]];
        }
        None
    }

    /// Takes loops off a place that leave it at one arm and come back at another,
    /// unless the surfaces are farther apart than the tolerance somewhere between
    /// them and the place. Up to there everything belongs to the place. Adds their
    /// arcs to `idle`.
    fn trim_loops(&mut self, cells: &[usize], arms: &mut SmallVec<[u32; 4]>, idle: &mut [bool]) {
        let ends: SmallVec<[Point; 4]> = arms.iter().map(|&k| self.knots[k as usize].p).collect();
        let whole = cells.iter().fold(Aabb::from_points(ends.iter().copied()), |b, &i| {
            let c = &self.near[i].a;
            b.union(Aabb::from_points([c.p]).grow(c.radius()))
        });
        let mut n = 0;
        while n < arms.len() {
            let start = self.knots[arms[n] as usize].arcs[0] as usize;
            let (chain, _) = self.walk(start / 2, start % 2, &mut vec![false; self.arcs.len()]);
            let (last, e) = chain[chain.len() - 1];
            let back = self.arcs[last].ends[1 - e].knot;
            let other = arms.iter().position(|&k| k == back).filter(|&m| m > n);
            if let Some(m) = other
                && self.is_shallow(&chain, &whole.grow(whole.diagonal()))
            {
                chain.iter().for_each(|&(a, _)| idle[a] = true);
                arms.remove(m);
                arms.remove(n);
            } else {
                n += 1;
            }
        }
    }

    /// Whether the surfaces are within tolerance everywhere inside a loop, as far as
    /// the lines across it tell and the place where the gap is largest. The loop
    /// has to stay within `room`.
    fn is_shallow(&mut self, chain: &[(usize, usize)], room: &Aabb) -> bool {
        let mut round: Vec<Point> = Vec::with_capacity(2 * chain.len() + 1);
        for &(i, e) in chain {
            let arc = &self.arcs[i];
            let ends = [e, 1 - e].map(|e| self.spot(arc.leaf, arc.ends[e].x));
            let step = Step { ends, leaf: [arc.leaf; 2], link: false };
            let Ok(middle) = self.between(&step, 0.5, true) else { return false };
            round.extend([ends[0].p, middle.p]);
            if !(room.contains(ends[0].p) && room.contains(ends[1].p) && room.contains(middle.p)) {
                return false;
            }
        }
        let (last, e) = chain[chain.len() - 1];
        round.push(self.knots[self.arcs[last].ends[1 - e].knot as usize].p);
        const MOST: usize = 9;
        let n = round.len();
        let some = |k: usize| if n > MOST { round[k * (n - 1) / (MOST - 1)] } else { round[k] };
        let mut widest: Option<(f64, [f64; 4])> = None;
        for j in 1..n.min(MOST) {
            for i in 0..j {
                let Some(mut there) = self.touches_at(some(i).lerp(some(j), 0.5)) else {
                    return false;
                };
                if let Some(g) = self.facing(&mut there.at)
                    && widest.is_none_or(|w| g.height.abs() > w.0)
                {
                    widest = Some((g.height.abs(), there.at));
                }
            }
        }
        // Go on from the widest of them to where the gap has no slope.
        let Some((_, mut at)) = widest else { return false };
        for _ in 0..20 {
            let Some(g) = self.facing(&mut at) else { break };
            if !room.contains(g.p) {
                break;
            }
            if g.height.abs() > self.tol {
                return false;
            }
            let steps = [0, 1].map(|k: usize| -g.slope[k] / g.bend[k]);
            let len = (steps[0] * steps[0] + steps[1] * steps[1]).sqrt();
            if !(len > 1e-3 * self.tol && len <= room.diagonal()) {
                break;
            }
            let to = |i: usize| steps[0] * g.way[0][i] + steps[1] * g.way[1][i];
            at = [at[0] + to(0), at[1] + to(1), at[2], at[3]];
        }
        true
    }

    /// A point within both borders in the pairs where the surfaces only touch.
    pub fn beside(&mut self) -> Option<Point> {
        let n = self.near.len();
        // There can be very many of them, all much alike.
        (0..n).step_by(n / 64 + 1).find_map(|i| {
            let c = self.near[i];
            Some(self.common(&c)? + self.a.origin())
        })
    }

    /// A point within both borders in a pair.
    fn common(&mut self, c: &Pair) -> Option<Point> {
        // The middle of what lies within the border.
        let middle = |s: &Side, c: &Cell| {
            let own = s.patches[c.patch as usize].range;
            let mut out = [0.0; 2];
            for k in 0..2 {
                let at = |x: f64| own[k].0 + (own[k].1 - own[k].0) * x;
                let (mut lo, mut hi) = (at(c.lo(k)), at(c.hi(k)));
                if !s.closed[k] {
                    (lo, hi) = (lo.max(s.ends(k).0), hi.min(s.ends(k).1));
                }
                if !(lo < hi) {
                    return None;
                }
                out[k] = 0.5 * (lo + hi);
            }
            Some(out)
        };
        let from = middle(&self.a, &c.a)?;
        let mut foot = [0.0; 2];
        let mut goal = None;
        if let Against::Patches(b) = &mut self.b {
            foot = middle(b, &c.b)?;
            goal = Some(b.d2(foot[0], foot[1])?.0.p);
        }
        let mut look = |t: &mut Self, uv: [f64; 2]| {
            let mut at = [uv[0], uv[1], foot[0], foot[1]];
            let g = t.facing(&mut at)?;
            foot = [at[2], at[3]];
            (g.height.abs() <= t.tol).then_some((g.p, g.past <= 0.0))
        };
        let (p, inside) = look(self, from)?;
        if inside {
            return Some(p);
        }
        // Go from the middle of the first cell towards that of the second, as
        // far as the first surface goes. If the second one has begun by then,
        // the common part lies between that place and the end.
        let goal = goal?;
        let mut to = from;
        for _ in 0..8 {
            let (s, _) = self.a.d2(to[0], to[1])?;
            let (w, e, f, g) = (goal - s.p, s.du.norm2(), s.du.dot(s.dv), s.dv.norm2());
            let (x, y, det) = (w.dot(s.du), w.dot(s.dv), e * g - f * f);
            to = [to[0] + (x * g - y * f) / det, to[1] + (y * e - x * f) / det];
        }
        let mut end = 1.0f64;
        for k in (0..2).filter(|&k| !self.a.closed[k]) {
            let ((lo, hi), way) = (self.a.ends(k), to[k] - from[k]);
            if way != 0.0 {
                end = end.min((if way > 0.0 { hi } else { lo } - from[k]) / way);
            }
        }
        let on = |s: f64| [0, 1].map(|k: usize| from[k] + (to[k] - from[k]) * s);
        let (mut lo, mut hi) = (0.0, end * (1.0 - 1e-12));
        if !look(self, on(hi))?.1 {
            return None;
        }
        for _ in 0..40 {
            let m = 0.5 * (lo + hi);
            if look(self, on(m))?.1 { hi = m } else { lo = m }
        }
        Some(look(self, on(0.5 * (hi + end)))?.0)
    }
}

/// Largest curvature of a surface from its derivatives and the parts of the
/// second derivatives along the normal.
fn curvature(du: Vec3, dv: Vec3, h: [f64; 3]) -> f64 {
    let l = du.norm();
    let e1 = du / l;
    let x = dv.dot(e1);
    let y = (dv - e1 * x).norm();
    let a = h[0] / (l * l);
    let b = (h[1] / l - a * x) / y;
    let c = (h[2] - 2.0 * h[1] / l * x + a * x * x) / (y * y);
    principal(a, b, c).0[0].abs()
}
