//! The outline of a free-form surface, found with proof.
//!
//! The outline is where the normal is square to the view. The normal of a polynomial
//! or rational patch times the direction of view is itself a polynomial over the patch
//! (up to a factor that is positive), so it has control values. If they all have one
//! sign, there is no outline in a cell. If the differences of the control values along
//! one parameter all have one sign, the outline in the cell is a graph over the other
//! parameter. A cell where neither holds is split. So a small closed outline is found
//! like any other, because nothing is sampled.
//!
//! Outlines cross the lines between cells in points that are solved for once per line,
//! whatever cells lie beside it. In a cell where the outline is a graph, those points
//! belong together two by two in the order of the parameter.
//!
//! Outlines do not cross each other for almost every direction (Sard's theorem). The
//! caller moves the direction by a tiny amount that has nothing to do with the model.

use super::rim::{FreeRim, Knot};
use crate::TOL;
use crate::geom::Free;
use crate::geom::nurbs::BezierPatch;
use crate::math::vec::vec2;
use crate::math::{Aabb, Frame, Vec2, Vec3};
use smallvec::SmallVec;
use std::collections::HashMap;
use std::sync::Arc;

/// Cells looked at before giving up, for each patch and in all.
const SHARE: usize = 20_000;
/// Cells are not split below this part of a patch.
const FINEST: f64 = 1e-13;
/// The turn between neighbouring knots of an outline, in radian.
const TURN: f64 = 0.2;

/// Control values in Bernstein form, the first parameter running fastest.
#[derive(Clone)]
struct Net {
    /// Degrees.
    n: usize,
    m: usize,
    c: Vec<f64>,
}

fn binomial(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |b, i| b * (n - i) as f64 / (i + 1) as f64)
}

