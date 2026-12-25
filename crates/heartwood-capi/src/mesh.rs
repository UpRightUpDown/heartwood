//! Triangle meshes.

use crate::args::*;
use crate::fail::{Answer, call};
use crate::object::{HwBody, HwMesh};
use crate::topology::{alone, edge_of};
use crate::types::*;
use heartwood::mesh::{Mesh, MeshOptions};
use heartwood::topo::FaceId;
use std::sync::OnceLock;

/// A mesh with what C needs besides, made when it is first asked for.
pub struct MeshObject {
    pub mesh: Mesh,
    /// The faces of the triangles and the bad faces as plain numbers.
    numbers: OnceLock<[Vec<u32>; 2]>,
    drawing: OnceLock<Drawing>,
}

/// A mesh with one normal for each vertex.
#[derive(Default)]
struct Drawing {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    faces: Vec<u32>,
    indices: Vec<u32>,
}

const NONE: u32 = u32::MAX;

/// Numbers pairs of a point and a normal in the order in which they come. A hash map
/// took five times as long as the mesh itself.
struct Pairs {
    /// The vertex that a normal was last used for.
    of_normal: Vec<u32>,
    /// The newest vertex at a point, from where `older` leads to the others.
    of_point: Vec<u32>,
    /// The point and the normal of each vertex, and the vertex before it at the point.
    vertices: Vec<[u32; 3]>,
}

impl Pairs {
    fn new(points: usize, normals: usize) -> Pairs {
        Pairs {
            of_normal: vec![NONE; normals],
            of_point: vec![NONE; points],
            vertices: Vec::with_capacity(points),
        }
    }

    /// The number of a pair, and whether it is a new one.
    fn index(&mut self, point: u32, normal: u32) -> (u32, bool) {
        let last = self.of_normal[normal as usize];
        // A curved face has a normal for each point, and then the tip of a cone has one
        // for each triangle around it. Such normals are done here, so nobody walks along
        // the many vertices of a tip.
        if last != NONE {
            if self.vertices[last as usize][0] == point {
                return (last, false);
            }
            let mut at = self.of_point[point as usize];
            while at != NONE {
                let [_, n, older] = self.vertices[at as usize];
                if n == normal {
                    self.of_normal[normal as usize] = at;
                    return (at, false);
                }
                at = older;
            }
        }
        let new = self.vertices.len() as u32;
        self.vertices.push([point, normal, self.of_point[point as usize]]);
        self.of_point[point as usize] = new;
        self.of_normal[normal as usize] = new;
        (new, true)
    }
}

impl MeshObject {
    fn new(mesh: Mesh) -> MeshObject {
        MeshObject { mesh, numbers: OnceLock::new(), drawing: OnceLock::new() }
    }

    fn numbers(&self) -> &[Vec<u32>; 2] {
        let list = |v: &[FaceId]| v.iter().map(|f| f.0).collect();
        self.numbers.get_or_init(|| [list(&self.mesh.face_of_triangle), list(&self.mesh.bad_faces)])
    }

    fn drawing(&self) -> &Drawing {
        self.drawing.get_or_init(|| {
            let m = &self.mesh;
            let mut out = Drawing::default();
            out.indices.reserve(3 * m.triangles.len());
            let mut seen = Pairs::new(m.positions.len(), m.normals.len());
            for (i, (t, n)) in m.triangles.iter().zip(&m.triangle_normals).enumerate() {
                for k in 0..3 {
                    let (index, new) = seen.index(t[k], n[k]);
                    if new {
                        // Every normal belongs to one face, so this vertex does too.
                        out.positions.push(m.positions[t[k] as usize].map(|x| x as f32));
                        out.normals.push(m.normals[n[k] as usize]);
                        out.faces.push(m.face_of_triangle[i].0);
                    }
                    out.indices.push(index);
                }
            }
            out
        })
    }
}

