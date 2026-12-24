//! A NURBS surface prepared for finding where another surface meets it.
//!
//! Every patch keeps its control points relative to a nearby origin, and
//! bounds on its second derivatives. With those bounds a single evaluation in
//! the middle of a cell says how far the rest of the cell can lie from the
//! tangent plane there and how far its normals can turn. So cells cost no
//! memory and no control points of their own.

use crate::geom::nurbs::basis::{self, bernstein, weigh};
use crate::geom::nurbs::{Hom, MAX_DEGREE, NurbsSurface, SurfaceD2};
use crate::math::{Point, Vec3};
use smallvec::SmallVec;

/// Bounds on the second derivatives `uu`, `uv` and `vv` over a patch, with
/// positions in the patch from 0 to 1 as parameters.
#[derive(Clone, Copy, Debug, Default)]
struct Bend {
    /// Lengths of the derivatives.
    all: [f64; 3],
    /// Their parts along the normal in the middle of the patch. This is what
    /// makes a surface curved. The rest only moves points around within it.
    up: [f64; 3],
}

/// An edge drawn together to a point, as at the pole of a sphere.
///
/// The derivative along the edge fades towards such a pole and its direction
/// gets lost. But the surface less the pole is the distance from the edge times
/// another patch, whose derivative has the same direction and does not fade.
#[derive(Clone, Debug)]
pub struct Pole {
    /// The direction that has no effect at the pole: 0 for `u`.
    pub axis: usize,
    /// The pole is at the end of the other direction, not at the start.
    pub far: bool,
    net: Vec<Hom>,
    bend: Bend,
    pub point: Point,
}

#[derive(Clone, Debug)]
pub struct Patch {
    /// Indices in `u` and `v`.
    pub at: [usize; 2],
    /// Parameters at the positions 0 and 1 in `u` and in `v`.
    pub range: [(f64, f64); 2],
    degree: [usize; 2],
    net: Vec<Hom>,
    rational: bool,
    /// The normal in the middle.
    up: Vec3,
    bend: Bend,
    poles: SmallVec<[Pole; 1]>,
    /// Lengths of the first derivatives in the middle.
    pub size: [f64; 2],
}

impl Patch {
    fn fade(
        &self,
        mut bend: [f64; 3],
        of: impl Fn(&Bend) -> &[f64; 3],
        mid: [f64; 2],
        half: [f64; 2],
    ) -> [f64; 3] {
        for e in &self.poles {
            let c = 1 - e.axis;
            let from = if e.far { 1.0 - mid[c] } else { mid[c] };
            let k = 2 * e.axis;
            bend[k] = bend[k].min(of(&e.bend)[k] * (from + half[c]));
        }
        bend
    }
}

/// What is known about a surface over a small box of its parameters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cell {
    pub patch: u32,
    /// Middle and half sides, in positions from 0 to 1 in the patch.
    pub mid: [f64; 2],
    pub half: [f64; 2],
    /// The point in the middle.
    pub p: Point,
    /// First derivatives times the half sides. The surface stays close to the
    /// parallelogram `p ± d[0] ± d[1]`.
    pub d: [Vec3; 2],
    /// Distance from that parallelogram, in any direction and along `n`.
    pub off: f64,
    pub off_n: f64,
    /// The same as `d`, except next to a pole, where only the directions are
    /// right.
    pub way: [Vec3; 2],
    pub len: [f64; 2],
    /// How much `way` changes within the cell, in all and along `n`.
    pub turn: [f64; 2],
    pub turn_n: [f64; 2],
    /// Unit normal in the middle.
    pub n: Vec3,
    /// Bound on the tangent of the angle between `n` and the other normals of
    /// the cell. Infinite when nothing is known.
    pub tilt: f64,
}

impl Cell {
    pub fn lo(&self, k: usize) -> f64 {
        self.mid[k] - self.half[k]
    }
    pub fn hi(&self, k: usize) -> f64 {
        self.mid[k] + self.half[k]
    }
    /// Whether the cell goes up to a pole of its patch.
    pub fn reaches(&self, p: &Pole) -> bool {
        let k = 1 - p.axis;
        if p.far { self.hi(k) > 1.0 - 1e-9 } else { self.lo(k) < 1e-9 }
    }
    /// Radius of a ball around the middle that holds the cell.
    pub fn radius(&self) -> f64 {
        self.d[0].norm() + self.d[1].norm() + self.off
    }
    /// Distance from the parallelogram along the unit vector `d`.
    #[inline(always)]
    pub fn off_along(&self, d: Vec3) -> f64 {
        let c = self.n.dot(d);
        c.abs() * self.off_n + (1.0 - c * c).max(0.0).sqrt() * self.off
    }
}