impl Net {
    fn at(&self, i: usize, j: usize) -> f64 {
        self.c[i + j * (self.n + 1)]
    }
    fn new(n: usize, m: usize, f: impl Fn(usize, usize) -> f64) -> Net {
        let c = (0..=m).flat_map(|j| (0..=n).map(move |i| (i, j))).map(|(i, j)| f(i, j)).collect();
        Net { n, m, c }
    }
    fn du(&self) -> Net {
        Net::new(self.n - 1, self.m, |i, j| self.n as f64 * (self.at(i + 1, j) - self.at(i, j)))
    }
    fn dv(&self) -> Net {
        Net::new(self.n, self.m - 1, |i, j| self.m as f64 * (self.at(i, j + 1) - self.at(i, j)))
    }
    fn times(&self, o: &Net) -> Net {
        let (n, m) = (self.n + o.n, self.m + o.m);
        let row = |a: usize| (0..=a).map(|i| binomial(a, i)).collect::<SmallVec<[f64; 32]>>();
        let (an, am, bn, bm) = (row(self.n), row(self.m), row(o.n), row(o.m));
        let (cn, cm) = (row(n), row(m));
        let mut c = vec![0.0; (n + 1) * (m + 1)];
        for j in 0..=self.m {
            for i in 0..=self.n {
                let a = self.at(i, j) * an[i] * am[j];
                for l in 0..=o.m {
                    for k in 0..=o.n {
                        c[i + k + (j + l) * (n + 1)] += a * o.at(k, l) * bn[k] * bm[l];
                    }
                }
            }
        }
        for j in 0..=m {
            for i in 0..=n {
                c[i + j * (n + 1)] /= cn[i] * cm[j];
            }
        }
        Net { n, m, c }
    }
    fn plus(mut self, o: &Net, k: f64) -> Net {
        self.c.iter_mut().zip(&o.c).for_each(|(a, b)| *a += k * b);
        self
    }
    fn top(&self) -> f64 {
        self.c.iter().fold(0.0, |t, c| t.max(c.abs()))
    }
    fn sign(&self, noise: f64) -> i8 {
        sign(self.c.iter().copied(), noise)
    }
    /// Signs of the two derivatives, 0 where they are not settled.
    fn slopes(&self, noise: f64) -> [i8; 2] {
        let (n, m) = (self.n, self.m);
        let u = (0..=m).flat_map(|j| (0..n).map(move |i| (i, j)));
        let v = (0..m).flat_map(|j| (0..=n).map(move |i| (i, j)));
        [
            sign(u.map(|(i, j)| self.at(i + 1, j) - self.at(i, j)), noise),
            sign(v.map(|(i, j)| self.at(i, j + 1) - self.at(i, j)), noise),
        ]
    }
    /// Bounds on the size of the two derivatives, the least one zero where the sign changes.
    fn steep(&self, noise: f64) -> [(f64, f64); 2] {
        let (n, m) = (self.n, self.m);
        let bounds = |deg: usize, it: &mut dyn Iterator<Item = f64>| {
            let (lo, hi) =
                it.fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| (r.0.min(x), r.1.max(x)));
            let least = if lo > noise {
                lo
            } else if hi < -noise {
                -hi
            } else {
                0.0
            };
            (least * deg as f64, lo.abs().max(hi.abs()) * deg as f64)
        };
        let mut u = (0..=m).flat_map(|j| (0..n).map(move |i| (i, j)));
        let mut v = (0..m).flat_map(|j| (0..=n).map(move |i| (i, j)));
        [
            bounds(n, &mut u.by_ref().map(|(i, j)| self.at(i + 1, j) - self.at(i, j))),
            bounds(m, &mut v.by_ref().map(|(i, j)| self.at(i, j + 1) - self.at(i, j))),
        ]
    }
    /// The halves of the net along one parameter.
    fn halves(&self, axis: usize) -> (Net, Net) {
        let (mut a, mut b) = (self.clone(), self.clone());
        let (len, step, count, next) = if axis == 0 {
            (self.n + 1, 1, self.m + 1, self.n + 1)
        } else {
            (self.m + 1, self.n + 1, self.n + 1, 1)
        };
        for r in 0..count {
            let o = r * next;
            for k in 1..len {
                for i in 0..len - k {
                    b.c[o + i * step] = 0.5 * (b.c[o + i * step] + b.c[o + (i + 1) * step]);
                }
                a.c[o + k * step] = b.c[o];
            }
        }
        (a, b)
    }
    /// Control values along the other parameter where this one is `x`.
    fn row(&self, axis: usize, x: f64) -> SmallVec<[f64; 32]> {
        let (len, step, count, next) = if axis == 0 {
            (self.n + 1, 1, self.m + 1, self.n + 1)
        } else {
            (self.m + 1, self.n + 1, self.n + 1, 1)
        };
        (0..count)
            .map(|r| {
                let mut w: SmallVec<[f64; 32]> =
                    (0..len).map(|i| self.c[r * next + i * step]).collect();
                for k in 1..len {
                    for i in 0..len - k {
                        w[i] = w[i] * (1.0 - x) + w[i + 1] * x;
                    }
                }
                w[0]
            })
            .collect()
    }
    /// Takes out a factor that is zero along one side of the patch, which is there
    /// where the surface closes in a point.
    fn without_pole(mut self, noise: f64) -> Net {
        for axis in 0..2 {
            for high in [false, true] {
                for _ in 0..3 {
                    let (n, m) = (self.n, self.m);
                    let deg = if axis == 0 { n } else { m };
                    let at =
                        |k: usize, o: usize| if axis == 0 { self.at(k, o) } else { self.at(o, k) };
                    let end = if high { deg } else { 0 };
                    let others = if axis == 0 { m } else { n };
                    if deg < 2 || (0..=others).any(|o| at(end, o).abs() > noise) {
                        break;
                    }
                    let value = |k: usize, o: usize| {
                        if high {
                            at(k, o) * deg as f64 / (deg - k) as f64
                        } else {
                            at(k + 1, o) * deg as f64 / (k + 1) as f64
                        }
                    };
                    let next = if axis == 0 {
                        Net::new(n - 1, m, value)
                    } else {
                        Net::new(n, m - 1, |i, j| value(j, i))
                    };
                    self = next;
                }
            }
        }
        self
    }
}

fn sign(it: impl Iterator<Item = f64>, noise: f64) -> i8 {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in it {
        lo = lo.min(c);
        hi = hi.max(c);
    }
    if lo > noise {
        1
    } else if hi < -noise {
        -1
    } else {
        0
    }
}

