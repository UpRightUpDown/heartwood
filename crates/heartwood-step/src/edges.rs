//! Edges that lie on both of their faces.
//!
//! The curves in a file come with an error, and so do B-splines that stand for
//! the intersection of two surfaces. Where the two faces of an edge cross, the
//! curve in which they do is worked out anew. Where they only touch, or the
//! curve is good as it is, it stays, and what is left of the error is measured.

use crate::nurbs::ROUNDING;
use crate::solid::MAX_GAP;
use crate::trail::params;
use heartwood::geom::nurbs::NurbsCurve;
use heartwood::geom::section::slide;
use heartwood::geom::{Curve, SectionCurve, Surface};
use heartwood::math::{Point, Vec2, Vec3};
use std::sync::Arc;

/// Distances below this are rounding.
const EXACT: f64 = 1e-9;

/// The curve of an edge with its range, and how far it is from its faces.
pub struct Settled {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
    pub off: f64,
}

/// Finds distances from a surface for one point after the other.
struct Follow<'a> {
    s: &'a Surface,
    uv: Option<Vec2>,
}

impl Follow<'_> {
    fn off(&mut self, p: Point) -> f64 {
        let hint = self.uv;
        let mut d = self.s.near_from(p, &mut self.uv).0.abs();
        if hint.is_none() || d <= EXACT {
            return d;
        }
        // From a hint only a few steps are made, which may not be enough.
        d = self.s.near_from(p, &mut self.uv).0.abs();
        if d <= ROUNDING {
            return d;
        }
        // The hint may have led astray.
        let mut other = None;
        let e = self.s.near_from(p, &mut other).0.abs();
        if e < d {
            self.uv = other;
        }
        e.min(d)
    }
}

/// How far a curve is from two surfaces. The search ends early at a place that
/// is further off than `enough`.
fn distance(c: &Curve, t0: f64, t1: f64, faces: [&Surface; 2], enough: f64) -> f64 {
    let mut ts = Vec::new();
    params(c, t0, t1, &mut ts);
    let mut follow = faces.map(|s| Follow { s, uv: None });
    let mut off = 0.0f64;
    for t in ts {
        let p = c.eval(t);
        for f in &mut follow {
            let d = f.off(p);
            // A distance that is not a number must not look like none.
            if d.is_nan() || d > enough {
                return d;
            }
            off = off.max(d);
        }
    }
    off
}

/// Makes the curve of an edge fit its two faces. `ends` are its vertices, and
/// none for a closed edge that has none. Fails with the distance when the curve
/// has nothing to do with the faces.
pub fn settle(
    c: &Curve,
    t0: f64,
    t1: f64,
    faces: [&Surface; 2],
    ends: [Option<Point>; 2],
) -> Result<Settled, f64> {
    let [a, b] = faces;
    let keep = |off: f64| Settled {
        curve: c.clone(),
        t0,
        t1,
        off,
    };
    let exact = |c: Curve| {
        let (t0, t1) = c.domain();
        Settled {
            curve: c,
            t0,
            t1,
            off: 0.0,
        }
    };
    if a.free().is_none() && b.free().is_none() {
        if let Some(c) = section(c, t0, t1, a, b, ends) {
            return Ok(exact(c));
        }
        let off = distance(c, t0, t1, faces, f64::INFINITY);
        return if off <= MAX_GAP {
            Ok(keep(off))
        } else {
            Err(off)
        };
    }
    let off = distance(c, t0, t1, faces, EXACT);
    if off <= EXACT {
        return Ok(keep(off));
    }
    if off <= MAX_GAP
        && let Some(c) = section(c, t0, t1, a, b, ends)
    {
        return Ok(exact(c));
    }
    let off = distance(c, t0, t1, faces, f64::INFINITY);
    if off <= MAX_GAP {
        Ok(keep(off))
    } else {
        Err(off)
    }
}

/// A curve that ends exactly in the given points. A face that closes in a pole
/// needs that of the edges that run into it: seen from the pole, the smallest
/// miss is any angle.
pub fn pinned(c: &Curve, t0: f64, t1: f64, ends: [Option<Point>; 2]) -> Option<Settled> {
    let misses = [(t0, ends[0]), (t1, ends[1])].map(|(t, p)| p.map_or(0.0, |p| c.eval(t).dist(p)));
    let off = misses[0].max(misses[1]);
    if off == 0.0 {
        return None;
    }
    let s = match c {
        Curve::Line { .. } => {
            let (p, q) = (ends[0].unwrap_or(c.eval(t0)), ends[1].unwrap_or(c.eval(t1)));
            let (curve, t0, t1) = (Curve::line(p, q), 0.0, p.dist(q));
            return Some(Settled { curve, t0, t1, off });
        }
        Curve::Nurbs(s) => s.trimmed(t0, t1),
        // Rounding is as good as it gets for these.
        _ if off < 1e-14 * (1.0 + c.eval(t0).norm()) => return None,
        Curve::Circle { f, r } => NurbsCurve::arc(f, *r, t0, t1),
        Curve::Ellipse { f, a, b } => NurbsCurve::ellipse_arc(f, *a, *b, t0, t1),
        _ => return None,
    };
    let s = s.ok()?;
    let mut points = s.control_points().to_vec();
    let last = points.len() - 1;
    for (i, p) in [(0, ends[0]), (last, ends[1])] {
        if let Some(p) = p {
            let w = points[i][3];
            points[i] = [p.x * w, p.y * w, p.z * w, w];
        }
    }
    let s = NurbsCurve::from_homogeneous(s.degree(), s.knots().to_vec(), points).ok()?;
    let (t0, t1) = s.domain();
    let curve = Curve::Nurbs(Arc::new(s));
    Some(Settled { curve, t0, t1, off })
}