/// A curve on a patch along which one parameter is constant.
pub struct Thread {
    net: SmallVec<[Hom; 6]>,
    rational: bool,
    /// The second derivative is a mean of these.
    bends: SmallVec<[Vec3; 4]>,
    /// Bound on its length.
    pub bend: f64,
    /// Rough length, zero for a pole.
    pub length: f64,
}

impl Thread {
    #[inline(never)]
    pub fn d1(&self, t: f64) -> (Point, Vec3) {
        let [h, d] = basis::curve::<2>(self.net.len() - 1, &self.net, t);
        if !self.rational {
            return (xyz(&h), xyz(&d));
        }
        let w = 1.0 / h[3];
        let p = xyz(&h) * w;
        (p, (xyz(&d) - p * d[3]) * w)
    }

    /// Bound on the part of the second derivative along `n`.
    pub fn bend_along(&self, n: Vec3) -> f64 {
        self.bends.iter().fold(0.0, |a, d| a.max(d.dot(n).abs()))
    }
}

pub struct Side<'a> {
    pub s: &'a NurbsSurface,
    origin: Point,
    /// Points closer than this are the same.
    tiny: f64,
    pub spans: [usize; 2],
    pub closed: [bool; 2],
    /// How far the domain is stretched, as a parameter, at the start and the
    /// end of `u` and of `v`.
    stretch: [[f64; 2]; 2],
    /// Where each patch is in `patches`.
    index: Vec<u32>,
    pub patches: Vec<Patch>,
}

#[inline(always)]
fn xyz(h: &Hom) -> Vec3 {
    Vec3::new(h[0], h[1], h[2])
}

fn point(h: &Hom) -> Point {
    xyz(h) * (1.0 / h[3])
}

fn mix(a: &Hom, b: &Hom, t: f64) -> Hom {
    let s = 1.0 - t;
    std::array::from_fn(|k| a[k] * s + b[k] * t)
}

/// Point and derivatives by the position in a patch. One copy for all callers,
/// because the code for every degree is large.
#[inline(never)]
fn first(net: &[Hom], degree: [usize; 2], rational: bool, x: f64, y: f64) -> (Point, Vec3, Vec3) {
    let [h, hu, hv] = basis::surface::<2, 3>(degree[0], degree[1], net, x, y);
    if !rational {
        return (xyz(&h), xyz(&hu), xyz(&hv));
    }
    let w = 1.0 / h[3];
    let p = xyz(&h) * w;
    (p, (xyz(&hu) - p * hu[3]) * w, (xyz(&hv) - p * hv[3]) * w)
}

/// Bounds on the second derivatives of a net with the `u` index fastest.
fn bends(net: &[Hom], degree: [usize; 2], rational: bool, up: Vec3) -> Bend {
    let mut out = Bend::default();
    second_derivatives(net, degree, rational, |k, d| {
        out.all[k] = out.all[k].max(d.norm2());
        out.up[k] = out.up[k].max(d.dot(up).abs());
    });
    out.all = out.all.map(f64::sqrt);
    out
}

/// Calls `f` with vectors whose convex hull holds the second derivatives `uu`
/// (0), `uv` (1) and `vv` (2) all over the patch.
fn second_derivatives(
    net: &[Hom],
    [p, q]: [usize; 2],
    rational: bool,
    mut f: impl FnMut(usize, Vec3),
) {
    let m = p + 1;
    let (fp, fq) = (p as f64, q as f64);
    if !rational {
        let at = |k: usize| xyz(&net[k]);
        for k in 0..net.len() {
            let (i, j) = (k % m, k / m);
            if i + 2 <= p {
                f(0, ((at(k + 2) - at(k + 1)) - (at(k + 1) - at(k))) * (fp * (fp - 1.0)));
            }
            if i < p && j < q {
                f(1, ((at(k + m + 1) - at(k + m)) - (at(k + 1) - at(k))) * (fp * fq));
            }
            if j + 2 <= q {
                let d = (at(k + 2 * m) - at(k + m)) - (at(k + m) - at(k));
                f(2, d * (fq * (fq - 1.0)));
            }
        }
        return;
    }
    // With H = (X, w) the point is X / w. Its derivative is A / w^2 with
    // A = Xu w - X wu, and the second one is (Au w - 2 A wu) / w^3. All of these
    // are polynomials, so the coefficients of the last one and those of w^3
    // give a bound without any loss from adding up parts.
    let h = Scaled::new([p, q], net);
    let w = h.map(|h| h[3]);
    let cube = w.times(&w).times(&w);
    let x = h.map(xyz);
    for axis in 0..2 {
        if h.degree[axis] == 0 {
            continue;
        }
        let dw = w.derivative(axis);
        let first = w.times(&x.derivative(axis)).minus(&dw.times(&x), 1.0);
        for other in axis..2 {
            if h.degree[other] == 0 {
                continue;
            }
            let bend = w.times(&first.derivative(other));
            let n = bend.minus(&w.derivative(other).times(&first), 2.0).raise(cube.degree);
            n.c.iter().zip(&cube.c).for_each(|(n, w)| f(axis + other, *n / *w));
        }
    }
}

