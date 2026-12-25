//! Profiles pushed along a straight line, with or without draft.

use super::contact;
use super::motion::stand;
use super::profile::{
    EXACT, Profile, ProfileError, Segment, Shape, dist, norm2, perp, signed_area,
};
use super::section::{Cut, Rim, fin, line};
use super::{SweepError, carrier, limits, section};
use crate::geom::nurbs::NurbsCurve;
use crate::geom::{Curve, Surface};
use crate::intersect::{SurfacePair, intersect_surfaces};
use crate::math::{Aabb, Frame, Point, Vec2, Vec3, atan2, sin_cos, sq};
use crate::topo::{Body, EdgeGeom, EdgeId};
use crate::{REACH, TOL};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

/// Pushes a profile along `v`, which may be at a slant to its plane.
pub fn extrude(p: &Profile, v: Vec3) -> Result<Body, SweepError> {
    between(p, Vec3::ZERO, v)
}

/// Fills the space between the heights `from` and `to` over the profile's plane.
pub fn extrude_between(p: &Profile, from: f64, to: f64) -> Result<Body, SweepError> {
    between(p, p.frame.z * from, p.frame.z * to)
}

/// Pushes a profile to both sides of its plane, `height` in total.
pub fn extrude_symmetric(p: &Profile, height: f64) -> Result<Body, SweepError> {
    extrude_between(p, -0.5 * height, 0.5 * height)
}

fn between(p: &Profile, from: Vec3, to: Vec3) -> Result<Body, SweepError> {
    limits::starts_within_reach(p)?;
    if !(from.is_finite() && to.is_finite()) {
        return Err(SweepError::Flat);
    }
    if from.norm().max(to.norm()) > 4.0 * REACH {
        return Err(SweepError::TooFar);
    }
    let z = p.frame.z;
    let v = to - from;
    let rise = v.dot(z);
    let (from, v) = if rise > 0.0 { (from, v) } else { (to, -v) };
    let straight = v.reject(z).norm() <= EXACT;
    if !straight && rise != 0.0 {
        limits::not_too_slanted(&p.frame, v, &p.segs, &p.wires)?;
    }
    let (v, dir) = if straight { (z * rise.abs(), z) } else { (v, v.unit()) };
    let lo = p.frame.at(p.frame.o + from);
    let hi = lo.at(lo.o + v);
    solid(
        p,
        &p.segs,
        [lo, hi],
        |s| carrier::extruded(s, &lo, dir, (0.0, v.norm())),
        |_, _, _, p, q| Some((line(p, q), true)),
    )
}

/// Joins a profile on one plane to a profile with the same segments on a plane
/// above it.
///
/// `wall` gives the surface over a segment. `post` gives the edge between two
/// corners, from the segments before and after them, the lower and the upper
/// corner, and says whether it runs upwards.
fn solid(
    p: &Profile,
    top: &[Segment],
    [lo, hi]: [Frame; 2],
    wall: impl Fn(&Segment) -> Result<carrier::Wall, SweepError>,
    post: impl Fn(usize, usize, &[Segment], Point, Point) -> Option<(EdgeGeom, bool)>,
) -> Result<Body, SweepError> {
    let (segs, wires) = (&p.segs, &p.wires);
    if !(limits::rise(&lo, &stand(&hi, 1.0), top) > TOL) {
        return Err(SweepError::Flat);
    }
    let mut b = Body::new();
    let r0 = Rim::new(&mut b, segs, wires, &Cut::square(lo));
    let r1 = Rim::new(&mut b, top, wires, &Cut::square(hi));
    let mut posts: Vec<(EdgeId, bool)> = Vec::new();
    for w in wires {
        let (r, n) = (w.range(), w.len as usize);
        if segs[r.start].is_ring() {
            let over = wall(&segs[r.start])?;
            let (e0, e1) = (fin(r0.edges[r.start], true), fin(r1.edges[r.start], false));
            section::wall(&mut b, over, &[&[e0], &[e1]]);
            continue;
        }
        posts.clear();
        for k in r.clone() {
            let v = [r0.verts[k], r1.verts[k]];
            let (g, up) = post(w.before(k), k, top, b.vertex(v[0]).p, b.vertex(v[1]).p)
                .ok_or(SweepError::Collapses(segs[k].id))?;
            let ends = if up { v } else { [v[1], v[0]] };
            posts.push((b.add_edge(Arc::new(g), ends), up));
        }
        for i in 0..n {
            let k = r.start + i;
            let over = wall(&segs[k])?;
            let (here, next) = (posts[i], posts[if i + 1 == n { 0 } else { i + 1 }]);
            let around = [
                fin(r0.edges[k], true),
                fin(next.0, next.1),
                fin(r1.edges[k], false),
                fin(here.0, !here.1),
            ];
            section::wall(&mut b, over, &[&around]);
        }
    }
    r0.cap(&mut b, wires, lo.flipped(), false);
    r1.cap(&mut b, wires, hi, true);
    limits::within_reach(b)
}

