//! Free-form surfaces pushed straight into slabs.

use super::{SweepError, Unsupported};
use crate::TOL;
use crate::geom::nurbs::{NurbsCurve, NurbsSurface};
use crate::geom::{Curve, Surface};
use crate::math::{Frame, Point, Transform, Vec3};
use crate::topo::{Body, EdgeGeom, EdgeId, Face, Fin, VertId};
use std::sync::Arc;

/// The solid between a surface and the same surface moved by `by`.
///
/// The surface must be open in both directions, have four real corners, and lie
/// square enough to `by` that the motion leaves it everywhere on one side. It
/// must not overlap itself when seen along `by`, because the solid would then
/// pass through itself. Neither this function nor `check` looks for that, but
/// `audit` does.
pub fn extrude_surface(s: &NurbsSurface, by: Vec3) -> Result<Body, SweepError> {
    let (dir, height) = (by.try_unit().ok_or(SweepError::Flat)?, by.norm());
    if !(height > TOL && height.is_finite()) {
        return Err(SweepError::Flat);
    }
    let near = Surface::nurbs(s).map_err(SweepError::Surface)?;
    let free = near.free().expect("just made");
    if s.closed_u() || s.closed_v() || !free.poles().is_empty() {
        return Err(SweepError::Unsupported(Unsupported::ClosedSurface, super::SegmentId { wire: 0, segment: 0 }));
    }
    let up = free.frame().z.dot(dir);
    if !free.faces_one_way(dir * up.signum()) {
        return Err(SweepError::Flat);
    }
    let far = Surface::nurbs(&s.transformed(&Transform::translate(by))).map_err(SweepError::Surface)?;

    // The border, once around the normal of the surface. Each side has its curve
    // and says whether it runs along it.
    let ((u0, u1), (v0, v1)) = s.domain();
    let sides = [(s.iso_v(v0), true), (s.iso_u(u1), true), (s.iso_v(v1), false), (s.iso_u(u0), false)];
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
    Ok(b)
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
    c.control_points().iter().map(|h| Vec3 { x: h[0], y: h[1], z: h[2] } / h[3])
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
    let s = Surface::nurbs(&s).map_err(SweepError::Surface)?;
    let m = 0.5 * (t0 + t1);
    let (p, d) = c.d1(m);
    let natural = s.normal(p + by * 0.5).dot(d.cross(by)) > 0.0;
    Ok((s, natural))
}
