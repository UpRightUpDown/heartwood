//! A solid and a plane: the outline of what the plane cuts, and the parts on both
//! sides of it.
//!
//! A plane is a block with one side in it that is larger than the solid. All that
//! holds for booleans then holds here: one that lies in a face, along an edge or
//! through a vertex is an old case. In all of these it counts what is right below
//! the plane, on the inner side of the block.

use super::arrange::{Arrangement, NONE, arrange, pair_key};
use super::label::{keeps, states};
use super::sew::sew;
use super::split::{Frags, Halves, split, trace};
use super::{BooleanError, Op, retry};
use crate::geom::Surface;
use crate::math::{Frame, vec::vec3};
use crate::par::join;
use crate::primitives::block;
use crate::topo::{Body, EdgeGeom, FaceId};
use std::sync::Arc;

/// A curve of an outline: its geometry, whether the outline runs along it, and the
/// face of the solid that the curve is on.
pub(crate) type Side = (Arc<EdgeGeom>, bool, FaceId);

/// The side of [`below`] that lies in the plane.
const TOP: FaceId = FaceId(1);

/// A block under the x-y plane of a frame that holds all of a body on that side.
fn below(b: &Body, f: &Frame) -> Body {
    let bb = b.bbox();
    let room = 1.0 + 0.1 * bb.diagonal();
    let q = f.to_local(bb.center());
    let r = 0.5 * bb.diagonal() + room;
    let depth = (r - q.z).max(room);
    let o = f.to_world(vec3(q.x - r, q.y - r, -depth));
    block(&f.at(o), vec3(2.0 * r, 2.0 * r, depth))
}

/// The closed curves around what a solid has right below the x-y plane of a frame,
/// with the solid on the left of each curve seen from above.
pub(crate) fn outlines(b: &Body, f: &Frame) -> Result<Vec<Vec<Side>>, BooleanError> {
    let half = below(b, f);
    retry(|tol| {
        let ar = arrange(b, &half, tol)?;
        let mut fr = split(&ar)?;
        let states = states(&ar, &mut fr)?;
        cap(&ar, &fr, &keeps(&fr, &states, Op::Intersect))
    })
}

/// The boundary of the kept fragments that lie in the plane.
fn cap(
    ar: &Arrangement,
    fr: &Frags,
    keep: &[Option<bool>],
) -> Result<Vec<Vec<Side>>, BooleanError> {
    let Some(&top) = ar.face_ix[1].get(&TOP.0) else { return Ok(Vec::new()) };
    let flat = |f: u32| f == top || (f != NONE && ar.same.contains_key(&pair_key(f, top)));
    let mut halves = Halves::new();
    let mut walls = vec![FaceId::NONE; ar.pieces.len()];
    for (p, piece) in ar.pieces.iter().enumerate() {
        let of = &fr.of_fin[p];
        let mut in_plane = None;
        let mut count = 0;
        for (i, fin) in piece.fins.iter().enumerate().filter(|x| of[x.0] != NONE) {
            let Some(flip) = keep[of[i] as usize] else { continue };
            if flat(fin.face) {
                in_plane = Some(fin.fwd != flip);
                count += 1;
            } else if ar.faces[fin.face as usize].side == 0 {
                walls[p] = ar.faces[fin.face as usize].id;
            }
        }
        // Between two fragments of the plane there is no border.
        let (Some(fwd), 1) = (in_plane, count) else { continue };
        halves.push((p as u32, fwd));
        if walls[p].is_none() && piece.src[0].is_some() {
            // A face that took no part, because only its edge is in the plane.
            let uses = &ar.bodies[0].edge(piece.src[0]).uses;
            let far = uses.iter().find(|u| !ar.face_ix[0].contains_key(&u.face.0));
            walls[p] = far.map_or(FaceId::NONE, |u| u.face);
        }
        if walls[p].is_none() {
            return Err(BooleanError::Open);
        }
    }
    let plane: &Surface = &ar.faces[top as usize].face.surface;
    let chains = trace(&ar.nodes, &ar.pieces, plane, true, &halves, ar.tol)
        .ok_or(BooleanError::Trace(TOP))?;
    let side =
        |&(p, fwd): &(u32, bool)| (ar.pieces[p as usize].geom.clone(), fwd, walls[p as usize]);
    Ok(chains.iter().map(|c| c.iter().map(side).collect()).collect())
}

/// The parts of a solid below and above the x-y plane of a frame. The solid is cut
/// once, and both parts are made from that.
pub(crate) fn halves(b: &Body, f: &Frame) -> Result<(Body, Body), BooleanError> {
    let half = below(b, f);
    retry(|tol| {
        let ar = arrange(b, &half, tol)?;
        let mut fr = split(&ar)?;
        let states = states(&ar, &mut fr)?;
        let keep = [Op::Intersect, Op::Subtract].map(|op| keeps(&fr, &states, op));
        let [low, high] = keep;
        let (ar2, fr2) = (ar.clone(), fr.clone());
        let ns = 600 * ar.pieces.len();
        let (low, high) =
            join(ns, || sew(ar, fr, low, Op::Intersect), || sew(ar2, fr2, high, Op::Subtract));
        Ok((low?, high?))
    })
}