/// Pushes a profile to a height over its plane, or below it when `height` is
/// negative, with walls that lean by `draft` radians.
///
/// A positive draft takes material away with growing distance from the profile:
/// outer walls lean inwards and holes get wider. Lines give planes and arcs give
/// cones. The draft is refused when a wall would shrink to nothing or run into
/// another one before the full height.
pub fn extrude_drafted(p: &Profile, height: f64, draft: f64) -> Result<Body, SweepError> {
    if draft.is_nan() || draft.abs() >= FRAC_PI_2 - 1e-6 {
        return Err(SweepError::BadDraft);
    }
    limits::starts_within_reach(p)?;
    if height.is_nan() {
        return Err(SweepError::Flat);
    }
    if height.abs() > 4.0 * REACH {
        return Err(SweepError::TooFar);
    }
    let (sn, cs) = sin_cos(draft);
    let lean = sn / cs;
    if lean.abs() * height.abs() <= EXACT {
        return extrude_between(p, 0.0, height);
    }
    if let Some(s) =
        p.segs.iter().find(|s| matches!(s.shape, Shape::Ellipse { .. } | Shape::Spline(_)))
    {
        return Err(SweepError::Unsupported(super::Unsupported::CurveDrafted, s.id));
    }
    let end = shrunk(p, lean * height.abs())?;
    let f = p.frame;
    // The lower of the two sections carries the frame of the walls.
    let far = f.at(f.o + f.z * height);
    let ([lo, hi], base, top, lean) = if height > 0.0 {
        ([f, far], &p.segs, &end, lean)
    } else {
        ([far, f], &end, &p.segs, -lean)
    };
    let base = Profile { segs: base.clone(), ..p.clone() };
    solid(
        &base,
        top,
        [lo, hi],
        |s| carrier::drafted(s, &lo, lean),
        |i, k, top, from, to| corner(&base.segs[i], &base.segs[k], top[k].a, &lo, lean, [from, to]),
    )
}

/// The profile with every segment moved to its left by `d`, with the same
/// corners. Refused when a segment loses its length at the end or on the way
/// there, or when the moved profile touches itself.
fn shrunk(p: &Profile, d: f64) -> Result<Vec<Segment>, SweepError> {
    let out = moved(p, d)?;
    lasts(p, d)?;
    let area: f64 = p.wires.iter().map(|w| signed_area(&out[w.range()])).sum();
    if area <= 0.0 {
        return Err(SweepError::Collapses(p.segs[0].id));
    }
    // One look for contacts at the end covers the whole way. All segments move to
    // the same side, so the number of times that the boundary winds around a fixed
    // point only goes down, or only up when `d` is negative. Where the boundary
    // crosses itself, that number is below zero or above one next to the crossing,
    // and so it stays there to the end. This needs segments that never turn over.
    //
    // Contacts are looked for between wires that all run counter-clockwise.
    let mut turned = out.clone();
    for w in p.wires.iter().filter(|w| w.hole) {
        super::profile::reverse(&mut turned[w.range()]);
    }
    let parents = contact::check(&turned, &p.wires).map_err(|e| match e {
        ProfileError::Contact(a, _) => SweepError::Collapses(a),
        _ => SweepError::Collapses(p.segs[0].id),
    })?;
    let mut outer = 0;
    for (i, w) in p.wires.iter().enumerate() {
        if !w.hole {
            outer = i as u32;
        }
        if parents[i] != w.hole.then_some(outer) {
            return Err(SweepError::Collapses(p.segs[w.first as usize].id));
        }
    }
    Ok(out)
}

