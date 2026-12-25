//! Meshes for drawing, where every vertex has one normal.

use super::Mesh;

const NONE: u32 = u32::MAX;

/// A point with one of its normals, as indices into those of the mesh, and the first
/// triangle that has them. All triangles that do are on the same face.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Vertex {
    pub point: u32,
    pub normal: u32,
    pub triangle: u32,
}

/// Every point of a mesh once for each of its normals, in the order in which the
/// triangles use them, and three indices into that for each triangle.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Vertices {
    pub all: Vec<Vertex>,
    pub indices: Vec<[u32; 3]>,
}

/// Numbers pairs of a point and a normal in the order in which they come. A hash map
/// took five times as long as the mesh itself.
struct Pairs {
    /// The vertex that a normal was last used for.
    of_normal: Vec<u32>,
    /// The newest vertex at a point, from where `older` leads to the others.
    of_point: Vec<u32>,
    /// The vertex before each one at its point.
    older: Vec<u32>,
    all: Vec<Vertex>,
}

impl Pairs {
    fn index(&mut self, point: u32, normal: u32, triangle: u32) -> u32 {
        let last = self.of_normal[normal as usize];
        // A curved face has a normal for each point, and then the tip of a cone has one
        // for each triangle around it. Such normals are done here, so nobody walks along
        // the many vertices of a tip.
        if last != NONE {
            if self.all[last as usize].point == point {
                return last;
            }
            let mut at = self.of_point[point as usize];
            while at != NONE {
                if self.all[at as usize].normal == normal {
                    self.of_normal[normal as usize] = at;
                    return at;
                }
                at = self.older[at as usize];
            }
        }
        let new = self.all.len() as u32;
        self.all.push(Vertex { point, normal, triangle });
        self.older.push(self.of_point[point as usize]);
        self.of_point[point as usize] = new;
        self.of_normal[normal as usize] = new;
        new
    }
}

impl Mesh {
    /// The vertices for drawing. A point on an edge has a normal for each face there, and
    /// graphics cards want such a point more than once.
    pub fn vertices(&self) -> Vertices {
        let n = self.positions.len();
        let mut seen = Pairs {
            of_normal: vec![NONE; self.normals.len()],
            of_point: vec![NONE; n],
            older: Vec::with_capacity(n),
            all: Vec::with_capacity(n),
        };
        let both = self.triangles.iter().zip(&self.triangle_normals).enumerate();
        let indices = both.map(|(i, (t, n))| [0, 1, 2].map(|k| seen.index(t[k], n[k], i as u32)));
        let indices = indices.collect();
        Vertices { all: seen.all, indices }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean;
    use crate::math::{Frame, vec::vec3};
    use crate::mesh::{MeshOptions, mesh};
    use crate::primitives::*;
    use std::collections::HashMap;

    #[test]
    fn there_is_one_vertex_for_each_point_and_normal() {
        let plate = block(&Frame::default(), vec3(30.0, 20.0, 5.0));
        let tip = cone(&Frame::default(), 8.0, 0.0, 12.0);
        let ball = sphere(&Frame::default(), 9.0);
        let cut = boolean::subtract(&plate, &ball).unwrap();
        for body in [plate, tip, ball, cut] {
            let m = mesh(&body, &MeshOptions { chord: 0.01, angle: 0.2 });
            let mut seen = HashMap::new();
            let mut want = Vertices::default();
            for (i, (t, n)) in m.triangles.iter().zip(&m.triangle_normals).enumerate() {
                want.indices.push([0, 1, 2].map(|k| {
                    *seen.entry((t[k], n[k])).or_insert_with(|| {
                        want.all.push(Vertex { point: t[k], normal: n[k], triangle: i as u32 });
                        want.all.len() as u32 - 1
                    })
                }));
            }
            assert_eq!(m.vertices(), want);
        }
        assert_eq!(Mesh::default().vertices(), Vertices::default());
    }
}