/// The normal of a patch times `f.z`, up to a positive factor.
fn product(p: &BezierPatch, f: &Frame, rational: bool) -> Net {
    let (n, m) = p.degree;
    // Measured from the middle of the patch, for accuracy.
    let o = p.bbox.center();
    let part = |d: Vec3| {
        let c = o.dot(d);
        Net::new(n, m, |i, j| {
            let h = p.points[i + j * (n + 1)];
            h[0] * d.x + h[1] * d.y + h[2] * d.z - c * h[3]
        })
    };
    let (x, y) = (part(f.x), part(f.y));
    let cross = |a: &Net, b: &Net| a.du().times(&b.dv()).plus(&b.du().times(&a.dv()), -1.0);
    if !rational {
        return cross(&x, &y);
    }
    let w = Net::new(n, m, |i, j| p.points[i + j * (n + 1)][3]);
    let all = w.times(&cross(&x, &y));
    all.plus(&x.times(&cross(&y, &w)), 1.0).plus(&y.times(&cross(&w, &x)), 1.0)
}

/// All roots in `[0, 1)` of a polynomial in Bernstein form.
fn roots(c: &[f64], a: f64, b: f64, depth: u32, out: &mut SmallVec<[f64; 8]>) {
    let mut changes = 0;
    let mut last = 0.0f64;
    for &v in c {
        if v != 0.0 {
            changes += (last * v < 0.0) as u32;
            last = v;
        }
    }
    if changes == 0 {
        return;
    }
    let value = |x: f64| {
        let mut w: SmallVec<[f64; 32]> = SmallVec::from_slice(c);
        for k in 1..w.len() {
            for i in 0..w.len() - k {
                w[i] = w[i] * (1.0 - x) + w[i + 1] * x;
            }
        }
        w[0]
    };
    let end = c[c.len() - 1];
    if changes == 1 && c[0] != 0.0 && end != 0.0 {
        out.push(a + (b - a) * crate::math::poly::find_root(value, 0.0, c[0], 1.0, end));
        return;
    }
    if depth > 48 {
        out.push(0.5 * (a + b));
        return;
    }
    let mut w: SmallVec<[f64; 32]> = SmallVec::from_slice(c);
    let mut left = w.clone();
    for k in 1..c.len() {
        for i in 0..c.len() - k {
            w[i] = 0.5 * (w[i] + w[i + 1]);
        }
        left[k] = w[0];
    }
    let mid = 0.5 * (a + b);
    roots(&left, a, mid, depth + 1, out);
    roots(&w, mid, b, depth + 1, out);
}

struct Cell {
    patch: [usize; 2],
    lo: [f64; 2],
    size: [f64; 2],
    net: Net,
}

/// A point where an outline crosses a line between cells.
struct Mark {
    /// Patches and fractions, which name the place on the border of the patch.
    at: [(usize, f64); 2],
    links: SmallVec<[u32; 2]>,
}

/// An outline inside one cell.
struct Link {
    ends: [u32; 2],
    axis: usize,
    patch: [usize; 2],
    /// Fractions of the patch at both ends, and the range of the other parameter.
    from: [f64; 2],
    to: [f64; 2],
    range: (f64, f64),
    /// Whether the function rises along the other parameter.
    up: bool,
}

struct Search {
    nets: Vec<Option<Net>>,
    counts: [usize; 2],
    closed: [bool; 2],
    marks: Vec<Mark>,
    links: Vec<Link>,
    lines: HashMap<(usize, usize, u64, usize), SmallVec<[u32; 4]>>,
}

