//! Parasolid files are recognised by their first bytes, like the others.

use heartwood::mass::volume;
use heartwood_io::{ReadError, read};
use std::f64::consts::PI;

/// A ball with a radius of 3 mm, written by hand.
const BALL: &str = "**ABCDEFGHIJKLMNOPQRSTUVWXYZ****
**PARASOLID !****
**END_OF_HEADER****
T51 : TRANSMIT FILE created by modeller version 130000017 SCH_1300000_130060 12 2
 1 0 0 0 0 0 0 1e3 1e-8 0 0 0 1 0 1 1 0 0 0 0 3 0 0 19 3 0 0 2 4 0 0 V19 4 0 0 2 
0 3 5 S13 5 0 0 2 0 6 0 0 4 0 14 6 0 0 ?0 0 0 5 7 +0 0 0 0 0 53 7 0 0 6 0 0 0 +0 
0 0 .003 0 0 1 1 0 0 1 0 
";

#[test]
fn a_parasolid_file_is_read() {
    let x = read(BALL.as_bytes(), true).unwrap();
    assert!(x.well && x.warnings.is_empty(), "{:?}", x.warnings);
    assert_eq!(x.placed.len(), 1);
    let v = volume(&x.assembly.solids[0].body);
    assert!((v / (36.0 * PI) - 1.0).abs() < 1e-12);
}

#[test]
fn a_damaged_one_says_where() {
    let bad = BALL.replace("V19", "V18");
    let Err(ReadError::Parasolid(e)) = read(bad.as_bytes(), true) else { panic!() };
    assert!(e.to_string().starts_with("line "), "{e}");
}