pub fn options(o: In<HwMeshOptions>) -> Answer<MeshOptions> {
    let o = o.maybe("the mesh options")?;
    Ok(o.map_or_else(MeshOptions::default, |o| MeshOptions { chord: o.chord, angle: o.angle }))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh(
    body: Handle<HwBody>,
    opt: In<HwMeshOptions>,
    out: OutHandle<HwMesh>,
) -> HwStatus {
    make(out, || {
        let body = body.get("the body")?;
        Ok(MeshObject::new(heartwood_io::mesh_copy(&body, &options(opt)?)?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh_face(
    body: Handle<HwBody>,
    face: u32,
    opt: In<HwMeshOptions>,
    out: OutHandle<HwMesh>,
) -> HwStatus {
    make(out, || {
        let one = alone(&*body.get("the body")?, face)?;
        let mut mesh = heartwood_io::mesh(&one, &options(opt)?)?;
        mesh.face_of_triangle.fill(FaceId(face));
        mesh.bad_faces.fill(FaceId(face));
        Ok(MeshObject::new(mesh))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_edge_line(
    body: Handle<HwBody>,
    edge: u32,
    opt: In<HwMeshOptions>,
    points: OutList<HwVec3>,
    capacity: usize,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let body = body.get("the body")?;
        let opt = options(opt)?;
        let g = &edge_of(&body, edge)?.geom;
        heartwood_io::check_edge(g, &opt)?;
        let line = heartwood::mesh::edge_line(g, &opt);
        // SAFETY: the header asks for `capacity` entries.
        unsafe { points.fill(capacity, count, line.into_iter().map(Into::into)) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh_view(mesh: Handle<HwMesh>, out: Out<HwMeshView>) -> HwStatus {
    call(|| {
        let object = mesh.get("the mesh")?;
        let (m, [faces, bad]) = (&object.mesh, object.numbers());
        let view = HwMeshView {
            positions: m.positions.as_ptr().cast(),
            position_count: m.positions.len(),
            normals: m.normals.as_ptr().cast(),
            normal_count: m.normals.len(),
            triangles: m.triangles.as_ptr().cast(),
            triangle_normals: m.triangle_normals.as_ptr().cast(),
            triangle_faces: faces.as_ptr(),
            triangle_count: m.triangles.len(),
            bad_faces: bad.as_ptr(),
            bad_face_count: bad.len(),
            deviation: m.deviation,
        };
        out.set(view, "the place for the view")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh_drawing(mesh: Handle<HwMesh>, out: Out<HwDrawing>) -> HwStatus {
    call(|| {
        let object = mesh.get("the mesh")?;
        let d = object.drawing();
        let drawing = HwDrawing {
            positions: d.positions.as_ptr().cast(),
            normals: d.normals.as_ptr().cast(),
            faces: d.faces.as_ptr(),
            vertex_count: d.positions.len(),
            indices: d.indices.as_ptr(),
            index_count: d.indices.len(),
        };
        out.set(drawing, "the place for the drawing")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh_range(
    mesh: Handle<HwMesh>,
    face: u32,
    first: Out<usize>,
    count: Out<usize>,
) -> HwStatus {
    call(|| {
        let object = mesh.get("the mesh")?;
        // The mesher goes through the faces in the order of their numbers.
        let faces = &object.mesh.face_of_triangle;
        let from = faces.partition_point(|f| f.0 < face);
        let to = faces.partition_point(|f| f.0 <= face);
        first.set(from, "the place for the first triangle")?;
        count.set(to - from, "the place for the count")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh_measure(mesh: Handle<HwMesh>, out: Out<HwMeshMeasure>) -> HwStatus {
    call(|| {
        let object = mesh.get("the mesh")?;
        let m = &object.mesh;
        let measure =
            HwMeshMeasure { volume: m.volume(), area: m.area(), closed: m.is_closed() as i32 };
        out.set(measure, "the place for the result")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::math::Frame;
    use heartwood::math::vec::vec3;
    use heartwood::{boolean, primitives};
    use std::collections::HashMap;

    #[test]
    fn a_drawing_has_one_vertex_for_each_point_and_normal() {
        let plate = primitives::block(&Frame::default(), vec3(30.0, 20.0, 5.0));
        let tip = primitives::cone(&Frame::default(), 8.0, 0.0, 12.0);
        let ball = primitives::sphere(&Frame::default(), 9.0);
        let cut = boolean::subtract(&plate, &ball).unwrap();
        for body in [plate, tip, ball, cut] {
            let m = heartwood_io::mesh(&body, &MeshOptions { chord: 0.01, angle: 0.2 }).unwrap();
            let mut seen = HashMap::new();
            let mut pairs = Vec::new();
            let mut indices = Vec::new();
            for (t, n) in m.triangles.iter().zip(&m.triangle_normals) {
                for pair in t.iter().copied().zip(n.iter().copied()) {
                    indices.push(*seen.entry(pair).or_insert_with(|| {
                        pairs.push(pair);
                        pairs.len() as u32 - 1
                    }));
                }
            }
            let object = MeshObject::new(m);
            let (m, d) = (&object.mesh, object.drawing());
            assert_eq!(d.indices, indices);
            assert_eq!([d.positions.len(), d.normals.len(), d.faces.len()], [pairs.len(); 3]);
            for (i, &(p, n)) in pairs.iter().enumerate() {
                assert_eq!(d.positions[i], m.positions[p as usize].map(|x| x as f32));
                assert_eq!(d.normals[i], m.normals[n as usize]);
            }
        }
    }
}
