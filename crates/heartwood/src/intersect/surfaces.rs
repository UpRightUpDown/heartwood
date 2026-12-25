//! Surface against surface.

use super::apex::{from_apex, rulings_along};
use super::branches::{self, Branches, Path, Place, Sweep, Traced};
use super::free::{FreeError, Other, trace_within};
use super::net::{self, Axis, Net, Shape, Tracer};
use crate::geom::curve::trig_turning_params;
use crate::geom::{Curve, Free, SectionCurve, Surface};
use crate::math::poly::{Params, bernstein, nodes, quadratic, zeros};
use crate::math::vec::{Vec2, vec2, vec3};
use crate::math::{Aabb, Frame, Point, Vec3, asin, atan2, sin_cos, sq, wrap_angle};
use smallvec::{SmallVec, smallvec};
use std::cell::Cell;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::sync::Arc;

/// A piece of the intersection of two surfaces. The surfaces pass through each
/// other along it; places where they only touch are left out.
#[derive(Clone, Debug)]
pub struct SectionPiece {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
    pub closed: bool,
}

// Made and taken apart once for each pair of surfaces, so its size is no matter.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum SurfacePair {
    /// The same surface within tolerance, with the same (`true`) or opposite
    /// normals.
    Coincident(bool),
    Meets {
        curves: SmallVec<[SectionPiece; 2]>,
        /// Points where branches of the intersection cross or end.
        singular: SmallVec<[Point; 2]>,
    },
    /// The surfaces meet in a way that could not be worked out.
    Unknown,
}

/// Intersects two surfaces inside `region`. Everything inside the region is
/// found; the result may extend beyond it.
///
/// The tolerance decides what is a touch. Where the surfaces run beside each other
/// a little farther apart than that, it cannot tell, and the next larger one that
/// the caller tries can. It is `Unknown` then. But two bends of a pipe that do
/// not quite fit are too far apart in one place and too close in another for any
/// of them. A finer tolerance can tell where they pass through each other.
pub fn intersect_surfaces(a: &Surface, b: &Surface, region: &Aabb, tol: f64) -> SurfacePair {
    let read = |k: f64| meet(a, b, region, k * tol);
    let known = |s: &SurfacePair| !matches!(s, SurfacePair::Unknown);
    let first = read(1.0);
    if known(&first) || a.free().is_some() || b.free().is_some() {
        return first;
    }
    let larger = [10.0, 100.0].into_iter().filter(|k| k * tol <= 100.0 * crate::TOL);
    if larger.map(read).any(|s| known(&s)) {
        return first;
    }
    [1e-2, 1e-4].into_iter().map(read).find(known).unwrap_or(first)
}

fn meet(a: &Surface, b: &Surface, region: &Aabb, tol: f64) -> SurfacePair {
    if let Some(same) = a.coincides(b, region, tol) {
        return SurfacePair::Coincident(same);
    }
    let (curves, singular) = (smallvec![], smallvec![]);
    let mut out = Out { curves, singular, lost: false, same: None, region: *region, tol };
    if !coaxial(a, b, &mut out) {
        use Surface::*;
        match (a, b) {
            (Nurbs(s), _) => free_form(s, a, b, false, &mut out),
            (_, Nurbs(s)) => free_form(s, b, a, true, &mut out),
            (Plane(f), Plane(g)) => plane_plane(f, g, &mut out),
            (Plane(f), Cylinder { .. }) => plane_cylinder(f, b, &mut out),
            (Cylinder { .. }, Plane(f)) => plane_cylinder(f, a, &mut out),
            (Plane(f), Cone { .. }) => plane_cone(f, b, &mut out),
            (Cone { .. }, Plane(f)) => plane_cone(f, a, &mut out),
            (Cylinder { f, r }, Cylinder { f: g, r: q }) => {
                cylinder_cylinder(f, *r, g, *q, a, b, &mut out)
            }
            (Torus { .. }, Plane(_) | Sphere { .. }) => tube(a, b, &mut out),
            (Plane(_) | Sphere { .. }, Torus { .. }) => tube(b, a, &mut out),
            (Torus { .. }, _) => torus_general(a, b, &mut out),
            (_, Torus { .. }) => torus_general(b, a, &mut out),
            // At least one side is ruled from here on.
            (Cylinder { .. }, _) => ruled(a, b, &mut out),
            (_, Cylinder { .. }) => ruled(b, a, &mut out),
            (Cone { .. }, _) => ruled(a, b, &mut out),
            (_, Cone { .. }) => ruled(b, a, &mut out),
            (Sphere { .. } | Plane(_), Sphere { .. } | Plane(_)) => {}
        }
    }
    if let Some(same) = out.same {
        return SurfacePair::Coincident(same);
    }
    if out.lost {
        return SurfacePair::Unknown;
    }
    SurfacePair::Meets { curves: out.curves, singular: out.singular }
}

pub(super) struct Out {
    pub curves: SmallVec<[SectionPiece; 2]>,
    pub singular: SmallVec<[Point; 2]>,
    /// The curves could not be found.
    pub lost: bool,
    /// The surfaces turned out to be the same.
    same: Option<bool>,
    pub region: Aabb,
    pub tol: f64,
}

impl Out {
    /// Nothing found yet, for the same region.
    pub(super) fn empty(&self) -> Out {
        Out { curves: smallvec![], singular: smallvec![], ..*self }
    }
    fn line(&mut self, o: Point, d: Vec3) {
        let d = d.unit();
        // Keep a margin so that ends on the region's border stay inside.
        let r = self.region.grow(self.tol * 10.0 + 1e-3 * self.region.diagonal());
        if let Some((t0, t1)) = r.clip_line(o, d, f64::NEG_INFINITY, f64::INFINITY) {
            // Put the origin near the region, for accuracy.
            let m = o + d * (0.5 * (t0 + t1));
            let h = 0.5 * (t1 - t0);
            let curve = Curve::Line { o: m, d };
            self.curves.push(SectionPiece { curve, t0: -h, t1: h, closed: false });
        }
    }
    fn closed(&mut self, curve: Curve) {
        let bb = curve.bbox(0.0, TAU);
        if bb.overlaps(&self.region.grow(self.tol)) {
            self.curves.push(SectionPiece { curve, t0: 0.0, t1: TAU, closed: true });
        }
    }
    fn circle(&mut self, o: Point, z: Vec3, x: Vec3, r: f64) {
        self.closed(Curve::Circle { f: Frame::from_zx(o, z, x), r });
    }
    fn open(&mut self, curve: Curve) {
        // Parameters at which an open conic can still be inside the region.
        let r = self.region.grow(self.tol * 10.0 + 1e-3 * self.region.diagonal());
        let far = r.corners().into_iter().map(|c| match &curve {
            Curve::Parabola { f, .. } => (c - f.o).dot(f.y).abs(),
            Curve::Hyperbola { f, b, .. } => crate::math::asinh((c - f.o).dot(f.y).abs() / b),
            _ => 0.0,
        });
        let t = far.fold(0.0, f64::max);
        self.curves.push(SectionPiece { curve, t0: -t, t1: t, closed: false });
    }
    pub(super) fn traced(&mut self, a: &Surface, b: &Surface, br: Branches) {
        self.lost |= br.lost;
        for c in br.curves {
            // The angles of the two ends can be a whole turn apart, so the points
            // are not equal to the last digit.
            let still = |p: Point| br.crossings.iter().any(|x| x.dist(p) <= self.tol);
            let ends = [c.points[0], c.points[c.points.len() - 1]];
            let touch = ends.map(|p| !c.closed && still(p));
            let s = SectionCurve::between(a.clone(), b.clone(), &c.points, c.closed, &c.fixed, touch);
            let (t0, t1) = s.domain();
            if t1 - t0 <= self.tol {
                continue;
            }
            // The equation of the sweep can be wrong for a pair that nobody thought of,
            // and between two contacts that are almost one a cubic can miss. A
            // cubic is not better than 1e-8 when the surfaces are read more finely.
            self.lost |= s.astray() > 2.0 * self.tol.max(1e-8);
            self.curves.push(SectionPiece {
                curve: Curve::Section(Arc::new(s)),
                t0,
                t1,
                closed: c.closed,
            });
        }
        self.singular.extend(br.crossings);
    }
}

/// A free-form surface, which is `a`, against any other.
fn free_form(s: &Free, a: &Surface, b: &Surface, swapped: bool, out: &mut Out) {
    let (other, end) = match b.free() {
        Some(o) => (Other::Nurbs(o.surface()), o.border()),
        None => (Other::Analytic(b), Default::default()),
    };
    let got = trace_within(s.surface(), other, [s.border(), end], &out.region, out.tol);
    // Pieces of one surface may overlap in a place too small to be noticed at
    // first.
    let beside = match &got {
        Ok(t) => t.beside,
        Err(FreeError::Overlap(p)) => Some(*p),
        Err(FreeError::Unresolved) => None,
    };
    if let Some(p) = beside {
        out.same = s.lies_on(b, &out.region, out.tol, Some(p));
        if out.same.is_some() {
            return;
        }
    }
    let Ok(t) = got else {
        out.lost = true;
        return;
    };
    for l in t.lines {
        let c = if swapped {
            let mut l = l;
            l.uv.swap(0, 1);
            SectionCurve::traced(b.clone(), a.clone(), &l)
        } else {
            SectionCurve::traced(a.clone(), b.clone(), &l)
        };
        let (t0, t1) = c.domain();
        if t1 - t0 <= out.tol {
            continue;
        }
        let closed = c.closed;
        out.curves.push(SectionPiece { curve: Curve::Section(Arc::new(c)), t0, t1, closed });
    }
    out.singular.extend(t.crossings.iter().map(|c| c.p));
}

fn plane_plane(f: &Frame, g: &Frame, out: &mut Out) {
    let d = f.z.cross(g.z);
    let n2 = d.norm2();
    if n2 < 1e-28 {
        return;
    }
    let c = out.region.center();
    let (h1, h2) = ((f.o - c).dot(f.z), (g.o - c).dot(g.z));
    let o = c + (g.z.cross(d) * h1 + d.cross(f.z) * h2) / n2;
    // The rounding of a short cross product points anywhere, also out of the planes, and
    // so does that of the place. Along the planes it does no harm.
    out.line(o - f.z * ((o - c).dot(f.z) - h1), d.unit().reject(f.z));
}