/// A polynomial patch by its control points times the binomial numbers that go
/// with them. In this form a product is a plain convolution.
struct Scaled<T> {
    degree: [usize; 2],
    c: SmallVec<[T; 16]>,
}

/// The binomial numbers of degree `n`.
fn binomials(n: usize) -> SmallVec<[f64; 16]> {
    let mut out = SmallVec::from_elem(1.0, n + 1);
    for i in 1..n {
        out[i] = out[i - 1] * (n + 1 - i) as f64 / i as f64;
    }
    out
}

impl Scaled<Hom> {
    fn new(degree: [usize; 2], net: &[Hom]) -> Self {
        let (a, b) = (binomials(degree[0]), binomials(degree[1]));
        let m = degree[0] + 1;
        let c = net.iter().enumerate().map(|(k, h)| h.map(|x| x * a[k % m] * b[k / m])).collect();
        Scaled { degree, c }
    }
}

impl<T: Copy> Scaled<T> {
    fn map<R>(&self, f: impl Fn(&T) -> R) -> Scaled<R> {
        Scaled { degree: self.degree, c: self.c.iter().map(f).collect() }
    }
}

impl<T> Scaled<T>
where
    T: Copy + Default + std::ops::Add<Output = T> + std::ops::Sub<Output = T>,
    T: std::ops::Mul<f64, Output = T>,
{
    fn derivative(&self, axis: usize) -> Self {
        let mut degree = self.degree;
        degree[axis] -= 1;
        let (m, step) = (self.degree[0] + 1, if axis == 0 { 1 } else { self.degree[0] + 1 });
        let mut c = SmallVec::new();
        for j in 0..=degree[1] {
            for i in 0..=degree[0] {
                let k = if axis == 0 { i } else { j };
                let at = j * m + i;
                let next = self.c[at + step] * (k + 1) as f64;
                c.push(next - self.c[at] * (self.degree[axis] - k) as f64);
            }
        }
        Scaled { degree, c }
    }
    fn minus(mut self, o: &Self, k: f64) -> Self {
        self.c.iter_mut().zip(&o.c).for_each(|(a, b)| *a = *a - *b * k);
        self
    }
    /// The same polynomial with a higher degree.
    fn raise(self, degree: [usize; 2]) -> Self {
        let up = [degree[0] - self.degree[0], degree[1] - self.degree[1]];
        if up == [0, 0] {
            return self;
        }
        let (a, b) = (binomials(up[0]), binomials(up[1]));
        let c = b.iter().flat_map(|b| a.iter().map(move |a| a * b)).collect();
        Scaled { degree: up, c }.times(&self)
    }
}

impl Scaled<f64> {
    fn times<T>(&self, o: &Scaled<T>) -> Scaled<T>
    where
        T: Copy + Default + std::ops::Add<Output = T> + std::ops::Mul<f64, Output = T>,
    {
        let degree = [0, 1].map(|k: usize| self.degree[k] + o.degree[k]);
        let m = degree[0] + 1;
        let mut c = SmallVec::from_elem(T::default(), m * (degree[1] + 1));
        let (ma, mb) = (self.degree[0] + 1, o.degree[0] + 1);
        for (i, &a) in self.c.iter().enumerate() {
            for (row, line) in o.c.chunks_exact(mb).enumerate() {
                let at = (i / ma + row) * m + i % ma;
                for (c, &b) in c[at..at + mb].iter_mut().zip(line) {
                    *c = *c + b * a;
                }
            }
        }
        Scaled { degree, c }
    }
}

/// Moves the start of a net, or its end, along `axis` to the position `t` just
/// outside it.
fn reach_out(net: &mut [Hom], degree: [usize; 2], axis: usize, end: bool, t: f64) {
    let m = degree[0] + 1;
    let (n, stride, lines, step) =
        if axis == 0 { (degree[0], 1, degree[1] + 1, m) } else { (degree[1], m, m, 1) };
    for l in 0..lines {
        let at = |i: usize| l * step + i * stride;
        for k in 1..=n {
            if end {
                for i in (k..=n).rev() {
                    net[at(i)] = mix(&net[at(i - 1)], &net[at(i)], t);
                }
            } else {
                for i in 0..=n - k {
                    net[at(i)] = mix(&net[at(i)], &net[at(i + 1)], t);
                }
            }
        }
    }
}

