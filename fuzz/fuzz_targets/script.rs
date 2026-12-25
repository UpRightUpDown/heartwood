#![no_main]
//! Rows of kernel operations.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| heartwood_fuzz::script::run(data));
