//! Zeros of smooth functions on an interval, found from their turning points.
//!
//! Every curve against surface problem in the kernel reduces to one question:
//! where is a signed distance `g(t)` zero, and what sign has it on each side?
//! Between two neighbouring turning points `g` is monotone, so its signs at the
//! turning points decide everything: crossings, touches and coincidence come out
//! of the same pass and cannot contradict each other.

use smallvec::SmallVec;
use std::sync::OnceLock;

/// Largest degree of a polynomial that is given by its values.
pub const MAX_DEGREE: usize = 16;

pub type Params = SmallVec<[f64; 12]>;

/// One place where `g` is zero within tolerance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zero {
    pub t: f64,
    /// Sign of `g` just before: -1, +1, or 0 at the start of the range.
    pub before: i8,
    /// Sign of `g` just after: -1, +1, or 0 at the end of the range.
    pub after: i8,
}

impl Zero {
    /// True when `g` changes sign here.
    pub fn crosses(&self) -> bool {
        self.before * self.after < 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Zeros {
    /// `|g| <= tol` on the whole range.
    Everywhere,
    At(SmallVec<[Zero; 4]>),
}

impl Zeros {
    pub fn points(&self) -> &[Zero] {
        match self {
            Zeros::Everywhere => &[],
            Zeros::At(z) => z,
        }
    }
}

#[inline]
fn sign(v: f64, tol: f64) -> i8 {
    if v > tol {
        1
    } else if v < -tol {
        -1
    } else {
        0
    }
}

/// Finds the zeros of `g` on `[t0, t1]`. `turning` must hold every interior
/// parameter where `g` can change between rising and falling, in any order.
pub fn zeros(g: impl Fn(f64) -> f64, t0: f64, t1: f64, turning: &Params, tol: f64) -> Zeros {
    let mut ts: SmallVec<[f64; 16]> = SmallVec::new();
    ts.push(t0);
    ts.extend(turning.iter().copied().filter(|&t| t > t0 && t < t1));
    ts.push(t1);
    ts.sort_unstable_by(f64::total_cmp);
    let vals: SmallVec<[(f64, i8); 16]> = ts
        .iter()
        .map(|&t| {
            let v = g(t);
            (v, sign(v, tol))
        })
        .collect();
    if vals.iter().all(|v| v.1 == 0) {
        return Zeros::Everywhere;
    }
    let mut out = SmallVec::new();
    let n = ts.len();
    let mut i = 0;
    while i < n {
        if vals[i].1 == 0 {
            // A run of turning points that all lie within tolerance is one event.
            let mut j = i;
            while j + 1 < n && vals[j + 1].1 == 0 {
                j += 1;
            }
            let before = if i == 0 { 0 } else { vals[i - 1].1 };
            let after = if j + 1 == n { 0 } else { vals[j + 1].1 };
            let t = if before * after < 0 {
                find_root(&g, ts[i - 1], vals[i - 1].0, ts[j + 1], vals[j + 1].0)
            } else if before == 0 && i == 0 {
                t0
            } else if after == 0 && j + 1 == n {
                t1
            } else {
                (i..=j)
                    .min_by(|&a, &b| vals[a].0.abs().total_cmp(&vals[b].0.abs()))
                    .map(|k| ts[k])
                    .unwrap()
            };
            out.push(Zero { t, before, after });
            i = j + 1;
        } else {
            if i + 1 < n && vals[i].1 * vals[i + 1].1 < 0 {
                let t = find_root(&g, ts[i], vals[i].0, ts[i + 1], vals[i + 1].0);
                out.push(Zero { t, before: vals[i].1, after: vals[i + 1].1 });
            }
            i += 1;
        }
    }
    Zeros::At(out)
}

/// Root of `g` between `a` and `b`, where it has opposite signs. Uses the
/// Illinois variant of false position with a bisection safeguard.
pub fn find_root(g: impl Fn(f64) -> f64, a: f64, fa: f64, b: f64, fb: f64) -> f64 {
    find_root_to(g, a, fa, b, fb, 0.0)
}

/// Like [`find_root`], but `tol` away from the root is close enough.
pub fn find_root_to(g: impl Fn(f64) -> f64, a: f64, fa: f64, b: f64, fb: f64, tol: f64) -> f64 {
    let (mut a, mut fa, mut b, mut fb) = (a, fa, b, fb);
    let mut side = 0i8;
    // The sign at `b`, kept apart because halving a tiny value can end in zero.
    let up = fb > 0.0 || fa < 0.0;
    // Nothing is gained by going on below this.
    let least = 1e-20 * (b - a).abs() + 1e-300;
    // How far the next look beyond an end goes.
    let mut leap = 1.0;
    // Every fourth step halves the interval at least, so it always gets there.
    for it in 0..300 {
        let w = b - a;
        if w.abs() <= 4.0 * f64::EPSILON * (a.abs() + b.abs()) + tol + least {
            break;
        }
        let mut m = if it % 4 == 3 { a + 0.5 * w } else { b - fb * w / (fb - fa) };
        if !(m > a.min(b) && m < a.max(b)) {
            m = a + 0.5 * w;
        }
        let mut fm = g(m);
        if fm == 0.0 {
            return m;
        }
        let at_b = (fm > 0.0) == up;
        let (end, far) = if at_b { (b, a) } else { (a, b) };
        let close = 2.0 * f64::EPSILON * m.abs() + tol + least;
        let step = 2.0 * close * leap;
        if (m - end).abs() <= close && step < (far - m).abs() {
            // Either the root is here, or the value at this end is so small that the
            // line between the ends says nothing about the root. A look at the other
            // side tells, and goes farther each time.
            let n = m + step.copysign(far - m);
            let fnext = g(n);
            if fnext == 0.0 {
                return n;
            }
            if (fnext > 0.0) != (fm > 0.0) {
                if leap == 1.0 {
                    return if fnext.abs() < fm.abs() { n } else { m };
                }
                (a, fa, b, fb) = if at_b { (n, fnext, m, fm) } else { (m, fm, n, fnext) };
                (leap, side) = (1.0, 0);
                continue;
            }
            (m, fm) = (n, fnext);
            leap *= 32.0;
        }
        if at_b {
            b = m;
            fb = fm;
            if side == 1 {
                fa *= 0.5;
            }
            side = 1;
        } else {
            a = m;
            fa = fm;
            if side == -1 {
                fb *= 0.5;
            }
            side = -1;
        }
    }
    if fa.abs() < fb.abs() { a } else { b }
}

/// Like [`find_root`], for a `g` that takes long to work out and is nearly the
/// same as `rough`, which does not. Asks for `g` two or three times instead of
/// a dozen.
pub fn find_root_near(
    rough: impl Fn(f64) -> f64,
    g: impl Fn(f64) -> f64,
    a: f64,
    fa: f64,
    b: f64,
    fb: f64,
) -> f64 {
    let (ra, rb) = (rough(a), rough(b));
    if (ra > 0.0) == (rb > 0.0) {
        return find_root(g, a, fa, b, fb);
    }
    let (lo, hi) = (a.min(b), a.max(b));
    let small = 4.0 * f64::EPSILON * (a.abs() + b.abs());
    let mut x = find_root_to(&rough, a, ra, b, rb, 1e-7 * (hi - lo));
    let h = 1e-3 * (hi - lo);
    let (l, r) = ((x - h).max(lo), (x + h).min(hi));
    let mut slope = (rough(r) - rough(l)) / (r - l);
    let mut fx = g(x);
    for _ in 0..6 {
        let step = -fx / slope;
        let y = (x + step).clamp(lo, hi);
        if step.abs() <= small {
            return y;
        }
        let fy = g(y);
        // Every step has to bring the root much closer.
        if !(fy.abs() < 0.1 * fx.abs()) {
            if step.abs() <= 1e-10 * (hi - lo) {
                // Only rounding is left.
                return if fy.abs() < fx.abs() { y } else { x };
            }
            break;
        }
        slope = (fy - fx) / (y - x);
        (x, fx) = (y, fy);
    }
    find_root(g, a, fa, b, fb)
}

/// Interpolation nodes on `[0, 1]` for a polynomial of degree `n`.
pub fn nodes(n: usize) -> &'static [f64] {
    &table(n).0
}

/// Nodes, and the matrix that turns values at the nodes into Bernstein
/// coefficients.
fn table(n: usize) -> &'static (Vec<f64>, Vec<f64>) {
    static TABLES: [OnceLock<(Vec<f64>, Vec<f64>)>; MAX_DEGREE + 1] =
        [const { OnceLock::new() }; MAX_DEGREE + 1];
    TABLES[n].get_or_init(|| {
        let m = n + 1;
        let xs: Vec<f64> = (0..m)
            .map(|i| {
                if n == 0 {
                    0.5
                } else {
                    0.5 - 0.5 * libm::cos(std::f64::consts::PI * i as f64 / n as f64)
                }
            })
            .collect();
        // Invert the Bernstein collocation matrix by Gauss-Jordan elimination.
        let mut a = vec![0.0; m * 2 * m];
        for i in 0..m {
            let x = xs[i];
            let mut binom = 1.0;
            for j in 0..m {
                a[i * 2 * m + j] =
                    binom * libm::pow(x, j as f64) * libm::pow(1.0 - x, (n - j) as f64);
                binom = binom * (n - j) as f64 / (j + 1) as f64;
            }
            a[i * 2 * m + m + i] = 1.0;
        }
        for c in 0..m {
            let p = (c..m)
                .max_by(|&i, &j| a[i * 2 * m + c].abs().total_cmp(&a[j * 2 * m + c].abs()))
                .unwrap();
            for k in 0..2 * m {
                a.swap(c * 2 * m + k, p * 2 * m + k);
            }
            let d = 1.0 / a[c * 2 * m + c];
            for k in 0..2 * m {
                a[c * 2 * m + k] *= d;
            }
            for r in 0..m {
                let f = a[r * 2 * m + c];
                if r != c && f != 0.0 {
                    for k in 0..2 * m {
                        a[r * 2 * m + k] -= f * a[c * 2 * m + k];
                    }
                }
            }
        }
        let inv = (0..m).flat_map(|i| a[i * 2 * m + m..(i + 1) * 2 * m].to_vec()).collect();
        (xs, inv)
    })
}