fn moved(p: &Profile, d: f64) -> Result<Vec<Segment>, SweepError> {
    let mut out = p.segs.clone();
    for w in &p.wires {
        let gone = |k: usize| SweepError::Collapses(p.segs[k].id);
        for k in w.range().filter(|&k| !p.segs[k].is_ring()) {
            let next = w.next(k);
            let c = moved_corner(&p.segs[k], &p.segs[next], d).ok_or(gone(k))?;
            out[k].b = c;
            out[next].a = c;
        }
        for k in w.range() {
            out[k] = moved_segment(&p.segs[k], [out[k].a, out[k].b], d).ok_or(gone(k))?;
        }
    }
    Ok(out)
}

/// A segment that has moved to its left by `d` and now ends at the corners `a`
/// and `b`. A ring has none. The result is None when nothing is left of it.
fn moved_segment(old: &Segment, [a, b]: [Vec2; 2], d: f64) -> Option<Segment> {
    let id = old.id;
    match old.shape {
        Shape::Line => {
            let left = (b - a).dot(old.b - old.a) > TOL * dist(old.a, old.b);
            left.then_some(Segment { a, b, shape: Shape::Line, id })
        }
        Shape::Arc { c, r, sweep } => {
            let r1 = r - d * sweep.signum();
            if r1 <= TOL {
                return None;
            }
            if old.is_ring() {
                let a = c + (old.a - c) * (r1 / r);
                return Some(Segment { a, b: a, shape: Shape::Arc { c, r: r1, sweep }, id });
            }
            // A corner goes around the centre by less than half a turn.
            let turn = |p: Vec2, q: Vec2| atan2(p.cross(q), p.dot(q));
            let s = sweep + turn(old.b - c, b - c) - turn(old.a - c, a - c);
            let long = s * sweep.signum() * r1;
            let left = long > TOL && long < TAU * r1 - TOL;
            left.then_some(Segment { a, b, shape: Shape::Arc { c, r: r1, sweep: s }, id })
        }
        Shape::Ellipse { .. } | Shape::Spline(_) => unreachable!("refused before"),
    }
}

/// Refuses a move by `d` during which a segment loses its length and gets it back.
///
/// The corners need no look. Where two of the moved lines and circles cross at
/// both ends of the way, they cross all along: the square of half the chord
/// between the two crossings is linear in the move, or a product of such a term
/// and a constant one.
fn lasts(p: &Profile, d: f64) -> Result<(), SweepError> {
    let on_the_way = |x: &f64| (0.0..1.0).contains(&(x / d));
    for w in &p.wires {
        for k in w.range() {
            let near = [w.before(k), k, w.next(k)].map(|k| &p.segs[k]);
            for x in meetings(near).into_iter().filter(on_the_way) {
                let [before, s, after] = near;
                let ends = moved_corner(before, s, x).zip(moved_corner(s, after, x));
                if ends.and_then(|(a, b)| moved_segment(s, [a, b], x)).is_none() {
                    return Err(SweepError::Collapses(s.id));
                }
            }
        }
    }
    Ok(())
}

