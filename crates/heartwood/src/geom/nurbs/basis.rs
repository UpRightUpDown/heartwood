//! Bernstein polynomials and the sums over Bezier control points.
//!
//! Each kernel is written once with the degree as an argument, and called with
//! constant degrees for the common cases so that the compiler unrolls it.

use super::knots::{blend, mix};
use super::{Hom, MAX_DEGREE};

const CAP: usize = MAX_DEGREE + 1;

/// Runs `f` compiled for AVX where the processor has it, which more than halves
/// the time of the sums here.
///
/// AVX only does the same operations on four numbers at once instead of two,
/// so the results are the same bits. Fused multiply-add would change them and
/// is not enabled. Everything `f` calls must be marked `inline(always)`.
#[inline(always)]
pub(crate) fn wide<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(target_arch = "x86_64")]
    {
        #[target_feature(enable = "avx")]
        fn run<R>(f: impl FnOnce() -> R) -> R {
            f()
        }
        if std::is_x86_feature_detected!("avx") {
            // SAFETY: the processor has AVX, as just checked.
            return unsafe { run(f) };
        }
    }
    f()
}

#[inline(always)]
fn add(acc: &mut Hom, c: &Hom, b: f64) {
    acc[0] += c[0] * b;
    acc[1] += c[1] * b;
    acc[2] += c[2] * b;
    acc[3] += c[3] * b;
}

/// A position on a piece as its distances from the start and from the end, which
/// add up to one. Next to the end the distance from it is small. Taken as one
/// minus the other it has lost most of its digits, and with uneven weights that
/// shows in the point. So where it matters both are measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub from_start: f64,
    pub from_end: f64,
}

impl From<f64> for Place {
    #[inline(always)]
    fn from(from_start: f64) -> Place {
        Place { from_start, from_end: 1.0 - from_start }
    }
}

impl Place {
    /// The place of `t` between two numbers, or outside of them. The smaller
    /// distance is measured, and the other one is what is left.
    #[inline(always)]
    pub fn between(t: f64, a: f64, b: f64) -> Place {
        let (x, y) = (t - a, b - t);
        if x <= y { (x / (b - a)).into() } else { Place::before_end(y / (b - a)) }
    }
    /// The place half way to another one.
    pub fn middle(self, o: Place) -> Place {
        Place {
            from_start: 0.5 * (self.from_start + o.from_start),
            from_end: 0.5 * (self.from_end + o.from_end),
        }
    }
    /// The place whose distance from the end is known.
    #[inline(always)]
    pub fn before_end(from_end: f64) -> Place {
        Place { from_start: 1.0 - from_end, from_end }
    }
}

/// The Bernstein polynomials of degree `p` at a place, then their first and
/// second derivatives when `O` asks for them.
#[inline(always)]
pub(crate) fn bernstein<const C: usize, const O: usize>(
    p: usize,
    at: impl Into<Place>,
) -> [[f64; C]; O] {
    assert!(p < C && O >= 1 && O <= 3);
    let Place { from_start: x, from_end: s } = at.into();
    if C > 7 && p >= 7 {
        return products(p, x, s);
    }
    let mut out = [[0.0; C]; O];
    let mut b = [0.0; C];
    b[0] = 1.0;
    for r in 1..=p {
        // Here `b` holds degree r - 1. Derivatives are differences of the
        // polynomials one and two degrees lower.
        if O >= 2 && r == p {
            let k = p as f64;
            out[1][0] = -k * b[0];
            for i in 1..p {
                out[1][i] = k * (b[i - 1] - b[i]);
            }
            out[1][p] = k * b[p - 1];
        }
        if O >= 3 && r + 1 == p {
            let k = (p * (p - 1)) as f64;
            for i in 0..=p {
                let at = |j: usize| if j <= i && i - j < r { b[i - j] } else { 0.0 };
                out[2][i] = k * ((at(2) - at(1)) + (at(0) - at(1)));
            }
        }
        let mut carry = 0.0;
        for j in 0..r {
            let t = b[j];
            b[j] = carry + s * t;
            carry = x * t;
        }
        b[r] = carry;
    }
    out[0] = b;
    out
}