impl<'a> Side<'a> {
    /// Open edges are moved outwards by about `margin`, so that surfaces that
    /// meet exactly along their edges cross.
    pub fn new(s: &'a NurbsSurface, origin: Point, margin: f64, tiny: f64) -> Self {
        let (u, v) = s.breaks();
        let spans = [u.len() - 1, v.len() - 1];
        let mut side = Side {
            s,
            origin,
            tiny,
            spans,
            closed: [s.closed_u(), s.closed_v()],
            stretch: [[0.0; 2]; 2],
            index: vec![u32::MAX; spans[0] * spans[1]],
            patches: Vec::new(),
        };
        for axis in 0..2 {
            if side.closed[axis] {
                continue;
            }
            for end in [false, true] {
                side.stretch[axis][end as usize] = side.room(axis, end, margin);
            }
        }
        side
    }

    /// The change of the parameter that moves an open edge by `margin`, or zero
    /// for an edge drawn together to a point.
    fn room(&self, axis: usize, end: bool, margin: f64) -> f64 {
        let (p, q) = self.s.degrees();
        let m = p + 1;
        let fixed = if end { self.spans[axis] - 1 } else { 0 };
        let (mut slow, mut fast, mut long) = (f64::INFINITY, 0.0f64, 0.0f64);
        let mut span = 0.0;
        for k in 0..self.spans[1 - axis] {
            let patch = if axis == 0 { self.s.patch(fixed, k) } else { self.s.patch(k, fixed) };
            let (n, l, stride, step) = if axis == 0 { (p, q, 1, m) } else { (q, p, m, 1) };
            let at = |i: usize, j: usize| point(&patch.points[i * stride + j * step]);
            let (e, i) = if end { (n, n - 1) } else { (0, 1) };
            for j in 0..=l {
                let d = at(i, j).dist(at(e, j));
                slow = slow.min(d);
                fast = fast.max(d);
                long = long.max(at(e, j).dist(at(e, 0)));
            }
            let r = if axis == 0 { patch.u } else { patch.v };
            span = (r.1 - r.0) / n as f64;
        }
        if long <= self.tiny || fast <= self.tiny {
            return 0.0;
        }
        span * (margin / slow.max(0.02 * fast)).min(1e-6)
    }

    pub fn origin(&self) -> Point {
        self.origin
    }

    /// Parameters at the two ends of span `i`, with the stretch.
    fn range(&self, axis: usize, i: usize) -> (f64, f64) {
        let breaks = if axis == 0 { self.s.breaks().0 } else { self.s.breaks().1 };
        let (mut a, mut b) = (breaks[i], breaks[i + 1]);
        if i == 0 {
            a -= self.stretch[axis][0];
        }
        if i + 1 == self.spans[axis] {
            b += self.stretch[axis][1];
        }
        (a, b)
    }

    /// The parameter itself, without the stretch.
    pub fn domain(&self, axis: usize) -> (f64, f64) {
        if axis == 0 { self.s.domain().0 } else { self.s.domain().1 }
    }

    /// The span that holds a parameter and the position in it. `None` outside
    /// the stretched domain of an open direction.
    pub fn place(&self, axis: usize, t: f64) -> Option<(usize, f64)> {
        let breaks = if axis == 0 { self.s.breaks().0 } else { self.s.breaks().1 };
        let n = self.spans[axis];
        let (lo, hi) = (breaks[0], breaks[n]);
        let mut t = t;
        if self.closed[axis] {
            t -= ((t - lo) / (hi - lo)).floor() * (hi - lo);
        } else if t < lo - self.stretch[axis][0] || t > hi + self.stretch[axis][1] {
            return None;
        }
        let i = breaks.partition_point(|&b| b <= t).clamp(1, n) - 1;
        let (a, b) = self.range(axis, i);
        Some((i, ((t - a) / (b - a)).clamp(0.0, 1.0)))
    }

    /// Whether the number of the position `x` along `axis` is a border of the
    /// domain.
    pub fn is_border(&self, axis: usize, x: f64) -> bool {
        !self.closed[axis] && (x == 0.0 || x == self.spans[axis] as f64)
    }