impl Search {
    /// Marks on the line where parameter `axis` is `x`, between two fractions of the
    /// other one.
    fn on_line(
        &mut self,
        axis: usize,
        patch: [usize; 2],
        x: f64,
        r: (f64, f64),
    ) -> SmallVec<[u32; 8]> {
        let other = 1 - axis;
        let (mut i, mut x) = (patch[axis], x);
        if x == 1.0 && (i + 1 < self.counts[axis] || self.closed[axis]) {
            (i, x) = ((i + 1) % self.counts[axis], 0.0);
        }
        let mut p = patch;
        p[axis] = i;
        // The neighbour may have been left out because nothing of interest is there.
        let mut asked = (p, x);
        if self.nets[p[0] + p[1] * self.counts[0]].is_none() {
            asked = (patch, 1.0);
        }
        let key = (axis, i, x.to_bits(), patch[other]);
        if !self.lines.contains_key(&key) {
            let mut all = SmallVec::new();
            let (q, y) = asked;
            if let Some(net) = &self.nets[q[0] + q[1] * self.counts[0]] {
                roots(&net.row(axis, y), 0.0, 1.0, 0, &mut all);
            }
            let ids = all
                .into_iter()
                .map(|r| {
                    let mut at = [(i, x); 2];
                    at[other] = (patch[other], r);
                    self.marks.push(Mark { at, links: SmallVec::new() });
                    self.marks.len() as u32 - 1
                })
                .collect();
            self.lines.insert(key, ids);
        }
        let within = |id: &&u32| {
            let y = self.marks[**id as usize].at[other].1;
            y >= r.0 && y < r.1
        };
        self.lines[&key].iter().filter(within).copied().collect()
    }

    /// Whether an outline can end in a mark: at the border of the surface, or beside a
    /// patch that was left out.
    fn may_end(&self, mark: usize) -> bool {
        let at = self.marks[mark].at;
        (0..2).any(|k| {
            let ((i, x), n) = (at[k], self.counts[k]);
            if !self.closed[k] && (i == 0 && x == 0.0 || i + 1 == n && x == 1.0) {
                return true;
            }
            let gone = |i: usize| {
                let mut p = [at[0].0, at[1].0];
                p[k] = i % n;
                self.nets[p[0] + p[1] * self.counts[0]].is_none()
            };
            x == 0.0 && (gone(i) || gone(i + n - 1)) || x == 1.0 && gone(i + 1)
        })
    }

    /// Joins the marks around a cell in which the outline is a graph over `axis`.
    fn graph(&mut self, c: &Cell, axis: usize, up: bool) -> Option<()> {
        let mut found: SmallVec<[(f64, u32, [f64; 2]); 8]> = SmallVec::new();
        for k in 0..2 {
            let o = 1 - k;
            for x in [c.lo[k], c.lo[k] + c.size[k]] {
                for id in self.on_line(k, c.patch, x, (c.lo[o], c.lo[o] + c.size[o])) {
                    let mut at = [x; 2];
                    at[o] = self.marks[id as usize].at[o].1;
                    found.push((at[axis], id, at));
                }
            }
        }
        if found.len() % 2 == 1 {
            return None;
        }
        found.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for w in found.chunks(2) {
            let id = self.links.len() as u32;
            let o = 1 - axis;
            self.links.push(Link {
                ends: [w[0].1, w[1].1],
                axis,
                patch: c.patch,
                from: w[0].2,
                to: w[1].2,
                range: (c.lo[o], c.lo[o] + c.size[o]),
                up,
            });
            self.marks[w[0].1 as usize].links.push(id);
            self.marks[w[1].1 as usize].links.push(id);
        }
        Some(())
    }
}

