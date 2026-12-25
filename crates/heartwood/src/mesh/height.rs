//! How far a triangle is from the exact surface on which its corners lie.
//!
//! Nothing here is sampled. Every function returns the largest distance itself,
//! or a number that is never smaller. These proofs carry the promise of
//! [`super::MeshOptions::chord`]:
//!
//! - Cylinder and cone. In the plane of a triangle the height is linear along
//!   every line through the point where the axis meets that plane. So it is
//!   largest on an edge, unless the axis goes through the triangle. On an edge
//!   there is a formula.
//! - Sphere. The highest place is where the triangle comes closest to the
//!   centre: below the centre if the triangle is acute, and in the middle of
//!   the longest edge otherwise.
//! - Torus. Let `rho` be the distance from the axis, `R` and `r` the two radii.
//!   A point with weights `l` in a triangle has the squared distance `r² + g`
//!   from the centre circle of the tube, with
//!   `g = sum over the edges of l_i l_j (4 R W / S - E)`. `E` is the squared
//!   length of the edge, `W = rho_i rho_j - a_i · a_j` with the parts `a` of the
//!   corners across the axis, and `S` is the mean of the corners' `rho` plus
//!   `rho` itself. Only `S` varies, and slowly, so bounds on it are enough.
//!   Where the surface is a saddle no place inside a triangle is highest.
//!
//! Corners may be off the surface by the tolerance of the body, and then the
//! results may be too small by as much.

use crate::geom::Surface;
use crate::math::{Point, Vec3, sin_cos, sq};

/// Bound of the distance from the surface over the straight line between two
/// points on it. Exact but for a torus. Zero for a plane; free-form surfaces
/// have their own way.
#[inline]
pub fn edge(s: &Surface, p: Point, q: Point) -> f64 {
    match s {
        Surface::Plane(_) | Surface::Nurbs(_) => 0.0,
        Surface::Cylinder { .. } | Surface::Sphere { .. } => s.dist((p + q) * 0.5).abs(),
        Surface::Cone { f, r, sin, cos } => {
            let tan = sin / cos;
            let (p, q) = (p - f.o, q - f.o);
            let (zp, zq) = (p.dot(f.z), q.dot(f.z));
            let (a, b) = (p - f.z * zp, q - f.z * zq);
            // The radius of the cone is `r1 + m t` along the edge, and the
            // distance from the axis is |a + t d|. The gap between the two is
            // largest where both grow at the same rate.
            let (r1, m, d) = (r + zp * tan, (zq - zp) * tan, b - a);
            let (dd, ad) = (d.norm2(), a.dot(d));
            if dd <= 1e-300 {
                return s.dist(q + f.o).abs();
            }
            let off = (a.norm2() - ad * ad / dd).max(0.0);
            let gap = r1 - m * ad / dd - (off * (1.0 - m * m / dd).max(0.0)).sqrt();
            cos * gap.max(0.0)
        }
        Surface::Torus { f, major, minor } => {
            let c = [Off::new(f.o, f.z, p), Off::new(f.o, f.z, q)];
            let (e, w) = (p.dist2(q), c[0].twist(&c[1]));
            let low = c[0].rho.min(c[1].rho);
            let mean = 0.5 * (c[0].rho + c[1].rho);
            // The bracket in the middle, and how fast it can change along the
            // edge, which is at most as fast as `S` does.
            let mid = 4.0 * major * w / (mean + (mean * mean - 0.5 * w).max(0.0).sqrt()) - e;
            let least = low + (low * low - 0.5 * w).max(0.0).sqrt();
            let rate = 2.0 * (c[0].rho - c[1].rho).abs() + w / low;
            let rate = 4.0 * major * w * rate / (least * least);
            // The largest value of (1/4 - s²)(|mid| + rate |s|), and of the part
            // that has the other sign.
            let free = 0.048_113 * rate;
            let g = 0.25 * mid.abs() + free.min(rate * rate / (64.0 * mid.abs()).max(1e-300));
            let other = if 0.5 * rate <= mid.abs() { 0.0 } else { free };
            let (inner, outer) = if mid < 0.0 { (g, other) } else { (other, g) };
            below(*minor, inner).max(outer / (minor + (minor * minor + outer).sqrt()))
        }
    }
}

