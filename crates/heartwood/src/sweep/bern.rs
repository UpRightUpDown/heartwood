//! Polynomials over the range from 0 to 1 as Bernstein coefficients.
//!
//! A polynomial stays between its smallest and its largest coefficient. That
//! turns a claim about all points of a curve, such as "these two vectors are
//! square to each other to within this much", into a look at a few numbers.

use crate::math::Vec3;
use smallvec::SmallVec;
use std::ops::{Add, Mul};

pub(super) type Poly = SmallVec<[f64; 16]>;

/// A vector with a polynomial for each coordinate, all of one degree.
#[derive(Clone, Debug)]
pub(super) struct Way(pub SmallVec<[Vec3; 10]>);

/// Largest degree of a product.
const MOST: usize = 64;

/// Binomial coefficients up to [`MOST`].
static CHOOSE: [[f64; MOST + 1]; MOST + 1] = {
    let mut t = [[0.0; MOST + 1]; MOST + 1];
    let mut n = 0;
    while n <= MOST {
        t[n][0] = 1.0;
        let mut k = 1;
        while k <= n {
            t[n][k] = t[n - 1][k - 1] + t[n - 1][k];
            k += 1;
        }
        n += 1;
    }
    t
};

/// The product of two polynomials whose coefficients may be of any kind.
fn product<A, B, C, D>(a: &[A], b: &[B], times: impl Fn(A, B) -> C) -> D
where
    A: Copy,
    B: Copy,
    C: Default + Add<Output = C> + Mul<f64, Output = C>,
    D: FromIterator<C>,
{
    let (m, n) = (a.len() - 1, b.len() - 1);
    let term = |k: usize, i: usize| {
        times(a[i], b[k - i]) * (CHOOSE[m][i] * CHOOSE[n][k - i] / CHOOSE[m + n][k])
    };
    let sum = |k: usize| (k.saturating_sub(n)..=k.min(m)).fold(C::default(), |s, i| s + term(k, i));
    (0..=m + n).map(sum).collect()
}

pub(super) fn mul(a: &[f64], b: &[f64]) -> Poly {
    product(a, b, |x, y| x * y)
}

/// The same polynomial with a higher degree.
pub(super) fn raised(a: &[f64], degree: usize) -> Poly {
    let one: Poly = SmallVec::from_elem(1.0, degree + 2 - a.len());
    mul(a, &one)
}

/// `a + k b`.
pub(super) fn plus(a: &[f64], k: f64, b: &[f64]) -> Poly {
    let n = a.len().max(b.len()) - 1;
    raised(a, n).iter().zip(raised(b, n)).map(|(x, y)| x + k * y).collect()
}

/// Both halves of a polynomial.
pub(super) fn halves(a: &[f64]) -> [Poly; 2] {
    let n = a.len();
    let mut right: Poly = SmallVec::from_slice(a);
    let mut left = Poly::with_capacity(n);
    for k in 0..n {
        left.push(right[0]);
        for i in 0..n - 1 - k {
            right[i] = 0.5 * (right[i] + right[i + 1]);
        }
    }
    [left, right]
}

/// A bound for the size of a polynomial.
pub(super) fn size(a: &[f64]) -> f64 {
    a.iter().fold(0.0, |m, x| m.max(x.abs()))
}

impl Way {
    pub fn dot(&self, o: &Way) -> Poly {
        product(&self.0, &o.0, |x, y| x.dot(y))
    }

    /// The derivative by a parameter that runs over a stretch of length `h`.
    pub fn slope(&self, h: f64) -> Way {
        let n = self.0.len() - 1;
        Way(self.0.windows(2).map(|w| (w[1] - w[0]) * (n as f64 / h)).collect())
    }

    pub fn cross(&self, o: &Way) -> Way {
        Way(product(&self.0, &o.0, |x, y| x.cross(y)))
    }

    pub fn times(&self, k: &[f64]) -> Way {
        Way(product(&self.0, k, |x, k| x * k))
    }

