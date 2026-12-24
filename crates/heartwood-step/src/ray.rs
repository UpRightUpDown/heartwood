//! Where a line passes through a B-spline surface.
//!
//! The kernel answers this too, with a tree of the whole surface that serves
//! many questions. For the one or two lines that the reader asks about it is
//! quicker to look only at the patches in their way.

use heartwood::geom::nurbs::{BezierPatch, NurbsSurface};
use heartwood::math::{Aabb, Point, Vec3};
use std::f64::consts::FRAC_PI_2;

type Net = Vec<[f64; 4]>;

struct Part {
    net: Net,
    u: (f64, f64),
    v: (f64, f64),
    depth: u32,
}

fn at(h: &[f64; 4]) -> Point {
    Vec3::new(h[0], h[1], h[2]) / h[3]
}

/// Where a line crosses a surface, with the normal there.
pub struct Hit {
    pub p: Point,
    pub n: Vec3,
    /// The distance along the line.
    pub t: f64,
}

/// The places where the line through `o` along the unit vector `d` crosses a
/// surface between the distances `near` and `far`. `None` when it touches the surface, or nearly
/// so.
pub fn crossings(s: &NurbsSurface, o: Point, d: Vec3, (near, far): (f64, f64)) -> Option<Vec<Hit>> {
    let x = d.any_perp();
    let y = d.cross(x);
    let (p, q) = s.degrees();
    let mut todo = Vec::new();
    for k in s.patches() {
        if k.bbox.grow(near).clip_line(o, d, near, far).is_some() {
            todo.push(Part {
                net: k.points.to_vec(),
                u: k.u,
                v: k.v,
                depth: 0,
            });
        }
    }
    let mut out = Vec::new();
    while let Some(k) = todo.pop() {
        // The line is on one side of all control points, or they are all behind
        // its start.
        let mut r = [(f64::INFINITY, f64::NEG_INFINITY); 5];
        let mut size = 0.0f64;
        for h in &k.net {
            let w = at(h) - o;
            let (a, b, c) = (w.dot(x), w.dot(y), w.dot(d));
            for (r, z) in r.iter_mut().zip([a, b, a + b, a - b, c]) {
                *r = (r.0.min(z), r.1.max(z));
            }
            size = size.max(w.norm());
        }
        let tiny = 1e-13 * size;
        if r[..4].iter().any(|r| r.0 > tiny || r.1 < -tiny) || r[4].1 < near || r[4].0 > far {
            continue;
        }
        let cone = BezierPatch {
            u: k.u,
            v: k.v,
            degree: (p, q),
            points: &k.net,
            bbox: Aabb::from_points(k.net.iter().map(at)),
        }
        .normal_cone();
        let lean = cone.axis.dot(d).abs().min(1.0).acos();
        if lean + cone.half_angle < FRAC_PI_2 - 0.05 {
            match solve(s, &k, o, x, y) {
                Meets::Misses => continue,
                Meets::At(u, v) => {
                    let p = s.eval(u, v);
                    let t = (p - o).dot(d);
                    let known = |x: &Hit| (x.t - t).abs() < 1e-9 * far;
                    if t > near && t < far && !out.iter().any(known) {
                        let n = s.normal(u, v);
                        out.push(Hit { p, n, t });
                    }
                    continue;
                }
                Meets::Unknown => {}
            }
        }
        if k.depth > 24 || todo.len() > 400 {
            return None;
        }
        todo.extend(halves(&k, p, q));
    }
    Some(out)
}

/// What a line does at a part whose normals all lean its way.
enum Meets {
    Misses,
    /// With the parameters of the place.
    At(f64, f64),
    /// The search did not get to an end.
    Unknown,
}

/// The only place where the line through `o` across `x` and `y` can cross.
fn solve(s: &NurbsSurface, k: &Part, o: Point, x: Vec3, y: Vec3) -> Meets {
    let (w, h) = (k.u.1 - k.u.0, k.v.1 - k.v.0);
    let (mut a, mut b) = (0.5, 0.5);
    for _ in 0..12 {
        let (p, du, dv) = s.d1(k.u.0 + a * w, k.v.0 + b * h);
        let e = p - o;
        let (du, dv) = (du * w, dv * h);
        let (fx, fy) = (e.dot(x), e.dot(y));
        let (m, n, r, t) = (du.dot(x), dv.dot(x), du.dot(y), dv.dot(y));
        let det = m * t - n * r;
        let (da, db) = ((fx * t - n * fy) / det, (m * fy - fx * r) / det);
        if !(da.is_finite() && db.is_finite()) {
            return Meets::Unknown;
        }
        (a, b) = (a - da, b - db);
        // Somewhat outside the part the surface may still go on.
        if !(-0.2..=1.2).contains(&a) || !(-0.2..=1.2).contains(&b) {
            return Meets::Unknown;
        }
        if da.abs() + db.abs() < 1e-10 {
            // On the border between two parts it belongs to both.
            let within = |x: f64| (-1e-8..=1.0 + 1e-8).contains(&x);
            return if within(a) && within(b) {
                Meets::At(k.u.0 + a * w, k.v.0 + b * h)
            } else {
                Meets::Misses
            };
        }
    }
    Meets::Unknown
}