/// Bound of the distance from the surface inside a triangle with corners on it,
/// for the case that it is larger there than on the edges. Zero when it is not.
/// A result up to `enough` need not be close.
#[inline]
pub fn inside(s: &Surface, t: [Point; 3], enough: f64) -> f64 {
    match s {
        Surface::Plane(_) | Surface::Nurbs(_) => 0.0,
        Surface::Cylinder { f, .. } | Surface::Cone { f, .. } => {
            let a = t.map(|p| p - f.o);
            let side = |i: usize, j: usize| a[i].cross(a[j]).dot(f.z);
            let w = [side(1, 2), side(2, 0), side(0, 1)];
            let all = w[0] + w[1] + w[2];
            if !(w.iter().all(|&w| w > 0.0) || w.iter().all(|&w| w < 0.0)) {
                return 0.0;
            }
            // The place on the axis.
            let z = (0..3).map(|i| a[i].dot(f.z) * w[i]).sum::<f64>() / all;
            s.dist(f.o + f.z * z).abs()
        }
        Surface::Sphere { f, r } => {
            let e = [t[1] - t[0], t[2] - t[1], t[0] - t[2]];
            if e[0].dot(e[1]) >= 0.0 || e[1].dot(e[2]) >= 0.0 || e[2].dot(e[0]) >= 0.0 {
                return 0.0;
            }
            let n = e[0].cross(e[1]);
            r - n.dot(t[0] - f.o).abs() / n.norm()
        }
        Surface::Torus { f, major, minor } => {
            let c = t.map(|p| Off::new(f.o, f.z, p));
            // At a highest place inside, the plane of the triangle touches a
            // parallel surface. That must bend to one side there, and it does
            // so only outside of the centre circle.
            if c.iter().all(|c| c.rho <= *major) {
                return 0.0;
            }
            let pair = |k: usize| (k, (k + 1) % 3);
            let e = [0, 1, 2].map(|k| t[pair(k).0].dist2(t[pair(k).1]));
            let w = [0, 1, 2].map(|k| c[pair(k).0].twist(&c[pair(k).1]));
            let most = enough.min(*minor);
            let most = most * (2.0 * minor - most);
            // `S` is at most twice the largest `rho`.
            let top = c.iter().fold(0.0, |a: f64, c| a.max(c.rho));
            let g = [0, 1, 2].map(|k| 0.25 * (e[k] - 2.0 * major * w[k] / top));
            let g = super::refine::peak(g).max(g[0]).max(g[1]).max(g[2]);
            if g <= most {
                return below(*minor, g);
            }
            // The tangent of 1 / S lies below it, and `S` is at most twice the
            // mean of the corners. That leaves a cubic above -g.
            let l = (c[0].rho + c[1].rho + c[2].rho) / 3.0;
            let at = |k: usize, x: usize| e[k] - 2.0 * major * w[k] / l * (2.0 - c[x].rho / l);
            let cubic = Cubic([
                [0.0, at(0, 0) / 3.0, at(0, 1) / 3.0, 0.0],
                [at(2, 0) / 3.0, (at(0, 2) + at(1, 0) + at(2, 1)) / 6.0, at(1, 1) / 3.0, 0.0],
                [at(2, 2) / 3.0, at(1, 2) / 3.0, 0.0, 0.0],
                [0.0; 4],
            ]);
            below(*minor, cubic.top(most, 0).min(g))
        }
    }
}