    /// Prepares patch `(i, j)` and returns its number.
    pub fn patch(&mut self, i: usize, j: usize) -> u32 {
        let k = i + j * self.spans[0];
        if self.index[k] == u32::MAX {
            self.index[k] = self.patches.len() as u32;
            let patch = self.prepare(i, j);
            self.patches.push(patch);
        }
        self.index[k]
    }

    fn prepare(&self, i: usize, j: usize) -> Patch {
        let raw = self.s.patch(i, j);
        let degree = [raw.degree.0, raw.degree.1];
        let o = self.origin;
        let mut net: Vec<Hom> = raw
            .points
            .iter()
            .map(|h| [h[0] - o.x * h[3], h[1] - o.y * h[3], h[2] - o.z * h[3], h[3]])
            .collect();
        let rational = self.s.is_rational();
        let at = [i, j];
        for axis in 0..2 {
            let breaks = if axis == 0 { raw.u } else { raw.v };
            let len = breaks.1 - breaks.0;
            let [before, after] = self.stretch[axis];
            let mut grown = len;
            if at[axis] == 0 && before > 0.0 {
                reach_out(&mut net, degree, axis, false, -before / len);
                grown += before;
            }
            if at[axis] + 1 == self.spans[axis] && after > 0.0 {
                reach_out(&mut net, degree, axis, true, 1.0 + after / grown);
            }
        }
        let (_, du, dv) = first(&net, degree, rational, 0.5, 0.5);
        let up = du.cross(dv).try_unit().unwrap_or(Vec3::Z);
        let poles = self.poles(&mut net, degree, rational, up);
        Patch {
            at,
            range: [self.range(0, i), self.range(1, j)],
            degree,
            bend: bends(&net, degree, rational, up),
            net,
            rational,
            up,
            poles,
            size: [du.norm(), dv.norm()],
        }
    }

    fn poles(
        &self,
        net: &mut [Hom],
        degree: [usize; 2],
        rational: bool,
        up: Vec3,
    ) -> SmallVec<[Pole; 1]> {
        let [p, q] = degree;
        let m = p + 1;
        let mut out = SmallVec::new();
        for axis in 0..2 {
            // `n` counts points along the edge and `l` away from it.
            let (n, l, stride, step) = if axis == 0 { (p, q, 1, m) } else { (q, p, m, 1) };
            for far in [false, true] {
                let row = |j: usize| if far { l - j } else { j };
                let at = |i: usize, j: usize| i * stride + row(j) * step;
                let c = point(&net[at(0, 0)]);
                if (1..=n).any(|i| point(&net[at(i, 0)]).dist(c) > self.tiny) {
                    continue;
                }
                for i in 0..=n {
                    let w = net[at(i, 0)][3];
                    net[at(i, 0)] = [c.x * w, c.y * w, c.z * w, w];
                }
                let mut other = net.to_vec();
                let from = |i: usize, j: usize| {
                    let h = &net[at(i, j)];
                    if j == 0 { Vec3::ZERO } else { xyz(h) - c * h[3] }
                };
                for i in 0..=n {
                    for j in 0..=l {
                        let mut d = from(i, j);
                        if j < l {
                            d += from(i, j + 1) * ((l - j) as f64 / (j + 1) as f64);
                        }
                        other[at(i, j)] = [d.x, d.y, d.z, net[at(i, j)][3]];
                    }
                }
                let bend = bends(&other, degree, rational, up);
                out.push(Pole { axis, far, net: other, bend, point: c });
            }
        }
        out
    }

    pub fn d1(&self, patch: u32, x: f64, y: f64) -> (Point, Vec3, Vec3) {
        let k = &self.patches[patch as usize];
        first(&k.net, k.degree, k.rational, x, y)
    }

    /// Bounds on the second derivatives over a box, and on their parts along
    /// the unit vector `n`. Towards a pole the one along its edge fades with
    /// the distance.
    pub fn bend(&self, patch: u32, mid: [f64; 2], half: [f64; 2], n: Vec3) -> ([f64; 3], [f64; 3]) {
        let k = &self.patches[patch as usize];
        let all = k.fade(k.bend.all, |b| &b.all, mid, half);
        let up = k.fade(k.bend.up, |b| &b.up, mid, half);
        let c = n.dot(k.up).abs().min(1.0);
        let s = (1.0 - c * c).sqrt();
        (all, std::array::from_fn(|i| (c * up[i] + s * all[i]).min(all[i])))
    }

    pub fn poles_of(&self, patch: u32) -> impl Iterator<Item = &Pole> {
        self.patches[patch as usize].poles.iter()
    }

