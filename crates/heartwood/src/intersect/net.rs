//! The zero set of a function of two parameters, with certain topology.
//!
//! The function is given exactly, as a net of control values: a polynomial in
//! Bernstein form, or a trigonometric polynomial, which is a homogeneous
//! polynomial in the sine and cosine of the half angle and so has control
//! values too. All control values of one sign prove that there is no zero, and
//! the control values of a partial derivative of one sign prove that the zero
//! set is the graph of a function. So a cell needs no guess: it is empty, or a
//! graph, or it is split.
//!
//! Splitting stops short only where the function and both its derivatives
//! vanish: where branches cross, or the surfaces touch in some other way. Those
//! points are found first, by Newton's method, and a small box around each is cut
//! out of the domain. Bounds on the second derivatives in the box prove that it
//! holds nothing else, see [`Contact`].
//!
//! Zeros on the lines between cells are found once per line, whatever cells
//! lie on its two sides. They are the nodes of a graph whose links are the
//! branches inside the cells, so curves come out by walking the graph.

use super::branches::Place;
use crate::geom::Surface;
use crate::math::poly::{bernstein_roots, find_root};
use crate::math::vec::{Vec2, vec2};
use crate::math::{Point, Vec3, atan2, sin_cos, wrap_angle};
use smallvec::SmallVec;
use std::collections::HashMap;

/// Steps of the finest grid inside one base interval, as a power of two.
const BITS: u32 = 24;
const BASE: u32 = 1 << BITS;

/// One of the two parameters, cut into equal base intervals.
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    pub lo: f64,
    /// Length of a base interval, below half a turn for an angle.
    pub step: f64,
    pub count: u32,
    pub angle: bool,
    pub periodic: bool,
}

impl Axis {
    fn at(&self, x: f64) -> f64 {
        self.lo + self.step * (x / BASE as f64)
    }
    fn end(&self) -> u32 {
        self.count << BITS
    }
    fn wrap(&self, x: u32) -> u32 {
        if self.periodic && x >= self.end() { x - self.end() } else { x }
    }
    /// Weights of the two ends of a base interval at the fraction `x` of it.
    fn weights(&self, x: f64) -> (f64, f64) {
        if self.angle {
            let d = 0.5 * self.step;
            let s = 1.0 / sin_cos(d).0;
            (sin_cos(d * (1.0 - x)).0 * s, sin_cos(d * x).0 * s)
        } else {
            (1.0 - x, x)
        }
    }
    /// The fraction of a base interval at which the ends have weights in the
    /// proportion `1 - s` to `s`, and the other way round.
    fn at_ratio(&self, s: f64) -> f64 {
        if self.angle {
            let d = 0.5 * self.step;
            let (sn, cs) = sin_cos(d);
            atan2(s * sn, 1.0 - s + s * cs) / d
        } else {
            s
        }
    }
    fn ratio_at(&self, x: f64) -> f64 {
        let (a, b) = self.weights(x);
        b / (a + b)
    }
}

/// Control values, `[i][j]` with `i` along `u` and `j` along `v`.
pub type Net<const N: usize, const M: usize> = [[f64; M]; N];

/// What the tracer needs to know about the geometry behind the function.
pub trait Shape {
    fn point(&self, uv: Vec2) -> Point;
    /// Distance between the two surfaces at a point of the first.
    fn gap(&self, p: Point) -> f64;
    /// Direction of the zero set at a point on it, not a unit vector.
    fn along(&self, p: Point) -> Vec3;
    /// Bounds on the length of the partial derivatives over a box.
    fn speeds(&self, c: Vec2, h: Vec2) -> (f64, f64);
    /// Bound on the curvature that branches can have away from crossings.
    fn curvature(&self, p: Point) -> f64;
    /// Whether anything within `r` of `p` is of interest.
    fn wanted(&self, p: Point, r: f64) -> bool;
    /// Whether a place where the function vanishes is on both surfaces. The
    /// equation can hold elsewhere too, as on the mirror image of a cone.
    fn real(&self, p: Point) -> bool;
    /// The two surfaces.
    fn sides(&self) -> (&Surface, &Surface);
}

/// A stretch of the zero set. It ends at a crossing, or where the domain or
/// the part of interest ends.
pub struct Line {
    pub points: Vec<Point>,
    pub closed: bool,
}

pub struct Traced {
    pub lines: Vec<Line>,
    pub crossings: SmallVec<[Point; 2]>,
    /// Points of the lines at the start of the domain, if asked for.
    pub pins: Vec<Point>,
}

struct Cell<const N: usize, const M: usize> {
    x: [u32; 2],
    size: [u32; 2],
    net: Net<N, M>,
}

/// A box around a crossing.
#[derive(Clone, Copy, Debug)]
struct Zone {
    x: [u32; 2],
    size: [u32; 2],
    /// The crossing, on the fine grid and in space.
    at: [f64; 2],
    p: Point,
    /// Branches lead here, rather than a loop shrinking to a point.
    joint: bool,
    valley: Option<Valley>,
}

/// Directions in the parameter plane, as steps on the grid for one unit of
/// length: `e` across a valley, along which the function times `up` has a second
/// derivative that is positive in the whole box, and `g` along it.
#[derive(Clone, Copy, Debug)]
struct Valley {
    e: [f64; 2],
    g: [f64; 2],
    up: f64,
}

/// What a box around a point where the surfaces touch can hold. The function is
/// `f`, and H the matrix of its second derivatives.
///
/// - Where H is definite in the whole box, `f` has one lowest point, and its
///   zeros are at most one loop. That is no deeper than the value there.
/// - Where `e H e > 0` and `g H g < 0` in the whole box, for two directions that
///   stay the same, there is no loop and one critical point. With four branches
///   at the border they all cross there. The directions have to be fixed: a
///   function can have two crossings although H is indefinite everywhere.
/// - Where only `e H e > 0`, every line along `e` meets the zeros at most twice,
///   and not at all where the lowest value on it is positive. So the kind of
///   contact is told by one function of one variable, that lowest value along the
///   valley. This covers cusps and branches that touch each other.
#[derive(Clone, Copy, Debug)]
enum Contact {
    Dip,
    Crossing,
    Valley(Valley),
    /// The box is too large to tell.
    Open,
}

#[derive(Clone, Copy)]
struct Link {
    to: u32,
    /// The parameter along which the branch is a graph, and the range of the
    /// other one.
    axis: u8,
    range: (u32, u32),
    /// Number of the cell it lies in.
    cell: u32,
}

/// A zero on a line between cells.
struct Knot {
    x: [f64; 2],
    links: SmallVec<[Link; 2]>,
}

const ZONE: u32 = 1 << 31;

