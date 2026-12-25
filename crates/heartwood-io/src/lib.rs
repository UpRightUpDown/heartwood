//! What the command line and the C interface have in common: file formats by
//! name, reading a file whatever its format is, files that hold many versions,
//! meshes with a limit on their size, several meshes in one file, and saving
//! without harm to an old file.

#![forbid(unsafe_code)]

pub mod effect;
pub mod image;
mod read;
mod save;

pub use read::{Contents, ReadError, Versions, is_native, native, read, version};
pub use save::{load, save};

use heartwood::Placed;
use heartwood::geom::curve::arc_step;
use heartwood::geom::{Curve, Free, Surface};
use heartwood::math::Aabb;
use heartwood::math::vec::vec2;
use heartwood::mesh::{Mesh, MeshOptions, export, mesh_within};
use heartwood::topo::{Body, EdgeGeom, FaceId};
use heartwood_step::{Assembly, Place};
use std::borrow::Borrow;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;

/// The file formats that Heartwood writes. It reads the first two, and Parasolid files
/// too, which it does not write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// Its own, which keeps every bit of a body.
    Heartwood,
    Step,
    /// Binary STL.
    Stl,
    /// Text STL.
    StlText,
    Obj,
    Ply,
    /// Binary glTF.
    Glb,
}

impl Format {
    /// Whether a file of this format holds triangles instead of exact bodies.
    pub fn is_mesh(self) -> bool {
        !matches!(self, Format::Heartwood | Format::Step)
    }

    /// The format that belongs to the ending of a file name.
    pub fn from_path(path: &Path) -> Option<Format> {
        let ending = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match &ending[..] {
            "hw" => Format::Heartwood,
            "step" | "stp" | "p21" => Format::Step,
            "stl" => Format::Stl,
            "obj" => Format::Obj,
            "ply" => Format::Ply,
            "glb" => Format::Glb,
            _ => return None,
        })
    }
}

/// A number for a message. Very large and very small ones get an exponent
/// instead of hundreds of digits.
pub struct Number(pub f64);

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let x = self.0;
        if x == 0.0 || !x.is_finite() || (1e-4..1e9).contains(&x.abs()) {
            write!(f, "{x}")
        } else {
            write!(f, "{x:e}")
        }
    }
}

/// The kernel still gives the right volume for bodies this far from the origin.
/// Ten times farther it now and then gives a wrong body without noticing.
pub const REACH: f64 = 1e7;

/// What to say about a body that goes farther than [`REACH`].
pub fn reach_warning(body: &Body) -> Option<String> {
    let b = body.bbox();
    let far = [b.min, b.max].into_iter().map(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()));
    let far = far.fold(0.0, f64::max);
    let text = format!(
        "a body reaches {far:.1e} mm from the origin. Beyond {REACH:e} mm results can be wrong"
    );
    (far > REACH && !body.is_empty()).then_some(text)
}

/// The same for each solid of an assembly that is too far out in one of its places.
pub fn far_solids(a: &Assembly, placed: &[Place]) -> Vec<String> {
    let boxes: Vec<_> = a.solids.iter().map(|s| s.body.bbox()).collect();
    let mut far = vec![(REACH, None); boxes.len()];
    for p in placed.iter().filter(|p| !boxes[p.solid].is_empty()) {
        // A turned box can be larger than the box of the turned solid, so only
        // the solid itself tells.
        let ends = boxes[p.solid].corners().map(|c| p.motion.point(c));
        let most = ends.iter().flat_map(|c| [c.x, c.y, c.z]).fold(0.0, |m: f64, x| m.max(x.abs()));
        if most > far[p.solid].0 {
            far[p.solid] = (most, Some(p));
        }
    }
    far.into_iter().filter_map(|(_, p)| reach_warning(&a.body(p?))).collect()
}

/// The largest number of points that [`mesh`] agrees to make. Tolerances that
/// are too small by a few zeros would otherwise use up all memory.
pub const MOST_POINTS: f64 = heartwood::mesh::MOST_POINTS as f64;

