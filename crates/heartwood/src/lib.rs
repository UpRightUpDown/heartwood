//! Heartwood, a boundary representation solid modelling kernel.

pub mod audit;
pub mod boolean;
mod bvh;
mod cells;
pub mod convert;
pub mod geom;
pub mod intersect;
pub mod mass;
pub mod math;
pub mod mesh;
mod par;
pub mod primitives;
pub mod query;
mod simd;
pub mod sweep;
pub mod topo;

pub use topo::Body;

/// Points closer than this are the same point. Lengths are in millimetres by
/// convention, which makes this a tenth of a nanometre.
pub const TOL: f64 = 1e-7;
