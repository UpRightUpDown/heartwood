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
    Taper { f: Frame, r: f64, from: f64, to: f64 },
    /// Any other surface. `near` is a point of the old face.
    Become { to: Surface, near: Point },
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

    pub fn at(&self, s: f64) -> Transform {
        if s == 1.0 {
            return self.t;
        }
        let r = if self.angle == 0.0 {
            Transform::IDENTITY
        } else {
            Transform::rotate(Vec3::ZERO, self.axis, self.angle * s)
        };
        Transform { t: self.t.t * s, ..r }
    }
}

impl Change {
    pub fn is_still(&self) -> bool {
        matches!(self, Change::Still)
    }

    /// Whether planes move at constant speed, without turning.
    pub fn is_linear(&self) -> bool {
        match self {
            Change::Still | Change::Offset(_) => true,
            Change::Move(m) => m.angle == 0.0,
            _ => false,
        }
    }

    /// Two faces that change alike keep everything between them as it is.
    pub fn same_motion(&self, o: &Change) -> Option<&Motion> {
        match (self, o) {
            (Change::Move(a), Change::Move(b)) if a.t == b.t => Some(a),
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

    /// Where the surface shrinks to nothing, if it does.
    pub fn end(&self, face: &Face) -> Option<f64> {
        let Change::Offset(d) = self else { return None };
        let r = match &face.surface {
            Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => *r,
            Surface::Torus { minor, .. } => *minor,
            _ => return None,
        };
        let d = if face.sense { *d } else { -*d };
        (r + d <= THIN).then(|| (-r / d).clamp(0.0, 1.0))
    }

    /// Roughly how far points of the face can move.
    pub fn reach(&self, size: f64) -> f64 {
        match self {
            Change::Still => 0.0,
            Change::Offset(d) => d.abs(),
            Change::Move(m) => m.t.t.norm() + m.angle * size,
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

/// The surface at distance `d` on the outer side of a face. Every analytic
/// surface keeps its kind. `None` when nothing is left of it.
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
            Some(k) if turn.norm() > 1e-14 => {
                Transform::rotate(Vec3::ZERO, k, f.z.angle(z1) * s)
            }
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
        (
            Surface::Torus { f, major, minor },
            Surface::Torus { f: g, major: m2, minor: n2 },
        ) => Surface::Torus {
            f: frame(f, g, false),
            major: mix(*major, *m2),
            minor: mix(*minor, *n2),
        },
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
