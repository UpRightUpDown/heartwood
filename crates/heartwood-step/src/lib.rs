//! STEP files (ISO 10303-21, AP203, AP214 and AP242) for Heartwood.
//!
//! [`write()`] turns bodies into a file and [`read`] turns a file into bodies.
//!
//! Heartwood has no seams: the side of a cylinder is bounded by two closed
//! edges without vertices, and a whole sphere has no boundary. Other systems
//! want a closed face to be cut open along a seam and want a vertex on every
//! edge. The writer adds both, and the reader takes them away again.
//!
//! ```
//! use heartwood::{math::Frame, primitives};
//! let body = primitives::cylinder(&Frame::WORLD, 5.0, 20.0);
//! let mut file = Vec::new();
//! heartwood_step::write(&[&body], &Default::default(), &mut file).unwrap();
//! let import = heartwood_step::read(&file).unwrap();
//! assert!(import.warnings.is_empty());
//! assert_eq!(import.bodies[0].face_count(), 3);
//! ```

mod assembly;
mod crease;
mod edges;
mod error;
mod fit;
mod geometry;
mod number;
pub mod nurbs;
pub mod part21;
mod ray;
mod seams;
mod shells;
mod solid;
mod sweep;
mod trail;
mod verify;
mod write;

pub use assembly::{Import, ReadOptions, read, read_with};
pub use error::{ErrorKind, StepError, Warning};
pub use write::{Schema, WriteOptions, write};
