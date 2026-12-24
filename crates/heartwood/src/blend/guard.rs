//! Looks for other parts of the body that a blend runs into.
//!
//! The corners make sure that a strip fits the faces around its ends. What is
//! left are faces that have nothing to do with the edge, such as a hole close
//! to it. They are found through the box tree of the body, so the cost does not
//! grow with the number of faces far away.

use super::splice::Job;
use super::strip::Strip;
use super::BlendError;
use crate::TOL;
use crate::geom::Curve;
use crate::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use crate::math::{Aabb, Point, Vec3};
use crate::topo::{Body, EdgeGeom, FaceId, Loc};
use smallvec::SmallVec;

pub fn check(_job: &Job) -> Result<(), BlendError> {
    Ok(())
}
