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
//! Only what can be seen of a face moves, and only the faces around it are
//! carried on. A part of an earlier shape that is hidden inside the body, or was
//! cut away, does not come back. A pocket whose floor is pushed out past the top
//! becomes a boss, and a boss whose top is pushed in past the face it stands on
//! becomes a pocket. That needs a flat face. On a round one the walls do not reach
//! the face any more on all sides, and the edit is refused, or it cuts a flat when
//! the walls are gone before that.
//!
//! Offsets and shells keep their edges sharp: every face moves by the distance,
//! and its neighbours meet it again. That is not the set of all points at a
//! distance, which has a round along every inner edge when it goes inwards. Both
//! agree along outer edges. Behind an inner edge the sharp offset lies deeper, so
//! a wall is never thinner than asked but can be thicker there, and a body falls
//! apart earlier.
//!
//! The cost depends on the size of the edit and not on the size of the body.
//! Faces, edges and vertices that did not change keep their handles.

mod area;
mod change;
mod commit;
mod events;
mod heal;
mod kept;
mod moments;
mod shell;
mod solve;
#[cfg(test)]
mod tests;
mod verify;
mod web;

pub use change::offset_surface;
pub use shell::{shell, shell_with};

use crate::geom::Surface;
use crate::math::{Aabb, Frame, Point, Transform, Vec3, acos, angle_diff, atan2, sin_cos};
use crate::topo::{Body, Face, FaceId};
use change::{Change, Motion};
use solve::Flaw;
use verify::{Fault, verify};
use web::Web;

/// Why an edit was refused. The body it was asked for is never changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DirectError {
    /// The body has no such face, or the list names it twice.
    BadFace(FaceId),
    /// A number is not finite, a transform scales or mirrors, the axes of a frame
    /// are not square to each other or not of length one, or a surface has a radius
    /// that is not positive.
    BadInput,
    /// This face would reach farther than [`crate::REACH`] from the origin.
    TooFar(FaceId),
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
    /// This face shrinks to nothing on the way while surfaces turn, and the new
    /// surfaces have a place for it again at the end, or it is not clear that they
    /// have none. The latter happens when a whole boss or pocket goes. A smaller
    /// turn can work, or deleting the face first.
    Returns(FaceId),
    /// There is more than one way to close the gap this face leaves.
    Ambiguous(FaceId),
    /// The hollow has no clear opening at this face.
    Opening(FaceId),
    /// This face is a free-form surface, which has no exact offset.
    FreeForm(FaceId),
    /// This face cannot be tilted about the neutral plane by the angle.
    NotDraftable(FaceId),
    /// More faces and edges come and go on the way than are followed. Smaller
    /// edits one after the other can still work.
    TooManySteps,
}