pub struct Tracer<'a, S, const N: usize, const M: usize> {
    pub shape: &'a S,
    pub axes: [Axis; 2],
    /// One net for each pair of base intervals, `u` first.
    pub nets: Vec<Net<N, M>>,
    pub tol: f64,
    /// Values of the function below this say nothing about its sign.
    pub noise: f64,
    zones: Vec<Zone>,
    knots: Vec<Knot>,
    lines: HashMap<(u8, u32, u32), SmallVec<[u32; 4]>>,
    /// Curves keep a point, listed in `pins`, wherever they cross the start of
    /// this base interval in `u`. The surfaces touch there, so the direction of
    /// the curve cannot be told from the normals.
    pub pinned: Option<u32>,
    /// Those points, and the direction of the curve there.
    pins: Vec<(Point, Vec3)>,
    /// Places where the surfaces are known to touch, or to meet in an apex.
    pub known: Vec<Vec2>,
    /// Cosine of the half angle of a cell, and the factor for splitting it, by
    /// level.
    trig: [Vec<(f64, f64)>; 2],
}

enum Failed {
    /// New crossings turned up: start over with their boxes cut out.
    Again,
    Stuck,
}

fn sign<const N: usize, const M: usize>(net: &Net<N, M>, noise: f64) -> i8 {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for r in net {
        for &c in r {
            lo = lo.min(c);
            hi = hi.max(c);
        }
    }
    if lo > noise {
        1
    } else if hi < -noise {
        -1
    } else {
        0
    }
}

/// How much the function bends along both axes of a small cell: the largest second
/// differences of its control values.
fn bends<const N: usize, const M: usize>(n: &Net<N, M>) -> (f64, f64) {
    let (mut u, mut v) = (0.0f64, 0.0f64);
    for i in 1..N - 1 {
        for j in 0..M {
            u = u.max((n[i + 1][j] - 2.0 * n[i][j] + n[i - 1][j]).abs());
        }
    }
    for r in n {
        for j in 1..M - 1 {
            v = v.max((r[j + 1] - 2.0 * r[j] + r[j - 1]).abs());
        }
    }
    (u * ((N - 1) * (N - 2)) as f64, v * ((M - 1) * (M - 2)) as f64)
}

impl<'a, S: Shape, const N: usize, const M: usize> Tracer<'a, S, N, M> {
    pub fn new(shape: &'a S, axes: [Axis; 2], nets: Vec<Net<N, M>>, tol: f64) -> Self {
        let top = nets.iter().flatten().flatten().fold(0.0f64, |m, c| m.max(c.abs()));
        let trig = axes.map(|a| {
            (0..=BITS)
                .map(|l| {
                    if a.angle {
                        let d = 0.5 * a.step / (1u32 << l) as f64;
                        (sin_cos(d).1, 0.5 / sin_cos(0.5 * d).1)
                    } else {
                        (1.0, 0.5)
                    }
                })
                .collect()
        });
        Tracer {
            shape,
            axes,
            nets,
            tol,
            noise: 1e-14 * top,
            zones: Vec::new(),
            knots: Vec::new(),
            lines: HashMap::new(),
            pinned: None,
            pins: Vec::new(),
            known: Vec::new(),
            trig,
        }
    }

    /// `None` when the zero set could not be resolved.
    pub fn run(&mut self) -> Option<Traced> {
        for uv in std::mem::take(&mut self.known) {
            let at = [uv.x, uv.y].into_iter().zip(self.axes).map(|(x, a)| {
                let x = if a.angle { wrap_angle(x, a.lo) } else { x };
                (x - a.lo) / a.step * BASE as f64
            });
            let at: SmallVec<[f64; 2]> = at.collect();
            while (0..2).all(|k| at[k] <= self.axes[k].end() as f64) {
                match self.add_zone([at[0], at[1]]) {
                    Ok(()) => break,
                    Err(Failed::Again) => {}
                    Err(Failed::Stuck) => return None,
                }
            }
        }
        for _ in 0..12 {
            self.knots.clear();
            self.lines.clear();
            match self.cells() {
                Ok(()) => return self.curves(),
                Err(Failed::Again) => {}
                Err(Failed::Stuck) => return None,
            }
        }
        None
    }

    fn uv(&self, x: [f64; 2]) -> Vec2 {
        vec2(self.axes[0].at(x[0]), self.axes[1].at(x[1]))
    }

    fn point(&self, x: [f64; 2]) -> Point {
        self.shape.point(self.uv(x))
    }

    fn level(size: u32) -> usize {
        (BITS - size.trailing_zeros()) as usize
    }

    fn split_u(&self, net: &Net<N, M>, size: u32) -> (Net<N, M>, Net<N, M>) {
        let k = self.trig[0][Self::level(size)].1;
        let (mut left, mut w) = (*net, *net);
        for r in 1..N {
            for i in 0..N - r {
                for j in 0..M {
                    w[i][j] = (w[i][j] + w[i + 1][j]) * k;
                }
            }
            left[r] = w[0];
        }
        (left, w)
    }

    fn split_v(&self, net: &Net<N, M>, size: u32) -> (Net<N, M>, Net<N, M>) {
        let k = self.trig[1][Self::level(size)].1;
        let (mut left, mut w) = (*net, *net);
        for i in 0..N {
            for r in 1..M {
                for j in 0..M - r {
                    w[i][j] = (w[i][j] + w[i][j + 1]) * k;
                }
                left[i][r] = w[i][0];
            }
        }
        (left, w)
    }

    /// Signs of the two partial derivatives over a cell, 0 when not settled.
    fn slopes(&self, c: &Cell<N, M>) -> (i8, i8) {
        let sign = |k: usize| sign(&self.slope(&c.net, k, c.size[k]), self.noise);
        (sign(0), sign(1))
    }

