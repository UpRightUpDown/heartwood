//! How the surface of a face changes during an edit.
//!
//! Every edit is a family of surfaces over `s` from 0, the body as it is, to 1,
//! the body as asked for. Most edits only ever look at `s = 1`. The values in
//! between matter when an edge or a face shrinks away: they tell which one goes
//! first.

use crate::geom::Surface;
use crate::math::{Frame, Point, Transform, Vec3, atan2, sin_cos};
use crate::topo::Face;

/// A radius below this counts as nothing.
const THIN: f64 = 10.0 * crate::TOL;

#[derive(Clone, Debug)]
pub(super) enum Change {
    Still,
    /// Moves along its outward normal.
    Offset(f64),
    Move(Motion),
    /// Taper of a face that goes round the pull direction: a cone about `f`
    /// that keeps its radius at the origin of `f`. The angles are half angles,
    /// positive when it opens along `f.z`.
    Taper {
        f: Frame,
        r: f64,
        from: f64,
        to: f64,
    },
    /// Any other surface. `near` is a point of the old face.
    Become {
        to: Surface,
        near: Point,
    },
}

/// A rigid motion that can be stopped on the way.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Motion {
    pub t: Transform,
    axis: Vec3,
    angle: f64,
}

impl Motion {
    /// `None` when the transform scales or mirrors.
    pub fn new(t: &Transform) -> Option<Motion> {
        if (t.scale - 1.0).abs() > 1e-12 || t.is_mirror() {
            return None;
        }
        let [x, y, z] = t.cols;
        // Twice the sine of the angle times the axis.
        let w = Vec3::new(y.z - z.y, z.x - x.z, x.y - y.x);
        let cos2 = x.x + y.y + z.z - 1.0;
        let angle = atan2(w.norm(), cos2);
        let axis = match w.try_unit() {
            Some(a) if w.norm() > 1e-9 => a,
            _ if cos2 > 0.0 => Vec3::Z,
            // Half a turn: the sum of a direction and its image is on the axis.
            _ => [Vec3::X + x, Vec3::Y + y, Vec3::Z + z]
                .into_iter()
                .max_by(|a, b| a.norm2().total_cmp(&b.norm2()))
                .unwrap()
                .unit(),
        };
        let angle = if angle < 1e-15 { 0.0 } else { angle };
        Some(Motion { t: *t, axis, angle })
    }

    /// The motion up to `s`: a screw about the axis of the whole one.
    pub fn at(&self, s: f64) -> Transform {
        if s == 1.0 {
            return self.t;
        }
        let t = self.t.t;
        if self.angle == 0.0 {
            return Transform { t: t * s, ..Transform::IDENTITY };
        }
        let rotate = |angle: f64| Transform::rotate(Vec3::ZERO, self.axis, angle);
        // Along the axis it climbs evenly. Square to it the origin runs on an arc,
        // and the chord up to `s` follows from the whole chord. This way the axis
        // need not be known, which for a small angle can be very far away.
        let up = self.axis * self.axis.dot(t);
        let half = 0.5 * self.angle;
        let chord = rotate(half * (s - 1.0)).dir(t - up) * (sin_cos(half * s).0 / sin_cos(half).0);
        Transform { t: up * s + chord, ..rotate(self.angle * s) }
    }
}

impl Change {
    pub fn is_still(&self) -> bool {
        matches!(self, Change::Still)
    }

    /// The angle by which the surface turns or opens on the way. Zero when it only
    /// shifts, and more than is needed when the angle is not known.
    pub fn turns(&self) -> f64 {
        match self {
            Change::Still | Change::Offset(_) => 0.0,
            Change::Move(m) => m.angle,
            Change::Taper { from, to, .. } => (to - from).abs(),
            Change::Become { .. } => 1.0,
        }
    }

    /// Whether a surface has no way to the new one and changes at once at the end.
    pub fn jumps(&self, old: &Surface) -> bool {
        let Change::Become { to, .. } = self else { return false };
        match (old, to) {
            (Surface::Cone { f, .. }, Surface::Cone { f: g, .. }) => f.z.dot(g.z) <= 0.0,
            _ => std::mem::discriminant(old) != std::mem::discriminant(to),
        }
    }

