//! Surface against surface.

use super::branches::{self, Branches, Sweep, Traced};
use super::free::{FreeError, Other, trace_within};
use super::net::{Axis, Net, Shape, Tracer};
use crate::geom::curve::trig_turning_params;
use crate::geom::{Curve, Free, SectionCurve, Surface};
use crate::math::poly::{Params, bernstein, nodes, quadratic, zeros};
use crate::math::vec::{Vec2, vec2, vec3};
use crate::math::{Aabb, Frame, Point, Vec3, atan2, sin_cos, sq};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::{PI, TAU};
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
pub fn intersect_surfaces(a: &Surface, b: &Surface, region: &Aabb, tol: f64) -> SurfacePair {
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
            (Plane(f), Cone { .. }) => plane_cone(f, b, a, &mut out),
            (Cone { .. }, Plane(f)) => plane_cone(f, a, b, &mut out),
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

struct Out {
    curves: SmallVec<[SectionPiece; 2]>,
    singular: SmallVec<[Point; 2]>,
    /// The curves could not be found.
    lost: bool,
    /// The surfaces turned out to be the same.
    same: Option<bool>,
    region: Aabb,
    tol: f64,
}

impl Out {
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
    fn traced(&mut self, a: &Surface, b: &Surface, br: Branches) {
        for c in br.curves {
            let s = SectionCurve::new(a.clone(), b.clone(), &c.points, c.closed);
            let (t0, t1) = s.domain();
            if t1 - t0 <= self.tol {
                continue;
            }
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
    let (region, tol) = (out.region, out.tol);
    let trace = |stop| trace_within(s.surface(), other, [s.border(), end], &region, tol, stop);
    let mut got = trace(true);
    // Pieces of one surface may overlap in a place too small to be noticed at
    // first.
    let beside = match &got {
        Ok(t) => t.beside,
        Err(FreeError::Overlap(p)) => Some(*p),
        Err(_) => None,
    };
    if beside.is_some() {
        out.same = a.runs_along(b, &out.region, out.tol, beside);
        if out.same.is_some() {
            return;
        }
        // They only seemed to be the same over an area.
        if got.is_err() {
            got = trace(false);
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
    // The rounding of a short cross product points anywhere, also out of the planes.
    out.line(o, d.unit().reject(f.z));
}

/// How far a direction may be from an axis to count as parallel to it.
fn parallel(sin: f64, out: &Out) -> bool {
    sin * (out.region.diagonal() + 1.0) <= 0.1 * out.tol
}

fn plane_cylinder(f: &Frame, cyl: &Surface, out: &mut Out) {
    let Surface::Cylinder { f: g, r } = cyl else { unreachable!() };
    let c = f.z.dot(g.z);
    // Axis point nearest the region.
    let q = g.o + g.z * (out.region.center() - g.o).dot(g.z);
    if parallel(c.abs(), out) {
        let n = f.z.reject(g.z).unit();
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
        return stretched(f, g, (*r, 0.0), q, cyl, out);
    }
    let o = q + g.z * ((f.o - q).dot(f.z) / c);
    let minor = g.z.cross(f.z).unit();
    let major = minor.cross(f.z);
    out.closed(Curve::Ellipse {
        f: Frame { o, x: major, y: f.z.cross(major), z: f.z },
        a: r / c.abs(),
        b: *r,
    });
}

/// A plane almost parallel to the axis cuts a cylinder or a slim cone in a conic so
/// long that its angle says nothing about places within the region. Only the two
/// sides of it that run through the region are made, or one curve around its
/// tip. `q` is the point of the axis next to the region, where the radius is `r`
/// and grows by `lean` with the height.
fn stretched(
    f: &Frame,
    g: &Frame,
    (r, lean): (f64, f64),
    q: Point,
    round: &Surface,
    out: &mut Out,
) {
    let reach = 0.6 * out.region.diagonal() + 10.0 * out.tol;
    // The plane passes the axis at the distance `h0 + k v`, `v` along the axis.
    let n = f.z.reject(g.z);
    let (h0, k) = ((f.o - q).dot(f.z) / n.norm(), -f.z.dot(g.z) / n.norm());
    let n = n.unit();
    let side = g.z.cross(n);
    // Where the plane is as far from the axis as the wall: the tips.
    let (mut tip0, mut tip1) = (f64::NEG_INFINITY, f64::INFINITY);
    for (a, b) in [(r + h0, lean + k), (r - h0, lean - k)] {
        // The room between them is `a + b v`.
        if b > 0.0 {
            tip0 = tip0.max(-a / b);
        } else if b < 0.0 {
            tip1 = tip1.min(-a / b);
        } else if a <= 0.0 {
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
        let r = (r + lean * v).max(0.0);
        let h = (h0 + k * v).clamp(-r, r);
        Some(q + g.z * v + n * h + side * (((r - h) * (r + h)).max(0.0).sqrt() * s))
    };
    let even = |x: f64| 0.5 * (1.0 - sin_cos(x * PI).1);
    let len = v1 - v0;
    let plane = Surface::Plane(*f);
    let mut run = |f: &dyn Fn(f64) -> Option<Point>, x0: f64, x1: f64, closed: bool| {
        let mut br = Branches { curves: Vec::new(), crossings: SmallVec::new() };
        branches::sample(&f, x0, x1, closed, &out.region, &mut br);
        out.traced(round, &plane, br);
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
        (true, true) => run(&|x| at(v0 + len * even(x), sign(1.0 - x)), 0.0, 2.0, true),
    }
}

fn plane_cone(f: &Frame, cone: &Surface, plane: &Surface, out: &mut Out) {
    let Surface::Cone { f: g, sin, cos, .. } = cone else { unreachable!() };
    let apex = cone.apex().unwrap();
    let h = (f.o - apex).dot(f.z);
    let c = f.z.dot(g.z);
    let e = f.z.reject(g.z);
    let s = e.norm();
    let e = e.unit();
    let at = station(cone, out.region.center());
    if h.abs() <= 0.1 * out.tol {
        // Rulings from the apex.
        let k = -c * cos / (s * sin);
        if k.abs() < 1.0 {
            let y = g.z.cross(e);
            let q = (1.0 - k * k).sqrt();
            for sg in [1.0, -1.0] {
                let to = e * k + y * (q * sg);
                let (o, w) = (at.o + to * at.r, to * *sin + g.z * *cos);
                let r = out.region.grow(out.tol * 10.0 + 1e-3 * out.region.diagonal());
                if let Some((t0, t1)) = r.clip_line(o, w, at.apex, f64::INFINITY) {
                    out.curves.push(SectionPiece {
                        curve: Curve::Line { o, d: w },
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
    // The two rulings in the plane of symmetry.
    let (w1, w2) = (e * *sin + g.z * *cos, g.z * *cos - e * *sin);
    let (d1, d2) = (f.z.dot(w1), f.z.dot(w2));
    // Where they meet the plane, seen from the station and from the apex.
    let (s1, s2) = (at.o + e * at.r, at.o - e * at.r);
    let (v1, v2) = ((f.o - s1).dot(f.z) / d1, (f.o - s2).dot(f.z) / d2);
    let (t1, t2) = (v1 - at.apex, v2 - at.apex);
    let reach = out.region.diagonal() + out.region.center().dist(at.o);
    let parabola = d1.abs() < 1e-13 || d2.abs() < 1e-13;
    let far = if parabola { v1.abs().min(v2.abs()) } else { v1.abs().max(v2.abs()) };
    if at.r > 0.0 && far > 1e4 * reach {
        return stretched(f, g, (at.r, sin / cos), at.o, cone, out);
    }
    if parabola {
        let (t, o, other) =
            if d1.abs() < d2.abs() { (t2, s2 + w2 * v2, w1) } else { (t1, s1 + w1 * v1, w2) };
        if t <= 0.0 {
            return;
        }
        let x = other.reject(f.z).unit();
        out.open(Curve::Parabola {
            f: Frame { o, x, y: f.z.cross(x), z: f.z },
            focal: t * sin * sin,
        });
        return;
    }
    if far > 1e4 * reach {
        // Too close to a parabola for a conic about a centre to be accurate.
        ruled(cone, plane, out);
        return;
    }
    // The conic may be tiny next to the coordinates of the station, so its size and
    // its direction come from the ways to its vertices and not from their places.
    let (p1, p2) = (e * at.r + w1 * v1, w2 * v2 - e * at.r);
    let mid = (p1 + p2) * 0.5;
    let a = 0.5 * p1.dist(p2);
    let o = at.o + mid;
    // The square root of one minus the square of the eccentricity, whose own digits
    // cancel where the conic is almost a parabola.
    let b = a * (d1 * d2).abs().sqrt() / cos;
    if t1 > 0.0 && t2 > 0.0 {
        let x = (p1 - mid).unit();
        out.closed(Curve::Ellipse { f: Frame { o, x, y: f.z.cross(x), z: f.z }, a, b });
    } else if t1 * t2 < 0.0 {
        let x = (if t1 > 0.0 { p1 } else { p2 } - mid).unit();
        out.open(Curve::Hyperbola { f: Frame { o, x, y: f.z.cross(x), z: f.z }, a, b });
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
        let c = out.region.center();
        let o1 = f.o + f.z * (c - f.o).dot(f.z);
        let d = (g.o - o1).reject(f.z);
        let dist = d.norm();
        if dist >= r + q - out.tol || dist <= (r - q).abs() + out.tol {
            return;
        }
        let e = d / dist;
        let k = (dist * dist + r * r - q * q) / (2.0 * dist);
        let w = f.z.cross(e) * (r * r - k * k).max(0.0).sqrt();
        out.line(o1 + e * k + w, f.z);
        out.line(o1 + e * k - w, f.z);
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

// ---------------------------------------------------------------------------
// Surfaces of revolution about a common axis

/// Profile in the half plane (radius, height).
enum Profile {
    /// Points with `n . (rho, z) = c`.
    Line {
        n: (f64, f64),
        c: f64,
    },
    Circle {
        rho: f64,
        z: f64,
        r: f64,
    },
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
    let reach = out.region.diagonal() + out.region.center().dist(axis.o);
    let eps = 0.1 * out.tol;
    let on_axis = |p: Point| (p - axis.o).reject(axis.z).norm() <= eps;
    let along = |d: Vec3| d.cross(axis.z).norm() * reach <= eps;
    let profile = |s: &Surface| -> Option<Profile> {
        let h = (s.frame().o - axis.o).dot(axis.z);
        match s {
            Plane(f) => along(f.z).then_some(Profile::Line { n: (0.0, 1.0), c: h }),
            Cylinder { f, r } => {
                (along(f.z) && on_axis(f.o)).then_some(Profile::Line { n: (1.0, 0.0), c: *r })
            }
            Cone { f, r, sin, cos } => (along(f.z) && on_axis(f.o)).then(|| {
                let sg = f.z.dot(axis.z).signum();
                Profile::Line { n: (*cos, -sin * sg), c: r * cos - sin * sg * h }
            }),
            Sphere { f, r } => on_axis(f.o).then_some(Profile::Circle { rho: 0.0, z: h, r: *r }),
            Torus { f, major, minor } => (along(f.z) && on_axis(f.o)).then_some(Profile::Circle {
                rho: *major,
                z: h,
                r: *minor,
            }),
            Nurbs(_) => None,
        }
    };
    let (Some(pa), Some(pb)) = (profile(a), profile(b)) else { return false };
    let mut hits: SmallVec<[(f64, f64); 4]> = SmallVec::new();
    let line_circle =
        |n: (f64, f64), c: f64, o: (f64, f64), r: f64, hits: &mut SmallVec<[(f64, f64); 4]>| {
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
            let (dx, dz) = (x2 - x1, z2 - z1);
            let d = (dx * dx + dz * dz).sqrt();
            if d < r1 + r2 - out.tol && d > (r1 - r2).abs() + out.tol {
                let (ex, ez) = (dx / d, dz / d);
                let k = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
                let w = (r1 * r1 - k * k).max(0.0).sqrt();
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

/// A place on the axis of a cylinder or cone, to measure from.
struct Station {
    o: Point,
    /// The radius there.
    r: f64,
    /// How far up a ruling or the axis the apex is, seen from there.
    apex: f64,
}

/// The place for work around `near`. A cone is measured from its apex. But the
/// apex of a slim cone can be so far away that the squares of the distances to it
/// leave no digits for the radius, so that one is measured from beside `near`.
fn station(s: &Surface, near: Point) -> Station {
    match s {
        Surface::Cone { f, r, sin, cos } => {
            let h = (near - f.o).dot(f.z);
            let here = r + h * sin / cos;
            if *sin > 0.01 || here <= 0.0 {
                return Station { o: s.apex().unwrap(), r: 0.0, apex: 0.0 };
            }
            Station { o: f.o + f.z * h, r: here, apex: -here / sin }
        }
        Surface::Cylinder { f, r } => {
            let o = f.o + f.z * (near - f.o).dot(f.z);
            Station { o, r: *r, apex: f64::NEG_INFINITY }
        }
        _ => unreachable!(),
    }
}

/// `m |p - o|^2 - k h^2 - 2 l h = c` with `h = (p - o) . z`
struct Quadric {
    o: Point,
    z: Vec3,
    m: f64,
    k: f64,
    l: f64,
    c: f64,
    /// The least `h` on the surface: the equation of a cone also holds on its
    /// mirror image on the other side of the apex.
    low: f64,
}

/// The equation of a surface, for use around `near`.
fn quadric(s: &Surface, near: Point) -> Option<Quadric> {
    let low = f64::NEG_INFINITY;
    match s {
        Surface::Cylinder { f, r } => {
            Some(Quadric { o: f.o, z: f.z, m: 1.0, k: 1.0, l: 0.0, c: r * r, low })
        }
        Surface::Sphere { f, r } => {
            Some(Quadric { o: f.o, z: f.z, m: 1.0, k: 0.0, l: 0.0, c: r * r, low })
        }
        Surface::Cone { f, sin, cos, .. } => {
            let Station { o, r, apex } = station(s, near);
            let (l, c) = (r * sin * cos, sq(r * cos));
            Some(Quadric { o, z: f.z, m: cos * cos, k: 1.0, l, c, low: apex * cos })
        }
        _ => None,
    }
}

struct Rulings<'a> {
    a: &'a Surface,
    b: &'a Surface,
    /// Where the rulings of `a` start.
    at: Station,
    q: Quadric,
    limit: f64,
}

/// The ruling of a cylinder or cone at the angle `u`, from its station on.
fn ruling(s: &Surface, at: &Station, u: f64) -> (Point, Vec3) {
    let (sn, cs) = sin_cos(u);
    let out = |f: &Frame| f.x * cs + f.y * sn;
    match s {
        Surface::Cylinder { f, .. } => (at.o + out(f) * at.r, f.z),
        // From the apex all start at the same point, to the last bit.
        Surface::Cone { f, sin, cos, .. } if at.r == 0.0 => (at.o, out(f) * *sin + f.z * *cos),
        Surface::Cone { f, sin, cos, .. } => (at.o + out(f) * at.r, out(f) * *sin + f.z * *cos),
        _ => unreachable!(),
    }
}

impl Rulings<'_> {
    fn ruling(&self, u: f64) -> (Point, Vec3) {
        ruling(self.a, &self.at, u)
    }
    /// Coefficients of `a v^2 + 2 b v + c` along the ruling.
    fn coeffs(&self, u: f64) -> (f64, f64, f64) {
        let (p, w) = self.ruling(u);
        let Quadric { o, z, m, k, l, c, .. } = &self.q;
        let d = p - *o;
        let (dz, wz) = (d.dot(*z), w.dot(*z));
        (
            m - k * wz * wz,
            m * d.dot(w) - k * dz * wz - l * wz,
            m * d.norm2() - k * dz * dz - 2.0 * l * dz - c,
        )
    }
    fn valid(&self, p: Point, v: f64) -> bool {
        // Roots far outside of the region count too. Where two walls are almost
        // parallel, one root can be far up and the next one far down, and the
        // curve comes through the region in between.
        if !v.is_finite() || v.abs() > 1e9 * self.limit {
            return false;
        }
        let eps = 1e-9;
        v >= self.at.apex - eps && (p - self.q.o).dot(self.q.z) > self.q.low - eps
    }
}

impl Sweep for Rulings<'_> {
    fn reach(&self, u: f64) -> f64 {
        let (a, b, c) = self.coeffs(u);
        let d = b * b - a * c;
        if a.abs() < 1e-9 {
            return d.signum() * d.abs().sqrt().max(1e-3);
        }
        let (p, w) = self.ruling(u);
        let v = -b / a;
        if v.abs() > self.limit {
            return if d >= 0.0 { 1.0 } else { -1.0 };
        }
        self.b.dist(p + w * v).abs().copysign(d)
    }
    fn poly(&self, u: f64) -> f64 {
        let (a, b, c) = self.coeffs(u);
        b * b - a * c
    }
    fn degree(&self) -> usize {
        2
    }
    fn root(&self, u: f64, s: i8) -> Option<Point> {
        let (a, b, c) = self.coeffs(u);
        let (p, w) = self.ruling(u);
        let v = if s == 0 {
            if a.abs() < 1e-12 { -c / (2.0 * b) } else { -b / a }
        } else {
            let r = (b * b - a * c).max(0.0).sqrt();
            let q = if b > 0.0 { -b - r } else { -b + r };
            // Which of q/a and c/q is the root with +r on top.
            if (b > 0.0) == (s > 0) { c / q } else { q / a }
        };
        let x = p + w * v;
        self.valid(x, v).then_some(x)
    }
    fn poles(&self) -> Params {
        let cone = matches!(self.a, Surface::Cone { .. });
        let mut turning = Params::new();
        let mut out = Params::new();
        let flat = !cone && self.coeffs(0.0).0.abs() < 1e-12;
        if !cone && !flat {
            return out;
        }
        let f = |u: f64| if flat { self.coeffs(u).1 } else { self.coeffs(u).0 };
        let deg = if flat { 1 } else { 2 };
        trig_turning_params(f, deg, 0.0, TAU, 1e-14, &mut turning);
        out.extend(zeros(f, 0.0, TAU, &turning, 1e-13).points().iter().map(|z| z.t));
        out
    }
}

/// `a` is a cylinder or cone, `b` any quadric or a plane.
fn ruled(a: &Surface, b: &Surface, out: &mut Out) {
    let near = out.region.center();
    let at = station(a, near);
    let limit = 1e3 * (out.region.diagonal() + near.dist(at.o) + 1.0);
    let br = match quadric(b, near) {
        Some(q) => branches::trace(&Rulings { a, b, at, q, limit }, &out.region, out.tol),
        None => branches::trace(&PlaneRulings { a, b, at, limit }, &out.region, out.tol),
    };
    let from = out.curves.len();
    out.traced(a, b, br);
    // A branch that runs into an apex stops just short of it.
    for s in [a, b] {
        let Some(x) = s.apex() else { continue };
        let other = if std::ptr::eq(s, a) { b } else { a };
        if other.dist(x).abs() > out.tol {
            continue;
        }
        out.singular.push(x);
        for c in &mut out.curves[from..] {
            let Curve::Section(sc) = &c.curve else { continue };
            if c.closed {
                continue;
            }
            let mut pts: Vec<Point> = sc.nodes.iter().map(|n| n.p).collect();
            let near = 1e-3 * (1.0 + out.region.diagonal());
            let mut changed = false;
            if pts[0].dist(x) < near {
                while pts.len() > 1 && pts[1].dist(x) < 1e-6 {
                    pts.remove(0);
                }
                pts[0] = x;
                changed = true;
            }
            let l = pts.len();
            if pts[l - 1].dist(x) < near && l > 2 {
                while pts.len() > 2 && pts[pts.len() - 2].dist(x) < 1e-6 {
                    pts.pop();
                }
                *pts.last_mut().unwrap() = x;
                changed = true;
            }
            if changed && pts.len() >= 2 {
                let n = SectionCurve::new(sc.a.clone(), sc.b.clone(), &pts, false);
                (c.t0, c.t1) = n.domain();
                c.curve = Curve::Section(Arc::new(n));
            }
        }
    }
}

/// Rulings of a cone against a plane, for conics too stretched for a centre.
struct PlaneRulings<'a> {
    a: &'a Surface,
    b: &'a Surface,
    at: Station,
    limit: f64,
}

impl Sweep for PlaneRulings<'_> {
    fn reach(&self, _: f64) -> f64 {
        1.0
    }
    fn poly(&self, _: f64) -> f64 {
        1.0
    }
    fn degree(&self) -> usize {
        1
    }
    fn root(&self, u: f64, s: i8) -> Option<Point> {
        if s < 0 {
            return None;
        }
        let (p, w) = ruling(self.a, &self.at, u);
        let Surface::Plane(g) = self.b else { unreachable!() };
        let v = (g.o - p).dot(g.z) / w.dot(g.z);
        (v > self.at.apex && v < 1e9 * self.limit).then(|| p + w * v)
    }
    fn poles(&self) -> Params {
        let f = |u: f64| ruling(self.a, &self.at, u).1.dot(self.b.frame().z);
        let mut turning = Params::new();
        trig_turning_params(f, 1, 0.0, TAU, 1e-15, &mut turning);
        zeros(f, 0.0, TAU, &turning, 1e-14).points().iter().map(|z| z.t).collect()
    }
}

// ---------------------------------------------------------------------------
// Circles of latitude of a torus against a plane or sphere

struct Tube<'a> {
    f: &'a Frame,
    major: f64,
    minor: f64,
    b: &'a Surface,
    /// Direction in the equator plane towards which the distance to `b` rises.
    e: Vec3,
    amp: f64,
}

impl Tube<'_> {
    /// `(rho, z, k)`: the circle's radius and height, and the part of the
    /// equation that does not depend on the angle around it.
    fn ring(&self, v: f64) -> (f64, f64, f64) {
        let (s, c) = sin_cos(v);
        let (rho, z) = (self.major + self.minor * c, self.minor * s);
        let k = match self.b {
            Surface::Plane(g) => (self.f.o - g.o).dot(g.z) + z * self.f.z.dot(g.z),
            Surface::Sphere { f: g, r } => {
                let q = self.f.o - g.o;
                0.5 * (q.norm2() + rho * rho + z * z - r * r) + z * q.dot(self.f.z)
            }
            _ => unreachable!(),
        };
        (rho, z, k)
    }
    fn at(&self, rho: f64, z: f64, cos: f64, sin: f64) -> Point {
        let y = self.f.z.cross(self.e);
        self.f.o + (self.e * cos + y * sin) * rho + self.f.z * z
    }
}

impl Sweep for Tube<'_> {
    fn reach(&self, v: f64) -> f64 {
        let (rho, z, k) = self.ring(v);
        // The surface ends at the axis, where a tube that crosses it goes on.
        let g = if rho > 0.0 { sq(rho * self.amp) - k * k } else { -1.0 };
        let p = self.at(rho, z, if (k > 0.0) == (rho > 0.0) { -1.0 } else { 1.0 }, 0.0);
        self.b.dist(p).abs().copysign(g)
    }
    fn poly(&self, v: f64) -> f64 {
        let (rho, _, k) = self.ring(v);
        sq(rho * self.amp) - k * k
    }
    fn degree(&self) -> usize {
        2
    }
    fn root(&self, v: f64, s: i8) -> Option<Point> {
        let (rho, z, k) = self.ring(v);
        let (c, sn) = if s == 0 {
            (if k > 0.0 { -1.0 } else { 1.0 }, 0.0)
        } else {
            let a = rho * self.amp;
            let c = (-k / a).clamp(-1.0, 1.0);
            (c, (((a - k) * (a + k)).max(0.0).sqrt() / a).min(1.0) * s as f64)
        };
        Some(self.at(rho, z, c, sn))
    }
    fn poles(&self) -> Params {
        Params::new()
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
    if let Surface::Sphere { f: g, r } = b
        && (r - minor).abs() <= 0.1 * out.tol
        && f.o.dist(g.o) - major <= 0.1 * out.tol
        && major - (g.o - f.o).reject(f.z).norm() <= 0.1 * out.tol
    {
        // The sphere fills the tube and touches it along a circle.
        return;
    }
    let dir = match b {
        Surface::Plane(g) => g.z.reject(f.z),
        _ => (f.o - b.frame().o).reject(f.z),
    };
    let amp = dir.norm();
    // How far the distance to `b` varies along the widest and along the narrowest
    // circle of latitude.
    let (wide, narrow) = (major.abs() + minor, (major.abs() - minor).abs());
    let (wide, narrow) = match b {
        Surface::Sphere { r, .. } => (amp * (wide / r).min(1.0), amp * (narrow / r).min(1.0)),
        _ => (amp * wide, amp * narrow),
    };
    let mut tol = out.tol;
    if narrow <= 2.0 * tol && wide <= 1e3 * tol {
        // The axes are nearly the same, so each curve is nearly a circle of latitude.
        // At the full tolerance such a circle would count as a touch and be lost, so
        // the search is finer, and real touches are sorted out here.
        let depth = match b {
            Surface::Sphere { f: g, r } => {
                let h = (g.o - f.o).dot(f.z);
                let d = (major * major + h * h).sqrt();
                (r + minor - d).min(d - (r - minor).abs())
            }
            _ => minor - (f.o - b.frame().o).dot(b.frame().z).abs(),
        };
        if depth + wide <= tol {
            return;
        }
        tol = tol.min(0.01 * narrow);
    }
    let sw = Tube { f, major: *major, minor: *minor, b, e: dir.unit(), amp };
    let br = branches::trace(&sw, &out.region, tol);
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
        let twin =
            (major.abs() < *minor).then(|| Surface::Torus { f: *f, major: -major, minor: *minor });
        OnTorus { t, twin, b, region: &out.region, tol: out.tol }
    }
}

impl Shape for OnTorus<'_> {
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
        // The widest circle in the range; `v` runs from -π. Past the axis of a
        // torus that crosses itself the circles grow again.
        let near = (c.y.abs() - h.y).clamp(0.0, PI);
        let far = (c.y.abs() + h.y).min(PI);
        let rho = |v: f64| (major + minor * sin_cos(v).1).abs();
        (rho(near).max(rho(far)), *minor)
    }
    fn curvature(&self, p: Point) -> f64 {
        self.t.max_curvature(p) + self.b.max_curvature(p)
    }
    fn wanted(&self, p: Point, r: f64) -> bool {
        let r = r + self.tol;
        self.region.dist2(p) <= r * r
            && self.b.apex().is_none_or(|x| (p - x).dot(self.b.frame().z) >= -r)
    }
    /// Not on the mirror image of a cone or the other sheet of a torus.
    fn real(&self, p: Point) -> bool {
        self.t.dist(p).abs().max(self.b.dist(p).abs()) <= 1e-6 * (1.0 + p.norm())
    }
}

/// On a torus, the equation of any quadric or torus is a trigonometric
/// polynomial of degree two in both angles.
fn torus_general(t: &Surface, b: &Surface, out: &mut Out) {
    if let Some(u) = touching_circle(t, b, out) {
        return beside_circle(t, b, u, out);
    }
    let shape = OnTorus::new(t, b, out);
    for turn in [0.1371, 0.4219, 0.6173] {
        let axis = |lo: f64| Axis { lo, step: TAU / 4.0, count: 4, angle: true, periodic: true };
        let axes = [axis(turn), axis(turn * 0.83 - PI)];
        let nets = trig_nets(&axes, |uv| b.implicit(t.eval(uv)));
        let Some(got) = Tracer::<_, 5, 5>::new(&shape, axes, nets, out.tol).run() else { continue };
        let mut curves = Vec::new();
        for l in got.lines {
            let points = l.points.iter().map(|&p| land(t, b, p)).collect();
            curves.push(Traced { points, closed: l.closed });
        }
        let mut crossings = got.crossings;
        crossings.retain(|p| shape.real(*p));
        return out.traced(t, b, Branches { curves, crossings });
    }
    out.lost = true;
}

/// The angle `u` at which `b` touches the torus along a whole circle of the
/// tube, as at the joint of two bends of a pipe.
fn touching_circle(t: &Surface, b: &Surface, out: &Out) -> Option<f64> {
    let Surface::Torus { f, major, minor } = t else { unreachable!() };
    let eps = 0.1 * out.tol;
    let reach = 2.0 * (major + minor) + out.region.diagonal();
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
            // Towards the common point, seen from the centre of `b`.
            let x = f.z.cross(g.z);
            let e = if x.norm() > 1e-9 { x.cross(g.z) } else { (f.o - g.o).reject(g.z) };
            let e = e.try_unit()?;
            [e, -e].into_iter().find_map(|e| through(g.o + e * *other, g.z.cross(e)))
        }
        _ => None,
    }
}

/// Intersects a torus with a surface that touches it along the circle at `u`.
/// The equation has a double zero there. Without that factor it describes the
/// curves in which the surfaces pass through each other.
fn beside_circle(t: &Surface, b: &Surface, u: f64, out: &mut Out) {
    let shape = OnTorus::new(t, b, out);
    for turn in [0.1371, 0.4219, 0.6173] {
        let axis = |lo: f64| Axis { lo, step: TAU / 4.0, count: 4, angle: true, periodic: true };
        let axes = [axis(u), axis(turn * 0.83 - PI)];
        let nets = trig_nets(&axes, |uv| b.implicit(t.eval(uv)));
        let nets = nets.iter().enumerate().map(|(k, n)| {
            let from = 0.5 * axes[0].step * (k as u32 / axes[1].count) as f64;
            without_square(n, sin_cos(from).0, sin_cos(from + 0.5 * axes[0].step).0)
        });
        let mut tracer = Tracer::<_, 3, 5>::new(&shape, axes, nets.collect(), out.tol);
        tracer.pinned = true;
        let Some(got) = tracer.run() else { continue };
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
                    curves.push(Traced { points: part.map(place).collect(), closed });
                    from = i;
                }
            }
        }
        let mut crossings = got.crossings;
        crossings.extend(got.pins);
        return out.traced(t, b, Branches { curves, crossings });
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
    for _ in 0..4 {
        let ((da, na), (db, nb)) = (a.near(q), b.near(q));
        let c = na.dot(nb);
        let det = 1.0 - c * c;
        if da.abs().max(db.abs()) < 1e-15 * (1.0 + q.norm()) || det < 1e-10 {
            break;
        }
        q = q - na * ((da - c * db) / det) - nb * ((db - c * da) / det);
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
            let Some(q) = quadric(s, s.frame().o) else { return smallvec![] };
            // Start from the point nearest the centre, for accuracy.
            let t0 = (q.o - o).dot(d) / d.norm2();
            let p = o + d * t0 - q.o;
            // Split into the parts along and square to the axis. The difference of the
            // squares of whole lengths would keep nothing of a line almost along it.
            let (pz, dz) = (p.dot(q.z), d.dot(q.z));
            let (pe, de) = (p.reject(q.z), d.reject(q.z));
            let k = match s {
                Surface::Cone { sin, .. } => sin * sin,
                _ => q.k - q.m,
            };
            let a = q.m * de.norm2() - k * dz * dz;
            let b = 2.0 * (q.m * pe.dot(de) - k * pz * dz - q.l * dz);
            let c = q.m * pe.norm2() - k * pz * pz - 2.0 * q.l * pz - q.c;
            quadratic(a, b, c)
                .into_iter()
                .map(|t| t + t0)
                .filter(|&t| (o + d * t - q.o).dot(q.z) >= q.low)
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::vec::vec3;

    fn big() -> Aabb {
        Aabb { min: Vec3::splat(-20.0), max: Vec3::splat(20.0) }
    }

    fn check(a: &Surface, b: &Surface) -> (usize, usize) {
        let SurfacePair::Meets { curves, singular } = intersect_surfaces(a, b, &big(), 1e-7) else {
            panic!("coincident")
        };
        for c in &curves {
            let at = |i: i32| c.curve.eval(c.t0 + (c.t1 - c.t0) * f64::from(i) / 200.0);
            // Curves on slim cones go hundreds of times farther than the box. Out there
            // rounding follows the size of the curve.
            let far = (0..=200).map(|i| at(i).norm()).fold(0.0, f64::max);
            for t in 0..=200 {
                let p = at(t);
                let e = a.dist(p).abs().max(b.dist(p).abs());
                let near = p.abs().max_elem() <= 20.0;
                let fine = if near { 1e-9 } else { 1e-9f64.max(1e-11 * far) };
                assert!(e < fine, "{a:?} {b:?} at {t}: {e} {p:?}");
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
        let tol = 1e-7;
        let SurfacePair::Meets { curves, .. } = intersect_surfaces(a, b, &big(), tol) else {
            panic!()
        };
        let n = 60;
        let at = |i: usize, j: usize| {
            vec2(TAU * i as f64 / n as f64 + 0.01, vr.0 + (vr.1 - vr.0) * j as f64 / n as f64)
        };
        for k in 0..2 * n * n {
            let (i, j) = (k / 2 / n, k / 2 % n);
            // From one point of the grid to the next, along `v` or along `u`.
            let (from, to) = (at(i, j), if k % 2 == 0 { at(i, j + 1) } else { at(i + 1, j) });
            {
                let place = |t: f64| a.eval(from * (1.0 - t) + to * t);
                let g = |t: f64| b.dist(place(t));
                if (g(0.0) > 0.0) == (g(1.0) > 0.0) {
                    continue;
                }
                let v = crate::math::poly::find_root(g, 0.0, g(0.0), 1.0, g(1.0));
                let p = place(v);
                // Where the surfaces only touch, rounding decides the sign.
                let along = a.normal(p).cross(b.normal(p));
                let sine = along.norm();
                if !big().contains(p) || g(v).abs() > 1e-9 || sine < 1e-3 {
                    continue;
                }
                let near = curves.iter().map(|c| c.curve.eval(c.curve.project(p, c.t0)));
                let near = near.min_by(|x, y| x.dist2(p).total_cmp(&y.dist2(p)));
                let Some(x) = near else { panic!("no curve at {p:?}: {a:?} {b:?}") };
                // Where the surfaces run almost along each other, what a curve is off is
                // a longer way to the side.
                let (off, along) = (a.dist(x).abs().max(b.dist(x).abs()), along / sine);
                let (ahead, aside) = ((x - p).dot(along).abs(), (x - p).reject(along).norm());
                let fine = off < 0.1 * tol && aside < 1e-6f64.max(0.2 * tol / sine);
                assert!(
                    fine && ahead < 1e-6,
                    "missed {p:?} by {ahead:e} and {aside:e}, {off:e} off: {a:?} {b:?}, {sine:e}"
                );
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

    /// The apex of a cone that leans by very little is very far away, and what is
    /// measured from there is rough.
    #[test]
    fn cones_with_a_far_apex() {
        for k in 1..=18 {
            let lean = crate::math::powf(10.0, -0.5 * f64::from(k));
            let axis = vec3(0.1, -0.2, 1.0);
            let cone = Surface::cone(at(vec3(1.0, 2.0, -3.0), axis), 4.0, lean);
            // Not past the apex.
            let low = (-3.9 / lean).max(-25.0);
            let others = [
                Surface::Sphere { f: at(vec3(4.5, 3.5, 1.0), Vec3::Z), r: 1.5 },
                Surface::Cylinder { f: at(vec3(1.0, 1.0, 1.0), vec3(1.0, 0.3, 0.2)), r: 1.5 },
                Surface::Cylinder { f: at(vec3(4.0, 3.0, 1.0), vec3(0.3, 0.3, 1.0)), r: 6.0 },
                Surface::cone(at(vec3(3.0, 1.0, 0.0), vec3(0.4, 0.0, 1.0)), 3.0, 0.1 * lean),
                // Walls that are almost parallel to it.
                Surface::Cylinder { f: at(vec3(4.0, 3.0, 1.0), axis), r: 2.0 },
                Surface::cone(at(vec3(4.0, 3.0, 1.0), axis), 2.0, lean),
                Surface::cone(at(vec3(4.0, 3.0, 1.0), -axis), 2.0, 0.3 * lean),
                Surface::plane(vec3(3.0, 2.0, 0.5), vec3(1.0, 0.5, 0.0)),
                Surface::plane(vec3(3.0, 2.0, 0.5), vec3(1.0, 0.5, 0.0) + axis * lean),
                Surface::plane(vec3(3.0, 2.0, 0.5), vec3(1.0, 0.5, 0.0) - axis * (2.0 * lean)),
                Surface::plane(vec3(1.0, 2.0, 0.5), vec3(0.3, 0.2, 1.0)),
                Surface::plane(vec3(3.0, 2.0, 0.5), vec3(1.0, 0.2, -0.05)),
            ];
            for o in others {
                let (curves, _) = check(&cone, &o);
                // The widest cone holds one of the others.
                assert!(curves > 0 || k == 1, "no curve on {o:?}, lean {lean}");
                covers_grid(&cone, &o, (low, 25.0));
            }
            let mut rng = Rng::new(k as u64);
            for _ in 0..200 {
                let mut any = || vec3(rng.unit(), rng.unit(), rng.unit()) * 10.0 - Vec3::splat(5.0);
                let (o, d) = (any(), any());
                for t in line_quadric(o, d, &cone) {
                    let p = o + d * t;
                    let off = cone.dist(p).abs() / (1.0 + p.norm());
                    assert!(off < 1e-12, "{off:.1e} at {p:?}, lean {lean}");
                }
            }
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
        assert_eq!(
            check(&sph, &Surface::Sphere { f: at(vec3(1.0, 2.0, 3.0), Vec3::X), r: 2.0 }).0,
            1
        );
    }
}
