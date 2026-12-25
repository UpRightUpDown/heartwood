//! Edges that lie on both of their faces.
//!
//! The curves in a file come with an error, and so do B-splines that stand for
//! the intersection of two surfaces. Where the two faces of an edge cross, the
//! curve in which they do is worked out anew. Where they only touch, or the
//! curve is good as it is, it stays, and what is left of the error is measured.

use crate::nurbs::ROUNDING;
use crate::trail::params;
use heartwood::TOL;
use heartwood::geom::nurbs::NurbsCurve;
use heartwood::geom::section::slide;
use heartwood::geom::{Curve, SectionCurve, Surface};
use heartwood::math::{Point, Vec2, Vec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Distances below this are rounding.
const EXACT: f64 = 1e-9;
/// How many times further than its faces are from it an edge may move when it is worked
/// out anew. It moves further where the surfaces meet at a small angle.
const WORSE: f64 = 10.0;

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

/// The poles of a free-form surface, or the tip of a cone.
pub fn poles(s: &Surface) -> impl Iterator<Item = Point> + '_ {
    let poles = s.free().map_or(&[][..], |s| s.poles());
    poles.iter().map(|x| x.p).chain(s.apex())
}

/// The pole of a surface in which an edge ends, whose vertex there is at `v`. The curve
/// ends at `t`, and starts at `far`. The two may miss the pole by as much as the file is
/// inexact there, but by no more than `most`.
pub fn pole_at(
    s: &Surface,
    c: &Curve,
    [t, far]: [f64; 2],
    v: Point,
    most: f64,
) -> Option<Point> {
    let mut near = poles(s).filter(|p| p.dist(v) <= most).peekable();
    near.peek()?;
    let end = c.eval(t);
    let off = end.dist(v).max(s.near_from(v, &mut None).0.abs());
    near.find(|&p| {
        // A line on a cone runs to its tip, and so has one angle around the axis. If it
        // has another one at the end next to the tip, that end is meant to be the tip.
        let turns = || {
            let axis = s.frame().z;
            let [a, b] = [v, c.eval(far)].map(|x| (x - p).reject(axis));
            a.norm() < b.norm() && a.dot(b) < 0.97 * a.norm() * b.norm()
        };
        let line = matches!((s, c), (Surface::Cone { .. }, Curve::Line { .. }));
        p.dist(v) < ROUNDING.max(4.0 * off) || line && turns()
    })
}

/// How far a curve is from two surfaces. The search ends early at a place that
/// is further off than `enough`.
pub fn distance(c: &Curve, t0: f64, t1: f64, faces: [&Surface; 2], enough: f64) -> f64 {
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
/// is further than `most` from the faces.
pub fn settle(
    c: &Curve,
    t0: f64,
    t1: f64,
    faces: [&Surface; 2],
    ends: [Option<Point>; 2],
    most: f64,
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
    let off = distance(c, t0, t1, faces, f64::INFINITY);
    if off.is_nan() || off > most {
        return Err(off);
    }
    let free = a.free().is_some() || b.free().is_some();
    if free && off <= EXACT {
        return Ok(keep(off));
    }
    Ok(section(c, t0, t1, a, b, ends, off, most).map_or_else(|| keep(off), exact))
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

/// The length of the shorter one of the two lines of constant parameter through a place.
/// It is zero in a pole and in the tip of a cone.
fn width(f: &Follow, p: Point) -> f64 {
    match (f.s, f.uv) {
        (Surface::Nurbs(s), Some(at)) => {
            let ((u0, u1), (v0, v1)) = s.surface().domain();
            let (_, du, dv) = s.surface().d1(at.x, at.y);
            (du.norm() * (u1 - u0)).min(dv.norm() * (v1 - v0))
        }
        (Surface::Cone { f, .. }, _) => TAU * (p - f.o).cross(f.z).norm(),
        _ => f64::INFINITY,
    }
}

/// The curve in which `a` and `b` meet along another curve, which is `off` from them.
/// `None` when that does not say better than the other curve where the edge is, or when
/// it is further than `most` from it.
///
/// The surfaces are as inexact as the curve is far from them. Where they meet at the angle
/// w, the place in which they do is off by `off` / sin w, and the edge would move away from
/// its vertices by as much. And in a pole any distance is any angle around it, so that an
/// edge that misses the pole seems to come from elsewhere.
#[allow(clippy::too_many_arguments)]
fn section(
    c: &Curve,
    t0: f64,
    t1: f64,
    a: &Surface,
    b: &Surface,
    ends: [Option<Point>; 2],
    off: f64,
    most: f64,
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
    let mut widths = [Vec::new(), Vec::new()];
    for i in 0..=last {
        let dir = (at[(i + 1).min(last)] - at[i.max(1) - 1]).try_unit()?;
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
        let (p, na, nb) = slide(a, b, h, dir, &mut feet);
        if let Some(f) = feet {
            check[0].uv = Some(f[0]);
            check[1].uv = Some(f[1]);
        }
        let left = check[0].off(p).max(check[1].off(p));
        let sine = na.cross(nb).norm();
        let known = sine >= 1e-3 && (p - at[i]).reject(dir).norm() <= TOL.max(WORSE * off);
        for (list, f) in widths.iter_mut().zip(&check) {
            list.push(width(f, p));
        }
        if !known || left.is_nan() || left > EXACT || p.dist(at[i]) > most {
            return None;
        }
        points.push(p);
    }
    if points.len() < if closed { 4 } else { 2 } {
        return None;
    }
    // An edge runs into a pole where its surface gets far narrower than elsewhere on it.
    for list in &widths {
        let most = list.iter().copied().fold(0.0, f64::max);
        if list.iter().any(|&w| w < 0.1 * most && off >= 1e-3 * w) {
            return None;
        }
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
            let d = near(c, p, t[0] + (t[1] - t[0]) * k, (t0, t1), most);
            if d.is_nan() || d > most {
                return None;
            }
        }
    }
    Some(Curve::Section(Arc::new(s)))
}

/// Distance of a point from a curve, close to the parameter `t` if it is at most `most`.
fn near(c: &Curve, p: Point, t: f64, range: (f64, f64), most: f64) -> f64 {
    if let Curve::Nurbs(s) = c {
        let u = s.project(p, Some(t), range);
        let d = s.eval(u).dist(p);
        if d <= most {
            return d;
        }
    }
    c.eval(c.project(p, range.0)).dist(p)
}
