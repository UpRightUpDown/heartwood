//! A solid and a plane: the outline of what the plane cuts, and the parts on both
//! sides of it.
//!
//! A plane is a block with one side in it that is larger than the solid. All that
//! holds for booleans then holds here: one that lies in a face, along an edge or
//! through a vertex is an old case. In all of these it counts what is right below
//! the plane, on the inner side of the block.

use super::arrange::{Arrangement, NONE, Piece, arrange, pair_key};
use super::label::{Around, State, keeps, states};
use super::sew::sew;
use super::split::{Frags, Halves, split, trace};
use super::{BooleanError, Input, Op, retry, sound};
use crate::math::{Frame, vec::vec3};
use crate::par::join;
use crate::primitives::block;
use crate::topo::{Body, EdgeGeom, FaceId};
use smallvec::SmallVec;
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
///
/// Without `careful` each curve is judged by the faces around it alone, where these
/// give a clear answer. That is several times quicker than to cut all faces and to
/// label the parts, which also compares what different curves say about one part.
pub(crate) fn outlines(b: &Body, f: &Frame, careful: bool) -> Result<Vec<Vec<Side>>, BooleanError> {
    let half = below(b, f);
    let attempt = |tol| {
        let ar = arrange(b, &half, tol)?;
        if let Some(loops) = quick(&ar).filter(|_| !careful) {
            return Ok(loops);
        }
        let mut fr = split(&ar)?;
        let states = states(&ar, &mut fr)?;
        cap(&ar, &fr, &keeps(&fr, &states, Op::Intersect))
    };
    // An outline is no solid that could be checked.
    retry(attempt, |_| true)
}

/// The outline from the faces around each piece in the plane. `None` when they leave
/// it open whether there is material next to a piece, or when it does not close.
fn quick(ar: &Arrangement) -> Option<Vec<Vec<Side>>> {
    let Some(&top) = ar.face_ix[1].get(&TOP.0) else { return Some(Vec::new()) };
    let up = ar.faces[top as usize].face.surface.frame().z;
    let mut halves = Halves::new();
    let mut walls = vec![FaceId::NONE; ar.pieces.len()];
    for (p, piece) in ar.pieces.iter().enumerate() {
        let mine = |s: u8| {
            let on = move |i: &usize| ar.faces[piece.fins[*i].face as usize].side == s;
            (0..piece.fins.len()).filter(on).collect::<SmallVec<[usize; 4]>>()
        };
        let [solid, plane] = [mine(0), mine(1)];
        if solid.is_empty() || !plane.iter().any(|&i| piece.fins[i].face == top) {
            continue;
        }
        let around = Around::new(ar, piece);
        let mut sides = [false; 2];
        for &i in plane.iter().filter(|&&i| piece.fins[i].face == top) {
            let state = around.state(ar, i, &solid)?;
            sides[piece.fins[i].fwd as usize] = matches!(state, State::In | State::Same);
        }
        if sides[0] == sides[1] {
            continue;
        }
        halves.push((p as u32, sides[1]));
        // The wall is the face that goes down from here.
        let down = |i: &usize| around.dirs[*i].1.dot(up);
        let flat = |i: &usize| ar.same.contains_key(&pair_key(piece.fins[*i].face, top));
        let wall = solid.iter().filter(|i| !flat(i)).min_by(|i, j| down(i).total_cmp(&down(j)));
        walls[p] = match wall {
            Some(&i) => ar.faces[piece.fins[i].face as usize].id,
            None => far_wall(ar, piece)?,
        };
    }
    chains(ar, top, &halves, &walls)
}

/// The face at an edge in the plane that took no part, because only its edge is in
/// the plane.
fn far_wall(ar: &Arrangement, piece: &Piece) -> Option<FaceId> {
    if piece.src[0].is_none() {
        return None;
    }
    let uses = &ar.bodies[0].edge(piece.src[0]).uses;
    uses.iter().find(|u| !ar.face_ix[0].contains_key(&u.face.0)).map(|u| u.face)
}

/// Joins half pieces in the plane into outlines.
fn chains(
    ar: &Arrangement,
    top: u32,
    halves: &[(u32, bool)],
    walls: &[FaceId],
) -> Option<Vec<Vec<Side>>> {
    let plane = &ar.faces[top as usize].face.surface;
    let chains = trace(&ar.nodes, &ar.pieces, plane, true, halves, ar.tol)?;
    let side =
        |&(p, fwd): &(u32, bool)| (ar.pieces[p as usize].geom.clone(), fwd, walls[p as usize]);
    Some(chains.iter().map(|c| c.iter().map(side).collect()).collect())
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
        if walls[p].is_none() {
            walls[p] = far_wall(ar, piece).ok_or(BooleanError::Open)?;
        }
    }
    chains(ar, top, &halves, &walls).ok_or(BooleanError::Trace(Input::Second, TOP))
}

/// The parts of a solid below and above the x-y plane of a frame. The solid is cut
/// once, and both parts are made from that.
pub(crate) fn halves(b: &Body, f: &Frame) -> Result<(Body, Body), BooleanError> {
    let half = below(b, f);
    let attempt = |tol| {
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
    };
    retry(attempt, |(low, high)| sound(low) && sound(high) || !sound(b))
}
