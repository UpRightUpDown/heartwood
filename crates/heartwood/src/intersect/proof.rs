//! Whether the cubic between two nodes of a section curve leads to the right
//! branch everywhere.
//!
//! A section curve finds each of its points by Newton's method, starting on a
//! cubic. Let `a` and `b` be the distances of the start from the two surfaces,
//! `c` the cosine between their normals there, and `K` the root of the sum of
//! the squares of their largest curvatures nearby. The third equation is a plane
//! across the curve. By Kantorovich's theorem, if
//!
//! > sqrt(a² + b²) ≤ (1 - |c|) / (2 K),
//!
//! Newton's method converges, and to the only solution within the distance
//! `sqrt(1 - |c|) / K`. The rows of the matrix are the normals and the direction
//! of the curve, so its smallest singular value is `sqrt(1 - |c|)`, and it
//! changes by at most `K` per length.
//!
//! If this holds for every start between two nodes, the solutions are one
//! continuous curve from one node to the other. So they are the branch that the
//! nodes belong to, whatever else comes close to it. Along a cubic the equation
//! of an exact surface is a polynomial, and so is its gradient. Their control
//! values bound them for all places at once.
//!
//! Two surfaces that are nearly the same, or that touch close by, have next to no
//! angle between them, and then this asks for steps that are far too short. The
//! difference of their equations has the same zeros together with one of them, and
//! it bends as little as the surfaces differ. So where the first test fails, the
//! same theorem is tried with one surface and the difference, each divided by the
//! length of its gradient.

use crate::geom::Surface;
use crate::math::poly::MAX_DEGREE;
use crate::math::{Point, Vec3, hypot, sq};
use smallvec::{SmallVec, smallvec};

/// How far the curve is at most from the cubic from `p` to `q` with the unit directions
/// `d` and `e` there, if that leads to one branch of the intersection of two exact
/// surfaces everywhere. Both ends lie on it.
pub fn follows(
    (a, b): (&Surface, &Surface),
    (p, d): (Point, Vec3),
    (q, e): (Point, Vec3),
) -> Option<f64> {
    let len = p.dist(q);
    let ends = [p, p + d * (len / 3.0), q - e * (len / 3.0), q];
    let nets = [a, b].map(|s| gradients(s, &ends));
    let [f, g] = [Slope::new(&nets[0]), Slope::new(&nets[1])];
    let least = least_cross(&nets[0], &nets[1], (q - p) / len);
    if !(least > 0.0 && f.least > 0.0 && g.least > 0.0) {
        return None;
    }
    let sine = least / (f.most * g.most);
    let error = [error(&nets[0], &ends), error(&nets[1], &ends)];
    let off = hypot(error[0] / f.least, error[1] / g.least);
    let bend = hypot(curvature(a, f.least, p, q), curvature(b, g.least, p, q));
    // One less the cosine is at least half the square of the sine. The rest is for
    // the direction of the cubic, which is not quite that of the curve, and for
    // the curvature a little way off.
    if off <= 0.6 * sq(sine) / (4.0 * bend) {
        // Newton's first step is no longer than `sqrt(2) off / sine`, and the solution is
        // at most 1.23 times as far away if the condition holds with this much to spare.
        return Some(1.75 * off / sine);
    }
    if sine > 0.1 {
        return None;
    }
    // The equations with gradients of length one in the middle, and on one side.
    let middle = |s: &Surface| {
        let [x, y, z, w] = ends;
        gradient(s, x + ((y - x) + (z - x)) * 0.375 + (w - x) * 0.125)
    };
    let (ga, gb) = (middle(a), middle(b));
    let (ka, kb) = (1.0 / ga.norm(), 1.0 / gb.norm().copysign(ga.dot(gb)));
    let n = nets[0].len().max(nets[1].len());
    let (x, y) = (raised(&nets[0], n), raised(&nets[1], n));
    let less: Vectors = x.iter().zip(&y).map(|(x, y)| *x * ka - *y * kb).collect();
    // Bounds on the gradient of the first equation and of the difference.
    let own = f.most * ka;
    let apart = Slope::new(&less).most;
    // The smallest singular value of three rows that are no longer than one is at
    // least their determinant over one and a half.
    let inverse = 1.5 * own * apart / (least * (ka * kb).abs());
    let way_off = inverse * hypot(error[0] * ka / own, self::error(&less, &ends) / apart);
    let bends = [a, b].map(|s| seconds(s, &ends));
    let size = |f: &dyn Fn(usize, usize) -> f64| {
        let row = |k: usize| (0..7).fold(0.0f64, |m, i| m.max(f(i, k).abs()));
        (0..6).map(|k| sq(row(k))).sum::<f64>().sqrt()
    };
    let bend = [
        size(&|i, k| bends[0][i][k] * ka) / own,
        size(&|i, k| bends[0][i][k] * ka - bends[1][i][k] * kb) / apart,
    ];
    // The second derivatives change by at most three times these per length.
    let third = |f: &dyn Fn(Point) -> Vec3| 3.0 * ends.iter().fold(0.0f64, |m, &x| m.max(f(x).norm()));
    let more = [
        third(&|x| third_of(a, x) * ka) / own,
        third(&|x| third_of(a, x) * ka - third_of(b, x) * kb) / apart,
    ];
    let bend = hypot(bend[0], bend[1]) + 2.0 * way_off * hypot(more[0], more[1]);
    // Here it is at most 1.39 times as far as the first step leads.
    (inverse * bend * way_off <= 0.4).then_some(1.4 * way_off)
}

