//! A NURBS surface prepared for finding where another surface meets it.
//!
//! Every patch keeps its control points relative to a nearby origin, and
//! bounds on its second and third derivatives. With those bounds a single
//! evaluation in the middle of a cell says how far the rest of the cell can lie
//! from the tangent plane there and how far its normals can turn. So cells cost
//! no memory and no control points of their own.
//!
//! The bounds depend on the direction. A surface bends mostly along its normal,
//! and cells that lie side by side can only be told apart when that does not
//! blur where they end.

use super::Border;
use crate::geom::nurbs::basis::{self, Place, bernstein, weigh};
use crate::geom::nurbs::cone::numerator;
use crate::geom::nurbs::{Hom, MAX_DEGREE, NurbsSurface, SurfaceD2};
use crate::math::{Point, Vec3};
use smallvec::SmallVec;
use std::cell::OnceCell;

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

/// Bounds on the third derivatives `uuu`, `uuv`, `uvv` and `vvv` over a patch.
///
/// Those of most surfaces have nearly the same direction everywhere. Over a
/// plane grid, for example, only the height bends. So each bound has two parts:
/// one along that direction and one across it.
#[derive(Clone, Debug)]
struct Third {
    grain: Vec3,
    size: [[f64; 2]; 4],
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
    /// Largest length of the third derivative along the edge, of that patch.
    third: OnceCell<f64>,
    pub point: Point,
    /// The normal at the pole. At a distance `x` from the edge, from 0 to 1, the
    /// surface is no higher over the plane there than `x (rise[0] + rise[1] x)`.
    normal: Vec3,
    rise: [f64; 2],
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
    /// Found when first needed.
    third: OnceCell<Third>,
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

/// A flat round slab with a pole in its middle that holds a cell.
///
/// All of the surface around a pole has nearly the same normal, while its
/// derivatives have every direction. So close to the pole this says more about
/// a cell than the parallelogram does.
#[derive(Clone, Copy, Debug)]
pub struct Slab {
    pub p: Point,
    n: Vec3,
    high: f64,
    pub wide: f64,
}

impl Slab {
    /// How far it goes from its middle along the vector `d`, times its length.
    pub fn reach(&self, d: Vec3) -> f64 {
        d.dot(self.n).abs() * self.high + d.cross(self.n).norm() * self.wide
    }
    pub fn normal(&self) -> Vec3 {
        self.n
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
    /// Rounding error of `d` and `way`, compared with that of a point.
    pub fuzz: [f64; 2],
    /// Unit normal in the middle.
    pub n: Vec3,
    /// Vectors in the tangent plane that give the parts of a step along `way`.
    pub dual: [Vec3; 2],
    /// Bound on the tangent of the angle between `n` and the other normals of
    /// the cell. Infinite when nothing is known.
    pub tilt: f64,
    /// Second derivatives `uu`, `uv` and `vv` in the middle times the half
    /// sides. `None` at a pole.
    pub bent: Option<[Vec3; 3]>,
    /// Around the pole of the patch that is nearest, if there is one.
    pub slab: Option<Slab>,
    /// With those, a cubic error is left: in the point, and in the first
    /// derivatives times the half sides. Each has a part along `grain` and one
    /// across it.
    grain: Vec3,
    rest: [f64; 2],
    rest_d: [[f64; 2]; 2],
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
    /// How much the product of the vector `w` with the normal can change
    /// within the cell, for a normal scaled to length one along `n`.
    #[inline(always)]
    pub fn lean(&self, w: Vec3) -> f64 {
        // Normals stay perpendicular to both derivatives, so they lean along
        // each of them by no more than that one leaves the plane.
        let part =
            |k: usize| w.dot(self.dual[k]).abs() * (self.turn_n[k] + self.tilt * self.turn[k]);
        part(0) + part(1)
    }
    /// Distance from the parallelogram along the vector `d`, times its length.
    #[inline(always)]
    pub fn off_along(&self, d: Vec3) -> f64 {
        let up = self.n.dot(d).abs();
        let flat = across(self.n, d);
        let rough = up * self.off_n + flat * self.off;
        match &self.bent {
            Some([uu, uv, vv]) => {
                let own = 0.5 * (uu.dot(d).abs() + vv.dot(d).abs()) + uv.dot(d).abs();
                rough.min(own + self.part(self.rest, d))
            }
            None => rough,
        }
    }
    /// A bound with a part along `grain` and one across, along the vector `d`.
    #[inline(always)]
    fn part(&self, [along, off]: [f64; 2], d: Vec3) -> f64 {
        let c = self.grain.dot(d);
        along * c.abs() + off * across(self.grain, d)
    }
    /// The cubic error of the point along `d`.
    pub fn rest_along(&self, d: Vec3) -> f64 {
        self.part(self.rest, d)
    }
    /// The cubic error of a derivative along `d`.
    pub fn rest_d_along(&self, k: usize, d: Vec3) -> f64 {
        self.part(self.rest_d[k], d)
    }
    /// Distance from the parallelogram along each axis.
    #[inline(always)]
    pub fn off_axes(&self) -> Vec3 {
        match &self.bent {
            Some([uu, uv, vv]) => {
                let rest = [Vec3::X, Vec3::Y, Vec3::Z].map(|d| self.part(self.rest, d));
                let own = (uu.abs() + vv.abs()) * 0.5 + uv.abs();
                (own + Vec3::new(rest[0], rest[1], rest[2])).min(Vec3::splat(self.off))
            }
            None => Vec3::splat(self.off),
        }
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

    pub fn degree(&self) -> usize {
        self.net.len() - 1
    }

    /// The weight, by which the point times itself is a polynomial.
    pub fn weight(&self, t: f64) -> f64 {
        if self.rational { basis::curve::<1>(self.degree(), &self.net, t)[0][3] } else { 1.0 }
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
    /// Where the surface really ends, in its parameters. It may have been made
    /// to reach further.
    border: Border,
    /// How far the search goes, counted in patches: a little past the border.
    pub limit: [(f64, f64); 2],
    /// Where each patch is in `patches`.
    index: Vec<u32>,
    pub patches: Vec<Patch>,
}

/// The length of the part of `d` across `n`, a unit vector or zero. This is a little
/// more than the truth and never less, as a bound has to be.
///
/// It is the length of a difference and not the root of a difference of squares. That
/// root would be all rounding below an angle of 1e-8, and where two sheets run beside
/// each other the bounds along their normals count on far less.
#[inline(always)]
fn across(n: Vec3, d: Vec3) -> f64 {
    let size = d.x.abs() + d.y.abs() + d.z.abs();
    (d - n * n.dot(d)).norm() + 8.0 * f64::EPSILON * size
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
fn first(
    net: &[Hom],
    degree: [usize; 2],
    rational: bool,
    x: Place,
    y: Place,
) -> (Point, Vec3, Vec3) {
    let [h, hu, hv] = basis::surface::<2, 3>(degree[0], degree[1], net, x, y);
    if !rational {
        return (xyz(&h), xyz(&hu), xyz(&hv));
    }
    let w = 1.0 / h[3];
    let p = xyz(&h) * w;
    (p, (xyz(&hu) - p * hu[3]) * w, (xyz(&hv) - p * hv[3]) * w)
}

/// The same with the second derivatives `uu`, `uv` and `vv`.
#[inline(never)]
fn second(net: &[Hom], degree: [usize; 2], rational: bool, x: Place, y: Place) -> [Vec3; 6] {
    let all = basis::surface::<3, 6>(degree[0], degree[1], net, x, y);
    if !rational {
        return all.each_ref().map(xyz);
    }
    let [h, hu, hv, huu, huv, hvv] = all;
    let w = 1.0 / h[3];
    let p = xyz(&h) * w;
    let du = (xyz(&hu) - p * hu[3]) * w;
    let dv = (xyz(&hv) - p * hv[3]) * w;
    let duu = (xyz(&huu) - du * (2.0 * hu[3]) - p * huu[3]) * w;
    let duv = (xyz(&huv) - du * hv[3] - dv * hu[3] - p * huv[3]) * w;
    let dvv = (xyz(&hvv) - dv * (2.0 * hv[3]) - p * hvv[3]) * w;
    [p, du, dv, duu, duv, dvv]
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
fn second_derivatives(net: &[Hom], degree: [usize; 2], rational: bool, f: impl FnMut(usize, Vec3)) {
    if rational { quotients(net, degree, 2, f) } else { differences(net, degree, 2, f) }
}

fn third_derivatives(net: &[Hom], degree: [usize; 2], rational: bool) -> Third {
    let mut all: SmallVec<[(usize, Vec3); 32]> = SmallVec::new();
    let f = |k: usize, d: Vec3| all.push((k, d));
    if rational {
        quotients(net, degree, 3, f)
    } else {
        differences(net, degree, 3, f)
    }
    let longest = all.iter().fold(Vec3::ZERO, |a, d| if d.1.norm2() > a.norm2() { d.1 } else { a });
    let grain = longest.try_unit().unwrap_or(Vec3::Z);
    let mut size = [[0.0f64; 2]; 4];
    for (k, d) in all {
        let along = d.dot(grain);
        size[k][0] = size[k][0].max(along.abs());
        size[k][1] = size[k][1].max((d - grain * along).norm());
    }
    Third { grain, size }
}

/// The control points of all derivatives of the given order. Each is passed on
/// with the number of times that it is taken along `v`.
fn differences(net: &[Hom], degree: [usize; 2], order: usize, mut f: impl FnMut(usize, Vec3)) {
    let own: SmallVec<[Vec3; 16]> = net.iter().map(xyz).collect();
    for along_v in 0..=order {
        let times = [order - along_v, along_v];
        if times[0] > degree[0] || times[1] > degree[1] {
            continue;
        }
        let mut c = own.clone();
        let [mut m, mut n] = [degree[0] + 1, degree[1] + 1];
        for _ in 0..times[0] {
            let k = (m - 1) as f64;
            for j in 0..n {
                for i in 0..m - 1 {
                    c[j * (m - 1) + i] = (c[j * m + i + 1] - c[j * m + i]) * k;
                }
            }
            m -= 1;
        }
        for _ in 0..times[1] {
            let k = (n - 1) as f64;
            for i in 0..(n - 1) * m {
                c[i] = (c[i + m] - c[i]) * k;
            }
            n -= 1;
        }
        c[..m * n].iter().for_each(|d| f(along_v, *d));
    }
}

/// The same for a rational net.
///
/// The derivative by u is A / w^2 with a polynomial A, the second one is B / w^3
/// with B = Au w - 2 A wu, and so on. All of these are polynomials, so the
/// coefficients of the last one and those of the power of w give a bound without
/// any loss from adding up parts.
fn quotients(net: &[Hom], degree: [usize; 2], order: usize, mut f: impl FnMut(usize, Vec3)) {
    let h = Scaled::new(degree, net);
    let w = h.map(|h| h[3]);
    let mut power = w.times(&w);
    for _ in 1..order {
        power = power.times(&w);
    }
    let dw = [0, 1].map(|k: usize| (degree[k] > 0).then(|| w.derivative(k)));
    // A direction of degree zero has no derivative. It is left out, not zero.
    let next = |x: &Scaled<Vec3>, axis: usize, k: f64| {
        let own = dw[axis].as_ref()?.times(x);
        Some(match x.degree[axis] {
            0 => own.map(|x| *x * -k),
            _ => w.times(&x.derivative(axis)).minus(&own, k),
        })
    };
    let at: SmallVec<[Point; 16]> = net.iter().map(point).collect();
    let first = [0, 1].map(|axis: usize| {
        (degree[axis] > 0).then(|| {
            let d = numerator((degree[0], degree[1]), &at, &w.c, axis == 1);
            let mut twice = degree.map(|n| 2 * n);
            twice[axis] -= 2;
            let c = d.iter().map(|d| Vec3::new(d[0], d[1], d[2])).collect();
            Scaled { degree: twice, c }
        })
    });
    for along_v in 0..=order {
        let axis = |k: usize| usize::from(k >= order - along_v);
        let mut d = first[axis(0)].as_ref().map(|d| d.map(|d| *d));
        for k in 1..order {
            d = d.and_then(|d| next(&d, axis(k), (k + 1) as f64));
        }
        if let Some(d) = d {
            let d = d.raise(power.degree);
            d.c.iter().zip(&power.c).for_each(|(d, w)| f(along_v, *d / *w));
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
    pub fn new(
        s: &'a NurbsSurface,
        origin: Point,
        (border, beyond): (Border, f64),
        margin: f64,
        tiny: f64,
    ) -> Self {
        let (u, v) = s.breaks();
        let spans = [u.len() - 1, v.len() - 1];
        let mut side = Side {
            s,
            origin,
            tiny,
            spans,
            closed: [s.closed_u(), s.closed_v()],
            stretch: [[0.0; 2]; 2],
            border,
            limit: spans.map(|n| (0.0, n as f64)),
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
            let (lo, hi) = side.domain(axis);
            let (a, b) = side.ends(axis);
            let at = |t: f64| side.place(axis, t).map(|(i, x)| i as f64 + x.from_start);
            let mut limit = side.limit[axis];
            if a - beyond > lo {
                limit.0 = at(a - beyond).unwrap_or(limit.0);
            }
            if b + beyond < hi {
                limit.1 = at(b + beyond).unwrap_or(limit.1);
            }
            side.limit[axis] = limit;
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

    /// The parameter at the position `x`, counted in patches. In a closed
    /// direction that may go on past the end.
    pub fn param(&self, axis: usize, x: f64) -> f64 {
        let n = self.spans[axis];
        let x = if self.closed[axis] { x.rem_euclid(n as f64) } else { x };
        let i = (x.max(0.0) as usize).min(n - 1);
        let (a, b) = self.range(axis, i);
        a + (b - a) * (x - i as f64)
    }

    /// How much more a derivative over half a cell suffers from rounding than a
    /// point.
    ///
    /// The derivative of a Bernstein polynomial of degree `p` is a sum of the
    /// control points with factors that add up to `2 p` at most, and to one for
    /// the point. For a rational one the point times the derivative of the
    /// weight comes off, which is as much again.
    fn fuzz(&self, patch: u32, half: [f64; 2]) -> [f64; 2] {
        let k = &self.patches[patch as usize];
        let more = if k.rational { 4.0 } else { 2.0 };
        [0, 1].map(|i: usize| more * k.degree[i] as f64 * half[i])
    }

    /// The span that holds a parameter and the position in it. `None` outside
    /// the stretched domain of an open direction.
    fn place(&self, axis: usize, t: f64) -> Option<(usize, Place)> {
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
        Some((i, self.place_in(axis, i, t)))
    }

    /// The position of a parameter in span `i`.
    ///
    /// Both distances are measured. The rounding of the first one can be all that
    /// is left of the second one just before a knot, and uneven weights blow that
    /// up. A position that is found as a number from 0 to 1 needs no such care,
    /// because there one minus the number is exact in the half towards the end.
    fn place_in(&self, axis: usize, i: usize, t: f64) -> Place {
        let (a, b) = self.range(axis, i);
        Place { from_start: (t - a) / (b - a), from_end: (b - t) / (b - a) }
    }

    /// Whether the search ends at the position `x` along `axis`, counted in
    /// patches.
    pub fn is_border(&self, axis: usize, x: f64) -> bool {
        !self.closed[axis] && (x == self.limit[axis].0 || x == self.limit[axis].1)
    }

    /// Whether the search goes as far as the position `x`.
    pub fn is_within(&self, axis: usize, x: f64) -> bool {
        self.closed[axis] || (x >= self.limit[axis].0 && x <= self.limit[axis].1)
    }

    /// The part of a patch that the search covers, if any.
    pub fn part(&self, patch: u32) -> Option<[(f64, f64); 2]> {
        let at = self.patches[patch as usize].at;
        let part = [0, 1].map(|k: usize| {
            let (from, i) = (self.limit[k], at[k] as f64);
            ((from.0 - i).max(0.0), (from.1 - i).min(1.0))
        });
        part.iter().all(|r| r.0 < r.1).then_some(part)
    }

    /// Where the surface really ends along an axis, in its parameters.
    pub fn ends(&self, axis: usize) -> (f64, f64) {
        if axis == 0 { self.border.0 } else { self.border.1 }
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
        let (_, du, dv) = first(&net, degree, rational, 0.5.into(), 0.5.into());
        let up = du.cross(dv).try_unit().unwrap_or(Vec3::Z);
        let poles = self.poles(&mut net, degree, rational, up);
        Patch {
            at,
            range: [self.range(0, i), self.range(1, j)],
            degree,
            bend: bends(&net, degree, rational, up),
            third: OnceCell::new(),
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
                let x = [0.5, if far { 1.0 } else { 0.0 }];
                let (p, du, dv) =
                    first(&other, degree, rational, x[axis].into(), x[1 - axis].into());
                let normal = p.cross([du, dv][axis]).try_unit().unwrap_or(Vec3::ZERO);
                // The Bernstein polynomial `j` is `x l / j` times one of lower
                // degree, and those add up to one.
                let mut rise = [0.0f64; 2];
                for j in 0..=l {
                    let part = if j == 0 { 1.0 } else { l as f64 / j as f64 };
                    let high = (0..=n).map(|i| xyz(&other[at(i, j)]).dot(normal).abs());
                    let k = j.min(1);
                    rise[k] = rise[k].max(high.fold(0.0, f64::max) * part);
                }
                let least = other.iter().fold(f64::INFINITY, |a, h| a.min(h[3]));
                let rise = rise.map(|r| r / least);
                let third = OnceCell::new();
                out.push(Pole { axis, far, net: other, bend, third, point: c, normal, rise });
            }
        }
        out
    }

    pub fn d1(&self, patch: u32, x: f64, y: f64) -> (Point, Vec3, Vec3) {
        let k = &self.patches[patch as usize];
        first(&k.net, k.degree, k.rational, x.into(), y.into())
    }

    pub fn degree(&self, patch: u32) -> [usize; 2] {
        self.patches[patch as usize].degree
    }

    /// The weight, by which the point times itself is a polynomial.
    pub fn weight(&self, patch: u32, x: f64, y: f64) -> f64 {
        let k = &self.patches[patch as usize];
        let [p, q] = k.degree;
        if k.rational { basis::surface::<1, 1>(p, q, &k.net, x, y)[0][3] } else { 1.0 }
    }

    /// Bounds on the second derivatives over a box, and on their parts along
    /// the unit vector `n`. Towards a pole the one along its edge fades with
    /// the distance.
    pub fn bend(&self, patch: u32, mid: [f64; 2], half: [f64; 2], n: Vec3) -> ([f64; 3], [f64; 3]) {
        let k = &self.patches[patch as usize];
        let all = k.fade(k.bend.all, |b| &b.all, mid, half);
        let up = k.fade(k.bend.up, |b| &b.up, mid, half);
        let c = n.dot(k.up).abs().min(1.0);
        let s = across(n, k.up);
        (all, std::array::from_fn(|i| (c * up[i] + s * all[i]).min(all[i])))
    }

    pub fn poles_of(&self, patch: u32) -> impl Iterator<Item = &Pole> {
        self.patches[patch as usize].poles.iter()
    }

    /// The pole at the point `p`, on any patch that is ready.
    pub fn pole_at(&self, p: Point, tol: f64) -> Option<&Pole> {
        self.patches.iter().flat_map(|k| &k.poles).find(|e| e.point.dist(p) <= tol)
    }

    /// The unit normal at a position, also next to a pole.
    pub fn normal(&self, patch: u32, x: f64, y: f64) -> Option<Vec3> {
        let k = &self.patches[patch as usize];
        let (_, mut du, mut dv) = first(&k.net, k.degree, k.rational, x.into(), y.into());
        for e in &k.poles {
            let away = [y, x][e.axis];
            if (if e.far { 1.0 - away } else { away }) < 0.5 {
                let (_, ru, rv) = first(&e.net, k.degree, k.rational, x.into(), y.into());
                if e.axis == 0 { du = ru } else { dv = rv }
            }
        }
        du.cross(dv).try_unit()
    }

    /// Everything about a cell from one evaluation in its middle.
    pub fn cell(&self, patch: u32, mid: [f64; 2], half: [f64; 2]) -> Cell {
        let k = &self.patches[patch as usize];
        let [x, y] = mid.map(Place::from);
        let [p, du, dv, bent @ ..] = second(&k.net, k.degree, k.rational, x, y);
        let d = [du * half[0], dv * half[1]];
        let mut way = d;
        let [h0, h1] = half;
        let turn = |b: &[f64; 3], axis: usize| {
            if axis == 0 { h0 * (b[0] * h0 + b[1] * h1) } else { h1 * (b[1] * h0 + b[2] * h1) }
        };
        // Away from a pole the derivatives change little within a cell, so only
        // cells close to one need its other patch.
        let poles: SmallVec<[&Pole; 2]> = (k.poles.iter())
            .filter(|e| {
                let c = 1 - e.axis;
                let from = if e.far { 1.0 - mid[c] } else { mid[c] };
                // With poles at both ends the nearer one counts.
                let both = k.poles.iter().any(|o| o.axis == e.axis && o.far != e.far);
                from < 3.0 * half[c] && (!both || e.far == (mid[c] > 0.5))
            })
            .collect();
        for e in &poles {
            let (_, ru, rv) = first(&e.net, k.degree, k.rational, x, y);
            way[e.axis] = if e.axis == 0 { ru * h0 } else { rv * h1 };
        }
        let len = [way[0].norm(), way[1].norm()];
        let cross = way[0].cross(way[1]);
        let area = cross.norm();
        let n = if area > 1e-300 { cross / area } else { Vec3::ZERO };
        let dual = [way[1].cross(n) / area, n.cross(way[0]) / area];
        // Bounds on the second derivatives, in all and along the normal here.
        // One comes from the whole patch. A vector with a part `x` along the
        // middle normal and at most `y` in all has at most this along `n`.
        let c = n.dot(k.up).abs().min(1.0);
        let s = across(n, k.up);
        let along = |up: f64, all: f64| (c * up + s * all).min(all);
        let mut all = k.fade(k.bend.all, |b| &b.all, mid, half);
        let up = k.fade(k.bend.up, |b| &b.up, mid, half);
        let mut up: [f64; 3] = std::array::from_fn(|i| along(up[i], all[i]));
        // The other one adds how much they change to what they are here.
        let third = k.third.get_or_init(|| third_derivatives(&k.net, k.degree, k.rational));
        let grain = third.grain;
        let mut size = third.size;
        for e in &k.poles {
            let c = 1 - e.axis;
            let from = if e.far { 1.0 - mid[c] } else { mid[c] } + half[c];
            let own = e.third.get_or_init(|| {
                let [x, y] = third_derivatives(&e.net, k.degree, k.rational).size[3 * e.axis];
                (x * x + y * y).sqrt()
            });
            size[3 * e.axis] = size[3 * e.axis].map(|s| s.min(own * from));
        }
        let scale = [h0 * h0 * h0, h0 * h0 * h1, h0 * h1 * h1, h1 * h1 * h1];
        // The third derivatives times the half sides, added up with weights.
        let sum = |w: [f64; 4]| {
            [0, 1].map(|p: usize| (0..4).map(|i| w[i] * scale[i] * size[i][p]).sum::<f64>())
        };
        let lift = n.dot(grain).abs();
        let slant = across(n, grain);
        for i in 0..3 {
            let [x, y] = [0, 1].map(|p: usize| size[i][p] * h0 + size[i + 1][p] * h1);
            all[i] = all[i].min(bent[i].norm() + (x * x + y * y).sqrt());
            up[i] = up[i].min(bent[i].dot(n).abs() + lift * x + slant * y);
        }
        let mut turns = [[turn(&all, 0), turn(&all, 1)], [turn(&up, 0), turn(&up, 1)]];
        for e in &poles {
            let (all, up) = (turn(&e.bend.all, e.axis), turn(&e.bend.up, e.axis));
            turns[0][e.axis] = all;
            turns[1][e.axis] = along(up, all);
        }
        let [turn, turn_n] = turns;
        let off = |b: &[f64; 3]| 0.5 * (b[0] * h0 * h0 + b[2] * h1 * h1) + b[1] * h0 * h1;
        // The normal must stay perpendicular to both derivatives. Theirs tilt
        // out of the plane by `turn_n` and move by `turn` within it.
        let room = area - turn[0] * len[1] - turn[1] * len[0] - turn[0] * turn[1];
        let tilt = if room > 0.0 && area > 1e-300 {
            (turn_n[0] * (len[1] + turn[1]) + turn_n[1] * (len[0] + turn[0])) / room
        } else {
            f64::INFINITY
        };
        let off_all = off(&all);
        let nearest = |a: &&Pole, b: &&Pole| p.dist(a.point).total_cmp(&p.dist(b.point));
        let slab = k.poles.iter().filter(|e| e.normal != Vec3::ZERO).min_by(nearest).map(|e| {
            let c = 1 - e.axis;
            let x = if e.far { 1.0 - mid[c] } else { mid[c] } + half[c];
            Slab {
                p: e.point,
                n: e.normal,
                high: x * (e.rise[0] + e.rise[1] * x),
                wide: p.dist(e.point) + d[0].norm() + d[1].norm() + off_all,
            }
        });
        Cell {
            patch,
            mid,
            half,
            p,
            d,
            off: off_all,
            off_n: off(&up),
            way,
            len,
            turn,
            turn_n,
            fuzz: self.fuzz(patch, half),
            n,
            dual,
            tilt,
            bent: poles
                .is_empty()
                .then(|| [bent[0] * (h0 * h0), bent[1] * (h0 * h1), bent[2] * (h1 * h1)]),
            slab,
            grain,
            rest: sum([1.0 / 6.0, 0.5, 0.5, 1.0 / 6.0]),
            rest_d: [sum([0.5, 1.0, 0.5, 0.0]), sum([0.0, 0.5, 1.0, 0.5])],
        }
    }

    /// The direction in which splitting a cell makes it flatter, and how much
    /// there is to gain. `extra` adds the bend of the other surface.
    pub fn split_axis(&self, c: &Cell, extra: [f64; 2]) -> usize {
        let patch = &self.patches[c.patch as usize];
        // Next to a pole the lines around it are short and bend little, so that
        // a cell there is split towards the pole and not into thin wedges.
        let b = patch.fade(patch.bend.all, |b| &b.all, c.mid, c.half);
        let worth = |k: usize| {
            let bend = b[2 * k] * c.half[k] * c.half[k];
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
    /// the origin, and how far beyond the border the point lies.
    ///
    /// A little way outside, the patch at the border goes on.
    pub fn d2(&mut self, u: f64, v: f64) -> Option<(SurfaceD2, f64)> {
        let mut at = [(0, Place::from(0.0)); 2];
        let mut past = [0.0; 2];
        for (k, t) in [u, v].into_iter().enumerate() {
            let (lo, _) = self.domain(k);
            at[k] = match self.place(k, t) {
                Some(x) => x,
                None if t.is_finite() => {
                    let i = if t < lo { 0 } else { self.spans[k] - 1 };
                    let x = self.place_in(k, i, t);
                    if !(-0.5..=1.5).contains(&x.from_start) {
                        return None;
                    }
                    (i, x)
                }
                None => return None,
            };
            let (from, to) = self.ends(k);
            past[k] = if self.closed[k] { 0.0 } else { (from - t).max(t - to).max(0.0) };
        }
        let [(i, x), (j, y)] = at;
        let id = self.patch(i, j);
        let k = &self.patches[id as usize];
        let [p, du, dv, duu, duv, dvv] = second(&k.net, k.degree, k.rational, x, y);
        let scale = [0, 1].map(|a: usize| 1.0 / (k.range[a].1 - k.range[a].0));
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
            let mut side = Side::new(&s, Vec3::new(1.0, 1.0, 1.0), (s.domain(), 0.0), 1e-9, 1e-13);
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
                                let change = n / cos - c.n;
                                for w in [c.way[0], c.way[1], Vec3::X, Vec3::Y, Vec3::Z] {
                                    let w = w.reject(c.n);
                                    assert!(change.dot(w).abs() <= c.lean(w) + 1e-9, "{c:?}");
                                }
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
            let mut side = Side::new(&s, Vec3::ZERO, (s.domain(), 0.0), 1e-6, 1e-13);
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