/// Finds all outlines of a surface seen along `w` that may be in `region`. `None` when
/// they could not be told apart.
pub(super) fn trace(f: &Arc<Free>, w: Vec3, region: &Aabb) -> Option<Vec<FreeRim>> {
    let s = f.surface();
    let (bu, bv) = s.breaks();
    let counts = [bu.len() - 1, bv.len() - 1];
    let frame = Frame::from_z(Vec3::ZERO, w);
    let rational = s.is_rational();
    let nets: Vec<Option<Net>> = s
        .patches()
        .map(|p| {
            if !p.bbox.overlaps(region) {
                return None;
            }
            let net = product(&p, &frame, rational);
            // Rounding leaves something of a side that is drawn together to a point.
            let noise = 1e-12 * net.top();
            Some(net.without_pole(noise))
        })
        .collect();
    let mut search = Search {
        nets,
        counts,
        closed: [s.closed_u(), s.closed_v()],
        marks: Vec::new(),
        links: Vec::new(),
        lines: HashMap::new(),
    };
    let mut steps = 0;
    for k in 0..search.nets.len() {
        let Some(net) = search.nets[k].clone() else { continue };
        let noise = 1e-15 * (net.n + net.m) as f64 * net.top();
        let patch = [k % counts[0], k / counts[0]];
        let p = s.patch(patch[0], patch[1]);
        let mut stack = vec![Cell { patch, lo: [0.0; 2], size: [1.0; 2], net }];
        let limit = steps + SHARE;
        while let Some(c) = stack.pop() {
            steps += 1;
            if steps > limit {
                return None;
            }
            if c.net.sign(noise) != 0 {
                continue;
            }
            let per = {
                // Next to a place where the surface closes in a point, lengths differ much
                // from cell to cell.
                let at = |k: usize, r: (f64, f64)| {
                    (r.0 + (r.1 - r.0) * (c.lo[k] + 0.5 * c.size[k]), (r.1 - r.0) * c.size[k])
                };
                let ((u, wu), (v, wv)) = (at(0, p.u), at(1, p.v));
                let (_, du, dv) = s.d1(u, v);
                [(du.norm() * wu).max(1e-300), (dv.norm() * wv).max(1e-300)]
            };
            let [su, sv] = c.net.slopes(noise);
            if su != 0 || sv != 0 {
                // The least and the largest slope along both parameters, for steps of equal
                // length on the surface.
                let slope = c.net.steep(noise);
                // A graph over one parameter is solved for the other one. That is only
                // accurate where the slope along the other one is not much smaller.
                let room = |axis: usize| {
                    let o = 1 - axis;
                    if [su, sv][o] == 0 {
                        return 0.0;
                    }
                    (slope[o].0 / per[o]) / (slope[axis].1 / per[axis]).max(1e-300)
                };
                let axis = (room(1) > room(0)) as usize;
                let small = per[0].max(per[1]) < 100.0 * TOL;
                if room(axis) > 0.1 || small && room(axis) > 0.0 {
                    search.graph(&c, axis, [su, sv][1 - axis] > 0)?;
                    continue;
                }
            }
            let axis = (per[0] < per[1]) as usize;
            if c.size[axis] < FINEST {
                return None;
            }
            let (a, b) = c.net.halves(axis);
            let mut size = c.size;
            size[axis] *= 0.5;
            let mut far = c.lo;
            far[axis] += size[axis];
            stack.push(Cell { patch, lo: far, size, net: b });
            stack.push(Cell { patch, lo: c.lo, size, net: a });
        }
    }
    walk(f, w, &search)
}

/// Follows the links from mark to mark.
fn walk(f: &Arc<Free>, w: Vec3, s: &Search) -> Option<Vec<FreeRim>> {
    let mut used = vec![false; s.links.len()];
    let mut out = Vec::new();
    // First the outlines with ends, then the closed ones.
    let ends = (0..s.marks.len()).filter(|&m| s.marks[m].links.len() == 1);
    let starts: Vec<usize> = ends.chain(0..s.marks.len()).collect();
    if s.marks.iter().any(|m| m.links.len() > 2) {
        return None;
    }
    for start in starts {
        let mut at = start as u32;
        let mut run: Vec<(usize, bool)> = Vec::new();
        while let Some(&l) = s.marks[at as usize].links.iter().find(|&&l| !used[l as usize]) {
            used[l as usize] = true;
            let ends = s.links[l as usize].ends;
            let forward = ends[0] == at;
            run.push((l as usize, forward));
            at = ends[forward as usize];
        }
        if run.is_empty() {
            continue;
        }
        let closed = at == start as u32;
        if !closed && s.marks[start].links.len() != 1 {
            return None;
        }
        let pole = |m: u32| {
            // The end of an open outline is on the border of the surface, unless the
            // search left out what lies beyond.
            let at = s.marks[m as usize].at;
            let (ends, x) = (f.poles(), [at[0], at[1]]);
            ends.iter().any(|p| {
                let k = if p.sideways { 0 } else { 1 };
                let (bu, bv) = f.surface().breaks();
                let b = if k == 0 { bu } else { bv };
                let value = b[x[k].0] + (b[(x[k].0 + 1).min(b.len() - 1)] - b[x[k].0]) * x[k].1;
                (value - p.at).abs() < 1e-9 * (b[b.len() - 1] - b[0])
            })
        };
        if !closed && !(s.may_end(start) && s.may_end(at as usize)) {
            return None;
        }
        let tips = [!closed && pole(start as u32), !closed && pole(at)];
        match knots(f, w, s, &run, closed, tips)? {
            r if r.nodes.is_empty() => {}
            r => out.push(r),
        }
    }
    Some(out)
}

