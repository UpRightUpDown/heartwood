//! Union, difference and intersection of profiles.

use super::SketchError;
use super::arrange::{Source, arrange};
use super::closed::closed;
use super::map::{Half, Map};
use super::outline::outline;
use crate::TOL;
use crate::math::Vec2;
use crate::math::vec::{vec2, vec3};
use crate::sweep::Profile;
use crate::sweep::profile::{Segment, SegmentId};

/// How two profiles are combined.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Combine {
    /// Everything in one or the other.
    Union,
    /// What is in the first and not in the second.
    Subtract,
    /// What is in both.
    Intersect,
}

/// Combines two profiles in one plane. The result lies in the frame of the first
/// one. `None` when nothing is left.
///
/// Segments keep their names, as far as those of both profiles differ: the wires in the
/// names of `b` are counted on from the largest number of a wire in those of `a`. So the
/// name of a segment that came from `b` has a wire of at least [`names`]`(a)`.
///
/// The frames may differ as long as their planes are the same up to the tolerance
/// wherever the second profile is.
pub fn combine(a: &Profile, b: &Profile, how: Combine) -> Result<Option<Profile>, SketchError> {
    let mut roots: Vec<Segment> = a.segs.clone();
    let first = roots.len();
    let shift = names(a);
    roots.extend(moved(b, a)?.into_iter().map(|s| {
        let wire = s.id.wire.saturating_add(shift);
        Segment { id: SegmentId { wire, ..s.id }, ..s }
    }));
    let from = |i: usize| Source { curve: i as u32, forward: true };
    let map = Map::new(arrange(&roots, from)?)?;
    closed(&map, |i| (i as usize >= first) as u32)?;
    // How often each profile goes around the place of the walk.
    let mut count = [0i32; 2];
    let cross = |w: &mut [i32; 2], h: Half| {
        for s in &map.edges[h as usize / 2].from {
            let along = s.forward == (h & 1 == 0);
            w[(s.curve as usize >= first) as usize] -= if along { 1 } else { -1 };
        }
    };
    let chosen = map.choose(&mut count, cross, |w| {
        let (a, b) = (w[0] != 0, w[1] != 0);
        match how {
            Combine::Union => a || b,
            Combine::Subtract => a && !b,
            Combine::Intersect => a && b,
        }
    })?;
    let id = |h: Half| roots[map.edges[h as usize / 2].root.0 as usize].id;
    outline(&map, &roots, a.frame, &chosen, id)
}

/// One more than the largest number of a wire in the names of the segments.
pub fn names(p: &Profile) -> u32 {
    p.segs.iter().map(|s| s.id.wire.saturating_add(1)).max().unwrap_or(0)
}

/// The segments of `p` in the coordinates of `to`.
fn moved(p: &Profile, to: &Profile) -> Result<Vec<Segment>, SketchError> {
    let (f, g) = (&p.frame, &to.frame);
    if f == g {
        return Ok(p.segs.clone());
    }
    // How high the corners of the box of the profile are over the other plane.
    let mut b = crate::math::Aabb::EMPTY;
    p.segs.iter().for_each(|s| b = b.union(s.bounds()));
    for (x, y) in [(b.min.x, b.min.y), (b.max.x, b.min.y), (b.min.x, b.max.y), (b.max.x, b.max.y)] {
        let q = g.to_local(f.to_world(vec3(x, y, 0.0)));
        if !(q.z.abs() <= TOL) {
            return Err(SketchError::Planes);
        }
    }
    let flat = |v: crate::math::Vec3| vec2(v.x, v.y);
    let (o, x) = (flat(g.to_local(f.o)), flat(g.dir_to_local(f.x)));
    let x: Vec2 = x / x.norm();
    // The axes of `to` as `p` sees them. Seen from behind, `p` is mirrored first.
    let back = f.z.dot(g.z) < 0.0;
    let (sx, sy) = (vec2(x.x, -x.y), vec2(x.y, x.x));
    let from = vec2(-o.dot(vec2(x.x, x.y)), -o.dot(vec2(-x.y, x.x)));
    let turn = |s: &Segment| s.seen_from(from, sx, sy);
    Ok(p.segs.iter().map(|s| if back { turn(&s.mirrored()) } else { turn(s) }).collect())
}
