//! Surfaces. Analytic surfaces carry a true signed distance, which is what the
//! intersection and boolean code works with.

use super::Mover;
use super::free::{Beside, Free};
use super::nurbs::NurbsSurface;
use crate::math::vec::vec2;
use crate::math::{
    Aabb, Frame, Point, Transform, Vec2, Vec3, asin, atan2, sin_cos, sq, wrap_angle,
};
use std::f64::consts::TAU;
use std::sync::Arc;

/// An unbounded surface. The natural normal is `du x dv`: along `z` for a
/// plane, away from the axis or centre for the others.
#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    /// `(u, v) -> o + u x + v y`
    Plane(Frame),
    /// `(u, v) -> o + r e(u) + v z`, with `e(u) = cos u x + sin u y`.
    Cylinder { f: Frame, r: f64 },
    /// `(u, v) -> o + (r + v sin a) e(u) + v cos a z`. `v` is measured along
    /// the ruling, `0 < a < π/2`, and only the half with radius >= 0 counts.
    Cone { f: Frame, r: f64, sin: f64, cos: f64 },
    /// `(u, v) -> o + r (cos v e(u) + sin v z)`
    Sphere { f: Frame, r: f64 },
    /// `(u, v) -> o + (R + r cos v) e(u) + r sin v z`
    Torus { f: Frame, major: f64, minor: f64 },
    /// A free-form surface, which reaches a little beyond its border. The
    /// parameters are those of its standard form, see [`Free`].
    Nurbs(Arc<Free>),
}

/// Position and derivatives up to second order.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceD2 {
    pub p: Point,
    pub du: Vec3,
    pub dv: Vec3,
    pub duu: Vec3,
    pub duv: Vec3,
    pub dvv: Vec3,
}

/// How close to the axis a point at `d` from the origin of a frame has no direction
/// away from it that would be more than rounding. Any direction square to the axis is
/// then as good, and one made of rounding need not be square to it.
#[inline]
fn on_axis(d: Vec3) -> f64 {
    1e-16 * d.abs().max_elem()
}

/// How far a torus reaches from its centre. The inner part of a tube that is wider than
/// its ring is longest along the axis.
pub(crate) fn torus_reach(major: f64, minor: f64) -> f64 {
    if major < 0.0 { ((minor - major) * (minor + major)).sqrt() } else { major + minor }
}

impl Surface {
    pub fn plane(o: Point, n: Vec3) -> Surface {
        Surface::Plane(Frame::from_z(o, n))
    }

    /// A cone with radius `r` at the origin of `f`, opening by `half_angle`
    /// towards `f.z`. A negative angle opens the other way.
    pub fn cone(f: Frame, r: f64, half_angle: f64) -> Surface {
        let (s, c) = sin_cos(half_angle);
        if s >= 0.0 {
            Surface::Cone { f, r, sin: s, cos: c }
        } else {
            Surface::Cone { f: f.flipped(), r, sin: -s, cos: c }
        }
    }

    pub fn frame(&self) -> &Frame {
        match self {
            Surface::Plane(f)
            | Surface::Cylinder { f, .. }
            | Surface::Cone { f, .. }
            | Surface::Sphere { f, .. }
            | Surface::Torus { f, .. } => f,
            Surface::Nurbs(s) => s.frame(),
        }
    }

    /// Takes a NURBS surface into the kernel. It must be smooth.
    pub fn nurbs(s: &NurbsSurface) -> Result<Surface, super::free::FreeError> {
        Ok(Surface::Nurbs(Arc::new(Free::new(s)?)))
    }

    /// The same for a surface that ends exactly where its faces do, as [`Free::exact`].
    pub(crate) fn exact_nurbs(s: &NurbsSurface) -> Result<Surface, super::free::FreeError> {
        Ok(Surface::Nurbs(Arc::new(Free::exact(s)?)))
    }

    /// The free-form surface, if it is one.
    #[inline]
    pub fn free(&self) -> Option<&Free> {
        if let Surface::Nurbs(s) = self { Some(s) } else { None }
    }

    /// Unit direction at angle `u` about the axis.
    #[inline]
    fn radial(f: &Frame, u: f64) -> Vec3 {
        let (s, c) = sin_cos(u);
        f.x * c + f.y * s
    }