/// The same as products of the powers of both distances and the binomial numbers.
/// All factors are positive, so this is as exact as the triangle above. From
/// degree 7 on it takes less time, since it grows with the degree and not with
/// its square.
#[inline(always)]
fn products<const C: usize, const O: usize>(p: usize, x: f64, s: f64) -> [[f64; C]; O] {
    let (mut a, mut b) = ([1.0; C], [1.0; C]);
    for i in 1..=p {
        a[i] = a[i - 1] * x;
        b[i] = b[i - 1] * s;
    }
    let fill = |n: usize, out: &mut [f64]| {
        let (out, k, a) = (&mut out[..=n], &BINOMIAL[n][..=n], &a[..=n]);
        for i in 0..=n {
            out[i] = k[i] * a[i] * b[n - i];
        }
    };
    let mut out = [[0.0; C]; O];
    fill(p, &mut out[0]);
    // Derivatives are differences of the polynomials one and two degrees lower,
    // which are zero on both sides of their range.
    if O >= 2 {
        let mut low = [0.0; CAP + 1];
        fill(p - 1, &mut low[1..]);
        let k = p as f64;
        for i in 0..=p {
            out[1][i] = k * (low[i] - low[i + 1]);
        }
    }
    if O >= 3 {
        let mut low = [0.0; CAP + 2];
        fill(p - 2, &mut low[2..]);
        let k = (p * (p - 1)) as f64;
        for i in 0..=p {
            out[2][i] = k * ((low[i] - low[i + 1]) + (low[i + 2] - low[i + 1]));
        }
    }
    out
}

#[inline(always)]
fn curve_body<const C: usize, const O: usize>(p: usize, net: &[Hom], x: Place) -> [Hom; O] {
    assert!(net.len() == p + 1 && p < C);
    let b = bernstein::<C, O>(p, x);
    let mut out = [[0.0; 4]; O];
    for i in 0..=p {
        for o in 0..O {
            add(&mut out[o], &net[i], b[o][i]);
        }
    }
    out
}

// The functions below take a place apart before they pass it on. Single numbers stay
// in registers. The pair would go through memory, which costs as much as the sum for
// a low degree.

/// The same as [`curve`] for degrees above five. On its own this keeps the large
/// arrays out of the function for the common degrees, which makes both faster.
#[inline(never)]
fn high_curve<const O: usize>(p: usize, net: &[Hom], x: Place) -> [Hom; O] {
    let Place { from_start, from_end } = x;
    wide(
        #[inline(always)]
        || {
            let x = Place { from_start, from_end };
            match p {
                0..=7 => curve_body::<8, O>(p, net, x),
                _ => curve_body::<CAP, O>(p, net, x),
            }
        },
    )
}

/// Homogeneous point of a Bezier curve at `x`, followed by `O - 1` derivatives.
#[inline]
pub(crate) fn curve<const O: usize>(p: usize, net: &[Hom], x: impl Into<Place>) -> [Hom; O] {
    let x = x.into();
    if p > 5 {
        return high_curve::<O>(p, net, x);
    }
    let Place { from_start, from_end } = x;
    wide(
        #[inline(always)]
        || {
            let x = Place { from_start, from_end };
            match p {
                1 => curve_body::<2, O>(1, net, x),
                2 => curve_body::<3, O>(2, net, x),
                3 => curve_body::<4, O>(3, net, x),
                4 => curve_body::<5, O>(4, net, x),
                5 => curve_body::<6, O>(5, net, x),
                _ => curve_body::<1, O>(0, net, x),
            }
        },
    )
}

/// Derivative orders in `u` and `v` of each output of the surface kernel.
const SLOTS: [(usize, usize); 6] = [(0, 0), (1, 0), (0, 1), (2, 0), (1, 1), (0, 2)];

#[inline(always)]
fn surface_body<const C: usize, const O: usize, const K: usize>(
    p: usize,
    q: usize,
    net: &[Hom],
    x: Place,
    y: Place,
) -> [Hom; K] {
    assert!(net.len() == (p + 1) * (q + 1) && p < C && q < C);
    let bu = bernstein::<C, O>(p, x);
    let bv = bernstein::<C, O>(q, y);
    let mut out = [[0.0; 4]; K];
    // First along v, then along u, in the same order as the grid evaluation,
    // so that both give the same bits.
    for i in 0..=p {
        let mut column = [[0.0; 4]; O];
        for j in 0..=q {
            for o in 0..O {
                add(&mut column[o], &net[i + j * (p + 1)], bv[o][j]);
            }
        }
        for k in 0..K {
            let (a, b) = SLOTS[k];
            add(&mut out[k], &column[b], bu[a][i]);
        }
    }
    out
}

/// The same as [`surface`] with a degree above five.
#[inline(never)]
fn high_surface<const O: usize, const K: usize>(
    p: usize,
    q: usize,
    net: &[Hom],
    x: Place,
    y: Place,
) -> [Hom; K] {
    let Place { from_start: x0, from_end: x1 } = x;
    let Place { from_start: y0, from_end: y1 } = y;
    wide(
        #[inline(always)]
        || {
            let x = Place { from_start: x0, from_end: x1 };
            let y = Place { from_start: y0, from_end: y1 };
            match (p, q) {
                (0..=7, 0..=7) => surface_body::<8, O, K>(p, q, net, x, y),
                _ => surface_body::<CAP, O, K>(p, q, net, x, y),
            }
        },
    )
}