    fn cells(&mut self) -> Result<(), Failed> {
        let [au, av] = self.axes;
        let mut stack: Vec<Cell<N, M>> = Vec::with_capacity(64);
        for i in 0..au.count {
            for j in 0..av.count {
                stack.push(Cell {
                    x: [i << BITS, j << BITS],
                    size: [BASE; 2],
                    net: self.nets[(i * av.count + j) as usize],
                });
            }
        }
        let known = self.zones.len();
        let mut budget = 60_000u32;
        while let Some(c) = stack.pop() {
            budget -= 1;
            if budget == 0 {
                return Err(Failed::Stuck);
            }
            if sign(&c.net, self.noise) != 0 {
                continue;
            }
            // Cells are cut along the border of a zone and dropped inside it.
            let mut inside = false;
            let mut cut = None;
            for z in &self.zones {
                let mut held = [false; 2];
                let mut apart = false;
                for k in 0..2 {
                    let d = self.offset(k, c.x[k], z.x[k]);
                    held[k] = d as u64 + c.size[k] as u64 <= z.size[k] as u64;
                    let before = self.offset(k, z.x[k], c.x[k]);
                    apart |= !held[k] && d >= z.size[k] && before >= c.size[k];
                }
                if apart {
                    continue;
                }
                match held {
                    [true, true] => inside = true,
                    [false, _] => cut = Some(0),
                    _ => cut = Some(1),
                }
            }
            if inside {
                continue;
            }
            let mid = [
                c.x[0] as f64 + 0.5 * c.size[0] as f64,
                c.x[1] as f64 + 0.5 * c.size[1] as f64,
            ];
            let h = vec2(
                0.5 * au.step * c.size[0] as f64 / BASE as f64,
                0.5 * av.step * c.size[1] as f64 / BASE as f64,
            );
            let uv = self.uv(mid);
            let (su, sv) = self.shape.speeds(uv, h);
            let (ru, rv) = (su * h.x, sv * h.y);
            let p = self.shape.point(uv);
            if !self.shape.wanted(p, ru + rv) {
                continue;
            }
            let axis = match cut {
                Some(k) => k,
                None => {
                    let (fu, fv) = self.slopes(&c);
                    if fv != 0 || fu != 0 {
                        self.graph(&c, if fv != 0 { 0 } else { 1 }, budget)?;
                        continue;
                    }
                    if (ru + rv) * self.shape.curvature(p) < 1.0 {
                        // So small a cell that is not settled is next to a contact
                        // even if Newton's method does not find the place.
                        let tiny = c.size.iter().all(|&s| s <= BASE >> 14);
                        let near = || tiny && self.shape.gap(p).abs() <= self.tol;
                        if let Some(at) = self.critical(&c).or_else(|| near().then_some(mid)) {
                            self.add_zone(at)?;
                        }
                        // Two branches can run side by side for a long way. Cells
                        // that are cut across them stay long.
                        let (bu, bv) = bends(&c.net);
                        if bu >= bv { 0 } else { 1 }
                    } else if ru >= rv {
                        0
                    } else {
                        1
                    }
                }
            };
            if c.size[axis] <= 2 {
                // Newton's method does not find a contact that is a whole curve.
                if self.shape.gap(p).abs() <= self.tol {
                    self.add_zone(mid)?;
                    return Err(Failed::Again);
                }
                return Err(Failed::Stuck);
            }
            let (a, b) = if axis == 0 {
                self.split_u(&c.net, c.size[0])
            } else {
                self.split_v(&c.net, c.size[1])
            };
            let mut size = c.size;
            size[axis] /= 2;
            let mut far = c.x;
            far[axis] += size[axis];
            stack.push(Cell { x: c.x, size, net: a });
            stack.push(Cell { x: far, size, net: b });
        }
        if self.zones.len() > known {
            return Err(Failed::Again);
        }
        for k in 0..self.zones.len() {
            // Nothing leads to a belt.
            if (0..2).any(|d| self.zones[k].size[d] == self.axes[d].end()) {
                continue;
            }
            for id in self.border(&self.zones[k].clone())? {
                self.knots[id as usize].links.push(Link { to: ZONE | k as u32, axis: 0, range: (0, 0), cell: u32::MAX });
            }
        }
        Ok(())
    }

    /// Way from `b` up to `a` on axis `k`.
    fn offset(&self, k: usize, a: u32, b: u32) -> u32 {
        if a >= b {
            a - b
        } else if self.axes[k].periodic {
            a + self.axes[k].end() - b
        } else {
            u32::MAX
        }
    }

    /// The place near a cell where both derivatives vanish, if the surfaces
    /// meet there within tolerance.
    fn critical(&self, c: &Cell<N, M>) -> Option<[f64; 2]> {
        // Where a second derivative vanishes as well the steps get smaller by a
        // third only.
        const STEPS: usize = 40;
        let (mut s, mut t, mut last) = (0.5, 0.5, f64::INFINITY);
        for it in 0..STEPS {
            // Value and derivatives of the polynomial by de Casteljau.
            let mut w = c.net;
            let mut rows = [[0.0; M]; 3];
            for r in 1..N {
                if r == N - 2 {
                    for j in 0..M {
                        rows[2][j] = w[2][j] - 2.0 * w[1][j] + w[0][j];
                    }
                }
                if r == N - 1 {
                    for j in 0..M {
                        rows[1][j] = w[1][j] - w[0][j];
                    }
                }
                for i in 0..N - r {
                    for j in 0..M {
                        w[i][j] = w[i][j] * (1.0 - s) + w[i + 1][j] * s;
                    }
                }
            }
            rows[0] = w[0];
            let along = |r: &[f64; M]| {
                let mut w = *r;
                let (mut d1, mut d2) = (0.0, 0.0);
                for k in 1..M {
                    if k == M - 2 {
                        d2 = w[2] - 2.0 * w[1] + w[0];
                    }
                    if k == M - 1 {
                        d1 = w[1] - w[0];
                    }
                    for j in 0..M - k {
                        w[j] = w[j] * (1.0 - t) + w[j + 1] * t;
                    }
                }
                (w[0], d1 * (M - 1) as f64, d2 * ((M - 1) * (M - 2)) as f64)
            };
            let (_, pt, ptt) = along(&rows[0]);
            let (ps, pst, _) = along(&rows[1]);
            let (ps, pst) = (ps * (N - 1) as f64, pst * (N - 1) as f64);
            let pss = along(&rows[2]).0 * ((N - 1) * (N - 2)) as f64;
            let det = pss * ptt - pst * pst;
            if det == 0.0 {
                return None;
            }
            let (ds, dt) = ((ps * ptt - pt * pst) / det, (pt * pss - ps * pst) / det);
            s -= ds;
            t -= dt;
            if !(-1.0..=2.0).contains(&s) || !(-1.0..=2.0).contains(&t) {
                return None;
            }
            let step = ds.abs().max(dt.abs());
            if it > 5 && step > 0.8 * last {
                return None;
            }
            last = step;
            if step < 1e-9 || (it + 1 == STEPS && step < 1e-3) {
                if !(-0.5..=1.5).contains(&s) || !(-0.5..=1.5).contains(&t) {
                    return None;
                }
                let at = [
                    self.place(0, c.x[0], c.size[0], s)?,
                    self.place(1, c.x[1], c.size[1], t)?,
                ];
                let near = self.shape.gap(self.point(at)).abs() <= self.tol;
                return near.then_some(at);
            }
        }
        None
    }

    /// The place on the fine grid with ratio `s` in the cell interval at `x`.
    fn place(&self, k: usize, x: u32, size: u32, s: f64) -> Option<f64> {
        let a = &self.axes[k];
        let q = if a.angle {
            let d = 0.5 * a.step * size as f64 / BASE as f64;
            let (sn, cs) = sin_cos(d);
            atan2(s * sn, 1.0 - s + s * cs) / d
        } else {
            s
        };
        let y = x as f64 + q * size as f64;
        let end = a.end() as f64;
        if a.periodic {
            Some(if y < 0.0 { y + end } else if y >= end { y - end } else { y })
        } else {
            (0.0..=end).contains(&y).then_some(y)
        }
    }

