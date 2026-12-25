//! Numbers with 256 bits, which are 77 digits, and vectors of them.

use heartwood::math::{Aabb, Vec3};
use rug::Float;
use rug::ops::Pow;
use std::cmp::Ordering;
use std::ops::{Add, Div, Mul, Neg, Sub};

pub const BITS: u32 = 256;

#[derive(Clone, Debug)]
pub struct Q(pub Float);

pub fn q(x: f64) -> Q {
    Q(Float::with_val(BITS, x))
}

macro_rules! op {
    ($t:ident $f:ident $o:tt) => {
        impl $t<Q> for Q { type Output = Q; fn $f(self, b: Q) -> Q { Q(self.0 $o b.0) } }
        impl $t<&Q> for Q { type Output = Q; fn $f(self, b: &Q) -> Q { Q(self.0 $o &b.0) } }
        impl $t<Q> for &Q { type Output = Q; fn $f(self, b: Q) -> Q { Q(&self.0 $o b.0) } }
        impl $t<&Q> for &Q { type Output = Q; fn $f(self, b: &Q) -> Q { Q(Float::with_val(BITS, &self.0 $o &b.0)) } }
        impl $t<f64> for Q { type Output = Q; fn $f(self, b: f64) -> Q { Q(self.0 $o b) } }
        impl $t<f64> for &Q { type Output = Q; fn $f(self, b: f64) -> Q { Q(Float::with_val(BITS, &self.0 $o b)) } }
    };
}
op!(Add add +);
op!(Sub sub -);
op!(Mul mul *);
op!(Div div /);

impl Neg for Q {
    type Output = Q;
    fn neg(self) -> Q {
        Q(-self.0)
    }
}
impl Neg for &Q {
    type Output = Q;
    fn neg(self) -> Q {
        Q(Float::with_val(BITS, -&self.0))
    }
}
impl PartialEq for Q {
    fn eq(&self, o: &Q) -> bool {
        self.0 == o.0
    }
}
impl PartialOrd for Q {
    fn partial_cmp(&self, o: &Q) -> Option<Ordering> {
        self.0.partial_cmp(&o.0)
    }
}

impl Q {
    pub fn pi() -> Q {
        Q(Float::with_val(BITS, rug::float::Constant::Pi))
    }
    pub fn f(&self) -> f64 {
        self.0.to_f64()
    }
    pub fn sqrt(&self) -> Q {
        Q(self.0.clone().max(&Float::with_val(BITS, 0)).sqrt())
    }
    pub fn abs(&self) -> Q {
        Q(self.0.clone().abs())
    }
    pub fn sin(&self) -> Q {
        Q(self.0.clone().sin())
    }
    pub fn cos(&self) -> Q {
        Q(self.0.clone().cos())
    }
    pub fn sinh(&self) -> Q {
        Q(self.0.clone().sinh())
    }
    pub fn cosh(&self) -> Q {
        Q(self.0.clone().cosh())
    }
    pub fn atan2(&self, x: &Q) -> Q {
        Q(self.0.clone().atan2(&x.0))
    }
    pub fn acos(&self) -> Q {
        Q(self.0.clone().acos())
    }
    pub fn asin(&self) -> Q {
        Q(self.0.clone().asin())
    }
    pub fn powi(&self, n: u32) -> Q {
        Q(self.0.clone().pow(n))
    }
    pub fn sq(&self) -> Q {
        self * self
    }
    pub fn floor(&self) -> Q {
        Q(self.0.clone().floor())
    }
    pub fn sign(&self) -> i32 {
        match self.0.cmp0() {
            Some(Ordering::Less) => -1,
            Some(Ordering::Greater) => 1,
            _ => 0,
        }
    }
    pub fn max(self, o: Q) -> Q {
        if self < o { o } else { self }
    }
    pub fn min(self, o: Q) -> Q {
        if self > o { o } else { self }
    }
    /// How far a double is from this number.
    pub fn off(&self, x: f64) -> f64 {
        (self - x).abs().f()
    }
}

#[derive(Clone, Debug)]
pub struct V(pub Q, pub Q, pub Q);

pub fn v(p: Vec3) -> V {
    V(q(p.x), q(p.y), q(p.z))
}

