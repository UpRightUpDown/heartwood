//! Triangle meshes of bodies.
//!
//! Every edge is sampled once and both of its faces use the same points, so a
//! mesh of a valid body is closed by construction. Faces are triangulated in
//! the parameters of their surface with exact predicates. The result does not
//! depend on the number of threads.

mod bend;
mod cut;
pub mod export;
mod face;
mod free;
mod height;
mod over;
mod refine;
mod rows;
mod steps;
mod sure;
pub mod triangulate;
mod vertices;

use crate::geom::{Curve, Surface};
use crate::math::{Point, Vec3, powi, sin_cos};
use crate::topo::{Body, EdgeGeom, EdgeId, Face, FaceId};
use bend::{Shape, shape};
use face::{Part, Shared, Work, mesh_face};
use std::f64::consts::FRAC_PI_2;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use steps::{Reach, Steps};

/// How closely a mesh follows the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshOptions {
    /// Largest distance between a triangle and the true surface. This is a
    /// promise and not an estimate: every triangle is held against a bound that
    /// is never too small, see [`Mesh::deviation`]. Where an edge has a gap, one
    /// and a half times that comes on top.
    pub chord: f64,
    /// Largest turn from one point of an edge to the next, in radians. Quarter
    /// turns are always split off.
    pub angle: f64,
}

impl Default for MeshOptions {
    fn default() -> Self {
        MeshOptions {
            chord: 0.01,
            angle: 0.5,
        }
    }
}

/// Triangles with their corners anticlockwise when seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// Points, shared by all triangles that meet there.
    pub positions: Vec<[f64; 3]>,
    /// Outward unit normals of the true surface. A point on an edge has one for
    /// each face.
    pub normals: Vec<[f32; 3]>,
    /// Corners as indices into `positions`.
    pub triangles: Vec<[u32; 3]>,
    /// Normals at the corners as indices into `normals`.
    pub triangle_normals: Vec<[u32; 3]>,
    pub face_of_triangle: Vec<FaceId>,
    /// Faces whose boundary crosses itself, or could not be followed within
    /// the tolerance. They are covered by triangles that keep the mesh closed
    /// but may overlap.
    pub bad_faces: Vec<FaceId>,
    /// Bound of the distance between the triangles and the true surfaces. It is
    /// at most the chord height that was asked for, with two exceptions. Edges are
    /// where their curves are, and in an imported body these can be further off
    /// their surfaces than the chord height. And in a free-form face whose
    /// parameters run very unevenly along an edge, or stand still there, a few times
    /// more points on that edge may not be enough to show that the triangles are
    /// close. The number tells in both cases. Bad faces do not count.
    ///
    /// There is one place where this is not a bound: triangles across a line at
    /// which a free-form surface has a crease. It goes by a few points of the
    /// surface there, and an allowance for what lies between them.
    pub deviation: f64,
}

/// The points of an edge: its ends and the run of points between them.
#[derive(Clone, Copy, Debug)]
struct Samples {
    v: [u32; 2],
    first: u32,
    n: u32,
    /// Centre, axis and radius of an edge that is a full circle, kept here so
    /// that the many round walls of a part need not look up their edges.
    circle: Option<(Vec3, Vec3, f64)>,
}

/// The most points that a mesh may have, unless the caller sets a limit of their own.
/// A program with 32-bit addresses has no room for more than a tenth of it.
pub const MOST_POINTS: usize = if cfg!(target_pointer_width = "32") { 5_000_000 } else { 50_000_000 };

/// There is no mesh, because it would have more points than allowed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TooManyPoints;

impl std::fmt::Display for TooManyPoints {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the mesh would have more points than allowed")
    }
}
impl std::error::Error for TooManyPoints {}

thread_local! {
    static WORK: std::cell::Cell<Work> = std::cell::Cell::default();
}

/// Memory is taken at once for at most this many triangles, and later as they come.
const MOST_RESERVED: usize = 1 << 22;

/// Work below this many points is not worth handing to other threads.
#[cfg(feature = "parallel")]
const SPLIT: usize = 6000;

/// Triangulates a body.
///
/// A face can fail when its polygons cross, which happens where two edges run
/// closer together than the chord tolerance. The edges of such faces are then
/// sampled more finely, a few times over, before the face is reported.
///
/// A mesh that would have more than [`MOST_POINTS`] is not made. All faces are bad
/// then, there are no triangles, and the deviation is infinite. [`mesh_within`] gives
/// an error instead.
pub fn mesh(body: &Body, opt: &MeshOptions) -> Mesh {
    mesh_within(body, opt, MOST_POINTS).unwrap_or_else(|_| Mesh::missing(body))
}

