//! Cylinders and cones against quadrics where the sweep over rulings has nothing
//! to hold on to: a cone's apex is on the other surface, or a ruling lies in it.
//!
//! On the ruling with the direction `w` from an apex `P` the other surface reads
//! `a v² + 2 b v + c`, and `c` is zero for all of them when `P` is on it. So each
//! ruling has one more point in common, at `v = -2 b / a`, with no square root
//! and no place where two branches merge. All there is to know is in the zeros
//! of two small polynomials:
//!
//! - Where `b` is zero the curve runs through the apex, along that ruling.
//! - Where `a` is zero it runs off to infinity.
//! - Where both are zero the whole ruling lies in both surfaces. There is at
//!   most one such ruling for two different apexes, and geometry tells which. If
//!   the surfaces cross along it, the zero is divided out once and the line is
//!   part of the intersection. If they touch along it, it counts twice, and what
//!   is left is a conic.

use super::branches::{self, Branches, Loose, Path};
use super::surfaces::{Out, Quadric, Rulings, SectionPiece, plane_cone, plane_cylinder};
use crate::geom::{Curve, Surface};
use crate::math::poly::Params;
use crate::math::{Frame, Point, Vec3, acos, atan2, sin_cos, wrap_angle};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::PI;

/// Intersects a cylinder or cone `a` with a quadric `b`, if they are one of
/// these pairs. Returns whether they are.
pub(super) fn from_apex(a: &Surface, b: &Surface, out: &mut Out) -> bool {
    for (s, t) in [(a, b), (b, a)] {
        if let Some((p, w)) = touching_ruling(s, t, out, out.tol) {
            beside_ruling(s, t, p, w, out);
            return true;
        }
    }
    // Surfaces that part along a line by little more than the tolerance neither
    // touch nor cross clearly. The next larger tolerance is for them.
    if touching_ruling(a, b, out, 10.0 * out.tol).is_some() {
        out.lost = true;
        return true;
    }
    for (s, t) in [(a, b), (b, a)] {
        if let Some(sweep) = FromApex::new(s, t, out) {
            sweep.run(out);
            return true;
        }
    }
    false
}

/// A quadratic form in the cosine and sine of half an angle, `f0 c² + f1 c s +
/// f2 s²`. With `cut` it has a zero at the angle 0 that is divided out.
#[derive(Clone, Copy)]
struct Form {
    f: [f64; 3],
    cut: bool,
}

impl Form {
    fn at(&self, (s, c): (f64, f64)) -> f64 {
        let [f0, f1, f2] = self.f;
        if self.cut { f1 * c + f2 * s } else { (f0 * c + f1 * s) * c + f2 * s * s }
    }
    /// The derivative.
    fn slope(&self, (s, c): (f64, f64)) -> f64 {
        let [f0, f1, f2] = self.f;
        if self.cut { f2 * c - f1 * s } else { 2.0 * (f2 - f0) * s * c + f1 * (c - s) * (c + s) }
    }
    /// The zeros in `[0, π)`, or where it comes closest to having one.
    fn zeros(&self) -> Result<SmallVec<[f64; 2]>, f64> {
        let [f0, f1, f2] = self.f;
        if self.cut {
            return Ok(smallvec![wrap_half(atan2(-f1, f2))]);
        }
        // The same as p + r cos(2 h - at).
        let (p, x, y) = (0.5 * (f0 + f2), 0.5 * (f0 - f2), 0.5 * f1);
        let (r, at) = ((x * x + y * y).sqrt(), atan2(y, x));
        if p.abs() < r {
            let half = acos(-p / r);
            Ok(smallvec![wrap_half(0.5 * (at + half)), wrap_half(0.5 * (at - half))])
        } else {
            Err(wrap_half(0.5 * if p > 0.0 { at + PI } else { at }))
        }
    }
}

/// Moves `h` by half turns into `[0, π)`.
fn wrap_half(h: f64) -> f64 {
    0.5 * wrap_angle(2.0 * h, 0.0)
}