/// The moves after which a segment and both its neighbours, as whole lines and
/// circles, pass through one point. The segment can lose its length nowhere else.
/// There are two at most. A number is NaN or infinite when there are fewer. Three
/// lines give none, because the lengths between lines are linear in the move, and
/// then the end tells everything.
///
/// A line is at `n.p = k + d` after a move by `d` to its left, and a circle at
/// `|p - c| = r - s d`, where `s` is the sign of its turn. For a point `(x, y, d)`
/// the line is a plane and the circle a cone. The difference of two such cones is
/// a plane as well. So there are always two planes, which share a line, and one
/// cone, which that line meets twice at most. When it just misses the cone, the
/// place where it comes closest stands for both.
fn meetings(near: [&Segment; 3]) -> [f64; 2] {
    // Seen from the start of the segment, so that big radii cost no digits. Each is
    // `m.q = h` for `q = (x, y, d)`, and a circle has `x^2 + y^2 - d^2` as well on
    // the left. One point before the move gives `h`.
    let o = near[1].a;
    let known = [near[0].b, near[1].a, near[2].a];
    let track = |i: usize| {
        let (s, p) = (near[i], known[i] - o);
        match s.shape {
            Shape::Arc { c, r, sweep } => {
                let m = (c - o) * -2.0;
                (Vec3::new(m.x, m.y, 2.0 * r * sweep.signum()), norm2(p) + m.dot(p))
            }
            _ => {
                let n = perp(s.directions().0);
                (Vec3::new(n.x, n.y, -1.0), n.dot(p))
            }
        }
    };
    let Some(i) = near.iter().position(|s| !s.is_line()) else { return [f64::NAN; 2] };
    let (m, h) = track(i);
    let plane = |j: usize| {
        let (n, k) = track(j);
        if near[j].is_line() { (n, k) } else { (n - m, k - h) }
    };
    let ((u, a), (v, b)) = (plane((i + 1) % 3), plane((i + 2) % 3));
    // The line `p + t q`.
    let q = u.cross(v);
    let p = (v.cross(q) * a + q.cross(u) * b) / q.dot(q);
    let cone = |a: Vec3, b: Vec3| a.x * b.x + a.y * b.y - a.z * b.z;
    let (k2, k1, k0) = (cone(q, q), cone(p, q) + 0.5 * m.dot(q), cone(p, p) + m.dot(p) - h);
    let big = -(k1 + (k1 * k1 - k2 * k0).max(0.0).sqrt().copysign(k1));
    [big / k2, k0 / big].map(|t| p.z + t * q.z)
}

/// Where the corner between two segments goes when both move to their left by
/// `d`. None when they come apart.
fn moved_corner(p: &Segment, q: &Segment, d: f64) -> Option<Vec2> {
    let v = p.b;
    let (t, u) = (p.directions().1, q.directions().0);
    let (n, m) = (perp(t), perp(u));
    let turn = t.cross(u);
    // The error of this is about `d * turn^2`.
    if t.dot(u) > 0.0 && d.abs() * sq(turn) <= 0.1 * EXACT {
        return Some(v + (n + m) * (d / (1.0 + n.dot(m))));
    }
    // The moved segment as a line or circle.
    enum Track {
        Line(Vec2, Vec2),
        Circle(Vec2, f64),
    }
    let track = |s: &Segment, t: Vec2| match s.shape {
        Shape::Arc { c, r, sweep } => Track::Circle(c, r - d * sweep.signum()),
        _ => Track::Line(v + perp(t) * d, t),
    };
    let line_circle = |o: Vec2, t: Vec2, c: Vec2, r: f64| {
        let foot = o + t * (c - o).dot(t);
        let h2 = r * r - norm2(foot - c);
        (h2 > 0.0 && r > 0.0).then(|| {
            let w = t * h2.sqrt();
            [foot + w, foot - w]
        })
    };
    let near = |x: [Vec2; 2], old: [Vec2; 2]| {
        // The old and new crossings come in the same order, so the corner stays
        // the first or the second of them.
        if norm2(old[0] - v) <= norm2(old[1] - v) { x[0] } else { x[1] }
    };
    match (track(p, t), track(q, u)) {
        (Track::Line(o, t), Track::Line(e, u)) => {
            (turn.abs() > 1e-12).then(|| o + t * ((e - o).cross(u) / turn))
        }
        (Track::Line(o, t), Track::Circle(c, r)) | (Track::Circle(c, r), Track::Line(o, t)) => {
            let old = dist(c, v);
            Some(near(line_circle(o, t, c, r)?, line_circle(v, t, c, old)?))
        }
        (Track::Circle(c, r), Track::Circle(e, s)) => {
            let l = dist(c, e);
            let x = (e - c) / l;
            let cross = |r: f64, s: f64| {
                let k = (l * l + r * r - s * s) / (2.0 * l);
                let h2 = r * r - k * k;
                (h2 > 0.0 && r > 0.0 && s > 0.0).then(|| {
                    let (o, w) = (c + x * k, perp(x) * h2.sqrt());
                    [o + w, o - w]
                })
            };
            Some(near(cross(r, s)?, cross(dist(c, v), dist(e, v))?))
        }
    }
}