/// Same as [`mesh`], with an error when the mesh would have more than about `most`
/// points. Every step of the work counts its points before it makes them. So this ends
/// for every body, also where a surface bends without limit.
pub fn mesh_within(body: &Body, opt: &MeshOptions, most: usize) -> Result<Mesh, TooManyPoints> {
    let mut out = Mesh::default();
    run(body, opt, cfg!(feature = "parallel"), most, &mut out)?;
    Ok(out)
}

/// Same as [`mesh`], on the calling thread only.
pub fn mesh_serial(body: &Body, opt: &MeshOptions) -> Mesh {
    let mut out = Mesh::default();
    mesh_into(body, opt, &mut out);
    out
}

/// Same as [`mesh_serial`], in the memory of an earlier mesh. Touching fresh
/// memory takes a good part of the time for a large mesh, so this pays when a
/// body is meshed again after every change.
pub fn mesh_into(body: &Body, opt: &MeshOptions, out: &mut Mesh) {
    if run(body, opt, false, MOST_POINTS, out).is_err() {
        *out = Mesh::missing(body);
    }
}

fn run(
    body: &Body,
    opt: &MeshOptions,
    parallel: bool,
    most: usize,
    out: &mut Mesh,
) -> Result<(), TooManyPoints> {
    assert!(
        opt.chord > 0.0 && opt.angle > 0.0,
        "mesh tolerances must be positive"
    );
    let mut finer: Vec<Finer> = Vec::new();
    let mut wide = attempt(body, opt, &finer, parallel, most, out)?;
    for _ in 0..4 {
        if out.bad_faces.is_empty() && wide.is_empty() {
            break;
        }
        finer.resize(body.edges.capacity(), Finer::default());
        for f in &out.bad_faces {
            for fin in body.face(*f).fins() {
                finer[fin.edge.0 as usize].level += 1;
            }
        }
        // Points along an edge are placed by how it bends at a few places. That
        // is no bound, and what is a little too far needs steps that are a little
        // shorter. An edge with few of them only changes by a whole step.
        for (f, high) in &wide {
            for fin in body.face(*f).fins() {
                finer[fin.edge.0 as usize].part *= 0.8 / high;
            }
        }
        let mut next = Mesh::default();
        // Edges that are too fine for the limit say nothing about the mesh at hand.
        let Ok(more) = attempt(body, opt, &finer, parallel, most, &mut next) else { break };
        if next.bad_faces.len() > out.bad_faces.len() {
            break;
        }
        (*out, wide) = (next, more);
    }
    Ok(())
}

/// How much closer than usual the points of an edge have to be.
#[derive(Clone, Copy)]
struct Finer {
    /// Each level makes steps about a third as long.
    level: u8,
    /// Part of the chord height that is used.
    part: f64,
}

impl Default for Finer {
    fn default() -> Finer {
        Finer { level: 0, part: 1.0 }
    }
}