/// How far a direction may be from an axis to count as parallel to it.
fn parallel(sin: f64, out: &Out) -> bool {
    sin * (out.region.diagonal() + 1.0) <= 0.1 * out.tol
}

pub(super) fn plane_cylinder(f: &Frame, cyl: &Surface, out: &mut Out) {
    let Surface::Cylinder { f: g, r } = cyl else { unreachable!() };
    let c = f.z.dot(g.z);
    // Axis point nearest the region.
    let q = g.o + g.z * (out.region.center() - g.o).dot(g.z);
    if parallel(c.abs(), out) {
        let n = across(f.z, g.z);
        // Along the normal of the plane itself: its origin may be far away, and
        // along `n` the smallest tilt would count over all of that way.
        let h = (f.o - q).dot(f.z);
        if h.abs() >= r - out.tol {
            return;
        }
        let w = g.z.cross(n) * (r * r - h * h).sqrt();
        out.line(q + n * h + w, g.z);
        out.line(q + n * h - w, g.z);
        return;
    }
    if c.abs() < 0.02 {
        return stretched_conic(f, cyl, out);
    }
    let o = q + g.z * ((f.o - q).dot(f.z) / c);
    let minor = g.z.cross(f.z).unit();
    let major = minor.cross(f.z);
    out.closed(Curve::Ellipse { f: Frame { o, x: major, y: f.z.cross(major), z: f.z }, a: r / c.abs(), b: *r });
}

/// The section of a cylinder or cone `s` by a plane, for conics so long that
/// their own parameters say nothing about places within the region. Only the
/// two sides of it that run through the region are made, or one curve around
/// its tip.
fn stretched_conic(plane: &Frame, s: &Surface, out: &mut Out) {
    let (g, r, tan) = match s {
        Surface::Cylinder { f, r } => (f, *r, 0.0),
        Surface::Cone { f, r, sin, cos } => (f, *r, sin / cos),
        _ => unreachable!(),
    };
    let up = (out.region.center() - g.o).dot(g.z);
    let (q, r) = (g.o + g.z * up, r + up * tan);
    let reach = 0.6 * out.region.diagonal() + 10.0 * out.tol;
    // The plane passes the axis at the distance `h0 + k v`, `v` along the axis,
    // where the wall is at `r + tan v`. The curve is where the wall is farther
    // out, on both sides of the axis.
    let n = plane.z.reject(g.z);
    let (h0, k) = ((plane.o - q).dot(plane.z) / n.norm(), -plane.z.dot(g.z) / n.norm());
    let n = across(n, g.z);
    let side = g.z.cross(n);
    let (mut tip0, mut tip1) = (f64::NEG_INFINITY, f64::INFINITY);
    for (room, slope) in [(r - h0, tan - k), (r + h0, tan + k)] {
        let v = -room / slope;
        if slope > 0.0 {
            tip0 = tip0.max(v);
        } else if slope < 0.0 {
            tip1 = tip1.min(v);
        } else if room <= 0.0 {
            return;
        }
    }
    let (v0, v1) = (tip0.max(-reach), tip1.min(reach));
    if v0 >= v1 {
        return;
    }
    // An angle that is even between the ends. A curve that turns at a tip goes
    // there and back.
    let at = |v: f64, s: f64| {
        let (h, r) = (h0 + k * v, r + tan * v);
        let h = h.clamp(-r.abs(), r.abs());
        Some(q + g.z * v + n * h + side * (((r - h) * (r + h)).max(0.0).sqrt() * s))
    };
    let round = |x: f64| 0.5 * (1.0 - sin_cos(x * PI).1);
    let len = v1 - v0;
    let flat = Surface::Plane(*plane);
    let mut run = |f: &dyn Fn(f64) -> Option<Point>, x0: f64, x1: f64, closed: bool| {
        let mut br = Branches::default();
        let path = Path { at: f, marks: &Params::new, near: &|_| true, sides: (s, &flat), loose: None };
        branches::sample(&path, [x0, x1], closed, &out.region, &[], &mut br.curves);
        out.traced(s, &flat, br);
    };
    let sign = |x: f64| if x > 0.0 { 1.0 } else { -1.0 };
    match (v0 == tip0, v1 == tip1) {
        (false, false) => {
            for s in [1.0, -1.0] {
                run(&|x| at(v0 + len * x, s), 0.0, 1.0, false);
            }
        }
        (true, false) => run(&|x| at(v0 + len * x * x, sign(x)), -1.0, 1.0, false),
        (false, true) => run(&|x| at(v1 - len * x * x, sign(x)), -1.0, 1.0, false),
        (true, true) => run(&|x| at(v0 + len * round(x), sign(1.0 - x)), 0.0, 2.0, true),
    }
}

/// The direction of the part of `v` perpendicular to `z`. A second step takes
/// away the rounding of the first, which is large beside a part that is small.
fn across(v: Vec3, z: Vec3) -> Vec3 {
    v.reject(z).unit().reject(z).unit()
}

pub(super) fn plane_cone(f: &Frame, cone: &Surface, out: &mut Out) {
    let Surface::Cone { f: g, r, sin, cos } = cone else { unreachable!() };
    let apex = cone.apex().unwrap();
    let c = f.z.dot(g.z);
    let e = f.z.reject(g.z);
    let s = e.norm();
    let e = across(e, g.z);
    // The two rulings in the plane of symmetry are the ones that come closest to
    // the plane and go farthest beyond it. A cone that stays on one side only
    // touches.
    let from = (f.o - apex).dot(f.z);
    let (w1, w2) = (e * *sin + g.z * *cos, g.z * *cos - e * *sin);
    let (d1, d2) = (f.z.dot(w1), f.z.dot(w2));
    let near = out.region.dist2(apex).sqrt();
    let ends = [near, near + out.region.diagonal()].map(|v| [d1 * v - from, d2 * v - from]);
    let ends = ends.as_flattened();
    if ends.iter().all(|&h| h <= out.tol) || ends.iter().all(|&h| h >= -out.tol) {
        out.singular.extend((from.abs() <= out.tol).then_some(apex));
        return;
    }
    if from.abs() <= 0.1 * out.tol {
        // Rulings from the apex.
        let k = -c * cos / (s * sin);
        if k.abs() < 1.0 {
            let y = g.z.cross(e);
            let q = (1.0 - k * k).sqrt();
            for sg in [1.0, -1.0] {
                let w = (e * k + y * (q * sg)) * *sin + g.z * *cos;
                let r = out.region.grow(out.tol * 10.0 + 1e-3 * out.region.diagonal());
                if let Some((t0, t1)) = r.clip_line(apex, w, 0.0, f64::INFINITY) {
                    out.curves.push(SectionPiece {
                        curve: Curve::Line { o: apex, d: w },
                        t0,
                        t1,
                        closed: false,
                    });
                }
            }
        }
        out.singular.push(apex);
        return;
    }
    // Those two rulings again, but from the circle at the height of the region, because the
    // apex of a slender cone is far away. That of a flat cone is closer.
    let up = (out.region.center() - g.o).dot(g.z);
    let (q, wide) = (g.o + g.z * up, r + up * sin / cos);
    let h = (f.o - q).dot(f.z);
    let near_apex = apex.dist(f.o) <= wide.abs() + h.abs();
    let (q, r, h) = if near_apex { (apex, 0.0, from) } else { (q, wide, h) };
    let (t1, t2) = ((h - r * s) / d1, (h + r * s) / d2);
    // The radii where the rulings meet the plane, which are negative beyond the apex.
    let deep = h * sin + r * c * cos;
    let (n1, n2) = (deep / d1, deep / d2);
    if d1.abs().min(d2.abs()) < 1e-13 && d1.abs().max(d2.abs()) > 1e-6 {
        let (p, n, other) =
            if d1.abs() < d2.abs() { (q - e * r + w2 * t2, n2, w1) } else { (q + e * r + w1 * t1, n1, w2) };
        if n > 0.0 {
            let x = other.reject(f.z).unit();
            out.open(Curve::Parabola { f: Frame { o: p, x, y: f.z.cross(x), z: f.z }, focal: n * sin });
        }
        return;
    }
    let far = |t: f64| !(t.abs() <= 1e3 * (out.region.diagonal() + wide.abs()));
    if far(t1) || far(t2) {
        // Too long for a conic about a centre to be accurate.
        return stretched_conic(f, cone, out);
    }
    // With `f.z = s e + c g.z` the way between the two places is `2 cos deep / (d1 d2)`
    // times `x`. As a difference of the places it would have no digits left where the
    // conic is tiny next to the coordinates, or the cone so flat that both are opposite.
    // The square of the eccentricity is `1 - d1 d2 / cos²`.
    let (x, k) = (e * c - g.z * s, 1.0 / (d1 * d2));
    let mid = (g.z * (c * cos * cos) - e * (s * sin * sin)) * (h * k) - x * (r * s * sin * cos * k);
    let (o, a, b) = (q + mid, cos * deep * k, deep.abs() * k.abs().sqrt());
    let about = |x: Vec3| Frame { o, x, y: f.z.cross(x), z: f.z };
    if n1 > 0.0 && n2 > 0.0 {
        out.closed(Curve::Ellipse { f: about(x * a.signum()), a: a.abs(), b });
    } else if n1 * n2 < 0.0 {
        let side = if n1 > 0.0 { a } else { -a };
        out.open(Curve::Hyperbola { f: about(x * side.signum()), a: a.abs(), b });
    }
}

