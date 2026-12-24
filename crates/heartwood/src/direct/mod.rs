//! Edits that change the surfaces of faces and work out new edges and corners.
//!
//! Every operation here gives some faces of a body a new surface, or takes
//! faces away, and leaves the rest of the body alone. The edges and corners
//! around the changed faces follow from the surfaces next to them. When an edge
//! or a face shrinks away on the way from the old surfaces to the new ones, it
//! is taken out at the moment it vanishes, and the faces around it grow
//! together.
//!
//! The result is exact: planes, cylinders, cones, spheres and tori keep their
//! kind under all of these operations, and edges are intersections of surfaces.
//! It is checked before it is returned. Where no result is clearly right the
//! operation says why instead of guessing.
//!
//! The cost depends on the size of the edit and not on the size of the body.
//! Faces, edges and vertices that did not change keep their handles.

mod change;
mod commit;
mod solve;
#[cfg(test)]
mod tests;
mod verify;
mod web;

pub use change::offset_surface;

use crate::geom::Surface;
use crate::math::{Point, Transform};
use crate::topo::{Body, FaceId};
use change::{Change, Motion};
use solve::Flaw;
use verify::{Fault, verify};
use web::Web;

/// Why an edit was refused. The body it was asked for is never changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DirectError {
    /// The body has no such face, or the list names it twice.
    BadFace(FaceId),
    /// A number is not finite, or a transform scales or mirrors.
    BadInput,
    /// Nothing would be left of the body, or of the hollow inside it.
    Vanishes,
    /// Two faces would run into each other away from their edges.
    Collision(FaceId, FaceId),
    /// Two neighbours would no longer meet in one edge.
    Apart(FaceId, FaceId),
    /// Two neighbours pass smoothly into each other and would no longer. Give
    /// the faces that go together the same change.
    Tangency(FaceId, FaceId),
    /// The boundary of this face would cross itself or fall apart.
    Torn(FaceId),
    /// The neighbours of this face do not close the gap it leaves.
    Unhealed(FaceId),
    /// There is more than one way to close the gap this face leaves.
    Ambiguous(FaceId),
}

impl std::fmt::Display for DirectError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            DirectError::BadFace(a) => write!(f, "face {} is unknown or named twice", a.0),
            DirectError::BadInput => write!(f, "the input is not finite or not a rigid motion"),
            DirectError::Vanishes => write!(f, "nothing would be left"),
            DirectError::Collision(a, b) => {
                write!(f, "faces {} and {} would run into each other", a.0, b.0)
            }
            DirectError::Apart(a, b) => write!(f, "faces {} and {} would come apart", a.0, b.0),
            DirectError::Tangency(a, b) => {
                write!(f, "faces {} and {} would no longer meet smoothly", a.0, b.0)
            }
            DirectError::Torn(a) => write!(f, "the boundary of face {} would fall apart", a.0),
            DirectError::Unhealed(a) => {
                write!(f, "the faces around face {} do not close the gap it leaves", a.0)
            }
            DirectError::Ambiguous(a) => {
                write!(f, "there is more than one way to close the gap of face {}", a.0)
            }
        }
    }
}
impl std::error::Error for DirectError {}

type Result<T> = std::result::Result<T, DirectError>;

/// Gives faces new surfaces. A face may change to a surface of another kind.
/// The outside stays on the side where it was.
pub fn replace_surfaces(body: &Body, list: &[(FaceId, Surface)]) -> Result<Body> {
    let mut changes = Vec::with_capacity(list.len());
    let mut turned = Vec::new();
    for (id, to) in list {
        let face = body.get_face(*id).ok_or(DirectError::BadFace(*id))?;
        if face.surface == *to {
            changes.push((*id, Change::Still));
            continue;
        }
        let near = some_point(body, *id);
        let foot = to.closest(near);
        if !foot.is_finite() {
            return Err(DirectError::BadInput);
        }
        let mut to = to.clone();
        if to.normal(foot).dot(face.surface.normal(near)) < 0.0 {
            match &mut to {
                Surface::Plane(f) => *f = f.flipped(),
                _ => turned.push(*id),
            }
        }
        changes.push((*id, Change::Become { to, near }));
    }
    apply(body, changes, &turned)
}