/// Where the curve is cut.
#[derive(Clone, Copy, PartialEq)]
enum Stop {
    /// It runs through the apex.
    Tip,
    /// It runs through the apex of the other surface, a cone as well.
    Other,
    /// It runs off to infinity.
    Pole,
}

/// The rulings of a cone from its apex, by half the angle around the axis.
struct FromApex<'a> {
    cone: &'a Surface,
    other: &'a Surface,
    p: Point,
    /// The other apex.
    q: Option<Point>,
    /// Directions square to the axis. The angle runs from `x` to `y`.
    x: Vec3,
    y: Vec3,
    b: Form,
    /// The factors of `a`.
    a: [Form; 2],
    /// The ruling at the angle 0 lies in the other surface as well.
    shared: bool,
    /// How far the apex or that ruling is off the other surface.
    gap: f64,
}

impl<'a> FromApex<'a> {
    fn new(cone: &'a Surface, other: &'a Surface, out: &mut Out) -> Option<Self> {
        let Surface::Cone { f, sin, cos, .. } = cone else { return None };
        let p = cone.apex()?;
        let size = out.region.diagonal();
        let quadric = Quadric::new(other, p, size)?;
        let q = other.apex();
        let on = other.dist(p).abs() <= out.tol;
        // The only ruling that can lie in both runs along the cylinder, or
        // through both apexes.
        let way = match (other, q) {
            (Surface::Cylinder { f, .. }, _) => f.z,
            (_, Some(q)) if q.dist(p) > out.tol => (q - p).unit(),
            _ => Vec3::ZERO,
        };
        let way = if way.dot(f.z) < 0.0 { -way } else { way };
        let e = way.reject(f.z);
        let (mut x, mut shared, mut gap) = (f.x, false, 0.0f64);
        if e.norm() > 1e-12 {
            let e = e.unit();
            let w = e * *sin + f.z * *cos;
            // Its distance where the region is, also from the mirror image of a
            // cone. Close to the other apex that says nothing.
            let near = out.region.dist2(p).sqrt();
            for k in [0.0, 0.5, 1.0] {
                let x = p + w * (near + k * size);
                if q.is_none_or(|q| q.dist(x) >= 1e-3 * size) {
                    gap = gap.max(0.5 * quadric.at(x).abs() / quadric.slope(x).norm());
                }
            }
            shared = gap <= out.tol;
            if shared {
                x = e;
            }
        }
        if !on && !shared {
            // A ruling that is off by little more than the tolerance is neither a
            // line of the other surface nor clear of it. The next larger tolerance
            // is for that.
            out.lost |= gap > 0.0 && gap <= 10.0 * out.tol;
            return None;
        }
        // The apex of a slender cone can be far off although the ruling fits.
        let own = 0.5 * quadric.at(p).abs() / quadric.slope(p).norm();
        let own = if q.is_some_and(|q| q.dist(p) < 1e-3 * size) { other.dist(p).abs() } else { own };
        let own = if own < 1e-13 * (1.0 + p.abs().max_elem()) { 0.0 } else { own.min(out.tol) };
        // To take the apex for a point of the other surface and that ruling not
        // for a line of it is a mistake if both are off by about as much.
        if !shared && gap > 0.0 && gap < 30.0 * own {
            out.lost = true;
        }
        let gap = if shared { gap.max(own) } else { own };
        let y = f.z.cross(x);
        let (up, across) = (f.z * *cos, x * *sin);
        let w = [up + across, y * (2.0 * sin), up - across];
        let g = quadric.slope(p);
        let b = Form { f: w.map(|w| g.dot(w)), cut: shared };
        // For a cone or cylinder about z, a is the product of k + w.z and k - w.z
        // with the cosine k of its half angle.
        let factor = |k: f64, z: Vec3| {
            let up = w.map(|w| w.dot(z));
            Form { f: [k + up[0], up[1], k + up[2]], cut: false }
        };
        let mut a = match other {
            Surface::Cylinder { f, .. } => [factor(1.0, f.z), factor(1.0, -f.z)],
            Surface::Cone { f, cos, .. } => [factor(*cos, f.z), factor(*cos, -f.z)],
            _ => [factor(1.0, Vec3::ZERO); 2],
        };
        if shared {
            let i = (a[1].f[0].abs() < a[0].f[0].abs()) as usize;
            a[i].cut = true;
            if let Surface::Cylinder { .. } = other {
                // The whole curve runs off along the shared ruling.
                a[i].f[1] = 0.0;
            }
        }
        Some(FromApex { cone, other, p, q, x, y, b, a, shared, gap })
    }

