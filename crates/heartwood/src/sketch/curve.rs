//! What the sketcher asks of a single curve: a point at a share of it, the share
//! of a point, the closest point, and a part of it with its ends put on nodes.
//!
//! A share runs from 0 to 1. It is one of the length for a line, of the angle for
//! an arc, and of the parameter for an ellipse or a spline.

use super::NOISE;
use crate::TOL;
use crate::geom::nurbs::NurbsCurve;
use crate::math::vec::{vec2, vec3};
use crate::math::{Frame, Vec2, atan2, sin_cos, sq};
use crate::sweep::profile::{EXACT, Segment, SegmentId, Shape, dist, norm2, perp};
use crate::sweep::section::Cut;
use crate::sweep::spline;
use smallvec::{SmallVec, smallvec};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// One or two segments in a row.
pub(super) type Chain = SmallVec<[Segment; 1]>;

/// The error that rounding leaves in a point with these coordinates.
#[inline]
pub(super) fn noise(p: Vec2) -> f64 {
    (NOISE * p.x.abs().max(p.y.abs())).max(EXACT)
}

/// How far the angle has gone from the start of a sweep, as a share of it.
#[inline]
fn turned(ahead: f64, sweep: f64) -> f64 {
    // Just before the start counts as the start, and not as a whole turn on.
    let a = if ahead < 0.0 { ahead + TAU } else { ahead };
    let a = if a - sweep > TAU - a { 0.0 } else { a };
    (a / sweep).min(1.0)
}

/// The share of the point of the curve that lies next to `p`, for a point that
/// is on the curve to rounding.
pub(super) fn share(s: &Segment, p: Vec2) -> f64 {
    match s.shape {
        Shape::Line => {
            let d = s.b - s.a;
            ((p - s.a).dot(d) / norm2(d)).clamp(0.0, 1.0)
        }
        Shape::Arc { c, sweep, .. } => {
            let (d, e) = (s.a - c, p - c);
            turned(atan2(d.cross(e) * sweep.signum(), d.dot(e)), sweep.abs())
        }
        Shape::Ellipse { c, u, a, b, from, sweep } => {
            let d = p - c;
            let t = (atan2(u.cross(d) / b, u.dot(d) / a) - from) * sweep.signum();
            turned(t - (t / TAU).floor() * TAU, sweep.abs())
        }
        Shape::Spline(ref c) => {
            let (t0, t1) = c.domain();
            ((c.project(vec3(p.x, p.y, 0.0), None, (t0, t1)) - t0) / (t1 - t0)).clamp(0.0, 1.0)
        }
    }
}

/// The share of the closest point to `p`, and that point.
pub(super) fn closest(s: &Segment, p: Vec2) -> (f64, Vec2) {
    let end = || if norm2(p - s.a) <= norm2(p - s.b) { (0.0, s.a) } else { (1.0, s.b) };
    match s.shape {
        Shape::Line => {
            let d = s.b - s.a;
            let k = (p - s.a).dot(d) / norm2(d);
            if k <= 0.0 {
                (0.0, s.a)
            } else if k >= 1.0 {
                (1.0, s.b)
            } else {
                (k, s.a + d * k)
            }
        }
        Shape::Arc { c, r, .. } => {
            let d = p - c;
            let n = d.norm();
            if n > 1e-300 && s.spans(d) {
                let q = c + d * (r / n);
                (share(s, q), q)
            } else {
                end()
            }
        }
        Shape::Ellipse { .. } => {
            let (c, t0, t1) = Cut::square(Frame::WORLD).curve(s);
            let t = c.project(vec3(p.x, p.y, 0.0), t0);
            let q = if t <= t1 {
                spline::flat(c.eval(t))
            } else {
                // The closest point of the whole ellipse is not on the arc. The arc can
                // have one that is closer than its ends all the same, on the other side.
                let c = spline::lifted(s, &Cut::square(Frame::WORLD));
                spline::flat(c.eval(c.project(vec3(p.x, p.y, 0.0), None, c.domain())))
            };
            let (k, e) = end();
            if dist(e, p) <= dist(q, p) { (k, e) } else { (share(s, q), q) }
        }
        Shape::Spline(ref c) => {
            let k = share(s, p);
            let (t0, t1) = c.domain();
            (k, spline::flat(c.eval(t0 + (t1 - t0) * k)))
        }
    }
}

