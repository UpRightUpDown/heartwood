//! Strips that are wider than a face beside them.
//!
//! A step can be lower than the radius of the blend above it. The contact on
//! its wall then lies past the far edge of the wall, and nothing of the wall
//! stays. When the far edge turns the other way, like the foot of a step, the
//! ball comes to rest on that edge, and the face beyond stays as it is. When it
//! turns the same way, like the lower rim of a thin plate, the strip keeps its
//! shape and the face beyond cuts it off.
//!
//! Either way the face beyond takes the place of the wall. So the wall is taken
//! out of a copy of the body first, and the edges on both sides of it become
//! one. The positions around it do not fit then, but the strips and the corners
//! at their ends only use the parts that stay.

use super::star::{Spoke, Star, Walker, is_convex};
use super::strip::Strip;
use crate::math::Vec2;
use crate::topo::{Body, EdgeId, Face, FaceId, Fin, Loop};
use smallvec::SmallVec;
use std::sync::Arc;

/// A wall that a strip covers completely.
pub struct Overrun {
    pub side: usize,
    wall: FaceId,
    /// The use of the blended edge and of the far edge in the wall.
    edge: Fin,
    pub far: Fin,
    /// The far edge in the section, and whether it turns the other way.
    pub corner: Vec2,
    pub opposite: bool,
    /// The face beyond the far edge.
    pub next: FaceId,
}

/// Looks for a wall that a strip covers completely. `is_busy` tells edges that
/// have to stay, since they are to be blended as well.
pub fn find(body: &Body, s: &Strip, is_busy: impl Fn(EdgeId) -> bool) -> Option<Overrun> {
    let look = |side: usize| {
        let wall = s.sides[side].face;
        let loops = &body.face(wall).loops;
        let (edge, far) = match (&loops[..], s.is_ring()) {
            ([a, b], true) if a.len() == 1 && b.len() == 1 => {
                if a[0].edge == s.edge {
                    (a[0], b[0])
                } else {
                    (b[0], a[0])
                }
            }
            ([l], false) if l.len() == 4 => {
                let i = l.iter().position(|x| x.edge == s.edge)?;
                if [1, 3].iter().any(|k| is_busy(l[(i + k) % 4].edge)) {
                    return None;
                }
                (l[i], l[(i + 2) % 4])
            }
            _ => return None,
        };
        let e = body.edge(far.edge);
        let corner = s.passes(side, &e.geom)?;
        let next = e.mate(far.fwd).face;
        let known = [s.sides[0].face, s.sides[1].face].contains(&next);
        if known || is_busy(far.edge) || e.is_ring() != s.is_ring() {
            return None;
        }
        let opposite = is_convex(body, Spoke { edge: far.edge, end: 0 }) != s.convex;
        Some(Overrun { side, wall, edge, far, corner, opposite, next })
    };
    match (look(0), look(1)) {
        (Some(o), None) | (None, Some(o)) => Some(o),
        _ => None,
    }
}

/// Takes a wall out of the body and lets the blended edge stand for both edges
/// along it. Fails where an edge that has to stay would go with the wall.
pub fn absorb(body: &mut Body, o: &Overrun, is_busy: impl Fn(EdgeId) -> bool) -> Option<()> {
    let wall = body.get_face(o.wall)?;
    let across: SmallVec<[Fin; 2]> =
        wall.fins().filter(|x| x.edge != o.edge.edge && x.edge != o.far.edge).collect();
    // Another wall that was taken out before can have brought one here.
    if across.iter().any(|x| is_busy(x.edge)) {
        return None;
    }
    for x in across {
        let [a, b] = body.edge(x.edge).v;
        let (keep, drop) = if body.edge(o.edge.edge).v.contains(&a) { (a, b) } else { (b, a) };
        if keep == drop {
            return None;
        }
        let end = body.edge(x.edge).v.iter().position(|&v| v == drop)?;
        for s in Star::new(&Walker::new(body), Spoke { edge: x.edge, end })?.spokes {
            let mut v = body.get_edge(s.edge)?.v;
            v[s.end] = keep;
            body.set_ends(s.edge, v);
        }
        let other = body.edge(x.edge).mate(x.fwd).face;
        replace(body, other, x.edge, None)?;
        // It may also have been the side of another wall that is taken out.
        if body.get_edge(x.edge).is_some() {
            replace(body, o.wall, x.edge, None)?;
            body.remove_edge(x.edge);
        }
        body.remove_loose_vertex(drop);
    }
    replace(body, o.next, o.far.edge, Some(o.edge))?;
    body.remove_face(o.wall);
    if !body.add_use(o.edge, o.next) {
        return None;
    }
    body.remove_edge(o.far.edge);
    Some(())
}

/// Puts another fin in the place of an edge in the loops of a face, or nothing.
fn replace(body: &mut Body, f: FaceId, old: EdgeId, new: Option<Fin>) -> Option<()> {
    let face = body.get_face(f)?;
    let mut loops: SmallVec<[Loop; 1]> = SmallVec::new();
    for l in &face.loops {
        if l.iter().all(|x| x.edge != old) {
            loops.push(l.clone());
            continue;
        }
        let fins = l.iter().filter_map(|&x| if x.edge == old { new } else { Some(x) });
        loops.push(fins.collect::<Vec<_>>().into());
    }
    let face = Face::with_loops(face.surface.clone(), face.sense, loops).with_tag(face.tag);
    body.swap_face(f, Arc::new(face));
    Some(())
}