    pub fn eval(&self, uv: Vec2) -> Point {
        let (u, v) = (uv.x, uv.y);
        match self {
            Surface::Plane(f) => f.o + f.x * u + f.y * v,
            Surface::Cylinder { f, r } => f.o + Self::radial(f, u) * *r + f.z * v,
            Surface::Cone { f, r, sin, cos } => {
                f.o + Self::radial(f, u) * (r + v * sin) + f.z * (v * cos)
            }
            Surface::Sphere { f, r } => {
                let (sv, cv) = sin_cos(v);
                f.o + Self::radial(f, u) * (r * cv) + f.z * (r * sv)
            }
            Surface::Torus { f, major, minor } => {
                let (sv, cv) = sin_cos(v);
                f.o + Self::radial(f, u) * (major + minor * cv) + f.z * (minor * sv)
            }
            Surface::Nurbs(s) => s.eval(uv),
        }
    }

    pub fn d1(&self, uv: Vec2) -> (Point, Vec3, Vec3) {
        let d = self.d2(uv);
        (d.p, d.du, d.dv)
    }

    pub fn d2(&self, uv: Vec2) -> SurfaceD2 {
        let (u, v) = (uv.x, uv.y);
        let zero = Vec3::ZERO;
        if let Surface::Plane(f) = self {
            return SurfaceD2 {
                p: f.o + f.x * u + f.y * v,
                du: f.x,
                dv: f.y,
                duu: zero,
                duv: zero,
                dvv: zero,
            };
        }
        if let Surface::Nurbs(s) = self {
            let d = s.d2(uv);
            return SurfaceD2 { p: d.p, du: d.du, dv: d.dv, duu: d.duu, duv: d.duv, dvv: d.dvv };
        }
        let f = self.frame();
        let (s, c) = sin_cos(u);
        let e = f.x * c + f.y * s;
        let t = f.y * c - f.x * s;
        match self {
            Surface::Plane(_) | Surface::Nurbs(_) => unreachable!(),
            Surface::Cylinder { r, .. } => SurfaceD2 {
                p: f.o + e * *r + f.z * v,
                du: t * *r,
                dv: f.z,
                duu: e * -*r,
                duv: zero,
                dvv: zero,
            },
            Surface::Cone { r, sin, cos, .. } => {
                let rho = r + v * sin;
                SurfaceD2 {
                    p: f.o + e * rho + f.z * (v * cos),
                    du: t * rho,
                    dv: e * *sin + f.z * *cos,
                    duu: e * -rho,
                    duv: t * *sin,
                    dvv: zero,
                }
            }
            Surface::Sphere { r, .. } => {
                let (sv, cv) = sin_cos(v);
                SurfaceD2 {
                    p: f.o + e * (r * cv) + f.z * (r * sv),
                    du: t * (r * cv),
                    dv: e * (-r * sv) + f.z * (r * cv),
                    duu: e * (-r * cv),
                    duv: t * (-r * sv),
                    dvv: e * (-r * cv) - f.z * (r * sv),
                }
            }
            Surface::Torus { major, minor, .. } => {
                let (sv, cv) = sin_cos(v);
                let rho = major + minor * cv;
                SurfaceD2 {
                    p: f.o + e * rho + f.z * (minor * sv),
                    du: t * rho,
                    dv: e * (-minor * sv) + f.z * (minor * cv),
                    duu: e * -rho,
                    duv: t * (-minor * sv),
                    dvv: e * (-minor * cv) - f.z * (minor * sv),
                }
            }
        }
    }