/// Returns the faces that are further from their surfaces than allowed because
/// of the edges around them, and how far that is in parts of the chord height.
#[cfg_attr(not(feature = "parallel"), allow(unused_labels))]
fn attempt(
    body: &Body,
    opt: &MeshOptions,
    finer: &[Finer],
    parallel: bool,
    most: usize,
    out: &mut Mesh,
) -> Result<Vec<(FaceId, f64)>, TooManyPoints> {
    let angle = opt.angle.min(FRAC_PI_2);
    let mut pos = std::mem::take(&mut out.positions);
    let faces: Vec<FaceId> = body.faces().map(|(id, _)| id).collect();
    let shapes = shapes(body, &faces, parallel);
    let most = most.min(u32::MAX as usize / 2);
    let edges = sample_edges(body, &shapes, opt.chord, angle, finer, parallel, most, &mut pos)
        .ok_or(TooManyPoints)?;
    // Points of the mesh so far, without those that a face has made and dropped again.
    // Threads add to it in any order, but in the end it is the same sum. So whether it
    // is above the limit does not depend on them, nor whether one face is on its own.
    let made = AtomicUsize::new(pos.len());
    // Every point of an edge is on the rim of two faces.
    let total = 2 * (pos.len() + faces.len());
    let sh = Shared {
        body,
        edges: &edges,
        pos: &pos,
        shapes: &shapes,
        chord: opt.chord,
        angle,
    };
    let work = |faces: &[FaceId], weight: usize, mut part: Part| {
        // Only a guess, so a very large one is not worth its memory.
        let weight = weight.min(2 * most).min(MOST_RESERVED);
        part.normals.reserve(weight / 2);
        part.tris.reserve(weight);
        part.tri_normals.reserve(weight);
        part.faces.reserve(weight);
        let mut w = WORK.take();
        for &f in faces {
            if made.load(Relaxed) > most {
                break;
            }
            let before = part.points.len();
            part.most = before + most;
            mesh_face(&sh, f, body.face(f), &mut part, &mut w);
            made.fetch_add(if part.full { most + 1 } else { part.points.len() - before }, Relaxed);
        }
        WORK.set(w);
        part
    };
    let parts: Vec<Part> = 'parts: {
        #[cfg(feature = "parallel")]
        if parallel && total + inner_total(body, &shapes, opt.chord, angle) > SPLIT {
            use rayon::prelude::*;
            let weight = |f: &FaceId| {
                let face = body.face(*f);
                let rim: usize = face
                    .fins()
                    .map(|x| edges[x.edge.0 as usize].n as usize + 1)
                    .sum();
                let shape = shapes.get(f.0 as usize);
                rim + 2 * face.loops.len() + inner_points(face, shape, opt.chord, angle, rim)
            };
            let weights: Vec<usize> = faces.iter().map(weight).collect();
            let mut runs = Vec::new();
            let (mut from, mut sum) = (0, 0);
            for (i, w) in weights.iter().enumerate() {
                sum += w;
                if sum > SPLIT / 2 || i + 1 == faces.len() {
                    runs.push((&faces[from..=i], sum));
                    (from, sum) = (i + 1, 0);
                }
            }
            break 'parts runs
                .into_par_iter()
                .map(|(f, w)| work(f, w, Part::default()))
                .collect();
        }
        let _ = parallel;
        let mut part = Part {
            points: Vec::new(),
            normals: std::mem::take(&mut out.normals),
            tris: std::mem::take(&mut out.triangles),
            tri_normals: std::mem::take(&mut out.triangle_normals),
            faces: std::mem::take(&mut out.face_of_triangle),
            bad: std::mem::take(&mut out.bad_faces),
            ..Part::default()
        };
        part.normals.clear();
        part.tris.clear();
        part.tri_normals.clear();
        part.faces.clear();
        part.bad.clear();
        vec![work(&faces, total, part)]
    };
    if made.load(Relaxed) > most {
        return Err(TooManyPoints);
    }
    let high = parts.iter().fold(0.0, |a: f64, p| a.max(p.high));
    let wide = parts.iter().flat_map(|p| p.wide.iter().copied()).collect();
    if parts.len() == 1 {
        let p = parts.into_iter().next().unwrap();
        pos.extend_from_slice(&p.points);
        out.normals = p.normals;
        out.triangles = p.tris;
        out.triangle_normals = p.tri_normals;
        out.face_of_triangle = p.faces;
        out.bad_faces = p.bad;
    } else {
        join(out, &mut pos, &parts);
    }
    out.positions = pos;
    out.deviation = high;
    Ok(wide)
}

/// Puts the parts one after the other and renumbers what they made.
fn join(out: &mut Mesh, pos: &mut Vec<[f64; 3]>, parts: &[Part]) {
    out.normals.clear();
    out.bad_faces.clear();
    let edge_points = pos.len() as u32;
    let sum = |f: fn(&Part) -> usize| parts.iter().map(f).sum::<usize>();
    let tris = sum(|p| p.tris.len());
    pos.reserve(sum(|p| p.points.len()));
    out.normals.reserve(sum(|p| p.normals.len()));
    out.triangles = vec![[0; 3]; tris];
    out.triangle_normals = vec![[0; 3]; tris];
    out.face_of_triangle = vec![FaceId(0); tris];
    let mut jobs = Vec::with_capacity(parts.len());
    let (mut a, mut b, mut c) = (
        &mut out.triangles[..],
        &mut out.triangle_normals[..],
        &mut out.face_of_triangle[..],
    );
    for p in parts {
        let (dp, dn) = (pos.len() as u32 - edge_points, out.normals.len() as u32);
        pos.extend_from_slice(&p.points);
        out.normals.extend_from_slice(&p.normals);
        out.bad_faces.extend_from_slice(&p.bad);
        let n = p.tris.len();
        let (x, y, z);
        (x, a) = a.split_at_mut(n);
        (y, b) = b.split_at_mut(n);
        (z, c) = c.split_at_mut(n);
        jobs.push((p, dp, dn, x, y, z));
    }
    let copy = |(p, dp, dn, x, y, z): (&Part, u32, u32, &mut [_], &mut [_], &mut [FaceId])| {
        for (to, t) in x.iter_mut().zip(&p.tris) {
            *to = t.map(|i| if i < edge_points { i } else { i + dp });
        }
        for (to, t) in y.iter_mut().zip(&p.tri_normals) {
            *to = t.map(|i| i + dn);
        }
        z.copy_from_slice(&p.faces);
    };
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        jobs.into_par_iter().for_each(copy);
    }
    #[cfg(not(feature = "parallel"))]
    jobs.into_iter().for_each(copy);
}

