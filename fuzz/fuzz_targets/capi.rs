#![no_main]
//! Rows of calls to the C interface.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| heartwood_fuzz::capi::run(data));
