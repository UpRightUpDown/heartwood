//! Turns the bytes of an input into numbers, frames and choices.
//!
//! Every choice takes whole bytes, and an input that ends early goes on with
//! zeros. So a small change of the input is a small change of what is made of it,
//! and a shorter input is a simpler one.

use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Vec2, Vec3};

pub struct Source<'a> {
    left: &'a [u8],
    /// Whether every number so far was one that a person would write.
    pub ordinary: bool,
}

impl<'a> Source<'a> {
    pub fn new(data: &'a [u8]) -> Source<'a> {
        Source { left: data, ordinary: true }
    }
    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
    }
    pub fn byte(&mut self) -> u8 {
        let Some((first, rest)) = self.left.split_first() else { return 0 };
        self.left = rest;
        *first
    }
    pub fn take(&mut self, n: usize) -> &'a [u8] {
        let (a, b) = self.left.split_at(n.min(self.left.len()));
        self.left = b;
        a
    }
    pub fn below(&mut self, n: usize) -> usize {
        self.byte() as usize % n.max(1)
    }
    pub fn flag(&mut self) -> bool {
        self.byte() & 1 != 0
    }
    pub fn u64(&mut self) -> u64 {
        (0..8).fold(0, |n, _| n << 8 | self.byte() as u64)
    }

    /// A finite number of any sign: mostly round, sometimes with many digits, near
    /// the tolerance, tiny or huge.
    pub fn number(&mut self) -> f64 {
        let b = self.byte();
        match b {
            // Halves from -10 to 39.5. The byte 20 is zero, and 0 is one.
            0 => 1.0,
            1..=99 => (b as f64 - 20.0) * 0.5,
            100..=149 => (b as f64 - 125.0) * 0.1,
            150..=199 => {
                let f = (self.byte() as f64 * 256.0 + self.byte() as f64) / 65536.0;
                ((b - 150) as f64 - 25.0 + f) * 0.37
            }
            200..=224 => {
                // A round number and a few tolerances.
                self.ordinary = false;
                let k = [0.0, 0.5, 0.9, 1.0, 1.1, 2.0, 3.0, 10.0, 30.0, 100.0];
                let c = self.byte();
                let off = k[c as usize % k.len()] * if c >= 128 { -1e-7 } else { 1e-7 };
                (b - 200) as f64 * 0.5 + off
            }
            225..=239 => {
                self.ordinary = false;
                let all = [
                    1e-7,
                    1.000001e-7,
                    2e-7,
                    1e-6,
                    1e-5,
                    1e-4,
                    1e-3,
                    1e-9,
                    1e-12,
                    1e-300,
                    5e-324,
                    -1e-7,
                    -1e-6,
                    -1e-9,
                    -0.0,
                ];
                all[(b - 225) as usize]
            }
            _ => {
                self.ordinary = false;
                let all = [
                    1e2,
                    1e3,
                    1e4,
                    1e5,
                    1e6,
                    5e6,
                    9.99e6,
                    1e7,
                    1.0000001e7,
                    1e9,
                    1e15,
                    1e300,
                    -1e3,
                    -1e6,
                    -1e7,
                    f64::MAX,
                ];
                all[(b - 240) as usize]
            }
        }
    }
    /// The same, now and then infinite or not a number.
    pub fn any(&mut self) -> f64 {
        let x = self.number();
        if x == 5e-324 || x == 1e300 || x == f64::MAX {
            return [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, x][self.below(4)];
        }
        x
    }
    /// A length that the kernel has to accept.
    pub fn size(&mut self) -> f64 {
        let x = self.number().abs();
        if x > heartwood::TOL && x <= 1e6 { x } else { 1.0 }
    }
    /// A coordinate within reach.
    pub fn place(&mut self) -> f64 {
        let x = self.number();
        if x.abs() <= 1e6 { x } else { x.signum() * 1e6 }
    }
    pub fn point(&mut self) -> Vec3 {
        match self.below(8) {
            0 => Vec3::ZERO,
            1 => vec3(self.place(), 0.0, 0.0),
            2 => vec3(0.0, self.place(), 0.0),
            3 => vec3(0.0, 0.0, self.place()),
            _ => vec3(self.place(), self.place(), self.place()),
        }
    }
    pub fn any_point(&mut self) -> Vec3 {
        if self.below(4) > 0 { self.point() } else { vec3(self.any(), self.any(), self.any()) }
    }
    pub fn flat(&mut self) -> Vec2 {
        vec2(self.any(), self.any())
    }
    /// A unit vector, often along an axis, and sometimes nearly so.
    pub fn direction(&mut self) -> Vec3 {
        let b = self.byte();
        let axes = [Vec3::Z, Vec3::X, Vec3::Y, -Vec3::Z, -Vec3::X, -Vec3::Y];
        match b {
            0..=149 => axes[b as usize % 6],
            150..=179 => {
                self.ordinary = false;
                let off = [1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-3][self.below(6)];
                let k = b as usize;
                (axes[k % 6] + axes[(k + 1) % 6] * off).unit()
            }
            _ => {
                let v = [self.byte(), self.byte(), self.byte()].map(|b| b as i8 as f64);
                vec3(v[0], v[1], v[2]).try_unit().unwrap_or(Vec3::Z)
            }
        }
    }
    pub fn frame(&mut self) -> Frame {
        let (o, z) = (self.point(), self.direction());
        let x = self.direction();
        let x = if x.cross(z).norm() < 1e-3 {
            if z.x.abs() < 0.7 { Vec3::X } else { Vec3::Y }
        } else {
            x
        };
        Frame::from_zx(o, z, x)
    }
    pub fn angle(&mut self) -> f64 {
        use std::f64::consts::PI;
        match self.byte() {
            b @ 0..=149 => (b % 25) as f64 * PI / 12.0,
            b @ 150..=199 => (b as f64 - 175.0) * 0.1,
            200..=229 => {
                self.ordinary = false;
                let off = [1e-9, 1e-7, 1e-6, 1e-4, -1e-9, -1e-7, -1e-4];
                [0.0, PI, 2.0 * PI][self.below(3)] + off[self.below(7)]
            }
            _ => self.any(),
        }
    }
}