/// The two halves of a part, across its longer side.
fn halves(k: &Part, p: usize, q: usize) -> [Part; 2] {
    let get = |i: usize, j: usize| at(&k.net[i + j * (p + 1)]);
    let long_u = get(0, 0).dist(get(p, 0)).max(get(0, q).dist(get(p, q)));
    let long_v = get(0, 0).dist(get(0, q)).max(get(p, 0).dist(get(p, q)));
    let across_u = p > 0 && (long_u >= long_v || q == 0);
    let (lines, step, n) = if across_u {
        (q + 1, 1, p)
    } else {
        (p + 1, p + 1, q)
    };
    let first = |l: usize| if across_u { l * (p + 1) } else { l };
    let (mut low, mut high) = (k.net.clone(), k.net.clone());
    for l in 0..lines {
        // De Casteljau in the middle: `high` holds the points that are left, and
        // its first one after each round belongs to `low`.
        let at = |i: usize| first(l) + i * step;
        for r in 1..=n {
            for i in 0..=n - r {
                let (a, b) = (high[at(i)], high[at(i + 1)]);
                high[at(i)] = [0, 1, 2, 3].map(|c| 0.5 * (a[c] + b[c]));
            }
            low[at(r)] = high[at(0)];
        }
    }
    let half = |r: (f64, f64)| {
        let m = 0.5 * (r.0 + r.1);
        [(r.0, m), (m, r.1)]
    };
    let depth = k.depth + 1;
    let [a, b] = if across_u { half(k.u) } else { half(k.v) };
    let part = |net: Net, r: (f64, f64)| {
        let (u, v) = if across_u { (r, k.v) } else { (k.u, r) };
        Part { net, u, v, depth }
    };
    [part(low, a), part(high, b)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::geom::nurbs::NurbsSurface;
    use heartwood::math::vec::vec3;

    #[test]
    fn lines_through_a_bump() {
        // z = 4 u (1 - u) + 4 v (1 - v) over the unit square.
        let h = [0.0, 2.0, 0.0];
        let points = (0..9)
            .map(|k| {
                let (i, j) = (k % 3, k / 3);
                vec3(i as f64 / 2.0, j as f64 / 2.0, h[i] + h[j])
            })
            .collect();
        let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let s = NurbsSurface::new(2, 2, knots.clone(), knots, points, None).unwrap();
        let up = crossings(&s, vec3(0.3, 0.6, -1.0), Vec3::Z, (1e-6, 10.0)).unwrap();
        assert_eq!(up.len(), 1);
        assert!((up[0].p.z - (0.84 + 0.96)).abs() < 1e-12);
        // Sideways it meets the bump twice, unless it starts on one side.
        let go = |x: f64| crossings(&s, vec3(x, 0.5, 1.5), Vec3::X, (1e-6, 10.0)).unwrap();
        assert_eq!(go(-1.0).len(), 2);
        assert_eq!(go(0.5).len(), 1);
        assert_eq!(go(0.99).len(), 0);
        // From a point of the surface the start does not count.
        let p = s.eval(0.2, 0.7);
        let n = s.normal(0.2, 0.7);
        let n = if n.z > 0.0 { n } else { -n };
        assert_eq!(crossings(&s, p, n, (1e-6, 10.0)).unwrap().len(), 0);
        assert_eq!(
            crossings(&s, vec3(0.5, 0.5, 3.0), -Vec3::Z, (1e-6, 10.0)).map(|c| c.len()),
            Some(1)
        );
        // Along the top it only touches.
        assert!(crossings(&s, vec3(-1.0, 0.5, 2.0), Vec3::X, (1e-6, 10.0)).is_none());
        assert_eq!(
            crossings(&s, vec3(-1.0, 0.5, 2.1), Vec3::X, (1e-6, 10.0))
                .unwrap()
                .len(),
            0
        );
    }
}