    /// The direction of a ruling.
    fn ruling(&self, h: f64) -> Vec3 {
        let Surface::Cone { f, sin, cos, .. } = self.cone else { unreachable!() };
        let (s, c) = sin_cos(2.0 * h);
        (self.x * c + self.y * s) * *sin + f.z * *cos
    }

    /// How far from the apex the ruling meets the other surface again.
    fn along(&self, h: f64) -> f64 {
        let sc = sin_cos(h);
        -2.0 * self.b.at(sc) / (self.a[0].at(sc) * self.a[1].at(sc))
    }

    /// The direction of the curve at that place, with the angle growing.
    fn way(&self, h: f64) -> Vec3 {
        let Surface::Cone { sin, .. } = self.cone else { unreachable!() };
        let (sc, (s, c)) = (sin_cos(h), sin_cos(2.0 * h));
        let (a, b) = (self.a.map(|a| (a.at(sc), a.slope(sc))), (self.b.at(sc), self.b.slope(sc)));
        // v = -2 b / a, times the square of a for its sign alone.
        let (n, dn) = (a[0].0 * a[1].0, a[0].0 * a[1].1 + a[0].1 * a[1].0);
        let dv = -2.0 * (b.1 * n - b.0 * dn);
        let turn = (self.y * c - self.x * s) * (2.0 * sin);
        (self.ruling(h) * dv + turn * (-2.0 * b.0 * n)).unit()
    }

    /// Whether a point is on the right half of the other surface.
    fn right(&self, x: Point) -> bool {
        self.q.is_none_or(|q| (x - q).dot(self.other.frame().z) >= -1e-9)
    }

    fn run(&self, out: &mut Out) {
        let Surface::Cone { sin, .. } = self.cone else { unreachable!() };
        let on = |s: &Surface, x: Point| s.dist(x).abs() <= out.tol;
        out.singular.extend(on(self.other, self.p).then_some(self.p));
        if let Some(q) = self.q {
            if q.dist(self.p) <= out.tol {
                return self.same_apex(out);
            }
            out.singular.extend(on(self.cone, q).then_some(q));
        }
        if self.shared {
            self.half_line(self.ruling(0.0), out);
        }
        // Less than this from the apex is no more than the tolerance deep.
        let least = 3.0 * out.tol / sin;
        let mut stops: SmallVec<[(f64, Stop); 8]> = SmallVec::new();
        match self.b.zeros() {
            Ok(z) => stops.extend(z.into_iter().map(|h| (h, Stop::Tip))),
            Err(h) if self.along(h).abs() <= least => stops.push((h, Stop::Tip)),
            Err(_) => {}
        }
        for a in &self.a {
            stops.extend(a.zeros().into_iter().flatten().map(|h| (h, Stop::Pole)));
        }
        if let (true, Some(q)) = (self.shared, self.q)
            && (q - self.p).dot(self.ruling(0.0)) > 0.0
        {
            stops.push((0.0, Stop::Other));
        }
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let sweep = Rulings::new(self.cone, self.other, &out.region).expect("a quadric");
        if stops.is_empty() {
            if self.along(0.0) > 0.0 {
                self.piece(&sweep, [(0.0, Stop::Pole), (PI, Stop::Pole)], true, out);
            }
            return;
        }
        stops.push((stops[0].0 + PI, stops[0].1));
        for w in stops.windows(2) {
            let v = self.along(0.5 * (w[0].0 + w[1].0));
            let tiny = v <= least && w.iter().all(|s| s.1 == Stop::Tip);
            if w[1].0 > w[0].0 && v > 0.0 && !tiny {
                self.piece(&sweep, [w[0], w[1]], false, out);
            }
        }
    }