/// The kinds of the free-form faces by face number, or nothing when there are
/// no such faces.
fn shapes(body: &Body, faces: &[FaceId], parallel: bool) -> Vec<Shape> {
    let free = |f: &FaceId| body.face(*f).surface.free();
    if faces.iter().all(|f| free(f).is_none()) {
        return Vec::new();
    }
    let mut out = vec![Shape::Flat; body.faces.capacity()];
    let look = |f: &FaceId| (f.0 as usize, free(f).map_or(Shape::Flat, shape));
    #[cfg(feature = "parallel")]
    if parallel && faces.len() > 64 {
        use rayon::prelude::*;
        let all: Vec<_> = faces.par_iter().map(look).collect();
        all.into_iter().for_each(|(i, s)| out[i] = s);
        return out;
    }
    let _ = parallel;
    faces.iter().map(look).for_each(|(i, s)| out[i] = s);
    out
}

/// Whether a face bends both ways, so that it needs points inside.
fn doubly_curved(face: &Face, shape: Option<&Shape>) -> bool {
    match &face.surface {
        Surface::Sphere { .. } | Surface::Torus { .. } => true,
        Surface::Nurbs(_) => shape == Some(&Shape::Curved),
        _ => false,
    }
}

/// The most points that are guessed for one face, so that the sum over all faces is a
/// number. The guess has no limit when the chord height is far too small.
#[cfg(feature = "parallel")]
const MOST_GUESS: f64 = 1e8;

/// Roughly how many points the inside of a face needs.
#[cfg(feature = "parallel")]
fn inner_points(face: &Face, shape: Option<&Shape>, chord: f64, angle: f64, rim: usize) -> usize {
    let arc = |r: f64| crate::geom::curve::arc_step(r, 0.5 * chord, angle);
    let full = match &face.surface {
        // The boundary says little here, since a patch with straight edges can
        // be as bumpy as any. A point takes several times as long as on other
        // surfaces, which counts too.
        Surface::Nurbs(s) if shape == Some(&Shape::Curved) => {
            return (bend::bulk(s) / chord).min(MOST_GUESS) as usize;
        }
        Surface::Sphere { r, .. } => 13.0 / crate::math::sq(arc(*r)),
        Surface::Torus { major, minor, .. } => 40.0 / (arc(major + minor) * arc(*minor)),
        _ => return 0,
    };
    let full = full.min(MOST_GUESS) as usize;
    if rim == 0 { full } else { full.min(rim * rim / 8) }
}

/// Points inside all faces, or enough of them to make splitting worthwhile.
#[cfg(feature = "parallel")]
fn inner_total(body: &Body, shapes: &[Shape], chord: f64, angle: f64) -> usize {
    let mut sum = 0;
    for (id, f) in body.faces() {
        sum += inner_points(
            f,
            shapes.get(id.0 as usize),
            chord,
            angle,
            if f.loops.is_empty() { 0 } else { 200 },
        );
        if sum > SPLIT {
            break;
        }
    }
    sum
}

/// Points along an edge, close enough together to draw it. The first and the
/// last are its ends, and are the same for an edge that closes on itself.
pub fn edge_line(g: &EdgeGeom, opt: &MeshOptions) -> Vec<Point> {
    let reach = Reach { chord: opt.chord, angle: opt.angle, least: 0.0 };
    let ring = g.start().dist(g.end()) <= crate::TOL;
    let mut out = Vec::new();
    if !ring {
        out.push(g.start());
    }
    let add = |p| {
        out.push(p);
        out.len() < MOST_POINTS
    };
    Steps::default().walk(&g.curve, [g.t0, g.t1], reach, ring, |_, _| 0.0, add);
    out.push(g.end());
    out
}

