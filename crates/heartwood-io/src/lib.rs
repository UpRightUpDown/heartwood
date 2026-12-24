//! What the command line and the C interface have in common: file formats by
//! name, reading a file whatever its format is, files that hold many versions,
//! meshes with a limit on their size, several meshes in one file, and saving
//! without harm to an old file.

#![forbid(unsafe_code)]

mod read;
mod save;

pub use heartwood::mesh::{MOST_POINTS, MeshError, check, mesh, points};
pub use read::{Contents, ReadError, Versions, is_native, native, read, version};
pub use save::{load, save};

use heartwood::mesh::{Mesh, MeshOptions, export};
use heartwood::topo::{Body, FaceId};
use heartwood_step::{Assembly, Placed};
use std::borrow::Borrow;
use std::fmt;
use std::io::{self, Write};
use std::path::Path;

/// The file formats that Heartwood writes. It reads the first two.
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
pub fn far_solids(a: &Assembly, placed: &[Placed]) -> Vec<String> {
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

/// Triangulates several bodies, which together get no more points than one alone.
pub fn mesh_all(
    bodies: impl Iterator<Item = Body> + Clone,
    opt: &MeshOptions,
) -> Result<Vec<Mesh>, MeshError> {
    let mut total = 0.0;
    for b in bodies.clone() {
        check(&b, opt)?;
        total += points(&b, opt);
    }
    if total > MOST_POINTS {
        return Err(MeshError::TooLarge(total));
    }
    bodies.map(|b| mesh(&b, opt)).collect()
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
    use heartwood::math::Frame;
    use heartwood::math::vec::vec3;
    use heartwood::primitives::{block, cylinder, sphere};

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
