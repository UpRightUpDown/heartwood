//! Union, subtraction and intersection of solids.
//!
//! The two boundaries are cut along their common curves into fragments, each
//! fragment is labelled inside or outside the other solid, and the fragments
//! that separate "in the result" from "not in the result" are sewn together.
//!
//! Three rules make this reliable:
//!
//! 1. Every contact is measured once. An edge that crosses a face gives one
//!    node, and everything that passes through the node refers to it by number.
//!    Later steps never measure the same contact again, so they cannot disagree.
//! 2. Coincidence is decided for each pair of faces before anything is cut, over
//!    the region where both of them are. After that, "this edge lies in that face"
//!    is a fact, not a measurement. Whether one surface can serve both faces as a
//!    whole is another question. If not, they count as coincident for the labels,
//!    and an edge stays between them in the result.
//! 3. The labels are overdetermined. Each shared edge says what both of its
//!    neighbours must be. Contradictions reveal numerical mistakes, and the
//!    operation then repeats with a finer tolerance or returns an error. It
//!    never returns an open or inconsistent body.
//!
//! Cost follows the cut, not the size of the bodies: faces away from the cut
//! are not visited, and the result shares them with the input.

mod arrange;
mod inside;
mod label;
mod loose;
pub(crate) mod plane;
mod sew;
mod split;

use crate::bvh::{Bvh, Index};
use crate::math::Aabb;
use crate::par::join;
use crate::topo::{Body, EdgeId, FaceId, check};
use std::cell::Cell;
use std::fmt;

pub use inside::point_in_body;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Union,
    /// The first body without the second.
    Subtract,
    Intersect,
}

impl Op {
    /// Whether a point is in the result, from where it lies in the inputs.
    #[inline]
    pub fn keeps(self, a: bool, b: bool) -> bool {
        match self {
            Op::Union => a || b,
            Op::Subtract => a && !b,
            Op::Intersect => a && b,
        }
    }
}

/// Which of the two bodies of an operation is meant. Where many bodies are united or
/// cut away, these are the two of the step that failed. Where a body is cut by a
/// plane, the plane is the second one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    First,
    Second,
}

impl Input {
    fn of(side: u8) -> Input {
        if side == 0 { Input::First } else { Input::Second }
    }

    fn other(self) -> Input {
        if self == Input::First { Input::Second } else { Input::First }
    }
}

impl fmt::Display for Input {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(if *self == Input::First { "the first body" } else { "the second body" })
    }
}

/// Why a boolean was refused. The inputs are unchanged.
#[derive(Clone, Debug, PartialEq)]
pub enum BooleanError {
    /// The curves in which two surfaces meet could not be found.
    Surfaces,
    /// The loops of a cut face do not close.
    Trace(Input, FaceId),
    /// The loops of a cut face do not bound regions.
    Regions(Input, FaceId),
    /// Two edges disagree about whether a fragment is inside the other body.
    Labels(Input, FaceId),
    /// No ray gave a clear answer for a part away from the cut.
    Undecided,
    /// The kept fragments do not close up along an edge.
    Open,
    /// This edge would have to reach so far that it touches an edge or a vertex that
    /// it does not meet.
    TooWide(Input, EdgeId),
    /// Corners lie in a row, each within the tolerance of the next but not of all, so
    /// it is not clear which of them are one.
    Crowded,
    /// A body reaches farther than [`REACH`](crate::REACH) from the origin.
    TooFar,
}

impl fmt::Display for BooleanError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            BooleanError::Trace(of, id) => {
                write!(f, "the cut boundary of face {} of {of} does not close", id.0)
            }
            BooleanError::Regions(of, id) => {
                write!(f, "the cut boundary of face {} of {of} bounds no region", id.0)
            }
            BooleanError::Labels(of, id) => {
                write!(f, "contradictory evidence about face {} of {of}", id.0)
            }
            BooleanError::TooWide(of, id) => {
                write!(f, "edge {} of {of} would be so wide that it touches another one", id.0)
            }
            BooleanError::Surfaces => write!(f, "could not work out where two surfaces meet"),
            BooleanError::Undecided => write!(f, "could not tell inside from outside for a part"),
            BooleanError::Open => write!(f, "the result does not close along an edge"),
            BooleanError::Crowded => write!(f, "corners lie too close together to tell them apart"),
            BooleanError::TooFar => {
                write!(f, "a body reaches farther than {:e} from the origin", crate::REACH)
            }
        }
    }
}
impl std::error::Error for BooleanError {}

impl BooleanError {
    /// The same refusal for the two bodies in the other order.
    fn swapped(self) -> BooleanError {
        match self {
            BooleanError::Trace(of, id) => BooleanError::Trace(of.other(), id),
            BooleanError::Regions(of, id) => BooleanError::Regions(of.other(), id),
            BooleanError::Labels(of, id) => BooleanError::Labels(of.other(), id),
            BooleanError::TooWide(of, id) => BooleanError::TooWide(of.other(), id),
            e => e,
        }
    }
}

/// Combines two solids.
///
/// A result can have several separate lumps, or none.
pub fn boolean(a: &Body, b: &Body, op: Op) -> Result<Body, BooleanError> {
    let near = |x: &Body| x.is_empty() || x.bbox().max_abs() <= crate::REACH;
    if !near(a) || !near(b) {
        return Err(BooleanError::TooFar);
    }
    retry(|tol| attempt(a, b, op, tol), |body| sound(body) || !(sound(a) && sound(b)))
}

/// Whether a body passes the check at the usual tolerance.
fn sound(b: &Body) -> bool {
    check(b, crate::TOL).is_ok()
}