/// The edge between the drafted walls of two neighbours, from their corner on `f`
/// to the corner `w` above it. The ends are the same corners in space.
fn corner(
    p: &Segment,
    q: &Segment,
    w: Vec2,
    f: &Frame,
    lean: f64,
    [from, to]: [Point; 2],
) -> Option<(EdgeGeom, bool)> {
    // The rest of the kernel relies on it that a straight edge on a cone is one of
    // the straight lines that the cone is made of. It is not enough that all of its
    // points are close to the cone: next to a small draft such an edge can be askew.
    let v = q.a;
    let along = |s: &Segment| match s.shape {
        Shape::Arc { c, r, .. } => {
            let aside = ((v - c) / dist(v, c)).cross(w - v).abs();
            aside <= EXACT.min(1e-10 * r) + 1e-15 * (norm2(v).sqrt() + r)
        }
        _ => true,
    };
    if along(p) && along(q) {
        return Some((line(from, to), true));
    }
    let wall = |s: &Segment| carrier::drafted(s, f, lean).ok().map(|w| w.0);
    let (a, b) = (wall(p)?, wall(q)?);
    // All walls lean by one angle, so what two of them share lies in a plane.
    let shared = match (&a, &b) {
        (Surface::Plane(_), _) => Some((&a, &b)),
        (_, Surface::Plane(_)) => Some((&b, &a)),
        _ => None,
    };
    let cones = common_plane(&a, &b, from).map(Surface::Plane);
    let region = Aabb::from_points([from, to]);
    let curves = shared
        .or(cones.as_ref().map(|plane| (plane, &a)))
        .and_then(|(plane, cone)| match intersect_surfaces(plane, cone, &region, TOL) {
            SurfacePair::Meets { curves, .. } => Some(curves),
            _ => None,
        })
        .unwrap_or_default();
    for c in curves.iter().filter(|c| !matches!(c.curve, Curve::Section(_))) {
        let t0 = c.curve.project(from, c.t0);
        let t1 = c.curve.project(to, c.t0);
        let on = |t: f64, p: Point| c.curve.eval(t).dist(p) <= 1e-11f64.max(1e-14 * p.norm());
        if !(on(t0, from) && on(t1, to)) {
            continue;
        }
        let up = t0 < t1;
        let (mut lo, mut hi) = if up { (t0, t1) } else { (t1, t0) };
        let mut up = up;
        // On a closed curve, take the way that stays between the two heights.
        let height = |t: f64| (c.curve.eval(t) - from).dot(f.z);
        if let Some(period) = c.curve.period() {
            let h = height(0.5 * (lo + hi));
            if h < 0.0 || h > (to - from).dot(f.z) {
                (lo, hi) = (hi, lo + period);
                up = !up;
            }
        }
        return Some((EdgeGeom::new(c.curve.clone(), lo, hi), up));
    }
    // With a small draft the conic is far larger than the edge, and rounding moves
    // its points too far.
    let edge = conic_edge(p, q, w, lean, f, [from, to])?;
    let mid = edge.curve.eval(0.5);
    (a.dist(mid).abs() <= EXACT && b.dist(mid).abs() <= EXACT).then_some((edge, true))
}

