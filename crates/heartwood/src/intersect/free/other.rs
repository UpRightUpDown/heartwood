//! What a NURBS surface is intersected with.

use super::side::Side;
use crate::geom::Surface;
use crate::math::{Frame, Point, Transform, Vec3};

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

    /// How much the product of the vector `w` with the normal can change where
    /// the normal turns by no more than `tilt` from `n`.
    #[inline]
    pub fn lean(&self, n: Vec3, w: Vec3, tilt: f64) -> f64 {
        if tilt == 0.0 {
            return 0.0;
        }
        let up = n.dot(w).abs();
        let flat = self.across(n, w.reject(n)) * tilt;
        // On a cone the normals also lean along the ruling, but much less.
        let along = match &self.s {
            Surface::Cone { sin, cos, .. } => sin / cos * w.norm(),
            _ => 0.0,
        };
        (flat + 0.5 * tilt * tilt * (up + along)).min(w.norm() * tilt)
    }

    /// A smooth function around `p` that is zero on the surface, to second
    /// order, with a bound on what is missing within `r` of `p`.
    ///
    /// For a cylinder, a cone and a sphere this is their quadratic equation,
    /// which has no third derivative and no crease. That of a cone also holds on
    /// the other side of its apex. For a torus it is the distance.
    pub fn equation(&self, p: Point, r: f64) -> Equation {
        let round = |f: &Frame| {
            let d = p - f.o;
            let z = d.dot(f.z);
            (d - f.z * z, z)
        };
        let none = Form { all: 0.0, n: Vec3::ZERO, more: 0.0, t: Vec3::ZERO };
        match &self.s {
            Surface::Plane(_) => {
                let (value, slope) = self.s.near(p);
                Equation { value, slope, form: none, bend: 0.0, third: 0.0 }
            }
            Surface::Cylinder { f, r } => {
                let (q, _) = round(f);
                let rho = q.norm();
                let value = 0.5 * (rho - r) * (rho + r);
                let form = Form { all: 1.0, n: f.z, ..none };
                Equation { value, slope: q, form, bend: 1.0, third: 0.0 }
            }
            Surface::Cone { f, r, sin, cos } => {
                let (q, z) = round(f);
                let (tan, rho) = (sin / cos, q.norm());
                let own = r + z * tan;
                let value = 0.5 * (rho - own) * (rho + own);
                let form = Form { all: 1.0, n: f.z / *cos, ..none };
                let slope = q - f.z * (own * tan);
                Equation { value, slope, form, bend: 1.0f64.max(tan * tan), third: 0.0 }
            }
            Surface::Sphere { f, r } => {
                let q = p - f.o;
                let rho = q.norm();
                let value = 0.5 * (rho - r) * (rho + r);
                Equation { value, slope: q, form: Form { all: 1.0, ..none }, bend: 1.0, third: 0.0 }
            }
            Surface::Torus { f, major, minor } => {
                // The distance from a circle around the axis is the length of a
                // vector that contains another length. The third derivative of a
                // length is at most this over its square.
                const CUBIC: f64 = 1.155;
                let (q, z) = round(f);
                let rho = q.norm();
                let e = q / rho;
                let w = q - e * *major + f.z * z;
                let m = w.norm();
                let n = w / m;
                let (k, l) = (1.0 / (m - r), 1.0 / (rho - r));
                let clear = m > r && rho > r;
                let across = n.dot(e) / rho;
                Equation {
                    value: m - minor,
                    slope: n,
                    form: Form { all: 1.0 / m, n, more: across - 1.0 / m, t: f.z.cross(e) },
                    bend: (1.0 / m).max(across.abs()),
                    third: if clear {
                        CUBIC * (k * k + l * l) + 3.0 * k * l
                    } else {
                        f64::INFINITY
                    },
                }
            }
            Surface::Nurbs(_) => unreachable!(),
        }
    }

    /// The degree of [`Smooth::polynomial`].
    pub fn degree(&self) -> usize {
        match &self.s {
            Surface::Plane(_) => 1,
            Surface::Torus { .. } => 4,
            _ => 2,
        }
    }

    /// A polynomial that is zero on the surface, and maybe elsewhere, and a bound
    /// on its slope at `p`. Close to the surface it is about the distance.
    pub fn polynomial(&self, p: Point) -> (f64, f64) {
        match &self.s {
            Surface::Plane(_) => (self.s.near(p).0, 1.0),
            Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => {
                let e = self.equation(p, 0.0);
                (e.value / r, e.slope.norm() / r)
            }
            Surface::Cone { .. } => {
                // Next to the tip there is no size to compare with.
                let e = self.equation(p, 0.0);
                (e.value, e.slope.norm())
            }
            Surface::Torus { f, major, minor } => {
                // The usual equation of degree four is the product of the one of
                // the circle on this side of the axis with that on the other
                // side.
                let d = p - f.o;
                let z = d.dot(f.z);
                let rho = (d - f.z * z).norm();
                let (x, y) = (rho - major, rho + major);
                let m = (x * x + z * z).sqrt();
                let (own, far) = ((m - minor) * (m + minor), y * y + z * z - minor * minor);
                let one = 1.0 / (2.0 * minor * 4.0 * major * (major + minor));
                let slope = 2.0 * m * far.abs() + 2.0 * own.abs() * (y * y + z * z).sqrt();
                (own * far * one, slope * one)
            }
            Surface::Nurbs(_) => unreachable!(),
        }
    }

    /// Length of the part of a step on which the second derivative of the
    /// equation depends.
    #[inline]
    pub fn turning(&self, step: Vec3) -> f64 {
        match &self.s {
            Surface::Plane(_) => 0.0,
            Surface::Cylinder { f, .. } => step.reject(f.z).norm(),
            _ => step.norm(),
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

/// A function around a point, to second order.
pub struct Equation {
    pub value: f64,
    pub slope: Vec3,
    pub form: Form,
    /// The largest second derivative at the point, and a bound on the third
    /// one around it.
    pub bend: f64,
    pub third: f64,
}

/// A second derivative.
#[derive(Clone, Copy)]
pub struct Form {
    /// Its value in all directions perpendicular to `n`, and what comes on top
    /// along `t`.
    all: f64,
    more: f64,
    t: Vec3,
    n: Vec3,
}

impl Form {
    pub fn along(&self, a: Vec3, b: Vec3) -> f64 {
        self.all * (a.dot(b) - a.dot(self.n) * b.dot(self.n))
            + self.more * a.dot(self.t) * b.dot(self.t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec::vec3;

    /// The bounds and derivatives hold for small and large steps.
    #[test]
    fn functions_follow_their_derivatives() {
        let f = Frame::from_zx(vec3(0.1, 0.2, 0.3), vec3(1.0, 2.0, 3.0), Vec3::X);
        for s in [
            Surface::Plane(f),
            Surface::Cylinder { f, r: 0.7 },
            Surface::cone(f, 0.5, 0.6),
            Surface::cone(f, 0.5, 1.2),
            Surface::Sphere { f, r: 0.8 },
            Surface::Torus { f, major: 1.0, minor: 0.3 },
            Surface::Torus { f, major: 0.4, minor: 0.6 },
        ] {
            let b = Smooth { s };
            for i in 0..400 {
                let x = |k: f64| (i as f64 * k).fract() * 2.0 - 1.0;
                let p = vec3(x(0.618), x(0.755), x(0.569));
                let step = vec3(x(0.317), x(0.433), x(0.891)) * [1e-3, 0.03, 0.2][i % 3];
                let r = step.norm();
                let e = 1e-12;
                let near = b.around(p, r);
                let (dist, n) = b.s.near(p + step);
                if near.bend.is_finite() {
                    let l = b.across(near.n, step);
                    let line = near.dist + near.n.dot(step);
                    assert!((dist - line).abs() <= 0.5 * near.bend * l * l + e);
                    let tilt = (near.bend * l).max((n - near.n).norm());
                    for w in [Vec3::X, Vec3::Y, Vec3::Z] {
                        let lean = b.lean(near.n, w, tilt);
                        assert!((n - near.n).dot(w).abs() <= lean + e, "{:?}", b.s);
                    }
                }
                let (here, there) = (b.equation(p, r), b.equation(p + step, 0.0));
                let l = b.turning(step);
                let bent = here.form.along(step, step);
                assert!(bent.abs() <= here.bend * l * l + e, "{:?}", b.s);
                if here.third.is_infinite() {
                    continue;
                }
                let value = here.value + here.slope.dot(step) + 0.5 * bent;
                assert!((there.value - value).abs() <= here.third * r * r * r / 6.0 + e);
                for w in [Vec3::X, Vec3::Y, Vec3::Z] {
                    let slope = (here.slope.dot(w)) + here.form.along(step, w);
                    let miss = (there.slope.dot(w) - slope).abs();
                    assert!(miss <= 0.5 * here.third * r * r + e, "{:?}", b.s);
                }
                // The same surface as the distance describes. Inside a torus
                // that runs into itself that one may lead across the axis.
                if !matches!(b.s, Surface::Torus { major, minor, .. } if major < minor) {
                    let foot = b.equation(p + step - n * dist, 0.0);
                    assert!(foot.value.abs() < 1e-9, "{:?}", b.s);
                }
            }
        }
    }
}