/// The limit while a mesh is made that should have about `guess` points. The guess
/// is too small for a surface that wiggles between the places it looks at, but not by
/// this much. More points than that come from a surface that no mesh can follow.
fn most_points(guess: f64) -> usize {
    (1e6 + 20.0 * guess).min(MOST_POINTS) as usize
}

/// Why a body was not meshed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MeshError {
    /// A tolerance is zero, negative or not a number.
    Options,
    /// The kernel cannot split curves this finely. For this body the chord and
    /// the angle have to be at least this large.
    TooFine { chord: f64, angle: f64 },
    /// The mesh would have about this many points or more, which is above
    /// [`MOST_POINTS`] or far above what the shape should need.
    TooLarge(f64),
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            MeshError::Options => {
                write!(f, "the chord and angle of a mesh must be positive numbers")
            }
            MeshError::TooFine { chord, angle } => write!(
                f,
                "the mesh is too fine for a body with curves this large; \
                 the chord must be at least {chord:.1e} and the angle at least {angle:e}"
            ),
            MeshError::TooLarge(n) => write!(
                f,
                "the mesh would have about {:.0} million points or more; use a larger chord or angle",
                n / 1e6
            ),
        }
    }
}
impl std::error::Error for MeshError {}

/// Triangulates a body, unless the options are wrong or ask for a mesh that is
/// too large.
pub fn mesh(body: &Body, opt: &MeshOptions) -> Result<Mesh, MeshError> {
    let most = most_points(size(body, opt)?);
    mesh_within(body, opt, most).map_err(|_| MeshError::TooLarge(most as f64))
}

/// The same for a copy. It has the triangles of the body that it shares.
pub fn mesh_copy(copy: &Placed, opt: &MeshOptions) -> Result<Mesh, MeshError> {
    let most = most_points(copy_size(copy, opt)?);
    copy.mesh_within(opt, most).map_err(|_| MeshError::TooLarge(most as f64))
}

fn copy_size(copy: &Placed, opt: &MeshOptions) -> Result<f64, MeshError> {
    let k = copy.at().scale;
    let own = MeshOptions { chord: opt.chord / k, ..*opt };
    size(copy.original(), &own).map_err(|e| match e {
        MeshError::TooFine { chord, angle } => MeshError::TooFine { chord: chord * k, angle },
        e => e,
    })
}

/// Triangulates several copies, which together get no more points than one body alone.
/// Those that share a body and have the same size are triangulated once.
pub fn mesh_all(copies: &[Placed], opt: &MeshOptions) -> Result<Vec<Mesh>, MeshError> {
    let key = |c: &Placed| (Arc::as_ptr(c.original()) as usize, c.at().scale.to_bits());
    let mut sizes: HashMap<(usize, u64), f64> = HashMap::new();
    let mut total = 0.0;
    for c in copies {
        total += match sizes.entry(key(c)) {
            Entry::Occupied(e) => *e.get(),
            Entry::Vacant(e) => *e.insert(copy_size(c, opt)?),
        };
    }
    if total > MOST_POINTS {
        return Err(MeshError::TooLarge(total));
    }
    let mut made: HashMap<(usize, u64), Mesh> = HashMap::new();
    let mut left = MOST_POINTS as usize;
    let one = |c: &Placed| {
        let most = most_points(sizes[&key(c)]);
        let shared = match made.entry(key(c)) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => {
                let own = MeshOptions { chord: opt.chord / c.at().scale, ..*opt };
                let m = mesh_within(c.original(), &own, most);
                e.insert(m.map_err(|_| MeshError::TooLarge(most as f64))?)
            }
        };
        left = left.checked_sub(shared.positions.len()).ok_or(MeshError::TooLarge(MOST_POINTS))?;
        Ok(shared.transformed(c.at()))
    };
    copies.iter().map(one).collect()
}

