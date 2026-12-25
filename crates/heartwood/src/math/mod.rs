//! Vectors, frames, boxes and polynomial root finding.

pub mod aabb;
pub mod frame;
pub mod poly;
pub mod vec;

pub use aabb::Aabb;
pub use frame::{Frame, Transform};
pub use vec::{Point, Vec2, Vec3};

use std::f64::consts::{PI, TAU};

// All transcendental functions go through these wrappers, so results are the
// same on every platform instead of depending on the system maths library.

#[inline]
pub fn sin_cos(a: f64) -> (f64, f64) {
    libm::sincos(a)
}
#[inline]
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}
#[inline]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}
#[inline]
pub fn asin(x: f64) -> f64 {
    libm::asin(x.clamp(-1.0, 1.0))
}
#[inline]
pub fn acos(x: f64) -> f64 {
    libm::acos(x.clamp(-1.0, 1.0))
}
#[inline]
pub fn sinh(x: f64) -> f64 {
    libm::sinh(x)
}
#[inline]
pub fn cosh(x: f64) -> f64 {
    libm::cosh(x)
}
#[inline]
pub fn asinh(x: f64) -> f64 {
    libm::asinh(x)
}
#[inline]
pub fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}
#[inline]
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}
#[inline]
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}
#[inline]
pub fn powf(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}
/// `x` multiplied `n` times. The function of the standard library may multiply
/// in another order on another platform.
#[inline]
pub fn powi(x: f64, n: u32) -> f64 {
    (0..n).fold(1.0, |y, _| y * x)
}

/// Moves `a` by whole turns into `[lo, lo + 2π)`.
#[inline]
pub fn wrap_angle(a: f64, lo: f64) -> f64 {
    let mut r = a - ((a - lo) / TAU).floor() * TAU;
    if r < lo {
        r += TAU;
    }
    if r >= lo + TAU {
        r -= TAU;
    }
    r
}

/// Moves `a` by whole periods to within half a period of `near`.
#[inline]
pub fn unwrap_near(a: f64, near: f64, period: f64) -> f64 {
    a - ((a - near) / period).round() * period
}

/// Signed smallest difference between two angles, in `[-π, π]`.
#[inline]
pub fn angle_diff(a: f64, b: f64) -> f64 {
    let d = a - b;
    d - (d / TAU).round() * TAU
}

#[inline]
pub fn sq(x: f64) -> f64 {
    x * x
}

pub const HALF_PI: f64 = PI * 0.5;
