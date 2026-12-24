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
        // Of an `x` along `z` only rounding is left, which points anywhere.
        let left = x.reject(z);
        if !(left.norm2() > 1e-16 * x.norm2()) {
            return Self::from_z(o, z);
        }
        // Once more, because what is left of an `x` close to `z` is not yet
        // square to it.
        let x = left.unit().reject(z).unit();
        Frame { o, x, y: z.cross(x), z }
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

    #[test]
    fn a_frame_is_square_however_close_its_two_directions_are() {
        let mut r = Rng::new(7);
        let mut any = || vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5).unit();
        for lean in [0.0, 1e-15, 1e-12, 1e-9, 1e-7, 1e-5, 1e-3, 1.0] {
            for _ in 0..1000 {
                let (z, side) = (any(), any());
                let x = (z + side * lean).unit();
                let f = Frame::from_zx(Vec3::ZERO, z, x);
                let off = [f.x.dot(f.y), f.y.dot(f.z), f.z.dot(f.x)];
                let long = [f.x, f.y, f.z].map(|a| a.norm() - 1.0);
                assert!(off.iter().chain(&long).all(|e| e.abs() < 1e-15), "{lean}: {f:?}");
                if lean > 1e-6 {
                    assert!(f.x.dot(x) > 0.0 && f.y.dot(x).abs() < 1e-9 * lean.recip().max(1.0));
                }
            }
        }
    }
}
