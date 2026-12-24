//! Four single precision numbers at a time, for box tests.
//!
//! Every operation is exact IEEE arithmetic, lane by lane, so the plain version
//! and the ones made of processor instructions give the same bits. Only for the
//! smaller or larger of 0 and -0, or of a number and one that is not, processors
//! may differ. No box holds the latter, and the sign of 0 changes no comparison.

#[cfg(target_arch = "x86_64")]
mod imp {
    use std::arch::x86_64::*;

    #[derive(Clone, Copy)]
    pub struct F4(__m128);

    // SSE2 is part of every x86-64 processor.
    impl F4 {
        #[inline(always)]
        pub fn new(v: &[f32; 4]) -> F4 {
            // SAFETY: the pointer is good for four floats and need not be aligned.
            F4(unsafe { _mm_loadu_ps(v.as_ptr()) })
        }
        #[inline(always)]
        pub fn splat(v: f32) -> F4 {
            F4(unsafe { _mm_set1_ps(v) })
        }
        #[inline(always)]
        pub fn add(self, o: F4) -> F4 {
            F4(unsafe { _mm_add_ps(self.0, o.0) })
        }
        #[inline(always)]
        pub fn sub(self, o: F4) -> F4 {
            F4(unsafe { _mm_sub_ps(self.0, o.0) })
        }
        #[inline(always)]
        pub fn mul(self, o: F4) -> F4 {
            F4(unsafe { _mm_mul_ps(self.0, o.0) })
        }
        #[inline(always)]
        pub fn min(self, o: F4) -> F4 {
            F4(unsafe { _mm_min_ps(self.0, o.0) })
        }
        #[inline(always)]
        pub fn max(self, o: F4) -> F4 {
            F4(unsafe { _mm_max_ps(self.0, o.0) })
        }
        /// Bit `i` is set where lane `i` is at most that of `o`.
        #[inline(always)]
        pub fn le(self, o: F4) -> u32 {
            unsafe { _mm_movemask_ps(_mm_cmple_ps(self.0, o.0)) as u32 }
        }
        #[inline(always)]
        pub fn array(self) -> [f32; 4] {
            let mut out = [0.0; 4];
            // SAFETY: as for `new`.
            unsafe { _mm_storeu_ps(out.as_mut_ptr(), self.0) };
            out
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod imp {
    use std::arch::aarch64::*;

    #[derive(Clone, Copy)]
    pub struct F4(float32x4_t);

    // NEON is part of every 64-bit ARM processor that Rust has a standard
    // library for.
    impl F4 {
        #[inline(always)]
        pub fn new(v: &[f32; 4]) -> F4 {
            // SAFETY: the pointer is good for four floats.
            F4(unsafe { vld1q_f32(v.as_ptr()) })
        }
        #[inline(always)]
        pub fn splat(v: f32) -> F4 {
            F4(unsafe { vdupq_n_f32(v) })
        }
        #[inline(always)]
        pub fn add(self, o: F4) -> F4 {
            F4(unsafe { vaddq_f32(self.0, o.0) })
        }
        #[inline(always)]
        pub fn sub(self, o: F4) -> F4 {
            F4(unsafe { vsubq_f32(self.0, o.0) })
        }
        #[inline(always)]
        pub fn mul(self, o: F4) -> F4 {
            F4(unsafe { vmulq_f32(self.0, o.0) })
        }
        #[inline(always)]
        pub fn min(self, o: F4) -> F4 {
            F4(unsafe { vminq_f32(self.0, o.0) })
        }
        #[inline(always)]
        pub fn max(self, o: F4) -> F4 {
            F4(unsafe { vmaxq_f32(self.0, o.0) })
        }
        /// Bit `i` is set where lane `i` is at most that of `o`.
        #[inline(always)]
        pub fn le(self, o: F4) -> u32 {
            unsafe {
                let bits = [1u32, 2, 4, 8];
                vaddvq_u32(vandq_u32(vcleq_f32(self.0, o.0), vld1q_u32(bits.as_ptr())))
            }
        }
        #[inline(always)]
        pub fn array(self) -> [f32; 4] {
            let mut out = [0.0; 4];
            // SAFETY: the pointer is good for four floats.
            unsafe { vst1q_f32(out.as_mut_ptr(), self.0) };
            out
        }
    }
}

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod imp {
    use std::arch::wasm32::*;

    #[derive(Clone, Copy)]
    pub struct F4(v128);

    impl F4 {
        #[inline(always)]
        pub fn new(v: &[f32; 4]) -> F4 {
            F4(f32x4(v[0], v[1], v[2], v[3]))
        }
        #[inline(always)]
        pub fn splat(v: f32) -> F4 {
            F4(f32x4_splat(v))
        }
        #[inline(always)]
        pub fn add(self, o: F4) -> F4 {
            F4(f32x4_add(self.0, o.0))
        }
        #[inline(always)]
        pub fn sub(self, o: F4) -> F4 {
            F4(f32x4_sub(self.0, o.0))
        }
        #[inline(always)]
        pub fn mul(self, o: F4) -> F4 {
            F4(f32x4_mul(self.0, o.0))
        }
        #[inline(always)]
        pub fn min(self, o: F4) -> F4 {
            F4(f32x4_pmin(o.0, self.0))
        }
        #[inline(always)]
        pub fn max(self, o: F4) -> F4 {
            F4(f32x4_pmax(o.0, self.0))
        }
        /// Bit `i` is set where lane `i` is at most that of `o`.
        #[inline(always)]
        pub fn le(self, o: F4) -> u32 {
            i32x4_bitmask(f32x4_le(self.0, o.0)) as u32
        }
        #[inline(always)]
        pub fn array(self) -> [f32; 4] {
            [
                f32x4_extract_lane::<0>(self.0),
                f32x4_extract_lane::<1>(self.0),
                f32x4_extract_lane::<2>(self.0),
                f32x4_extract_lane::<3>(self.0),
            ]
        }
    }
}

#[cfg(any(
    test,
    not(any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        all(target_arch = "wasm32", target_feature = "simd128")
    ))
))]
mod plain {
    #[derive(Clone, Copy)]
    pub struct F4([f32; 4]);

