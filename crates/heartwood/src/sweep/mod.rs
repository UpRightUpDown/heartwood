//! Solids swept out by flat profiles: extruded, turned about an axis, moved along
//! a path or a helix, or drawn from one to the next.
//!
//! A [`Profile`] is drawn in the plane of a frame and checked once. Every sweep
//! then writes its faces, edges and corners straight into a body, in time
//! proportional to the size of the profile.
//!
//! The faces of extrusions, turns, and pipes along lines and arcs are exact. A line
//! and an arc sweep out planes, cylinders, cones, spheres and tori in most of these
//! motions, and where they do not, and for all other curves, the face is a rational
//! surface that is exact as well. The module `carrier` makes that choice. Only lines
//! and arcs can be drafted so far.
//!
//! No rational surface follows a section along a free-form curve or a helix. The
//! module `motion` replaces that motion by one of degree seven, in as many pieces as
//! it takes to stay within a tolerance. For each piece the bound holds at every point
//! of its walls and not only at samples. The default is a hundredth of
//! [`TOL`](crate::TOL). What it covers is said at [`PipeOptions::tolerance`].
//!
//! A [`Loft`] passes exactly through its sections, and its walls are lines or cubic
//! splines from one to the next.
//!
//! A sweep or a loft that would run into itself is refused. The module `onward` shows
//! that a section moves away from where it was, which settles most of a sweep at
//! once. The module `apart` proves for single walls that they stay clear of each
//! other, and what it cannot prove counts as a contact.
//!
//! The results are as plain as those of booleans: no seams, one face for
//! neighbours on one surface, and an edge wherever two different surfaces meet,
//! even when they meet smoothly.

mod align;
mod apart;
mod bern;
mod carrier;
mod clash;
mod coil;
mod contact;
mod draw;
mod extrude;
mod grid;
mod loft;
mod motion;
mod onward;
mod overlap;
mod patch;
mod path;
mod pipe;
mod profile;
pub(crate) mod rate;
mod revolve;
mod section;
mod spline;
mod strip;
#[cfg(test)]
mod tests;
mod tube;

use crate::geom::FreeError;
use crate::math::Vec2;
use crate::math::vec::vec2;
use std::fmt;

pub use coil::{Helix, coil, coil_with};
pub use draw::{Draw, Turn};
pub use extrude::{extrude, extrude_between, extrude_drafted, extrude_symmetric};
pub use loft::{Loft, LoftError};
pub use motion::Turning;
pub use patch::extrude_surface;
pub use path::{Path, PathError};
pub use pipe::{PipeOptions, pipe, pipe_with};
pub use profile::{Profile, ProfileError, Segment, SegmentId, Shape};
pub use revolve::revolve;

/// Sweeps that the kernel cannot make so far.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unsupported {
    /// An ellipse or a free-form curve with draft.
    CurveDrafted,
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
    /// The segment touches the axis between its ends, or leaves it without an
    /// angle, so that the solid would have no thickness there.
    TouchesAxis(SegmentId),
    /// The turn is so small that the segment would sweep out nothing, or almost
    /// a full turn so that its ends would touch.
    TooThin(SegmentId),
    /// The surface cannot carry a face.
    Surface(FreeError),
    /// The path itself is at fault.
    Path(PathError),
    /// There is no loft through the sections.
    Loft(LoftError),
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Unsupported::CurveDrafted => "only lines and circular arcs can be drafted so far",
            Unsupported::ClosedSurface => "the surface closes on itself or has a pole",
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
                write!(f, "{s} touches the axis other than with an end at an angle")
            }
            SweepError::TooThin(s) => write!(f, "the ends of the sweep are too close at {s}"),
            SweepError::Path(e) => write!(f, "{e}"),
            SweepError::Loft(e) => write!(f, "{e}"),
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