fn cylinder_cylinder(
    f: &Frame,
    r: f64,
    g: &Frame,
    q: f64,
    a: &Surface,
    b: &Surface,
    out: &mut Out,
) {
    let x = f.z.cross(g.z);
    let sin = x.norm();
    if parallel(sin, out) {
        // From the axis of the thinner one, for accuracy.
        let (f, r, g, q) = if r <= q { (f, r, g, q) } else { (g, q, f, r) };
        let o = f.o + f.z * (out.region.center() - f.o).dot(f.z);
        let d = (g.o - o).reject(f.z);
        let dist = d.norm();
        if let Some((k, w)) = circles(r, q, dist, out.tol) {
            let e = d / dist;
            out.line(o + e * k + f.z.cross(e) * w, f.z);
            out.line(o + e * k - f.z.cross(e) * w, f.z);
        }
        return;
    }
    let n = x / sin;
    let gap = (g.o - f.o).dot(n);
    if (r - q).abs() + gap.abs() <= 0.2 * out.tol {
        // Equal radii on crossing axes: two ellipses in the bisector planes.
        let d = g.o - f.o;
        let s = d.cross(g.z).dot(x) / (sin * sin);
        let o = f.o + f.z * s + n * (0.5 * gap);
        for m in [f.z - g.z, f.z + g.z] {
            let pl = Frame::from_z(o, m);
            plane_cylinder(&pl, a, out);
        }
        out.singular.push(o + n * r);
        out.singular.push(o - n * r);
        return;
    }
    // Sweep the thinner one, whose rulings all cross the other.
    if r <= q { ruled(a, b, out) } else { ruled(b, a, out) }
}

/// Where a circle of radius `r` meets one of radius `q >= r` that has its
/// centre at the distance `d`: how far from the centre of the small one towards
/// that of the other, and how far to both sides. The small numbers are never
/// the difference of large ones.
fn circles(r: f64, q: f64, d: f64, tol: f64) -> Option<(f64, f64)> {
    if d >= r + q - tol || d <= q - r + tol {
        return None;
    }
    let k = ((d - q) * (d + q) + r * r) / (2.0 * d);
    Some((k, ((r - k) * (r + k)).max(0.0).sqrt()))
}

// ---------------------------------------------------------------------------
// Surfaces of revolution about a common axis

/// Profile in the half plane (radius, height).
enum Profile {
    /// Points with `n . (rho, z) = c`.
    Line { n: (f64, f64), c: f64 },
    Circle { rho: f64, z: f64, r: f64 },
}

