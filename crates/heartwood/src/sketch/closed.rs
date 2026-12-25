//! Whether the pieces of closed paths are still closed paths.
//!
//! A profile and the path of an offset are closed ways. Cutting them, moving the pieces
//! onto nodes and making one of those that lie on each other leaves them closed: every
//! path comes to each node as often as it leaves it. If that fails somewhere, a piece got
//! lost or something was left out when the path was drawn. The winding numbers would then
//! mean nothing. Euler's formula does not see it, and all of an open path is a loose end,
//! so a whole profile could vanish without a word.

use super::SketchError;
use super::map::Map;

/// Checks that each path comes to every node as often as it leaves it. `path` names the
/// path that a curve is a part of.
pub(super) fn closed(map: &Map, path: impl Fn(u32) -> u32) -> Result<(), SketchError> {
    // Every path has a number without a pattern, and they are added up for all paths at
    // once. Sums of different paths do not cancel, but for one chance in 2^64.
    let weight = |p: u32| {
        let z = (p as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    };
    let mut sums = vec![0u64; map.at.len()];
    for e in &map.edges {
        for s in &e.from {
            let w = weight(path(s.curve));
            let [a, b] = if s.forward { e.ends } else { [e.ends[1], e.ends[0]] };
            sums[a as usize] = sums[a as usize].wrapping_sub(w);
            sums[b as usize] = sums[b as usize].wrapping_add(w);
        }
    }
    let Some(v) = sums.iter().position(|&s| s != 0) else { return Ok(()) };
    let near = |e: &&super::arrange::Edge| e.ends.contains(&(v as u32));
    let curve = map.edges.iter().find(near).map_or(0, |e| e.from[0].curve);
    Err(SketchError::Tangled(curve, map.at[v]))
}
