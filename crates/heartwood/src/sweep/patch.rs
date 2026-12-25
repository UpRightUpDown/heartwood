//! Free-form surfaces pushed straight into slabs.

use super::apart::{self, Patch, Tag};
use super::{SweepError, Unsupported, limits};
use crate::geom::nurbs::{BezierPatch, Hom, NurbsCurve, NurbsSurface};
use crate::geom::{Curve, Surface};
use crate::math::{Frame, Point, Transform, Vec3, asin};
use crate::topo::{Body, EdgeGeom, EdgeId, Face, Fin, VertId};
use crate::{REACH, TOL};
use std::collections::VecDeque;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

/// The solid between a surface and the same surface moved by `by`.
///
/// The surface must be open in both directions, have four real corners, and lie
/// square enough to `by` that the motion leaves it everywhere on one side. Where
/// it does not, the error is [`SweepError::Flat`]. A push that is so long that it
/// reaches another part of the surface, as on a ramp of several turns, gives
/// [`SweepError::Contact`]. Where either cannot be decided, it is
/// [`SweepError::NotProved`].
pub fn extrude_surface(s: &NurbsSurface, by: Vec3) -> Result<Body, SweepError> {
    let (dir, height) = (by.try_unit().ok_or(SweepError::Flat)?, by.norm());
    if !(height > TOL) {
        return Err(SweepError::Flat);
    }
    if !(height <= 4.0 * REACH && s.bounds().max_abs() <= REACH) {
        return Err(SweepError::TooFar);
    }
    let near = Surface::exact_nurbs(s).map_err(SweepError::Surface)?;
    let free = near.free().expect("just made");
    if s.closed_u() || s.closed_v() || !free.poles().is_empty() {
        let whole = super::SegmentId { wire: 0, segment: 0 };
        return Err(SweepError::Unsupported(Unsupported::ClosedSurface, whole));
    }
    let up = free.frame().z.dot(dir);
    let toward = dir * up.signum();
    // Where the surface runs along the push, the solid is thinner than the push is
    // long. The first test is quick and leaves its work for later operations.
    let thin = TOL / height;
    if !free.faces_within(toward, FRAC_PI_2 - asin(thin)) {
        match faces(s, toward, thin) {
            Some(true) => {}
            Some(false) => return Err(SweepError::Flat),
            None => return Err(SweepError::NotProved),
        }
    }
    let of = |p: BezierPatch| Patch {
        tag: Tag { column: 0, layer: 0 },
        degree: [p.degree.0, p.degree.1],
        net: p.points.to_vec(),
    };
    let along = Frame::from_z(s.bounds().center(), dir);
    let around = s.breaks().0.len() - 1;
    apart::clear_when_pushed(s.patches().map(of), around, &along, height)
        .map_err(|e| if e.gave_up { SweepError::NotProved } else { SweepError::Contact })?;
    let far = Surface::exact_nurbs(&s.transformed(&Transform::translate(by)))
        .map_err(SweepError::Surface)?;

    // The border, once around the normal of the surface. Each side has its curve
    // and says whether it runs along it.
    let ((u0, u1), (v0, v1)) = s.domain();
    let sides =
        [(s.iso_v(v0), true), (s.iso_u(u1), true), (s.iso_v(v1), false), (s.iso_u(u0), false)];
    // Which way round the loop goes, seen from outside.
    let sense = up < 0.0;
    let corners = [s.eval(u0, v0), s.eval(u1, v0), s.eval(u1, v1), s.eval(u0, v1)];
    let mut b = Body::new();
    let v: [[VertId; 2]; 4] = corners.map(|p| [b.add_vertex(p), b.add_vertex(p + by)]);
    let posts: [EdgeId; 4] = std::array::from_fn(|i| b.add_line(v[i][0], v[i][1]));
    let mut caps: [Vec<Fin>; 2] = [Vec::new(), Vec::new()];
    for (i, (c, along)) in sides.iter().enumerate() {
        let j = (i + 1) % 4;
        let (from, to) = if *along { (i, j) } else { (j, i) };
        let e: [EdgeId; 2] = [0, 1].map(|k| {
            let geom = border(c, by * k as f64);
            b.add_edge(Arc::new(geom), [v[from][k], v[to][k]])
        });
        // Direction of the loop on the near cap.
        let fwd = *along == sense;
        caps[0].push(Fin { edge: e[0], fwd });
        caps[1].push(Fin { edge: e[1], fwd: !fwd });
        let (surface, natural) = wall(c, by)?;
        let (start, end) = if fwd { (from, to) } else { (to, from) };
        let ring = vec![
            Fin { edge: e[0], fwd: !fwd },
            Fin { edge: posts[start], fwd: true },
            Fin { edge: e[1], fwd },
            Fin { edge: posts[end], fwd: false },
        ];
        // The normal `c' x by` points out where the loop runs against the curve.
        b.add_face(Face::new(surface, natural != fwd, [ring]));
    }
    let [mut near_loop, mut far_loop] = caps;
    if sense {
        far_loop.reverse();
    } else {
        near_loop.reverse();
    }
    b.add_face(Face::new(near, sense, [near_loop]));
    b.add_face(Face::new(far, !sense, [far_loop]));
    limits::within_reach(b)
}

