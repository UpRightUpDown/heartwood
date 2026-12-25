//! What a kernel can be asked to do.

use crate::sketch::{Sketch, Solved};

pub type Vec3 = [f64; 3];

/// A place with its axes. All three are unit vectors.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

/// A solid that the cases start from. Lengths run along the axes of `at`.
#[derive(Clone, Debug)]
pub enum Shape {
    Block {
        at: Frame,
        size: Vec3,
    },
    /// Its floor is centred on the frame, as is that of a cone.
    Cylinder {
        at: Frame,
        r: f64,
        h: f64,
    },
    Cone {
        at: Frame,
        r0: f64,
        r1: f64,
        h: f64,
    },
    Sphere {
        at: Frame,
        r: f64,
    },
    Torus {
        at: Frame,
        major: f64,
        minor: f64,
    },
    /// A polygon in x and y, extruded along z.
    Prism {
        at: Frame,
        outline: Vec<[f64; 2]>,
        h: f64,
    },
    /// The bicubic surface of C13, moved down by `depth`.
    Slab {
        at: Frame,
        heights: Vec<Vec<f64>>,
        depth: f64,
    },
    /// What lies between that surface and the plane z = 0.
    Field {
        at: Frame,
        heights: Vec<Vec<f64>>,
    },
    /// Goes through copies of a polygon in x and y, each scaled about the origin
    /// and moved up to its height: straight from one to the next, or smoothly
    /// through all of them.
    Loft {
        at: Frame,
        outline: Vec<[f64; 2]>,
        scales: Vec<f64>,
        heights: Vec<f64>,
        smooth: bool,
    },
    /// A polygon, drawn with x out from the axis z and y along it, that turns about
    /// the axis and rises by `rise` with each turn.
    Screw {
        at: Frame,
        outline: Vec<[f64; 2]>,
        rise: f64,
        turns: f64,
    },
}

/// A bare free-form surface: that of a field, which has no thickness.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub at: Frame,
    pub heights: Vec<Vec<f64>>,
}

/// The knots of the free-form shapes in both directions.
pub const KNOTS: [f64; 12] = [0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0];

/// Where control point `i` of a free-form shape stands.
pub fn station(i: usize) -> f64 {
    (KNOTS[i + 1] + KNOTS[i + 2] + KNOTS[i + 3]) / 3.0
}

#[derive(Clone, Debug)]
pub enum Error {
    /// The kernel has no such function.
    Unsupported,
    Refused(String),
}

impl<E: std::error::Error> From<E> for Error {
    fn from(e: E) -> Error {
        Error::Refused(e.to_string())
    }
}

pub type Res<T> = Result<T, Error>;

pub struct Mesh {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    pub fn volume(&self) -> f64 {
        let six = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| self.points[i as usize]);
            a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        };
        self.triangles.iter().map(six).sum::<f64>() / 6.0
    }
}

/// A solid modelling kernel. A function that is left out counts as missing, and
/// the cases that need it are reported so. Every function does its work before
/// it returns: a kernel that puts work off is made to finish it here.
///
/// Edges and faces are named by a point on them.
#[allow(unused_variables)]
pub trait Kernel {
    type Solid;

    fn make(&mut self, shape: &Shape) -> Res<Self::Solid>;

