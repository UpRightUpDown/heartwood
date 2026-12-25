//! The last look at a solid before it is handed out.

use crate::solid::CHECK_TOL;
use heartwood::Body;
use heartwood::topo::check;

/// Whether a solid is sound. `off` is how far its edges may be from its faces.
pub fn verify(b: &Body, off: f64) -> Result<(), String> {
    check(b, CHECK_TOL.max(off)).map_err(|e| format!("the solid does not pass the check: {e}"))
}
