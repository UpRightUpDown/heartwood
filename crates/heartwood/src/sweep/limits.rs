//! What the result of every sweep has to keep to.
//!
//! Points closer than [`TOL`] are one point to the kernel, so a body that is no
//! thicker than that has no inside. `check` cannot see it, and the audit only where
//! one of its points falls into the thin part. So each sweep asks here, in the way
//! that fits how it moves: how high the next section is above the one before it, how
//! long the way around an axis is, or whether the profile still is one when it gets
//! smaller.

use super::SweepError;
use super::contact;
use super::motion::{Stand, support};
use super::profile::{Profile, ProfileError, Segment, Wire, norm2, reverse, signed_area};
use crate::math::vec::vec2;
use crate::math::{Frame, Vec3};
use crate::topo::Body;
use crate::{REACH, TOL};
use std::f64::consts::TAU;

/// How high the lowest point of an outline is above the plane of `from`. The outline
/// is drawn on `at`.
pub(super) fn rise(from: &Frame, at: &Stand, segs: &[Segment]) -> f64 {
    let down = vec2(-at.a.dot(from.z), -at.b.dot(from.z));
    (at.o - from.o).dot(from.z) - support(segs, down)
}

/// Whether both ends of a turn are farther than [`TOL`] from each other at this
/// distance from the axis, the short way and the long way around.
pub(super) fn turns(from_axis: f64, angle: f64) -> bool {
    from_axis * angle.min(TAU - angle) > TOL
}

/// Whether a profile is still one after a map made it smaller. `segs` are its
/// segments after that.
pub(super) fn still_a_profile(segs: &[Segment], wires: &[Wire]) -> Result<(), ProfileError> {
    segs.iter().try_for_each(|s| s.check())?;
    let mut segs = segs.to_vec();
    for w in wires {
        let wire = &mut segs[w.range()];
        // Contacts are looked for between wires that all run counter-clockwise.
        if w.hole {
            reverse(wire);
        }
        if signed_area(wire) <= TOL * wire.iter().map(|s| s.length()).sum::<f64>() {
            return Err(ProfileError::NoArea(wire[0].id.wire));
        }
    }
    contact::check(&segs, wires).map(|_| ())
}

/// Refuses to push a profile along `v` when its walls get too close by that. Across a
/// slanted direction the profile is narrower than in its plane.
pub(super) fn not_too_slanted(
    f: &Frame,
    v: Vec3,
    segs: &[Segment],
    wires: &[Wire],
) -> Result<(), SweepError> {
    let aside = vec2(v.dot(f.x), v.dot(f.y));
    let (l, sine) = (norm2(aside).sqrt(), v.dot(f.z).abs() / v.norm());
    let pressed: Vec<Segment> = segs.iter().map(|s| s.pressed(aside / l, sine)).collect();
    still_a_profile(&pressed, wires).map_err(SweepError::TooSmall)
}

/// Refuses a profile that is beyond [`REACH`], or so far that sums could overflow.
/// The finished body is judged by [`within_reach`].
pub(super) fn starts_within_reach(p: &Profile) -> Result<(), SweepError> {
    let near = |v: Vec3| v.is_finite() && v.abs().max_elem() <= 2.0 * REACH;
    let f = &p.frame;
    let fine = [f.o, f.x, f.y, f.z].into_iter().all(near)
        && p.segs.iter().map(|s| s.bounds()).all(|b| near(b.min) && near(b.max));
    if fine { Ok(()) } else { Err(SweepError::TooFar) }
}

/// The finished body, unless some of it is farther than [`REACH`] from the origin.
pub(super) fn within_reach(b: Body) -> Result<Body, SweepError> {
    if b.bbox().max_abs() <= REACH { Ok(b) } else { Err(SweepError::TooFar) }
}
