//! How solids lie relative to each other: how far apart they are, whether they
//! clash, and what a plane cuts out of them.
//!
//! [`distance`] finds the least distance between two solids, with the places it is
//! measured between. [`closer_than`] and [`clash`] answer the simpler questions and
//! stop at the first proof. A [`Group`] does the same for many solids at once.
//!
//! The least distance is found among all places where it can be, instead of by going
//! downhill from a few. Pairs of planes, spheres, cylinders, cones, tori, lines and
//! circles have formulas or polynomials that give all these places. All other pairs
//! are cut into pieces until each piece is either farther away than the best place so
//! far or has a single least distance. Such a piece is judged by a polynomial that is
//! compared with the shape at a few places. This is no proof in the strict sense, and
//! distances from free-form shapes are good to about 1e-8.
//!
//! Solids that come closer than [`TOL`](crate::TOL) touch, and their distance is
//! zero. They overlap when some of the space inside one lies inside the other, by
//! more than that tolerance. A solid that lies within another one overlaps it, also
//! when their boundaries do not meet.

mod critical;
mod decide;
mod free;
mod group;
mod search;
mod section;
mod smooth;

use crate::boolean::BooleanError;
use crate::math::Point;
use crate::query::Entity;
use crate::sweep::ProfileError;
use crate::topo::{Body, FaceId};
use std::fmt;

pub(crate) use search::part as free_part;

pub use decide::{clash, closer_than, distance};
pub use group::{Clashes, Close, Group, Nearest};
pub use section::{Outline, Parts, Section, SectionCurve, section, split};

/// Why a question about solids was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum RelateError {
    /// A body has no faces, so it is nowhere.
    Empty,
    /// A body reaches farther than [`REACH`](crate::REACH) from the origin, or its
    /// size is not a number.
    TooFar,
    /// A body is not [closed](Body::is_closed).
    NotSolid,
    /// A coordinate or length is infinite or not a number, or a clearance is
    /// negative.
    BadNumber,
    /// A plane has no normal.
    NoNormal,
    /// The solids meet, and it could not be worked out whether they overlap.
    Unclear(BooleanError),
    /// The cut of a plane through a solid could not be worked out.
    Cut(BooleanError),
    /// This curve of a section, on this face, is none that a profile can hold.
    Curve(FaceId),
    /// The outlines of a section do not make a profile.
    Profile(ProfileError),
    /// The search gave up. Two free-form shapes run so close to side by side that
    /// their distance could not be settled, or it is not known where they meet.
    Unsettled,
}

impl fmt::Display for RelateError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            RelateError::Empty => write!(f, "a body has no faces"),
            RelateError::TooFar => {
                write!(f, "a body reaches farther than {:e} from the origin", crate::REACH)
            }
            RelateError::NotSolid => write!(f, "a body is not closed: a face is missing"),
            RelateError::BadNumber => {
                write!(f, "a number is infinite, not a number, or negative where it must not be")
            }
            RelateError::NoNormal => write!(f, "the plane has no normal"),
            RelateError::Cut(e) => write!(f, "the plane could not cut the solid: {e}"),
            RelateError::Curve(id) => write!(
                f,
                "the curve on face {} is neither a line nor an arc of a circle or ellipse",
                id.0
            ),
            RelateError::Profile(e) => write!(f, "the section is not a profile: {e}"),
            RelateError::Unclear(e) => {
                write!(f, "the solids meet, but it is not clear whether they overlap: {e}")
            }
            RelateError::Unsettled => {
                write!(f, "the distance between the two solids could not be settled")
            }
        }
    }
}
impl std::error::Error for RelateError {}

/// How two solids lie relative to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Clash {
    Apart,
    /// They come within the tolerance of each other, and share no space.
    Touch,
    /// They share space.
    Overlap,
}

/// The least distance between two solids.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distance {
    /// Zero when the solids touch or overlap.
    pub dist: f64,
    /// A point of each solid at this distance from the other. Where several pairs of
    /// places are equally close, it is one of them.
    pub p: [Point; 2],
    /// What the points are on. `None` for a point inside its solid, which happens
    /// only when the solids overlap.
    pub on: [Option<Entity>; 2],
    pub clash: Clash,
}

impl Distance {
    /// The same with the two solids exchanged.
    pub fn swapped(self) -> Distance {
        let ([p, q], [a, b]) = (self.p, self.on);
        Distance { p: [q, p], on: [b, a], ..self }
    }
}

/// Refuses bodies that have no place or no inside.
fn check(b: &Body) -> Result<(), RelateError> {
    if b.is_empty() {
        return Err(RelateError::Empty);
    }
    // Also false when it is not a number.
    if !(b.bbox().max_abs() <= crate::REACH) {
        return Err(RelateError::TooFar);
    }
    if b.is_closed() { Ok(()) } else { Err(RelateError::NotSolid) }
}
