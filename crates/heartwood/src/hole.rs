//! Holes as drawings give them: a diameter, a depth, and room for the head of a screw.
//!
//! ```
//! use heartwood::hole::{Head, Hole};
//! use heartwood::math::{Frame, Vec3, vec::vec3};
//! use heartwood::primitives::block;
//!
//! let plate = block(&Frame::WORLD, vec3(40.0, 20.0, 10.0));
//! let screw = Hole { radius: 2.75, depth: None, head: Some(Head::Counterbore { radius: 5.0, depth: 5.0 }) };
//! // The frame stands on the top of the plate and looks out of it.
//! let part = screw.drill(&plate, &[Frame::WORLD.at(vec3(10.0, 10.0, 10.0))])?;
//! assert_eq!(part.face_count(), 9);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use crate::TOL;
use crate::boolean::{BooleanError, subtract_all};
use crate::math::{Frame, sin_cos};
use crate::primitives::cylinder;
use crate::sweep::{Profile, SweepError, revolve};
use crate::topo::Body;
use std::f64::consts::{PI, TAU};
use std::fmt;

/// The room for the head of a screw at the start of a hole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Head {
    /// A wider cylinder with a flat floor.
    Counterbore { radius: f64, depth: f64 },
    /// A cone. `angle` is the whole angle at its tip, such as a quarter turn for metric
    /// screws with a flat head.
    Countersink { radius: f64, angle: f64 },
}

impl Head {
    fn radius(&self) -> f64 {
        match *self {
            Head::Counterbore { radius, .. } | Head::Countersink { radius, .. } => radius,
        }
    }
}

/// A round hole. It starts at the origin of a frame and goes against its z axis, as if the
/// frame stood on the face that is drilled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub radius: f64,
    /// From the start to the flat floor. Without a depth the hole goes on to the end of the
    /// body.
    pub depth: Option<f64>,
    pub head: Option<Head>,
}

/// Why a hole cannot be made.
#[derive(Clone, Debug, PartialEq)]
pub enum HoleError {
    /// A radius or depth is not finite, or not larger than [`TOL`].
    Size(f64),
    /// The head is no wider than the hole. These are the radii of the head and the hole.
    Narrow(f64, f64),
    /// The head reaches as deep as the hole or deeper. These are the two depths.
    Deep(f64, f64),
    /// The angle of a countersink is not between zero and a half turn.
    Angle(f64),
    /// The shape of the hole could not be made.
    Sweep(SweepError),
    /// The kernel could not cut it.
    Boolean(BooleanError),
}

