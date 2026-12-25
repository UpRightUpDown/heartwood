//! The surface that a segment sweeps out.
//!
//! This is the one place that knows which motion of which segment gives which
//! surface. All else only asks for a surface and its side. Planes, cylinders,
//! cones, spheres and tori are used wherever they fit. What is left of the
//! straight and turning motions is exact as a rational surface.

use super::profile::{EXACT, Segment, Shape, norm2, perp};
use super::section::Cut;
use super::{SweepError, Unsupported, spline};
use crate::geom::nurbs::{Hom, NurbsCurve, NurbsSurface};
use crate::geom::{FreeError, Surface};
use crate::math::{Frame, Point, Vec3, hypot};
use std::f64::consts::TAU;

/// A surface, and whether its natural normal points out of the solid. The solid
/// is to the left of the segment.
pub(super) type Wall = (Surface, bool);

/// A segment on `f` moved along the unit vector `dir`, which leaves on the side
/// of `f.z`. A surface that ends somewhere covers the lengths `along`.
pub(super) fn extruded(
    s: &Segment,
    f: &Frame,
    dir: Vec3,
    along: (f64, f64),
) -> Result<Wall, SweepError> {
    let at = |p: super::Vec2| f.o + f.x * p.x + f.y * p.y;
    let (c, u, a, b, sweep) = match s.shape {
        Shape::Line => {
            let x = at(s.b) - at(s.a);
            let y = dir.reject(x.unit());
            return Ok((Surface::Plane(Frame::from_zx(at(s.a), x.cross(y), x)), true));
        }
        Shape::Arc { c, r, sweep } if dir == f.z => {
            return Ok((Surface::Cylinder { f: f.at(at(c)), r }, sweep > 0.0));
        }
        Shape::Arc { c, r, sweep } => (c, super::vec2(1.0, 0.0), r, r, sweep),
        Shape::Ellipse { c, u, a, b, sweep, .. } => (c, u, a, b, sweep),
        Shape::Spline(_) => return pushed(s, f, dir, along),
    };
    // Seen along the motion, an ellipse can be a circle.
    let v = perp(u);
    let p = (f.x * u.x + f.y * u.y).reject(dir) * a;
    let q = (f.x * v.x + f.y * v.y).reject(dir) * b;
    let (n, m) = (p.norm(), q.norm());
    if (n - m).abs() > EXACT || p.dot(q).abs() > EXACT * n {
        return pushed(s, f, dir, along);
    }
    Ok((Surface::Cylinder { f: Frame::from_zx(at(c), dir, p), r: 0.5 * (n + m) }, sweep > 0.0))
}

/// Any segment moved along a line, as a free-form surface. Its natural normal is
/// to the right of the segment.
fn pushed(s: &Segment, f: &Frame, dir: Vec3, (lo, hi): (f64, f64)) -> Result<Wall, SweepError> {
    let c = spline::lifted(s, &Cut::square(*f));
    let made = NurbsSurface::extrude(&c, dir, lo, hi).map_err(|_| SweepError::Flat)?;
    Ok((Surface::exact_nurbs(&made).map_err(SweepError::Surface)?, true))
}

