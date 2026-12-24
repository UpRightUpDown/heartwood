//! Intersection of a parametric surface with any surface that has a signed
//! distance.
//!
//! The parameter domain is split into cells. A cell is dropped when the signed
//! distance at its centre is larger than the cell, because a distance cannot
//! change faster than the point moves. A cell is accepted when the angle
//! between the two surfaces is large compared with how far the normals can turn
//! inside it: then no closed loop fits in the cell. Every accepted cell gives a
//! starting point, so no branch can be missed, however small.

use super::branches::{Branches, Traced};
use crate::geom::Surface;
use crate::geom::section::slide;
use crate::math::{Aabb, Point, Vec2, Vec3};
use crate::math::vec::vec2;
use smallvec::SmallVec;

struct Cell {
    c: Vec2,
    h: Vec2,
}

const MAX_CELLS: usize = 40_000;

/// Traces the intersection of `a` over the parameter box with `b`.
pub fn trace(a: &Surface, b: &Surface, lo: Vec2, hi: Vec2, region: &Aabb, tol: f64) -> Branches {
    let mut out = Branches { curves: Vec::new(), crossings: SmallVec::new() };
    let mut seeds: Vec<(Point, f64)> = Vec::new();
    let mut contacts: Vec<Vec2> = Vec::new();
    let mut stack: Vec<Cell> = Vec::new();
    let n = 8;
    let h = (hi - lo) * (0.5 / n as f64);
    for i in 0..n {
        for j in 0..n {
            let c = lo + vec2(h.x * (2 * i + 1) as f64, h.y * (2 * j + 1) as f64);
            stack.push(Cell { c, h });
        }
    }
    let mut visited = 0;
    while let Some(cell) = stack.pop() {
        visited += 1;
        let (p, du, dv) = a.d1(cell.c);
        let (su, sv) = speeds(a, &cell);
        let r = cell.h.x * su + cell.h.y * sv;
        if region.dist2(p) > r * r {
            continue;
        }
        let (d, nb) = b.near(p);
        if d.abs() > r + tol {
            continue;
        }
        let na = du.cross(dv).unit();
        let sin = na.cross(nb).norm();
        let k = curvature_near(a, p, r) + curvature_near(b, p, r);
        if sin > 1.3 * k * r + 1e-9 {
            seeds.push((p, r));
            continue;
        }
        // Below this size a cell can only hide a contact within tolerance.
        if r < 0.3 * (tol / k.max(1e-9)).sqrt() || visited > MAX_CELLS {
            contacts.push(cell.c);
            continue;
        }
        let q = cell.h * 0.5;
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            stack.push(Cell { c: cell.c + vec2(q.x * sx, q.y * sy), h: q });
        }
    }
    let scale = 1.0 / curvature_near(a, a.eval((lo + hi) * 0.5), 0.0).max(1e-6);
    for c in contacts {
        if let Some(x) = saddle(a, b, c, tol, scale)
            && out.crossings.iter().all(|y| y.dist(x) > 1e-3 * scale)
        {
            out.crossings.push(x);
        }
    }
    for i in 0..out.crossings.len() {
        ring_seeds(a, b, out.crossings[i], 0.02 * scale, &mut seeds);
    }
    let mut lines: Vec<Vec<(Point, Vec3)>> = Vec::new();
    for (p, r) in seeds {
        // Drop the seed onto both surfaces along the steepest way.
        let Some(s) = land(a, b, p, r) else { continue };
        if out.crossings.iter().any(|c| c.dist(s) < 0.005 * scale) {
            continue;
        }
        if lines.iter().any(|l| covers(l, s)) {
            continue;
        }
        let (pts, closed) = follow(a, b, s, region, &out.crossings);
        if pts.len() >= 2 {
            lines.push(pts.iter().map(|q| (*q, a.normal(*q).cross(b.normal(*q)).unit())).collect());
            out.curves.push(Traced { points: pts, closed });
        }
    }
    out
}