    /// Signed distance from the surface, positive on the side of the natural
    /// normal, and the unit normal at the closest point.
    #[inline]
    pub fn near(&self, p: Point) -> (f64, Vec3) {
        match self {
            Surface::Plane(f) => ((p - f.o).dot(f.z), f.z),
            Surface::Cylinder { f, r } => {
                let d = p - f.o;
                let q = d.reject(f.z);
                let rho = q.norm();
                let e = if rho > on_axis(d) { q / rho } else { f.x };
                (rho - r, e)
            }
            Surface::Cone { f, r, sin, cos } => {
                let d = p - f.o;
                let z = d.dot(f.z);
                let q = d.reject(f.z);
                let rho = q.norm();
                let e = if rho > on_axis(d) { q / rho } else { f.x };
                ((rho - r) * cos - z * sin, e * *cos - f.z * *sin)
            }
            Surface::Sphere { f, r } => {
                let q = p - f.o;
                let d = q.norm();
                (d - r, if d > 1e-300 { q / d } else { f.z })
            }
            Surface::Torus { f, major, minor } => {
                let d = p - f.o;
                let q = d.reject(f.z);
                let rho = q.norm();
                let e = if rho > on_axis(d) { q / rho } else { f.x };
                let w = d - e * *major;
                let n = w.norm();
                (n - minor, if n > 1e-300 { w / n } else { e })
            }
            Surface::Nurbs(s) => s.near(p),
        }
    }

    /// The same as [`near`](Self::near). On a free-form surface the search
    /// starts at `foot`, if that is known, and leaves the parameters of the
    /// closest point there.
    #[inline]
    pub fn near_from(&self, p: Point, foot: &mut Option<Vec2>) -> (f64, Vec3) {
        let Surface::Nurbs(s) = self else { return self.near(p) };
        let uv = s.foot(p, *foot);
        *foot = Some(uv);
        s.near_at(p, uv)
    }

    #[inline]
    pub fn dist(&self, p: Point) -> f64 {
        self.near(p).0
    }

    /// Natural unit normal at a point on (or near) the surface.
    #[inline]
    pub fn normal(&self, p: Point) -> Vec3 {
        self.near(p).1
    }

    /// Parameters of the closest point. Angles are in `[0, 2π)`, latitudes and
    /// the tube angle of a torus are in `[-π/2, π/2]` and `[-π, π)`.
    pub fn invert(&self, p: Point) -> Vec2 {
        let f = self.frame();
        let q = f.to_local(p);
        if let Surface::Plane(_) = self {
            return vec2(q.x, q.y);
        }
        if let Surface::Nurbs(s) = self {
            return s.foot(p, None);
        }
        let u = wrap_angle(atan2(q.y, q.x), 0.0);
        let rho = (q.x * q.x + q.y * q.y).sqrt();
        match self {
            Surface::Plane(_) | Surface::Nurbs(_) => unreachable!(),
            Surface::Cylinder { .. } => vec2(u, q.z),
            Surface::Cone { r, sin, cos, .. } => vec2(u, (rho - r) * sin + q.z * cos),
            Surface::Sphere { .. } => vec2(u, atan2(q.z, rho)),
            Surface::Torus { major, .. } => vec2(u, atan2(q.z, rho - major)),
        }
    }

    /// Closest point on the surface.
    pub fn closest(&self, p: Point) -> Point {
        if let Surface::Nurbs(s) = self {
            return s.eval(s.foot(p, None));
        }
        let (d, n) = self.near(p);
        p - n * d
    }

