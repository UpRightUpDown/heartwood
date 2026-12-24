//! The surface that a segment sweeps out.
//!
//! This is the one place that knows which motion of which segment gives which
//! surface. All else only asks for a surface and its side, so a surface kind for
//! free shapes plugs in here: where these functions return [`Unsupported`], they
//! would return that surface instead.

use super::Unsupported;
use super::profile::{EXACT, Segment, Shape, norm2, perp};
use crate::geom::Surface;
use crate::math::{Frame, Vec3};

/// Whether an arc whose centre lies beyond the axis may be turned, which gives
/// the bulging side of a barrel. The solid is exact, a torus with a negative
/// major radius, but rays and some intersections do not know such a torus yet.
/// The test for barrels does nothing as long as this is off.
pub(super) const BARRELS: bool = false;

/// A surface, and whether its natural normal points out of the solid. The solid
/// is to the left of the segment.
pub(super) type Wall = (Surface, bool);

/// A segment on `f` moved along the unit vector `dir`, which leaves on the side
/// of `f.z`.
pub(super) fn extruded(s: &Segment, f: &Frame, dir: Vec3) -> Result<Wall, Unsupported> {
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
    };
    // Seen along the motion, an ellipse can be a circle.
    let v = perp(u);
    let p = (f.x * u.x + f.y * u.y).reject(dir) * a;
    let q = (f.x * v.x + f.y * v.y).reject(dir) * b;
    let (n, m) = (p.norm(), q.norm());
    if (n - m).abs() > EXACT || p.dot(q).abs() > EXACT * n {
        return Err(Unsupported::EllipticCylinder);
    }
    Ok((Surface::Cylinder { f: Frame::from_zx(at(c), dir, p), r: 0.5 * (n + m) }, sweep > 0.0))
}

/// A segment turned about the axis `x = 0` of its own plane. The origin of `f`
/// is on the axis, `f.y` is the axis, and the segment is on the side of `f.x`.
///
/// The result does not depend on how far the segment turns, and holds for
/// either way.
pub(super) fn revolved(s: &Segment, f: &Frame) -> Result<Wall, Unsupported> {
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
            } else if c.x > r + crate::TOL
                || (BARRELS && c.x < 0.0 && s.a.x > crate::TOL && s.b.x > crate::TOL)
            {
                Ok((Surface::Torus { f: at(c.y), major: c.x, minor: r }, sweep > 0.0))
            } else {
                Err(Unsupported::SpindleTorus)
            }
        }
        Shape::Ellipse { .. } => Err(Unsupported::EllipseTurned),
    }
}

/// A segment on `f` that moves along `f.z` and to its own left by `lean` for
/// every unit of height, so that lines become slanted planes and arcs cones.
pub(super) fn drafted(s: &Segment, f: &Frame, lean: f64) -> Result<Wall, Unsupported> {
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
        Shape::Ellipse { .. } => Err(Unsupported::EllipseDrafted),
    }
}
