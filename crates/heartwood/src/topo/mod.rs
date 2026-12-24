//! Boundary representation: faces, edges and vertices.
//!
//! # Conventions
//!
//! - A face is a region of a surface, bounded by loops. Its outward normal is
//!   the natural normal of the surface when `sense` is true, the opposite when
//!   false.
//! - A loop is a closed chain of fins. A fin is one use of an edge by a face.
//!   Seen from outside the solid, the face lies to the left of every fin.
//! - An edge is a piece `[t0, t1]` of a curve, `t0 < t1`, and has exactly two
//!   fins, one in each direction. Where four faces meet along one curve there
//!   are two edges in the same place.
//! - A ring is an edge that closes on itself and has no vertex. The side of a
//!   cylinder has two rings and no seam; a whole sphere has no loops at all.
//! - Shells and lumps are not stored. They follow from the faces and edges.

pub mod body;
pub mod chart;
pub mod check;
mod region;
pub mod store;

pub(crate) use body::ChunkNotes;
pub use body::{Body, Edge, EdgeGeom, EdgeId, EdgeUse, Face, FaceId, Fin, Loop, VertId, Vertex};
pub(crate) use chart::work_surface;
pub use chart::{Chart, Groups, Loc, LoopChart, LoopCharts};
pub(crate) use region::Spot;
pub(crate) use check::check_tables;
pub use check::{CheckError, check};