/// Bound of the distance from a sphere or torus over all triangles whose
/// corners lie in a window of the surface: between two distances `rho` from the
/// axis, at most `along` apart in the plane through the axis, and within the
/// angle `turn` around it.
///
/// `E l_i |x_i|² - |E l_i x_i|²` is the variance of the corners. It is made of
/// one along the axis and one of `rho`, both together at most a quarter of
/// `along²`, since an arc up to a half circle lies in the circle over its
/// chord. For the rest the mean direction is at least as long as the cosine of
/// half the angle.
pub fn window(s: &Surface, rho: [f64; 2], along: f64, turn: f64) -> f64 {
    let c = sin_cos(0.5 * turn.min(std::f64::consts::PI)).1;
    let flat = 0.25 * along * along;
    match s {
        Surface::Sphere { r, .. } => below(*r, flat + sq(rho[1]) * (1.0 - c * c)),
        Surface::Torus { major, minor, .. } => {
            let bowl = 2.0 * rho[1] * (1.0 - c) * (rho[1] - major).max(0.0);
            // The other side of the surface, largest at this mean of `rho`.
            let l = (major / (1.0 + c)).clamp(rho[0], rho[1]);
            let saddle = (l * (1.0 - c) * (2.0 * major - l * (1.0 + c))).max(0.0);
            below(*minor, flat + bowl).max(saddle / (minor + (minor * minor + saddle).sqrt()))
        }
        _ => unreachable!("only for surfaces that bend both ways"),
    }
}

/// Same as [`window`] and closer, for triangles between two level circles at the
/// distances `rho` from the axis, `apart` from each other in the plane through
/// the axis. Two corners are on the first circle, the angle `step` from each
/// other, and the third is on the second circle, at most `lean` from both.
///
/// For given weights the squared distance is a sum of `1 - cos` of the angles
/// between corners, which curves upwards. So it is largest when the third corner
/// leans to one side as far as it may, and that triangle stands for all. On a
/// cone the edges are the highest places, and the more so the further they turn.
pub fn level(s: &Surface, rho: [f64; 2], apart: f64, step: f64, lean: f64) -> f64 {
    if step.max(lean) > std::f64::consts::FRAC_PI_2 {
        return f64::INFINITY;
    }
    // `1 - cos` of the angle over each edge, times the lengths.
    let bend = [step, lean, step - lean].map(|x| 2.0 * sq(sin_cos(0.5 * x).0));
    let w = [sq(rho[0]) * bend[0], rho[0] * rho[1] * bend[1], rho[0] * rho[1] * bend[2]];
    let e = [0.0, apart * apart, apart * apart];
    let most = |k: f64| {
        let g = [0, 1, 2].map(|i| 0.25 * (e[i] + 2.0 * k * w[i]));
        super::refine::peak(g).max(g[0]).max(g[1]).max(g[2])
    };
    match s {
        Surface::Sphere { r, .. } => below(*r, most(1.0)),
        Surface::Torus { major, minor, .. } => {
            let inner = most((1.0 - major / rho[0].max(rho[1])).max(0.0));
            // On the other side an edge is highest. `S` is at least the shorter
            // `rho` times one and the cosine of half the angle.
            let mut outer = 0.0f64;
            for i in 0..3 {
                let low = if i == 0 { rho[0] } else { rho[0].min(rho[1]) };
                let s = low * (1.0 + (1.0 - 0.5 * bend[i]).sqrt());
                outer = outer.max(major * w[i] / s - 0.5 * w[i] - 0.25 * e[i]);
            }
            below(*minor, inner).max(outer / (minor + (minor * minor + outer).sqrt()))
        }
        Surface::Cone { cos, .. } => {
            // `1 - cos` of half the angle over a step.
            let half = 0.5 * bend[0];
            let along = rho[0] * half / (1.0 + (1.0 - half).sqrt());
            // The same as in `edge`, from the two radii and the angle.
            let m = rho[1] - rho[0];
            let dd = m * m + 2.0 * w[1];
            let across = rho[0] * rho[1] * sin_cos(lean).0;
            let gap = rho[0] - (m * (rho[0] * m - w[1]) + across * (2.0 * w[1]).sqrt()) / dd;
            cos * if dd > 0.0 { along.max(gap) } else { along }
        }
        _ => unreachable!("only for circles that differ"),
    }
}

/// How far below a circle of radius `r` the place is whose squared distance
/// from the centre is `r² - g`. The centre is the farthest.
#[inline]
fn below(r: f64, g: f64) -> f64 {
    let left = r * r - g.max(0.0);
    if left > 0.0 { g.max(0.0) / (r + left.sqrt()) } else { r }
}