    /// The pole at the point `p`, on any patch that is ready.
    pub fn pole_at(&self, p: Point, tol: f64) -> Option<&Pole> {
        self.patches.iter().flat_map(|k| &k.poles).find(|e| e.point.dist(p) <= tol)
    }

    /// The strip next to a pole at `p`, all the way round, as its corner and
    /// its size in patches. It is as wide as `fits` allows for the distance
    /// that it reaches from the pole.
    pub fn strip(
        &self,
        p: Point,
        tol: f64,
        fits: impl Fn(f64) -> bool,
    ) -> Option<([f64; 2], [f64; 2])> {
        let e = self.pole_at(p, tol)?;
        let k = 1 - e.axis;
        let (lo, hi) = self.domain(k);
        let (a, b) = self.domain(e.axis);
        let breaks = if k == 0 { self.s.breaks().0 } else { self.s.breaks().1 };
        let n = self.spans[k];
        let span = if e.far { breaks[n] - breaks[n - 1] } else { breaks[1] - breaks[0] };
        let far = |h: f64| {
            let t = if e.far { hi - h * span } else { lo + h * span };
            let at = |i: usize| {
                let s = a + (b - a) * i as f64 / 16.0;
                let q = if k == 0 { self.s.eval(t, s) } else { self.s.eval(s, t) };
                (q - self.origin).dist(p)
            };
            (0..16).map(at).fold(0.0, f64::max)
        };
        let mut h = 0.25;
        while !fits(far(h)) {
            h *= 0.5;
            if h < 1e-9 {
                return None;
            }
        }
        let (mut from, mut size) = ([0.0; 2], [self.spans[0] as f64, self.spans[1] as f64]);
        if e.far {
            from[k] = n as f64 - h;
        }
        size[k] = h;
        Some((from, size))
    }

    /// The unit normal at a position, also next to a pole.
    pub fn normal(&self, patch: u32, x: f64, y: f64) -> Option<Vec3> {
        let k = &self.patches[patch as usize];
        let (_, mut du, mut dv) = first(&k.net, k.degree, k.rational, x, y);
        for e in &k.poles {
            let away = [y, x][e.axis];
            if (if e.far { 1.0 - away } else { away }) < 0.5 {
                let (_, ru, rv) = first(&e.net, k.degree, k.rational, x, y);
                if e.axis == 0 { du = ru } else { dv = rv }
            }
        }
        du.cross(dv).try_unit()
    }

    /// Everything about a cell from one evaluation in its middle.
    pub fn cell(&self, patch: u32, mid: [f64; 2], half: [f64; 2]) -> Cell {
        let k = &self.patches[patch as usize];
        let (p, du, dv) = first(&k.net, k.degree, k.rational, mid[0], mid[1]);
        let d = [du * half[0], dv * half[1]];
        let mut way = d;
        let [h0, h1] = half;
        let off = |b: &[f64; 3]| 0.5 * (b[0] * h0 * h0 + b[2] * h1 * h1) + b[1] * h0 * h1;
        let turn = |b: &[f64; 3], axis: usize| {
            if axis == 0 { h0 * (b[0] * h0 + b[1] * h1) } else { h1 * (b[1] * h0 + b[2] * h1) }
        };
        let all = k.fade(k.bend.all, |b| &b.all, mid, half);
        let up = k.fade(k.bend.up, |b| &b.up, mid, half);
        let mut turns = [[turn(&all, 0), turn(&all, 1)], [turn(&up, 0), turn(&up, 1)]];
        for e in &k.poles {
            // With poles at both ends the nearer one counts.
            if k.poles.iter().any(|o| o.axis == e.axis && o.far != e.far)
                && e.far != (mid[1 - e.axis] > 0.5)
            {
                continue;
            }
            let (_, ru, rv) = first(&e.net, k.degree, k.rational, mid[0], mid[1]);
            way[e.axis] = if e.axis == 0 { ru * h0 } else { rv * h1 };
            turns[0][e.axis] = turn(&e.bend.all, e.axis);
            turns[1][e.axis] = turn(&e.bend.up, e.axis);
        }
        let len = [way[0].norm(), way[1].norm()];
        let cross = way[0].cross(way[1]);
        let area = cross.norm();
        let n = if area > 1e-300 { cross / area } else { Vec3::ZERO };
        // A vector with a part `x` along the middle normal and at most `y` in
        // all has at most this along `n`.
        let c = n.dot(k.up).abs().min(1.0);
        let s = (1.0 - c * c).sqrt();
        let along = |up: f64, all: f64| (c * up + s * all).min(all);
        let turn = turns[0];
        let turn_n = [along(turns[1][0], turn[0]), along(turns[1][1], turn[1])];
        let off_all = off(&all);
        // The normal must stay perpendicular to both derivatives. Theirs tilt
        // out of the plane by `turn_n` and move by `turn` within it.
        let room = area - turn[0] * len[1] - turn[1] * len[0] - turn[0] * turn[1];
        let tilt = if room > 0.0 && area > 1e-300 {
            (turn_n[0] * (len[1] + turn[1]) + turn_n[1] * (len[0] + turn[0])) / room
        } else {
            f64::INFINITY
        };
        Cell {
            patch,
            mid,
            half,
            p,
            d,
            off: off_all,
            off_n: along(off(&up), off_all),
            way,
            len,
            turn,
            turn_n,
            n,
            tilt,
        }
    }