/// A segment turned about the axis `x = 0` of its own plane. The origin of `f`
/// is on the axis, `f.y` is the axis, and the segment is on the side of `f.x`.
///
/// The result does not depend on how far the segment turns, and holds for
/// either way.
pub(super) fn revolved(s: &Segment, f: &Frame) -> Result<Wall, SweepError> {
    // Coaxial frame at some height.
    let at = |h: f64| Frame { o: f.o + f.y * h, x: f.x, y: -f.z, z: f.y };
    match s.shape {
        Shape::Line => {
            let d = s.b - s.a;
            if d.x.abs() <= EXACT {
                let r = 0.5 * (s.a.x + s.b.x);
                return Ok((Surface::Cylinder { f: at(s.a.y), r }, d.y > 0.0));
            }
            if d.y.abs() <= EXACT {
                // Outwards is to the right of the segment.
                let g = at(0.5 * (s.a.y + s.b.y));
                return Ok((Surface::Plane(if d.x < 0.0 { g } else { g.flipped() }), true));
            }
            // An end on the axis is the apex, and then the best place to start.
            let from = if s.b.x < s.a.x { s.b } else { s.a };
            let g = at(from.y);
            let l = d.norm();
            Ok((
                Surface::Cone {
                    f: if d.x * d.y > 0.0 { g } else { g.flipped() },
                    r: from.x,
                    sin: d.x.abs() / l,
                    cos: d.y.abs() / l,
                },
                d.y > 0.0,
            ))
        }
        Shape::Arc { c, r, sweep } => {
            if c.x.abs() <= EXACT {
                Ok((Surface::Sphere { f: at(c.y), r }, sweep > 0.0))
            } else if s.is_ring() || s.a.x > 0.0 && s.b.x > 0.0 {
                // The major radius is negative for the bulging side of a
                // barrel, whose arc has its centre beyond the axis.
                Ok((Surface::Torus { f: at(c.y), major: c.x, minor: r }, sweep > 0.0))
            } else {
                // A torus that meets its axis has a point or a dimple there.
                spun(s, f)
            }
        }
        Shape::Ellipse { .. } | Shape::Spline(_) => spun(s, f),
    }
}

/// Any segment turned about the axis, as a free-form surface that goes all the
/// way round. An end on the axis makes a pole.
fn spun(s: &Segment, f: &Frame) -> Result<Wall, SweepError> {
    let c = spline::lifted(s, &Cut::square(*f));
    let made = NurbsSurface::revolve(&c, f.o, f.y, 0.0, TAU).map_err(|_| SweepError::BadAxis)?;
    Ok((Surface::exact_nurbs(&made).map_err(SweepError::Surface)?, true))
}

/// A segment on `f` that moves along `f.z` and to its own left by `lean` for
/// every unit of height, so that lines become slanted planes and arcs cones.
pub(super) fn drafted(s: &Segment, f: &Frame, lean: f64) -> Result<Wall, SweepError> {
    let at = |p: super::Vec2| f.o + f.x * p.x + f.y * p.y;
    let l = (1.0 + lean * lean).sqrt();
    match s.shape {
        Shape::Line => {
            let d = (s.b - s.a) / norm2(s.b - s.a).sqrt();
            let left = perp(d);
            let n = f.z * (lean / l) - (f.x * left.x + f.y * left.y) / l;
            let x = f.x * d.x + f.y * d.y;
            Ok((Surface::Plane(Frame::from_zx(at(s.a), n, x)), true))
        }
        Shape::Arc { c, r, sweep } => {
            // The centre of a counter-clockwise arc is to its left.
            let grows = (lean < 0.0) == (sweep > 0.0);
            let g = f.at(at(c));
            let f = if grows { g } else { g.flipped() };
            Ok((Surface::Cone { f, r, sin: lean.abs() / l, cos: 1.0 / l }, sweep > 0.0))
        }
        Shape::Ellipse { .. } | Shape::Spline(_) => {
            Err(SweepError::Unsupported(Unsupported::CurveDrafted, s.id))
        }
    }
}

/// Where a control point is.
pub(super) fn point(h: &Hom) -> Point {
    Vec3::new(h[0], h[1], h[2]) / h[3]
}

