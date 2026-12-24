//! The C interface of Heartwood. `include/heartwood.h` describes it for callers.
//!
//! # How it works
//!
//! - `args` has a type for every kind of argument: a pointer to read from, one to
//!   write to, an array, a string, an object. All unsafe code that follows a
//!   pointer is there or says why its array is long enough.
//! - `object` keeps the objects. What C holds is a number, never an address, so
//!   freeing twice or mixing up objects is an ordinary error.
//! - `fail` turns errors and panics into a status and a sentence.
//! - The other modules have the functions, sorted like the header.
//!
//! # Adding a function
//!
//! 1. Write it in the module of its section, in the pattern of its neighbours.
//! 2. Declare it in `include/heartwood.h`.
//! 3. Add its name to the list in `tests/hostile.rs`.
//! 4. Add its prototype to `python/heartwood/_library.py`.
//!
//! Tests compare the four lists, so none of them can be forgotten.

#![deny(clippy::undocumented_unsafe_blocks)]

pub mod args;
pub mod body;
mod fail;
pub mod file;
pub mod measure;
pub mod mesh;
pub mod object;
pub mod sweep;
pub mod topology;
pub mod types;
#[cfg(target_family = "wasm")]
pub mod web;

use std::ffi::c_char;

pub use fail::hw_last_error;
pub use object::{hw_free, hw_live_objects};

/// Must be the same as `HW_ABI_VERSION` in the header.
pub const ABI_VERSION: u32 = 1;

#[unsafe(no_mangle)]
pub extern "C" fn hw_abi_version() -> u32 {
    ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}