    /// The direction in which splitting a cell makes it flatter, and how much
    /// there is to gain. `extra` adds the bend of the other surface.
    pub fn split_axis(&self, c: &Cell, extra: [f64; 2]) -> usize {
        let b = &self.patches[c.patch as usize].bend;
        let worth = |k: usize| {
            let bend = if k == 0 { b.all[0] } else { b.all[2] } * c.half[k] * c.half[k];
            let fan = if c.len[k] > 0.0 { c.turn[1 - k] / c.len[1 - k].max(1e-300) } else { 0.0 };
            bend + extra[k] + (0.05 + 0.2 * fan.min(1.0)) * c.d[k].norm()
        };
        if worth(0) >= worth(1) { 0 } else { 1 }
    }

    /// The curve along which parameter `axis` of a patch stays at `x`.
    pub fn thread(&self, patch: u32, axis: usize, x: f64) -> Thread {
        let k = &self.patches[patch as usize];
        let [p, q] = k.degree;
        const C: usize = MAX_DEGREE + 1;
        let net: SmallVec<[Hom; 6]> = if axis == 0 {
            let [b] = bernstein::<C, 1>(p, x);
            (0..=q).map(|j| weigh(&k.net[j * (p + 1)..], 1, &b[..=p])).collect()
        } else {
            let [b] = bernstein::<C, 1>(q, x);
            (0..=p).map(|i| weigh(&k.net[i..], p + 1, &b[..=q])).collect()
        };
        let n = net.len() - 1;
        let mut bends: SmallVec<[Vec3; 4]> = SmallVec::new();
        second_derivatives(&net, [n, 0], k.rational, |_, d| bends.push(d));
        let bend = bends.iter().fold(0.0f64, |a, d| a.max(d.norm2())).sqrt();
        let length = net.windows(2).map(|w| point(&w[0]).dist(point(&w[1]))).sum();
        Thread { net, rational: k.rational, bends, bend, length }
    }

    /// Point and derivatives at parameters of the surface itself, relative to
    /// the origin, and how far outside the domain the point lies.
    ///
    /// A little way outside, the patch at the border goes on.
    pub fn d2(&mut self, u: f64, v: f64) -> Option<(SurfaceD2, f64)> {
        let mut at = [(0, 0.0); 2];
        let mut past = [0.0; 2];
        for (k, t) in [u, v].into_iter().enumerate() {
            let (lo, hi) = self.domain(k);
            at[k] = match self.place(k, t) {
                Some(x) => x,
                None if t.is_finite() => {
                    let i = if t < lo { 0 } else { self.spans[k] - 1 };
                    let (a, b) = self.range(k, i);
                    let x = (t - a) / (b - a);
                    if !(-0.5..=1.5).contains(&x) {
                        return None;
                    }
                    (i, x)
                }
                None => return None,
            };
            past[k] = if self.closed[k] { 0.0 } else { (lo - t).max(t - hi).max(0.0) };
        }
        let [(i, x), (j, y)] = at;
        let id = self.patch(i, j);
        let k = &self.patches[id as usize];
        let [h, hu, hv, huu, huv, hvv] =
            basis::surface::<3, 6>(k.degree[0], k.degree[1], &k.net, x, y);
        let scale = [0, 1].map(|a: usize| 1.0 / (k.range[a].1 - k.range[a].0));
        let w = 1.0 / h[3];
        let p = xyz(&h) * w;
        let du = (xyz(&hu) - p * hu[3]) * w;
        let dv = (xyz(&hv) - p * hv[3]) * w;
        let duu = (xyz(&huu) - du * (2.0 * hu[3]) - p * huu[3]) * w;
        let duv = (xyz(&huv) - du * hv[3] - dv * hu[3] - p * huv[3]) * w;
        let dvv = (xyz(&hvv) - dv * (2.0 * hv[3]) - p * hvv[3]) * w;
        let d = SurfaceD2 {
            p,
            du: du * scale[0],
            dv: dv * scale[1],
            duu: duu * (scale[0] * scale[0]),
            duv: duv * (scale[0] * scale[1]),
            dvv: dvv * (scale[1] * scale[1]),
        };
        let past = past[0] * d.du.norm() + past[1] * d.dv.norm();
        Some((d, past))
    }

