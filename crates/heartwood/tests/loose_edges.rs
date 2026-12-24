//! Booleans on bodies whose edges are a little off their faces.

#[path = "common/loose.rs"]
mod loose;

use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean};
use loose::*;

/// The kernel cannot do well with a body that is worse than it says, but it must
/// notice.
#[test]
fn edges_that_are_off_in_secret_give_no_wrong_solid() {
    let exact = rounded_block();
    let mut refused = 0;
    for off in [5e-7, 5e-6, 5e-5] {
        for i in 0..250 {
            let mut rng = Rng::new(i);
            let op = [Op::Subtract, Op::Union, Op::Intersect][i as usize % 3];
            let tool = tool(i as usize / 3 % 4, &mut rng);
            let loose = shifted(&exact, off, &mut rng);
            match boolean(&loose, &tool, op) {
                Ok(got) => {
                    let d = excess(&exact, &loose, &got, &tool, op, off);
                    assert!(d < 0.02, "{op:?} {i} with a gap of {off:e} is {d} mm³ off");
                }
                Err(_) => refused += 1,
            }
        }
    }
    println!("{refused} refused");
}
