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
//! Say that the kernel has `round(&Body, &[EdgeId], f64) -> Result<Made, RoundError>`.
//!
//! 1. Write the function in the module of its section. The helpers in `args` check
//!    the numbers, and `make` handles the result, the errors and panics:
//!
//!    ```ignore
//!    #[unsafe(no_mangle)]
//!    pub extern "C" fn hw_round(
//!        body: Handle<HwBody>,
//!        edges: List<u32>,
//!        count: usize,
//!        radius: f64,
//!        out: OutHandle<HwBody>,
//!        report: OutHandle<HwReport>,
//!    ) -> HwStatus {
//!        make_reported(out, report, || {
//!            let body = body.get("the body")?;
//!            // SAFETY: the header asks for `count` edges.
//!            let edges = unsafe { edges_in(&body, edges, count)? };
//!            Ok(heartwood::round(&body, &edges, size(radius, "the radius")?)?)
//!        })
//!    }
//!    ```
//!    An operation that makes a body from others takes `out` and then `report`, which
//!    may be null, as its last arguments. The kernel gives both as a `Made`. A
//!    function that keeps all numbers, such as a move, has no report, and `make`
//!    handles its result.
//! 2. A new type of error gets a status in the list `from!` in `fail`.
//! 3. Declare the function in `include/heartwood.h`.
//! 4. Run `cargo test -p heartwood-capi`. It fails and prints the line that is
//!    missing in `tests/hostile.rs` and the one in `python/heartwood/_library.py`.
//!    `js/test/header.test.mjs` wants to know whether the package for JavaScript has it.
//! 5. Add the method to `python/heartwood/_body.py`, where `_ids` turns edges,
//!    their numbers, or the edges of faces into an array and its length. Its help needs an
//!    example, which is run as a test:
//!
//!    ```python
//!    def round(self, edges, radius, *, report=False):
//!        edges = self._ids(edges, Edge)
//!        return self._reported(library.hw_round, *edges, radius, inputs=(self,), report=report)
//!    ```
//! 6. For the command line, write a function in `heartwood-cli/src/main.rs` and add
//!    it to `COMMANDS` there.
//!
//! `ABI_VERSION` grows only when a function or structure that exists already
//! changes in a way that breaks callers.

#![deny(clippy::undocumented_unsafe_blocks)]

pub mod args;
pub mod body;
pub mod choose;
pub mod copies;
mod explain;
mod fail;
pub mod file;
#[cfg(all(unix, feature = "parallel"))]
mod fork;
#[cfg(all(target_os = "wasi", feature = "parallel"))]
mod heap;
pub mod hole;
#[cfg(all(target_family = "wasm", not(feature = "parallel")))]
mod limit;
pub mod measure;
pub mod mesh;
pub mod object;
pub mod image;
pub mod relate;
pub mod report;
pub mod sweep;
pub mod topology;
pub mod types;
pub mod view;
#[cfg(target_family = "wasm")]
pub mod web;

use std::ffi::c_char;

pub use fail::hw_last_error;
pub use object::{hw_free, hw_live_objects};

/// Must be the same as `HW_ABI_VERSION` in the header.
pub const ABI_VERSION: u32 = 4;

#[unsafe(no_mangle)]
pub extern "C" fn hw_abi_version() -> u32 {
    ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}