/// Whether two arcs or two lines lie on one circle or line, and two ellipse arcs
/// on one ellipse, as far as either reaches.
pub(super) fn one_ellipse(p: &Shape, q: &Shape) -> bool {
    let (&Shape::Ellipse { c, u, a, b, .. }, &Shape::Ellipse { c: c2, u: u2, a: a2, b: b2, .. }) =
        (p, q)
    else {
        return false;
    };
    let axes = |a: f64, b: f64, u: Vec2| {
        let v = perp(u);
        // The matrix of the ellipse. It does not change when the axes are named
        // in another way.
        let part = |x: f64, y: f64| (a * a * x * y, b * b * x * y);
        let (xx, yy, xy) = (part(u.x, u.x), part(u.y, u.y), part(u.x, u.y));
        let (vx, vy, vz) = (part(v.x, v.x), part(v.y, v.y), part(v.x, v.y));
        [xx.0 + vx.1, yy.0 + vy.1, xy.0 + vz.1]
    };
    let (m, n) = (axes(a, b, u), axes(a2, b2, u2));
    // A change of the matrix moves a point by about its size over twice the
    // smaller half axis.
    let off = m.iter().zip(&n).fold(0.0f64, |w, (x, y)| w.max((x - y).abs()));
    dist(c, c2) + off / a.min(b) <= 0.5 * TOL
}

/// The part of a segment between two shares, from `a` to `b`. The ends may lie
/// off the curve by a tolerance or two, and then the part follows them.
///
/// `None` when nothing of that kind passes through the ends.
pub(super) fn part(s: &Segment, (k0, k1): (f64, f64), a: Vec2, b: Vec2) -> Option<Chain> {
    let id = s.id;
    if (k0, k1) == (0.0, 1.0) && (a, b) == (s.a, s.b) {
        return Some(smallvec![s.clone()]);
    }
    Some(match s.shape {
        Shape::Line => smallvec![Segment::line(a, b, id)],
        Shape::Arc { c, r, sweep } => return arc(a, b, c, r, sweep * (k1 - k0), id),
        Shape::Ellipse { c, u, a: ra, b: rb, from, sweep } => {
            let shape = Shape::Ellipse {
                c,
                u,
                a: ra,
                b: rb,
                from: from + sweep * k0,
                sweep: sweep * (k1 - k0),
            };
            let new = Segment { a, b, shape, id };
            let off = dist(new.point_at(0.0), a).max(dist(new.point_at(1.0), b));
            if off <= noise(a).max(noise(b)) {
                return Some(smallvec![new]);
            }
            // Its own ends, which the control points then follow.
            let (p, q) = (new.point_at(0.0), new.point_at(1.0));
            let c = spline::lifted(&Segment { a: p, b: q, ..new }, &Cut::square(Frame::WORLD));
            smallvec![spline::whole(Arc::new(pinned(&c, a, b)), id)]
        }
        Shape::Spline(ref c) => {
            let (t0, t1) = c.domain();
            let at = |k: f64| if k >= 1.0 { t1 } else { t0 + (t1 - t0) * k };
            let cut = if (k0, k1) == (0.0, 1.0) {
                pinned(c, a, b)
            } else {
                pinned(&c.trimmed(at(k0), at(k1)).ok()?, a, b)
            };
            let mut new = spline::whole(Arc::new(cut), id);
            (new.a, new.b) = (a, b);
            smallvec![new]
        }
    })
}

/// The arc about `c` that starts at `a`, ends at `b` and turns by about `sweep`.
fn arc(a: Vec2, b: Vec2, c: Vec2, r: f64, sweep: f64, id: SegmentId) -> Option<Chain> {
    let way = sweep.signum();
    let make = |c: Vec2, r: f64, turn: f64| {
        smallvec![Segment { a, b, shape: Shape::Arc { c, r, sweep: turn }, id }]
    };
    if a == b {
        // The circle moves to where its start is.
        let d = a - c;
        let c = a - d * (r / d.norm());
        return Some(make(c, dist(a, c), TAU * way));
    }
    if sweep.abs() < 1.0 && sq(sweep) * r <= 8.0 * EXACT {
        // As straight as rounding can tell. The ends of so short a piece may have
        // moved to a place where no arc of this size joins them.
        return Some(smallvec![Segment::line(a, b, id)]);
    }
    let (m, d) = (a.lerp(b, 0.5), b - a);
    let l = d.norm();
    let u = d / l;
    let slip = (c - m).dot(u);
    let (p, q) = (a - c, b - c);
    let turn = atan2(p.cross(q), p.dot(q));
    let turn = turn + ((sweep - turn) / TAU).round() * TAU;
    // Moving the centre along the chord puts both ends on one circle. Next to a
    // chord that is short for the arc, the far side would move by much more than
    // the ends do.
    if slip.abs() <= noise(c) || turn.abs() <= PI || l >= r {
        let c = c - u * slip;
        let r = dist(a, c);
        let (p, q) = (a - c, b - c);
        let near = atan2(p.cross(q), p.dot(q));
        let turn = near + ((turn - near) / TAU).round() * TAU;
        if turn.abs() < 1.0 && l * l <= 8.0 * EXACT * r {
            return Some(smallvec![Segment::line(a, b, id)]);
        }
        return (r > TOL && turn * way > 0.0).then(|| make(c, r, turn));
    }
    // Two halves that meet on the old circle.
    let (sn, cs) = sin_cos(0.5 * turn);
    let mid = c + (p * cs + perp(p) * sn) * (r / p.norm());
    let mut out = arc(a, mid, c, r, 0.5 * turn, id)?;
    out.extend(arc(mid, b, c, r, 0.5 * turn, id)?);
    Some(out)
}