/// The curve in which `a` and `b` meet along another curve. `None` when the
/// surfaces touch there instead of crossing, or are further away from the curve
/// than an approximation could be.
fn section(
    c: &Curve,
    t0: f64,
    t1: f64,
    a: &Surface,
    b: &Surface,
    ends: [Option<Point>; 2],
) -> Option<Curve> {
    let closed = ends[0].is_none();
    // Close enough together for the direction to turn a little between points.
    let mut fine = Vec::new();
    let mut joints = false;
    if let Curve::Nurbs(s) = c {
        let mut last = t0;
        for t in s.breaks_in(t0, t1).chain([t1]) {
            fine.extend((0..4).map(|i| last + (t - last) * i as f64 / 4.0));
            last = t;
        }
        fine.push(t1);
        // On a free-form surface the joints of the curve are likely to be where
        // it passes from patch to patch, and is less smooth than elsewhere.
        joints = (a.free().is_some() || b.free().is_some()) && fine.len() < 160;
    } else {
        params(c, t0, t1, &mut fine);
    }
    let at: Vec<Point> = fine.iter().map(|&t| c.eval(t)).collect();
    // The points of the new curve with the parameters they have on the old one.
    let mut points: Vec<Point> = Vec::new();
    let mut old: Vec<f64> = Vec::new();
    let total: f64 = at.windows(2).map(|w| w[0].dist(w[1])).sum();
    let last = at.len() - 1;
    let mut last_dir = Vec3::ZERO;
    let mut turn = 0.0;
    let mut feet = None;
    let mut check = [a, b].map(|s| Follow { s, uv: None });
    for i in 0..=last {
        let step = at[(i + 1).min(last)] - at[i.max(1) - 1];
        let dir = step.try_unit()?;
        if i > 0 {
            turn += dir.angle(last_dir);
        }
        last_dir = dir;
        // Leave out points that add nothing to the shape.
        let step = points.last().map_or(total, |p| p.dist(at[i]));
        let joint = joints && i % 4 == 0;
        if i > 0 && i < last && turn < 0.2 && step < total / 8.0 && !joint {
            continue;
        }
        if i == last && step < 1e-3 * total && points.len() > 1 {
            points.pop();
            old.pop();
        }
        turn = 0.0;
        let mut h = at[i];
        if (i == 0 || i == last)
            && let Some(v) = ends[(i > 0) as usize]
        {
            h = v;
        }
        old.push(fine[i]);
        if closed && i == last {
            points.push(points[0]);
            break;
        }
        let (p, na, nb) = slide(a, b, h, dir, step.norm(), &mut feet);
        if let Some(f) = feet {
            check[0].uv = Some(f[0]);
            check[1].uv = Some(f[1]);
        }
        let off = check[0].off(p).max(check[1].off(p));
        let crosses = na.cross(nb).norm() >= 1e-3;
        if !crosses || off.is_nan() || off > EXACT || p.dist(at[i]) > MAX_GAP {
            return None;
        }
        points.push(p);
    }
    if points.len() < if closed { 4 } else { 2 } {
        return None;
    }
    // Two equal points in a row would leave a stretch without a direction.
    if points.windows(2).any(|w| w[0].dist(w[1]) < 1e-12) {
        return None;
    }
    let s = SectionCurve::new(a.clone(), b.clone(), &points, closed);
    // The exact curve has to stay with the old one between the nodes too.
    for (w, t) in points.windows(2).zip(old.windows(2)) {
        let from = s
            .nodes
            .partition_point(|n| n.p != w[0])
            .min(s.nodes.len() - 2);
        let (n, m) = (&s.nodes[from], &s.nodes[from + 1]);
        for k in [0.3, 0.7] {
            let p = s.eval(n.t + (m.t - n.t) * k);
            let d = near(c, p, t[0] + (t[1] - t[0]) * k, (t0, t1));
            if d.is_nan() || d > MAX_GAP {
                return None;
            }
        }
    }
    Some(Curve::Section(Arc::new(s)))
}

/// Distance of a point from a curve, close to the parameter `t`.
fn near(c: &Curve, p: Point, t: f64, range: (f64, f64)) -> f64 {
    if let Curve::Nurbs(s) = c {
        let u = s.project(p, Some(t), range);
        let d = s.eval(u).dist(p);
        if d <= MAX_GAP {
            return d;
        }
    }
    c.eval(c.project(p, range.0)).dist(p)
}