    /// `self + k o`.
    pub fn plus(&self, k: f64, o: &Way) -> Way {
        let n = self.0.len().max(o.0.len()) - 1;
        let sum = |(x, y): (&Vec3, &Vec3)| *x + *y * k;
        Way(self.raised(n).0.iter().zip(&o.raised(n).0).map(sum).collect())
    }

    pub fn raised(&self, degree: usize) -> Way {
        if self.0.len() == degree + 1 {
            return self.clone();
        }
        let one: Poly = SmallVec::from_elem(1.0, degree + 2 - self.0.len());
        self.times(&one)
    }

    /// The length of the longest coefficient, which bounds that of the vector.
    pub fn size(&self) -> f64 {
        self.0.iter().map(|v| v.norm()).fold(0.0, f64::max)
    }

    #[cfg(test)]
    pub fn at(&self, x: f64) -> Vec3 {
        let mut c = self.0.clone();
        for k in 1..c.len() {
            for i in 0..c.len() - k {
                c[i] = c[i] * (1.0 - x) + c[i + 1] * x;
            }
        }
        c[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;

    fn at(a: &[f64], x: f64) -> f64 {
        let n = a.len() - 1;
        let term = |i: usize| CHOOSE[n][i] * x.powi(i as i32) * (1.0 - x).powi((n - i) as i32);
        a.iter().enumerate().map(|(i, c)| c * term(i)).sum()
    }

    #[test]
    fn products_and_sums_of_polynomials() {
        let mut r = Rng::new(1);
        for (m, n) in [(0, 3), (1, 1), (3, 7), (7, 7), (2, 14)] {
            let mut any = |k: usize| -> Poly { (0..=k).map(|_| r.unit() - 0.5).collect() };
            let (a, b) = (any(m), any(n));
            let (p, s) = (mul(&a, &b), plus(&a, 2.0, &b));
            for i in 0..=10 {
                let x = i as f64 / 10.0;
                assert!((at(&p, x) - at(&a, x) * at(&b, x)).abs() < 1e-15);
                assert!((at(&s, x) - at(&a, x) - 2.0 * at(&b, x)).abs() < 1e-15);
                assert!(at(&p, x).abs() <= size(&p) + 1e-15);
                let [l, r] = halves(&p);
                let half = if x < 0.5 { at(&l, 2.0 * x) } else { at(&r, 2.0 * x - 1.0) };
                assert!((half - at(&p, x)).abs() < 1e-15);
            }
        }
    }

    #[test]
    fn slopes_of_ways() {
        // (t, t^2, t^3) over a stretch of length 2.
        let v = |x, y, z| Vec3::new(x, y, z);
        let t = 1.0 / 3.0;
        let w = Way(smallvec::smallvec![
            v(0.0, 0.0, 0.0),
            v(t, 0.0, 0.0),
            v(2.0 * t, t, 0.0),
            v(1.0, 1.0, 1.0)
        ]);
        let d = w.slope(2.0);
        for x in [0.0, 0.3, 1.0] {
            assert!((w.at(x) - v(x, x * x, x * x * x)).norm() < 1e-15);
            assert!((w.raised(7).at(x) - w.at(x)).norm() < 1e-15);
            assert!((d.at(x) - v(1.0, 2.0 * x, 3.0 * x * x) * 0.5).norm() < 1e-15);
        }
        let (a, b) = (w.at(0.3), d.at(0.3));
        assert!((w.cross(&d).at(0.3) - a.cross(b)).norm() < 1e-15);
        assert!((w.plus(-2.0, &d).at(0.3) - (a - b * 2.0)).norm() < 1e-15);
        assert!((w.times(&[1.0, 3.0]).at(0.3) - a * 1.6).norm() < 1e-15);
        assert!((at(&w.dot(&w), 0.5) - (0.25 + 1.0 / 16.0 + 1.0 / 64.0)).abs() < 1e-15);
    }
}