fn coaxial(a: &Surface, b: &Surface, out: &mut Out) -> bool {
    use Surface::*;
    if matches!((a, b), (Plane(_), Plane(_))) {
        return false;
    }
    // Pick the axis from the first surface that has one.
    let axis = match (a, b) {
        (Nurbs(_), _) | (_, Nurbs(_)) => return false,
        (Cylinder { f, .. } | Cone { f, .. } | Torus { f, .. }, _)
        | (_, Cylinder { f, .. } | Cone { f, .. } | Torus { f, .. }) => *f,
        (Sphere { f, .. }, Plane(g)) | (Plane(g), Sphere { f, .. }) => g.at(f.o),
        (Sphere { f, .. }, Sphere { f: g, .. }) => match (g.o - f.o).try_unit() {
            Some(z) => Frame::from_zx(f.o, z, f.x),
            None => return true,
        },
        (Plane(_), Plane(_)) => unreachable!(),
    };
    let (center, size) = (out.region.center(), out.region.diagonal());
    let eps = 0.1 * out.tol;
    let on_axis = |p: Point| (p - axis.o).reject(axis.z).norm() <= eps;
    // Whether a direction stays within `eps` of the axis from the place `p` on, over all
    // of the region.
    let along = |d: Vec3, p: Point| d.cross(axis.z).norm() * (size + center.dist(p)) <= eps;
    let same = |f: &Frame| {
        // The place on its axis beside the region. The origin may be far away.
        let p = f.o + f.z * (center - f.o).dot(f.z);
        along(f.z, p) && on_axis(p)
    };
    let profile = |s: &Surface| -> Option<Profile> {
        let h = (s.frame().o - axis.o).dot(axis.z);
        match s {
            // Its height is that at the axis, not at an origin far from it.
            Plane(f) => {
                let p = axis.o + axis.z * (center - axis.o).dot(axis.z);
                let up = (f.o - axis.o).dot(f.z) / axis.z.dot(f.z);
                along(f.z, p).then_some(Profile::Line { n: (0.0, 1.0), c: up })
            }
            Cylinder { f, r } => same(f).then_some(Profile::Line { n: (1.0, 0.0), c: *r }),
            Cone { f, r, sin, cos } => same(f).then(|| {
                let sg = f.z.dot(axis.z).signum();
                Profile::Line { n: (*cos, -sin * sg), c: r * cos - sin * sg * h }
            }),
            Sphere { f, r } => on_axis(f.o).then_some(Profile::Circle { rho: 0.0, z: h, r: *r }),
            Torus { f, major, minor } => (along(f.z, f.o) && on_axis(f.o))
                .then_some(Profile::Circle { rho: *major, z: h, r: *minor }),
            Nurbs(_) => None,
        }
    };
    let (Some(pa), Some(pb)) = (profile(a), profile(b)) else { return false };
    let mut hits: SmallVec<[(f64, f64); 4]> = SmallVec::new();
    let line_circle = |n: (f64, f64), c: f64, o: (f64, f64), r: f64, hits: &mut SmallVec<[(f64, f64); 4]>| {
        let h = c - (n.0 * o.0 + n.1 * o.1);
        if h.abs() < r - out.tol {
            let w = (r * r - h * h).sqrt();
            hits.push((o.0 + n.0 * h - n.1 * w, o.1 + n.1 * h + n.0 * w));
            hits.push((o.0 + n.0 * h + n.1 * w, o.1 + n.1 * h - n.0 * w));
        }
    };
    match (pa, pb) {
        (Profile::Line { n: n1, c: c1 }, Profile::Line { n: n2, c: c2 }) => {
            let det = n1.0 * n2.1 - n1.1 * n2.0;
            if det.abs() > 1e-12 {
                hits.push(((c1 * n2.1 - c2 * n1.1) / det, (n1.0 * c2 - n2.0 * c1) / det));
            }
        }
        (Profile::Line { n, c }, Profile::Circle { rho, z, r })
        | (Profile::Circle { rho, z, r }, Profile::Line { n, c }) => {
            line_circle(n, c, (rho, z), r, &mut hits)
        }
        (Profile::Circle { rho: x1, z: z1, r: r1 }, Profile::Circle { rho: x2, z: z2, r: r2 }) => {
            // A sphere's profile is a circle centred on the axis; only its half
            // with positive radius counts, which the filter below sees to.
            let ((x1, z1, r1), (x2, z2, r2)) =
                if r1 <= r2 { ((x1, z1, r1), (x2, z2, r2)) } else { ((x2, z2, r2), (x1, z1, r1)) };
            let (dx, dz) = (x2 - x1, z2 - z1);
            let d = (dx * dx + dz * dz).sqrt();
            if let Some((k, w)) = circles(r1, r2, d, out.tol) {
                let (ex, ez) = (dx / d, dz / d);
                hits.push((x1 + ex * k - ez * w, z1 + ez * k + ex * w));
                hits.push((x1 + ex * k + ez * w, z1 + ez * k - ex * w));
            }
        }
    }
    for (rho, z) in hits {
        let o = axis.o + axis.z * z;
        // Cones only count on their own side of the apex.
        let nappe = |s: &Surface| match s {
            Cone { f, .. } => (o - s.apex().unwrap()).dot(f.z) > -out.tol,
            _ => true,
        };
        if rho > out.tol && nappe(a) && nappe(b) {
            out.circle(o, axis.z, axis.x, rho);
        } else if rho.abs() <= out.tol && nappe(a) && nappe(b) {
            out.singular.push(o);
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Rulings against a quadric

/// `m |q|^2 - s z^2 - 2 l z = c`, where `z` is the height over `o` and `q` the
/// way from the axis. Heights and ways are kept apart, because they can be of
/// very different size.
pub(super) struct Quadric {
    o: Point,
    z: Vec3,
    m: f64,
    s: f64,
    l: f64,
    c: f64,
}

/// A few units of the last place of one.
const FEW: f64 = 32.0 * f64::EPSILON;

impl Quadric {
    /// The equation of a surface for places around `near`, up to about `size`
    /// away.
    pub fn new(s: &Surface, near: Point, size: f64) -> Option<Quadric> {
        match s {
            Surface::Cylinder { f, r } => {
                let o = f.o + f.z * (near - f.o).dot(f.z);
                Some(Quadric { o, z: f.z, m: 1.0, s: 0.0, l: 0.0, c: r * r })
            }
            Surface::Sphere { f, r } => {
                Some(Quadric { o: f.o, z: f.z, m: 1.0, s: -1.0, l: 0.0, c: r * r })
            }
            Surface::Cone { f, sin, cos, .. } => {
                let (o, r) = ring(s, near, size);
                let l = r * cos * sin;
                Some(Quadric { o, z: f.z, m: cos * cos, s: sin * sin, l, c: sq(r * cos) })
            }
            _ => None,
        }
    }
    /// The coefficients `a`, `b`, `c` of `a v^2 + 2 b v + c` along the line
    /// through `p` with the direction `w`.
    fn along(&self, p: Point, w: Vec3) -> (f64, f64, f64) {
        let d = p - self.o;
        let (dz, wz) = (d.dot(self.z), w.dot(self.z));
        let (q, x) = (d - self.z * dz, w - self.z * wz);
        (
            self.m * x.norm2() - self.s * wz * wz,
            self.m * q.dot(x) - (self.s * dz + self.l) * wz,
            self.m * q.norm2() - (self.s * dz + 2.0 * self.l) * dz - self.c,
        )
    }
    /// How much of `a`, `b` and `c` of [`Quadric::along`] can be rounding. The parts of
    /// `a` are squares of lengths that are known to a few units of the last place of
    /// one. A fixed limit would not do, because `a` counts by the square of the way
    /// along the line, and that can be millions.
    fn noise(&self, p: Point, w: Vec3) -> (f64, f64, f64) {
        let d = p - self.o;
        let (dz, wz) = (d.dot(self.z), w.dot(self.z));
        let (q, x) = ((d - self.z * dz).norm(), (w - self.z * wz).norm());
        let up = (self.s * dz).abs() + self.l.abs();
        (
            FEW * (self.m * x + (self.s * wz).abs()),
            FEW * (self.m * q + up),
            FEW * (self.m * q * q + 2.0 * up * dz.abs() + self.c),
        )
    }
    pub fn at(&self, p: Point) -> f64 {
        self.along(p, Vec3::ZERO).2
    }
    /// Half the second derivative along `x`.
    pub fn bend(&self, x: Vec3) -> Vec3 {
        let up = x.dot(self.z);
        (x - self.z * up) * self.m - self.z * (self.s * up)
    }
    /// Half the gradient at `p`.
    pub fn slope(&self, p: Point) -> Vec3 {
        self.bend(p - self.o) - self.z * self.l
    }
}

/// The point of the axis of a cylinder or cone at the height of `near`, and the
/// radius there. At a cone's apex when that is only a few times `size` away:
/// what is measured from farther off is not accurate.
fn ring(s: &Surface, near: Point, size: f64) -> (Point, f64) {
    let f = s.frame();
    let up = (near - f.o).dot(f.z);
    match s {
        Surface::Cylinder { r, .. } => (f.o + f.z * up, *r),
        Surface::Cone { r, sin, cos, .. } => {
            let at = r + up * sin / cos;
            if at <= 4.0 * size * sin {
                (s.apex().unwrap(), 0.0)
            } else {
                (f.o + f.z * up, at)
            }
        }
        _ => unreachable!(),
    }
}

pub(super) struct Rulings<'a> {
    a: &'a Surface,
    b: &'a Surface,
    /// The circle that all rulings start on, or the apex.
    o: Point,
    r: f64,
    q: Quadric,
    /// All rulings meet the other surface in infinity, as those of a cone do for
    /// another one with a parallel axis and the same angle. Then the equation is linear.
    flat: bool,
    /// Heights over `o` between which the region lies.
    lo: f64,
    hi: f64,
    limit: f64,
    /// A root near the region was left out, because rounding decides where it is.
    pub lost: Cell<bool>,
}

impl<'a> Rulings<'a> {
    pub fn new(a: &'a Surface, b: &'a Surface, region: &Aabb) -> Option<Self> {
        let c = region.center();
        let size = region.diagonal();
        let q = Quadric::new(b, c, size)?;
        let (o, r) = ring(a, c, size);
        let z = a.frame().z;
        let mid = (c - o).dot(z);
        let s = region.size();
        let half = 0.5 * (s.x * z.x.abs() + s.y * z.y.abs() + s.z * z.z.abs());
        let half = 1.05 * half + 1e-3 * region.diagonal();
        let limit = 1e3 * (region.diagonal() + mid.abs() + 1.0);
        let (lo, hi) = (mid - half, mid + half);
        let mut out = Rulings { a, b, o, r, q, flat: false, lo, hi, limit, lost: Cell::new(false) };
        // The first coefficient is a trigonometric polynomial of degree two.
        out.flat = (0..5).all(|i| {
            let (p, w) = out.ruling(TAU * i as f64 / 5.0);
            out.q.along(p, w).0.abs() <= out.q.noise(p, w).0
        });
        Some(out)
    }
    fn ruling(&self, u: f64) -> (Point, Vec3) {
        let (s, c) = sin_cos(u);
        let f = self.a.frame();
        let e = f.x * c + f.y * s;
        match self.a {
            Surface::Cone { sin, cos, .. } => (self.o + e * self.r, e * *sin + f.z * *cos),
            _ => (self.o + e * self.r, f.z),
        }
    }
    /// Coefficients of `a v^2 + 2 b v + c` along the ruling.
    fn coeffs(&self, u: f64) -> (f64, f64, f64) {
        self.on_ruling(self.ruling(u))
    }
    fn on_ruling(&self, (p, w): (Point, Vec3)) -> (f64, f64, f64) {
        let (a, b, c) = self.q.along(p, w);
        (if self.flat { 0.0 } else { a }, b, c)
    }
    /// Whether rounding decides where the root `v` is.
    ///
    /// Two cones can have rulings that are parallel. On the way there both roots go to
    /// infinity together, until the first two coefficients are nothing but rounding,
    /// and their quotient can be anything. When the third one is rounding as well, the
    /// two have the ruling in common, and every place on it is right.
    fn blind(&self, (p, w): (Point, Vec3), (a, b, c): (f64, f64, f64), v: f64) -> bool {
        // Nearly always the first coefficient is far above its rounding.
        if a.abs() > 100.0 * FEW || self.flat {
            return false;
        }
        let (na, nb, nc) = self.q.noise(p, w);
        let v = v.abs();
        na * v > 0.1 * (b.abs() + a.abs() * v) && c.abs() > nc + (2.0 * nb + na * v) * v
    }
    fn valid(&self, p: Point, v: f64) -> bool {
        let eps = 1e-9;
        // Not on the mirror image of a cone.
        v.abs() <= self.limit
            && match self.a {
                Surface::Cone { sin, .. } => self.r + (v + eps) * sin >= 0.0,
                _ => true,
            }
            && match self.b {
                Surface::Cone { f, .. } => (p - self.b.apex().unwrap()).dot(f.z) > -eps,
                _ => true,
            }
    }
}

impl Sweep for Rulings<'_> {
    fn reach(&self, u: f64) -> f64 {
        let (p, w) = self.ruling(u);
        let (a, b, c) = self.on_ruling((p, w));
        let d = b * b - a * c;
        let v = -b / a;
        // Where the roots merge too far away to matter, only the sign counts. One that
        // is rounding may not end a stretch.
        if self.blind((p, w), (a, b, c), v) {
            1.0
        } else if v.abs() <= self.limit {
            self.b.dist(p + w * v).abs().copysign(d)
        } else {
            1f64.copysign(d)
        }
    }
    fn poly(&self, u: f64) -> f64 {
        let (a, b, c) = self.coeffs(u);
        b * b - a * c
    }
    fn degree(&self) -> usize {
        2
    }
    fn root(&self, u: f64, s: i8) -> Option<Point> {
        let (p, w) = self.ruling(u);
        let (a, b, c) = self.on_ruling((p, w));
        let d = b * b - a * c;
        let v = if s == 0 || d <= 0.0 {
            -b / a
        } else {
            let r = d.sqrt();
            let q = if b > 0.0 { -b - r } else { -b + r };
            // Which of q/a and c/q is the root with +r on top.
            if (b > 0.0) == (s > 0) { c / q } else { q / a }
        };
        let x = p + w * v;
        if !self.valid(x, v) {
            return None;
        }
        if self.blind((p, w), (a, b, c), v) {
            if s != 0 && d > 0.0 && self.near(x) {
                self.lost.set(true);
            }
            return None;
        }
        Some(x)
    }
    fn poles(&self) -> Params {
        let cone = matches!(self.a, Surface::Cone { .. });
        if !cone && !self.flat {
            return Params::new();
        }
        let f = |u: f64| if self.flat { self.coeffs(u).1 } else { self.coeffs(u).0 };
        trig_zeros(f, if cone { 2 } else { 1 }, 1e-13)
    }
    /// Where the other surface crosses the circles at the two ends of the
    /// region.
    fn marks(&self) -> Params {
        let f = self.a.frame();
        let slope = if let Surface::Cone { sin, cos, .. } = self.a { sin / cos } else { 0.0 };
        let mut out = Params::new();
        for h in [self.lo, self.hi] {
            let (o, r) = (self.o + f.z * h, self.r + h * slope);
            if r > 0.0 {
                let at = |u: f64| {
                    let (s, c) = sin_cos(u);
                    self.q.at(o + (f.x * c + f.y * s) * r)
                };
                out.extend(trig_zeros(at, 2, 0.0));
            }
        }
        out
    }
    fn near(&self, p: Point) -> bool {
        (self.lo..=self.hi).contains(&(p - self.o).dot(self.a.frame().z))
    }
    fn sides(&self) -> (&Surface, &Surface) {
        (self.a, self.b)
    }
}

/// The zeros of a trigonometric polynomial over a whole turn.
fn trig_zeros(f: impl Fn(f64) -> f64, degree: usize, tol: f64) -> Params {
    let mut turning = Params::new();
    trig_turning_params(&f, degree, 0.0, TAU, 0.1 * tol, &mut turning);
    zeros(f, 0.0, TAU, &turning, tol).points().iter().map(|z| z.t).collect()
}

/// `a` is a cylinder or cone, `b` any quadric.
fn ruled(a: &Surface, b: &Surface, out: &mut Out) {
    if from_apex(a, b, out) {
        return;
    }
    let sweep = Rulings::new(a, b, &out.region).expect("the other surface is a quadric");
    let br = branches::trace(&sweep, &out.region, out.tol);
    out.traced(a, b, br);
    out.lost |= sweep.lost.get();
}

// ---------------------------------------------------------------------------
// Circles of latitude of a torus against a plane or sphere

/// The equation of a plane or sphere on a torus, half the square of the
/// distance from the centre for a sphere. Around the axis of the torus it goes
/// like a cosine, from the direction `e` on.
struct OnTube<'a> {
    t: &'a Surface,
    b: &'a Surface,
    f: &'a Frame,
    major: f64,
    minor: f64,
    /// Direction in the equator plane towards which the distance to `b` rises.
    e: Vec3,
    y: Vec3,
    amp: f64,
}

impl<'a> OnTube<'a> {
    fn new(t: &'a Surface, b: &'a Surface) -> Self {
        let Surface::Torus { f, major, minor } = t else { unreachable!() };
        let dir = match b {
            Surface::Plane(g) => g.z.reject(f.z),
            _ => (f.o - b.frame().o).reject(f.z),
        };
        let amp = dir.norm();
        let e = if amp > 0.0 { dir / amp } else { f.x };
        OnTube { t, b, f, major: *major, minor: *minor, e, y: f.z.cross(e), amp }
    }
    fn at(&self, rho: f64, z: f64, cos: f64, sin: f64) -> Point {
        self.f.o + (self.e * cos + self.y * sin) * rho + self.f.z * z
    }
    /// The radius and height of the circle at the angle `v` of the tube, and the
    /// least and the largest value on it.
    fn ring(&self, v: f64) -> (f64, f64, f64, f64) {
        let (s, c) = sin_cos(v);
        let (rho, z) = (self.major + self.minor * c, self.minor * s);
        let (lo, hi) = match self.b {
            Surface::Plane(g) => {
                let k = (self.f.o - g.o).dot(g.z) + z * self.f.z.dot(g.z);
                (k - rho * self.amp, k + rho * self.amp)
            }
            Surface::Sphere { f: g, r } => {
                let h = z + (self.f.o - g.o).dot(self.f.z);
                // Each a difference of lengths, not of squares, because the
                // torus and the sphere can be of very different size.
                let half = |x: f64| {
                    let d = (h * h + x * x).sqrt();
                    0.5 * (d - r) * (d + r)
                };
                (half(self.major - self.amp + self.minor * c), half(rho + self.amp))
            }
            _ => unreachable!(),
        };
        (rho, z, lo, hi)
    }
}