    /// Two faces that change alike keep everything between them as it is.
    pub fn same_motion(&self, o: &Change) -> Option<&Motion> {
        match (self, o) {
            (Change::Move(a), Change::Move(b)) if a.t == b.t => Some(a),
            _ => None,
        }
    }

    /// The motion between two places of the edit, when the surface moves as a whole.
    pub fn way(&self, from: f64, to: f64) -> Option<Transform> {
        match self {
            Change::Move(m) => Some(m.at(to).after(&m.at(from).inverse())),
            _ => None,
        }
    }

    /// The surface at `s`, or `None` when it has shrunk to nothing.
    pub fn surface(&self, face: &Face, s: f64) -> Option<Surface> {
        match self {
            Change::Still => Some(face.surface.clone()),
            Change::Offset(d) => offset_surface(&face.surface, face.sense, d * s),
            Change::Move(m) => Some(face.surface.transformed(&m.at(s)).0),
            Change::Taper { f, r, from, to } => Some(round_wall(f, *r, from + (to - from) * s)),
            Change::Become { to, near } => between(&face.surface, to, *near, s),
        }
    }

    /// Roughly how far points of the face can move, if it is `size` large and
    /// lies around `p`.
    pub fn reach(&self, p: Point, size: f64) -> f64 {
        match self {
            Change::Still => 0.0,
            Change::Offset(d) => d.abs(),
            Change::Move(m) => m.t.point(p).dist(p) + m.angle * size,
            Change::Taper { from, to, .. } => (to - from).abs() * size,
            Change::Become { .. } => size,
        }
    }
}

/// A cone or cylinder with radius `r` at the origin of `f`.
pub(super) fn round_wall(f: &Frame, r: f64, half_angle: f64) -> Surface {
    if half_angle.abs() < 1e-12 {
        Surface::Cylinder { f: *f, r }
    } else {
        Surface::cone(*f, r, half_angle)
    }
}

/// Whether the axes of a frame are square to each other, of length one and right
/// handed. Everything else takes this for granted.
pub(super) fn is_frame(f: &Frame) -> bool {
    let near = |a: Vec3, b: Vec3| (a - b).norm() < 1e-9;
    f.o.is_finite()
        && [f.x, f.y, f.z].iter().all(|a| (a.norm() - 1.0).abs() < 1e-9)
        && near(f.x.cross(f.y), f.z)
}

/// Whether a surface from outside of the kernel is one that it can work with.
pub(super) fn is_sound(s: &Surface) -> bool {
    let size = |r: f64| r > 0.0 && r.is_finite();
    is_frame(s.frame())
        && match s {
            Surface::Plane(_) => true,
            Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => size(*r),
            Surface::Torus { major, minor, .. } => size(*major) && size(*minor),
            // Its poles were checked when it was made.
            Surface::Nurbs(_) => true,
            Surface::Cone { r, sin, cos, .. } => {
                r.is_finite() && *cos > 0.0 && (sin * sin + cos * cos - 1.0).abs() < 1e-9
            }
        }
}

/// The surface at distance `d` on the outer side of a face. Every analytic
/// surface keeps its kind. `None` when nothing is left of it, and for free-form
/// surfaces, which have no exact offset.
pub fn offset_surface(s: &Surface, sense: bool, d: f64) -> Option<Surface> {
    let d = if sense { d } else { -d };
    let out = match s {
        Surface::Plane(f) => Surface::Plane(f.at(f.o + f.z * d)),
        Surface::Cylinder { f, r } => Surface::Cylinder { f: *f, r: r + d },
        Surface::Sphere { f, r } => Surface::Sphere { f: *f, r: r + d },
        Surface::Torus { f, major, minor } => {
            Surface::Torus { f: *f, major: *major, minor: minor + d }
        }
        Surface::Cone { f, r, sin, cos } => {
            Surface::Cone { f: *f, r: r + d / cos, sin: *sin, cos: *cos }
        }
        // The offset of a free-form surface is not a surface of the same kind.
        Surface::Nurbs(_) => return None,
    };
    let left = match &out {
        Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => *r,
        Surface::Torus { minor, .. } => *minor,
        _ => return Some(out),
    };
    (left > THIN).then_some(out)
}