/// The way of a corner between an arc and another segment to the corner `w` above
/// it, as a free-form curve of degree two. It is exact, and stays so for a small
/// piece of a very large conic.
///
/// Say the corner has moved by `d`. Seen from the centre of the arc, it has gone
/// evenly along the normal of the other segment, or along the line to the centre of
/// the other arc. Across that line it is at the root of `h^2 + b d + a d^2`. The
/// tangents at both ends of such a curve meet after the share `h / (h + h1)` of the
/// move, where `h1` is the value of that root at the end.
fn conic_edge(
    p: &Segment,
    q: &Segment,
    w: Vec2,
    lean: f64,
    f: &Frame,
    [from, to]: [Point; 2],
) -> Option<EdgeGeom> {
    let v = q.a;
    let rise = (to - from).dot(f.z);
    let d = lean * rise;
    let (n, m) = (perp(p.directions().1), perp(q.directions().0));
    let bend = |s: &Segment| match s.shape {
        Shape::Arc { c, r, sweep } => Some((c, r * sweep.signum())),
        _ => None,
    };
    let (c, x, a) = match (bend(p), bend(q)) {
        (Some((c, r)), Some((e, s))) => {
            let l = dist(c, e);
            // One less the square of the speed along the line of the centres.
            (c, (e - c) / l, r * s * norm2(n - m) / (l * l))
        }
        (Some((c, _)), None) => (c, m, 0.0),
        (None, Some((c, _))) => (c, n, 0.0),
        (None, None) => return None,
    };
    let (h, h1) = (perp(x).dot(v - c), perp(x).dot(w - c));
    let (y, h, h1) = if h + h1 < 0.0 { (perp(x) * -1.0, -h, -h1) } else { (perp(x), h, h1) };
    let aside = y.dot(w - v);
    let b = aside * (h + h1) / d - a * d;
    let share = h / (h + h1);
    let mid = v + x * (x.dot(w - v) * share) + y * (0.5 * (aside - a * d * d / (h + h1)));
    let mid = from + f.dir_to_world(Vec3::new(mid.x - v.x, mid.y - v.y, rise * share));
    let weight = (b * b + a * b * d - 2.0 * a * h * (h + h1)) / (b * b - 4.0 * a * h * h);
    let weights = vec![1.0, if a == 0.0 { 1.0 } else { weight.sqrt() }, 1.0];
    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let c = NurbsCurve::new(2, knots, vec![from, mid, to], Some(weights)).ok()?;
    Some(EdgeGeom::new(Curve::Nurbs(Arc::new(c)), 0.0, 1.0))
}

