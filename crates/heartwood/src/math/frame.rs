use super::vec::{Vec3, vec3};
use super::sin_cos;

/// A right-handed orthonormal coordinate frame.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Frame {
    pub o: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

impl Default for Frame {
    fn default() -> Self {
        Self::WORLD
    }
}

impl Frame {
    pub const WORLD: Frame = Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Y, z: Vec3::Z };

    /// A frame at `o` with the given z axis and an arbitrary x axis.
    pub fn from_z(o: Vec3, z: Vec3) -> Frame {
        let z = z.unit();
        let x = z.any_perp();
        Frame { o, x, y: z.cross(x), z }
    }
    /// A frame at `o` with z axis `z` and x axis as close to `x` as possible.
    pub fn from_zx(o: Vec3, z: Vec3, x: Vec3) -> Frame {
        let z = z.unit();
        let across = x.reject(z);
        // Next to z little is left of x, and the rounding errors in that are
        // not square to z. Taking the part along z away a second time cures
        // it. If that part was large, the rest was nothing but rounding errors.
        let x = if across.norm2() > 0.01 * x.norm2() {
            across.try_unit()
        } else {
            let again = across.try_unit().map(|x| x.reject(z));
            again.filter(|x| x.norm2() > 0.25).map(Vec3::unit)
        };
        match x {
            Some(x) => Frame { o, x, y: z.cross(x), z },
            None => Self::from_z(o, z),
        }
    }
    #[inline]
    pub fn to_local(&self, p: Vec3) -> Vec3 {
        self.dir_to_local(p - self.o)
    }
    #[inline]
    pub fn dir_to_local(&self, d: Vec3) -> Vec3 {
        vec3(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }
    #[inline]
    pub fn to_world(&self, p: Vec3) -> Vec3 {
        self.o + self.dir_to_world(p)
    }
    #[inline]
    pub fn dir_to_world(&self, d: Vec3) -> Vec3 {
        self.x * d.x + self.y * d.y + self.z * d.z
    }
    pub fn at(&self, o: Vec3) -> Frame {
        Frame { o, ..*self }
    }
    /// Distance of a point from the z axis, given relative to the origin, and
    /// the unit vector towards it. That is square to the axis also where only
    /// rounding is left of the distance, and `x` on the axis itself.
    #[inline]
    pub fn radial(&self, d: Vec3) -> (f64, Vec3) {
        let (a, b) = (d.dot(self.x), d.dot(self.y));
        let rho = (a * a + b * b).sqrt();
        (rho, if rho > 1e-150 { self.x * (a / rho) + self.y * (b / rho) } else { self.x })
    }
    /// The same origin and x axis with y and z reversed.
    pub fn flipped(&self) -> Frame {
        Frame { o: self.o, x: self.x, y: -self.y, z: -self.z }
    }
}

/// A rigid motion with optional uniform scale and mirror: `p -> scale * R p + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// Images of the unit axes. Orthonormal; left-handed when mirrored.
    pub cols: [Vec3; 3],
    pub t: Vec3,
    pub scale: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Transform =
        Transform { cols: [Vec3::X, Vec3::Y, Vec3::Z], t: Vec3::ZERO, scale: 1.0 };

    pub fn translate(t: Vec3) -> Self {
        Transform { t, ..Self::IDENTITY }
    }
    /// Rotation by `angle` radians about the line through `o` along `axis`.
    pub fn rotate(o: Vec3, axis: Vec3, angle: f64) -> Self {
        let a = axis.unit();
        let (s, c) = sin_cos(angle);
        let f = |v: Vec3| v * c + a.cross(v) * s + a * (a.dot(v) * (1.0 - c));
        let cols = [f(Vec3::X), f(Vec3::Y), f(Vec3::Z)];
        let r = Transform { cols, t: Vec3::ZERO, scale: 1.0 };
        Transform { t: o - r.dir(o), ..r }
    }
    pub fn scale(o: Vec3, s: f64) -> Self {
        assert!(s > 0.0 && s.is_finite(), "scale must be positive");
        Transform { t: o * (1.0 - s), scale: s, ..Self::IDENTITY }
    }
    /// Mirror in the plane through `o` with normal `n`.
    pub fn mirror(o: Vec3, n: Vec3) -> Self {
        let n = n.unit();
        let f = |v: Vec3| v - n * (2.0 * n.dot(v));
        Transform {
            cols: [f(Vec3::X), f(Vec3::Y), f(Vec3::Z)],
            t: n * (2.0 * n.dot(o)),
            scale: 1.0,
        }
    }
    /// The motion that carries the world frame onto `f`.
    pub fn to_frame(f: &Frame) -> Self {
        Transform { cols: [f.x, f.y, f.z], t: f.o, scale: 1.0 }
    }
    /// `self` after `first`.
    pub fn after(&self, first: &Transform) -> Transform {
        Transform {
            cols: first.cols.map(|c| self.dir(c)),
            t: self.point(first.t),
            scale: self.scale * first.scale,
        }
    }
    pub fn inverse(&self) -> Transform {
        let c = &self.cols;
        let cols = [
            vec3(c[0].x, c[1].x, c[2].x),
            vec3(c[0].y, c[1].y, c[2].y),
            vec3(c[0].z, c[1].z, c[2].z),
        ];
        let r = Transform { cols, t: Vec3::ZERO, scale: 1.0 / self.scale };
        Transform { t: -(r.dir(self.t) * r.scale), ..r }
    }
    pub fn is_mirror(&self) -> bool {
        self.cols[0].cross(self.cols[1]).dot(self.cols[2]) < 0.0
    }
    #[inline]
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.dir(p) * self.scale + self.t
    }
    /// Rotates (and mirrors) a direction, without scaling it.
    #[inline]
    pub fn dir(&self, d: Vec3) -> Vec3 {
        self.cols[0] * d.x + self.cols[1] * d.y + self.cols[2] * d.z
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;

    /// The hint for x may be as close to z as it likes, or be z itself.
    #[test]
    fn frames_are_square_whatever_the_hint() {
        // Rounding errors of a few 1e-16, over the 0.1 that is left of x at
        // least where the part along z is taken away once only.
        const NEAR: f64 = 1e-14;
        let mut rng = Rng::new(1);
        for _ in 0..2000 {
            let mut r = || rng.unit() - 0.5;
            let (z, e) = (vec3(r(), r(), r()).unit(), vec3(r(), r(), r()));
            for off in [0.0, 1e-300, 1e-17, 1e-16, 1e-15, 1e-13, 1e-10, 1e-6, 1e-3, 1.0] {
                for (sign, long) in [(1.0, 1.0), (-1.0, 1e-6), (1.0, 1e6)] {
                    let f = Frame::from_zx(Vec3::ZERO, z, (z * sign + e * off) * long);
                    let skew = f.x.dot(f.y).abs().max(f.y.dot(f.z).abs()).max(f.z.dot(f.x).abs());
                    let long = [f.x, f.y, f.z].map(|v| (v.norm() - 1.0).abs());
                    assert!(skew < NEAR && long.iter().all(|&l| l < NEAR), "{off:e}: {f:?}");
                }
            }
        }
    }
}
