//! From bodies to pieces of lines: every edge and outline, cut where the sheets beside it
//! change, with the number of sheets of the front to its left and right.

use super::arc::{Arc, cut};
use super::eye::Eye;
use super::look::{Flips, Look, Turn};
use super::rim::{Path, Piece, rims, sheets_left};
use super::{DrawError, From, Kind};
use crate::geom::Surface;
use crate::math::{Aabb, Frame};
use crate::topo::{Body, Edge, EdgeId, FaceId};
use crate::{Placed, TOL, par};
use smallvec::SmallVec;

/// Faces meet smoothly at an edge if their normals differ by less than this, in radian.
/// Faces that were made to touch do so to about 1e-7 in files of other programs, and a
/// bend of a hundredth of a degree is below what anybody draws.
const SMOOTH: f64 = 2e-4;

pub(super) struct Part<'a> {
    pub body: &'a Body,
    pub eye: Eye,
    /// The number of its first face among the faces of all bodies.
    pub first: u32,
}

/// A curve that lines of the drawing are cut from.
pub(super) struct Source {
    pub part: u32,
    pub from: From,
    pub path: Path,
    pub kind: Kind,
    /// Its pieces.
    pub arcs: std::ops::Range<u32>,
}

pub(super) struct Scene<'a> {
    pub parts: Vec<Part<'a>>,
    /// How each face lies to the viewer. `None` for numbers that are not in use.
    pub looks: Vec<Option<Look>>,
    pub sources: Vec<Source>,
    pub arcs: Vec<Arc>,
}

/// What one edge or face adds.
struct Made {
    from: From,
    kind: Kind,
    path: Path,
    arcs: Vec<Arc>,
}

pub(super) fn build<'a>(
    bodies: &'a [Placed],
    picture: &Frame,
    size: f64,
) -> Result<Scene<'a>, DrawError> {
    let mut scene =
        Scene { parts: Vec::new(), looks: Vec::new(), sources: Vec::new(), arcs: Vec::new() };
    for (k, placed) in bodies.iter().enumerate() {
        let body: &Body = placed.original();
        let eye = Eye::new(picture, placed.at());
        let part = Part { body, eye, first: scene.looks.len() as u32 };
        add(&mut scene, k as u32, &part, size / eye.scale)?;
        scene.parts.push(part);
    }
    Ok(scene)
}

fn add(scene: &mut Scene, k: u32, part: &Part, size: f64) -> Result<(), DrawError> {
    let (body, eye) = (part.body, &part.eye);
    let far = body.bbox().max_abs();
    let edges: Vec<(EdgeId, &Edge)> = body.edges().collect();
    if let Some((id, _)) =
        edges.iter().find(|(_, e)| e.uses.len() != 2 || e.uses[0].fwd == e.uses[1].fwd)
    {
        return Err(DrawError::Open { body: k as usize, edge: *id });
    }
    let faces: Vec<FaceId> = body.faces().map(|f| f.0).collect();
    let count = faces.last().map_or(0, |f| f.0 as usize + 1);
    // The outline of a free-form surface may need another tiny shift of the direction.
    // Then the edges around it have to be asked again, so this is all done together.
    let mut attempts = vec![0usize; count];
    'again: for _ in 0..5 {
        let mut looks: Vec<Option<Look>> = vec![None; count];
        for f in &faces {
            let i = f.0 as usize;
            looks[i] = Some(Look::new(body.face(*f), eye, size, far, attempts[i]));
        }
        let look = |f: FaceId| {
            looks[f.0 as usize]
                .as_ref()
                .ok_or(DrawError::Open { body: k as usize, edge: EdgeId(0) })
        };
        let flips: Vec<Option<[Flips; 2]>> = {
            let all = par::map(&edges, 500, |(_, e)| {
                let ends = e.v.map(|v| body.get_vertex(v).map(|v| v.p));
                let of = |fwd: bool| {
                    let u = if e.uses[0].fwd == fwd { e.uses[0] } else { e.uses[1] };
                    look(u.face).map(|l| l.flips(body, u.face, &e.geom, ends))
                };
                Some([of(true).ok()?, of(false).ok()?])
            });
            let mut by_id = vec![None; edges.last().map_or(0, |e| e.0.0 as usize + 1)];
            for ((id, _), f) in edges.iter().zip(all) {
                by_id[id.0 as usize] = f;
            }
            by_id
        };
        let none = Flips::default();
        let curved: Vec<FaceId> = faces
            .iter()
            .copied()
            .filter(|f| looks[f.0 as usize].is_some_and(|l| l.turn == Turn::Both))
            .collect();
        let found = par::map(&curved, 5_000, |f| {
            let l = look(*f).map_err(|_| super::rim::Lost)?;
            rims(body, *f, l, eye.w, |e, fwd| {
                flips[e].as_ref().map_or(&none, |x| &x[!fwd as usize])
            })
        });
        if std::env::var("TRACE").is_ok() {
            for (f, r) in curved.iter().zip(&found) {
                for fin in body.face(*f).fins() { eprintln!("face {f:?} edge {:?} {} flips {:?}", fin.edge, fin.fwd, flips[fin.edge.0 as usize].as_ref().map(|x| x[!fin.fwd as usize].clone())); }
                for p in r.iter().flatten() { eprintln!("  piece {:.5}..{:.5} from {:?} to {:?} cusps {:?}", p.t0, p.t1, p.path.eval(p.t0), p.path.eval(p.t1), p.cusps); }
            }
        }
        let mut lost = false;
        for (f, r) in curved.iter().zip(&found) {
            if r.is_err() {
                let i = f.0 as usize;
                attempts[i] += 1;
                lost = true;
                if attempts[i] > 3 || body.face(*f).surface.free().is_none() {
                    return Err(DrawError::Outline { body: k as usize, face: *f });
                }
            }
        }
        if lost {
            continue 'again;
        }
        let made = par::map(&edges, 1_000, |(id, e)| {
            edge(part, &looks, *id, e, flips[id.0 as usize].as_ref())
        });
        let rims: Vec<(FaceId, Vec<Piece>)> =
            curved.iter().copied().zip(found.into_iter().map(|r| r.unwrap_or_default())).collect();
        let outlines = par::map(&rims, 5_000, |(f, pieces)| {
            pieces.iter().map(|p| outline(part, &looks, *f, p)).collect::<Vec<_>>()
        });
        for m in made.into_iter().chain(outlines.into_iter().flatten()) {
            if m.arcs.is_empty() {
                continue;
            }
            let (id, at) = (scene.sources.len() as u32, scene.arcs.len() as u32);
            scene.arcs.extend(m.arcs.into_iter().map(|a| Arc { source: id, ..a }));
            let arcs = at..scene.arcs.len() as u32;
            scene.sources.push(Source { part: k, from: m.from, path: m.path, kind: m.kind, arcs });
        }
        scene.looks.extend(looks);
        return Ok(());
    }
    let face = attempts.iter().position(|&a| a > 0).unwrap_or(0);
    Err(DrawError::Outline { body: k as usize, face: FaceId(face as u32) })
}