/// The wall of straight lines between two rows as one of the simple surfaces, if
/// it is one. The rows belong to these segments on cuts square to the sweep, or to
/// a point.
pub(super) fn between(
    ends: [Option<(&Cut, &Segment)>; 2],
    apex: [Option<Point>; 2],
    rows: [&Vec<Hom>; 2],
) -> Option<Result<Wall, SweepError>> {
    if let Some(w) = flat(&rows) {
        return Some(Ok(w));
    }
    let round = |(cut, s): (&Cut, &Segment)| match s.shape {
        Shape::Arc { c, r, sweep } => Some((cut.at(c), r, sweep, cut.dir(s.a - c))),
        _ => None,
    };
    // Centre and radius at both ends, with the axis of the first.
    let (axis, c, r, sweep) = match ends {
        [Some(a), Some(b)] => {
            let moved =
                |(p, q): (&Hom, &Hom)| ((p[3] - q[3]).abs() <= 1e-14).then(|| point(q) - point(p));
            let step = moved((&rows[0][0], &rows[1][0])).unwrap_or(Vec3::ZERO);
            let all = || rows[0].iter().zip(rows[1]).map(moved);
            if step != Vec3::ZERO && all().all(|d| d.is_some_and(|d| (d - step).norm() <= EXACT)) {
                let (dir, l) = (step.unit(), step.norm());
                return Some(extruded(a.1, &a.0.f, dir, (0.0, l)));
            }
            let ((c, r, sweep, d), (o, q, turn, e)) = (round(a)?, round(b)?);
            let same = (sweep - turn).abs() * r.max(q) <= EXACT
                && a.0.f.z.cross(b.0.f.z).norm() * r.max(q) <= EXACT
                && (a.1.is_ring() || (d * (q / r) - e).norm() <= EXACT);
            if !same {
                return None;
            }
            (a.0.f.z, [c, o], [r, q], sweep)
        }
        [Some(a), None] => {
            let (c, r, sweep, _) = round(a)?;
            (a.0.f.z, [c, apex[1]?], [r, 0.0], sweep)
        }
        [None, Some(b)] => {
            let (c, r, sweep, _) = round(b)?;
            (b.0.f.z, [apex[0]?, c], [0.0, r], sweep)
        }
        [None, None] => return None,
    };
    let step = c[1] - c[0];
    if step.reject(axis).norm() > EXACT {
        return None;
    }
    let (h, grow) = (step.dot(axis), r[1] - r[0]);
    let x = ends.iter().flatten().next().map(|s| s.0.f.x)?;
    if grow.abs() <= EXACT {
        let f = Frame::from_zx(c[0], axis, x);
        return Some(Ok((Surface::Cylinder { f, r: r[0] }, sweep > 0.0)));
    }
    // From the narrow end, with the axis towards the wide one.
    let l = hypot(h, grow);
    let (o, r, z) = if grow > 0.0 { (c[0], r[0], axis) } else { (c[1], r[1], -axis) };
    let f = Frame::from_zx(o, z, x);
    Some(Ok((Surface::Cone { f, r, sin: grow.abs() / l, cos: h / l }, sweep > 0.0)))
}

/// The plane that all rows lie in, if there is one.
pub(super) fn flat<R: AsRef<[Hom]>>(rows: &[R]) -> Option<Wall> {
    let n = rows[0].as_ref().len() - 1;
    let ends = |r: &R| [0, n].map(|i| point(&r.as_ref()[i]));
    // Twice the area between the ends of the rows. One of them may be a point,
    // and a wall that closes comes back to the first.
    let z = rows.windows(2).fold(Vec3::ZERO, |sum, w| {
        let ([a, b], [c, d]) = (ends(&w[0]), ends(&w[1]));
        sum + (d - a).cross(c - b)
    });
    let z = z.try_unit()?;
    let ([a, b], [c, d]) = (ends(&rows[0]), ends(&rows[rows.len() - 1]));
    let (from, x) = if b.dist2(a) >= d.dist2(c) { (a, b - a) } else { (c, d - c) };
    let on = |h: &Hom| (point(h) - from).dot(z).abs() <= EXACT;
    if !rows.iter().all(|r| r.as_ref().iter().all(on)) {
        return None;
    }
    Some((Surface::Plane(Frame::from_zx(from + x * 0.5, z, x)), true))
}

/// A wall as a free-form surface. The solid is to the left of the segments and
/// the rows go up, so its natural normal points out.
pub(super) fn free(
    like: &NurbsCurve,
    (degree, knots): (usize, Vec<f64>),
    rows: &[Vec<Hom>],
) -> Result<Wall, SweepError> {
    let s = NurbsSurface::from_homogeneous(
        like.degree(),
        degree,
        like.knots().to_vec(),
        knots,
        rows.concat(),
    );
    let s = s.map_err(|_| SweepError::Surface(FreeError::Folded))?;
    Ok((Surface::exact_nurbs(&s).map_err(SweepError::Surface)?, true))
}