/// Whether all unit normals of a surface go along `d` by more than `room`. False when
/// one of them does not, and `None` when neither was found out.
fn faces(s: &NurbsSurface, d: Vec3, room: f64) -> Option<bool> {
    let (bu, bv) = s.breaks();
    let (nu, nv) = (bu.len() - 1, bv.len() - 1);
    type Range = (f64, f64);
    let mut todo: VecDeque<(usize, usize, Range, Range)> =
        (0..nu * nv).map(|k| (k % nu, k / nu, (0.0, 1.0), (0.0, 1.0))).collect();
    // This bounds the number of pieces that are looked at, and so the time. Only
    // those next to a place where the motion runs along the surface are split
    // again and again, and along a line there are twice as many of them after
    // each time. So this is enough to split all patches twice, and those along
    // such a line ten times.
    for _ in 0..21 * nu * nv + 4096 {
        let Some((i, j, x, y)) = todo.pop_front() else {
            return Some(true);
        };
        if s.part_faces(i, j, x, y, d, room) {
            continue;
        }
        // One normal on the wrong side is proof too. Below 1e-12 rounding decides
        // about the side.
        let at = |b: &[f64], i: usize, x: f64| b[i] + (b[i + 1] - b[i]) * x;
        let wrong = |x, y| s.normal(at(bu, i, x), at(bv, j, y)).dot(d) <= room.max(1e-12);
        let (mx, my) = (0.5 * (x.0 + x.1), 0.5 * (y.0 + y.1));
        let places = [(x.0, y.0), (x.1, y.0), (x.0, y.1), (x.1, y.1), (mx, my)];
        if places.iter().any(|&(x, y)| wrong(x, y)) {
            return Some(false);
        }
        for x in [(x.0, mx), (mx, x.1)] {
            todo.extend([(y.0, my), (my, y.1)].map(|y| (i, j, x, y)));
        }
    }
    None
}

fn place(h: &Hom) -> Point {
    Vec3 { x: h[0], y: h[1], z: h[2] } / h[3]
}

/// An edge along a border curve, as a straight line where it is one.
fn border(c: &NurbsCurve, by: Vec3) -> EdgeGeom {
    let c = c.transformed(&Transform::translate(by));
    let (t0, t1) = c.domain();
    let (p, q) = (c.eval(t0), c.eval(t1));
    if let Some(d) = (q - p).try_unit()
        && points(&c).all(|x| (x - p).reject(d).norm() <= 1e-3 * TOL)
    {
        return EdgeGeom::new(Curve::line(p, q), 0.0, p.dist(q));
    }
    EdgeGeom::new(Curve::Nurbs(Arc::new(c)), t0, t1)
}

fn points(c: &NurbsCurve) -> impl Iterator<Item = Point> + '_ {
    c.control_points().iter().map(place)
}