/// A corner as seen from the axis: the part across it, and how long that is.
struct Off {
    a: Vec3,
    rho: f64,
}

impl Off {
    #[inline]
    fn new(o: Point, z: Vec3, p: Point) -> Off {
        let a = p - o;
        let a = a - z * a.dot(z);
        Off { a, rho: a.norm() }
    }
    /// The product of the lengths less that of the vectors, from the part of one
    /// across the other, which keeps its digits when the two are close.
    #[inline]
    fn twist(&self, o: &Off) -> f64 {
        let (all, along) = (self.rho * o.rho, self.a.dot(o.a));
        if along > 0.0 { self.a.cross(o.a).norm2() / (all + along) } else { all - along }
    }
}

/// A polynomial of degree three over a triangle, as its control values. Row `k`
/// holds those with the weight of the third corner to the power `k`, from the
/// first corner to the second.
#[derive(Clone, Copy)]
struct Cubic([[f64; 4]; 4]);

impl Cubic {
    /// Bound of the largest value. The polynomial lies below its largest
    /// control value, and halves come four times closer with every other step.
    /// Stops where that is at most `enough`.
    fn top(&self, enough: f64, depth: u32) -> f64 {
        let b = &self.0;
        let most = (0..4).flat_map(|k| &b[k][..4 - k]).fold(0.0f64, |a, &x| a.max(x));
        // The values at the corners are real ones.
        if most <= enough || depth == 12 || b[0][0].max(b[0][3]).max(b[3][0]) > enough {
            return most;
        }
        // Halve the edge between the first two corners, then turn both halves
        // so that the next edge comes first.
        let (mut x, mut y) = ([[0.0; 4]; 4], [[0.0; 4]; 4]);
        for k in 0..4 {
            let n = 3 - k;
            let mut row = b[k];
            for i in 0..=n {
                x[k][i] = row[0];
                y[k][n - i] = row[n - i];
                for j in 0..n - i {
                    row[j] = 0.5 * (row[j] + row[j + 1]);
                }
            }
        }
        // Corners (1, middle, 3) to (3, 1, middle), and (middle, 2, 3) to
        // (2, 3, middle).
        let turn = |c: &[[f64; 4]; 4], first: bool| {
            let mut out = [[0.0; 4]; 4];
            for k in 0..4 {
                for i in 0..4 - k {
                    // Powers of the new corners: 3 - k - i, i and k.
                    let (p, q, m) = (3 - k - i, i, k);
                    out[k][i] = if first { c[p][m] } else { c[q][p] };
                }
            }
            Cubic(out)
        };
        let a = turn(&x, true).top(enough, depth + 1);
        if a > enough {
            return a;
        }
        a.max(turn(&y, false).top(enough, depth + 1))
    }
}

