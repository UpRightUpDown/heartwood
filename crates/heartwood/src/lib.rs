//! Heartwood, a boundary representation solid modelling kernel.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]

pub mod audit;
pub mod blend;
pub mod boolean;
mod bvh;
mod cells;
pub mod convert;
pub mod direct;
pub mod geom;
pub mod hole;
pub mod intersect;
pub mod mass;
pub mod math;
pub mod mesh;
mod par;
pub mod placed;
pub mod primitives;
pub mod query;
pub mod relate;
pub mod report;
pub mod save;
mod simd;
pub mod sweep;
pub mod topo;
pub mod view;

pub use placed::Placed;
pub use topo::Body;

/// Points closer than this are the same point. Lengths are in millimetres by
/// convention, which makes this a tenth of a nanometre.
pub const TOL: f64 = 1e-7;

/// Bodies must lie within this distance of the origin along each axis: ten
/// kilometres in millimetres. Farther out, neighbouring numbers are too far
/// apart to tell points at the distance [`TOL`] from each other with any room to
/// spare.
pub const REACH: f64 = 1e7;
