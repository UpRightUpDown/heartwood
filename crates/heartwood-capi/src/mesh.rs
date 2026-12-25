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
    indices: Vec<[u32; 3]>,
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
            let (m, v) = (&self.mesh, self.mesh.vertices());
            Drawing {
                positions: v
                    .all
                    .iter()
                    .map(|v| m.positions[v.point as usize].map(|x| x as f32))
                    .collect(),
                normals: v.all.iter().map(|v| m.normals[v.normal as usize]).collect(),
                // Every normal belongs to one face, so a vertex does too.
                faces: v.all.iter().map(|v| m.face_of_triangle[v.triangle as usize].0).collect(),
                indices: v.indices,
            }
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
            indices: d.indices.as_ptr().cast(),
            index_count: 3 * d.indices.len(),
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

    #[test]
    fn a_drawing_has_the_points_normals_and_faces_of_its_triangles() {
        let plate = primitives::block(&Frame::default(), vec3(30.0, 20.0, 5.0));
        let ball = primitives::sphere(&Frame::default(), 9.0);
        let cut = boolean::subtract(&plate, &ball).unwrap();
        for body in [plate, cut] {
            let m = heartwood_io::mesh(&body, &MeshOptions { chord: 0.01, angle: 0.2 }).unwrap();
            let object = MeshObject::new(m);
            let (m, d) = (&object.mesh, object.drawing());
            assert_eq!(d.indices.len(), m.triangles.len());
            assert_eq!([d.normals.len(), d.faces.len()], [d.positions.len(); 2]);
            for (i, t) in d.indices.iter().enumerate() {
                for k in 0..3 {
                    let (v, p) = (t[k] as usize, m.triangles[i][k] as usize);
                    assert_eq!(d.positions[v], m.positions[p].map(|x| x as f32));
                    assert_eq!(d.normals[v], m.normals[m.triangle_normals[i][k] as usize]);
                    assert_eq!(d.faces[v], m.face_of_triangle[i].0);
                }
            }
        }
    }
}