/// Bounds on the length of a gradient along the cubic.
struct Slope {
    least: f64,
    most: f64,
}

impl Slope {
    /// `net` has the control values of the gradient.
    fn new(net: &[Vec3]) -> Slope {
        let sum = net.iter().fold(Vec3::ZERO, |s, c| s + *c).unit();
        Slope {
            least: net.iter().map(|c| c.dot(sum)).fold(f64::INFINITY, f64::min),
            most: net.iter().map(|c| c.norm2()).fold(0.0, f64::max).sqrt(),
        }
    }
}

/// Control values of a vector along the cubic. Of a gradient there are ten at most.
type Vectors = SmallVec<[Vec3; 10]>;

/// `BINOMIAL[n][k]` for all degrees that come up.
const BINOMIAL: [[f64; MAX_DEGREE + 1]; MAX_DEGREE + 1] = {
    let mut t = [[0.0; MAX_DEGREE + 1]; MAX_DEGREE + 1];
    let mut n = 0;
    while n <= MAX_DEGREE {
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

/// The control values of a surface's gradient along the cubic with these control
/// points.
fn gradients(s: &Surface, c: &[Point; 4]) -> Vectors {
    match s {
        Surface::Plane(f) => smallvec![f.z],
        Surface::Torus { f, major, minor } => {
            // The gradient is `(k d - 2 R² q) / (2 R² r)`, where `k` has degree two and
            // the parts with `d` and `q` have degree one.
            let two = 2.0 * major * major;
            let d = c.map(|p| p - f.o);
            let q = d.map(|d| d.reject(f.z) * two);
            let mut k = [0.0; 7];
            for i in 0..4 {
                for j in 0..4 {
                    k[i + j] += BINOMIAL[3][i] * BINOMIAL[3][j] * d[i].dot(d[j]);
                }
            }
            for (i, k) in k.iter_mut().enumerate() {
                *k += BINOMIAL[6][i] * (major * major - minor * minor);
            }
            let mut out: Vectors = smallvec![Vec3::ZERO; 10];
            for i in 0..4 {
                for (j, k) in k.iter().enumerate() {
                    out[i + j] += (d[i] * *k - q[i] * BINOMIAL[6][j]) * BINOMIAL[3][i];
                }
            }
            for (i, v) in out.iter_mut().enumerate() {
                *v = *v / (BINOMIAL[9][i] * two * minor);
            }
            out
        }
        // The gradient is linear.
        _ => c.iter().map(|&p| gradient(s, p)).collect(),
    }
}

/// The least value of `(f × g) · along`, or of its opposite if that is positive at the
/// start, given the control values of `f` and `g`.
fn least_cross(f: &[Vec3], g: &[Vec3], along: Vec3) -> f64 {
    let (n, m) = (f.len() - 1, g.len() - 1);
    let g: Vectors = g.iter().enumerate().map(|(j, g)| g.cross(along) * BINOMIAL[m][j]).collect();
    let mut c = [0.0; MAX_DEGREE + 1];
    for (i, f) in f.iter().enumerate() {
        let f = *f * BINOMIAL[n][i];
        for (j, g) in g.iter().enumerate() {
            c[i + j] += f.dot(*g);
        }
    }
    let up = 1f64.copysign(c[0]);
    let all = c[..=n + m].iter().zip(&BINOMIAL[n + m]);
    all.fold(f64::INFINITY, |least, (c, b)| least.min(c * up / b))
}

/// The same function with `n` control values.
fn raised(net: &[Vec3], n: usize) -> Vectors {
    let (own, more) = (net.len() - 1, n - net.len());
    let mut out: Vectors = smallvec![Vec3::ZERO; n];
    for (i, v) in net.iter().enumerate() {
        for j in 0..=more {
            out[i + j] += *v * (BINOMIAL[own][i] * BINOMIAL[more][j] / BINOMIAL[n - 1][i + j]);
        }
    }
    out
}

/// The largest value on the cubic of a function that is zero at its ends and level
/// along it there, given the control values of its gradient. What it is follows from
/// how it changes along the cubic, so no large numbers cancel.
fn error(net: &[Vec3], c: &[Point; 4]) -> f64 {
    let own = net.len() - 1;
    // The degree of the function. A cubic polynomial with two double zeros is zero.
    let n = own + 3;
    if n < 4 {
        return 0.0;
    }
    let ways = [c[1] - c[0], (c[2] - c[1]) * 2.0, c[3] - c[2]];
    let mut change = [0.0; MAX_DEGREE + 1];
    for (i, g) in net.iter().enumerate() {
        for (j, w) in ways.iter().enumerate() {
            change[i + j] += BINOMIAL[own][i] * g.dot(*w);
        }
    }
    // Without the factor x² (1 - x)², which is a sixteenth at most, its control
    // values are these times the binomial of n over k and by that of n - 4 over
    // k - 2.
    let (mut value, mut most) = (0.0, 0.0f64);
    for k in 1..=n - 2 {
        value += 3.0 * change[k - 1] / (BINOMIAL[n - 1][k - 1] * n as f64);
        if k > 1 {
            most = most.max((value * BINOMIAL[n][k] / BINOMIAL[n - 4][k - 2]).abs());
        }
    }
    most / 16.0
}

/// The gradient of [`Surface::implicit`].
fn gradient(s: &Surface, p: Point) -> Vec3 {
    let f = s.frame();
    let d = p - f.o;
    let z = d.dot(f.z);
    let q = d - f.z * z;
    match s {
        Surface::Plane(_) => f.z,
        Surface::Cylinder { r, .. } => q / *r,
        Surface::Sphere { r, .. } => d / *r,
        Surface::Cone { r, sin, cos, .. } => {
            (q * (cos * cos) - f.z * (sin * (r * cos + z * sin))) / r.abs().max(1.0)
        }
        Surface::Torus { major, minor, .. } => {
            let rho2 = q.norm2();
            let k = rho2 + z * z + major * major - minor * minor;
            (d * k - q * (2.0 * major * major)) / (2.0 * major * major * minor)
        }
        Surface::Nurbs(_) => unreachable!("only for exact surfaces"),
    }
}

/// The control values of the second derivatives of [`Surface::implicit`] along a cubic:
/// along x, y and z, and the mixed ones of xy, yz and zx times the root of two. So the
/// root of the sum of the squares is no less than the largest one along any direction.
fn seconds(s: &Surface, c: &[Point; 4]) -> [[f64; 6]; 7] {
    let f = s.frame();
    // One part for the direction of the axis and one for all directions, and on a
    // torus one for the way `d` from the centre: `k (d·d) + 2 k d dᵀ`.
    let (axis, all, k) = match s {
        Surface::Plane(_) => (0.0, 0.0, 0.0),
        Surface::Cylinder { r, .. } => (-1.0 / r, 1.0 / r, 0.0),
        Surface::Sphere { r, .. } => (0.0, 1.0 / r, 0.0),
        // Its gradient is cos² q - sin (r cos + z sin) z.
        Surface::Cone { r, cos, .. } => {
            let k = 1.0 / r.abs().max(1.0);
            (-k, cos * cos * k, 0.0)
        }
        Surface::Torus { major, minor, .. } => {
            let k = 1.0 / (2.0 * major * major * minor);
            (2.0 * major * major * k, -(major * major + minor * minor) * k, k)
        }
        Surface::Nurbs(_) => unreachable!("only for exact surfaces"),
    };
    let six = |a: Vec3, b: Vec3| {
        let mixed = |x: f64, y: f64| (x + y) * std::f64::consts::FRAC_1_SQRT_2;
        [
            a.x * b.x,
            a.y * b.y,
            a.z * b.z,
            mixed(a.x * b.y, a.y * b.x),
            mixed(a.y * b.z, a.z * b.y),
            mixed(a.z * b.x, a.x * b.z),
        ]
    };
    let z = six(f.z, f.z);
    let own: [f64; 6] = std::array::from_fn(|i| axis * z[i] + if i < 3 { all } else { 0.0 });
    let mut out = [own; 7];
    if k != 0.0 {
        let d = c.map(|p| p - f.o);
        for i in 0..4 {
            for j in 0..4 {
                let w = k * BINOMIAL[3][i] * BINOMIAL[3][j] / BINOMIAL[6][i + j];
                let (both, dot) = (six(d[i], d[j]), d[i].dot(d[j]));
                for (n, x) in out[i + j].iter_mut().enumerate() {
                    *x += w * (2.0 * both[n] + if n < 3 { dot } else { 0.0 });
                }
            }
        }
    }
    out
}

/// The vector `t` for which the second derivatives change by `(t u) + t u' + u t'`
/// on a way `u`. Only a torus has one.
fn third_of(s: &Surface, p: Point) -> Vec3 {
    match s {
        Surface::Torus { f, major, minor } => (p - f.o) / (major * major * minor),
        _ => Vec3::ZERO,
    }
}

/// The largest curvature between two places, where the gradient is no shorter
/// than `slope`.
fn curvature(s: &Surface, slope: f64, p: Point, q: Point) -> f64 {
    match s {
        // It grows towards the apex, where the gradient gets shorter.
        Surface::Cone { r, cos, .. } => cos * cos / (slope * r.abs().max(1.0)),
        _ => s.max_curvature(p).max(s.max_curvature(q)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Frame;
    use crate::math::vec::vec3;

    #[test]
    fn derivatives() {
        let f = Frame::from_z(vec3(0.3, -0.2, 0.1), vec3(1.0, 2.0, 3.0));
        let all = [
            Surface::Plane(f),
            Surface::Cylinder { f, r: 1.3 },
            Surface::Sphere { f, r: 2.0 },
            Surface::cone(f, 1.5, 0.4),
            Surface::cone(f, 0.2, 1.1),
            Surface::Torus { f, major: 3.0, minor: 0.7 },
        ];
        let (p, h) = (vec3(1.2, 0.7, -0.4), 1e-5);
        let ends = [p, vec3(1.3, 0.9, -0.5), vec3(1.7, 1.0, -0.4), vec3(1.8, 1.4, 0.1)];
        for s in &all {
            // The control values along a cubic, against the gradient itself.
            let net = gradients(s, &ends);
            for x in [0.0, 0.3, 0.8] {
                let sum = |c: &[Vec3]| {
                    let n = c.len() - 1;
                    let part = |(k, c): (usize, &Vec3)| {
                        *c * BINOMIAL[n][k] * (0..k).fold(1.0, |v, _| v * x) * (k..n).fold(1.0, |v, _| v * (1.0 - x))
                    };
                    c.iter().enumerate().map(part).fold(Vec3::ZERO, |a, b| a + b)
                };
                let off = (sum(&net) - gradient(s, sum(&ends))).norm();
                assert!(off < 1e-12, "{s:?}: {off}");
            }
            let g = gradient(s, p);
            let h2 = seconds(s, &[p; 4])[3];
            for (i, d) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
                let want = (gradient(s, p + d * h) - gradient(s, p - d * h)) / (2.0 * h);
                let r = std::f64::consts::SQRT_2;
                let row = [[h2[0], h2[3] / r, h2[5] / r], [h2[3] / r, h2[1], h2[4] / r], [h2[5] / r, h2[4] / r, h2[2]]][i];
                let off = (want - vec3(row[0], row[1], row[2])).norm();
                assert!(off < 1e-8, "{s:?}: {row:?} and not {want:?}");
            }
            for d in [Vec3::X, Vec3::Y, Vec3::Z] {
                let want = (s.implicit(p + d * h) - s.implicit(p - d * h)) / (2.0 * h);
                assert!((g.dot(d) - want).abs() < 1e-8, "{s:?}: {} and not {want}", g.dot(d));
            }
        }
    }

    /// Two cylinders of radius 1 that cross at right angles, one of them moved by
    /// `gap` so that two branches pass each other closely.
    #[test]
    fn a_step_past_another_branch_is_refused() {
        let gap = 1e-3;
        let a = Surface::Cylinder { f: Frame::WORLD, r: 1.0 };
        let b = Surface::Cylinder { f: Frame::from_z(vec3(0.0, gap, 0.0), Vec3::X), r: 1.0 };
        // Points of the curve by the angle around the first cylinder.
        let place = |u: f64| {
            let (s, c) = crate::math::sin_cos(u);
            let z = (1.0 - sq(s - gap)).sqrt();
            let p = vec3(c, s, z);
            let d = a.normal(p).cross(b.normal(p)).unit();
            (p, d)
        };
        // Far from the place where they pass, a fifth of a radian is no trouble.
        assert!(follows((&a, &b), place(0.2), place(0.4)).is_some());
        // Across it the curve turns at once.
        let (u, v) = (std::f64::consts::FRAC_PI_2 - 0.1, std::f64::consts::FRAC_PI_2 - 0.06);
        assert!(follows((&a, &b), place(u), place(v + 0.1)).is_none());
        assert!(follows((&a, &b), place(u - 0.1), place(u - 0.05)).is_some());
    }

    /// Two rings that are almost the same have an angle of 1e-6 between them where
    /// they cross, and still a step there can be long.
    #[test]
    fn nearly_equal_rings_need_no_short_steps() {
        let ring = |o: Point| Surface::Torus { f: Frame::from_z(o, Vec3::Z), major: 3.0, minor: 0.7 };
        let (a, b) = (ring(Vec3::ZERO), ring(vec3(1e-6, 0.0, 0.0)));
        // Points half way between both, by the angle around the tube.
        let place = |v: f64| {
            let (s, c) = crate::math::sin_cos(v);
            let on = |v: f64| {
                let (s, c) = crate::math::sin_cos(v);
                let rho = 3.0 + 0.7 * c;
                vec3(5e-7, (sq(rho) - sq(5e-7)).sqrt(), 0.7 * s)
            };
            let slope = -0.7 * s * (3.0 + 0.7 * c) / on(v).y;
            (on(v), vec3(0.0, slope, 0.7 * c).unit())
        };
        assert!(a.dist(place(0.4).0).abs().max(b.dist(place(0.4).0).abs()) < 1e-15);
        assert!(follows((&a, &b), place(0.4), place(0.65)).is_some());
        // The same step from one crossing to the other one across the ring is refused.
        let (p, d) = place(0.65);
        assert!(follows((&a, &b), place(0.4), (vec3(p.x, -p.y, p.z), vec3(d.x, -d.y, d.z))).is_none());
    }

    #[test]
    fn the_error_of_a_cubic_is_bounded_closely() {
        let f = Frame::from_z(vec3(0.3, -0.2, 0.1), vec3(1.0, 2.0, 3.0));
        let ring = Surface::Torus { f, major: 3.0, minor: 0.7 };
        let cone = Surface::cone(f, 1.5, 0.4);
        for s in [ring, cone] {
            // Between two points of a curve on the surface.
            let on = |t: f64| s.eval(crate::math::vec::vec2(0.3 + t, 0.5 + 2.0 * t));
            let ends = [0.0, 0.15].map(|t| (on(t), (on(t + 1e-6) - on(t - 1e-6)).unit()));
            let [(p, d), (q, e)] = ends;
            let l = p.dist(q);
            let at = |x: f64| {
                let w = 1.0 - x;
                p + (q - p) * (x * x * (1.0 + 2.0 * w)) + (d * w - e * x) * (x * w * l)
            };
            let most = (0..=100).map(|i| s.implicit(at(i as f64 / 100.0)).abs()).fold(0.0, f64::max);
            let ends = [p, p + d * (l / 3.0), q - e * (l / 3.0), q];
            let bound = error(&gradients(&s, &ends), &ends);
            assert!(most > 0.0 && bound >= most && bound < 2.0 * most, "{most} and {bound}");
        }
    }
}