/// Spaces knots along a chain of links so that the outline turns little between them.
fn knots(
    f: &Arc<Free>,
    w: Vec3,
    s: &Search,
    run: &[(usize, bool)],
    closed: bool,
    tips: [bool; 2],
) -> Option<FreeRim> {
    let (bu, bv) = f.surface().breaks();
    let mut nodes: Vec<Knot> = Vec::new();
    let mut t = 0.0;
    let mut last = Vec3::ZERO;
    for &(l, forward) in run {
        let l = &s.links[l];
        let place = |x: [f64; 2]| {
            let on = |b: &[f64], i: usize, x: f64| b[i] + (b[i + 1] - b[i]) * x;
            vec2(on(bu, l.patch[0], x[0]), on(bv, l.patch[1], x[1]))
        };
        let (from, to) = if forward { (l.from, l.to) } else { (l.to, l.from) };
        let (a, b) = (place(from), place(to));
        let range = {
            let mut x = from;
            x[1 - l.axis] = l.range.0;
            let mut y = from;
            y[1 - l.axis] = l.range.1;
            let (x, y) = (place(x), place(y));
            if l.axis == 0 { (x.y, y.y) } else { (x.x, y.x) }
        };
        let base =
            Knot { t: 0.0, p: Vec3::ZERO, from: a, to: b, axis: l.axis as u8, range, up: l.up };
        // Places on the link by fraction, with the direction of the outline.
        let look = |x: f64| {
            let (uv, d) = solve(f, w, &base, x, 1.0);
            let (p, du, dv) = f.surface().d1(uv.x, uv.y);
            (x, uv, p, (du * d.x + dv * d.y).try_unit())
        };
        let mut list = vec![look(0.0), look(1.0)];
        let mut i = 0;
        while i + 1 < list.len() {
            let (a, b) = (list[i], list[i + 1]);
            let m = look(0.5 * (a.0 + b.0));
            let far = a.2.dist(b.2);
            let bent = match (a.3, m.3, b.3) {
                (Some(x), Some(y), Some(z)) => {
                    // The outline should also run evenly from one end to the other. Beside
                    // a place where two outlines nearly cross it can hurry along a small
                    // part of the way.
                    let even = |x: f64, p: Vec3| p.dist(a.2.lerp(b.2, x)) <= 0.07 * far;
                    x.angle(y).max(y.angle(z)) > 0.5 * TURN
                        || !even(0.5, m.2)
                        || !even(0.25, look(0.75 * a.0 + 0.25 * b.0).2)
                        || !even(0.75, look(0.25 * a.0 + 0.75 * b.0).2)
                }
                _ => true,
            };
            if bent && far > TOL && b.0 - a.0 > 1e-12 {
                if list.len() > 4000 {
                    return None;
                }
                list.insert(i + 1, m);
            } else {
                i += 1;
            }
        }
        for v in list.windows(2) {
            let (a, b) = (v[0], v[1]);
            let step = a.2.dist(b.2);
            if step <= 1e-13 * (1.0 + a.2.norm()) {
                continue;
            }
            nodes.push(Knot { t, p: a.2, from: a.1, to: b.1, ..base });
            t += step;
            last = b.2;
        }
    }
    let first = *nodes.first()?;
    let end = Knot {
        t,
        p: if closed { first.p } else { last },
        from: nodes[nodes.len() - 1].to,
        ..first
    };
    nodes.push(end);
    let nodes = bridge(nodes);
    Some(FreeRim { s: f.clone(), w, nodes, closed, tips })
}