    /// The pole of a patch that lies within `r` of `p`.
    pub fn pole_near(&self, patch: u32, p: Point, r: f64) -> Option<(Point, usize, bool)> {
        let poles = &self.patches[patch as usize].poles;
        poles.iter().find(|e| e.point.dist(p) <= r).map(|e| (e.point, 1 - e.axis, e.far))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Frame, HALF_PI};
    use std::f64::consts::TAU;

    fn samples() -> Vec<NurbsSurface> {
        let f = Frame::from_zx(Vec3::new(3.0, 1.0, 2.0), Vec3::new(1.0, 2.0, 3.0), Vec3::X);
        let grid: Vec<Point> = (0..49)
            .map(|k| {
                let (x, y) = ((k % 7) as f64, (k / 7) as f64);
                Vec3::new(x + 0.2 * (y * 1.3).fract(), y, (k as f64 * 0.77).fract())
            })
            .collect();
        vec![
            NurbsSurface::interpolate_grid(&grid, 7, 3, 3).unwrap(),
            NurbsSurface::interpolate_grid(&grid, 7, 5, 2).unwrap(),
            NurbsSurface::sphere_patch(&f, 2.0, (0.0, TAU), (-HALF_PI, HALF_PI)).unwrap(),
            NurbsSurface::torus_patch(&f, 3.0, 1.0, (0.0, TAU), (0.0, TAU)).unwrap(),
            NurbsSurface::cone_patch(&f, 0.0, 0.5, (0.0, 4.0), (0.0, 3.0)).unwrap(),
        ]
    }

    /// Every bound a cell states holds at points all over it.
    #[test]
    fn cells_bound_what_they_say_they_bound() {
        for s in samples() {
            let mut side = Side::new(&s, Vec3::new(1.0, 1.0, 1.0), 1e-9, 1e-13);
            for (i, j) in [(0, 0), (1, 1), (0, 1)] {
                if i >= side.spans[0] || j >= side.spans[1] {
                    continue;
                }
                let id = side.patch(i, j);
                for (mid, half) in [
                    ([0.5, 0.5], [0.5, 0.5]),
                    ([0.25, 0.25], [0.25, 0.25]),
                    ([0.0625, 0.0625], [0.0625, 0.0625]),
                    ([0.75, 1.0 / 512.0], [0.05, 1.0 / 512.0]),
                    ([0.6, 0.9], [0.01, 0.02]),
                ] {
                    let c = side.cell(id, mid, half);
                    for a in 0..=10 {
                        for b in 0..=10 {
                            let (x, y) = (a as f64 / 5.0 - 1.0, b as f64 / 5.0 - 1.0);
                            let (u, v) = (mid[0] + half[0] * x, mid[1] + half[1] * y);
                            let (p, du, dv) = side.d1(id, u, v);
                            let flat = c.p + c.d[0] * x + c.d[1] * y;
                            assert!((p - flat).norm() <= c.off + 1e-12);
                            if c.n != Vec3::ZERO {
                                assert!((p - flat).dot(c.n).abs() <= c.off_n + 1e-12);
                            }
                            let n = du.cross(dv);
                            if c.tilt.is_finite() && n.norm() > 1e-9 {
                                let n = n.unit();
                                let cos = n.dot(c.n);
                                assert!(n.cross(c.n).norm() <= c.tilt * cos + 1e-9, "{c:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn stretched_edges_keep_the_surface() {
        for s in samples() {
            let mut side = Side::new(&s, Vec3::ZERO, 1e-6, 1e-13);
            let ((u0, u1), (v0, v1)) = s.domain();
            for k in 0..50 {
                let k = k as f64;
                let u = u0 + (u1 - u0) * (k * 0.618).fract();
                let v = v0 + (v1 - v0) * (k * 0.755).fract();
                let (d, e) = (side.d2(u, v).unwrap().0, s.d2(u, v));
                assert!(d.p.dist(e.p) < 1e-12 && d.dvv.dist(e.dvv) < 1e-8 * (1.0 + e.dvv.norm()));
                assert!(d.du.dist(e.du) < 1e-9 && d.duv.dist(e.duv) < 1e-8 * (1.0 + e.duv.norm()));
            }
        }
    }
}