impl fmt::Display for HoleError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            HoleError::Size(x) => {
                write!(f, "a size of the hole is {x}, but must be larger than {TOL:e}")
            }
            HoleError::Narrow(head, hole) => write!(
                f,
                "the room for the head has the diameter {}, but must be wider than the hole \
                 with {}",
                2.0 * head,
                2.0 * hole
            ),
            HoleError::Deep(head, hole) => write!(
                f,
                "the room for the head is {head} deep, but the hole ends at the depth {hole}"
            ),
            HoleError::Angle(a) => write!(
                f,
                "the angle of the countersink is {a} radians, but must be between 0 and 3.14"
            ),
            HoleError::Sweep(e) => e.fmt(f),
            HoleError::Boolean(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for HoleError {}

impl From<SweepError> for HoleError {
    fn from(e: SweepError) -> HoleError {
        HoleError::Sweep(e)
    }
}
impl From<BooleanError> for HoleError {
    fn from(e: BooleanError) -> HoleError {
        HoleError::Boolean(e)
    }
}

impl Hole {
    /// Whether the numbers fit together, and how deep the room for the head is.
    fn check(&self) -> Result<f64, HoleError> {
        let size = |x: f64| if x > TOL && x.is_finite() { Ok(x) } else { Err(HoleError::Size(x)) };
        size(self.radius)?;
        self.depth.map(size).transpose()?;
        let Some(head) = self.head else { return Ok(0.0) };
        let wide = size(head.radius())?;
        if wide <= self.radius + TOL {
            return Err(HoleError::Narrow(wide, self.radius));
        }
        let deep = match head {
            Head::Counterbore { depth, .. } => size(depth)?,
            Head::Countersink { angle, .. } => {
                if !(angle > 0.0 && angle < PI) {
                    return Err(HoleError::Angle(angle));
                }
                let (s, c) = sin_cos(0.5 * angle);
                size((wide - self.radius) * c / s)?
            }
        };
        match self.depth {
            Some(d) if deep >= d - TOL => Err(HoleError::Deep(deep, d)),
            _ => Ok(deep),
        }
    }

    /// The body that is cut away at `at`. A hole without a depth goes past everything in
    /// `body`.
    pub fn tool(&self, body: &Body, at: &Frame) -> Result<Body, HoleError> {
        let head = self.check()?;
        let (r, wide) = (self.radius, self.head.map_or(self.radius, |h| h.radius()));
        let depth = self.depth.unwrap_or_else(|| {
            let b = body.bbox();
            let below = |p: crate::math::Point| (at.o - p).dot(at.z);
            let end = if b.is_empty() {
                0.0
            } else {
                b.corners().map(below).into_iter().fold(0.0, f64::max)
            };
            // Past the body, so that the floor of the tool lies in none of its faces.
            end.max(head) + 2.0 * wide
        });
        let Some(kind) = self.head else {
            return Ok(cylinder(&Frame::from_zx(at.o, -at.z, at.x), r, depth));
        };
        // Half of the section through the axis: x is the radius, and y goes down.
        let mut half = Profile::on(Frame::from_zx(at.o, at.y, at.x));
        half.move_to((0.0, 0.0)).line_to((wide, 0.0));
        if let Head::Counterbore { .. } = kind {
            half.line_to((wide, head));
        }
        half.line_to((r, head)).line_to((r, depth)).line_to((0.0, depth)).close();
        let half = half.build().expect("a stepped section never crosses itself");
        Ok(revolve(&half, at.o, -at.z, TAU)?)
    }

    /// One tool for each place.
    pub fn tools(&self, body: &Body, places: &[Frame]) -> Result<Vec<Body>, HoleError> {
        places.iter().map(|at| self.tool(body, at)).collect()
    }

    /// Cuts the hole at all places at once.
    pub fn drill(&self, body: &Body, places: &[Frame]) -> Result<Body, HoleError> {
        self.check()?;
        Ok(subtract_all(body, &self.tools(body, places)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::{Rng, audit_body};
    use crate::mass::volume;
    use crate::math::{Transform, Vec3, vec::vec3};
    use crate::primitives::block;
    use crate::topo::check;

    /// The volume that a hole of this depth takes away.
    fn taken(h: &Hole, depth: f64) -> f64 {
        let plain = PI * h.radius * h.radius * depth;
        plain
            + match h.head {
                None => 0.0,
                Some(Head::Counterbore { radius, depth }) => {
                    PI * (radius * radius - h.radius * h.radius) * depth
                }
                Some(Head::Countersink { radius: a, angle }) => {
                    let (s, c) = sin_cos(0.5 * angle);
                    let (r, deep) = (h.radius, (a - h.radius) * c / s);
                    PI * deep * ((a * a + a * r + r * r) / 3.0 - r * r)
                }
            }
    }

    #[test]
    fn holes_have_the_volume_of_the_formula_in_any_place() {
        let mut rng = Rng::new(17);
        let heads = [
            None,
            Some(Head::Counterbore { radius: 2.5, depth: 1.75 }),
            Some(Head::Countersink { radius: 2.5, angle: PI / 2.0 }),
            Some(Head::Countersink { radius: 2.0, angle: 1.4 }),
        ];
        let plate = block(&Frame::WORLD, vec3(30.0, 20.0, 8.0));
        for head in heads {
            for depth in [None, Some(5.0)] {
                let hole = Hole { radius: 1.25, depth, head };
                let want = 4800.0 - 3.0 * taken(&hole, depth.unwrap_or(8.0));
                for far in [None, Some(0.0), Some(1e3), Some(1e6)] {
                    let mut r = || rng.unit() - 0.5;
                    let t = match far {
                        None => Transform::IDENTITY,
                        Some(far) => Transform::translate(vec3(far * r(), far * r(), far * r()))
                            .after(&Transform::rotate(Vec3::ZERO, vec3(r(), r(), r()), 6.0 * r())),
                    };
                    let at = |x, y| {
                        Frame::from_zx(t.point(vec3(x, y, 8.0)), t.dir(Vec3::Z), t.dir(Vec3::X))
                    };
                    let mut places = vec![at(5.0, 5.0), at(15.0, 12.0), at(24.0, 6.0)];
                    let body = plate.transformed(&t);
                    for _ in 0..2 {
                        let part = hole.drill(&body, &places).unwrap();
                        check(&part, 1e-6).unwrap();
                        audit_body(&part).unwrap();
                        // Far out, the volume loses digits with the coordinates.
                        let near = 1e-9 * want * (1.0 + 1e-3 * far.unwrap_or(0.0));
                        assert!(
                            (volume(&part) - want).abs() < near,
                            "{hole:?} {far:?} {}",
                            volume(&part) - want
                        );
                        places.reverse();
                    }
                }
            }
        }
    }

    #[test]
    fn numbers_that_make_no_hole_are_refused() {
        let b = block(&Frame::WORLD, vec3(9.0, 9.0, 9.0));
        let bore = |radius, depth| Some(Head::Counterbore { radius, depth });
        let sink = |radius, angle| Some(Head::Countersink { radius, angle });
        for (radius, depth, head, words) in [
            (0.0, None, None, "larger than 1e-7"),
            (f64::NAN, None, None, "NaN"),
            (1.0, Some(-2.0), None, "is -2"),
            (1.0, None, bore(1.0, 1.0), "wider than the hole with 2"),
            (1.0, Some(3.0), bore(2.0, 3.0), "is 3 deep, but the hole ends at the depth 3"),
            (1.0, None, bore(2.0, 0.0), "larger"),
            (1.0, None, sink(2.0, 0.0), "between 0 and 3.14"),
            (1.0, None, sink(2.0, 90.0), "is 90 radians"),
            (1.0, Some(0.5), sink(2.0, PI / 2.0), "deep"),
        ] {
            let e = Hole { radius, depth, head }.drill(&b, &[Frame::WORLD]).unwrap_err();
            assert!(e.to_string().contains(words), "{e}");
        }
    }

    #[test]
    fn a_hole_that_starts_below_the_body_leaves_it_alone() {
        let b = block(&Frame::WORLD, vec3(9.0, 9.0, 9.0));
        let hole = Hole { radius: 1.0, depth: None, head: None };
        let part = hole.drill(&b, &[Frame::WORLD.at(vec3(4.0, 4.0, 0.0))]).unwrap();
        assert_eq!((part.face_count(), volume(&part)), (6, volume(&b)));
        assert!(hole.drill(&Body::new(), &[Frame::WORLD]).unwrap().is_empty());
    }
}
