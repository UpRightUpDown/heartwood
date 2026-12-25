//! The last look at a solid before it is handed out.

use crate::solid::CHECK_TOL;
use heartwood::Body;
use heartwood::topo::check;

/// Whether a solid is sound. Its edges and vertices say how far they are off, and
/// are judged by that. The reader has refused those that are too far off.
pub fn verify(b: &Body) -> Result<(), String> {
    check(b, CHECK_TOL).map_err(|e| format!("the solid does not pass the check: {e}"))
}
