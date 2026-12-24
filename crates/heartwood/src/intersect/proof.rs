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

use crate::geom::Surface;
use crate::math::poly::{MAX_DEGREE, control_values, nodes};
use crate::math::vec::vec3;
use crate::math::{Point, Vec3, sq};

/// Whether the cubic from `p` to `q`, with the unit directions `d` and `e` there,
/// leads to one branch of the intersection of two exact surfaces everywhere. Both
/// ends lie on it.
pub fn follows((a, b): (&Surface, &Surface), (p, d): (Point, Vec3), (q, e): (Point, Vec3)) -> bool {
    let way = q - p;
    let len = way.norm();
    let at = |s: f64| {
        let w = 1.0 - s;
        p + way * (s * s * (1.0 + 2.0 * w)) + (d * w - e * s) * (s * w * len)
    };
    let degree = |s: &Surface| 3 * (s.implicit_degree() - 1);
    // Samples that are enough for the product of both gradients.
    let xs = nodes(degree(a) + degree(b));
    let slopes: [Slope; 2] = [a, b].map(|s| {
        // The gradient alone needs fewer.
        let own = nodes(degree(s));
        Slope::new(own.iter().map(|&x| gradient(s, at(x))))
    });
    let along = way / len;
    let mut cross = [0.0; MAX_DEGREE + 1];
    for (c, &x) in cross.iter_mut().zip(xs) {
        let y = at(x);
        *c = gradient(a, y).cross(gradient(b, y)).dot(along);
    }
    let cross = &control_values(&cross[..xs.len()])[..xs.len()];
    let up = if cross[0] > 0.0 { 1.0 } else { -1.0 };
    let least = cross.iter().fold(f64::INFINITY, |m, c| m.min(c * up));
    let [f, g] = &slopes;
    if !(least > 0.0 && f.least > 0.0 && g.least > 0.0) {
        return false;
    }
    let sine = least / (f.most * g.most);
    let (mut off, mut bend) = (0.0, 0.0);
    for (s, slope) in [a, b].into_iter().zip(&slopes) {
        off += sq(error(s, at) / slope.least);
        bend += sq(curvature(s, slope.least, p, q));
    }
    // One less the cosine is at least half the square of the sine. The rest is for
    // the direction of the cubic, which is not quite that of the curve, and for
    // the curvature a little way off.
    off.sqrt() <= 0.6 * sq(sine) / (4.0 * bend.sqrt())
}

/// Bounds on the length of a gradient along the cubic.
struct Slope {
    least: f64,
    most: f64,
}

impl Slope {
    fn new(samples: impl ExactSizeIterator<Item = Vec3>) -> Slope {
        let n = samples.len();
        let mut v = [[0.0; MAX_DEGREE + 1]; 3];
        for (i, g) in samples.enumerate() {
            (v[0][i], v[1][i], v[2][i]) = (g.x, g.y, g.z);
        }
        let v = v.map(|v| control_values(&v[..n]));
        let all = || (0..n).map(|i| vec3(v[0][i], v[1][i], v[2][i]));
        let sum = all().fold(Vec3::ZERO, |s, c| s + c).unit();
        Slope {
            least: all().map(|c| c.dot(sum)).fold(f64::INFINITY, f64::min),
            most: all().map(|c| c.norm()).fold(0.0, f64::max),
        }
    }
}

/// The largest value of a surface's equation on the cubic `at`.
fn error(s: &Surface, at: impl Fn(f64) -> Point) -> f64 {
    let n = 3 * s.implicit_degree();
    // The cubic starts and ends on the surface and along it. So the polynomial has
    // double zeros at both ends, and on a plane it is zero.
    if n < 4 {
        return 0.0;
    }
    let mut v = [0.0; MAX_DEGREE + 1];
    for (v, &x) in v.iter_mut().zip(nodes(n)) {
        *v = s.implicit(at(x));
    }
    let c = control_values(&v[..=n]);
    // Without the factor x² (1 - x)², which is a sixteenth at most, its control
    // values are these times the binomial of n over k and by that of n - 4 over
    // k - 2.
    let mut most = 0.0f64;
    for k in 2..=n - 2 {
        let part = (n * (n - 1) * (n - 2) * (n - 3)) as f64;
        let part = part / (k * (k - 1) * (n - k) * (n - k - 1)) as f64;
        most = most.max((c[k] * part).abs());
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

    #[test]
    fn gradients() {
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
        for s in &all {
            let g = gradient(s, p);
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
        assert!(follows((&a, &b), place(0.2), place(0.4)));
        // Across it the curve turns at once.
        let (u, v) = (std::f64::consts::FRAC_PI_2 - 0.1, std::f64::consts::FRAC_PI_2 - 0.06);
        assert!(!follows((&a, &b), place(u), place(v + 0.1)));
        assert!(follows((&a, &b), place(u - 0.1), place(u - 0.05)));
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
            let bound = error(&s, at);
            assert!(most > 0.0 && bound >= most && bound < 2.0 * most, "{most} and {bound}");
        }
    }
}