/// Homogeneous point of a Bezier patch and its derivatives in the order
/// `S, Su, Sv, Suu, Suv, Svv`. `K` is 1, 3 or 6 for `O` = 1, 2 or 3. In `net`
/// the `u` index runs fastest.
#[inline]
pub(crate) fn surface<const O: usize, const K: usize>(
    p: usize,
    q: usize,
    net: &[Hom],
    x: impl Into<Place>,
    y: impl Into<Place>,
) -> [Hom; K] {
    let (x, y) = (x.into(), y.into());
    if p > 5 || q > 5 {
        return high_surface::<O, K>(p, q, net, x, y);
    }
    let Place { from_start: x0, from_end: x1 } = x;
    let Place { from_start: y0, from_end: y1 } = y;
    wide(
        #[inline(always)]
        || {
            let x = Place { from_start: x0, from_end: x1 };
            let y = Place { from_start: y0, from_end: y1 };
            match (p, q) {
                (3, 3) => surface_body::<4, O, K>(3, 3, net, x, y),
                (2, 2) => surface_body::<3, O, K>(2, 2, net, x, y),
                (2, 1) => surface_body::<3, O, K>(2, 1, net, x, y),
                (3, 1) => surface_body::<4, O, K>(3, 1, net, x, y),
                (1, 1) => surface_body::<2, O, K>(1, 1, net, x, y),
                (5, 5) => surface_body::<6, O, K>(5, 5, net, x, y),
                _ => surface_body::<6, O, K>(p, q, net, x, y),
            }
        },
    )
}

/// `sum b[i] * net[i * stride]`.
#[inline(always)]
pub(crate) fn weigh(net: &[Hom], stride: usize, b: &[f64]) -> Hom {
    let mut out = [0.0; 4];
    for (i, &b) in b.iter().enumerate() {
        add(&mut out, &net[i * stride], b);
    }
    out
}

/// Binomial coefficients up to twice the largest degree.
pub(super) static BINOMIAL: [[f64; 2 * CAP]; 2 * CAP] = {
    let mut t = [[0.0; 2 * CAP]; 2 * CAP];
    let mut n = 0;
    while n < 2 * CAP {
        t[n][0] = 1.0;
        let mut k = 1;
        while k <= n {
            t[n][k] = t[n - 1][k - 1] + if k < n { t[n - 1][k] } else { 0.0 };
            k += 1;
        }
        n += 1;
    }
    t
};

/// Splits a line of Bezier control points at the position `x`. The line starts
/// at `at` and advances by `stride`. `net` keeps the second part and `first`
/// receives the first part.
pub(super) fn split(
    net: &mut [Hom],
    first: &mut [Hom],
    at: usize,
    stride: usize,
    degree: usize,
    x: f64,
) {
    for k in 0..=degree {
        first[at + k * stride] = net[at];
        for i in 0..degree - k {
            let i = at + i * stride;
            net[i] = mix(&net[i], &net[i + stride], x);
        }
    }
}

/// Control points of the part of a Bezier line between `x0` and `x1`, written
/// back in place.
pub(super) fn clip(net: &mut [Hom], at: usize, stride: usize, degree: usize, x0: Place, x1: Place) {
    if x1.from_end > 0.0 {
        for k in 1..=degree {
            for i in (k..=degree).rev() {
                net[at + i * stride] = blend(&net[at + (i - 1) * stride], &net[at + i * stride], x1);
            }
        }
    }
    if x0.from_start > 0.0 {
        // Where the first place is on the way to the second one. Its distance from
        // there is the difference of whichever two distances are shorter.
        let apart = if x0.from_end < x0.from_start {
            x0.from_end - x1.from_end
        } else {
            x1.from_start - x0.from_start
        };
        let all = x1.from_start.min(1.0);
        let x = Place { from_start: x0.from_start / all, from_end: apart / all };
        for k in 1..=degree {
            for i in 0..=degree - k {
                net[at + i * stride] = blend(&net[at + i * stride], &net[at + (i + 1) * stride], x);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_avx_path_gives_the_same_bits_as_the_plain_one() {
        let net: Vec<Hom> = (0..64)
            .map(|k| {
                let k = k as f64;
                [
                    k * 0.37 - 9.0,
                    1.0 / (k + 3.0),
                    (k * 7.3) % 5.1,
                    1.0 + (k * 0.77) % 0.9,
                ]
            })
            .collect();
        for k in 0..400 {
            let (x, y) = (Place::from(k as f64 / 399.0), Place::from((k as f64 * 0.618) % 1.0));
            let plain = surface_body::<4, 3, 6>(3, 3, &net[..16], x, y);
            assert_eq!(surface::<3, 6>(3, 3, &net[..16], x, y), plain);
            let plain = surface_body::<CAP, 3, 6>(7, 7, &net, x, y);
            assert_eq!(surface::<3, 6>(7, 7, &net, x, y), plain);
            assert_eq!(
                curve::<3>(5, &net[..6], x),
                curve_body::<6, 3>(5, &net[..6], x)
            );
        }
    }
}
