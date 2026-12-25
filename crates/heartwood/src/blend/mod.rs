//! Fillets and chamfers with a constant size along each edge.
//!
//! The body is edited in place. Each edge is replaced by a strip of blend
//! surface, the two faces beside it are cut back to the curves where the strip
//! touches them, and the ends are rebuilt around the vertices. No boolean is
//! involved: the strip is tangent to its faces, which is the hardest input a
//! boolean can get, while here the curve of contact is known from the start.
//! The cost follows the number of edges and not the size of the body.
//!
//! The work is split like this:
//!
//! - [`strip`] finds the blend surface along one edge in the plane square to
//!   the edge, where every analytic case is a ball between lines and circles.
//! - [`star`] walks around a vertex and lists its edges and faces in order.
//! - [`corner`] decides how the strips end at a vertex, and in which order
//!   edges have to be blended when one depends on the other.
//! - [`guard`] looks for other parts of the body that get in the way.
//! - [`splice`] puts the new faces into the body.
//! - [`rolling`] has the maths for a ball between surfaces of any kind. It
//!   stands alone until faces can carry the surfaces it makes.
//!
//! A round meets its faces with equal tangent planes (G1). Its curvature jumps
//! there, by `1/r` against a flat face. Three rounds of one radius end on a
//! ball, again with equal tangent planes.
//!
//! Rounds of one radius give the same body in any order, one after the other or
//! all at once: the result is what a ball of that radius leaves. One order can be
//! refused where another one works, when a round cuts into a narrow wall that a
//! later one has to cover. With several radii at one vertex the order matters.
//! There an edge that fills an inner corner goes first, and otherwise the one
//! with the larger radius.
//!
//! A request that has no clear answer is refused with an error that names the
//! edge. A wrong body is never returned.

mod across;
mod bend;
mod bound;
mod collapse;
mod corner;
mod guard;
mod overrun;
// Nothing outside of the tests uses it yet, so it is no part of the interface.
#[doc(hidden)]
pub mod rolling;
mod splice;
mod star;
mod strip;

use crate::bvh::Index;
use crate::topo::{Body, EdgeId, FaceId, VertId};
use smallvec::SmallVec;
use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};

pub use star::smooth_chain;

/// Size of a chamfer. "First" is the face from [`edge_faces`] with index 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chamfer {
    /// The same distance from the edge on both faces.
    Equal(f64),
    /// Distances along the first and the second face.
    Setbacks(f64, f64),
    /// Distance along the first face, and the angle in radians between that
    /// face and the chamfer.
    Angle(f64, f64),
}

impl Chamfer {
    fn setbacks(self) -> Option<(f64, f64)> {
        match self {
            Chamfer::Equal(d) => Some((d, d)),
            Chamfer::Setbacks(a, b) => Some((a, b)),
            Chamfer::Angle(..) => None,
        }
    }

    /// The same chamfer with the two faces exchanged, where that is possible
    /// without looking at the edge.
    pub fn swapped(self) -> Option<Chamfer> {
        match self {
            Chamfer::Equal(_) => Some(self),
            Chamfer::Setbacks(a, b) => Some(Chamfer::Setbacks(b, a)),
            Chamfer::Angle(..) => None,
        }
    }
}

/// The faces on both sides of an edge. The first one has its inside to the left
/// of the edge's direction, seen from outside the body.
pub fn edge_faces(body: &Body, e: EdgeId) -> Option<[FaceId; 2]> {
    let uses = &body.get_edge(e)?.uses;
    let [a, b] = uses[..] else { return None };
    Some(if a.fwd { [a.face, b.face] } else { [b.face, a.face] })
}

/// Why a blend was refused. The input is unchanged.
#[derive(Clone, Debug, PartialEq)]
pub enum BlendError {
    /// The body has no such edge.
    NoSuchEdge(EdgeId),
    /// The edge is in the list twice.
    Repeated(EdgeId),
    /// A radius, distance or angle is not a positive number.
    BadSize(EdgeId),
    /// The two faces already join smoothly along the edge.
    Smooth(EdgeId),
    /// The blend surface along this edge is not a plane, cylinder, cone, sphere
    /// or torus.
    Unsupported(EdgeId),
    /// The body has edges that do not lie on their faces exactly, as in some
    /// files that other programs write.
    Loose(EdgeId),
    /// The edge goes on smoothly into `next`, which is not in the list.
    /// [`smooth_chain`] adds such edges.
    Continues { edge: EdgeId, next: EdgeId },
    /// No ball or chamfer of this size fits along the edge. `limit` is the
    /// largest size the two faces allow, when that is what stops it.
    TooLarge { edge: EdgeId, limit: Option<f64> },
    /// There is no construction for the edges that meet at this vertex.
    Corner { edge: EdgeId, vertex: VertId },
    /// Another face of the body, or another blend, is in the way.
    Blocked { edge: EdgeId, face: FaceId },
}

impl BlendError {
    /// The edge that the error is about.
    pub fn edge(&self) -> EdgeId {
        match *self {
            BlendError::NoSuchEdge(e)
            | BlendError::Repeated(e)
            | BlendError::BadSize(e)
            | BlendError::Smooth(e)
            | BlendError::Unsupported(e)
            | BlendError::Loose(e)
            | BlendError::Continues { edge: e, .. }
            | BlendError::TooLarge { edge: e, .. }
            | BlendError::Corner { edge: e, .. }
            | BlendError::Blocked { edge: e, .. } => e,
        }
    }
}