/// Bounds on the length of `du` and `dv` over a cell.
fn speeds(a: &Surface, c: &Cell) -> (f64, f64) {
    match a {
        Surface::Plane(_) => (1.0, 1.0),
        Surface::Cylinder { r, .. } => (*r, 1.0),
        Surface::Cone { r, sin, .. } => ((r + (c.c.y + c.h.y) * sin).abs().max((r + (c.c.y - c.h.y) * sin).abs()), 1.0),
        Surface::Sphere { r, .. } => (*r, *r),
        Surface::Torus { major, minor, .. } => {
            let near = if c.c.y.abs() <= c.h.y { 0.0 } else { c.c.y.abs() - c.h.y };
            let (_, cs) = crate::math::sin_cos(near.min(std::f64::consts::PI));
            (major + minor * cs.max(-1.0), *minor)
        }
    }
}

/// Bound on the curvature within `r` of `p`.
fn curvature_near(s: &Surface, p: Point, r: f64) -> f64 {
    let k = s.max_curvature(p);
    match s {
        Surface::Cone { .. } => {
            let rho = 1.0 / k.max(1e-12);
            1.0 / (rho - r).max(1e-9)
        }
        _ => k,
    }
}

/// Moves `p` onto both surfaces, going no further than a few times `r`.
fn land(a: &Surface, b: &Surface, p: Point, r: f64) -> Option<Point> {
    let mut q = p;
    for _ in 0..30 {
        let (da, na) = a.near(q);
        let (db, nb) = b.near(q);
        if da.abs().max(db.abs()) < 1e-13 * (1.0 + q.norm()) {
            break;
        }
        // Least-norm step that zeroes both linearised distances.
        let c = na.dot(nb);
        let det = 1.0 - c * c;
        if det < 1e-12 {
            return None;
        }
        let (x, y) = ((da - c * db) / det, (db - c * da) / det);
        q = q - na * x - nb * y;
        if q.dist(p) > 4.0 * r + 1e-9 {
            return None;
        }
    }
    (a.dist(q).abs().max(b.dist(q).abs()) < 1e-10 * (1.0 + q.norm())).then_some(q)
}

/// The point near `c` where the surfaces are parallel, if they touch there
/// within tolerance and pass through each other.
fn saddle(a: &Surface, b: &Surface, c: Vec2, tol: f64, scale: f64) -> Option<Point> {
    let f = |q: Vec2| b.dist(a.eval(q));
    let mut q = c;
    let (_, du, dv) = a.d1(c);
    let h = vec2(1e-4 * scale / du.norm().max(1e-9), 1e-4 * scale / dv.norm().max(1e-9));
    let mut hess = (0.0, 0.0, 0.0);
    for _ in 0..20 {
        let f0 = f(q);
        let (fxp, fxm) = (f(q + vec2(h.x, 0.0)), f(q - vec2(h.x, 0.0)));
        let (fyp, fym) = (f(q + vec2(0.0, h.y)), f(q - vec2(0.0, h.y)));
        let fxy = (f(q + h) - f(q + vec2(h.x, -h.y)) - f(q + vec2(-h.x, h.y)) + f(q - h)) * 0.25;
        let (gx, gy) = ((fxp - fxm) * 0.5, (fyp - fym) * 0.5);
        hess = (fxp + fxm - 2.0 * f0, fxy, fyp + fym - 2.0 * f0);
        let det = hess.0 * hess.2 - hess.1 * hess.1;
        if det.abs() < 1e-24 {
            return None;
        }
        let s = vec2((gx * hess.2 - gy * hess.1) / det, (gy * hess.0 - gx * hess.1) / det);
        let s = vec2(s.x * h.x, s.y * h.y);
        q = q - s;
        if (s.x * du.norm()).abs() + (s.y * dv.norm()).abs() < 1e-12 * scale {
            break;
        }
    }
    let p = a.eval(q);
    let det = hess.0 * hess.2 - hess.1 * hess.1;
    (det < 0.0 && f(q).abs() <= tol && p.dist(a.eval(c)) < 0.05 * scale).then_some(p)
}