/// The plane through the curve that two cones with parallel axes and the same
/// opening share.
fn common_plane(a: &Surface, b: &Surface, through: Point) -> Option<Frame> {
    // The squared distance from an axis, less the squared radius, vanishes on a
    // cone. The difference of two such terms is linear, and this its gradient.
    let slope = |s: &Surface| {
        let Surface::Cone { f, r, sin, cos } = s else { return None };
        let w = through - f.o;
        let z = w.dot(f.z);
        Some((w - f.z * z) - f.z * ((r + z * sin / cos) * sin / cos))
    };
    (slope(a)? - slope(b)?).try_unit().map(|n| Frame::from_z(through, n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::vec::vec2;
    use crate::sweep::SegmentId;

    /// Three neighbours on random lines and circles that meet in two corners.
    fn chain(rng: &mut Rng) -> Option<[Segment; 3]> {
        let id = SegmentId { wire: 0, segment: 0 };
        let mut any = |a: f64, b: f64| a + (b - a) * rng.unit();
        let ends = [vec2(any(-3.0, 0.0), any(-3.0, 3.0)), vec2(any(0.0, 3.0), any(-3.0, 3.0))];
        let outer = [any(-9.0, 9.0), any(-9.0, 9.0), any(-9.0, 9.0), any(-9.0, 9.0)];
        let corners = [vec2(outer[0], outer[1]), ends[0], ends[1], vec2(outer[2], outer[3])];
        let mut segs = Vec::new();
        for w in corners.windows(2) {
            let (m, half) = ((w[0] + w[1]) * 0.5, perp(w[1] - w[0]) * 0.5);
            segs.push(if any(0.0, 1.0) < 0.4 {
                Segment::line(w[0], w[1], id)
            } else {
                let c = m + half * any(-4.0, 4.0);
                Segment::arc(w[0], w[1], c, any(0.0, 1.0) < 0.5, id)?
            });
        }
        segs.try_into().ok()
    }

    /// How long the middle one of three neighbours is after a move by `d`, with a
    /// sign, or None when it has no corners.
    fn length([a, s, b]: &[Segment; 3], d: f64) -> Option<f64> {
        let (p, q) = (moved_corner(a, s, d)?, moved_corner(s, b, d)?);
        Some(match s.shape {
            Shape::Arc { c, r, sweep } => {
                let turn = |p: Vec2, q: Vec2| atan2(p.cross(q), p.dot(q));
                let s1 = sweep + turn(s.b - c, q - c) - turn(s.a - c, p - c);
                // The way around a circle can close as well as vanish.
                let long = s1 * sweep.signum();
                long.min(TAU - long) * (r - d * sweep.signum())
            }
            _ => (q - p).dot(s.directions().0),
        })
    }

    /// A segment that is gone at one of many stops, and has some length at both
    /// ends of the way, is gone at one of the meetings too.
    #[test]
    fn lengths_vanish_only_at_the_meetings() {
        let mut rng = Rng::new(7);
        let mut dips = 0;
        for i in 0..400_000 {
            let Some(near) = chain(&mut rng) else { continue };
            let step = if i % 2 == 0 { 0.1 } else { -0.1 };
            let round = |s: &Segment, d: f64| match s.shape {
                Shape::Arc { r, sweep, .. } => r - d * sweep.signum() > 1e-3,
                _ => true,
            };
            let ways = (0..=60).map(|k| step * f64::from(k));
            let stops: Vec<(f64, Option<f64>)> = ways
                .take_while(|&d| near.iter().all(|s| round(s, d)))
                .map(|d| (d, length(&near, d)))
                .collect();
            // Corners that are there at both ends are there all the way.
            let last = stops.iter().rposition(|s| s.1.is_some()).unwrap();
            assert!(stops[..last].iter().all(|s| s.1.is_some()), "{near:?} by {step}: {last}");
            let long = |s: &(f64, Option<f64>)| s.1.unwrap();
            let Some(gone) = stops[..last].iter().position(|s| long(s) < 0.0) else { continue };
            let Some(back) = stops[gone..=last].iter().find(|s| long(s) > 1e-3) else { continue };
            dips += 1;
            let d = back.0;
            let on_the_way = |x: &f64| (0.0..1.0).contains(&(x / d));
            let found = meetings(near.each_ref()).into_iter().filter(on_the_way);
            let least = found.filter_map(|x| length(&near, x)).fold(f64::INFINITY, f64::min);
            assert!(least < 1e-9, "{near:?} by {d}: {least}");
        }
        assert!(dips > 100, "only {dips} vanished on the way");
    }
    /// The free-form curve is where the corner is, at every height and for every
    /// draft.
    #[test]
    fn corners_keep_to_their_track() {
        let mut rng = Rng::new(11);
        let f = Frame::from_zx(Vec3::new(3.0, -2.0, 5.0), Vec3::new(0.3, -0.5, 0.8), Vec3::X);
        let at = |p: Vec2, z: f64| f.to_world(Vec3::new(p.x, p.y, z));
        let (mut seen, mut worst) = (0, 0.0f64);
        for i in 0..20_000 {
            let Some([p, q, _]) = chain(&mut rng) else { continue };
            let d = 0.5 * crate::math::powf(10.0, -8.0 * rng.unit());
            let (d, rise) = (if i % 2 == 0 { d } else { -d }, 0.1 + rng.unit());
            // Where the two only just meet, their crossing is too rough to compare with.
            let across = p.directions().1.cross(q.directions().0).abs();
            let Some(end) = moved_corner(&p, &q, d) else { continue };
            if (p.is_line() && q.is_line()) || across < 0.05 {
                continue;
            }
            let e = conic_edge(&p, &q, end, d / rise, &f, [at(p.b, 0.0), at(end, rise)]);
            let e = e.unwrap_or_else(|| panic!("{p:?} {q:?} {d}"));
            for k in 0..=8 {
                let x = e.curve.eval(f64::from(k) / 8.0);
                let z = f.to_local(x).z;
                let want = at(moved_corner(&p, &q, d * z / rise).unwrap(), z);
                worst = worst.max(x.dist(want));
            }
            seen += 1;
        }
        println!("{seen} tracks, off by {worst:.1e} at most");
        assert!(seen > 5000 && worst < 1e-11, "{seen} tracks, off by {worst:.1e}");
    }
}