    /// The curve between two stops.
    fn piece(&self, sweep: &Rulings, ends: [(f64, Stop); 2], closed: bool, out: &mut Out) {
        let at = |h: f64| {
            for e in ends.iter().filter(|e| !closed && e.0 == h) {
                match e.1 {
                    Stop::Tip => return Some(self.p),
                    Stop::Other => return self.q,
                    Stop::Pole => return None,
                }
            }
            let v = self.along(h);
            let x = self.p + self.ruling(h) * v;
            (v > 0.0 && self.right(x)).then_some(x)
        };
        let from = {
            let f = self.cone.frame();
            atan2(self.x.dot(f.y), self.x.dot(f.x))
        };
        let marks = || {
            let all = branches::Sweep::marks(sweep);
            all.iter().map(|u| 0.5 * wrap_angle(u - from, 2.0 * ends[0].0)).collect()
        };
        let near = |x: Point| branches::Sweep::near(sweep, x);
        let way = |h: f64| {
            // Where the curve touches a ruling in the apex it comes back along it.
            let tip = ends.iter().position(|e| !closed && e.0 == h && e.1 == Stop::Tip);
            match tip {
                Some(0) => self.ruling(h),
                Some(_) => -self.ruling(h),
                None => self.way(h),
            }
        };
        let sides = (self.cone, self.other);
        let loose = Some(Loose { way: &way, gap: self.gap, most: 0.5 * out.tol });
        let path = Path { at: &at, marks: &marks, near: &near, sides, loose };
        // So close to an apex no point tells more than the ruling does.
        let still: SmallVec<[(Point, f64); 2]> =
            [Some(self.p), self.q].into_iter().flatten().map(|x| (x, 10.0 * out.tol)).collect();
        let mut br = Branches::default();
        branches::sample(&path, [ends[0].0, ends[1].0], closed, &out.region, &still, &mut br.curves);
        out.traced(self.cone, self.other, br);
    }

    /// Two cones with one apex have rulings in common and nothing else.
    fn same_apex(&self, out: &mut Out) {
        // The far side of the region from the apex, where they are most apart.
        let far = out.region.dist2(self.p).sqrt() + out.region.diagonal();
        let (Surface::Cone { f, sin, cos, .. }, Surface::Cone { f: g, sin: s, cos: c, .. }) =
            (self.cone, self.other)
        else {
            unreachable!()
        };
        // The rulings in the plane of both axes go deepest into the other cone
        // and farthest out of it.
        let e = g.z.reject(f.z);
        if e.norm() < 1e-12 {
            return;
        }
        let depth = |e: Vec3| {
            let w = e * *sin + f.z * *cos;
            let up = w.dot(g.z);
            (up * s - (w - g.z * up).norm() * c) * far
        };
        if depth(e.unit()) <= out.tol || depth(-e.unit()) >= -out.tol {
            return;
        }
        for h in self.a.iter().flat_map(|a| a.zeros().into_iter().flatten()) {
            let w = self.ruling(h);
            if w.dot(g.z) > 0.0 {
                self.half_line(w, out);
            }
        }
    }

    /// The part of a ruling that is in both surfaces, as a line.
    fn half_line(&self, w: Vec3, out: &mut Out) {
        let (mut v0, mut v1) = (0.0f64, f64::INFINITY);
        if let Some(q) = self.q.filter(|q| q.dist(self.p) > out.tol) {
            let v = (q - self.p).dot(w);
            if w.dot(self.other.frame().z) > 0.0 { v0 = v0.max(v) } else { v1 = v }
        }
        let r = out.region.grow(out.tol * 10.0 + 1e-3 * out.region.diagonal());
        if let Some((t0, t1)) = r.clip_line(self.p, w, v0, v1)
            && t1 - t0 > out.tol
        {
            let curve = Curve::Line { o: self.p, d: w };
            out.curves.push(SectionPiece { curve, t0, t1, closed: false });
        }
    }
}

