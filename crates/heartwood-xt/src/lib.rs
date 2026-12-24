//! Parasolid files (`.x_t` as text, `.x_b` as binary) for Heartwood.
//!
//! [`read`] turns a file into solids with their names, their colours and their
//! places in an assembly. Lengths are millimetres. A body that cannot be read
//! becomes a warning that names its node and its line, and the others are still
//! there. [`file::File`] gives the bare nodes, for programs that look for something
//! else in a file.
//!
//! The crate follows the published description of the format.
//! `docs/research/21-parasolid-files.md` tells what that allows, which parts of the
//! format have been seen in real files, and what is missing.
//!
//! # Exact and approximate shapes
//!
//! Planes, cylinders, cones, spheres, rings and B-splines stay what they are. An
//! edge where two surfaces cross becomes the exact curve between them. The points
//! that the file has on it only tell which curve is meant. A blend that a ball
//! leaves is a cylinder or a ring when the ball moves on a line or a circle. Other
//! blends have no formula. They become splines, and a warning with
//! [`ErrorKind::Accuracy`] says how far these are off. The distance is measured in
//! the middle of the cells of a grid, so it is no proof.
//!
//! Not supported are sheets, wires and facets, and blends along an edge that stays.
//! The crate does not write files.
//!
//! # Example
//!
//! ```no_run
//! let file = std::fs::read("part.x_t").unwrap();
//! let import = heartwood_xt::read(&file).unwrap();
//! for w in &import.warnings {
//!     eprintln!("{w}");
//! }
//! let assembly = &import.assembly;
//! for p in assembly.placed() {
//!     println!("{}: {} faces", assembly.name(&p), assembly.body(&p).face_count());
//! }
//! ```

#![forbid(unsafe_code)]
#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
mod attributes;
mod blend;
mod body;
mod curve;
mod error;
pub mod file;
mod known;
mod layout;
mod read;
mod scan;
mod surface;
pub use error::{ErrorKind, NodeName, Place, Result, Warning, XtError};
pub use file::is_xt;
pub use read::{Colour, Colours, Import, ReadOptions, read, read_with};
