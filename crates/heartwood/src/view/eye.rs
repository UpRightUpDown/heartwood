//! Where the viewer stands, and where the points of a body are in the picture.

use crate::math::vec::vec3;
use crate::math::{Aabb, Frame, Point, Transform, Vec3};

/// Takes points of one body into the picture. There `x` runs to the right, `y`
/// upwards and `z` towards the viewer.
///
/// A placed copy is not moved for this. The axes of the picture are brought to the
/// body that the copies share.
#[derive(Clone, Copy, Debug)]
pub(super) struct Eye {
    pub x: Vec3,
    pub y: Vec3,
    /// The direction towards the viewer.
    pub w: Vec3,
    off: Vec3,
    pub scale: f64,
    /// The copy is a mirror image, so left and right are exchanged.
    pub mirror: bool,
}

impl Eye {
    pub fn new(picture: &Frame, at: &Transform) -> Eye {
        let back = |d: Vec3| vec3(at.cols[0].dot(d), at.cols[1].dot(d), at.cols[2].dot(d));
        Eye {
            x: back(picture.x),
            y: back(picture.y),
            w: back(picture.z),
            off: picture.to_local(at.t),
            scale: at.scale,
            mirror: at.is_mirror(),
        }
    }
    #[inline]
    pub fn dir(&self, d: Vec3) -> Vec3 {
        vec3(self.x.dot(d), self.y.dot(d), self.w.dot(d)) * self.scale
    }
    #[inline]
    pub fn to(&self, p: Point) -> Vec3 {
        self.dir(p) + self.off
    }
    /// The point of the body that is at `q` in the picture.
    #[inline]
    pub fn back(&self, q: Vec3) -> Point {
        let q = (q - self.off) / self.scale;
        self.x * q.x + self.y * q.y + self.w * q.z
    }
    /// The direction in the body that looks like `d`, with its length.
    pub fn back_dir(&self, d: Vec3) -> Vec3 {
        (self.x * d.x + self.y * d.y + self.w * d.z) / self.scale
    }
    pub fn box_of(&self, b: &Aabb) -> Aabb {
        let (c, h) = (self.to(b.center()), b.size() * (0.5 * self.scale));
        let reach = vec3(self.x.abs().dot(h), self.y.abs().dot(h), self.w.abs().dot(h));
        Aabb { min: c - reach, max: c + reach }
    }
}