/// Whether the faces beside an edge continue each other smoothly.
fn is_smooth(body: &Body, e: &Edge) -> bool {
    let (f, g) = (body.face(e.uses[0].face), body.face(e.uses[1].face));
    let differ = |t: f64| {
        let p = e.geom.curve.eval(t);
        f.normal(p).angle(g.normal(p)) > SMOOTH
    };
    if let (Surface::Plane(a), Surface::Plane(b)) = (&f.surface, &g.surface) {
        let (a, b) = (if f.sense { a.z } else { -a.z }, if g.sense { b.z } else { -b.z });
        return a.angle(b) <= SMOOTH;
    }
    let (t0, t1) = (e.geom.t0, e.geom.t1);
    // One place shows nearly every sharp edge, and only smooth ones need them all.
    ![0.4831, 0.02, 0.21, 0.76, 0.98].iter().any(|x| differ(t0 + (t1 - t0) * x))
}

fn edge(
    part: &Part,
    looks: &[Option<Look>],
    id: EdgeId,
    e: &Edge,
    flips: Option<&[Flips; 2]>,
) -> Made {
    let path = Path::Curve(e.geom.curve.clone());
    let kind = if is_smooth(part.body, e) { Kind::Smooth } else { Kind::Sharp };
    let mut made = Made { from: From::Edge(id), kind, path, arcs: Vec::new() };
    let Some([left, right]) = flips else { return made };
    let (t0, t1) = (e.geom.t0, e.geom.t1);
    // A face on the left of the edge as seen from outside is on its left in the picture
    // when it is in front.
    let faces = [true, false].map(|fwd| {
        let u = if e.uses[0].fwd == fwd { e.uses[0] } else { e.uses[1] };
        part.first + u.face.0
    });
    let mut stops: SmallVec<[f64; 6]> = SmallVec::new();
    stops.push(t0);
    stops.extend(left.at.iter().chain(&right.at).copied().filter(|t| *t > t0 && *t < t1));
    stops.push(t1);
    stops.sort_unstable_by(f64::total_cmp);
    let _ = looks;
    let mut forms = Vec::new();
    for w in stops.windows(2) {
        forms.clear();
        cut(&made.path, &part.eye, w[0], w[1], &mut forms);
        let mid = 0.5 * (w[0] + w[1]);
        let mut front = [left.front(mid) as i8, right.front(mid) as i8];
        let mut faces = faces;
        if part.eye.mirror {
            front.swap(0, 1);
            faces.swap(0, 1);
        }
        for (a, b, form, goes_on) in forms.drain(..) {
            let mut arc = Arc::new(0, a, b, form);
            (arc.front, arc.faces, arc.goes_on) = (front, faces, goes_on);
            made.arcs.push(arc);
        }
    }
    made
}

fn outline(part: &Part, looks: &[Option<Look>], id: FaceId, p: &Piece) -> Made {
    let mut made =
        Made { from: From::Face(id), kind: Kind::Outline, path: p.path.clone(), arcs: Vec::new() };
    let s = &part.body.face(id).surface;
    let out = looks[id.0 as usize].map_or(1.0, |l| l.out);
    let mut stops: SmallVec<[f64; 6]> = SmallVec::new();
    stops.push(p.t0);
    stops.extend(p.cusps.iter().copied());
    stops.push(p.t1);
    let mut forms = Vec::new();
    for w in stops.windows(2) {
        forms.clear();
        cut(&p.path, &part.eye, w[0], w[1], &mut forms);
        let left = sheets_left(&p.path, s, out, part.eye.w, w[0] + 0.4831 * (w[1] - w[0]));
        let front = if left != part.eye.mirror { [1, 0] } else { [0, 1] };
        for (a, b, form, goes_on) in forms.drain(..) {
            let mut arc = Arc::new(0, a, b, form);
            (arc.front, arc.goes_on) = (front, goes_on);
            arc.faces = [part.first + id.0, u32::MAX];
            made.arcs.push(arc);
        }
    }
    made
}

/// The box around all bodies, and how large the picture can be.
pub(super) fn extent(bodies: &[Placed]) -> (Aabb, f64) {
    let b = bodies.iter().fold(Aabb::EMPTY, |b, p| b.union(p.around()));
    (b, b.diagonal().max(TOL))
}