/// The circles around the axis of a torus.
struct Tube<'a>(OnTube<'a>);

impl Sweep for Tube<'_> {
    fn reach(&self, v: f64) -> f64 {
        let (rho, z, lo, hi) = self.0.ring(v);
        // The surface ends at the axis, where a tube that crosses it goes on.
        let g = if rho > 0.0 { -lo * hi } else { -1.0 };
        let p = self.0.at(rho, z, if lo + hi > 0.0 { -1.0 } else { 1.0 }, 0.0);
        self.0.b.dist(p).abs().copysign(g)
    }
    fn poly(&self, v: f64) -> f64 {
        let (_, _, lo, hi) = self.0.ring(v);
        -lo * hi
    }
    fn degree(&self) -> usize {
        2
    }
    fn root(&self, v: f64, s: i8) -> Option<Point> {
        let (rho, z, lo, hi) = self.0.ring(v);
        let (c, sn) = if s == 0 {
            (if lo + hi > 0.0 { -1.0 } else { 1.0 }, 0.0)
        } else {
            // Squares of the cosine and sine of half the angle.
            let (a, b) = (hi.max(0.0), (-lo).max(0.0));
            let sum = (a + b).max(1e-300);
            ((b - a) / sum, 2.0 * (a * b).sqrt() / sum * s as f64)
        };
        Some(self.0.at(rho, z, c, sn))
    }
    fn sides(&self) -> (&Surface, &Surface) {
        (self.0.t, self.0.b)
    }
}

/// The circles of the tube of a torus, for a plane or sphere that is almost
/// coaxial with it. That meets the circles around the axis at next to no angle.
struct Hoops<'a>(OnTube<'a>);

impl Hoops<'_> {
    /// The equation is `h cos(v - v0) = c` on the circle at the angle `u`.
    fn hoop(&self, u: f64) -> (f64, f64, f64) {
        let t = &self.0;
        let across = t.amp * sin_cos(u).1;
        let (a, b, c) = match t.b {
            Surface::Plane(g) => {
                (across, t.f.z.dot(g.z), (g.o - t.f.o).dot(g.z) - t.major * across)
            }
            Surface::Sphere { f: g, r } => {
                let q = t.f.o - g.o;
                let k = q.norm2() + sq(t.major) + sq(t.minor) - r * r;
                (t.major + across, q.dot(t.f.z), -0.5 * k - t.major * across)
            }
            _ => unreachable!(),
        };
        (atan2(b, a), t.minor * (a * a + b * b).sqrt(), c)
    }
    fn at(&self, u: f64, v: f64) -> Option<Point> {
        let ((s, c), (sv, cv)) = (sin_cos(u), sin_cos(v));
        let rho = self.0.major + self.0.minor * cv;
        (rho >= 0.0).then(|| self.0.at(rho, self.0.minor * sv, c, s))
    }
}

impl Sweep for Hoops<'_> {
    fn reach(&self, u: f64) -> f64 {
        let (v0, h, c) = self.hoop(u);
        let p = self.at(u, if c > 0.0 { v0 } else { v0 + PI });
        p.map_or(1.0, |p| self.0.b.dist(p).abs()).copysign((h - c) * (h + c))
    }
    fn poly(&self, u: f64) -> f64 {
        let (_, h, c) = self.hoop(u);
        (h - c) * (h + c)
    }
    fn degree(&self) -> usize {
        2
    }
    fn root(&self, u: f64, s: i8) -> Option<Point> {
        let (v0, h, c) = self.hoop(u);
        let way = atan2(((h - c) * (h + c)).max(0.0).sqrt(), c);
        let way = if s == 0 { if c > 0.0 { 0.0 } else { PI } } else { way * s as f64 };
        self.at(u, v0 + way)
    }
    fn sides(&self) -> (&Surface, &Surface) {
        (self.0.t, self.0.b)
    }
}

fn tube(t: &Surface, b: &Surface, out: &mut Out) {
    let Surface::Torus { f, major, minor } = t else { unreachable!() };
    if let Surface::Plane(g) = b
        && parallel(g.z.dot(f.z).abs(), out)
        && (f.o - g.o).dot(g.z).abs() <= 0.1 * out.tol
    {
        // The plane holds the axis: it cuts the tube square.
        let x = f.z.cross(g.z).unit();
        for s in [1.0, -1.0] {
            let (o, x) = (f.o + x * (major * s), x * s);
            if major.abs() >= *minor {
                out.circle(o, g.z, x, *minor);
                continue;
            }
            // The tube crosses the axis, and the surface ends there.
            let t = crate::math::acos(-major / minor);
            let curve = Curve::Circle { f: Frame::from_zx(o, g.z, x), r: *minor };
            out.singular.push(f.o + f.z * (minor * sin_cos(t).0 * s));
            if curve.bbox(-t, t).overlaps(&out.region.grow(out.tol)) {
                out.curves.push(SectionPiece { curve, t0: -t, t1: t, closed: false });
            }
        }
        return;
    }
    if let Surface::Sphere { f: g, r } = b {
        let q = f.to_local(g.o);
        let off = crate::math::hypot(crate::math::hypot(q.x, q.y) - major, q.z);
        if (r - minor).abs() + off <= 0.5 * out.tol {
            // The sphere fills the tube. Farther off its centre circle, they cross
            // beside the circle where they would touch.
            return;
        }
    }
    let on = OnTube::new(t, b);
    // How fast the equation changes across the tube.
    let across = match b {
        Surface::Plane(_) => 1.0,
        _ => major.abs().max((f.o - b.frame().o).dot(f.z).abs()),
    };
    let br = if on.amp * (major.abs() + minor) < 1e-3 * minor * across {
        branches::trace(&Hoops(on), &out.region, out.tol)
    } else {
        branches::trace(&Tube(on), &out.region, out.tol)
    };
    out.traced(t, b, br);
}

// ---------------------------------------------------------------------------
// A torus against everything else

/// The points of torus `t`, seen from surface `b`.
struct OnTorus<'a> {
    t: &'a Surface,
    /// The other sheet of a torus that crosses its own axis. The equation
    /// holds there too, but only `t` is part of the surface.
    twin: Option<Surface>,
    b: &'a Surface,
    region: &'a Aabb,
    tol: f64,
}

impl<'a> OnTorus<'a> {
    fn new(t: &'a Surface, b: &'a Surface, out: &'a Out) -> Self {
        let Surface::Torus { f, major, minor } = t else { unreachable!() };
        let twin = (major.abs() < *minor)
            .then(|| Surface::Torus { f: *f, major: -major, minor: *minor });
        OnTorus { t, twin, b, region: &out.region, tol: out.tol }
    }

    /// The parts of a turn around the axis and around the tube that hold every
    /// point in the region. On a whole turn, a small region of a very large
    /// torus would be lost between two steps of the grid. The grid starts at
    /// another place for each `turn`, so that nothing special lies on its lines.
    fn axes(&self, turn: f64) -> [Axis; 2] {
        let Surface::Torus { f, major, minor } = self.t else { unreachable!() };
        let (c, r) = (self.region.center() - f.o, 0.5 * self.region.diagonal() + self.tol);
        let (x, y, z) = (c.dot(f.x), c.dot(f.y), c.dot(f.z));
        let rho = (x * x + y * y).sqrt();
        let out = (sq(rho - major) + z * z).sqrt();
        // Past its own axis a tube is on the other side.
        let around = if major < minor { 0.0 } else { rho };
        [
            arc(atan2(y, x), r / around, turn, turn),
            arc(atan2(z, rho - major), r / out, turn, turn * 0.83 - PI),
        ]
    }

    /// The apex of the other surface, if it is on the torus.
    fn tip(&self) -> Option<Point> {
        self.b.apex().filter(|x| self.t.dist(*x).abs() <= self.tol)
    }

    /// Puts the apex at the ends of a curve that lead into it, with the direction
    /// there and with nodes close to it.
    fn join_apex(&self, c: &mut Traced, x: Point) {
        if c.closed {
            return;
        }
        let ways = rulings_along(self.b, self.t.normal(x));
        let gap = self.t.dist(x).abs();
        let place = |p: Point| {
            Place::new(p, self.t.normal(p).cross(self.b.normal(p)), 0.0)
        };
        let mut ends = [None; 2];
        for last in [false, true] {
            if last {
                c.points.reverse();
            }
            if c.points[0].dist(x) <= 1e-6 {
                let to = |p: Point| (p - x).unit();
                let near = |a: &&Vec3, b: &&Vec3| {
                    a.dot(to(c.points[1])).total_cmp(&b.dot(to(c.points[1])))
                };
                let Some(&d) = ways.iter().max_by(near) else { continue };
                let tip = Place { d, ..place(x) };
                // Halve the first step until the cubic there is good by itself.
                for _ in 0..40 {
                    let p = tip.cubic(&place(c.points[1]), 0.5);
                    if self.t.dist(p).abs().max(self.b.dist(p).abs()) <= 2.0 * gap + 1e-10 {
                        break;
                    }
                    c.points.insert(1, land(self.t, self.b, p));
                }
                c.points[0] = x;
                ends[last as usize] = Some(if last { -d } else { d });
            }
            if last {
                c.points.reverse();
            }
        }
        if ends != [None; 2] {
            let n = c.points.len();
            c.fixed = vec![None; n];
            (c.fixed[0], c.fixed[n - 1]) = (ends[0], ends[1]);
        }
    }

    /// Finds the curves, given the control values of the equation.
    fn trace<const N: usize>(
        &self,
        axes: [Axis; 2],
        nets: Vec<Net<N, 5>>,
        pinned: Option<u32>,
    ) -> Option<net::Traced> {
        let far = self.region.min.abs().max_elem().max(self.region.max.abs().max_elem());
        let Surface::Torus { major, minor, .. } = self.t else { unreachable!() };
        let mut tracer = Tracer::<_, N, 5>::new(self, axes, nets, self.tol);
        if let Some(x) = self.tip() {
            tracer.known.push(self.t.invert(x));
        }
        // Points on the torus are no more accurate than this.
        tracer.noise = tracer.noise.max(1e-15 * (far + major.abs() + minor));
        tracer.pinned = pinned;
        tracer.run()
    }
}

