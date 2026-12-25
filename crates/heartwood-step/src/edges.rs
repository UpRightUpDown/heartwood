//! Edges that lie on both of their faces.
//!
//! The curves in a file come with an error, and so do B-splines that stand for
//! the intersection of two surfaces. Where the two faces of an edge cross, the
//! curve in which they do is worked out anew, and so is the line or circle along
//! which two exact surfaces touch. Elsewhere, and if the curve is good as it is, it
//! stays, and what is left of the error is measured.

use crate::nurbs::ROUNDING;
use crate::trail::params;
use heartwood::TOL;
use heartwood::geom::nurbs::NurbsCurve;
use heartwood::geom::section::slide;
use heartwood::geom::{Curve, SectionCurve, Surface};
use heartwood::math::{Frame, Point, Vec2, Vec3};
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
pub fn pole_at(s: &Surface, c: &Curve, [t, far]: [f64; 2], v: Point, most: f64) -> Option<Point> {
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
    // A free-form surface that stands for a round one is often exact in regular places,
    // such as the quarters of a circle, and nowhere else. So look beside them.
    if !matches!(c, Curve::Nurbs(_)) {
        for i in 1..ts.len() - 1 {
            ts[i] += 0.2 * (ts[i + 1] - ts[i]);
        }
    }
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
/// is further than the first number of `most` from the faces, or than the second one if
/// it can be worked out anew.
pub fn settle(
    c: &Curve,
    t0: f64,
    t1: f64,
    faces: [&Surface; 2],
    ends: [Option<Point>; 2],
    [most, wide]: [f64; 2],
) -> Result<Settled, f64> {
    let [a, b] = faces;
    let keep = |off: f64| Settled { curve: c.clone(), t0, t1, off };
    let exact = |c: Curve| {
        let (t0, t1) = c.domain();
        Settled { curve: c, t0, t1, off: 0.0 }
    };
    let off = distance(c, t0, t1, faces, f64::INFINITY);
    // A free-form surface has an error of its own, which moves the place where it meets
    // another one.
    let free = a.free().is_some() || b.free().is_some();
    let wide = if free { most } else { wide };
    if off.is_nan() || off > wide {
        return Err(off);
    }
    if free && off <= EXACT {
        return Ok(keep(off));
    }
    let new = section(c, t0, t1, a, b, ends, off, wide).map(exact);
    let new = new.or_else(|| contact(c, t0, t1, faces, ends, off, wide));
    match new {
        None if off > most => Err(off),
        new => Ok(new.unwrap_or_else(|| keep(off))),
    }
}

/// The line or circle along which two exact surfaces touch, if it is close to a curve
/// that is `off` from them, and no further than `most`.
///
/// Two planes or balls do not touch along a curve, and on every other surface it is a line
/// of constant parameter. Next to it the distance from the other surface hardly changes,
/// but its slope does, so the place where that is zero is sharp.
fn contact(
    c: &Curve,
    t0: f64,
    t1: f64,
    faces: [&Surface; 2],
    ends: [Option<Point>; 2],
    off: f64,
    most: f64,
) -> Option<Settled> {
    if faces.iter().any(|s| s.free().is_some()) {
        return None;
    }
    let middle = 0.5 * (t0 + t1);
    let (at, dir) = (c.eval(middle), c.tangent(middle));
    let most = most.min(WORSE * off.max(TOL));
    let on = |a: &Surface, b: &Surface| {
        if matches!(a, Surface::Plane(_) | Surface::Sphere { .. }) {
            return None;
        }
        let uv = a.invert(at);
        let (_, du, dv) = a.d1(uv);
        // It goes round the axis, or else along it.
        let round = dir.dot(du).abs() * dv.norm() > dir.dot(dv).abs() * du.norm();
        let to = |x: f64| uv + if round { Vec2::new(0.0, x) } else { Vec2::new(x, 0.0) };
        let slope = |x: f64| {
            let (p, du, dv) = a.d1(to(x));
            b.near(p).1.dot(if round { dv } else { du })
        };
        let across = if round { dv } else { du }.norm();
        let (mut x, mut y) = (0.0, 1e-3 / (a.max_curvature(at) * across));
        let mut before = slope(x);
        for _ in 0..20 {
            let now = slope(y);
            if now == before || (y - x).abs() * across < 1e-15 * (1.0 + at.norm()) {
                break;
            }
            let next = y - now * (y - x) / (now - before);
            (x, before, y) = (y, now, next);
        }
        let (p, _, dv) = a.d1(to(y));
        let f = a.frame();
        let mut curve = match a {
            _ if round => {
                let o = f.o + f.z * (p - f.o).dot(f.z);
                Curve::circle(Frame::from_zx(o, f.z, f.x), p.dist(o))
            }
            Surface::Torus { major, minor, .. } => {
                let x = (a.eval(Vec2::new(to(y).x, 0.0)) - f.o).unit();
                Curve::circle(Frame::from_zx(f.o + x * *major, x.cross(f.z), x), *minor)
            }
            _ => Curve::Line { o: p, d: dv.unit() },
        };
        if curve.tangent(curve.project(at, 0.0)).dot(dir) < 0.0 {
            curve = match curve {
                Curve::Circle { f, r } => Curve::Circle { f: f.flipped(), r },
                Curve::Line { o, d } => Curve::Line { o, d: -d },
                other => other,
            };
        }
        let (t0, t1) = match (ends, curve.period()) {
            ([Some(p), Some(q)], period) => {
                let from = curve.project(p, 0.0);
                let to = curve.project(q, from);
                (from, if p == q { from + period? } else { to })
            }
            (_, period) => (0.0, period?),
        };
        let middle = curve.project(at, t0);
        if !(t0 < middle && middle < t1) {
            return None;
        }
        Some((curve, t0, t1))
    };
    let (curve, s0, s1) = on(faces[0], faces[1]).or_else(|| on(faces[1], faces[0]))?;
    let mut places = Vec::new();
    params(c, t0, t1, &mut places);
    let near = |&t: &f64| {
        let p = c.eval(t);
        curve.eval(curve.project(p, s0)).dist(p) <= most
    };
    if !places.iter().all(near) {
        return None;
    }
    let left = distance(&curve, s0, s1, faces, f64::INFINITY);
    (left < 0.1 * off).then_some(Settled { curve, t0: s0, t1: s1, off: left })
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
        let around = at[(i + 1).min(last)] - at[i.max(1) - 1];
        let dir = around.try_unit()?;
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
        let (p, na, nb) = slide(a, b, h, dir, around.norm(), &mut feet);
        if let Some(f) = feet {
            check[0].uv = Some(f[0]);
            check[1].uv = Some(f[1]);
        }
        let left = check[0].off(p).max(check[1].off(p));
        let (along, sine) = (na.cross(nb), na.cross(nb).norm());
        // Where the two nearly touch, they may cross in quite another direction, and the
        // curve would turn a loop to follow it.
        let known = sine >= 1e-3
            && along.dot(dir).abs() >= 0.9 * sine
            && (p - at[i]).reject(dir).norm() <= TOL.max(WORSE * off);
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
        let from = s.nodes.partition_point(|n| n.p != w[0]).min(s.nodes.len() - 2);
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

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::geom::nurbs::NurbsSurface;
    use heartwood::math::{Transform, vec::vec3};

    /// Pairs of surfaces that touch along a line or circle: a curve through a place on it
    /// and its range.
    fn touching() -> Vec<(&'static str, Surface, Surface, Curve, f64, f64)> {
        let w = Frame::WORLD;
        let cylinder = |f: Frame, r: f64| Surface::Cylinder { f, r };
        let ball = |o: Vec3, r: f64| Surface::Sphere { f: w.at(o), r };
        let torus = |f: Frame, major: f64, minor: f64| Surface::Torus { f, major, minor };
        let ring = |o: Vec3, r: f64| Curve::circle(w.at(o), r);
        // A tube of radius 1 around the ring of radius 4, cut at (4, 0, 0).
        let tube = Curve::circle(Frame::from_zx(vec3(4.0, 0.0, 0.0), -Vec3::Y, Vec3::X), 1.0);
        let up = |x: f64| Curve::line(vec3(x, 0.0, 0.0), vec3(x, 0.0, 6.0));
        // A cone that gets narrower upwards by 3 on 4, and a ball that lies in it.
        let cone = Surface::cone(w, 5.0, -0.75f64.atan());
        let side = Curve::line(vec3(5.0, 0.0, 0.0), vec3(0.5, 0.0, 6.0));
        let slant = Surface::plane(vec3(5.0, 0.0, 0.0), vec3(0.8, 0.0, 0.6));
        let along = Frame::from_z(vec3(4.0, 0.0, 0.0), Vec3::Y);
        let flat = Surface::plane(vec3(0.0, 0.0, 1.0), Vec3::Z);
        let wall = Surface::plane(vec3(2.0, 0.0, 0.0), Vec3::X);
        vec![
            ("rod and wall", cylinder(w, 2.0), wall, up(2.0), 0.0, 6.0),
            ("rods", cylinder(w, 2.0), cylinder(w.at(vec3(5.0, 0.0, 0.0)), 3.0), up(2.0), 1.0, 5.0),
            ("cone and wall", cone.clone(), slant, side, 1.0, 5.0),
            (
                "rod and ball",
                cylinder(w, 2.0),
                ball(Vec3::ZERO, 2.0),
                ring(Vec3::ZERO, 2.0),
                0.5,
                3.0,
            ),
            (
                "rod in a ring",
                cylinder(w, 3.0),
                torus(w, 4.0, 1.0),
                ring(Vec3::ZERO, 3.0),
                5.0,
                7.0,
            ),
            ("rod on a ring", cylinder(along, 1.0), torus(w, 4.0, 1.0), tube.clone(), 0.2, 6.0),
            (
                "ball in a ring",
                ball(Vec3::X * 4.0, 1.0),
                torus(w, 4.0, 1.0),
                tube.clone(),
                1.0,
                2.0,
            ),
            (
                "ball in a cone",
                cone,
                ball(Vec3::ZERO, 4.0),
                ring(vec3(0.0, 0.0, 2.4), 3.2),
                0.0,
                4.0,
            ),
            ("ring and floor", torus(w, 4.0, 1.0), flat, ring(vec3(0.0, 0.0, 1.0), 4.0), 0.0, 3.0),
            (
                "two rings",
                torus(w, 4.0, 1.0),
                torus(w.at(vec3(10.0, 0.0, 0.0)), 6.0, 1.0),
                tube,
                2.0,
                5.0,
            ),
            (
                "ring around a ring",
                torus(w, 4.0, 1.0),
                torus(w, 6.0, 1.0),
                ring(Vec3::ZERO, 5.0),
                1.0,
                1.5,
            ),
        ]
    }

    /// A spline that wanders about a curve by up to the length of `by`, and starts and ends
    /// on it.
    fn rough(c: &Curve, t0: f64, t1: f64, by: Vec3) -> Curve {
        let points: Vec<Point> = (0..=12)
            .map(|i| {
                let k = i as f64 / 12.0;
                let p = c.eval(t0 + (t1 - t0) * k);
                p + by * ((12.5 * k).sin() * k * (1.0 - k) * 4.0)
            })
            .collect();
        let ts: Vec<f64> = (0..=12).map(|i| i as f64 / 12.0).collect();
        let s = NurbsCurve::interpolate_at(&ts, &points, 3, (None, None));
        Curve::Nurbs(Arc::new(s.unwrap()))
    }

    #[test]
    fn faces_that_touch_get_the_line_or_circle_between_them() {
        let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(3.0, 1.0, -2.0), 0.7);
        let far = Transform::translate(vec3(300.0, -200.0, 500.0)).after(&turn);
        for (name, a, b, c, t0, t1) in touching() {
            for (t, by) in [(Transform::IDENTITY, 0.05), (turn, 5e-3), (far, 1e-4)] {
                let way = t.dir(vec3(1.0, -2.0, 2.0)) * (by / 3.0);
                let (a, b, c) = (a.transformed(&t).0, b.transformed(&t).0, c.transformed(&t));
                assert!(distance(&c, t0, t1, [&a, &b], 1.0) < 1e-12, "{name}");
                for (faces, [t0, t1]) in [([&a, &b], [t0, t1]), ([&b, &a], [t1, t0])] {
                    let old = rough(&c, t0, t1, way);
                    let (s0, s1) = old.domain();
                    let ends = [t0, t1].map(|t| Some(c.eval(t)));
                    let new = settle(&old, s0, s1, faces, ends, [1e-2, 0.1]).unwrap();
                    assert!(!matches!(new.curve, Curve::Nurbs(_)), "{name}: {by}");
                    assert!(new.off < 1e-12, "{name}: {:e}", new.off);
                    let half = new.curve.eval(0.5 * (new.t0 + new.t1));
                    for (t, p) in [(t0, new.curve.eval(new.t0)), (t1, new.curve.eval(new.t1))] {
                        assert!(p.dist(c.eval(t)) < 1e-12, "{name}");
                    }
                    assert!(half.dist(c.eval(0.5 * (t0 + t1))) < 1e-12, "{name}");
                }
            }
        }
    }

    /// Two crossed rods of one radius meet in two ellipses that cross at the top. If one rod
    /// is a little thicker, the curves turn away from the crossing, and an edge that comes
    /// close to it must not turn with them.
    #[test]
    fn an_edge_does_not_follow_the_faces_where_they_nearly_touch() {
        let rod = |z: Vec3, r: f64| Surface::Cylinder { f: Frame::from_z(Vec3::ZERO, z), r };
        for left in [0.5, 0.2, 0.14, 0.1, 0.08, 0.07, 0.06, 0.05] {
            let ts: Vec<f64> = (0..=12).map(|i| i as f64 / 12.0).collect();
            let at = |t: f64| 0.5 + (TAU / 4.0 - left - 0.5) * t;
            let points: Vec<Point> =
                ts.iter().map(|&t| vec3(at(t).cos(), at(t).sin(), at(t).cos())).collect();
            let ends = [points[0], points[12]].map(Some);
            let old = NurbsCurve::interpolate_at(&ts, &points, 3, (None, None)).unwrap();
            let old = Curve::Nurbs(Arc::new(old));
            let faces = [&rod(Vec3::Z, 1.0), &rod(Vec3::X, 1.01)];
            let new = settle(&old, 0.0, 1.0, faces, ends, [0.2, 0.2]).unwrap();
            for k in 0..=100 {
                let t = new.t0 + (new.t1 - new.t0) * k as f64 / 100.0;
                let (p, way) = (new.curve.eval(t), new.curve.tangent(t));
                // Both go from the front down over the top, with x and z alike.
                let old = vec3(-p.y, p.x, -p.y).unit();
                assert!(way.dot(old) > 0.8, "{left}: {way:?} at {p:?}");
            }
        }
    }

    /// A free-form wall goes through some points of a rod, and leaves it between them.
    #[test]
    fn a_circle_is_seen_to_leave_a_wall_that_meets_it_in_regular_places() {
        for n in [1, 2, 4, 8, 16] {
            let ts: Vec<f64> = (0..=n).map(|i| TAU / 4.0 * i as f64 / n as f64).collect();
            let at: Vec<Point> = ts.iter().map(|t| vec3(t.cos(), t.sin(), 0.0)).collect();
            let c =
                NurbsCurve::interpolate_at(&ts, &at, 3, (Some(Vec3::Y), Some(-Vec3::X))).unwrap();
            let wall =
                Surface::nurbs(&NurbsSurface::extrude(&c, Vec3::Z, 0.0, 1.0).unwrap()).unwrap();
            let ring = Curve::circle(Frame::WORLD, 1.0);
            let far = |t: f64| (c.eval(t).norm() - 1.0).abs();
            let most = (0..=1000).map(|i| far(TAU / 4.0 * i as f64 / 1000.0)).fold(0.0, f64::max);
            let off = distance(&ring, 0.0, TAU / 4.0, [&wall, &wall], 1.0);
            assert!(off > 0.3 * most, "{n}: {off:e} of {most:e}");
        }
    }

    /// The line where two rods would touch is not where the edge is, or they do not touch.
    #[test]
    fn faces_that_do_not_touch_here_get_no_line() {
        let w = Frame::WORLD;
        let rod = |x: f64, r: f64| Surface::Cylinder { f: w.at(vec3(x, 0.0, 0.0)), r };
        let line = |y: f64| Curve::line(vec3(2.0, y, 0.0), vec3(2.0, y, 6.0));
        for (other, y) in [(rod(5.001, 3.0), 0.0), (rod(5.0, 3.0), 0.15)] {
            let old = rough(&line(y), 0.0, 6.0, vec3(1e-3, 1e-3, 0.0));
            let ends = [0.0, 6.0].map(|t| Some(line(y).eval(t)));
            let new = settle(&old, 0.0, 1.0, [&rod(0.0, 2.0), &other], ends, [1e-2, 0.1]).unwrap();
            assert!(new.off > 1e-4);
            assert!(matches!(new.curve, Curve::Nurbs(_)), "{:?}", new.curve);
        }
    }
}