/// Bernstein coefficients of the polynomial with these values at [`nodes`].
pub fn bernstein<const M: usize>(vals: &[f64; M]) -> [f64; M] {
    let inv = &table(M - 1).1;
    std::array::from_fn(|i| (0..M).map(|j| inv[i * M + j] * vals[j]).sum())
}

/// Turning points in `(0, 1)` of the polynomial of degree `n` whose values at
/// [`nodes`]`(n)` are `vals`. Turning points that move the value by less than
/// `noise` in total are not reported.
pub fn turning_points(vals: &[f64], noise: f64, mut emit: impl FnMut(f64)) {
    let n = vals.len() - 1;
    if n < 2 {
        return;
    }
    let c = coefficients(vals);
    let mut d = [0.0; MAX_DEGREE + 1];
    let mut total = 0.0;
    for i in 0..n {
        d[i] = c[i + 1] - c[i];
        total += d[i].abs();
    }
    if total <= noise {
        return;
    }
    bernstein_roots(&d[..n], &mut emit);
}

/// Roots in `(0, 1)` of the polynomial whose values at [`nodes`] are `vals`.
/// A polynomial that stays below `noise` has none.
pub fn roots_from_values(vals: &[f64], noise: f64, mut emit: impl FnMut(f64)) {
    if vals.iter().all(|v| v.abs() <= noise) {
        return;
    }
    bernstein_roots(&coefficients(vals)[..vals.len()], &mut emit);
}

