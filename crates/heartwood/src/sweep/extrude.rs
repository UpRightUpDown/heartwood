//! Profiles pushed along a straight line, with or without draft.

use super::contact;
use super::profile::{
    EXACT, Profile, ProfileError, Segment, Shape, dist, norm2, perp, signed_area,
};
use super::section::{Cut, Rim, fin, line};
use super::{SweepError, carrier, section};
use crate::TOL;
use crate::geom::Surface;
use crate::intersect::{SurfacePair, intersect_surfaces};
use crate::math::{Aabb, Frame, Point, Vec2, Vec3, atan2, sin_cos, sq};
use crate::topo::{Body, EdgeGeom, EdgeId};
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
    let z = p.frame.z;
    let v = to - from;
    let rise = v.dot(z);
    if !(v.is_finite() && from.is_finite() && rise.abs() > TOL) {
        return Err(SweepError::Flat);
    }
    let (from, v) = if rise > 0.0 { (from, v) } else { (to, -v) };
    let straight = v.reject(z).norm() <= EXACT;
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
            let before = if k == r.start { r.end - 1 } else { k - 1 };
            let v = [r0.verts[k], r1.verts[k]];
            let (g, up) = post(before, k, top, b.vertex(v[0]).p, b.vertex(v[1]).p)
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
    Ok(b)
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
    if !(height.is_finite() && height.abs() > TOL) {
        return Err(SweepError::Flat);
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
        |i, k, _, from, to| corner(&base.segs[i], &base.segs[k], &lo, lean, from, to),
    )
}

/// The profile with every segment moved to its left by `d`, with the same
/// corners.
fn shrunk(p: &Profile, d: f64) -> Result<Vec<Segment>, SweepError> {
    // Lines and circles move in step with `d`, but an arc between corners can
    // shrink to nothing and come back. A few stops on the way notice that.
    let stops = if p.segs.iter().all(|s| s.is_line() || s.is_ring()) { 1 } else { 8 };
    let mut out = Vec::new();
    for i in 1..=stops {
        out = moved(p, d * i as f64 / stops as f64)?;
    }
    let area: f64 = p.wires.iter().map(|w| signed_area(&out[w.range()])).sum();
    if area <= 0.0 {
        return Err(SweepError::Collapses(p.segs[0].id));
    }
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
        for k in w.range() {
            let next = w.next(k);
            if p.segs[k].is_ring() {
                break;
            }
            let c = moved_corner(&p.segs[k], &p.segs[next], d)
                .ok_or(SweepError::Collapses(p.segs[k].id))?;
            out[k].b = c;
            out[next].a = c;
        }
        for k in w.range() {
            let (old, new) = (&p.segs[k], &mut out[k]);
            let collapses = Err(SweepError::Collapses(old.id));
            match old.shape {
                Shape::Line => {
                    if (new.b - new.a).dot(old.b - old.a) <= TOL * dist(old.a, old.b) {
                        return collapses;
                    }
                }
                Shape::Arc { c, r, sweep } => {
                    let r1 = r - d * sweep.signum();
                    if r1 <= TOL {
                        return collapses;
                    }
                    if old.is_ring() {
                        new.a = c + (old.a - c) * (r1 / r);
                        new.b = new.a;
                        new.shape = Shape::Arc { c, r: r1, sweep };
                        continue;
                    }
                    let turn = |p: Vec2, q: Vec2| atan2(p.cross(q), p.dot(q));
                    let s = sweep + turn(old.b - c, new.b - c) - turn(old.a - c, new.a - c);
                    if s * sweep.signum() * r1 <= TOL || s.abs() * r1 >= TAU * r1 - TOL {
                        return collapses;
                    }
                    new.shape = Shape::Arc { c, r: r1, sweep: s };
                }
                Shape::Ellipse { .. } | Shape::Spline(_) => unreachable!("refused before"),
            }
        }
    }
    Ok(out)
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

/// The edge between the drafted walls of two neighbours, from a corner on `f`
/// to one above it.
fn corner(
    p: &Segment,
    q: &Segment,
    f: &Frame,
    lean: f64,
    from: Point,
    to: Point,
) -> Option<(EdgeGeom, bool)> {
    let straight = Some((line(from, to), true));
    let wall = |s: &Segment| carrier::drafted(s, f, lean).ok().map(|w| w.0);
    let (a, b) = (wall(p)?, wall(q)?);
    let mid = from.lerp(to, 0.5);
    if a.dist(mid).abs() <= EXACT && b.dist(mid).abs() <= EXACT {
        return straight;
    }
    // All walls lean by one angle, so what two of them share lies in a plane.
    let (plane, cone) = match (&a, &b) {
        (Surface::Plane(_), Surface::Cone { .. }) => (a, b),
        (Surface::Cone { .. }, Surface::Plane(_)) => (b, a),
        (Surface::Cone { .. }, Surface::Cone { .. }) => {
            (Surface::Plane(common_plane(&a, &b, from)?), a)
        }
        _ => return straight,
    };
    let region = Aabb::from_points([from, to]);
    let SurfacePair::Meets { curves, .. } = intersect_surfaces(&plane, &cone, &region, TOL) else {
        return None;
    };
    for c in &curves {
        let t0 = c.curve.project(from, c.t0);
        let t1 = c.curve.project(to, c.t0);
        let on = |t: f64, p: Point| c.curve.eval(t).dist(p) <= TOL;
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
    None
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