/// Marks a stretch that is a straight line.
pub(super) const BRIDGE: u8 = 2;

/// Lays a straight line over each run of knots that lie in one place within tolerance.
///
/// Where a surface closes in a point its parameters lose their meaning, and the product
/// that is solved for is nothing but rounding there. An outline that passes such a point
/// closely goes straight on over it. Nothing is left of an outline that is as small as that.
fn bridge(nodes: Vec<Knot>) -> Vec<Knot> {
    let n = nodes.len();
    let mut out: Vec<Knot> = Vec::with_capacity(n);
    let (mut i, mut t) = (0, 0.0);
    while i + 1 < n {
        let mut j = i;
        while j + 1 < n && nodes[j + 1].p.dist(nodes[i].p) <= 3.0 * TOL {
            j += 1;
        }
        let mut k = Knot { t, ..nodes[i] };
        if j > i {
            (k.axis, k.to) = (BRIDGE, nodes[j].from);
        }
        i = j.max(i + 1);
        t += nodes[i].p.dist(k.p);
        out.push(k);
    }
    out.push(Knot { t, ..nodes[n - 1] });
    if t > 10.0 * TOL { out } else { Vec::new() }
}

/// How the normal times `w` changes with both parameters.
pub(super) fn slope(f: &Free, w: Vec3, uv: Vec2) -> Vec2 {
    let d = f.d2(uv);
    vec2(
        (d.duu.cross(d.dv) + d.du.cross(d.duv)).dot(w),
        (d.duv.cross(d.dv) + d.du.cross(d.dvv)).dot(w),
    )
}

/// The place of the outline at the fraction `x` of the way from a knot to the next one,
/// and how its parameters change when that way counts as `step` long.
pub(super) fn solve(f: &Free, w: Vec3, n: &Knot, x: f64, step: f64) -> (Vec2, Vec2) {
    let guess = n.from.lerp(n.to, x);
    let across = n.axis == 0;
    let fixed = if across { guess.x } else { guess.y };
    let put = |y: f64| if across { vec2(fixed, y) } else { vec2(y, fixed) };
    let value = |y: f64| {
        let uv = put(y);
        let d = f.d2(uv);
        let normal = d.du.cross(d.dv);
        let g = vec2(
            (d.duu.cross(d.dv) + d.du.cross(d.duv)).dot(w),
            (d.duv.cross(d.dv) + d.du.cross(d.dvv)).dot(w),
        );
        (normal.dot(w), g)
    };
    let mut y = if across { guess.y } else { guess.x };
    let (mut lo, mut hi) = n.range;
    let wide = hi - lo;
    // The knots themselves are solved already.
    let done = x == 0.0 || x == 1.0;
    let (mut v, mut g) = value(y);
    for k in 0..if done { 0 } else { 60 } {
        let own = if across { g.y } else { g.x };
        if v == 0.0 {
            break;
        }
        // The sign says on which side of the outline this is. It comes from the search,
        // because at the end of a patch the slope itself can be zero.
        let below = (v > 0.0) != n.up;
        if below {
            lo = lo.max(y)
        } else {
            hi = hi.min(y)
        }
        let next = y - v / own;
        let next = if next > lo && next < hi && k < 40 { next } else { 0.5 * (lo + hi) };
        let small = (next - y).abs() <= 1e-15 * (wide + y.abs());
        y = next;
        (v, g) = value(y);
        if small {
            break;
        }
    }
    let (own, other) = if across { (g.y, g.x) } else { (g.x, g.y) };
    let run = (if across { n.to.x - n.from.x } else { n.to.y - n.from.y }) / step.max(1e-300);
    let rise = if own != 0.0 { -other / own * run } else { 0.0 };
    (put(y), if across { vec2(run, rise) } else { vec2(rise, run) })
}

/// Only for tests: whether a point is where the surface turns away.
#[cfg(test)]
pub(super) fn off(f: &Free, w: Vec3, p: Vec3) -> f64 {
    f.near(p).1.dot(w).abs()
}