/// Bernstein coefficients of the polynomial with these values at [`nodes`], as
/// many as there are values.
pub fn coefficients(vals: &[f64]) -> [f64; MAX_DEGREE + 1] {
    let m = vals.len();
    let inv = &table(m - 1).1;
    let mut c = [0.0; MAX_DEGREE + 1];
    for i in 0..m {
        c[i] = (0..m).map(|j| inv[i * m + j] * vals[j]).sum();
    }
    c
}

/// Roots in `(0, 1)` of a polynomial in Bernstein form. A root of higher
/// multiplicity may be reported more than once, very close together.
pub fn bernstein_roots(c: &[f64], emit: &mut impl FnMut(f64)) {
    match c.len() {
        0 | 1 => return,
        2 => {
            if opposite(c[0], c[1]) {
                emit(c[0] / (c[0] - c[1]));
            }
            return;
        }
        _ => {}
    }
    isolate(c.into(), 0.0, 1.0, 0, emit);
}

type Coefficients = SmallVec<[f64; MAX_DEGREE + 1]>;

/// Whether one number is above zero and the other one below. The product of two
/// small numbers can be zero.
fn opposite(a: f64, b: f64) -> bool {
    (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0)
}

fn isolate(c: Coefficients, a: f64, b: f64, depth: u32, emit: &mut impl FnMut(f64)) {
    let m = c.len();
    // Descartes: the number of sign changes bounds the number of roots, and one
    // sign change means exactly one root.
    let mut changes = 0;
    let mut last = 0.0f64;
    for &v in &c {
        if v != 0.0 {
            if opposite(last, v) {
                changes += 1;
            }
            last = v;
        }
    }
    if changes == 0 {
        return;
    }
    if changes == 1 && c[0] != 0.0 && c[m - 1] != 0.0 {
        let x = find_root(|x| de_casteljau(&c, x), 0.0, c[0], 1.0, c[m - 1]);
        emit(a + x * (b - a));
        return;
    }
    if depth >= 30 {
        emit(0.5 * (a + b));
        return;
    }
    // Split off centre, so that symmetric problems do not put a root on the cut.
    const S: f64 = 0.4871;
    let (mut left, mut w) = (c.clone(), c);
    for k in 0..m {
        left[k] = w[0];
        for i in 0..m - 1 - k {
            w[i] = w[i] * (1.0 - S) + w[i + 1] * S;
        }
    }
    // After the triangle, `w` holds the right half in order.
    let mid = a + S * (b - a);
    if w[0] == 0.0 {
        // Both halves are open at the cut, so neither of them reports this root.
        emit(mid);
    }
    isolate(left, a, mid, depth + 1, emit);
    isolate(w, mid, b, depth + 1, emit);
}