/// Makes a few attempts at finer and finer tolerances. Except for the first, a result
/// has to pass the test `good`.
fn retry<T>(
    attempt: impl Fn(f64) -> Result<T, BooleanError>,
    good: impl Fn(&T) -> bool,
) -> Result<T, BooleanError> {
    let first = match attempt(crate::TOL) {
        Ok(x) => return Ok(x),
        Err(e) => e,
    };
    // The laws rarely fail. When they do, two features usually differ by about
    // one tolerance, and a finer one tells them apart. A coarser one would settle
    // the doubt too, but it would also drop thin features in other places, and
    // nothing in the result would show it.
    for tol in [0.3, 0.1, 0.03, 0.01] {
        if let Ok(x) = attempt(crate::TOL * tol)
            && good(&x)
        {
            return Ok(x);
        }
    }
    Err(first)
}

pub fn union(a: &Body, b: &Body) -> Result<Body, BooleanError> {
    boolean(a, b, Op::Union)
}
pub fn subtract(a: &Body, b: &Body) -> Result<Body, BooleanError> {
    boolean(a, b, Op::Subtract)
}
pub fn intersect(a: &Body, b: &Body) -> Result<Body, BooleanError> {
    boolean(a, b, Op::Intersect)
}

/// One attempt at a fixed tolerance.
pub fn attempt(a: &Body, b: &Body, op: Op, tol: f64) -> Result<Body, BooleanError> {
    if a.is_empty() || b.is_empty() {
        return Ok(match op {
            Op::Union if a.is_empty() => b.clone(),
            Op::Intersect => Body::new(),
            _ => a.clone(),
        });
    }
    // Build the result on the larger body, so that it shares the most.
    let swap = op != Op::Subtract && b.face_count() > a.face_count();
    if swap {
        return combine(b, a, op, tol).map_err(BooleanError::swapped);
    }
    combine(a, b, op, tol)
}

fn combine(a: &Body, b: &Body, op: Op, tol: f64) -> Result<Body, BooleanError> {
    let arr = arrange::arrange(a, b, tol)?;
    let mut frags = split::split(&arr)?;
    let states = label::states(&arr, &mut frags)?;
    let keep = label::keeps(&frags, &states, op);
    sew::sew(arr, frags, keep, op)
}

fn boxes_meet(a: &Aabb, b: &Aabb, tol: f64) -> bool {
    a.grow(tol).overlaps(b)
}

/// Cuts many tools from a body.
///
/// Tools that are clear of each other are cut together, so the cost of `n`
/// tools is close to that of one pass over the body.
pub fn subtract_all(a: &Body, tools: &[Body]) -> Result<Body, BooleanError> {
    let mut left: Vec<(Aabb, &Body)> = tools.iter().map(|t| (t.bbox(), t)).collect();
    let mut out = a.clone();
    while !left.is_empty() {
        let (batch, rest) = clear_batch(left);
        out = subtract(&out, &gather(&batch))?;
        left = rest;
    }
    Ok(out)
}

/// Unites many bodies.
///
/// Neighbours are united first, so most steps only touch small bodies, and
/// steps that do not wait for each other run side by side. The result does not
/// depend on the number of threads.
pub fn union_all(bodies: &[Body]) -> Result<Body, BooleanError> {
    fn go(list: &mut [(Aabb, &Body)]) -> Result<Body, BooleanError> {
        match list {
            [] => return Ok(Body::new()),
            [(_, one)] => return Ok((*one).clone()),
            _ => {}
        }
        // Cut across the longest side.
        let all = list.iter().fold(Aabb::EMPTY, |b, x| b.union(x.0));
        let size = all.size();
        let axis = (0..3).fold(0, |i, k| if size[k] > size[i] { k } else { i });
        let mid = list.len() / 2;
        list.select_nth_unstable_by(mid, |x, y| {
            let at = |b: &Aabb| b.center()[axis];
            at(&x.0).total_cmp(&at(&y.0))
        });
        let (l, r) = list.split_at_mut(mid);
        let (l, r) = join(50_000 * mid, || go(l), || go(r));
        union(&l?, &r?)
    }
    // Empty bodies have no place.
    let some = bodies.iter().filter(|b| !b.is_empty());
    let mut list: Vec<(Aabb, &Body)> = some.map(|b| (b.bbox(), b)).collect();
    if !list.iter().all(|b| b.0.max_abs() <= crate::REACH) {
        return Err(BooleanError::TooFar);
    }
    go(&mut list)
}

/// Takes bodies whose boxes do not touch each other.
fn clear_batch(list: Vec<(Aabb, &Body)>) -> (Vec<&Body>, Vec<(Aabb, &Body)>) {
    let tree = Bvh::new(list.iter().enumerate().map(|(i, x)| (x.0, i as u32)).collect());
    let mut taken = vec![false; list.len()];
    for (i, x) in list.iter().enumerate() {
        let near = x.0.grow(10.0 * crate::TOL);
        let clear = Cell::new(true);
        tree.visit(
            |b| clear.get() && b.overlaps(&near),
            |j| clear.set(clear.get() && !taken[j as usize]),
        );
        taken[i] = clear.get();
    }
    let mut taken = taken.into_iter();
    let (batch, rest): (Vec<_>, Vec<_>) = list.into_iter().partition(|_| taken.next().unwrap());
    (batch.into_iter().map(|t| t.1).collect(), rest)
}

fn gather(list: &[&Body]) -> Body {
    if let [one] = list {
        return (*one).clone();
    }
    let mut out = Body::new();
    for b in list {
        out.append(b);
    }
    Index::refresh(&mut out);
    out
}
