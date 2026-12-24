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