    /// Cuts out the largest box around a contact that is proved to hold nothing
    /// else.
    fn add_zone(&mut self, at: [f64; 2]) -> Result<(), Failed> {
        let p = self.point(at);
        let axes = self.axes;
        let far = |k: usize, a: f64, b: f64| {
            let d = (a - b).abs();
            if axes[k].periodic { d.min(axes[k].end() as f64 - d) } else { d }
        };
        // A box that is there already holds nothing else.
        let held = |z: &Zone| (0..2).all(|k| self.offset(k, at[k] as u32, z.x[k]) < z.size[k]);
        if self.zones.iter().any(|z| held(z) || z.p.dist(p) <= 1e-6 + 10.0 * self.tol) {
            return Ok(());
        }
        if let Some(z) = [1, 0].into_iter().find_map(|k| self.belt(at, k)) {
            // What was found inside it before goes with it.
            let apart = |o: &Zone| {
                (0..2).any(|k| self.offset(k, o.x[k], z.x[k]) >= z.size[k] && self.offset(k, z.x[k], o.x[k]) >= o.size[k])
            };
            let kept = self.zones.iter().copied().filter(apart).chain([z]).collect();
            self.zones = kept;
            return Err(Failed::Again);
        }
        let k = self.shape.curvature(p).max(1e-9);
        let units = self.units(at);
        // Half the side of the box, as a length. What is left of a contact of higher
        // order in a very small box can look like a simple one, so valleys are
        // tried before those. They are within tolerance a long way.
        let plain = (0..6).map(|i| (0.08 / (1u32 << i) as f64, false));
        let valley = (0..12).map(|i| (0.64 / (1u32 << i) as f64, true));
        let small = (6..24).map(|i| (0.08 / (1u32 << i) as f64, false));
        let (mut free, mut found) = (false, None);
        for (r, long) in plain.chain(valley).chain(small) {
            let r = r / k;
            let mut z = Zone { x: [0; 2], size: [0; 2], at, p, joint: false, valley: None };
            let mut fits = true;
            for d in 0..2 {
                let want = (r / units[d].max(1e-12)).min(0.25) * BASE as f64;
                let h = 1u32 << (want.max(4.0) as u32).ilog2();
                let x = (at[d] / h as f64).round() as i64 - 1;
                (z.x[d], z.size[d]) = (self.corner(d, x * h as i64, 2 * h), 2 * h);
            }
            for o in &mut self.zones {
                let clear = (0..2).any(|d| {
                    far(d, at[d], o.at[d]) >= 0.75 * (z.size[d] + o.size[d]) as f64
                });
                fits &= clear;
            }
            free |= fits;
            if !fits || z.size.iter().all(|&s| s <= 8) {
                continue;
            }
            let arms = match (self.contact(&z), long) {
                (Contact::Dip, _) => Some(0),
                (Contact::Crossing, false) => Some(4),
                (Contact::Valley(v), true) => {
                    z.valley = Some(v);
                    self.arms(&z, &v)
                }
                _ => None,
            };
            if let Some(n) = arms
                && self.border(&z)?.len() == n
            {
                z.joint = n > 0;
                if let (2, Some(v)) = (n, z.valley) {
                    self.to_tip(&mut z, &v);
                }
                found = Some(z);
                break;
            }
        }
        if let Some(z) = found {
            self.zones.push(z);
            return Ok(());
        }
        if free {
            return Err(Failed::Stuck);
        }
        // Too close to an older box: make that one smaller first.
        let near = self
            .zones
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.p.dist(p).total_cmp(&b.1.p.dist(p)))
            .map(|z| z.0)
            .ok_or(Failed::Stuck)?;
        let old = self.zones.remove(near);
        if old.size.iter().any(|&s| s <= 8) {
            return Err(Failed::Stuck);
        }
        let mut z = Zone { size: [old.size[0] / 4, old.size[1] / 4], ..old };
        for d in 0..2 {
            let h = z.size[d] / 2;
            let x = ((old.at[d] / h as f64).round() as i64 - 1) * h as i64;
            z.x[d] = self.corner(d, x, 2 * h);
        }
        self.zones.push(z);
        Err(Failed::Again)
    }

    /// A belt across axis `k` around the whole surface, in which the two surfaces
    /// touch along a circle or miss that by less than the tolerance. The function has
    /// one lowest place on every line across it, no zero on its two borders, and is
    /// nowhere farther below zero than half the tolerance. So the strip within
    /// tolerance has the same side of the other surface on both borders, which makes
    /// it a contact and not a pair of crossings.
    fn belt(&mut self, at: [f64; 2], k: usize) -> Option<Zone> {
        let o = 1 - k;
        if !self.axes[o].periodic {
            return None;
        }
        let p = self.point(at);
        let radius = 1.0 / self.shape.curvature(p).max(1e-9);
        // Elsewhere around the surface a contact in one place is far from the other
        // surface, and a small box around it does.
        let there = |i: u32| {
            let mut x = at;
            x[o] = (x[o] + self.axes[o].end() as f64 * i as f64 / 5.0) % self.axes[o].end() as f64;
            self.shape.gap(self.point(x)).abs()
        };
        if (1..5).any(|i| there(i) > 0.05 * radius) {
            return None;
        }
        let width = 0.32 * radius / self.units(at)[k].max(1e-12);
        (0..10).find_map(|i| {
            let want = (width / (1u32 << i) as f64).min(0.25) * BASE as f64;
            let h = 1u32 << (want.max(4.0) as u32).ilog2();
            let size = [0, 1].map(|d| if d == k { 2 * h } else { self.axes[d].end() });
            let mut z = Zone { x: [0; 2], size, at, p, joint: false, valley: None };
            z.x[k] = self.corner(k, ((at[k] / h as f64).round() as i64 - 1) * h as i64, 2 * h);
            self.touches(&z, k).then_some(z)
        })
    }

    /// Whether the surfaces only touch in a belt across axis `k`.
    fn touches(&mut self, z: &Zone, k: usize) -> bool {
        // Cells this long follow the function well with their control values.
        const LONG: u32 = BASE >> 3;
        let (o, h) = (1 - k, z.size[k] / 2);
        let put = |along: u32, across: u32| if k == 0 { [across, along] } else { [along, across] };
        // Derivatives by the length of a cell, from those by its angle.
        let axis = self.axes[k];
        let rate = |size: u32| {
            let d = 0.5 * axis.step * size as f64 / BASE as f64;
            if axis.angle { d / sin_cos(d).0 } else { 1.0 }
        };
        let (_, on) = self.base(k, z.at[k]);
        let base = (z.at[k] / BASE as f64) as u32;
        let base = base.min(self.axes[k].count - 1) << BITS;
        let mut up = 0.0;
        for x in (0..self.axes[o].count * 8).map(|i| i * LONG) {
            // How far the other surface is at the borders, and the function there.
            let mut unit = f64::INFINITY;
            for side in [0, 2 * h] {
                let y = self.axes[k].wrap(z.x[k] + side);
                let mut hits = SmallVec::new();
                self.on_line(k as u8, y, x, x + LONG, &mut hits);
                let there = put(x, y).map(f64::from);
                let f = self.value(there);
                if up == 0.0 {
                    up = f.signum();
                }
                if !hits.is_empty() || f * up <= self.noise {
                    return false;
                }
                unit = unit.min(f.abs() / self.shape.gap(self.point(there)).abs());
            }
            // Across the belt the function is a valley.
            let mut bend = f64::INFINITY;
            for side in [0, h] {
                let net = self.cell(put(x, self.axes[k].wrap(z.x[k] + side)), put(LONG, h));
                let twice = self.slope(&self.slope(&net, k, h), k, h);
                bend = twice.as_flattened().iter().fold(bend, |m, c| m.min(c * up));
            }
            if bend <= 0.0 {
                return false;
            }
            let scale = rate(h) * BASE as f64 / h as f64;
            let bend = bend * scale * scale;
            // From the value and slope on one line along it follows how deep it is.
            let net = self.cell(put(x, base), put(LONG, BASE));
            let low = across(&net, k, on).iter().fold(f64::INFINITY, |m, c| m.min(c * up));
            let slope = across(&self.slope(&net, k, BASE), k, on);
            let slope = rate(BASE) * slope.iter().fold(0.0f64, |m, c| m.max(c.abs()));
            if low - 0.5 * slope * slope / bend < -0.5 * self.tol * unit {
                return false;
            }
        }
        true
    }

    /// The length of a base interval on both axes.
    fn units(&self, at: [f64; 2]) -> [f64; 2] {
        let (su, sv) = self.shape.speeds(self.uv(at), vec2(0.0, 0.0));
        [su * self.axes[0].step, sv * self.axes[1].step]
    }

    /// The control values for a cell of the grid.
    fn cell(&self, x: [u32; 2], size: [u32; 2]) -> Net<N, M> {
        let mut net = self.nets[((x[0] >> BITS) * self.axes[1].count + (x[1] >> BITS)) as usize];
        for k in 0..2 {
            let mut whole = BASE;
            while whole > size[k] {
                let (a, b) = if k == 0 { self.split_u(&net, whole) } else { self.split_v(&net, whole) };
                whole /= 2;
                net = if x[k] & whole == 0 { a } else { b };
            }
        }
        net
    }

    /// The derivative along one axis, by the half angle of a cell of this size.
    fn slope(&self, n: &Net<N, M>, k: usize, size: u32) -> Net<N, M> {
        let c = self.trig[k][Self::level(size)].0;
        let mut out = [[0.0; M]; N];
        // Each pair of neighbours adds to both of its places.
        if k == 0 {
            for i in 0..N - 1 {
                let (up, down) = ((N - 1 - i) as f64, (i + 1) as f64);
                for j in 0..M {
                    out[i][j] += up * (n[i + 1][j] - c * n[i][j]);
                    out[i + 1][j] += down * (c * n[i + 1][j] - n[i][j]);
                }
            }
        } else {
            for (out, n) in out.iter_mut().zip(n) {
                for j in 0..M - 1 {
                    out[j] += (M - 1 - j) as f64 * (n[j + 1] - c * n[j]);
                    out[j + 1] += (j + 1) as f64 * (c * n[j + 1] - n[j]);
                }
            }
        }
        out
    }

    /// What a box around a contact holds.
    fn contact(&self, z: &Zone) -> Contact {
        // It is made of four cells of the grid.
        let half = [z.size[0] / 2, z.size[1] / 2];
        let mut second: SmallVec<[[Net<N, M>; 3]; 4]> = SmallVec::new();
        for i in 0..2 {
            for j in 0..2 {
                let x = [
                    self.axes[0].wrap(z.x[0] + i * half[0]),
                    self.axes[1].wrap(z.x[1] + j * half[1]),
                ];
                let net = self.cell(x, half);
                let (u, v) = (self.slope(&net, 0, half[0]), self.slope(&net, 1, half[1]));
                second.push([
                    self.slope(&u, 0, half[0]),
                    self.slope(&u, 1, half[1]),
                    self.slope(&v, 1, half[1]),
                ]);
            }
        }
        // The second derivative along a direction, over the whole box: its sum,
        // least and largest control value. Derivatives go by the size of a cell.
        let units = self.units(z.at);
        let len = [0, 1].map(|k| units[k] * half[k] as f64 / BASE as f64);
        let over = |a: [f64; 2], b: [f64; 2]| {
            let (a, b) = ([a[0] / len[0], a[1] / len[1]], [b[0] / len[0], b[1] / len[1]]);
            let (mut sum, mut lo, mut hi) = (0.0, f64::INFINITY, f64::NEG_INFINITY);
            for h in &second {
                for i in 0..N {
                    for j in 0..M {
                        let x = a[0] * b[0] * h[0][i][j]
                            + (a[0] * b[1] + a[1] * b[0]) * h[1][i][j]
                            + a[1] * b[1] * h[2][i][j];
                        (sum, lo, hi) = (sum + x, lo.min(x), hi.max(x));
                    }
                }
            }
            (sum, lo, hi)
        };
        // Directions in which the average has no mixed part.
        let (x, y) = ([1.0, 0.0], [0.0, 1.0]);
        let (a, b, c) = (over(x, x).0, over(x, y).0, over(y, y).0);
        let (sn, cs) = sin_cos(0.5 * atan2(2.0 * b, a - c));
        let (mut e, mut g) = ([cs, sn], [-sn, cs]);
        let (mut p, mut q) = (over(e, e), over(g, g));
        if p.0.abs() < q.0.abs() {
            ((e, g), (p, q)) = ((g, e), (q, p));
        }
        let up = if p.0 < 0.0 { -1.0 } else { 1.0 };
        if p.0 < 0.0 {
            // Look at it from the other side.
            let turn = |s: (f64, f64, f64)| (-s.0, -s.2, -s.1);
            (p, q) = (turn(p), turn(q));
        }
        if p.1 <= 0.0 {
            return Contact::Open;
        }
        if q.2 < 0.0 {
            return Contact::Crossing;
        }
        let (_, lo, hi) = over(e, g);
        let mixed = lo.abs().max(hi.abs());
        if q.1 > 0.0 && p.1 * q.1 > mixed * mixed {
            return Contact::Dip;
        }
        let step = |d: [f64; 2]| [0, 1].map(|k| d[k] * BASE as f64 / units[k]);
        Contact::Valley(Valley { e: step(e), g: step(g), up })
    }

    /// The part of a line that is in a zone. The line starts at the place `o`, seen
    /// from the contact, and has the direction `d`.
    fn part(&self, z: &Zone, o: [f64; 2], d: [f64; 2]) -> (f64, f64) {
        let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
        for k in 0..2 {
            let before = z.at[k] - z.x[k] as f64;
            let before = if before < 0.0 { before + self.axes[k].end() as f64 } else { before };
            let (a, b) = ((-before - o[k]) / d[k], (z.size[k] as f64 - before - o[k]) / d[k]);
            (lo, hi) = (lo.max(a.min(b)), hi.min(a.max(b)));
        }
        (lo, hi)
    }

    /// The bottom of a valley at the distance `t` along it: how far it is across,
    /// and the function there, times the sign that makes it a valley.
    fn bottom(&self, z: &Zone, v: &Valley, t: f64) -> (f64, f64) {
        let f = |s: f64| self.value(place(z, v, t, s)) * v.up;
        let (mut a, mut b) = self.part(z, v.g.map(|g| g * t), v.e);
        // One lowest point: narrow it down.
        for _ in 0..40 {
            let (m, n) = (a + (b - a) * 0.382, a + (b - a) * 0.618);
            if f(m) <= f(n) { b = n } else { a = m }
        }
        let s = 0.5 * (a + b);
        (s, f(s))
    }

    /// The number of branches that lead to a contact in a valley, if they do.
    fn arms(&self, z: &Zone, v: &Valley) -> Option<usize> {
        // The sign of the bottom at `t`, or zero where the surfaces are within
        // tolerance there.
        let low = |t: f64| {
            let (s, f) = self.bottom(z, v, t);
            if self.shape.gap(self.point(place(z, v, t, s))).abs() <= self.tol {
                0
            } else if f > 0.0 {
                1
            } else {
                -1
            }
        };
        // How far the box goes along the valley, corners included.
        let corners = [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(i, j)| {
            let x = [z.x[0] as f64 + (i * z.size[0]) as f64, z.x[1] as f64 + (j * z.size[1]) as f64];
            self.seen(z, v, x).0
        });
        // The contact is one place, so on each side of it the bottom is above zero, or
        // two branches come in where it is below. Those can leave the box before its
        // last corner, and what is left of the box there is above zero.
        let mut sum = 0;
        for end in [corners.iter().fold(0.0, |m, t| f64::min(m, *t)), corners.iter().fold(0.0, |m, t| f64::max(m, *t))] {
            const STEPS: i32 = 16;
            let (mut last, mut below) = (0, false);
            for i in 1..=STEPS {
                let s = low(0.999 * end * i as f64 / STEPS as f64);
                if (last == 1 && s < 1) || (last == 0 && below && s < 0) {
                    return None;
                }
                (last, below) = (s, below || s < 0);
            }
            if last == 0 && !below {
                return None;
            }
            sum += if below { 2 } else { 0 };
        }
        Some(sum)
    }

    /// Two branches in a valley meet where its bottom reaches zero. That is the
    /// contact of a cusp, but if the surfaces miss each other a little there, it can
    /// be a long way from it.
    fn to_tip(&self, z: &mut Zone, v: &Valley) {
        if self.shape.gap(z.p).abs() <= 1e-3 * self.tol {
            return;
        }
        let (lo, hi) = self.part(z, [0.0; 2], v.g);
        let bottom = |t: f64| self.bottom(z, v, t).1;
        let (lo, hi) = (0.99 * lo, 0.99 * hi);
        let (a, b) = (bottom(lo), bottom(hi));
        if (a < 0.0) == (b < 0.0) {
            return;
        }
        let t = find_root(bottom, lo, a, hi, b);
        let at = place(z, v, t, self.bottom(z, v, t).0);
        let at = [0, 1].map(|k| {
            let end = self.axes[k].end() as f64;
            if self.axes[k].periodic { at[k].rem_euclid(end) } else { at[k] }
        });
        (z.at, z.p) = (at, self.point(at));
    }

    /// A place seen from a contact: how far it is along the valley and across it.
    fn seen(&self, z: &Zone, v: &Valley, x: [f64; 2]) -> (f64, f64) {
        let d = [0, 1].map(|k| {
            let end = self.axes[k].end() as f64;
            let d = x[k] - z.at[k];
            if self.axes[k].periodic { d - (d / end).round() * end } else { d }
        });
        let det = v.g[0] * v.e[1] - v.g[1] * v.e[0];
        ((d[0] * v.e[1] - d[1] * v.e[0]) / det, (v.g[0] * d[1] - v.g[1] * d[0]) / det)
    }

    /// Points on a branch from the border of a zone to the contact in it.
    fn lead(&self, z: &Zone, from: [f64; 2]) -> Vec<Point> {
        let mut out = Vec::new();
        let Some(v) = &z.valley else { return out };
        let (t, s) = self.seen(z, v, from);
        // Whether it is on the far side of the valley. The function is zero there and
        // rises away from the bottom.
        let f = |s: f64| self.value(place(z, v, t, s)) * v.up;
        let h = 1e-3 * t.abs();
        let side = f(s + h) > f(s - h);
        let mut t = 0.8 * t;
        for _ in 0..60 {
            let (low, f) = self.bottom(z, v, t);
            // The last step to the contact stays well within tolerance.
            let gap = self.shape.gap(self.point(place(z, v, t, low))).abs();
            if f >= 0.0 || gap <= 0.1 * self.tol {
                break;
            }
            let (a, b) = self.part(z, v.g.map(|g| g * t), v.e);
            let end = if side { b } else { a };
            let f = |s: f64| self.value(place(z, v, t, s)) * v.up;
            if f(end) <= 0.0 {
                break;
            }
            let s = find_root(f, low, f(low), end, f(end));
            out.push(self.point(place(z, v, t, s)));
            t *= 0.8;
        }
        out
    }

    /// Where a box of a given size starts, moved into the domain.
    fn corner(&self, k: usize, x: i64, size: u32) -> u32 {
        let end = self.axes[k].end() as i64;
        (if self.axes[k].periodic { x.rem_euclid(end) } else { x.clamp(0, end - size as i64) }) as u32
    }

    /// Knots on the border of a zone.
    fn border(&mut self, z: &Zone) -> Result<SmallVec<[u32; 8]>, Failed> {
        let mut out = SmallVec::new();
        for axis in 0..2 {
            let other = 1 - axis;
            for side in [0, z.size[axis]] {
                let x = self.axes[axis].wrap(z.x[axis] + side);
                let (mut from, mut left) = (z.x[other], z.size[other]);
                while left > 0 {
                    let part = left.min(BASE - (from & (BASE - 1)));
                    self.on_line(axis as u8, x, from, from + part, &mut out);
                    from = self.axes[other].wrap(from + part);
                    left -= part;
                }
            }
        }
        if out.len() % 2 == 1 { Err(Failed::Stuck) } else { Ok(out) }
    }

    /// Knots on the line where axis `axis` is `x`, between `a` and `b` on the
    /// other one, which must lie in one base interval.
    fn on_line(&mut self, axis: u8, x: u32, a: u32, b: u32, out: &mut SmallVec<[u32; 8]>) {
        let seg = a >> BITS;
        let key = (axis, x, seg);
        if !self.lines.contains_key(&key) {
            let ids = self.solve(axis, x, seg);
            self.lines.insert(key, ids);
        }
        for &id in &self.lines[&key] {
            let y = self.knots[id as usize].x[1 - axis as usize];
            if y >= a as f64 && y < b as f64 {
                out.push(id);
            }
        }
    }

    fn solve(&mut self, axis: u8, x: u32, seg: u32) -> SmallVec<[u32; 4]> {
        let k = axis as usize;
        let start = seg << BITS;
        let mut roots: SmallVec<[f64; 8]> = SmallVec::new();
        let mut emit = |s: f64| roots.push(s);
        if k == 0 {
            bernstein_roots(&self.along_v(x as f64, seg), &mut emit);
        } else {
            bernstein_roots(&self.along_u(x as f64, seg), &mut emit);
        }
        roots
            .into_iter()
            .map(|s| {
                let y = start as f64 + self.axes[1 - k].at_ratio(s) * BASE as f64;
                let y = y.clamp(start as f64, (start + BASE) as f64 - 1e-6);
                let id = self.knots.len() as u32;
                let x = if k == 0 { [x as f64, y] } else { [y, x as f64] };
                self.knots.push(Knot { x, links: SmallVec::new() });
                id
            })
            .collect()
    }

    fn base(&self, k: usize, x: f64) -> (u32, (f64, f64)) {
        let i = ((x / BASE as f64) as u32).min(self.axes[k].count - 1);
        (i, self.axes[k].weights(x / BASE as f64 - i as f64))
    }

    /// Control values along `v` in base interval `j` where `u` is at `x`.
    fn along_v(&self, x: f64, j: u32) -> [f64; M] {
        let (i, (a, b)) = self.base(0, x);
        let mut w = self.nets[(i * self.axes[1].count + j) as usize];
        for r in 1..N {
            for i in 0..N - r {
                for j in 0..M {
                    w[i][j] = w[i][j] * a + w[i + 1][j] * b;
                }
            }
        }
        w[0]
    }

    fn along_u(&self, y: f64, i: u32) -> [f64; N] {
        let (j, (a, b)) = self.base(1, y);
        let net = &self.nets[(i * self.axes[1].count + j) as usize];
        std::array::from_fn(|i| {
            let mut w = net[i];
            for r in 1..M {
                for j in 0..M - r {
                    w[j] = w[j] * a + w[j + 1] * b;
                }
            }
            w[0]
        })
    }

    /// Links the knots of a cell in which the zero set is a graph over `axis`.
    fn graph(&mut self, c: &Cell<N, M>, axis: usize, cell: u32) -> Result<(), Failed> {
        let mut ids: SmallVec<[u32; 8]> = SmallVec::new();
        for k in 0..2 {
            for side in [0, c.size[k]] {
                // The control values along an edge show most empty ones.
                let row = |i: usize| match (k, side) {
                    (0, 0) => (i < M).then(|| c.net[0][i]),
                    (0, _) => (i < M).then(|| c.net[N - 1][i]),
                    (_, 0) => (i < N).then(|| c.net[i][0]),
                    _ => (i < N).then(|| c.net[i][M - 1]),
                };
                let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                for v in (0..).map_while(row) {
                    (lo, hi) = (lo.min(v), hi.max(v));
                }
                if lo > self.noise || hi < -self.noise {
                    continue;
                }
                let x = self.axes[k].wrap(c.x[k] + side);
                let o = 1 - k;
                self.on_line(k as u8, x, c.x[o], c.x[o] + c.size[o], &mut ids);
            }
        }
        if ids.len() % 2 == 1 {
            return Err(Failed::Stuck);
        }
        let from = c.x[axis] as f64;
        let end = self.axes[axis].end() as f64;
        let place = |id: u32| {
            let d = self.knots[id as usize].x[axis] - from;
            // The far side of the last cell is the start of the first.
            if d < 0.0 { d + end } else { d }
        };
        ids.sort_unstable_by(|&a, &b| place(a).total_cmp(&place(b)));
        let o = 1 - axis;
        let range = (c.x[o], c.x[o] + c.size[o]);
        for w in ids.chunks(2) {
            for (a, b) in [(w[0], w[1]), (w[1], w[0])] {
                self.knots[a as usize].links.push(Link { to: b, axis: axis as u8, range, cell });
            }
        }
        Ok(())
    }

    fn curves(&mut self) -> Option<Traced> {
        let mut out = Traced { lines: Vec::new(), crossings: SmallVec::new(), pins: Vec::new() };
        if let Some(i) = self.pinned {
            let at = self.knots.iter().filter(|k| k.x[0] == (i << BITS) as f64);
            self.pins = at.map(|k| (self.point(k.x), self.way(k.x))).collect();
        }
        for (k, z) in self.zones.iter().enumerate() {
            // Rounding can hide which kind of a place it is, but not how many
            // branches lead there.
            let to = ZONE | k as u32;
            let links = || self.knots.iter().flat_map(|k| &k.links).filter(|l| l.to == to).count();
            if (z.joint || links() > 2) && self.shape.wanted(z.p, 0.0) {
                out.crossings.push(z.p);
            }
        }
        if self.knots.iter().any(|k| k.links.len() > 2) {
            return None;
        }
        let n = self.knots.len();
        let mut done = vec![false; n];
        let ends = |k: &Knot| k.links.len() == 1 || k.links.iter().any(|l| l.to & ZONE != 0);
        for pass in 0..2 {
            for i in 0..n {
                if done[i] || self.knots[i].links.is_empty() || (pass == 0 && !ends(&self.knots[i])) {
                    continue;
                }
                let mut pts = vec![];
                let mut at = i as u32;
                let first = &self.knots[i].links;
                // Set out away from the end.
                let mut via = if pass == 0 && first.len() == 2 && first[1].to & ZONE != 0 { 0 } else { first.len() - 1 };
                if pass == 0 && first.len() == 2 {
                    let z = &self.zones[(first[1 - via].to & !ZONE) as usize];
                    pts.push(z.p);
                    pts.extend(self.lead(z, self.knots[i].x).into_iter().rev());
                }
                pts.push(self.point(self.knots[i].x));
                // All of a curve is, or nothing of it.
                let real = self.shape.real(pts[pts.len() - 1]);
                let closed = loop {
                    done[at as usize] = true;
                    let l = self.knots[at as usize].links[via];
                    if l.to & ZONE != 0 {
                        let z = &self.zones[(l.to & !ZONE) as usize];
                        pts.extend(self.lead(z, self.knots[at as usize].x));
                        pts.push(z.p);
                        break false;
                    }
                    if real {
                        self.fill(at, &l, &mut pts);
                    }
                    pts.push(self.point(self.knots[l.to as usize].x));
                    if l.to == i as u32 {
                        break true;
                    }
                    let next = &self.knots[l.to as usize].links;
                    if next.len() == 1 {
                        done[l.to as usize] = true;
                        break false;
                    }
                    // Go on through the link that did not lead here.
                    via = usize::from(next[0].cell == l.cell);
                    at = l.to;
                };
                if real {
                    out.lines.push(Line { points: pts, closed });
                }
            }
        }
        for l in &mut out.lines {
            self.thin(l);
        }
        out.lines.retain(|l| l.points.len() >= 2);
        out.pins = self.pins.drain(..).map(|p| p.0).collect();
        Some(out)
    }

    /// Adds points between two linked knots until the curve turns little from
    /// one to the next.
    fn fill(&self, a: u32, l: &Link, pts: &mut Vec<Point>) {
        let k = l.axis as usize;
        let (x0, mut x1) = (self.knots[a as usize].x, self.knots[l.to as usize].x);
        // Two ends of a link are at most a base interval apart.
        let end = self.axes[k].end() as f64;
        if self.axes[k].periodic && (x1[k] - x0[k]).abs() > 0.5 * end {
            x1[k] += if x1[k] > x0[k] { -end } else { end };
        }
        let (p, q) = (self.point(x0), self.point(x1));
        self.refine(l, (x0[k], self.look(p)), (x1[k], self.look(q)), 0, pts);
    }

    fn refine(&self, l: &Link, a: (f64, Place), b: (f64, Place), depth: u32, pts: &mut Vec<Point>) {
        let e = b.1.p - a.1.p;
        let len = e.norm();
        if depth > 12 || len < 1e-6 {
            return;
        }
        // The chord may stand at up to 0.13 radian from the curve.
        let ok = |a: &Place| a.d.cross(e).norm() <= 0.13 * a.d.dot(e).abs();
        let at = |k: f64| {
            let x = a.0 + k * (b.0 - a.0);
            (x, self.look(self.point(self.solve_at(l, x))))
        };
        if ok(&a.1) && ok(&b.1) && !a.1.hides(&b.1, self.shape.sides()) {
            return;
        }
        let m = at(0.5);
        self.refine(l, a, m, depth + 1, pts);
        pts.push(m.1.p);
        self.refine(l, m, b, depth + 1, pts);
    }

    /// The point of a branch where the parameter it is a graph over is `x`.
    fn solve_at(&self, l: &Link, x: f64) -> [f64; 2] {
        let k = l.axis as usize;
        let end = self.axes[k].end() as f64;
        let x = if x < 0.0 { x + end } else if x >= end { x - end } else { x };
        let seg = l.range.0 >> BITS;
        let start = (seg << BITS) as f64;
        let o = &self.axes[1 - k];
        let ratio = |y: u32| o.ratio_at((y as f64 - start) / BASE as f64);
        let (s0, s1) = (ratio(l.range.0), ratio(l.range.1));
        let s = if k == 0 {
            root_between(&self.along_v(x, seg), s0, s1)
        } else {
            root_between(&self.along_u(x, seg), s0, s1)
        };
        let y = start + o.at_ratio(s) * BASE as f64;
        if k == 0 { [x, y] } else { [y, x] }
    }

    fn look(&self, p: Point) -> Place {
        let mut at = Place::new(p, self.shape.along(p), self.shape.curvature(p));
        if let Some(x) = self.pins.iter().find(|x| x.0 == p) {
            at.d = x.1.unit();
        }
        at
    }

    /// The function itself at any place of the domain.
    fn value(&self, x: [f64; 2]) -> f64 {
        let x: [f64; 2] = std::array::from_fn(|k| {
            let end = self.axes[k].end() as f64;
            if self.axes[k].periodic { x[k].rem_euclid(end) } else { x[k].clamp(0.0, end) }
        });
        let (j, (a, b)) = self.base(1, x[1]);
        let mut w = self.along_v(x[0], j);
        for r in 1..M {
            for j in 0..M - r {
                w[j] = w[j] * a + w[j + 1] * b;
            }
        }
        w[0]
    }

    /// Direction of the zero set at a place, from differences of the function.
    fn way(&self, x: [f64; 2]) -> Vec3 {
        const H: f64 = 1e-4 * BASE as f64;
        let du = self.value([x[0] + H, x[1]]) - self.value([x[0] - H, x[1]]);
        let dv = self.value([x[0], x[1] + H]) - self.value([x[0], x[1] - H]);
        let k = H / (du * du + dv * dv).sqrt().max(1e-300);
        self.point([x[0] + dv * k, x[1] - du * k]) - self.point([x[0] - dv * k, x[1] + du * k])
    }

    /// Drops points where the curve turns little, keeping the spacing even.
    fn thin(&self, l: &mut Line) {
        let n = l.points.len();
        let pts = &l.points;
        let at: Vec<Place> = pts.iter().map(|&p| self.look(p)).collect();
        let dir: Vec<Option<Vec3>> =
            at.iter().map(|x| Some(x.d).filter(|d| *d != Vec3::ZERO && self.regular(x.p))).collect();
        let mut keep: Vec<Point> = vec![pts[0]];
        let mut last = 0;
        for i in 1..n - 1 {
            // Drop point `i` when the step past it is still a small turn.
            let (p, q) = (pts[last], pts[i + 1]);
            let e = q - p;
            let turn = |d: Option<Vec3>| d.map_or(0.0, |d| d.cross(e).norm() / e.norm().max(1e-300));
            let small = match (dir[last], dir[i + 1]) {
                (Some(a), Some(b)) => a.cross(b).norm() < 0.26 && a.dot(b).abs() > 0.9,
                _ => pts[i].dist(p) < 1e-7 || pts[i].dist(q) < 1e-7,
            };
            let tight = pts[i].dist(p) < 1e-7;
            if self.pins.iter().any(|x| x.0 == pts[i]) {
                keep.push(pts[i]);
                last = i;
                continue;
            }
            let (a, b) = (&at[last], &at[i + 1]);
            let hides = || a.hides(b, self.shape.sides());
            if tight || (small && turn(dir[last]) < 0.15 && turn(dir[i + 1]) < 0.15 && !hides()) {
                continue;
            }
            keep.push(pts[i]);
            last = i;
        }
        let end = pts[n - 1];
        while keep.len() > 1 && keep[keep.len() - 1].dist(end) < 1e-7 {
            keep.pop();
        }
        keep.push(end);
        // A closed curve needs a few points to be one.
        if l.closed && keep.len() < 5 {
            let step = (n - 1) as f64 / 4.0;
            keep = (0..=4).map(|i| pts[((i as f64 * step) as usize).min(n - 1)]).collect();
            keep.dedup_by(|a, b| a.dist(*b) < 1e-12);
        }
        l.points = keep;
    }

    /// Whether the direction of the curve at `p` can be trusted.
    fn regular(&self, p: Point) -> bool {
        self.zones.iter().all(|z| z.p != p)
    }
}