/// Whether [`mesh`] would accept these options.
pub fn check(body: &Body, opt: &MeshOptions) -> Result<(), MeshError> {
    size(body, opt).map(|_| ())
}

/// About how many points a mesh will have, if [`mesh`] accepts the options.
fn size(body: &Body, opt: &MeshOptions) -> Result<f64, MeshError> {
    let edges = body.edges().map(|(_, e)| edge_radius(&e.geom));
    let faces = body.faces().map(|(_, f)| match &f.surface {
        Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => *r,
        Surface::Torus { major, minor, .. } => major + minor,
        Surface::Cone { f: axis, .. } => {
            let ends = f.fins().flat_map(|x| {
                let g = &body.edge(x.edge).geom;
                [g.start(), g.mid(), g.end()]
            });
            ends.map(|p| (p - axis.o).reject(axis.z).norm()).fold(0.0, f64::max)
        }
        _ => 0.0,
    });
    allow(opt, edges.chain(faces).fold(0.0, f64::max), || points(body, opt))
}

/// Whether an edge can be drawn with these options.
pub fn check_edge(g: &EdgeGeom, opt: &MeshOptions) -> Result<(), MeshError> {
    allow(opt, edge_radius(g), || edge_points(g, opt)).map(|_| ())
}

/// The radius of a circle, and 0 for other curves, which the kernel splits as
/// finely as it has to.
fn edge_radius(g: &EdgeGeom) -> f64 {
    if let Curve::Circle { r, .. } = g.curve { r } else { 0.0 }
}

/// The kernel makes no steps smaller than this around a circle. When the chord
/// asks for more, it keeps adding points that cannot help, for minutes.
const LEAST_ANGLE: f64 = 1e-4;

fn allow(opt: &MeshOptions, radius: f64, points: impl FnOnce() -> f64) -> Result<f64, MeshError> {
    if !(opt.chord > 0.0 && opt.chord.is_finite() && opt.angle > 0.0 && opt.angle.is_finite()) {
        return Err(MeshError::Options);
    }
    // The height of such a step, where the mesher leaves less than half of the
    // chord for one direction.
    let least = radius * LEAST_ANGLE * LEAST_ANGLE / 8.0 / 0.48;
    if opt.chord < least || opt.angle < LEAST_ANGLE {
        return Err(MeshError::TooFine { chord: least, angle: LEAST_ANGLE });
    }
    let n = points();
    // Not a number is too large as well.
    if n <= MOST_POINTS { Ok(n) } else { Err(MeshError::TooLarge(n)) }
}

/// About how many points a mesh will have, usually a little too many.
pub fn points(body: &Body, opt: &MeshOptions) -> f64 {
    let edges: HashMap<_, f64> =
        body.edges().map(|(id, e)| (id, edge_points(&e.geom, opt))).collect();
    // The mesher leaves half of the chord for the second direction.
    let step = |r: f64| arc_step(r, 0.5 * opt.chord, opt.angle);
    let inner = |(id, f): (FaceId, &heartwood::topo::Face)| {
        let full = match &f.surface {
            // The rim says little about a patch, which can be as bumpy as any.
            Surface::Nurbs(s) => return free_points(s, &body.face_bbox(id), opt),
            Surface::Sphere { r, .. } => 13.0 / (step(*r) * step(*r)),
            Surface::Torus { major, minor, .. } => 40.0 / (step(major + minor) * step(*minor)),
            _ => return 0.0,
        };
        if f.loops.is_empty() {
            return full;
        }
        let rim: f64 = f.fins().map(|x| edges[&x.edge]).sum();
        full.min(rim * rim / 8.0)
    };
    edges.values().sum::<f64>() + body.faces().map(inner).sum::<f64>()
}