impl std::fmt::Display for DirectError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            DirectError::BadFace(a) => write!(f, "face {} is unknown or named twice", a.0),
            DirectError::BadInput => {
                write!(f, "a number, motion, frame or radius in the input makes no sense")
            }
            DirectError::TooFar(a) => {
                write!(
                    f,
                    "face {} would reach farther than {:e} from the origin",
                    a.0,
                    crate::REACH
                )
            }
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
            DirectError::Returns(a) => {
                write!(
                    f,
                    "face {} would shrink to nothing on the way, and it can be needed at the end",
                    a.0
                )
            }
            DirectError::Ambiguous(a) => {
                write!(f, "there is more than one way to close the gap of face {}", a.0)
            }
            DirectError::Opening(a) => write!(f, "the hollow has no clear opening at face {}", a.0),
            DirectError::FreeForm(a) => {
                write!(f, "face {} is a free-form surface and has no exact offset", a.0)
            }
            DirectError::NotDraftable(a) => write!(f, "face {} cannot take this draft", a.0),
            DirectError::TooManySteps => {
                write!(f, "too many faces and edges come and go in this edit")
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
        if !change::is_sound(to) {
            return Err(DirectError::BadInput);
        }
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
///
/// This is not the set of points at a distance: edges stay sharp, and so the
/// body can fall apart earlier than that set would. Moving out and in again
/// gives the same body only when no edge vanished on the way.
///
/// An offset can work although a smaller one is refused. The mouth of a pocket
/// can close before the rest of it is gone, which leaves a void inside the body
/// for a while. Such an offset is refused, and a larger one that fills the void
/// as well is not.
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

/// Tilts faces so that they make `angle` with the pull direction, measured on
/// the outside: with a positive angle the part gets narrower along `pull` and
/// comes out of a mould that way. The faces turn about their line in the
/// neutral plane, which goes through the origin of `neutral` square to its z
/// axis. That line stays where it is.
///
/// Flat faces can have any place. Cylinders and cones need their axis along
/// `pull` and square to the neutral plane, and become cones.
pub fn draft(
    body: &Body,
    faces: &[FaceId],
    neutral: &Frame,
    pull: Vec3,
    angle: f64,
) -> Result<Body> {
    let pull = pull.try_unit().filter(|p| p.is_finite()).ok_or(DirectError::BadInput)?;
    if !angle.is_finite() || angle.abs() >= 1.5 || !change::is_frame(neutral) {
        return Err(DirectError::BadInput);
    }
    let mut changes = Vec::with_capacity(faces.len());
    for &id in faces {
        let face = body.get_face(id).ok_or(DirectError::BadFace(id))?;
        let c = draft_change(face, neutral, pull, angle).ok_or(DirectError::NotDraftable(id))?;
        changes.push((id, c));
    }
    apply(body, changes, &[])
}

fn draft_change(face: &Face, neutral: &Frame, pull: Vec3, angle: f64) -> Option<Change> {
    let (sin, _) = sin_cos(angle);
    match &face.surface {
        Surface::Plane(f) => {
            let n = if face.sense { f.z } else { -f.z };
            let line = n.cross(neutral.z);
            if line.norm() < 1e-9 {
                return None;
            }
            let line = line.unit();
            // In the plane square to the line, the new normal has this angle to
            // the pull direction. There are two such normals.
            let across = pull.reject(line);
            let c = across.norm();
            if c < 1e-9 || sin.abs() > c * (1.0 - 1e-9) {
                return None;
            }
            let half = acos(sin / c);
            let now = atan2(across.cross(n).dot(line), across.dot(n));
            let (a, b) = (angle_diff(half, now), angle_diff(-half, now));
            let by = if a.abs() <= b.abs() { a } else { b };
            if by.abs() < 1e-15 {
                return Some(Change::Still);
            }
            // A point of the line: from the origin of the face within its plane
            // to the neutral plane.
            let down = line.cross(n);
            let o = f.o + down * ((neutral.o - f.o).dot(neutral.z) / down.dot(neutral.z));
            Motion::new(&Transform::rotate(o, line, by)).map(Change::Move)
        }
        Surface::Cylinder { f, .. } | Surface::Cone { f, .. } => {
            let along = |z: Vec3| f.z.cross(z).norm() < 1e-9;
            if !along(pull) || !along(neutral.z) {
                return None;
            }
            let up = f.z.dot(pull) > 0.0;
            let h = (neutral.o - f.o).dot(f.z);
            let (r, from) = match &face.surface {
                Surface::Cone { r, sin, cos, .. } => (r + h * sin / cos, atan2(*sin, *cos)),
                Surface::Cylinder { r, .. } => (*r, 0.0),
                _ => unreachable!(),
            };
            let base = f.at(f.o + f.z * h);
            let base = if up { base } else { base.flipped() };
            (r > 10.0 * crate::TOL).then_some(Change::Taper {
                f: base,
                r,
                from: if up { from } else { -from },
                to: if face.sense { -angle } else { angle },
            })
        }
        _ => None,
    }
}

/// Takes faces away and lets the ones around them grow until they meet. This
/// removes holes, pockets, bosses, chamfers and rounds when all faces of the
/// feature are named.
pub fn delete_faces(body: &Body, faces: &[FaceId]) -> Result<Body> {
    known(body, faces.iter().copied())?;
    if faces.len() == body.face_count() {
        return Err(DirectError::Vanishes);
    }
    let [first, second] = heal::ORDER;
    // A round at the mouth of a hole is a ring with an edge on each side. Closing both
    // by themselves goes well for the faces next to it, and only the finished body shows
    // that the hole has lost its end. Then the two edges are drawn together instead.
    delete_by(body, faces, [first, second])
        .or_else(|why| delete_by(body, faces, [second, first]).map_err(|_| why))
}

fn delete_by(body: &Body, faces: &[FaceId], ways: [heal::Way; 2]) -> Result<Body> {
    let mut w = Web::new(body, faces.iter().map(|&f| (f, Change::Still)).collect());
    w.survey();
    let set: Vec<u32> = (0..faces.len() as u32).collect();
    for part in w.islands(&set) {
        w.heal(&part, 1.0, 1.0, ways)?;
    }
    if let Some(&(e, flaw, _)) = w.solve(1.0).first() {
        return Err(w.refusal(e, flaw));
    }
    finish(body, &mut w, faces)
}

/// The faces, and all that can be reached from them across edges where faces
/// pass smoothly into each other, in the order they are found.
pub fn with_smooth_neighbours(body: &Body, faces: &[FaceId]) -> Vec<FaceId> {
    let mut out: Vec<FaceId> = Vec::new();
    let mut seen: std::collections::HashSet<FaceId> = Default::default();
    out.extend(faces.iter().filter(|&&f| body.get_face(f).is_some() && seen.insert(f)));
    let mut i = 0;
    while i < out.len() {
        let id = out[i];
        for fin in body.face(id).fins() {
            let e = body.edge(fin.edge);
            let g = e.mate(fin.fwd).face;
            let p = e.geom.mid();
            let (m, n) = (body.face(id).normal(p), body.face(g).normal(p));
            if m.cross(n).norm() < 1e-4 && m.dot(n) > 0.0 && seen.insert(g) {
                out.push(g);
            }
        }
        i += 1;
    }
    out
}

/// A point of a face.
fn some_point(body: &Body, f: FaceId) -> Point {
    let face = body.face(f);
    verify::point_inside(body, f).unwrap_or_else(|| match face.fins().next() {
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
    // Without this the face would count as one that shrinks away.
    let free = |c: &&(FaceId, Change)| {
        matches!(c.1, Change::Offset(_)) && matches!(body.face(c.0).surface, Surface::Nurbs(_))
    };
    if let Some(c) = changes.iter().find(free) {
        return Err(DirectError::FreeForm(c.0));
    }
    let mut w = Web::new(body, changes);
    for &t in turned {
        let f = w.face(t);
        w.faces[f as usize].sense ^= true;
    }
    w.survey();
    w.settle()?;
    finish(body, &mut w, &[])
}

/// Also false for a box with an end that is not a number.
fn within_reach(b: &Aabb) -> bool {
    b.min.is_finite() && b.max.is_finite() && b.max_abs() <= crate::REACH
}

/// Makes the new body and checks it. The faces in `asked` were meant to go.
fn finish(body: &Body, w: &mut Web, asked: &[FaceId]) -> Result<Body> {
    if let Some(id) = w.unplaced().or_else(|| w.torn_corner()) {
        return Err(DirectError::Torn(id));
    }
    let lost = w.lost();
    let (out, touched) = w.commit();
    if out.is_empty() {
        return Err(DirectError::Vanishes);
    }
    if let Some(t) = touched.iter().find(|t| !within_reach(&out.face_bbox(t.id))) {
        return Err(DirectError::TooFar(t.id));
    }
    let rings = w.faces.iter().filter(|p| matches!(p.old.surface, Surface::Torus { .. }));
    for id in rings.map(|p| p.id).filter(|id| !asked.contains(id)) {
        if !verify::keeps_turns(body, &out, id) {
            return Err(DirectError::Torn(id));
        }
    }
    verify(Some(body), &out, &touched, &lost, |_, _| false)?;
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
            Fault::Nothing => DirectError::Vanishes,
        }
    }
}
