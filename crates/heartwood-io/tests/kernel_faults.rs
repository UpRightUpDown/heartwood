//! Faults of the kernel that the random calls of the C interface found. They are ignored
//! until somebody repairs them.

use heartwood::boolean::{subtract, union};
use heartwood::mass::volume;
use heartwood::math::{Frame, vec::vec3};
use heartwood::primitives::cylinder;
use heartwood::sweep::{Profile, extrude_between, revolve};
use heartwood::topo::check;

/// A slot that is turned about an axis 100 m away is nearly straight. Over a height of
/// 3 mm its wall leaves that of the cylinder by 4.5e-5 mm.
#[test]
#[ignore = "the volume is -1.9e-4, `check` finds nothing, and the union takes more than 50 seconds"]
fn a_wall_with_a_radius_of_a_hundred_metres() {
    let slot = Profile::on(Frame::WORLD).slot((0.0, 0.0), (2.0, 0.0), 1.0).build().unwrap();
    let arm = revolve(&slot, vec3(0.0, -1e5, 0.0), vec3(1.0, 0.0, 0.0), 2e-4).unwrap();
    let part = subtract(&cylinder(&Frame::WORLD, 1.0, 3.0), &arm).unwrap();
    check(&part, 1e-6).unwrap();
    assert!(volume(&part) >= 0.0, "{}", volume(&part));
    union(&part, &extrude_between(&slot, 0.0, 3.9).unwrap()).unwrap();
}