/// About how many points the inside of a free-form face needs. Triangles have
/// to be smaller the more a surface bends in both directions, so this adds up
/// the Gaussian curvature of its pieces, but only near the face.
fn free_points(s: &Free, face: &Aabb, opt: &MeshOptions) -> f64 {
    const MOST: usize = 1024;
    let near = face.grow(0.01 * face.diagonal());
    let (us, vs) = s.surface().breaks();
    let (nu, nv) = (us.len() - 1, vs.len() - 1);
    // A few pieces speak for the others when there are very many.
    let every = (nu * nv).div_ceil(MOST);
    let mut sum = 0.0;
    for i in (0..nu * nv).step_by(every) {
        let (u, v) = (&us[i % nu..], &vs[i / nu..]);
        let (du, dv) = (u[1] - u[0], v[1] - v[0]);
        for (a, b) in [(0.21, 0.21), (0.79, 0.21), (0.21, 0.79), (0.79, 0.79)] {
            let d = s.d2(vec2(u[0] + du * a, v[0] + dv * b));
            if !near.contains(d.p) {
                continue;
            }
            let across = d.du.cross(d.dv);
            let n = across.unit();
            let bend = (d.duu.dot(n) * d.dvv.dot(n) - d.duv.dot(n).powi(2)).abs();
            // Measured: these are 1 to 2 times the real number.
            let by_chord = bend.sqrt() / (3.0 * opt.chord);
            let by_angle = 1.5 * bend / across.norm() / (opt.angle * opt.angle);
            let most = by_chord.max(by_angle);
            // There is no normal at a pole.
            sum += if most.is_finite() { 0.25 * most * du * dv } else { 0.0 };
        }
    }
    sum * every as f64
}

/// About how many points an edge needs to stay within the tolerances.
pub fn edge_points(g: &EdgeGeom, opt: &MeshOptions) -> f64 {
    let chord = 0.5 * opt.chord;
    match &g.curve {
        Curve::Line { .. } => 2.0,
        Curve::Circle { r, .. } => 2.0 + (g.t1 - g.t0) / arc_step(*r, chord, opt.angle),
        c => {
            // `n` even pieces of a curve with length `l` that turns by `a` are
            // off by `l a / 8 n^2`. Halving the pieces wastes up to half.
            const PIECES: usize = 16;
            let at = |i: usize| c.d1(g.t0 + (g.t1 - g.t0) * i as f64 / PIECES as f64);
            let (mut l, mut a, mut last) = (0.0, 0.0, at(0));
            for i in 1..=PIECES {
                let next = at(i);
                l += last.0.dist(next.0);
                a += last.1.angle(next.1);
                last = next;
            }
            2.0 + 2.0 * (l * a / (8.0 * chord)).sqrt().max(a / opt.angle)
        }
    }
}

/// Several meshes as one. The faces get new numbers where two meshes would use
/// the same one.
pub fn join<M: Borrow<Mesh>>(meshes: &[M]) -> Mesh {
    let mut out = Mesh::default();
    let mut next_face = 0;
    for m in meshes.iter().map(M::borrow) {
        let (p, n, f) = (out.positions.len() as u32, out.normals.len() as u32, next_face);
        out.positions.extend_from_slice(&m.positions);
        out.normals.extend_from_slice(&m.normals);
        out.triangles.extend(m.triangles.iter().map(|t| t.map(|i| i + p)));
        out.triangle_normals.extend(m.triangle_normals.iter().map(|t| t.map(|i| i + n)));
        out.face_of_triangle.extend(m.face_of_triangle.iter().map(|x| FaceId(x.0 + f)));
        out.bad_faces.extend(m.bad_faces.iter().map(|x| FaceId(x.0 + f)));
        out.deviation = out.deviation.max(m.deviation);
        next_face += m.face_of_triangle.iter().map(|x| x.0 + 1).max().unwrap_or(0);
    }
    out
}

/// Whether meshes are small enough for one file. Together they may have as many
/// points as one that [`mesh`] makes.
pub fn check_file<M: Borrow<Mesh>>(meshes: &[M]) -> Result<(), MeshError> {
    let points: f64 = meshes.iter().map(|m| m.borrow().positions.len() as f64).sum();
    if meshes.len() < 2 || points <= MOST_POINTS {
        Ok(())
    } else {
        Err(MeshError::TooLarge(points))
    }
}