/// The curve with its ends at `a` and `b`. If they were elsewhere, all of the
/// curve moves along, by no more than the ends do.
pub(super) fn pinned(c: &NurbsCurve, a: Vec2, b: Vec2) -> NurbsCurve {
    let h = c.control_points();
    let at = |h: &[f64; 4]| vec2(h[0], h[1]) / h[3];
    let (da, db) = (a - at(&h[0]), b - at(&h[h.len() - 1]));
    if da.norm().max(db.norm()) <= EXACT {
        return spline::with_ends(c, a, b);
    }
    let (p, knots) = (c.degree(), c.knots());
    let (t0, t1) = c.domain();
    let points = h
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let mean = knots[i + 1..=i + p].iter().sum::<f64>() / p as f64;
            let k = ((mean - t0) / (t1 - t0)).clamp(0.0, 1.0);
            let q = at(g) + da.lerp(db, k);
            [q.x * g[3], q.y * g[3], 0.0, g[3]]
        })
        .collect();
    let c =
        NurbsCurve::from_homogeneous(p, knots.to_vec(), points).expect("the knots are the same");
    spline::with_ends(&c, a, b)
}

/// The direction in which a segment leaves its start. It need not have length 1.
pub(super) fn heading(s: &Segment) -> Vec2 {
    match s.shape {
        Shape::Line => s.b - s.a,
        Shape::Arc { c, sweep, .. } => perp(s.a - c) * sweep.signum(),
        Shape::Ellipse { u, a, b, from, sweep, .. } => {
            let (sn, cs) = sin_cos(from);
            (perp(u) * (b * cs) - u * (a * sn)) * sweep.signum()
        }
        Shape::Spline(ref c) => away(c.control_points().iter()),
    }
}

/// The direction in which a segment leaves its end, backwards.
pub(super) fn backing(s: &Segment) -> Vec2 {
    match s.shape {
        Shape::Line => s.a - s.b,
        Shape::Arc { c, sweep, .. } => perp(s.b - c) * -sweep.signum(),
        Shape::Ellipse { u, a, b, from, sweep, .. } => {
            let (sn, cs) = sin_cos(from + sweep);
            (u * (a * sn) - perp(u) * (b * cs)) * sweep.signum()
        }
        Shape::Spline(ref c) => away(c.control_points().iter().rev()),
    }
}

/// From the first control point to the next one that is somewhere else.
fn away<'a>(points: impl Iterator<Item = &'a [f64; 4]>) -> Vec2 {
    let mut points = points.map(|h| vec2(h[0], h[1]) / h[3]);
    let first = points.next().unwrap_or_default();
    let mut last = Vec2::default();
    for p in points {
        last = p - first;
        if norm2(last) > sq(EXACT) {
            break;
        }
    }
    last
}

/// How far `q` is to the left of `p`, where both start at one point in nearly the
/// same direction and have no other contact before the shorter one ends.
///
/// At first they are together within the tolerance, and there the sign of the gap
/// means nothing. The first place where they are apart decides, walking outwards.
/// `None` when rounding would decide.
pub(super) fn beside(p: &Segment, q: &Segment) -> Option<f64> {
    let swap = p.length() > q.length();
    let (p, q) = if swap { (q, p) } else { (p, q) };
    let mut best = 0.0f64;
    let mut look = |k: f64| {
        let x = p.point_at(k);
        let (u, y) = closest(q, x);
        // Beside an end of the other one there is no left and right.
        if u <= 0.0 || u >= 1.0 {
            return false;
        }
        let ahead = q.point_at((u + 1e-4).min(1.0)) - q.point_at((u - 1e-4).max(0.0));
        let gap = dist(x, y).copysign(ahead.cross(x - y));
        if gap.abs() > best.abs() {
            best = gap;
        }
        gap.abs() > TOL
    };
    let mut k = 2.0 * TOL / p.length();
    while k < 0.5 && !look(k) {
        k *= 2.0;
    }
    if k >= 0.5 {
        let _ = look(0.5) || look(0.7) || look(0.9);
    }
    // This is where the shorter one is as seen from the longer one.
    let gap = if swap { best } else { -best };
    (best.abs() > 1e-3 * TOL + noise(p.a)).then_some(gap)
}