/// A surface on the way from `a` to `b`, seen from the point `c`. Surfaces of
/// different kinds change at once at the end.
fn between(a: &Surface, b: &Surface, c: Point, s: f64) -> Option<Surface> {
    if s >= 1.0 {
        return Some(b.clone());
    }
    let mix = |x: f64, y: f64| x + (y - x) * s;
    // Turns `a.z` towards `b.z`, about the point of the axis that is closest
    // to `c`.
    let frame = |f: &Frame, g: &Frame, on_axis: bool| {
        let z1 = if f.z.dot(g.z) < 0.0 { -g.z } else { g.z };
        let turn = f.z.cross(z1);
        let r = match turn.try_unit() {
            Some(k) if turn.norm() > 1e-14 => Transform::rotate(Vec3::ZERO, k, f.z.angle(z1) * s),
            _ => Transform::IDENTITY,
        };
        let foot = |f: &Frame| if on_axis { f.o + f.z * (c - f.o).dot(f.z) } else { f.o };
        Frame { o: foot(f).lerp(foot(g), s), x: r.dir(f.x), y: r.dir(f.y), z: r.dir(f.z) }
    };
    Some(match (a, b) {
        (Surface::Plane(f), Surface::Plane(g)) => {
            let t = frame(f, g, false);
            let foot = |f: &Frame| c - f.z * (c - f.o).dot(f.z);
            Surface::Plane(t.at(foot(f).lerp(foot(g), s)))
        }
        (Surface::Cylinder { f, r }, Surface::Cylinder { f: g, r: q }) => {
            Surface::Cylinder { f: frame(f, g, true), r: mix(*r, *q) }
        }
        (Surface::Sphere { f, r }, Surface::Sphere { f: g, r: q }) => {
            Surface::Sphere { f: f.at(f.o.lerp(g.o, s)), r: mix(*r, *q) }
        }
        (Surface::Torus { f, major, minor }, Surface::Torus { f: g, major: m2, minor: n2 }) => {
            Surface::Torus {
                f: frame(f, g, false),
                major: mix(*major, *m2),
                minor: mix(*minor, *n2),
            }
        }
        (Surface::Cone { f, r, sin, cos }, Surface::Cone { f: g, r: q, sin: s2, cos: c2 })
            if f.z.dot(g.z) > 0.0 =>
        {
            let at = |f: &Frame, r: f64, sin: f64, cos: f64| {
                let h = (c - f.o).dot(f.z);
                r + h * sin / cos
            };
            let (r1, r2) = (at(f, *r, *sin, *cos), at(g, *q, *s2, *c2));
            let (sn, cs) = sin_cos(mix(atan2(*sin, *cos), atan2(*s2, *c2)));
            Surface::Cone { f: frame(f, g, true), r: mix(r1, r2), sin: sn, cos: cs }
        }
        _ => a.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec::vec3;

    /// A motion turns about its own axis all the way, wherever that is, and
    /// climbs along it evenly.
    #[test]
    fn a_motion_keeps_to_its_axis() {
        let z = vec3(0.3, -0.7, 0.55).unit();
        for o in [Vec3::ZERO, vec3(310.0, -45.0, 80.0)] {
            for angle in [0.0, 1e-9, 1e-4, 0.17, 2.0, 3.1] {
                let turn = Transform::rotate(o, z, angle);
                let m = Motion::new(&Transform::translate(z * 3.0).after(&turn)).unwrap();
                for s in [0.0, 0.1, 0.5, 0.93, 1.0] {
                    let at = m.at(s);
                    let up = z * (3.0 * s);
                    let miss = at.point(o).dist(o + up);
                    assert!(miss < 1e-9, "angle {angle}, {s}: the axis is {miss} away");
                    let p = o + vec3(4.0, 1.0, -2.0);
                    let want = Transform::rotate(o, z, angle * s).point(p) + up;
                    assert!(at.point(p).dist(want) < 1e-9, "angle {angle}, {s}");
                }
            }
        }
    }
}