/// The part of a turn within an angle with the sine `sin` on both sides of `at`,
/// and a little more, or a whole turn from `lo` on.
fn arc(at: f64, sin: f64, turn: f64, lo: f64) -> Axis {
    if sin < 0.7 {
        let h = asin(sin);
        return Axis { lo: at - h * (1.1 + 0.1 * turn), step: 2.3 * h, count: 1, angle: true, periodic: false };
    }
    Axis { lo, step: TAU / 4.0, count: 4, angle: true, periodic: true }
}

impl Shape for OnTorus<'_> {
    fn sides(&self) -> (&Surface, &Surface) {
        (self.t, self.b)
    }
    fn point(&self, uv: Vec2) -> Point {
        self.t.eval(uv)
    }
    fn gap(&self, p: Point) -> f64 {
        let d = self.b.dist(p);
        // The equation of a cone holds on its mirror image too.
        match self.b.apex() {
            Some(x) => d.abs().min(self.b.dist(x * 2.0 - p).abs()),
            None => d,
        }
    }
    fn along(&self, p: Point) -> Vec3 {
        let t = match &self.twin {
            Some(x) if x.dist(p).abs() < self.t.dist(p).abs() => x,
            _ => self.t,
        };
        t.normal(p).cross(self.b.normal(p))
    }
    fn speeds(&self, c: Vec2, h: Vec2) -> (f64, f64) {
        let Surface::Torus { major, minor, .. } = self.t else { unreachable!() };
        // The widest circle in the range. Past the axis of a torus that crosses
        // itself the circles grow again.
        let v = wrap_angle(c.y, -PI).abs();
        let (near, far) = ((v - h.y).max(0.0), (v + h.y).min(PI));
        let rho = |v: f64| (major + minor * sin_cos(v).1).abs();
        (rho(near).max(rho(far)), *minor)
    }
    fn curvature(&self, p: Point) -> f64 {
        let own = self.t.max_curvature(p);
        // Curves leave the apex of a cone along its rulings, however sharp it is.
        let tip = self.b.apex().is_some_and(|x| x.dist(p) <= 10.0 * self.tol);
        own + if tip { 3.0 * own } else { self.b.max_curvature(p) }
    }
    fn wanted(&self, p: Point, r: f64) -> bool {
        let r = r + self.tol;
        self.region.dist2(p) <= r * r
            && self.b.apex().is_none_or(|x| (p - x).dot(self.b.frame().z) >= -r)
    }
    /// Not on the mirror image of a cone or the other sheet of a torus.
    fn real(&self, p: Point) -> bool {
        self.t.dist(p).abs().max(self.b.dist(p).abs()) <= 1e-6 * (1.0 + p.norm())
            && self.b.apex().is_none_or(|x| (p - x).dot(self.b.frame().z) >= -self.tol)
    }
}

/// On a torus, the equation of any quadric or torus is a trigonometric
/// polynomial of degree two in both angles.
fn torus_general(t: &Surface, b: &Surface, out: &mut Out) {
    if let Some(u) = touching_circle(t, b, out) {
        return beside_circle(t, b, u, out);
    }
    // An apex that is off the torus by little more than the tolerance is neither on
    // it nor clear of it.
    let off = b.apex().map_or(0.0, |x| t.dist(x).abs());
    if off > out.tol && off <= 10.0 * out.tol {
        out.lost = true;
        return;
    }
    let shape = OnTorus::new(t, b, out);
    for turn in [0.1371, 0.4219, 0.6173] {
        let axes = shape.axes(turn);
        let nets = trig_nets(&axes, |uv| b.implicit(t.eval(uv)));
        let Some(got) = shape.trace(axes, nets, None) else { continue };
        let mut curves = Vec::new();
        for l in got.lines {
            let points = l.points.iter().map(|&p| land(t, b, p)).collect();
            let mut c = Traced::new(points, l.closed);
            if let Some(x) = shape.tip() {
                shape.join_apex(&mut c, x);
            }
            curves.push(c);
        }
        let mut crossings = got.crossings;
        crossings.retain(|p| shape.real(*p));
        return out.traced(t, b, Branches { curves, crossings, lost: false });
    }
    out.lost = true;
}

/// The angle `u` at which `b` touches the torus along a whole circle of the
/// tube, as at the joint of two bends of a pipe. It may be off that by so little
/// that nowhere on the torus half the tolerance is reached.
fn touching_circle(t: &Surface, b: &Surface, out: &Out) -> Option<f64> {
    let Surface::Torus { f, major, minor } = t else { unreachable!() };
    let eps = 0.25 * out.tol;
    // The correction for a slope is half of what the slope adds up to.
    let reach = 0.5 * (major + minor);
    // A point of the centre circle, if the tube of `b` runs through it in the
    // direction of that circle.
    let through = |p: Point, d: Vec3| {
        let x = p - f.o;
        ((x.norm() - major).abs() <= eps
            && x.dot(f.z).abs() <= eps
            && d.dot(f.z).abs() * reach <= eps
            && d.dot(x.unit()).abs() * reach <= eps)
            .then(|| atan2(x.dot(f.y), x.dot(f.x)))
    };
    match b {
        Surface::Cylinder { f: g, r } => {
            let p = g.o + g.z * (f.o - g.o).dot(g.z);
            ((r - minor).abs() <= eps).then(|| through(p, g.z))?
        }
        Surface::Torus { f: g, major: other, minor: r } => {
            if (r - minor).abs() > eps {
                return None;
            }
            // Towards the common point, seen from the centre of `b`. For parallel axes it
            // is on the line between the centres.
            let ways = [f.z.cross(g.z).cross(g.z), f.o - g.o];
            ways.into_iter().filter_map(|e| e.try_unit()?.reject(g.z).try_unit()).find_map(|e| {
                [e, -e].into_iter().find_map(|e| through(g.o + e * *other, g.z.cross(e)))
            })
        }
        _ => None,
    }
}

/// Intersects a torus with a surface that touches it along the circle at `u`.
/// The equation has a double zero there. Without that factor it describes the
/// curves in which the surfaces pass through each other.
fn beside_circle(t: &Surface, b: &Surface, u: f64, out: &mut Out) {
    let shape = OnTorus::new(t, b, out);
    let f = |u: f64, v: f64| b.implicit(t.eval(vec2(u, v)));
    // The value and the slope across the circle, which are zero for surfaces that
    // touch there exactly. Without them the equation has the factor. The slope of a
    // polynomial of degree two comes from two differences.
    let rest = |v: f64| {
        let half = |h: f64| 0.5 * (f(u + h, v) - f(u - h, v));
        let (far, near) = (half(FRAC_PI_2), half(FRAC_PI_4));
        (f(u, v), far + 2.0 * (near - FRAC_1_SQRT_2 * far))
    };
    for turn in [0.1371, 0.4219, 0.6173] {
        let mut axes = shape.axes(turn);
        // The circle has to be on a line of the grid, if it is in there.
        let a = &mut axes[0];
        let mut pinned = None;
        if a.periodic {
            (a.lo, pinned) = (u, Some(0));
        } else {
            let before = wrap_angle(u, a.lo) - a.lo;
            if before < a.step {
                a.step = before.max(a.step - before);
                (a.lo, a.count, pinned) = (u - a.step, 2, Some(1));
            }
        }
        let nets = trig_nets(&axes, |x| {
            let (value, slope) = rest(x.y);
            // No smaller polynomial of degree two has this slope at `u`.
            f(x.x, x.y) - value - 0.5 * slope * sin_cos(2.0 * (x.x - u)).0
        });
        let nets = nets.iter().enumerate().map(|(k, n)| {
            let from = 0.5 * (axes[0].lo - u + axes[0].step * (k as u32 / axes[1].count) as f64);
            without_square(n, sin_cos(from).0, sin_cos(from + 0.5 * axes[0].step).0)
        });
        let Some(got) = shape.trace(axes, nets.collect(), pinned) else { continue };
        let mut curves = Vec::new();
        for l in got.lines {
            // Cut the curve where it crosses the circle.
            let mut pts = l.points;
            let first = pts.iter().position(|p| got.pins.contains(p));
            if let (true, Some(k)) = (l.closed, first) {
                pts.pop();
                pts.rotate_left(k);
                pts.push(pts[0]);
            }
            let closed = l.closed && first.is_none();
            let mut from = 0;
            for i in 1..pts.len() {
                let pin = got.pins.contains(&pts[i]);
                if pin || i + 1 == pts.len() {
                    let part = pts[from..=i].iter();
                    let place = |p: &Point| if got.pins.contains(p) { *p } else { land(t, b, *p) };
                    curves.push(Traced::new(part.map(place).collect(), closed));
                    from = i;
                }
            }
        }
        let mut crossings = got.crossings;
        crossings.extend(got.pins);
        return out.traced(t, b, Branches { curves, crossings, lost: false });
    }
    out.lost = true;
}

/// Divides control values of degree four in the first angle by the square of
/// a linear form with the values `a` and `b` at the ends of the interval.
fn without_square(net: &Net<5, 5>, a: f64, b: f64) -> Net<3, 5> {
    const C2: [f64; 3] = [1.0, 2.0, 1.0];
    const C4: [f64; 5] = [1.0, 4.0, 6.0, 4.0, 1.0];
    let square = [a * a, a * b, b * b];
    // Multiplication by the square, as a matrix.
    let mut m = [[0.0; 3]; 5];
    for (i, s) in square.iter().enumerate() {
        for j in 0..3 {
            m[i + j][j] = C2[i] * s * C2[j] / C4[i + j];
        }
    }
    // Least squares, because the five equations agree up to rounding.
    let dot = |f: &dyn Fn(usize) -> f64, g: &dyn Fn(usize) -> f64| -> f64 {
        (0..5).map(|k| f(k) * g(k)).sum()
    };
    let mut n = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            n[i][j] = dot(&|k| m[k][i], &|k| m[k][j]);
        }
    }
    let rows = n.map(|r| vec3(r[0], r[1], r[2]));
    let det = rows[0].dot(rows[1].cross(rows[2]));
    let mut out = [[0.0; 5]; 3];
    for l in 0..5 {
        let rhs: [f64; 3] = std::array::from_fn(|i| dot(&|k| m[k][i], &|k| net[k][l]));
        let x = rows[1].cross(rows[2]) * rhs[0]
            + rows[2].cross(rows[0]) * rhs[1]
            + rows[0].cross(rows[1]) * rhs[2];
        for (o, v) in out.iter_mut().zip([x.x, x.y, x.z]) {
            o[l] = v / det;
        }
    }
    out
}

