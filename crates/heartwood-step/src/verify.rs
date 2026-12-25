//! The last look at a solid before it is handed out.

use crate::solid::{CHECK_TOL, MAX_GAP};
use heartwood::Body;
use heartwood::topo::check;

/// Whether a solid is sound. Its edges and vertices say how far they are off, and
/// are judged by that. More than [`MAX_GAP`] is no rounding any more.
pub fn verify(b: &Body) -> Result<(), String> {
    check(b, CHECK_TOL).map_err(|e| format!("the solid does not pass the check: {e}"))?;
    match b.edges().find(|(_, e)| e.geom.gap > MAX_GAP) {
        Some((_, e)) => Err(format!("an edge lies {:.3} mm away from its face", e.geom.gap)),
        None => Ok(()),
    }
}