/// The surface that a border curve sweeps out, and whether its natural normal
/// is on the side of `c' x by`.
fn wall(c: &NurbsCurve, by: Vec3) -> Result<(Surface, bool), SweepError> {
    let (t0, t1) = c.domain();
    let (p, q) = (c.eval(t0), c.eval(t1));
    if let Some(n) = (q - p).cross(by).try_unit()
        && points(c).all(|x| (x - p).dot(n).abs() <= 1e-3 * TOL)
    {
        return Ok((Surface::Plane(Frame::from_zx(p, n, by)), true));
    }
    let s = NurbsSurface::extrude(c, by, 0.0, 1.0).map_err(|_| SweepError::Flat)?;
    let s = Surface::exact_nurbs(&s).map_err(SweepError::Surface)?;
    let m = 0.5 * (t0 + t1);
    let (p, d) = c.d1(m);
    let natural = s.normal(p + by * 0.5).dot(d.cross(by)) > 0.0;
    Ok((s, natural))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::{Rng, audit_body};
    use crate::mass::mass;
    use crate::math::vec::vec3;
    use crate::topo::check::check;

    fn sheet(p: usize, q: usize, pts: Vec<Point>, weights: Option<Vec<f64>>) -> NurbsSurface {
        let ends = |p: usize| [vec![0.0; p + 1], vec![1.0; p + 1]].concat();
        NurbsSurface::new(p, q, ends(p), ends(q), pts, weights).unwrap()
    }

    #[test]
    fn surfaces_with_uneven_weights_are_extruded() {
        let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
        let square = corners.map(|(x, y)| vec3(x, y, 0.0)).to_vec();
        let square = sheet(1, 1, square, Some(vec![1.0, 1.0, 1.0, 1.001]));
        // Lofts between arcs that turn by different angles.
        let arc = |y: f64, a: f64| {
            let (s, c) = crate::math::sin_cos(a);
            let pts = vec![vec3(-5.0, y, 0.0), vec3(0.0, y, 5.0 * s / c), vec3(5.0, y, 0.0)];
            let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            NurbsCurve::new(2, knots, pts, Some(vec![1.0, c, 1.0])).unwrap()
        };
        let loft = |a, b| NurbsSurface::loft(&[arc(0.0, a), arc(10.0, b)], 1).unwrap();
        for (s, area) in [(square, 1.0), (loft(0.3, 0.301), 100.0), (loft(0.3, 0.6), 100.0)] {
            let b = extrude_surface(&s, vec3(0.0, 0.0, 3.0)).unwrap();
            check(&b, TOL).unwrap();
            audit_body(&b).unwrap();
            let v = mass(&b).volume;
            assert!((v - 3.0 * area).abs() < 1e-9 * area, "{v}");
        }
    }

    /// The sheet with `x` = `v`, `y` = `u` and `z` the cubic with the Bernstein
    /// coefficients `z`.
    fn wave(z: [f64; 4]) -> NurbsSurface {
        let row = |x: f64| (0..4).map(move |i| vec3(x, i as f64 / 3.0, z[i]));
        sheet(3, 1, row(0.0).chain(row(1.0)).collect(), None)
    }

    #[test]
    fn the_side_of_the_motion_is_proved_or_refuted() {
        // A height field never turns back, however steep it is.
        let mut rng = Rng::new(52);
        for k in 0..60 {
            let (degree, spans) = (2 + k % 4, 1 + k % 5);
            let steep = [1.0, 10.0, 1e3][k % 3];
            let ends = |x: usize| vec![x as f64; degree + 1];
            let inner: Vec<f64> = (1..spans).map(|x| x as f64).collect();
            let knots = [ends(0), inner, ends(spans)].concat();
            let n = degree + spans;
            // Where the control points have to be for `x` and `y` to run evenly.
            let mean = |i: usize| knots[i + 1..=i + degree].iter().sum::<f64>() / degree as f64;
            let at = |k: usize| vec3(mean(k % n), mean(k / n), 0.0);
            let mut random = || Vec3::Z * (steep * rng.unit());
            let points = (0..n * n).map(|k| at(k) + random()).collect();
            let row: Vec<f64> = (0..n).map(|_| 0.5 + rng.unit()).collect();
            let weight = |k: usize| row[k % n] * row[k / n];
            let weights = (k % 2 == 1).then(|| (0..n * n).map(weight).collect());
            let (ku, kv) = (knots.clone(), knots.clone());
            let s = NurbsSurface::new(degree, degree, ku, kv, points, weights).unwrap();
            for by in [vec3(0.0, 0.0, 3.0), vec3(0.0, 0.0, -20.0)] {
                assert_eq!(extrude_surface(&s, by).err(), None, "{k}, {by:?}");
            }
        }
        // The slope grows from 0 to 24, which is 87.6 degrees.
        let steep = wave([0.0, 0.0, 4.0, 12.0]);
        let b = extrude_surface(&steep, vec3(0.0, 0.0, 3.0)).unwrap();
        check(&b, TOL).unwrap();
        audit_body(&b).unwrap();
        assert!((mass(&b).volume - 3.0).abs() < 1e-9);
        // Here z = (y - 1/3)^2, so half of it is seen from the other side.
        let e = extrude_surface(&wave([1.0, -1.0, 0.0, 4.0].map(|z| z / 9.0)), Vec3::Y);
        assert_eq!(e.unwrap_err(), SweepError::Flat);
        // With z = (y - 1/3)^3 the motion only touches the sheet along a line, where the
        // slab would have no thickness.
        let e = extrude_surface(&wave([-1.0, 2.0, -4.0, 8.0].map(|z| z / 27.0)), Vec3::Y);
        assert_eq!(e.unwrap_err(), SweepError::Flat);
    }
}