/// The directions of the rulings from the apex of a cone that are square to `n`.
/// These are the ways out of the apex along a surface with that normal.
pub(super) fn rulings_along(cone: &Surface, n: Vec3) -> SmallVec<[Vec3; 2]> {
    let Surface::Cone { f, sin, cos, .. } = cone else { return SmallVec::new() };
    let (a, b) = (n.dot(f.x) * sin, n.dot(f.y) * sin);
    let k = -n.dot(f.z) * cos / (a * a + b * b).sqrt();
    if !(k.abs() < 1.0) {
        return SmallVec::new();
    }
    let (at, half) = (atan2(b, a), acos(k));
    let ruling = |u: f64| {
        let (s, c) = sin_cos(u);
        (f.x * c + f.y * s) * *sin + f.z * *cos
    };
    smallvec![ruling(at + half), ruling(at - half)]
}

/// A line that lies in two cylinders or cones, by a point and its direction, if
/// they touch along it. Next to it they may cross, but by less than the
/// tolerance.
fn touching_ruling(a: &Surface, b: &Surface, out: &Out, tol: f64) -> Option<(Point, Vec3)> {
    let (f, g) = (a.frame(), b.frame());
    let (r, sin, cos) = match a {
        Surface::Cylinder { r, .. } => (*r, 0.0, 1.0),
        Surface::Cone { r, sin, cos, .. } => (*r, *sin, *cos),
        _ => return None,
    };
    if !matches!(b, Surface::Cylinder { .. } | Surface::Cone { .. }) {
        return None;
    }
    let c = out.region.center();
    let up = (c - f.o).dot(f.z);
    let (q, r) = (f.o + f.z * up, r + up * sin / cos);
    let reach = 2.0 * out.region.diagonal();
    // Both axes and the line are in one plane. The angle between the axes tells
    // where it is, or the way from one to the other.
    let sides = [g.z.reject(f.z), (g.o + g.z * (c - g.o).dot(g.z) - q).reject(f.z)];
    let sides = sides.into_iter().filter(|e| e.norm() > 1e-12).flat_map(|e| [e.unit(), -e.unit()]);
    sides.map(|e| (q + e * r, e * sin + f.z * cos)).find_map(|(p, w)| {
        let (mut v0, mut v1) = out.region.clip_line(p, w, -reach, reach)?;
        for s in [a, b] {
            if let Some(x) = s.apex() {
                let v = (x - p).dot(w);
                if w.dot(s.frame().z) > 0.0 { v0 = v0.max(v) } else { v1 = v1.min(v) }
            }
        }
        let len = v1 - v0;
        if len < 0.05 * reach || [v0, v1].iter().any(|&v| b.dist(p + w * v).abs() > tol) {
            return None;
        }
        // Across the line, at the distance y, the surfaces are `gap + twist y +
        // bend y² / 2` apart. So beside the line they part by up to `gap - twist² /
        // (2 bend)`. Where the bends are equal that says nothing. But next to such a
        // place `bend` grows with the distance along the line, and a loop between
        // the line and the branch through that place is no deeper than `twist`
        // times the distance at which both are as large.
        let sides = |v: f64| {
            let x = p + w * v;
            let (na, nb) = (a.normal(x), b.normal(x));
            let (same, across) = (na.dot(nb).signum(), na.cross(w));
            let bend = same * b.normal_curvature(x, across) - a.normal_curvature(x, across);
            (-same * b.dist(x), na.cross(nb).norm(), bend)
        };
        const N: i32 = 8;
        let all = (0..=N).map(|i| sides(v0 + len * (0.01 + 0.98 * i as f64 / N as f64)));
        let all: SmallVec<[(f64, f64, f64); 9]> = all.collect();
        let slope = (all[N as usize].2 - all[0].2).abs() / len;
        let round = |s: &(f64, f64, f64)| s.0.abs() + s.1 * (2.0 * s.1 / slope).sqrt();
        let deep = |s: &(f64, f64, f64)| (s.0 - 0.5 * s.1 * s.1 / s.2).abs();
        let flat = all.iter().all(|s| deep(s).min(round(s)) <= tol)
            && all.windows(2).all(|w| w[0].2 * w[1].2 > 0.0 || w.iter().all(|s| round(s) <= tol));
        flat.then_some((p + w * (0.5 * (v0 + v1)), w))
    })
}

