//! What a NURBS surface is intersected with.

use super::side::Side;
use crate::geom::Surface;
use crate::math::{Point, Transform, Vec3};

pub enum Against<'a> {
    Smooth(Smooth),
    Patches(Side<'a>),
}

/// An analytic surface, near the origin that the patches also use. It is never
/// a free-form one.
pub struct Smooth {
    pub s: Surface,
}

/// The distance from an analytic surface around a point.
pub struct Near {
    pub dist: f64,
    pub n: Vec3,
    /// Bound on the second derivative of the distance in the ball asked for.
    /// Infinite when the ball reaches to where the distance has a crease, such
    /// as the axis of a cylinder.
    pub bend: f64,
    /// Radius of that ball.
    pub reach: f64,
}

impl Smooth {
    /// Moves the surface to the new origin. Planes, cylinders and cones also
    /// get their own origin close to it, which keeps the numbers small.
    pub fn new(s: &Surface, origin: Point) -> Self {
        let mut s = s.transformed(&Transform::translate(-origin)).0;
        match &mut s {
            Surface::Plane(f) => f.o = f.z * f.o.dot(f.z),
            Surface::Cylinder { f, .. } => f.o = f.o.reject(f.z),
            Surface::Cone { f, r, sin, cos } => {
                let h = -f.o.dot(f.z);
                *r += h * *sin / *cos;
                f.o = f.o.reject(f.z);
            }
            _ => {}
        }
        Smooth { s }
    }

    /// Size of the numbers that the distance is made of.
    pub fn size(&self) -> f64 {
        let own = match &self.s {
            Surface::Plane(_) => 0.0,
            Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => *r,
            Surface::Cone { r, .. } => r.abs(),
            Surface::Torus { major, minor, .. } => major.abs() + minor,
            Surface::Nurbs(_) => unreachable!(),
        };
        self.s.frame().o.abs().max_elem() + own
    }

    /// The distance at `p` and what bounds it within `r` of `p`.
    #[inline]
    pub fn around(&self, p: Point, r: f64) -> Near {
        let (dist, n) = self.s.near(p);
        let axis = |q: Vec3, z: Vec3| q.reject(z).norm();
        // Curvature of the surface at the points that matter.
        let k = match &self.s {
            Surface::Plane(_) => 0.0,
            Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => 1.0 / r,
            Surface::Cone { f, cos, .. } => {
                let rho = axis(p - f.o, f.z) - r;
                if rho > 0.0 { cos / rho } else { f64::INFINITY }
            }
            Surface::Nurbs(_) => f64::INFINITY,
            Surface::Torus { f, major, minor } => {
                if major > minor {
                    (1.0 / minor).max(1.0 / (major - minor))
                } else {
                    let rho = axis(p - f.o, f.z) - r;
                    if rho > 0.0 {
                        (1.0 / minor)
                            .max((rho - major).abs().max(rho + 2.0 * r - major) / (minor * rho))
                    } else {
                        f64::INFINITY
                    }
                }
            }
        };
        // Towards a centre of curvature the distance bends more sharply.
        let share = k * (dist.abs() + r);
        let bend = if share < 0.5 { k / (1.0 - share) } else { f64::INFINITY };
        Near { dist, n, bend, reach: r }
    }

    /// Length of the part of a step across which the normal turns. Along the
    /// rulings of cylinders and cones it stays the same.
    #[inline]
    pub fn across(&self, n: Vec3, step: Vec3) -> f64 {
        match &self.s {
            Surface::Plane(_) => 0.0,
            Surface::Cylinder { f, .. } => step.reject(f.z).norm(),
            Surface::Cone { f, .. } => match f.z.reject(n).try_unit() {
                Some(g) => step.reject(g).norm(),
                None => step.norm(),
            },
            Surface::Sphere { .. } | Surface::Torus { .. } | Surface::Nurbs(_) => step.norm(),
        }
    }

    /// The second derivative of the distance along two tangent vectors.
    pub fn second(&self, p: Point, n: Vec3, a: Vec3, b: Vec3) -> f64 {
        let q = |t: Vec3| {
            let t = t.reject(n);
            let l = t.norm2();
            if l > 0.0 { -self.s.normal_curvature(p, t / l.sqrt()) * l } else { 0.0 }
        };
        0.25 * (q(a + b) - q(a - b))
    }
}