/// Control values of a trigonometric polynomial of degree two in both angles.
fn trig_nets(axes: &[Axis; 2], f: impl Fn(Vec2) -> f64) -> Vec<Net<5, 5>> {
    let xs = nodes(4);
    // A place in a base interval, and the fourth power of the length of the
    // mixture of its two ends, which turns values into homogeneous ones.
    let place = |a: &Axis, i: u32, s: f64| {
        let (sn, cs) = sin_cos(0.5 * a.step);
        let (x, y) = (1.0 - s + s * cs, s * sn);
        let u = a.lo + a.step * i as f64 + 2.0 * atan2(y, x);
        (u, sq(x * x + y * y))
    };
    let mut nets = Vec::with_capacity((axes[0].count * axes[1].count) as usize);
    for i in 0..axes[0].count {
        for j in 0..axes[1].count {
            let mut net = [[0.0; 5]; 5];
            for (k, r) in net.iter_mut().enumerate() {
                let (u, wu) = place(&axes[0], i, xs[k]);
                for (l, c) in r.iter_mut().enumerate() {
                    let (v, wv) = place(&axes[1], j, xs[l]);
                    *c = f(vec2(u, v)) * wu * wv;
                }
                *r = bernstein(r);
            }
            for l in 0..5 {
                let col: [f64; 5] = bernstein(&std::array::from_fn(|k| net[k][l]));
                for k in 0..5 {
                    net[k][l] = col[k];
                }
            }
            nets.push(net);
        }
    }
    nets
}

/// Moves `p`, which is close to both surfaces, onto both.
fn land(a: &Surface, b: &Surface, p: Point) -> Point {
    let mut q = p;
    let ((mut da, mut na), (mut db, mut nb)) = (a.near(q), b.near(q));
    for _ in 0..8 {
        let c = na.dot(nb);
        let (det, err) = (1.0 - c * c, da.abs().max(db.abs()));
        if err < 1e-15 * (1.0 + q.norm()) || det < 1e-10 {
            break;
        }
        let way = na * ((da - c * db) / det) + nb * ((db - c * da) / det);
        // Next to an apex a full step can lead away.
        let better = [1.0, 0.5, 0.25, 0.125].into_iter().find_map(|k| {
            let q = q - way * k;
            let (x, y) = (a.near(q), b.near(q));
            (x.0.abs().max(y.0.abs()) < err).then_some((q, x, y))
        });
        let Some(next) = better else { break };
        (q, (da, na), (db, nb)) = next;
    }
    if q.dist(p) < 1e-6 * (1.0 + p.norm()) { q } else { p }
}

