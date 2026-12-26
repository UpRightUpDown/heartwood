//! STEP files (ISO 10303-21, AP203, AP214 and AP242) for Heartwood.
//!
//! [`write()`] turns bodies into a file and [`read`] turns a file into bodies.
//! [`write_assembly`] and [`read_assembly`] keep names, and hold a part once
//! however often it is placed.
//!
//! Heartwood has no seams: the side of a cylinder is bounded by two closed
//! edges without vertices, and a whole sphere has no boundary. Other systems
//! want a closed face to be cut open along a seam and want a vertex on every
//! edge. The writer adds both, and the reader takes them away again.
//!
//! # Free-form faces
//!
//! B-spline surfaces and curves are written with their own control points,
//! knots and weights. The kernel lets a surface reach a little beyond its
//! border; the writer cuts that off where the face does not need it. An edge
//! where two surfaces cross has no formula, so it becomes a B-spline that is
//! within [`WriteOptions::tolerance`] of the exact curve.
//!
//! The reader takes all forms of B-splines, and surfaces that come from moving
//! or turning a curve. A B-spline that is a plane, a line or a circle becomes
//! one. What the kernel cannot hold in one piece is split: a face along the
//! creases of its surface, an edge at the corners of its curve.
//!
//! An edge in a file is only close to its faces. Where the two surfaces cross
//! at an angle, the reader works out the exact curve. Where they touch, it
//! keeps the curve of the file, and [`Import::tolerances`] says how far off it
//! is. A solid with an edge that is further off than a hundredth of a
//! millimetre is left out, with a warning that says why. In a part of more than
//! half a metre, the limit is a fifty thousandth of its size.
//!
//! # What is left out
//!
//! Heartwood keeps no colours, layers, dimensions or drawings. The reader leaves them out
//! and says so for colours and layers with one warning for each file. The writer never
//! writes any.
//!
//! Not supported are offsets of free-form surfaces, and splines with control
//! points more than 100 km away from the origin.
//!
//! # Example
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

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]

mod assembly;
mod crease;
mod edges;
mod error;
mod fit;
mod geometry;
mod names;
mod number;
pub mod nurbs;
pub mod part21;
mod ray;
mod seams;
mod shells;
mod solid;
mod sweep;
mod trail;
mod tree;
mod verify;
mod write;

pub use assembly::{Import, ReadOptions, read, read_assembly, read_with};
pub use solid::given;
pub use error::{ErrorKind, StepError, Warning};
pub use tree::{Assembly, Child, MAX_FACES, Part, Place, Solid};
pub use write::{Schema, Unit, WriteOptions, write, write_assembly};