    impl F4 {
        #[inline(always)]
        fn both(self, o: F4, f: impl Fn(f32, f32) -> f32) -> F4 {
            F4(std::array::from_fn(|i| f(self.0[i], o.0[i])))
        }
        #[inline(always)]
        pub fn new(v: &[f32; 4]) -> F4 {
            F4(*v)
        }
        #[inline(always)]
        pub fn splat(v: f32) -> F4 {
            F4([v; 4])
        }
        #[inline(always)]
        pub fn add(self, o: F4) -> F4 {
            self.both(o, |a, b| a + b)
        }
        #[inline(always)]
        pub fn sub(self, o: F4) -> F4 {
            self.both(o, |a, b| a - b)
        }
        #[inline(always)]
        pub fn mul(self, o: F4) -> F4 {
            self.both(o, |a, b| a * b)
        }
        #[inline(always)]
        pub fn min(self, o: F4) -> F4 {
            self.both(o, |a, b| if a < b { a } else { b })
        }
        #[inline(always)]
        pub fn max(self, o: F4) -> F4 {
            self.both(o, |a, b| if a > b { a } else { b })
        }
        /// Bit `i` is set where lane `i` is at most that of `o`.
        #[inline(always)]
        pub fn le(self, o: F4) -> u32 {
            (0..4).fold(0, |m, i| m | ((self.0[i] <= o.0[i]) as u32) << i)
        }
        #[inline(always)]
        pub fn array(self) -> [f32; 4] {
            self.0
        }
    }
}

#[cfg(any(
    target_arch = "x86_64",
    target_arch = "aarch64",
    all(target_arch = "wasm32", target_feature = "simd128")
))]
pub(crate) use imp::F4;
#[cfg(not(any(
    target_arch = "x86_64",
    target_arch = "aarch64",
    all(target_arch = "wasm32", target_feature = "simd128")
)))]
pub(crate) use plain::F4;

/// Eight numbers at a time.
#[derive(Clone, Copy)]
pub struct F8(F4, F4);

impl F8 {
    #[inline(always)]
    pub fn new(v: &[f32; 8]) -> F8 {
        let (a, b) = v.split_at(4);
        F8(F4::new(a.try_into().unwrap()), F4::new(b.try_into().unwrap()))
    }
    #[inline(always)]
    pub fn splat(v: f32) -> F8 {
        F8(F4::splat(v), F4::splat(v))
    }
    #[inline(always)]
    pub fn add(self, o: F8) -> F8 {
        F8(self.0.add(o.0), self.1.add(o.1))
    }
    #[inline(always)]
    pub fn sub(self, o: F8) -> F8 {
        F8(self.0.sub(o.0), self.1.sub(o.1))
    }
    #[inline(always)]
    pub fn mul(self, o: F8) -> F8 {
        F8(self.0.mul(o.0), self.1.mul(o.1))
    }
    #[inline(always)]
    pub fn min(self, o: F8) -> F8 {
        F8(self.0.min(o.0), self.1.min(o.1))
    }
    #[inline(always)]
    pub fn max(self, o: F8) -> F8 {
        F8(self.0.max(o.0), self.1.max(o.1))
    }
    /// Bit `i` is set where lane `i` is at most that of `o`.
    #[inline(always)]
    pub fn le(self, o: F8) -> u32 {
        self.0.le(o.0) | self.1.le(o.1) << 4
    }
    #[inline(always)]
    pub fn array(self) -> [f32; 8] {
        let ([a, b, c, d], [e, f, g, h]) = (self.0.array(), self.1.array());
        [a, b, c, d, e, f, g, h]
    }
}

#[cfg(test)]
mod tests {
    use crate::audit::Rng;

    #[test]
    fn processor_instructions_and_plain_code_give_the_same_bits() {
        let mut r = Rng::new(5);
        for _ in 0..2000 {
            let mut any = || -> [f32; 4] {
                std::array::from_fn(|_| {
                    let big = libm::exp2(60.0 * r.unit() - 30.0);
                    ((r.unit() - 0.5) * big) as f32
                })
            };
            let (a, mut b) = (any(), any());
            b[1] = a[1];
            macro_rules! all {
                ($t:ty) => {{
                    let (x, y) = (<$t>::new(&a), <$t>::new(&b));
                    let s = <$t>::splat(a[2]);
                    let out = [x.add(y), x.sub(y), x.mul(y), x.min(y), x.max(y), x.mul(s)];
                    (out.map(|v| v.array().map(f32::to_bits)), x.le(y), y.le(x))
                }};
            }
            assert_eq!(all!(super::F4), all!(super::plain::F4));
        }
    }
}