/// Cosines and sines of evenly spaced angles. Bodies repeat the same circles,
/// and looking the values up gives the same bits as computing them.
#[derive(Default)]
struct Turns {
    /// Number of steps, first and last angle, and the values.
    known: Vec<Turn>,
}

type Turn = (usize, f64, f64, Vec<(f64, f64)>);

impl Turns {
    fn get(&mut self, n: usize, t0: f64, t1: f64) -> &[(f64, f64)] {
        let i = self
            .known
            .iter()
            .position(|k| (k.0, k.1, k.2) == (n, t0, t1));
        let i = i.unwrap_or_else(|| {
            if self.known.len() == 16 {
                self.known.clear();
            }
            let at = |i: usize| {
                let (s, c) = sin_cos(t0 + (t1 - t0) * i as f64 / n as f64);
                (c, s)
            };
            self.known.push((n, t0, t1, (0..n).map(at).collect()));
            self.known.len() - 1
        });
        &self.known[i].3
    }
}

/// Fills `pos` with the points of all edges that bound a face. Vertices come
/// first, then the inner points of each edge in turn. The result is indexed by
/// edge number. Nothing when there are more than `most` points.
#[cfg_attr(not(feature = "parallel"), allow(unused_labels))]
#[allow(clippy::too_many_arguments)]
fn sample_edges(
    body: &Body,
    shapes: &[Shape],
    chord: f64,
    angle: f64,
    finer: &[Finer],
    parallel: bool,
    most: usize,
    pos: &mut Vec<[f64; 3]>,
) -> Option<Vec<Samples>> {
    pos.clear();
    let none = Samples {
        v: [u32::MAX; 2],
        first: 0,
        n: 0,
        circle: None,
    };
    let mut edges = vec![none; body.edges.capacity()];
    let mut vert = vec![u32::MAX; body.verts.capacity()];
    let mut ids: Vec<EdgeId> = Vec::with_capacity(body.edge_count());
    for (id, e) in body.edges() {
        if e.uses.is_empty() {
            continue;
        }
        ids.push(id);
        if let (true, Curve::Circle { f, r }) = (e.is_ring(), &e.geom.curve) {
            edges[id.0 as usize].circle = Some((f.o, f.z, *r));
        }
        for k in 0..2 {
            if e.v[k].is_some() {
                let v = &mut vert[e.v[k].0 as usize];
                if *v == u32::MAX {
                    *v = pos.len() as u32;
                    let p = body.vertex(e.v[k]).p;
                    pos.push([p.x, p.y, p.z]);
                }
                edges[id.0 as usize].v[k] = *v;
            }
        }
    }
    // Appends the points of some edges and the number of points of each. Returns
    // whether there was room for them.
    let sample = |ids: &[EdgeId], pos: &mut Vec<[f64; 3]>, count: &mut Vec<u32>| {
        let mut turns = Turns::default();
        let mut steps = Steps::default();
        let start = pos.len();
        for (i, &id) in ids.iter().enumerate() {
            if i == 32 {
                // The first edges tell how much room the others need.
                pos.reserve((pos.len() - start) / 32 * (ids.len() - i) * 9 / 8);
            }
            let e = body.edge(id);
            let g = &*e.geom;
            // Half the chord height is left for the other direction where the
            // face bends both ways.
            let round = e.uses.iter().any(|u| {
                body.get_face(u.face)
                    .is_some_and(|f| doubly_curved(f, shapes.get(u.face.0 as usize)))
            });
            let Finer { level, part } = finer.get(id.0 as usize).copied().unwrap_or_default();
            let level = level as u32;
            let fine = powi(0.125, level) * part;
            let chord = if round { 0.5 * chord } else { chord } * fine;
            let angle = angle * fine.sqrt();
            // A face may twist along an edge that is straight, and a loop of two
            // edges needs more than two points to have a left and a right side.
            let least = if level > 0 && round {
                powi(3.0, level) / (g.t1 - g.t0)
            } else {
                0.0
            };
            // A ring keeps its first point, other edges end in vertices.
            let ring = e.is_ring() as usize;
            let from = pos.len();
            match &g.curve {
                Curve::Line { .. } if ring == 0 && least == 0.0 => {}
                Curve::Circle { f, r } => {
                    // The slack below makes steps longer by up to 1e-9, and
                    // rounding adds a little more.
                    let step = crate::geom::curve::arc_step(*r, chord * (1.0 - 1e-8), angle);
                    let n = ((g.t1 - g.t0) / step - 1e-9).ceil().max(1.0) as usize;
                    let n = n.max((least * (g.t1 - g.t0)).round() as usize);
                    let turns = turns.get(n, g.t0, g.t1);
                    let (o, x, y) = (f.o, f.x * *r, f.y * *r);
                    pos.extend(turns[1 - ring..].iter().map(|&(c, s)| {
                        let p: Vec3 = o + x * c + y * s;
                        [p.x, p.y, p.z]
                    }));
                }
                curve => {
                    let reach = Reach {
                        chord,
                        angle,
                        least,
                    };
                    let add = |p: Vec3| {
                        pos.push([p.x, p.y, p.z]);
                        pos.len() <= most
                    };
                    // On faces that bend both ways the edges have half the
                    // chord height, and need not be looked at again.
                    let sides = e.uses.iter().filter_map(|u| body.get_face(u.face));
                    let over = |p: Point, q: Point| {
                        let once = |f: &Face| match &f.surface {
                            s @ (Surface::Cylinder { .. } | Surface::Cone { .. }) => height::edge(s, p, q),
                            _ => 0.0,
                        };
                        sides.clone().map(once).fold(0.0, f64::max)
                    };
                    steps.walk(curve, [g.t0, g.t1], reach, ring == 1, over, add);
                }
            }
            count.push((pos.len() - from) as u32);
            if pos.len() > most {
                return false;
            }
        }
        true
    };
    let mut at = pos.len() as u32;
    let mut count = Vec::with_capacity(ids.len());
    'done: {
        #[cfg(feature = "parallel")]
        if parallel && ids.len() > 256 {
            use rayon::prelude::*;
            let parts: Vec<_> = ids
                .par_chunks(128)
                .map(|ids| {
                    let (mut pos, mut count) = (Vec::new(), Vec::new());
                    sample(ids, &mut pos, &mut count);
                    (pos, count)
                })
                .collect();
            let all: usize = parts.iter().map(|p| p.0.len()).sum();
            if pos.len() + all > most {
                return None;
            }
            pos.reserve(all);
            for (p, c) in parts {
                pos.extend_from_slice(&p);
                count.extend_from_slice(&c);
            }
            break 'done;
        }
        let _ = parallel;
        if !sample(&ids, pos, &mut count) {
            return None;
        }
    }
    for (id, n) in ids.iter().zip(count) {
        let e = &mut edges[id.0 as usize];
        if e.v[0] == u32::MAX && n > 0 {
            (e.v, e.first, e.n) = ([at; 2], at + 1, n - 1);
        } else {
            (e.first, e.n) = (at, n);
        }
        at += n;
    }
    Some(edges)
}

