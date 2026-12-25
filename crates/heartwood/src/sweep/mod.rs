//! Solids swept out by flat profiles: extruded, turned about an axis, or moved
//! along a path.
//!
//! A [`Profile`] is drawn in the plane of a frame and checked once. Every sweep
//! then writes its faces, edges and corners straight into a body, in time
//! proportional to the size of the profile.
//!
//! All faces are exact. A line and an arc sweep out planes, cylinders, cones,
//! spheres and tori in the motions offered here, and where they would not, the
//! sweep is refused with [`Unsupported`]. The module `carrier` makes that choice.
//!
//! The results are as plain as those of booleans: no seams, one face for
//! neighbours on one surface, and an edge wherever two different surfaces meet,
//! even when they meet smoothly.

mod carrier;
mod contact;
mod corner;
mod draw;
mod extrude;
mod patch;
mod path;
mod pipe;
mod profile;
mod revolve;
mod section;
#[cfg(test)]
mod tests;

use crate::geom::FreeError;
use crate::math::Vec2;
use crate::math::vec::vec2;
use std::fmt;

pub use corner::{Corner, corner, corner_radius};
pub use draw::{Draw, Turn};
pub use extrude::{extrude, extrude_between, extrude_drafted, extrude_symmetric};
pub use patch::extrude_surface;
pub use path::{Path, PathError};
pub use pipe::pipe;
pub use profile::{Profile, ProfileError, Segment, SegmentId, Shape};
pub use revolve::revolve;

/// Sweeps whose exact faces are none of the surfaces the kernel has so far.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unsupported {
    /// An ellipse pushed straight, or a circle at a slant. An ellipse at the
    /// slant that makes the wall a round cylinder is fine.
    EllipticCylinder,
    /// An ellipse turned about an axis.
    EllipseTurned,
    /// An ellipse with draft.
    EllipseDrafted,
    /// An arc with an end on the axis and its centre away from it. Its surface
    /// has a point or a dimple there.
    SpindleTorus,
    /// A free-form surface that closes on itself or has a side drawn together to
    /// a point, pushed straight.
    ClosedSurface,
}

/// Why a sweep was refused.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SweepError {
    Unsupported(Unsupported, SegmentId),
    /// The vector or height of an extrusion does not leave the profile's plane,
    /// or not everywhere on the same side of a surface.
    Flat,
    /// The motion may leave a surface everywhere on one side, but it runs so
    /// close along it somewhere that this could not be proved.
    NotProved,
    /// The draft angle is not between -90 and 90 degrees.
    BadDraft,
    /// With this draft the segment shrinks to nothing or runs into another one
    /// before the full height is reached.
    Collapses(SegmentId),
    /// The turning angle is zero, more than a full turn, or not a number.
    BadAngle,
    /// The axis has no direction or does not lie in the plane of the profile.
    BadAxis,
    /// The segment lies on both sides of the axis.
    CrossesAxis(SegmentId),
    /// The segment is curved and touches the axis between its ends. The body
    /// would touch itself at that point.
    TouchesAxis(SegmentId),
    /// The turn is so small that the segment would sweep out nothing, or almost
    /// a full turn so that its ends would touch.
    TooThin(SegmentId),
    /// The surface cannot carry a face.
    Surface(FreeError),
    /// The path itself is at fault.
    Path(PathError),
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Unsupported::EllipticCylinder => "its wall would be a cylinder that is not round",
            Unsupported::EllipseTurned => "an ellipse cannot be turned about an axis yet",
            Unsupported::EllipseDrafted => "an ellipse cannot be drafted yet",
            Unsupported::ClosedSurface => "the surface closes on itself or has a pole",
            Unsupported::SpindleTorus => "it meets the axis at an angle, where its surface would have a point or a dimple",
        })
    }
}

impl fmt::Display for SweepError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            SweepError::Unsupported(why, s) => write!(f, "{s} is not supported: {why}"),
            SweepError::Flat => write!(f, "the extrusion does not leave the plane of the profile"),
            SweepError::NotProved => write!(
                f,
                "could not prove that the extrusion leaves the surface everywhere on one side, \
                 try a direction closer to its normals"
            ),
            SweepError::BadDraft => write!(f, "the draft angle is not between -90 and 90 degrees"),
            SweepError::Collapses(s) => write!(f, "the draft uses up {s} below the full height"),
            SweepError::BadAngle => write!(f, "the angle is not between zero and a full turn"),
            SweepError::BadAxis => write!(f, "the axis does not lie in the plane of the profile"),
            SweepError::CrossesAxis(s) => write!(f, "{s} is on the other side of the axis"),
            SweepError::TouchesAxis(s) => {
                write!(f, "{s} is an arc that touches the axis between its ends")
            }
            SweepError::TooThin(s) => write!(f, "the ends of the sweep are too close at {s}"),
            SweepError::Path(e) => write!(f, "{e}"),
            SweepError::Surface(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for SweepError {}

impl From<PathError> for SweepError {
    fn from(e: PathError) -> SweepError {
        SweepError::Path(e)
    }
}

impl From<(f64, f64)> for Vec2 {
    fn from((x, y): (f64, f64)) -> Vec2 {
        vec2(x, y)
    }
}