    /// Periods in `u` and `v`.
    pub fn periods(&self) -> (Option<f64>, Option<f64>) {
        match self {
            Surface::Plane(_) => (None, None),
            Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. } => {
                (Some(TAU), None)
            }
            Surface::Torus { .. } => (Some(TAU), Some(TAU)),
            Surface::Nurbs(s) => {
                let s = s.surface();
                (s.closed_u().then_some(TAU), s.closed_v().then_some(TAU))
            }
        }
    }

    /// Points where the parametrisation collapses: the poles of a sphere and
    /// the apex of a cone.
    pub fn singular_points(&self) -> smallvec::SmallVec<[Point; 2]> {
        match self {
            Surface::Sphere { f, r } => smallvec::smallvec![f.o + f.z * *r, f.o - f.z * *r],
            Surface::Cone { .. } => smallvec::smallvec![self.apex().unwrap()],
            Surface::Nurbs(s) => s.poles().iter().map(|p| p.p).collect(),
            _ => smallvec::SmallVec::new(),
        }
    }

    /// Whether the surface has an inside, so that a face can cover all of it.
    pub fn is_closed(&self) -> bool {
        match self {
            Surface::Sphere { .. } => true,
            // A tube that is wider than its ring ends in two points on the axis.
            Surface::Torus { major, minor, .. } => major >= minor,
            Surface::Nurbs(s) => {
                let (a, b) = s.ends();
                s.surface().closed_u() && (s.surface().closed_v() || (a.is_some() && b.is_some()))
            }
            _ => false,
        }
    }

    /// The tip of a cone.
    pub fn apex(&self) -> Option<Point> {
        match self {
            Surface::Cone { f, r, sin, cos } => Some(f.o - f.z * (r * cos / sin)),
            _ => None,
        }
    }

    pub fn is_plane(&self) -> bool {
        matches!(self, Surface::Plane(_))
    }

    /// A polynomial that is zero on the surface and rises with distance near
    /// it, with its degree. Used to find turning points exactly.
    #[inline]
    pub fn implicit(&self, p: Point) -> f64 {
        match self {
            Surface::Plane(f) => (p - f.o).dot(f.z),
            Surface::Cylinder { f, r } => {
                let q = (p - f.o).reject(f.z);
                (q.norm2() - r * r) * 0.5 / r
            }
            Surface::Cone { f, r, sin, cos } => {
                let d = p - f.o;
                let z = d.dot(f.z);
                let q = d - f.z * z;
                (q.norm2() * cos * cos - sq(r * cos + z * sin)) * 0.5 / r.abs().max(1.0)
            }
            Surface::Sphere { f, r } => ((p - f.o).norm2() - r * r) * 0.5 / r,
            Surface::Torus { f, major, minor } => {
                let d = p - f.o;
                let z = d.dot(f.z);
                let rho = (d - f.z * z).norm();
                // The square of the usual form would lose the digits that count
                // when the tube is thin. This is the same polynomial, as the
                // tube times its image on the other side of the axis. It rises
                // no faster than the distance, also when `major` is small.
                let tube = |x: f64| x * x + z * z - minor * minor;
                tube(rho - major) * tube(rho + major) / (8.0 * major * (major + minor) * minor)
            }
            // Not a polynomial. Callers that need one treat these apart.
            Surface::Nurbs(_) => self.dist(p),
        }
    }

    pub fn implicit_degree(&self) -> usize {
        match self {
            Surface::Plane(_) => 1,
            Surface::Torus { .. } => 4,
            Surface::Nurbs(_) => 8,
            _ => 2,
        }
    }

    /// The surface after a transform, and whether its natural normal now
    /// points the other way. Analytic normals always follow the geometry.
    pub fn transformed(&self, t: &Transform) -> (Surface, bool) {
        self.moved(&mut Mover::new(t))
    }

    /// The same, sharing free-form surfaces with everything else that goes
    /// through this mover.
    pub(crate) fn moved(&self, m: &mut Mover) -> (Surface, bool) {
        let t = m.t;
        let fr = |f: &Frame| {
            let (x, z) = (t.dir(f.x), t.dir(f.z));
            Frame { o: t.point(f.o), x, y: z.cross(x), z }
        };
        let s = t.scale;
        let out = match self {
            Surface::Plane(f) => Surface::Plane(fr(f)),
            Surface::Cylinder { f, r } => Surface::Cylinder { f: fr(f), r: r * s },
            Surface::Cone { f, r, sin, cos } => {
                Surface::Cone { f: fr(f), r: r * s, sin: *sin, cos: *cos }
            }
            Surface::Sphere { f, r } => Surface::Sphere { f: fr(f), r: r * s },
            Surface::Torus { f, major, minor } => {
                Surface::Torus { f: fr(f), major: major * s, minor: minor * s }
            }
            Surface::Nurbs(s) => {
                let new = m.free.find(s).unwrap_or_else(|| m.free.keep(s, s.transformed(t)));
                return (Surface::Nurbs(new), t.is_mirror());
            }
        };
        (out, false)
    }

    /// Decides whether two surfaces are the same within `tol` over `region`.
    /// `Some(true)` means same with the same normal, `Some(false)` same with
    /// opposite normals.
    pub fn coincides(&self, other: &Surface, region: &Aabb, tol: f64) -> Option<bool> {
        let c = region.center();
        let reach = region.diagonal() * 0.5;
        // Distance between two unit directions' lines, felt at the region's edge.
        let axis_off = |f: &Frame, g: &Frame| {
            let s = f.z.cross(g.z).norm();
            let q = f.o + f.z * (c - f.o).dot(f.z);
            let off = (q - g.o).reject(g.z).norm();
            off + s * reach
        };
        match (self, other) {
            (Surface::Plane(f), Surface::Plane(g)) => {
                let d = f.z.dot(g.z);
                if d.abs() < 0.9 {
                    return None;
                }
                // How far a point of the first plane is from the second one changes
                // along one direction only, in which the region can be narrow.
                let q = c - f.z * (c - f.o).dot(f.z);
                let off = (q - g.o).dot(g.z).abs();
                let (way, half) = (g.z - f.z * d, region.size() * 0.5);
                let more = (0..3).map(|i| way[i].abs() * half[i]).sum::<f64>();
                (off + more <= tol).then_some(d > 0.0)
            }
            (Surface::Cylinder { f, r }, Surface::Cylinder { f: g, r: q }) => {
                ((r - q).abs() + axis_off(f, g) <= tol).then_some(true)
            }
            (Surface::Sphere { f, r }, Surface::Sphere { f: g, r: q }) => {
                ((r - q).abs() + f.o.dist(g.o) <= tol).then_some(true)
            }
            (Surface::Cone { f, r, sin, cos }, Surface::Cone { f: g, r: q, sin: s2, cos: c2 }) => {
                if f.z.dot(g.z) < 0.9 {
                    return None;
                }
                let z1 = (c - f.o).dot(f.z);
                let z2 = (c - g.o).dot(g.z);
                let r1 = r + z1 * sin / cos;
                let r2 = q + z2 * s2 / c2;
                let da = (sin * c2 - cos * s2).abs();
                ((r1 - r2).abs() + axis_off(f, g) + da * reach / (cos * c2) <= tol).then_some(true)
            }
            (Surface::Torus { f, major, minor }, Surface::Torus { f: g, major: m2, minor: n2 }) => {
                let s = f.z.cross(g.z).norm() * torus_reach(*major, *minor);
                ((major - m2).abs() + (minor - n2).abs() + f.o.dist(g.o) + s <= tol).then_some(true)
            }
            (Surface::Nurbs(a), Surface::Nurbs(b)) if a == b => Some(true),
            (Surface::Nurbs(_), _) | (_, Surface::Nurbs(_)) => {
                self.runs_along(other, region, tol, None)
            }
            _ => None,
        }
    }

    /// The same where at least one of them is free-form. When they are known to
    /// coincide around the point `seen`, they count as the same if they do so
    /// wherever they come close.
    pub(crate) fn runs_along(
        &self,
        o: &Surface,
        region: &Aabb,
        tol: f64,
        seen: Option<Point>,
    ) -> Option<bool> {
        let agrees = |b: Beside| if let Beside::Runs(agrees) = b { Some(agrees) } else { None };
        match (self, o) {
            // Each may have a bump that the points taken on the other one miss,
            // or lie on so little of the other that no two points fall on it.
            (Surface::Nurbs(a), Surface::Nurbs(b)) => {
                let one = a.lies_on(o, region, tol, seen);
                if one == Beside::Crosses {
                    return None;
                }
                let two = b.lies_on(self, region, tol, seen);
                agrees(one).or(agrees(two)).filter(|_| two != Beside::Crosses)
            }
            (Surface::Nurbs(s), o) | (o, Surface::Nurbs(s)) => {
                agrees(s.lies_on(o, region, tol, seen))
            }
            _ => None,
        }
    }

    /// Largest absolute normal curvature anywhere near `p`.
    pub fn max_curvature(&self, p: Point) -> f64 {
        match self {
            Surface::Plane(_) => 0.0,
            Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => 1.0 / r,
            Surface::Cone { f, cos, .. } => {
                let rho = (p - f.o).reject(f.z).norm();
                cos / rho.max(1e-12)
            }
            Surface::Torus { f, major, minor } => {
                if major >= minor {
                    return (1.0 / minor).max(1.0 / (major - minor).max(1e-12));
                }
                // The tube crosses the axis, towards which the circles around
                // it shrink.
                let rho = (p - f.o).reject(f.z).norm().max(1e-12);
                (1.0 / minor).max((rho - major).abs() / (minor * rho))
            }
            Surface::Nurbs(s) => s.sharpest(s.foot(p, None)),
        }
    }

    /// Second derivative of the surface height over its tangent plane at `p`
    /// in unit direction `t`, positive when it bends towards the normal.
    pub fn normal_curvature(&self, p: Point, t: Vec3) -> f64 {
        match self {
            Surface::Plane(_) => 0.0,
            Surface::Cylinder { f, r } => -(1.0 - sq(t.dot(f.z))) / r,
            Surface::Sphere { r, .. } => -1.0 / r,
            Surface::Cone { f, cos, .. } => {
                let q = (p - f.o).reject(f.z);
                let rho = q.norm().max(1e-300);
                let e = q / rho;
                let around = f.z.cross(e);
                -sq(t.dot(around)) * cos / rho
            }
            Surface::Torus { f, major, minor } => {
                let q = (p - f.o).reject(f.z);
                let rho = q.norm().max(1e-300);
                let e = q / rho;
                let around = f.z.cross(e);
                let ta = t.dot(around);
                let cv = (rho - major) / minor;
                -(ta * ta * cv / rho + (1.0 - ta * ta) / minor)
            }
            Surface::Nurbs(s) => s.bend(s.foot(p, None), t),
        }
    }

    /// Points where the surface normal is parallel to an axis: the only places
    /// where the inside of a face can stick out of the box of its boundary.
    pub fn extreme_points(&self, mut emit: impl FnMut(Point)) {
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        match self {
            Surface::Plane(_) | Surface::Cylinder { .. } | Surface::Nurbs(_) => {}
            Surface::Cone { .. } => emit(self.apex().unwrap()),
            Surface::Sphere { f, r } => {
                for a in axes {
                    emit(f.o + a * *r);
                    emit(f.o - a * *r);
                }
            }
            Surface::Torus { f, major, minor } => {
                for a in axes {
                    let q = a.reject(f.z);
                    // When the axis is parallel to z the extremes are whole
                    // circles; any point of each does.
                    let e = q.try_unit().unwrap_or(f.x);
                    for s in [-1.0, 1.0] {
                        for w in [-1.0, 1.0] {
                            // The surface ends where the tube crosses the axis.
                            if major + s * w * minor * a.dot(e) >= 0.0 {
                                emit(f.o + e * (major * s) + a * (minor * w));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Half angle of a cone from its sine.
pub fn half_angle(sin: f64) -> f64 {
    asin(sin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec::vec3;

    fn samples() -> Vec<Surface> {
        let f = Frame::from_zx(vec3(1.0, -2.0, 0.5), vec3(1.0, 2.0, 3.0), vec3(0.3, -1.0, 0.2));
        vec![
            Surface::Plane(f),
            Surface::Cylinder { f, r: 2.5 },
            Surface::cone(f, 3.0, 0.4),
            Surface::Sphere { f, r: 4.0 },
            Surface::Torus { f, major: 5.0, minor: 1.5 },
        ]
    }

    #[test]
    fn the_torus_polynomial_is_exact_for_thin_and_fat_tubes() {
        let f = Frame::from_zx(vec3(1.0, -2.0, 0.5), vec3(1.0, 2.0, 3.0), vec3(0.3, -1.0, 0.2));
        for (major, minor) in [(5.0, 1.5), (20.0, 0.01), (0.05, 2.1), (1e-4, 2.1)] {
            let s = Surface::Torus { f, major, minor };
            for v in [0.3, 1.1, -0.9] {
                let d = s.d2(vec2(0.7, v));
                let n = d.du.cross(d.dv).unit();
                assert!(s.implicit(d.p).abs() < 2e-14, "{s:?} {v}: {:e}", s.implicit(d.p));
                let rise = s.implicit(d.p + n * 1e-6) / 1e-6;
                assert!(rise > 0.3 && rise < 1.1, "{s:?} {v}: {rise}");
            }
        }
    }

    #[test]
    fn invert_undoes_eval_and_distance_is_signed() {
        for s in samples() {
            for (u, v) in [(0.3, 0.2), (2.0, -1.1), (5.5, 1.3), (3.1, 0.0)] {
                let uv = vec2(u, v);
                let d = s.d2(uv);
                let n = d.du.cross(d.dv).unit();
                assert!((s.invert(d.p) - uv).norm() < 1e-12, "{s:?}");
                assert!(s.dist(d.p).abs() < 1e-12);
                assert!((s.dist(d.p + n * 0.25) - 0.25).abs() < 1e-12, "{s:?}");
                assert!((s.normal(d.p) - n).norm() < 1e-12);
                assert!(s.implicit(d.p).abs() < 1e-12);
            }
        }
    }

    /// Next to the axis only rounding tells one side from another. Whatever side is
    /// taken, the normal and the closest point have to be right.
    #[test]
    fn points_on_the_axis_have_a_normal_and_a_closest_point() {
        for s in samples() {
            let f = s.frame();
            for k in 1..200 {
                let p = f.o + f.z * (0.137 * k as f64);
                let (d, n) = s.near(p);
                let h = (p - f.o).dot(f.z);
                let want = match &s {
                    Surface::Plane(_) => h,
                    Surface::Cylinder { r, .. } => -r,
                    Surface::Cone { r, sin, cos, .. } => -r * cos - h * sin,
                    Surface::Sphere { r, .. } => h - r,
                    Surface::Torus { major, minor, .. } => (major * major + h * h).sqrt() - minor,
                    Surface::Nurbs(_) => unreachable!(),
                };
                assert!((d - want).abs() < 1e-13 && (n.norm() - 1.0).abs() < 1e-14, "{s:?} {d}");
                assert!(s.dist(p - n * d).abs() < 1e-12, "{s:?} at {h}");
            }
        }
    }

    #[test]
    fn second_derivatives_and_normal_curvature_agree_with_differences() {
        for s in samples() {
            let (u, v, h) = (0.7, 0.4, 1e-5);
            let d = s.d2(vec2(u, v));
            let e = |a: f64, b: f64| s.eval(vec2(u + a, v + b));
            let near = |a: Vec3, b: Vec3| assert!((a - b).norm() < 1e-4, "{s:?} {a:?} {b:?}");
            near(d.du, (e(h, 0.0) - e(-h, 0.0)) / (2.0 * h));
            near(d.dv, (e(0.0, h) - e(0.0, -h)) / (2.0 * h));
            near(d.duu, (e(h, 0.0) + e(-h, 0.0) - d.p * 2.0) / (h * h));
            near(d.dvv, (e(0.0, h) + e(0.0, -h) - d.p * 2.0) / (h * h));
            near(d.duv, (e(h, h) - e(h, -h) - e(-h, h) + e(-h, -h)) / (4.0 * h * h));
            let n = s.normal(d.p);
            let k = s.normal_curvature(d.p, d.du.unit());
            assert!((k - d.duu.dot(n) / d.du.norm2()).abs() < 1e-9, "{s:?}");
        }
    }

    #[test]
    fn transforms_keep_points_on_the_surface() {
        let m = Transform::mirror(vec3(1.0, 2.0, 3.0), vec3(1.0, 1.0, -0.5))
            .after(&Transform::rotate(vec3(0.0, 1.0, 0.0), vec3(1.0, 0.2, 0.0), 0.7))
            .after(&Transform::scale(vec3(5.0, 0.0, 0.0), 1.7));
        let back = m.inverse();
        for s in samples() {
            let (t, _) = s.transformed(&m);
            let p = s.eval(vec2(1.0, 0.3)) + s.normal(s.eval(vec2(1.0, 0.3))) * 0.1;
            assert!((t.dist(m.point(p)) - 0.17).abs() < 1e-12);
            assert!((back.point(m.point(p)) - p).norm() < 1e-12);
        }
    }

    #[test]
    fn flush_planes_coincide_and_tilted_ones_do_not() {
        let region = Aabb { min: Vec3::splat(-10.0), max: Vec3::splat(10.0) };
        let a = Surface::plane(vec3(0.0, 0.0, 1.0), Vec3::Z);
        let b = Surface::plane(vec3(7.0, 3.0, 1.0), -Vec3::Z);
        assert_eq!(a.coincides(&b, &region, 1e-7), Some(false));
        let c = Surface::plane(vec3(0.0, 0.0, 1.0), vec3(1e-6, 0.0, 1.0));
        assert_eq!(a.coincides(&c, &region, 1e-7), None);
    }
}