/// The largest distance of a function over a triangle by search: a lattice, and
/// then steps that are halved around the best place. Leaves off after the
/// lattice where that stays below `from`.
#[cfg(test)]
pub fn search(t: [Point; 3], from: f64, off: impl Fn(Point) -> f64) -> f64 {
    let at = |x: f64, y: f64| off(t[0] * (1.0 - x - y) + t[1] * x + t[2] * y);
    const N: usize = 8;
    let mut best = (0.0, 0.0, 0.0);
    for i in 0..=N {
        for j in 0..=N - i {
            let (x, y) = (i as f64 / N as f64, j as f64 / N as f64);
            let d = at(x, y);
            if d > best.0 {
                best = (d, x, y);
            }
        }
    }
    let mut h = 0.5 / N as f64;
    while h > 1e-6 && best.0 > from {
        let old = best.0;
        for (a, b) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.), (1., -1.), (-1., 1.)] {
            let (x, y) = (best.1 + a * h, best.2 + b * h);
            if x >= 0.0 && y >= 0.0 && x + y <= 1.0 && at(x, y) > best.0 {
                best = (at(x, y), x, y);
            }
        }
        if best.0 == old {
            h *= 0.5;
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::Frame;
    use crate::math::vec::{vec2, vec3};

    fn surfaces() -> [Surface; 6] {
        let f = Frame::from_zx(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.2, 1.0), Vec3::X);
        [
            Surface::Cylinder { f, r: 2.0 },
            Surface::cone(f, 2.0, 0.4),
            Surface::cone(f, 0.1, 1.2),
            Surface::Sphere { f, r: 2.0 },
            Surface::Torus { f, major: 4.0, minor: 1.2 },
            Surface::Torus { f, major: 2.2, minor: 2.0 },
        ]
    }

    fn real(s: &Surface, t: [Point; 3]) -> f64 {
        search(t, 0.0, |p| s.dist(p).abs())
    }

    /// The bounds hold for triangles of all sizes and shapes.
    #[test]
    fn bounds_are_never_too_small() {
        let mut rng = Rng::new(1);
        for (k, s) in surfaces().iter().enumerate() {
            for case in 0..12_000 {
                let size = 10f64.powf(-3.0 * rng.unit()) * 1.5;
                let mut r = || 2.0 * rng.unit() - 1.0;
                let mid = vec2(3.2 * r(), if k < 3 { 1.0 + r() } else { 3.2 * r() });
                let mid = if k == 3 { vec2(mid.x, 0.4 * mid.y) } else { mid };
                let flat = 10f64.powf(-(case % 3) as f64);
                let t = [0, 1, 2].map(|_| {
                    let q = mid + vec2(size * r(), size * flat * r());
                    // Not beyond the tip of the third surface.
                    s.eval(if k == 2 { vec2(q.x, q.y.max(-0.1)) } else { q })
                });
                let mut all = 0.0f64;
                for i in 0..3 {
                    let (p, q) = (t[i], t[(i + 1) % 3]);
                    let (real, e) = (real(s, [p, q, p]), edge(s, p, q));
                    assert!(real <= e * (1.0 + 1e-9) + 1e-14, "{s:?} {t:?}: {e} but {real}");
                    all = all.max(e);
                    // There is a formula for all of them but the torus.
                    assert!(
                        k > 3 || e <= real * (1.0 + 1e-9) + 1e-14,
                        "{s:?} {t:?}: {e} for {real}"
                    );
                }
                let real = real(s, t);
                all = all.max(inside(s, t, 1.005 * real));
                assert!(real <= all * (1.0 + 1e-9) + 1e-14, "{s:?} {t:?}: {all} but {real}");
                assert!(
                    k > 3 || all <= real * (1.0 + 1e-6) + 1e-12,
                    "{s:?} {t:?}: {all} for {real}"
                );
            }
        }
    }

    /// On a torus the bounds come closer the finer the mesh is.
    #[test]
    fn bounds_on_a_torus_are_close_for_the_triangles_of_a_mesh() {
        for s in &surfaces()[4..] {
            let Surface::Torus { major, minor, .. } = s else { panic!() };
            for (chord, most) in [(0.01, 1.06), (0.001, 1.005), (0.0001, 1.002)] {
                let mut rng = Rng::new(3);
                let mut ratios = Vec::new();
                for _ in 0..6000 {
                    let mut r = || 2.0 * rng.unit() - 1.0;
                    let mid = vec2(3.2 * r(), 3.2 * r());
                    let dv = (8.0 * chord / minor).sqrt();
                    let du = (8.0 * chord / major).sqrt();
                    let t = [0; 3].map(|_| s.eval(mid + vec2(du * r(), dv * r())));
                    let real = real(s, t);
                    if real > 0.5 * chord {
                        let e = [0, 1, 2].map(|i| edge(s, t[i], t[(i + 1) % 3]));
                        let e = e[0].max(e[1]).max(e[2]);
                        ratios.push(e.max(inside(s, t, 1.001 * real)) / real);
                    }
                }
                ratios.sort_by(f64::total_cmp);
                let x = ratios[ratios.len() * 9 / 10];
                assert!(ratios.len() > 1000 && x < most, "{s:?} {chord}: {x}");
            }
        }
    }

    /// Same for edges on a cone.
    #[test]
    fn rows_bound_all_edges_between_them_on_a_cone() {
        let mut rng = Rng::new(5);
        for s in &surfaces()[1..3] {
            for _ in 0..3000 {
                let v = [0, 1].map(|_| rng.unit() * 2.0);
                let (step, lean) = (1.5 * rng.unit(), 1.5 * rng.unit());
                let p = [0, 1].map(|k| s.eval(vec2(0.0, v[k])));
                let rho = p.map(|p| s.frame().to_local(p).x);
                let bound = level(s, rho, 0.0, step, lean);
                let a = edge(s, p[0], s.eval(vec2(step, v[0])));
                let b = edge(s, p[0], s.eval(vec2(lean, v[1])));
                assert!((bound - a.max(b)).abs() < 1e-12, "{s:?}: {bound} for {a} and {b}");
            }
        }
    }

    /// Every triangle between two level circles is within the bound for all of
    /// them, and the worst one reaches it.
    #[test]
    fn rows_bound_all_triangles_between_them() {
        let mut rng = Rng::new(4);
        for (k, s) in surfaces()[3..].iter().enumerate() {
            for round in 0..1500 {
                let size = 10f64.powf(-2.0 * rng.unit()) * 0.9;
                let mut r = || 2.0 * rng.unit() - 1.0;
                let v = if k == 0 { 0.7 * r() } else { 3.1 * r() };
                let v = [v, v + size * r()];
                let (step, lean) = (size * r().abs(), size * r().abs());
                let place = |v: f64| {
                    let q = s.frame().to_local(s.eval(vec2(0.0, v)));
                    vec2(q.x, q.z)
                };
                let (a, b) = (place(v[0]), place(v[1]));
                let bound = level(s, [a.x, b.x], (a - b).norm(), step, lean);
                let mut near = 0.0f64;
                for i in 0..=8 {
                    // From one end to the other of where the third corner may be.
                    let u = step - lean + (2.0 * lean - step) * i as f64 / 8.0;
                    if lean < 0.5 * step {
                        break;
                    }
                    let t = [vec2(0.0, v[0]), vec2(step, v[0]), vec2(u, v[1])];
                    let real = real(s, t.map(|q| s.eval(q)));
                    assert!(
                        real <= bound * (1.0 + 1e-9) + 1e-14,
                        "{s:?} {round}: {bound} but {real}"
                    );
                    near = near.max(real / bound);
                }
                assert!(k > 0 || near == 0.0 || near > 1.0 - 1e-6, "{s:?} {round}: {near}");
            }
        }
    }

    /// Every triangle in a window of a sphere or torus is within the bound for
    /// the window, and some come close to it.
    #[test]
    fn windows_bound_all_triangles_in_them() {
        let mut rng = Rng::new(2);
        for s in &surfaces()[3..] {
            let mut near = 0.0f64;
            for _ in 0..3000 {
                let size = 10f64.powf(-2.0 * rng.unit()) * 0.8;
                let (v, dv) = (3.1 * (2.0 * rng.unit() - 1.0), size * rng.unit());
                let v = if matches!(s, Surface::Sphere { .. }) { 0.3 * v } else { v };
                let du = size * rng.unit();
                let f = s.frame();
                let place = |v: f64| {
                    let q = f.to_local(s.eval(vec2(0.0, v)));
                    vec2(q.x, q.z)
                };
                let (a, b) = (place(v), place(v + dv));
                let mut rho = [a.x.min(b.x), a.x.max(b.x)];
                for k in 1..20 {
                    let x = place(v + dv * k as f64 / 20.0).x;
                    rho = [rho[0].min(x), rho[1].max(x + 1e-3 * dv)];
                }
                let bound = window(s, rho, (a - b).norm(), du);
                for _ in 0..10 {
                    // Corners at the ends of the window are the worst ones.
                    let mut end =
                        |k: f64| if rng.unit() < 0.8 { (2.0 * rng.unit()).floor() } else { k };
                    let t = [0.2, 0.5, 0.8].map(|k| s.eval(vec2(du * end(k), v + dv * end(k))));
                    let real = real(s, t);
                    assert!(real <= bound * (1.0 + 1e-9) + 1e-14, "{s:?}: {bound} but {real}");
                    near = near.max(real / bound);
                }
            }
            assert!(near > 0.99, "{s:?}: {near}");
        }
    }
}
