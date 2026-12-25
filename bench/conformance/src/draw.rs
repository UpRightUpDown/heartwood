//! A body as a viewer draws it, from the kernel's mesh, edges and normals.

use crate::array;
use brep_protocol::{Display, DisplayEdge, DisplayFace};
use heartwood::math::atan2;
use heartwood::mesh::{MeshOptions, edge_line, mesh};
use heartwood::topo::{Body, Edge, FaceId};
use std::collections::HashMap;

pub fn display(b: &Body, opt: &MeshOptions) -> Display {
    let m = mesh(b, opt);
    let index: HashMap<FaceId, usize> = b.faces().enumerate().map(|(i, (id, _))| (id, i)).collect();
    let mut faces = vec![DisplayFace::default(); index.len()];
    let mut known: HashMap<(usize, u32, u32), u32> = HashMap::new();
    for (t, f) in m.face_of_triangle.iter().enumerate() {
        let i = index[f];
        let corners = [0, 1, 2].map(|k| {
            let (p, n) = (m.triangles[t][k], m.triangle_normals[t][k]);
            *known.entry((i, p, n)).or_insert_with(|| {
                faces[i].positions.push(m.positions[p as usize]);
                faces[i].normals.push(m.normals[n as usize].map(f64::from));
                faces[i].positions.len() as u32 - 1
            })
        });
        faces[i].triangles.push(corners);
    }
    let (mut edges, mut seams) = (Vec::new(), Vec::new());
    for (_, e) in b.edges() {
        let line = edge_line(&e.geom, opt);
        let points = line.iter().map(|p| array(*p)).collect();
        if e.uses.len() == 2 && e.uses[0].face == e.uses[1].face {
            seams.push(points);
            continue;
        }
        let on = e.uses.iter().map(|u| index[&u.face] as u32).collect();
        let turn = turn(b, e, &line);
        edges.push(DisplayEdge::new(points, on, turn, false));
    }
    Display::new(faces, edges, seams)
}

/// The least and the largest angle between the normals of the two faces.
fn turn(b: &Body, e: &Edge, line: &[heartwood::math::Point]) -> Option<[f64; 2]> {
    let [one, two] = e.uses[..] else { return None };
    let (f, g) = (b.face(one.face), b.face(two.face));
    let mut range = [f64::INFINITY, f64::NEG_INFINITY];
    for (i, p) in line.iter().enumerate() {
        let (n, m) = (f.normal(*p), g.normal(*p));
        let (from, to) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
        // The first face lies to the left of its way along the edge.
        let way = if one.fwd { to - from } else { from - to };
        let across = n.cross(m);
        let angle = atan2(across.norm(), n.dot(m)).copysign(across.dot(way));
        range = [range[0].min(angle), range[1].max(angle)];
    }
    Some(range)
}