/// The place at the distances `t` along a valley and `s` across it from the
/// contact.
fn place(z: &Zone, v: &Valley, t: f64, s: f64) -> [f64; 2] {
    [0, 1].map(|k| z.at[k] + v.g[k] * t + v.e[k] * s)
}

/// The control values on the line across a net where axis `k` has these weights.
fn across<const N: usize, const M: usize>(
    net: &Net<N, M>,
    k: usize,
    (a, b): (f64, f64),
) -> SmallVec<[f64; 8]> {
    let (n, m) = if k == 0 { (N, M) } else { (M, N) };
    (0..m)
        .map(|j| {
            let mut w: SmallVec<[f64; 8]> =
                (0..n).map(|i| if k == 0 { net[i][j] } else { net[j][i] }).collect();
            for r in 1..n {
                for i in 0..n - r {
                    w[i] = w[i] * a + w[i + 1] * b;
                }
            }
            w[0]
        })
        .collect()
}

/// The root of a monotone polynomial in Bernstein form between `a` and `b`.
fn root_between(c: &[f64], a: f64, b: f64) -> f64 {
    let n = c.len() - 1;
    let f = |x: f64| {
        let s = 1.0 - x;
        let (mut acc, mut binom, mut xp) = (c[0] * s, 1.0, 1.0);
        for i in 1..n {
            binom = binom * (n - i + 1) as f64 / i as f64;
            xp *= x;
            acc = (acc + binom * xp * c[i]) * s;
        }
        acc + xp * x * c[n]
    };
    let (fa, fb) = (f(a), f(b));
    if (fa > 0.0) == (fb > 0.0) {
        return if fa.abs() < fb.abs() { a } else { b };
    }
    find_root(f, a, fa, b, fb)
}