impl fmt::Display for BlendError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let e = self.edge().0;
        match self {
            BlendError::NoSuchEdge(_) => write!(f, "the body has no edge {e}"),
            BlendError::Repeated(_) => write!(f, "edge {e} is listed twice"),
            BlendError::BadSize(_) => {
                write!(
                    f,
                    "the size for edge {e} must be positive, and the blend wider than {:e}",
                    10.0 * crate::TOL
                )
            }
            BlendError::Smooth(_) => write!(f, "the faces beside edge {e} already join smoothly"),
            BlendError::Unsupported(_) => {
                write!(f, "the blend along edge {e} needs a free-form surface")
            }
            BlendError::Loose(_) => {
                write!(
                    f,
                    "the edges of this body do not lie on its faces exactly, so edge {e} cannot be blended"
                )
            }
            BlendError::Continues { next, .. } => {
                write!(
                    f,
                    "edge {e} goes on smoothly into edge {}, which has to be blended too",
                    next.0
                )
            }
            BlendError::TooLarge { limit: Some(l), .. } => {
                write!(f, "the blend along edge {e} is too large, the limit is {l}")
            }
            BlendError::TooLarge { limit: None, .. } => {
                write!(f, "the blend along edge {e} does not fit on the faces beside it")
            }
            BlendError::Corner { vertex, .. } => {
                write!(f, "no way to end the blend along edge {e} at vertex {}", vertex.0)
            }
            BlendError::Blocked { face, .. } => {
                write!(f, "the blend along edge {e} runs into face {}", face.0)
            }
        }
    }
}
impl std::error::Error for BlendError {}

/// What to build along an edge.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Size {
    Round(f64),
    Flat(Chamfer),
}

impl Size {
    /// Whether two sizes are equal up to rounding.
    fn is_like(self, other: Size) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-10 * a.abs().max(1.0);
        match (self, other) {
            (Size::Round(a), Size::Round(b)) => near(a, b),
            (Size::Flat(a), Size::Flat(b)) => match (a.setbacks(), b.setbacks()) {
                (Some(a), Some(b)) => near(a.0, b.0) && near(a.1, b.1),
                _ => a == b,
            },
            _ => false,
        }
    }

    fn is_valid(self) -> bool {
        let ok = |x: f64| x > 0.0 && x.is_finite();
        match self {
            Size::Round(r) | Size::Flat(Chamfer::Equal(r)) => ok(r),
            Size::Flat(Chamfer::Setbacks(a, b)) => ok(a) && ok(b),
            Size::Flat(Chamfer::Angle(d, a)) => ok(d) && ok(a) && a < std::f64::consts::PI,
        }
    }
}

type Item = (EdgeId, Size);

/// Rolls a ball of the given radius along each edge and fills or cuts the body
/// up to it. Edges that join smoothly have to be blended together; see
/// [`smooth_chain`].
pub fn fillet(body: &Body, edges: &[(EdgeId, f64)]) -> Result<Body, BlendError> {
    blend(body, edges.iter().map(|&(e, r)| (e, Size::Round(r))).collect())
}

/// Cuts or fills each edge with a flat strip, or a cone along a round edge.
pub fn chamfer(body: &Body, edges: &[(EdgeId, Chamfer)]) -> Result<Body, BlendError> {
    blend(body, edges.iter().map(|&(e, c)| (e, Size::Flat(c))).collect())
}

fn blend(body: &Body, mut todo: Vec<Item>) -> Result<Body, BlendError> {
    // The order of the list must not matter.
    todo.sort_unstable_by_key(|i| i.0);
    for w in todo.windows(2) {
        if w[0].0 == w[1].0 {
            return Err(BlendError::Repeated(w[0].0));
        }
    }
    for &(e, size) in &todo {
        if body.get_edge(e).is_none() {
            return Err(BlendError::NoSuchEdge(e));
        }
        if !size.is_valid() {
            return Err(BlendError::BadSize(e));
        }
    }
    let Some(&(first, _)) = todo.first() else { return Ok(body.clone()) };
    // Contacts are compared within `TOL`, and here an edge can be farther from
    // its faces than that.
    if body.loose > 0.0 {
        return Err(BlendError::Loose(first));
    }
    // The first pass looks at the body itself, so that the next call finds the
    // tree of its boxes.
    let (mut out, mut rest) = splice::stage(body, &todo)?;
    while !rest.is_empty() {
        (out, rest) = splice::stage(&out, &rest)?;
    }
    Index::refresh(&mut out);
    Ok(out)
}

/// Hash map from handles, with the same order on every machine.
type IdMap<V> = HashMap<u32, V, BuildHasherDefault<IdHasher>>;

#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        for &x in b {
            self.write_u32(x as u32);
        }
    }
    fn write_u32(&mut self, x: u32) {
        let h = (self.0 ^ x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = h ^ (h >> 32);
    }
}

type Few<T> = SmallVec<[T; 4]>;