#[inline]
fn de_casteljau(c: &[f64], x: f64) -> f64 {
    // Horner-like evaluation in Bernstein form, linear in the degree.
    let n = c.len() - 1;
    let s = 1.0 - x;
    let mut acc = c[0] * s;
    let mut binom = 1.0;
    let mut xp = 1.0;
    for i in 1..n {
        binom = binom * (n - i + 1) as f64 / i as f64;
        xp *= x;
        acc = (acc + binom * xp * c[i]) * s;
    }
    acc + xp * x * c[n]
}

/// Real roots of `a x^2 + b x + c`, smallest first, without cancellation.
pub fn quadratic(a: f64, b: f64, c: f64) -> SmallVec<[f64; 2]> {
    let mut out = SmallVec::new();
    if a == 0.0 {
        if b != 0.0 {
            out.push(-c / b);
        }
        return out;
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return out;
    }
    let q = -0.5 * (b + disc.sqrt().copysign(b));
    let (r1, r2) = (q / a, if q == 0.0 { 0.0 } else { c / q });
    out.push(r1.min(r2));
    out.push(r1.max(r2));
    out
}

/// Turning points of an arbitrary smooth function, from piecewise polynomial
/// models of degree 8 that are split until they match the function to `err` at
/// three more places.
///
/// Three places prove nothing. A function that is made to match there and waves
/// between them loses its turning points here. So this is only for functions of
/// which no better form is known: distances to free-form surfaces, and distances
/// along curves that are found by Newton's method. Callers split the range where
/// the function is not smooth. A polynomial has its turning points from its
/// coefficients instead.
///
/// `err` may be smaller than the rounding error of `g`. The search stops at that
/// error too, which it measures.
pub fn turning_points_of(g: &impl Fn(f64) -> f64, t0: f64, t1: f64, err: f64, out: &mut Params) {
    const N: usize = 8;
    // `last` is the error of the piece that this one is a half of.
    fn go(
        g: &impl Fn(f64) -> f64,
        (a, b): (f64, f64),
        err: f64,
        last: f64,
        depth: u32,
        out: &mut Params,
    ) {
        let xs = nodes(N);
        let mut v = [0.0; N + 1];
        for i in 0..=N {
            v[i] = g(a + (b - a) * xs[i]);
        }
        // The function is not known better than its rounding, and splitting on
        // would only chase that.
        let size = v.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
        let least = v.iter().fold(f64::INFINITY, |m: f64, x| m.min(x.abs()));
        let coarse = 64.0 * f64::EPSILON * size;
        let known = err.max(coarse);
        let model = |x: f64| -> f64 {
            // Barycentric interpolation at Chebyshev points of the second kind.
            let (mut num, mut den) = (0.0, 0.0);
            for i in 0..=N {
                let mut w = if i % 2 == 0 { 1.0 } else { -1.0 };
                if i == 0 || i == N {
                    w *= 0.5;
                }
                let k = w / (x - xs[i]);
                num += k * v[i];
                den += k;
            }
            num / den
        };
        let off = [0.0903, 0.4371, 0.8237]
            .iter()
            .fold(0.0, |w: f64, &x| w.max((model(x) - g(a + (b - a) * x)).abs()));
        // Half the length makes the error of a good fit hundreds of times
        // smaller. One that stays comes from waves or from rounding. A fit turns
        // rounding of one unit into an error of four at most.
        let fits = off <= known;
        let stuck = !fits && off > 0.125 * last && off <= 8.0 * rounding(g, a, b);
        // The rounding of large values can hide a whole crossing where the function
        // comes near zero. The values there are small and known better, so the search
        // goes on until they are apart from the large ones. Each step halves the
        // interval, and 40 of them leave less than 1e-12 of it.
        let hidden = coarse > err && least < 0.1 * size;
        if !stuck && (!fits && depth < 12 || hidden && depth < 40) {
            let m = 0.5 * (a + b);
            go(g, (a, m), err, off, depth + 1, out);
            out.push(m);
            go(g, (m, b), err, off, depth + 1, out);
            return;
        }
        turning_points(&v, known, |x| out.push(a + (b - a) * x));
    }
    go(g, (t0, t1), err, f64::INFINITY, 0, out);
}