/// Two cylinders or cones that touch along a line. The rest of what they have
/// in common is a conic: with the right factor, the difference of their
/// equations is that of two planes, the one in which they touch and the one of
/// the conic.
fn beside_ruling(a: &Surface, b: &Surface, p: Point, w: Vec3, out: &mut Out) {
    let size = out.region.diagonal();
    let quadric = |s: &Surface| Quadric::new(s, out.region.center(), size).expect("a quadric");
    let (qa, qb) = (quadric(a), quadric(b));
    let t = a.normal(p);
    let across = t.cross(w);
    let k = qb.bend(across).dot(across) / qa.bend(across).dot(across);
    let bend = qb.bend(t) - qa.bend(t) * k;
    let n = bend * 2.0 - t * bend.dot(t);
    let at = 2.0 * (qb.slope(p) - qa.slope(p) * k).dot(t);
    if n.norm() * size <= 1e-6 * at.abs() || n.norm() < 1e-12 {
        return;
    }
    let plane = Frame::from_z(p - n * (at / n.norm2()), n.unit());
    let mut conic = out.empty();
    if a.apex().is_some() { plane_cone(&plane, a, &mut conic) } else { plane_cylinder(&plane, a, &mut conic) }
    out.singular.extend(conic.singular);
    // Where the conic passes through the line the surfaces touch. What is left
    // of a twist about the line has the effect of a gap.
    let x = p - w * (at / n.dot(w));
    let round = a.max_curvature(x).max(b.max_curvature(x));
    let twist = a.normal(x).cross(b.normal(x)).norm();
    for c in conic.curves {
        // Not on the mirror image of a cone.
        let height = |t: f64| {
            b.apex().map_or(1.0, |o| (c.curve.eval(t) - o).dot(b.frame().z))
        };
        let (mut low, mut high) = (height(c.t0).min(height(c.t1)), height(c.t0).max(height(c.t1)));
        if c.closed {
            // An ellipse, along which that goes like a sine.
            let (x, y) = (height(0.0), height(PI));
            let mid = 0.5 * (x + y);
            let (x, y) = (x - mid, height(0.5 * PI) - mid);
            let r = (x * x + y * y).sqrt();
            (low, high) = (mid - r, mid + r);
        }
        if high <= 0.0 {
            continue;
        }
        let gap = (0..=32).map(|i| c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / 32.0));
        let gap = gap.filter(|y| out.region.dist2(*y) == 0.0).map(|y| b.dist(y).abs());
        let gap = gap.fold(0.0, f64::max);
        if gap <= 0.5 * out.tol && low >= 0.0 {
            // Usually it is as good as exact.
            out.curves.push(c);
            continue;
        }
        let at = |t: f64| (height(t) >= 0.0).then(|| c.curve.eval(t));
        let way = |t: f64| c.curve.d1(t).1.unit();
        let gap = gap.min(4.0 * out.tol) + 2.0 * twist * twist / round;
        let loose = Some(Loose { way: &way, gap, most: 0.5 * out.tol });
        let path = Path { at: &at, marks: &Params::new, near: &|_| true, sides: (a, b), loose };
        let mut br = Branches::default();
        branches::sample(&path, [c.t0, c.t1], c.closed, &out.region, &[], &mut br.curves);
        // Where it is taken for the curve it has to be good enough for one.
        for l in &br.curves {
            let kept = l.points.iter().zip(&l.fixed).filter(|x| x.1.is_some());
            out.lost |= kept.into_iter().any(|x| b.dist(*x.0).abs() > out.tol);
        }
        out.traced(a, b, br);
    }
}