    fn union(&mut self, a: &Self::Solid, b: &Self::Solid) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    fn common(&mut self, a: &Self::Solid, b: &Self::Solid) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    fn cut(&mut self, a: &Self::Solid, b: &Self::Solid) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    fn union_all(&mut self, all: &[&Self::Solid]) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    fn cut_all(&mut self, a: &Self::Solid, tools: &[&Self::Solid]) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    fn fillet(&mut self, a: &Self::Solid, edges: &[Vec3], r: f64) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    fn chamfer(&mut self, a: &Self::Solid, edges: &[Vec3], d: f64) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    /// Hollows the solid with walls of `t` inside, open at the named faces.
    fn shell(&mut self, a: &Self::Solid, open: &[Vec3], t: f64) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    /// All points that are at most `d` from the solid.
    fn offset(&mut self, a: &Self::Solid, d: f64) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    /// Moves the named faces out by `d` each. The faces beside them follow, and
    /// edges stay sharp.
    fn offset_faces(&mut self, a: &Self::Solid, faces: &[Vec3], d: f64) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    /// Tilts the named faces by `angle` about the lines in which they meet the plane
    /// at `o` across `pull`, so that the solid becomes narrower along `pull`.
    fn draft(
        &mut self,
        a: &Self::Solid,
        faces: &[Vec3],
        o: Vec3,
        pull: Vec3,
        angle: f64,
    ) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }
    /// The solid moved from the world frame to `to`.
    fn place(&mut self, a: &Self::Solid, to: &Frame) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }

    fn volume(&mut self, a: &Self::Solid) -> Res<f64> {
        Err(Error::Unsupported)
    }
    /// What the kernel's own check finds wrong.
    fn check(&mut self, a: &Self::Solid) -> Res<Option<String>> {
        Err(Error::Unsupported)
    }
    /// Faces, edges and vertices, where the kernel can count them.
    fn counts(&mut self, a: &Self::Solid) -> Option<[usize; 3]> {
        None
    }
    fn mesh(&mut self, a: &Self::Solid, chord: f64, angle: f64) -> Res<Mesh> {
        Err(Error::Unsupported)
    }
    /// How many of the points are inside.
    fn inside(&mut self, a: &Self::Solid, points: &[Vec3]) -> Res<usize> {
        Err(Error::Unsupported)
    }
    /// How often the rays, each a start and a direction, meet the surface.
    fn hits(&mut self, a: &Self::Solid, rays: &[(Vec3, Vec3)]) -> Res<usize> {
        Err(Error::Unsupported)
    }
    /// The least distance between two solids.
    fn distance(&mut self, a: &Self::Solid, b: &Self::Solid) -> Res<f64> {
        Err(Error::Unsupported)
    }
    /// How many pairs of solids are less than `d` apart.
    fn clashes(&mut self, all: &[&Self::Solid], d: f64) -> Res<usize> {
        Err(Error::Unsupported)
    }
    /// Cuts through the solid with the plane at `o` across `n`. Returns the area
    /// of the cut, or not a number if the kernel only finds its outline.
    fn section(&mut self, a: &Self::Solid, o: Vec3, n: Vec3) -> Res<f64> {
        Err(Error::Unsupported)
    }
    /// The two parts of the solid on both sides of a plane.
    fn split(&mut self, a: &Self::Solid, o: Vec3, n: Vec3) -> Res<[Self::Solid; 2]> {
        Err(Error::Unsupported)
    }
    /// The curves in which two surfaces meet, each as points along it. It starts
    /// from the control points.
    fn cross(&mut self, a: &Sheet, b: &Sheet) -> Res<Vec<Vec<Vec3>>> {
        Err(Error::Unsupported)
    }
    /// The edges and outlines of the solid as seen along `way`, and how long the
    /// visible and the hidden ones are in the picture. Measuring them is not part of
    /// the work. Curves may be given as points that stay within `chord`.
    fn drawing(&mut self, a: &Self::Solid, way: Vec3, chord: f64) -> Res<[f64; 2]> {
        Err(Error::Unsupported)
    }
    /// Moves the points and circles of a drawing in the plane until all rules hold.
    fn sketch(&mut self, s: &Sketch) -> Res<Solved> {
        Err(Error::Unsupported)
    }
    fn write_step(&mut self, a: &Self::Solid) -> Res<Vec<u8>> {
        Err(Error::Unsupported)
    }
    fn read_step(&mut self, text: &[u8]) -> Res<Self::Solid> {
        Err(Error::Unsupported)
    }

    /// Called between runs, when no solid is left. A kernel that keeps its
    /// solids in a store of its own empties it here.
    fn reset(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mesh_knows_its_volume() {
        // A corner of a cube of 3, away from the origin.
        let p = |x: f64, y: f64, z: f64| [x + 5.0, y - 7.0, z + 2.0];
        let points = vec![p(0.0, 0.0, 0.0), p(3.0, 0.0, 0.0), p(0.0, 3.0, 0.0), p(0.0, 0.0, 3.0)];
        let m = Mesh { points, triangles: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]] };
        assert!((m.volume() - 4.5).abs() < 1e-12);
    }

    #[test]
    fn control_points_stand_where_x_is_the_parameter() {
        let at: Vec<f64> = (0..8).map(station).collect();
        assert_eq!(at, [0.0, 8.0 / 3.0, 8.0, 16.0, 24.0, 32.0, 112.0 / 3.0, 40.0]);
    }
}