/// Real solutions of a line against a quadric, for callers that want a ray.
pub fn line_quadric(o: Point, d: Vec3, s: &Surface) -> SmallVec<[f64; 2]> {
    match s {
        Surface::Plane(f) => {
            let k = d.dot(f.z);
            if k == 0.0 { smallvec![] } else { smallvec![(f.o - o).dot(f.z) / k] }
        }
        _ => {
            // Start from the point nearest the axis or the centre, for accuracy.
            let (f, w) = (s.frame(), s.frame().o - o);
            let ball = matches!(s, Surface::Sphere { .. });
            let x = if ball { d } else { d.reject(f.z) };
            let x = if x.norm2() > 1e-12 * d.norm2() { x } else { d };
            let t0 = w.dot(x) / x.norm2();
            let from = |p: Point| Quadric::new(s, p, 0.0).map(|q| q.along(p, d));
            let Some((a, b, c)) = from(o + d * t0) else { return smallvec![] };
            let mut out = quadratic(a, 2.0 * b, c);
            for t in &mut out {
                // Read again from the place itself. The start of a line almost along
                // the axis can be so far away that it is not known well.
                *t += t0;
                let Some((a, b, c)) = from(o + d * *t) else { continue };
                let step = c / (b + (b * b - a * c).sqrt().copysign(b));
                *t -= if step.is_finite() { step } else { 0.0 };
            }
            if let Some(apex) = s.apex() {
                // A line steeper than the wall meets each half of the double cone once,
                // and a flatter one meets the same half twice. So heights that are only
                // rounding, next to the tip, cannot lose one of two places.
                let up = |t: f64| (o + d * t - apex).dot(f.z);
                match out[..] {
                    [t, u] if a < 0.0 => out = smallvec![if up(t) > up(u) { t } else { u }],
                    [t, u] if up(t) + up(u) < 0.0 => out.clear(),
                    [t] if up(t) < 0.0 => out.clear(),
                    _ => {}
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec::vec3;

    fn big() -> Aabb {
        Aabb { min: Vec3::splat(-20.0), max: Vec3::splat(20.0) }
    }

    fn check(a: &Surface, b: &Surface) -> (usize, usize) {
        let SurfacePair::Meets { curves, singular } = intersect_surfaces(a, b, &big(), 1e-7) else {
            panic!("coincident")
        };
        for c in &curves {
            for i in 0..=200 {
                let t = c.t0 + (c.t1 - c.t0) * i as f64 / 200.0;
                let p = c.curve.eval(t);
                let e = a.dist(p).abs().max(b.dist(p).abs());
                assert!(e < 1e-9, "{a:?} {b:?} at {t}: {e} {p:?}");
            }
        }
        (curves.len(), singular.len())
    }

    #[test]
    fn surfaces_that_touch_along_a_tube_circle() {
        let t = |f: Frame, major: f64| Surface::Torus { f, major, minor: 1.0 };
        let bend = t(Frame::WORLD, 4.0);
        let end = vec3(4.0, 0.0, 0.0);
        // A straight pipe, an S-bend, bends out of the plane, and a tighter one.
        let pipe = Surface::Cylinder { f: Frame::from_z(end, Vec3::Y), r: 1.0 };
        let others = [
            pipe,
            t(Frame::WORLD.at(vec3(8.0, 0.0, 0.0)), 4.0),
            t(Frame::from_z(vec3(4.0, 0.0, 3.0), Vec3::X), 3.0),
            t(Frame::from_z(end + vec3(1.5, 0.0, 1.5), vec3(1.0, 0.0, -1.0)), 1.5 * 2f64.sqrt()),
            t(Frame::WORLD.at(vec3(1.5, 0.0, 0.0)), 2.5),
        ];
        for o in others {
            for (a, b) in [(&bend, &o), (&o, &bend)] {
                let (curves, singular) = check(a, b);
                assert!(curves >= 2 && singular == 2, "{b:?}: {curves} {singular}");
                covers_grid(a, b, (-PI, PI));
            }
        }
        let ball = Surface::Sphere { f: Frame::WORLD.at(end), r: 1.0 };
        assert_eq!(check(&bend, &ball), (0, 0));
    }

    /// Tubes that cross the axis leave an outer sheet with two dimples and an
    /// inner one like a barrel, which a negative major radius stands for.
    #[test]
    fn tori_that_cross_their_own_axis() {
        let at = |x: f64, y: f64, z: f64| Frame::WORLD.at(vec3(x, y, z));
        let lean = vec3(0.4, 0.1, 1.0);
        for (major, minor) in [(2.0, 3.0), (-2.0, 3.0), (0.5, 3.0), (-9.0, 10.0)] {
            let t = Surface::Torus { f: Frame::WORLD, major, minor };
            let half = crate::math::acos(-major / minor);
            let mut others = Vec::new();
            for (x, y) in [(-2.0, 1.0), (-2.0, 0.5), (-1.0, 1.0), (0.3, 0.2), (3.2, 0.0)] {
                others.push(Surface::Cylinder { f: at(x, y, 0.0), r: 3.0 });
                others.push(Surface::Cylinder { f: Frame::from_z(vec3(x, y, 0.4), lean), r: 0.7 });
                others.push(Surface::Sphere { f: at(x, y, 0.3), r: 2.0 });
                others.push(Surface::plane(vec3(x, y, 0.3), lean));
                others.push(Surface::plane(vec3(0.0, 0.0, 0.0), vec3(x, y, 0.0)));
                others.push(Surface::cone(at(x, y, -4.0), 1.0, 0.4));
                others.push(Surface::Torus { f: at(x, y, 0.2), major: 1.5, minor: 0.5 });
            }
            for o in others {
                check(&t, &o);
                covers_grid(&t, &o, (1e-6 - half, half - 1e-6));
            }
        }
    }

    /// Compares the traced curves with sign changes seen on a dense grid.
    fn covers_grid(a: &Surface, b: &Surface, vr: (f64, f64)) {
        let SurfacePair::Meets { curves, .. } = intersect_surfaces(a, b, &big(), 1e-7) else {
            panic!()
        };
        let n = 60;
        for i in 0..n {
            for j in 0..n {
                let u = TAU * i as f64 / n as f64 + 0.01;
                let (v0, v1) = (
                    vr.0 + (vr.1 - vr.0) * j as f64 / n as f64,
                    vr.0 + (vr.1 - vr.0) * (j + 1) as f64 / n as f64,
                );
                let g = |v: f64| b.dist(a.eval(vec2(u, v)));
                if (g(v0) > 0.0) == (g(v1) > 0.0) {
                    continue;
                }
                let v = crate::math::poly::find_root(g, v0, g(v0), v1, g(v1));
                let p = a.eval(vec2(u, v));
                // Where the surfaces only touch, rounding decides the sign.
                let touch = a.normal(p).cross(b.normal(p)).norm() < 1e-3;
                if !big().contains(p) || g(v).abs() > 1e-9 || touch {
                    continue;
                }
                let d = curves
                    .iter()
                    .map(|c| {
                        let t = c.curve.project(p, c.t0);
                        c.curve.eval(t).dist(p)
                    })
                    .fold(f64::INFINITY, f64::min);
                assert!(d < 1e-6, "missed {p:?} by {d}: {a:?} {b:?}, {} curves", curves.len());
            }
        }
    }

    fn at(o: Vec3, z: Vec3) -> Frame {
        Frame::from_z(o, z)
    }

    #[test]
    fn plane_sections_of_quadrics_and_tori() {
        let cyl = Surface::Cylinder { f: at(Vec3::ZERO, Vec3::Z), r: 2.0 };
        let cone = Surface::cone(at(vec3(0.0, 0.0, -5.0), Vec3::Z), 1.0, 0.5);
        let sph = Surface::Sphere { f: at(vec3(1.0, 0.0, 0.0), Vec3::Z), r: 3.0 };
        let tor = Surface::Torus { f: at(Vec3::ZERO, Vec3::Z), major: 5.0, minor: 1.0 };
        let p = |o, n| Surface::plane(o, n);
        assert_eq!(check(&p(Vec3::ZERO, Vec3::Z), &cyl).0, 1);
        assert_eq!(check(&p(vec3(1.0, 0.0, 0.0), Vec3::X), &cyl).0, 2);
        assert_eq!(check(&p(vec3(2.0, 0.0, 0.0), Vec3::X), &cyl).0, 0);
        assert_eq!(check(&p(Vec3::ZERO, vec3(1.0, 0.3, 1.0)), &cyl).0, 1);
        assert_eq!(check(&p(Vec3::ZERO, Vec3::Z), &cone).0, 1);
        assert_eq!(check(&p(Vec3::ZERO, vec3(0.3, 0.0, 1.0)), &cone).0, 1);
        assert_eq!(check(&p(vec3(1.0, 0.0, 0.0), vec3(1.0, 0.1, 0.1)), &cone).0, 1);
        let along = vec3(libm::sin(0.5), 0.0, libm::cos(0.5)).cross(Vec3::Y);
        assert_eq!(check(&p(vec3(1.0, 0.0, 0.0), along), &cone).0, 1);
        assert_eq!(check(&p(cone.apex().unwrap(), Vec3::X), &cone), (2, 1));
        assert_eq!(check(&p(vec3(0.0, 0.0, 1.0), vec3(1.0, 1.0, 1.0)), &sph).0, 1);
        assert_eq!(check(&p(vec3(0.0, 0.0, 0.5), Vec3::Z), &tor).0, 2);
        assert_eq!(check(&p(Vec3::ZERO, Vec3::X), &tor).0, 2);
        assert_eq!(check(&p(vec3(4.5, 0.0, 0.0), Vec3::X), &tor).0, 1);
        assert_eq!(check(&p(vec3(3.0, 0.0, 0.0), Vec3::X), &tor).0, 2);
        // Tangent to the inner equator: a figure of eight.
        assert_eq!(check(&p(vec3(4.0, 0.0, 0.0), Vec3::X), &tor).1, 1);
        // Villarceau: two circles that cross twice.
        let s = 1.0 / 5.0;
        let v = p(Vec3::ZERO, vec3(-s, 0.0, (1.0f64 - s * s).sqrt()));
        assert_eq!(check(&v, &tor).1, 2);
    }

    #[test]
    fn crossed_cylinders() {
        let a = Surface::Cylinder { f: at(Vec3::ZERO, Vec3::Z), r: 2.0 };
        let eq = Surface::Cylinder { f: at(vec3(0.0, 0.0, 1.0), vec3(1.0, 1.0, 0.0)), r: 2.0 };
        assert_eq!(check(&a, &eq), (2, 2));
        let thin = Surface::Cylinder { f: at(Vec3::ZERO, vec3(1.0, 0.2, 0.4)), r: 1.0 };
        assert_eq!(check(&a, &thin).0, 2);
        covers_grid(&a, &thin, (-20.0, 20.0));
        let side = Surface::Cylinder { f: at(vec3(0.0, 2.0, 0.0), Vec3::X), r: 1.0 };
        assert_eq!(check(&a, &side).0, 1);
        covers_grid(&a, &side, (-20.0, 20.0));
        // Touching from inside: one curve that crosses itself.
        let kiss = Surface::Cylinder { f: at(vec3(0.0, 1.0, 0.0), Vec3::X), r: 1.0 };
        let (n, s) = check(&a, &kiss);
        assert_eq!((n, s), (2, 1), "two loops through one point");
        covers_grid(&a, &kiss, (-20.0, 20.0));
        let far = Surface::Cylinder { f: at(vec3(0.0, 3.0, 0.0), Vec3::X), r: 1.0 };
        assert_eq!(check(&a, &far).0, 0);
    }

    /// Axes that miss each other by less than the tolerance count as crossing.
    /// Next to the crossing there is no curve, or one that turns away from it. In
    /// some directions this gave a hundred curves far away from both rods.
    #[test]
    fn rods_that_almost_cross() {
        for k in 0..40 {
            let miss = (k as f64 - 19.5) * 0.5e-8;
            let mut rng = crate::audit::Rng::new(k);
            let mut r = || 2.0 * rng.unit() - 1.0;
            let axis = vec3(r(), r(), r()).unit();
            let turn = crate::math::Transform::rotate(Vec3::ZERO, axis, 3.0 * r());
            let rod = |o, z| Surface::Cylinder { f: at(o, z), r: 3.0 }.transformed(&turn).0;
            let (a, b) = (rod(Vec3::ZERO, Vec3::X), rod(Vec3::Z * miss, Vec3::Y));
            let SurfacePair::Meets { curves, .. } = intersect_surfaces(&a, &b, &big(), 1e-7) else {
                panic!("coincident")
            };
            assert!(curves.len() <= 4, "{miss:e}: {} curves", curves.len());
            for c in curves {
                for i in 0..5000 {
                    let (p, d) = c.curve.d1(c.t0 + (c.t1 - c.t0) * (i as f64 + 0.5) / 5000.0);
                    let off = a.dist(p).abs().max(b.dist(p).abs());
                    assert!(off < 1.01e-7 && d.norm() < 5.0, "{miss:e}: {off:e} {d:?}");
                }
            }
        }
    }

    #[test]
    fn cones_against_cylinders_spheres_and_cones() {
        let cone = Surface::cone(at(vec3(0.0, 0.0, -5.0), Vec3::Z), 1.0, 0.5);
        for (o, z, r) in [
            (vec3(0.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), 1.0),
            (vec3(1.0, 0.5, 0.0), vec3(1.0, 0.3, 0.7), 1.5),
            (vec3(1.0, 0.5, 0.0), vec3(0.1, 0.0, 1.0), 1.5),
            (vec3(0.0, 0.0, -7.0), vec3(1.0, 0.0, 0.0), 0.7),
        ] {
            let c = Surface::Cylinder { f: at(o, z), r };
            check(&cone, &c);
            covers_grid(&cone, &c, (-2.0, 25.0));
        }
        for (o, r) in [(vec3(2.0, 0.0, 0.0), 3.0), (vec3(0.5, 0.5, -7.0), 2.0)] {
            let s = Surface::Sphere { f: at(o, Vec3::Z), r };
            check(&cone, &s);
            covers_grid(&cone, &s, (-2.0, 25.0));
        }
        for (o, z) in [
            (vec3(3.0, 0.0, 0.0), vec3(1.0, 0.0, 0.2)),
            (vec3(3.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0)),
            (vec3(3.0, 0.0, 9.0), vec3(0.1, 0.0, -1.0)),
        ] {
            let c = Surface::cone(at(o, z), 2.0, 0.3);
            check(&cone, &c);
            covers_grid(&cone, &c, (-2.0, 25.0));
        }
    }

    #[test]
    fn tori_against_everything() {
        let t = Surface::Torus { f: at(Vec3::ZERO, Vec3::Z), major: 5.0, minor: 1.5 };
        let others = [
            Surface::Sphere { f: at(vec3(5.0, 1.0, 0.3), Vec3::Z), r: 1.2 },
            Surface::Sphere { f: at(vec3(3.0, 1.0, 0.3), Vec3::Z), r: 4.0 },
            Surface::Cylinder { f: at(vec3(5.0, 0.0, 0.0), Vec3::Z), r: 1.0 },
            Surface::Cylinder { f: at(vec3(1.0, 0.0, 0.2), vec3(1.0, 0.1, 0.1)), r: 1.0 },
            Surface::Cylinder { f: at(vec3(0.0, 6.4, 0.0), Vec3::X), r: 0.3 },
            Surface::cone(at(vec3(4.0, 0.0, 0.0), Vec3::Z), 1.0, 0.3),
            Surface::Torus { f: at(vec3(5.0, 0.0, 0.0), Vec3::Y), major: 5.0, minor: 1.0 },
        ];
        for o in &others {
            check(&t, o);
            covers_grid(&t, o, (-PI, PI));
        }
    }

    #[test]
    fn a_sphere_that_barely_dents_a_torus_leaves_one_tiny_loop() {
        let t = Surface::Torus { f: at(Vec3::ZERO, Vec3::Z), major: 5.0, minor: 1.5 };
        let c = Surface::Cylinder { f: at(vec3(0.0, 7.5 - 1e-4, 0.0), Vec3::X), r: 1.0 };
        // Outer equator at y = 6.5, cylinder's near side at 6.4999.
        assert_eq!(check(&t, &c).0, 1);
        let c = Surface::Cylinder { f: at(vec3(0.0, 7.5 + 1e-4, 0.0), Vec3::X), r: 1.0 };
        assert_eq!(check(&t, &c).0, 0);
    }

    #[test]
    fn coaxial_pairs_give_circles() {
        let z = |h: f64| at(vec3(0.0, 0.0, h), Vec3::Z);
        let cyl = Surface::Cylinder { f: z(0.0), r: 2.0 };
        let sph = Surface::Sphere { f: z(1.0), r: 3.0 };
        let cone = Surface::cone(z(0.0), 1.0, 0.5);
        let tor = Surface::Torus { f: z(0.0), major: 2.5, minor: 1.0 };
        assert_eq!(check(&cyl, &sph).0, 2);
        assert_eq!(check(&cyl, &cone).0, 1);
        assert_eq!(check(&cyl, &tor).0, 2);
        assert_eq!(check(&cone, &sph).0, 1);
        assert_eq!(check(&sph, &Surface::Sphere { f: at(vec3(1.0, 2.0, 3.0), Vec3::X), r: 2.0 }).0, 1);
    }
}