impl Mesh {
    /// What stands for a mesh that was not made.
    fn missing(body: &Body) -> Mesh {
        let bad_faces = body.faces().map(|f| f.0).collect();
        Mesh { bad_faces, deviation: f64::INFINITY, ..Mesh::default() }
    }

    pub fn corners(&self, t: usize) -> [Vec3; 3] {
        self.triangles[t].map(|i| {
            let p = self.positions[i as usize];
            Vec3::new(p[0], p[1], p[2])
        })
    }

    /// Whether every triangle edge is matched by its opposite: each pair of
    /// points is joined as often in one direction as in the other, and no
    /// triangle uses a point twice.
    pub fn is_closed(&self) -> bool {
        let key = |a: u32, b: u32| (a as u64) << 32 | b as u64;
        let (mut there, mut back) = (Vec::new(), Vec::new());
        for t in &self.triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if a == b {
                    return false;
                }
                if a < b {
                    there.push(key(a, b))
                } else {
                    back.push(key(b, a))
                }
            }
        }
        there.sort_unstable();
        back.sort_unstable();
        there == back
    }

    /// Enclosed volume. Only meaningful for a closed mesh.
    pub fn volume(&self) -> f64 {
        let Some(o) = self.positions.first().map(|p| Vec3::new(p[0], p[1], p[2])) else {
            return 0.0;
        };
        let six: f64 = (0..self.triangles.len())
            .map(|t| {
                let [a, b, c] = self.corners(t).map(|p| p - o);
                a.dot(b.cross(c))
            })
            .sum();
        six / 6.0
    }

    pub fn area(&self) -> f64 {
        (0..self.triangles.len())
            .map(|t| {
                let [a, b, c] = self.corners(t);
                0.5 * (b - a).cross(c - a).norm()
            })
            .sum()
    }
}

#[cfg(test)]
mod tests;