impl V {
    pub fn dot(&self, o: &V) -> Q {
        &self.0 * &o.0 + &self.1 * &o.1 + &self.2 * &o.2
    }
    pub fn cross(&self, o: &V) -> V {
        V(
            &self.1 * &o.2 - &self.2 * &o.1,
            &self.2 * &o.0 - &self.0 * &o.2,
            &self.0 * &o.1 - &self.1 * &o.0,
        )
    }
    pub fn plus(&self, o: &V) -> V {
        V(&self.0 + &o.0, &self.1 + &o.1, &self.2 + &o.2)
    }
    pub fn minus(&self, o: &V) -> V {
        V(&self.0 - &o.0, &self.1 - &o.1, &self.2 - &o.2)
    }
    pub fn times(&self, k: &Q) -> V {
        V(&self.0 * k, &self.1 * k, &self.2 * k)
    }
    pub fn norm(&self) -> Q {
        self.dot(self).sqrt()
    }
    pub fn unit(&self) -> V {
        self.times(&(q(1.0) / self.norm()))
    }
    pub fn dist(&self, o: &V) -> Q {
        self.minus(o).norm()
    }
    pub fn at(&self, i: usize) -> &Q {
        [&self.0, &self.1, &self.2][i]
    }
    pub fn f(&self) -> Vec3 {
        Vec3::new(self.0.f(), self.1.f(), self.2.f())
    }
    /// How far a point in doubles is from this one.
    pub fn off(&self, p: Vec3) -> f64 {
        self.dist(&v(p)).f()
    }
    /// How far the point sticks out of a box, zero or less inside.
    pub fn outside(&self, b: &Aabb) -> f64 {
        (0..3)
            .map(|i| (q(b.min[i]) - self.at(i)).f().max((self.at(i) - b.max[i]).f()))
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

/// A polynomial by its coefficients of 1, x, x², and so on.
pub fn horner(c: &[Q], x: &Q) -> Q {
    c.iter().rev().fold(q(0.0), |s, a| s * x + a)
}

/// Coefficients of powers from Bernstein coefficients on [0, 1].
pub fn powers(c: &[f64]) -> Vec<Q> {
    let c: Vec<Q> = c.iter().map(|&x| q(x)).collect();
    powers_q(&c)
}
pub fn powers_q(c: &[Q]) -> Vec<Q> {
    // Forward differences times binomials.
    let n = c.len() - 1;
    let mut d = c.to_vec();
    let mut out = vec![d[0].clone()];
    let mut binom = q(1.0);
    for k in 1..=n {
        for i in 0..=n - k {
            d[i] = &d[i + 1] - &d[i];
        }
        binom = binom * (n - k + 1) as f64 / k as f64;
        out.push(&d[0] * &binom);
    }
    out
}

pub fn derivative(c: &[Q]) -> Vec<Q> {
    c.iter().enumerate().skip(1).map(|(k, a)| a * k as f64).collect()
}

/// All real roots in [a, b], in order, also those of even order. They are found
/// between the roots of the derivative, so none can hide.
pub fn roots(c: &[Q], a: &Q, b: &Q) -> Vec<Q> {
    let size = c.iter().fold(q(0.0), |s, x| s.max(x.abs()));
    if size.sign() == 0 {
        return vec![];
    }
    let tiny = &size * &q(2.0).powi(180);
    let _ = tiny;
    let zero = Q(size.0.clone() >> 190u32);
    let mut n = c.len();
    while n > 1 && c[n - 1].abs() <= Q(size.0.clone() >> 230u32) {
        n -= 1;
    }
    let c = &c[..n];
    if n == 1 {
        return vec![];
    }
    if n == 2 {
        let r = -(&c[0] / &c[1]);
        return if &r >= a && &r <= b { vec![r] } else { vec![] };
    }
    let d = derivative(c);
    let mut stops = vec![a.clone()];
    stops.extend(roots(&d, a, b));
    stops.push(b.clone());
    let vals: Vec<Q> = stops.iter().map(|x| horner(c, x)).collect();
    let mut out: Vec<Q> = vec![];
    let mut put = |x: Q| {
        if out.last().is_none_or(|y| (&x - y).abs() > Q(q(1.0).0 >> 150u32)) {
            out.push(x);
        }
    };
    for i in 0..stops.len() {
        if vals[i].abs() <= zero {
            put(stops[i].clone());
        }
        if i + 1 < stops.len()
            && vals[i].abs() > zero
            && vals[i + 1].abs() > zero
            && vals[i].sign() != vals[i + 1].sign()
        {
            put(root_between(
                &|x| (horner(c, x), horner(&d, x)),
                &stops[i],
                &stops[i + 1],
                vals[i].sign(),
            ));
        }
    }
    out
}

/// Newton's method, kept between two places of different sign.
pub fn root_between(g: &dyn Fn(&Q) -> (Q, Q), a: &Q, b: &Q, sa: i32) -> Q {
    let (mut a, mut b) = (a.clone(), b.clone());
    let mut x = (&a + &b) * 0.5;
    let mut last = &b - &a;
    for _ in 0..400 {
        let (f, d) = g(&x);
        if f.sign() == 0 {
            return x;
        }
        if f.sign() == sa {
            a = x.clone()
        } else {
            b = x.clone()
        }
        let step = if d.sign() == 0 { q(f64::MAX) } else { &f / &d };
        let mut y = &x - &step;
        if !(y > a && y < b) || step.abs() * 2.0 > last.abs() {
            y = (&a + &b) * 0.5;
        }
        last = &y - &x;
        x = y;
        if last.abs() <= Q(q(1.0).0 >> 240u32) * (x.abs() + 1e-30) {
            break;
        }
    }
    x
}
