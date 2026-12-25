//! The generator of `cases.md`, and the questions that C16 draws from it.

use crate::Vec3;
use std::f64::consts::TAU;

/// splitmix64.
pub struct Random(pub u64);

impl Random {
    /// A number from 0 up to 1.
    pub fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Points in a box that is grown by a twentieth on every side, each with the
/// direction of a ray.
pub fn questions(seed: u64, n: usize, lo: Vec3, hi: Vec3) -> Vec<(Vec3, Vec3)> {
    let mut r = Random(seed);
    let mut point = || {
        std::array::from_fn(|i| lo[i] - 0.05 * (hi[i] - lo[i]) + r.unit() * (1.1 * (hi[i] - lo[i])))
    };
    let points: Vec<Vec3> = (0..n).map(|_| point()).collect();
    let mut way = || {
        let (z, a) = (2.0 * r.unit() - 1.0, TAU * r.unit());
        let q = (1.0 - z * z).sqrt();
        [q * a.cos(), q * a.sin(), z]
    };
    points.into_iter().map(|p| (p, way())).collect()
}