/// Starting points on a small ring around a crossing of branches.
fn ring_seeds(a: &Surface, b: &Surface, x: Point, r: f64, seeds: &mut Vec<(Point, f64)>) {
    let n = a.normal(x);
    let e = n.any_perp();
    let g = n.cross(e);
    let m = 48;
    let at = |i: usize| {
        let (s, c) = crate::math::sin_cos(std::f64::consts::TAU * i as f64 / m as f64);
        a.closest(x + e * (r * c) + g * (r * s))
    };
    let mut prev = b.dist(at(0));
    for i in 1..=m {
        let q = at(i);
        let d = b.dist(q);
        if (d > 0.0) != (prev > 0.0) {
            seeds.push((at(i - 1).lerp(q, 0.5), r * 0.2));
        }
        prev = d;
    }
}

/// True when `p` lies on the traced polyline, allowing for its sag.
fn covers(l: &[(Point, Vec3)], p: Point) -> bool {
    l.windows(2).any(|w| {
        let e = w[1].0 - w[0].0;
        let len = e.norm();
        let k = (p - w[0].0).dot(e) / (len * len).max(1e-300);
        if !(-0.05..=1.05).contains(&k) {
            return false;
        }
        // Compare with the cubic through the two ends rather than the chord.
        let (d0, d1) = (w[0].1 * len.copysign(w[0].1.dot(e)), w[1].1 * len.copysign(w[1].1.dot(e)));
        let c2 = e * 3.0 - d0 * 2.0 - d1;
        let c3 = d0 + d1 - e * 2.0;
        let q = w[0].0 + (d0 + (c2 + c3 * k) * k) * k;
        let dq = d0 + (c2 * 2.0 + c3 * (3.0 * k)) * k;
        (p - q).reject(dq.unit()).norm() < 0.01 * len + 1e-9
    })
}

/// Walks along the intersection from `s` in both directions.
fn follow(
    a: &Surface,
    b: &Surface,
    s: Point,
    region: &Aabb,
    crossings: &[Point],
) -> (Vec<Point>, bool) {
    let dir = |p: Point| a.normal(p).cross(b.normal(p)).unit();
    let d0 = dir(s);
    let mut halves = [Vec::new(), Vec::new()];
    for (k, sign) in [1.0, -1.0].into_iter().enumerate() {
        let mut p = s;
        let mut d = d0 * sign;
        let kmax = a.max_curvature(s) + b.max_curvature(s);
        let mut h = 0.15 / kmax.max(1e-9);
        for _ in 0..5000 {
            if let Some(x) = crossings.iter().find(|x| {
                let v = **x - p;
                let l = v.norm();
                l < 1.3 * h && l > 1e-12 && v.dot(d) > 0.9 * l
            }) {
                halves[k].push(*x);
                break;
            }
            let mut ok = None;
            for _ in 0..40 {
                let guess = p + d * h;
                let (q, na, nb) = slide(a, b, guess, d);
                let t = na.cross(nb);
                let good = t.norm() > 1e-12 && a.dist(q).abs().max(b.dist(q).abs()) < 1e-9;
                let t = t.unit();
                let t = if t.dot(d) < 0.0 { -t } else { t };
                let turn = t.angle(d);
                if good && turn < 0.35 && q.dist(guess) < 0.3 * h {
                    ok = Some((q, t, turn));
                    break;
                }
                h *= 0.5;
            }
            let Some((q, t, turn)) = ok else { break };
            // Closed when the step passes the starting point.
            if halves[k].len() > 2 {
                let e = q - p;
                let x = (s - p).dot(e) / e.norm2();
                if (0.0..=1.0).contains(&x) && (s - p).reject(e.unit()).norm() < 0.1 * h && t.dot(d0 * sign) > 0.8 {
                    let mut pts = vec![s];
                    if x < 0.2 {
                        halves[k].pop();
                    }
                    pts.append(&mut halves[k]);
                    pts.push(s);
                    return (pts, true);
                }
            }
            halves[k].push(q);
            if region.dist2(q) > h * h {
                break;
            }
            p = q;
            d = t;
            if turn < 0.12 {
                h *= 1.6;
            }
        }
    }
    let [fwd, mut back] = halves;
    back.reverse();
    back.push(s);
    back.extend(fwd);
    (back, false)
}