/// Moves faces along their outward normals, each by its own distance. A
/// positive distance adds material.
pub fn offset_faces(body: &Body, list: &[(FaceId, f64)]) -> Result<Body> {
    if list.iter().any(|x| !x.1.is_finite()) {
        return Err(DirectError::BadInput);
    }
    let change = |d: f64| if d == 0.0 { Change::Still } else { Change::Offset(d) };
    apply(body, list.iter().map(|&(f, d)| (f, change(d))).collect(), &[])
}

/// Moves all faces of a body outwards by `d`, or inwards for a negative `d`.
/// Edges stay sharp.
pub fn offset_body(body: &Body, d: f64) -> Result<Body> {
    let list: Vec<_> = body.faces().map(|(f, _)| (f, d)).collect();
    offset_faces(body, &list)
}

/// Moves some faces and lets the ones around them follow.
pub fn move_faces(body: &Body, faces: &[FaceId], t: &Transform) -> Result<Body> {
    let m = Motion::new(t).ok_or(DirectError::BadInput)?;
    if !t.t.is_finite() || !t.cols.iter().all(|c| c.is_finite()) {
        return Err(DirectError::BadInput);
    }
    apply(body, faces.iter().map(|&f| (f, Change::Move(m.clone()))).collect(), &[])
}

/// A point of a face.
fn some_point(body: &Body, f: FaceId) -> Point {
    let face = body.face(f);
    body.chart(f).interior_point().unwrap_or_else(|| match face.fins().next() {
        Some(x) => body.edge(x.edge).geom.mid(),
        None => face.surface.closest(face.surface.frame().o),
    })
}

fn known(body: &Body, faces: impl Iterator<Item = FaceId>) -> Result<()> {
    let mut all: Vec<FaceId> = faces.collect();
    all.sort_unstable();
    if let Some(x) = all.windows(2).find(|x| x[0] == x[1]) {
        return Err(DirectError::BadFace(x[0]));
    }
    all.into_iter()
        .find(|&f| body.get_face(f).is_none())
        .map_or(Ok(()), |f| Err(DirectError::BadFace(f)))
}

/// Carries out changes and checks the result. The outside of the faces in
/// `turned` is on the other side of their new surface.
fn apply(body: &Body, changes: Vec<(FaceId, Change)>, turned: &[FaceId]) -> Result<Body> {
    known(body, changes.iter().map(|c| c.0))?;
    let mut w = Web::new(body, changes);
    for &t in turned {
        let f = w.face(t);
        w.faces[f as usize].sense ^= true;
    }
    w.survey();
    let bad = w.solve();
    if let Some(&(e, flaw)) = bad.first() {
        return Err(w.refusal(e, flaw));
    }
    finish(body, &mut w)
}

fn finish(body: &Body, w: &mut Web) -> Result<Body> {
    let (out, touched) = w.commit();
    if out.is_empty() {
        return Err(DirectError::Vanishes);
    }
    verify(Some(body), &out, &touched, |_, _| false)?;
    Ok(out)
}

impl Web<'_> {
    fn refusal(&self, e: u32, flaw: Flaw) -> DirectError {
        let [a, b] = [2 * e + 1, 2 * e].map(|h| self.faces[self.left(h) as usize].id);
        match flaw {
            Flaw::Tangency => DirectError::Tangency(a, b),
            _ => DirectError::Apart(a, b),
        }
    }
}

impl From<Fault> for DirectError {
    fn from(f: Fault) -> DirectError {
        match f {
            Fault::Layout(f) => DirectError::Torn(f),
            Fault::Clash(f, g) => DirectError::Collision(f, g),
            Fault::Shell(f) => DirectError::Torn(f),
        }
    }
}