/// Writes meshes to one file. In glTF each stays an object of its own, in the
/// other formats they are joined.
pub fn write_meshes<M: Borrow<Mesh>>(
    format: Format,
    meshes: &[M],
    out: &mut impl Write,
) -> io::Result<()> {
    check_file(meshes).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let joined;
    let one = match meshes {
        [one] => one.borrow(),
        _ if format == Format::Glb => return export::glb(meshes, out),
        _ => {
            joined = join(meshes);
            &joined
        }
    };
    match format {
        Format::Heartwood | Format::Step => {
            Err(io::Error::new(io::ErrorKind::InvalidInput, "this format holds bodies, not meshes"))
        }
        Format::Stl => export::stl(one, out),
        Format::StlText => export::stl_ascii(one, out),
        Format::Obj => export::obj(one, out),
        Format::Ply => export::ply(one, out),
        Format::Glb => export::glb(std::slice::from_ref(one), out),
    }
}

#[doc = include_str!("../README.md")]
#[cfg(doctest)]
struct Readme;

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::boolean::subtract;
    use heartwood::math::vec::vec3;
    use heartwood::math::{Frame, Transform, Vec3};
    use heartwood::primitives::{block, cylinder, sphere, torus};

    /// A copy ten times as large needs more points for the same chord. The largest gap
    /// between the mesh and the ball is what the chord promises.
    #[test]
    fn every_size_of_a_copy_keeps_the_chord() {
        let ball = Placed::from(sphere(&Frame::WORLD, 1.0));
        let sizes = [1.0, 10.0, 0.1];
        let copies = sizes.map(|k| ball.moved(&Transform::scale(Vec3::ZERO, k)));
        let opt = MeshOptions { chord: 0.02, angle: 3.0 };
        for order in [[0, 1, 2], [1, 2, 0], [2, 1, 0]] {
            let list = order.map(|i: usize| copies[i].clone());
            let meshes = mesh_all(&list, &opt).unwrap();
            for (i, m) in order.into_iter().zip(&meshes) {
                let gap = |t: &[u32; 3]| {
                    let [a, b, c] = t.map(|v| {
                        let [x, y, z] = m.positions[v as usize];
                        vec3(x, y, z)
                    });
                    sizes[i] - ((a + b + c) * (1.0 / 3.0)).norm()
                };
                let worst = m.triangles.iter().map(gap).fold(0.0, f64::max);
                assert!(worst <= opt.chord, "{worst} for a ball of {}", sizes[i]);
            }
            let count =
                |k: usize| meshes[order.iter().position(|i| *i == k).unwrap()].triangles.len();
            assert!(count(1) > 3 * count(0) && count(0) > count(2));
        }
    }

    #[test]
    fn the_estimate_is_close_to_the_real_number_of_points() {
        let w = Frame::WORLD;
        let ball = sphere(&w.at(vec3(5.0, 5.0, 9.0)), 4.0);
        let cross = cylinder(&Frame::from_z(vec3(-9.0, 1.0, 5.0), vec3(1.0, 0.3, 0.1)), 2.0, 40.0);
        let bodies = [
            sphere(&w, 10.0),
            torus(&w, 10.0, 2.0),
            cylinder(&w, 5.0, 9.0),
            subtract(&block(&w, vec3(10.0, 10.0, 10.0)), &ball).unwrap(),
            subtract(&cylinder(&w, 6.0, 12.0), &cross).unwrap(),
        ];
        for b in &bodies {
            for chord in [0.1, 0.01, 0.001] {
                let opt = MeshOptions { chord, angle: 0.5 };
                let (guess, real) =
                    (points(b, &opt), mesh(b, &opt).unwrap().positions.len() as f64);
                let k = guess / real;
                assert!((0.5..6.0).contains(&k), "{guess} for {real} at {chord}");
            }
        }
    }

    #[test]
    fn hopeless_tolerances_are_refused() {
        let b = sphere(&Frame::WORLD, 10.0);
        let go = |chord, angle| mesh(&b, &MeshOptions { chord, angle });
        assert!(matches!(go(1e-7, 0.5), Err(MeshError::TooLarge(_))));
        assert!(matches!(go(1e-9, 0.5), Err(MeshError::TooFine { .. })));
        assert!(matches!(go(0.1, 1e-5), Err(MeshError::TooFine { .. })));
        // The finest mesh that is allowed takes no more than a moment.
        let half = subtract(
            &cylinder(&Frame::WORLD, 1.0, 1.0),
            &block(&Frame::WORLD, vec3(2.0, 2.0, 2.0)),
        );
        let finest = MeshOptions { chord: 2.7e-9, angle: 0.5 };
        assert!(mesh(&half.unwrap(), &finest).unwrap().is_closed());
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(go(bad, 0.5), Err(MeshError::Options));
            assert_eq!(go(0.1, bad), Err(MeshError::Options));
        }
    }

    #[test]
    fn joined_meshes_keep_their_volume_and_their_faces_apart() {
        let opt = MeshOptions::default();
        let a = mesh(&block(&Frame::WORLD, vec3(1.0, 2.0, 3.0)), &opt).unwrap();
        let b = mesh(&cylinder(&Frame::WORLD.at(vec3(5.0, 0.0, 0.0)), 1.0, 1.0), &opt).unwrap();
        let both = join(&[a.clone(), b.clone()]);
        assert!(both.is_closed());
        assert!((both.volume() - a.volume() - b.volume()).abs() < 1e-9);
        let mut faces = both.face_of_triangle.clone();
        faces.dedup();
        assert_eq!(faces.len(), 9);
        let size = |f, m: &[Mesh]| {
            let mut v = Vec::new();
            write_meshes(f, m, &mut v).unwrap();
            v.len()
        };
        let pair = [a, b];
        assert_eq!(size(Format::Stl, &pair), 84 + 50 * both.triangles.len());
        assert!(size(Format::Glb, &pair) > size(Format::Glb, &pair[..1]));
        assert!(write_meshes(Format::Step, &pair, &mut Vec::new()).is_err());
        // The same mesh again and again would make a file of many gigabytes.
        let ball = mesh(&sphere(&Frame::WORLD, 9.0), &MeshOptions { chord: 1e-3, ..opt }).unwrap();
        let many = vec![&ball; 1 + MOST_POINTS as usize / ball.positions.len()];
        assert!(write_meshes(Format::Glb, &many, &mut Vec::new()).is_err());
    }

    #[test]
    fn far_bodies_get_a_warning() {
        let at = |x: f64| {
            reach_warning(&block(&Frame::WORLD.at(vec3(x, 0.0, 0.0)), vec3(1.0, 1.0, 1.0)))
        };
        assert_eq!(at(9.9e6), None);
        assert!(at(-1.1e7).unwrap().contains("1.1e7"));
        assert_eq!(reach_warning(&Body::new()), None);
    }

    #[test]
    fn numbers_in_messages_are_short() {
        let shown = [1e300, -1e300, 5e-324, 0.0, 2.5, f64::NAN].map(|x| Number(x).to_string());
        assert_eq!(shown, ["1e300", "-1e300", "5e-324", "0", "2.5", "NaN"]);
    }

    #[test]
    fn formats_follow_the_ending() {
        let of = |s: &str| Format::from_path(s.as_ref());
        assert_eq!(of("a/b.STP"), Some(Format::Step));
        assert_eq!(of("a/b.hw"), Some(Format::Heartwood));
        assert_eq!(of("part.v2.glb"), Some(Format::Glb));
        assert_eq!((of("part"), of("part.x"), of(".stl")), (None, None, None));
    }
}