/// About the size of the rounding error of `g` between `a` and `b`.
///
/// The second difference over steps of 1e-7 of the length is 1e-14 of the second
/// derivative by the part of the length. Even a wave that goes up and down a
/// hundred times in the piece has less than 1e-8 of its height there. So what
/// shows is rounding, of `g` and of its parameter.
fn rounding(g: &impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    let h = 1e-7 * (b - a);
    [0.2113, 0.5487, 0.7891]
        .map(|x| a + (b - a) * x)
        .map(|t| (g(t - h) - 2.0 * g(t) + g(t + h)).abs())
        .into_iter()
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poly_turning(f: impl Fn(f64) -> f64, n: usize) -> Params {
        let v: Vec<f64> = nodes(n).iter().map(|&x| f(x)).collect();
        let mut out = Params::new();
        turning_points(&v, 1e-14, |x| out.push(x));
        out.sort_unstable_by(f64::total_cmp);
        out
    }

    #[test]
    fn finds_crossings_touches_and_coincidence_in_one_pass() {
        // (x - 0.2)(x - 0.6)^2 crosses at 0.2 and touches at 0.6.
        let f = |x: f64| (x - 0.2) * (x - 0.6) * (x - 0.6);
        let t = poly_turning(f, 3);
        assert_eq!(t.len(), 2);
        let z = zeros(f, 0.0, 1.0, &t, 1e-9);
        let z = z.points();
        assert_eq!(z.len(), 2);
        assert!((z[0].t - 0.2).abs() < 1e-14 && z[0].before == -1 && z[0].after == 1);
        assert!((z[1].t - 0.6).abs() < 1e-7 && z[1].before == 1 && z[1].after == 1);

        assert_eq!(zeros(|x| 1e-10 * x, 0.0, 1.0, &Params::new(), 1e-9), Zeros::Everywhere);
    }

    #[test]
    fn a_shallow_dip_below_tolerance_is_one_touch_not_two_crossings() {
        let f = |x: f64| (x - 0.5) * (x - 0.5) - 1e-10;
        let z = zeros(f, 0.0, 1.0, &poly_turning(f, 2), 1e-9);
        assert_eq!(z.points().len(), 1);
        assert!(!z.points()[0].crosses());
    }

    #[test]
    fn degree_eight_roots_are_all_found() {
        let r = [0.05, 0.06, 0.21, 0.5, 0.51, 0.77, 0.93, 0.99];
        let f = |x: f64| r.iter().map(|k| x - k).product::<f64>() * 1e6;
        let z = zeros(f, 0.0, 1.0, &poly_turning(f, 8), 1e-12);
        let z = z.points();
        assert_eq!(z.len(), 8);
        for (z, r) in z.iter().zip(r) {
            assert!((z.t - r).abs() < 1e-6, "{} {}", z.t, r);
        }
    }

    #[test]
    fn a_root_exactly_on_a_cut_is_found() {
        // The value at the first cut is zero to the last bit.
        for sign in [1.0, -1.0] {
            let mut found = Vec::new();
            bernstein_roots(&[-0.9742 * sign, 0.5129 * sign, 0.0], &mut |t| found.push(t));
            assert_eq!(found, [0.4871]);
        }
    }

    #[test]
    fn waves_larger_than_the_error_are_found() {
        // Waves of 500 times the error, too fine for the first few pieces.
        let (tol, high) = (1e-7, 5e-5);
        let g = |t: f64| high * libm::sin(150.0 * t + 0.3);
        let mut turning = Params::new();
        turning_points_of(&g, 0.0, 1.0, tol, &mut turning);
        assert_eq!(zeros(g, 0.0, 1.0, &turning, tol).points().len(), 47);
    }

    #[test]
    fn rounding_is_not_searched() {
        // The height of a flat hyperbola with its centre far away, which is rounded
        // to 1e-10, and one that is nothing but rounding at its start.
        let far = |t: f64| (1e6 + 1500.0 * libm::cosh(t)) - 1e6 - 2500.0;
        let flat = |t: f64| (1e3 + 0.1 * t * t * t * t) - 1e3 - 0.01;
        for err in [1e-13, 0.0] {
            let calls = std::cell::Cell::new(0);
            for (g, turn) in [(&far as &dyn Fn(f64) -> f64, 0.0), (&flat, 0.0)] {
                calls.set(0);
                let g = |t: f64| {
                    calls.set(calls.get() + 1);
                    g(t)
                };
                let mut out = Params::new();
                turning_points_of(&g, -0.5, 1.5, err, &mut out);
                assert!(calls.get() < 300, "{}", calls.get());
                assert!(out.iter().any(|t| (t - turn).abs() < 1e-2), "{out:?}");
                assert_eq!(zeros(g, -0.5, 1.5, &out, 1e-7).points().len(), 1);
            }
        }
    }

    #[test]
    fn turning_points_of_a_general_function() {
        let g = |t: f64| libm::sin(5.0 * t);
        let mut out = Params::new();
        turning_points_of(&g, 0.0, 6.0, 1e-9, &mut out);
        let z = zeros(g, 0.1, 6.0, &out, 1e-9);
        assert_eq!(z.points().len(), 9);
    }

    #[test]
    fn a_root_is_found_past_an_end_that_is_nearly_one() {
        for k in 0..200 {
            let end = k as f64 * 1e-17;
            let g = |t: f64| (t - 0.3) * (t - 1.0) - end;
            let x = find_root(g, 0.0, g(0.0), 1.0, -end);
            assert!(end == 0.0 || (x - 0.3).abs() < 1e-14, "{end}: {x}");
            let g = |t: f64| (0.7 - t) * t + end;
            let x = find_root(g, 0.0, end, 1.0, g(1.0));
            assert!(end == 0.0 || (x - 0.7).abs() < 1e-14, "{end}: {x}");
        }
    }

    #[test]
    fn a_circle_meets_a_cylinder_four_times() {
        use crate::geom::{Curve, Surface};
        use crate::math::Frame;
        use crate::math::vec::vec3;
        let mut n = [0; 9];
        for i in 0..1000 {
            let f = Frame::from_z(vec3(-11.96, -2.531, 14.6), crate::math::Vec3::X);
            let s = Surface::Cylinder { f, r: 4.9 };
            let c = Curve::Circle {
                f: Frame::WORLD.at(vec3(0.0, 0.0, 19.0)),
                r: 8.0 + 0.005 * i as f64,
            };
            let Zeros::At(z) =
                crate::intersect::curve_surface(&c, 0.0, std::f64::consts::TAU, &s, 1e-7)
            else {
                panic!()
            };
            n[z.len()] += 1;
        }
        assert_eq!(n, [0, 0, 0, 0, 1000, 0, 0, 0, 0]);
    }

    #[test]
    fn a_large_function_is_not_split_down_to_its_rounding() {
        let calls = std::cell::Cell::new(0);
        let g = |t: f64| {
            calls.set(calls.get() + 1);
            1e3 + libm::sin(t)
        };
        let mut out = Params::new();
        turning_points_of(&g, 0.0, 6.0, 1e-14, &mut out);
        assert!(calls.get() < 200, "{}", calls.get());
        for x in [0.25, 0.75].map(|x| x * std::f64::consts::TAU) {
            assert!(out.iter().any(|t| (t - x).abs() < 1e-4), "{x} is not in {out:?}");
        }
    }

    #[test]
    fn quadratic_keeps_small_roots() {
        let r = quadratic(1.0, -1e8, 1.0);
        assert!((r[0] - 1e-8).abs() < 1e-22);
    }
}
