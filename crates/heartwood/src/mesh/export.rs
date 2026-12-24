//! Mesh files: STL, OBJ, PLY and binary glTF.
//!
//! Text formats write numbers in the shortest form that reads back as the same
//! value. Wrap a file in a `BufWriter`; the writers make many small writes.

use super::Mesh;
use std::borrow::Borrow;
use std::collections::HashMap;
use std::io::{Error, ErrorKind, Result, Write};

/// The unit normal of a triangle, or zero when it has no area.
fn flat_normal(m: &Mesh, t: usize) -> [f32; 3] {
    let [a, b, c] = m.corners(t);
    let n = (b - a).cross(c - a).unit();
    [n.x as f32, n.y as f32, n.z as f32]
}

fn count(n: usize) -> Result<u32> {
    u32::try_from(n).map_err(|_| Error::new(ErrorKind::InvalidInput, "the mesh is too large"))
}

/// Binary STL. Positions are rounded to single precision, as the format asks.
pub fn stl(m: &Mesh, w: &mut impl Write) -> Result<()> {
    let mut head = [b' '; 80];
    head[..9].copy_from_slice(b"heartwood");
    w.write_all(&head)?;
    w.write_all(&count(m.triangles.len())?.to_le_bytes())?;
    for t in 0..m.triangles.len() {
        let mut rec = [0u8; 50];
        let corners = m.triangles[t].map(|i| m.positions[i as usize].map(|x| x as f32));
        let values = flat_normal(m, t)
            .into_iter()
            .chain(corners.into_iter().flatten());
        for (to, x) in rec.as_chunks_mut::<4>().0.iter_mut().zip(values) {
            *to = x.to_le_bytes();
        }
        w.write_all(&rec)?;
    }
    Ok(())
}

/// Text STL.
pub fn stl_ascii(m: &Mesh, w: &mut impl Write) -> Result<()> {
    writeln!(w, "solid heartwood")?;
    for t in 0..m.triangles.len() {
        let [x, y, z] = flat_normal(m, t);
        writeln!(w, "facet normal {x} {y} {z}\nouter loop")?;
        for i in m.triangles[t] {
            let [x, y, z] = m.positions[i as usize];
            writeln!(w, "vertex {x} {y} {z}")?;
        }
        writeln!(w, "endloop\nendfacet")?;
    }
    writeln!(w, "endsolid heartwood")
}

/// Wavefront OBJ with normals and one group for each face of the body.
pub fn obj(m: &Mesh, w: &mut impl Write) -> Result<()> {
    writeln!(w, "# heartwood")?;
    for [x, y, z] in &m.positions {
        writeln!(w, "v {x} {y} {z}")?;
    }
    for [x, y, z] in &m.normals {
        writeln!(w, "vn {x} {y} {z}")?;
    }
    let mut face = None;
    for (t, id) in m.face_of_triangle.iter().enumerate() {
        if face != Some(id) {
            writeln!(w, "g face{}", id.0)?;
            face = Some(id);
        }
        let p = m.triangles[t].map(|i| i as u64 + 1);
        let n = m.triangle_normals[t].map(|i| i as u64 + 1);
        writeln!(
            w,
            "f {}//{} {}//{} {}//{}",
            p[0], n[0], p[1], n[1], p[2], n[2]
        )?;
    }
    Ok(())
}

/// Binary PLY in double precision, with the face number of every triangle.
pub fn ply(m: &Mesh, w: &mut impl Write) -> Result<()> {
    write!(
        w,
        "ply\nformat binary_little_endian 1.0\ncomment heartwood\n\
         element vertex {}\nproperty double x\nproperty double y\nproperty double z\n\
         element face {}\nproperty list uchar uint vertex_indices\nproperty uint face\n\
         end_header\n",
        m.positions.len(),
        m.triangles.len()
    )?;
    for x in m.positions.iter().flatten() {
        w.write_all(&x.to_le_bytes())?;
    }
    for (t, id) in m.triangles.iter().zip(&m.face_of_triangle) {
        w.write_all(&[3])?;
        for i in t {
            w.write_all(&i.to_le_bytes())?;
        }
        w.write_all(&id.0.to_le_bytes())?;
    }
    Ok(())
}

/// Binary glTF with one primitive for each body.
///
/// glTF has `y` upwards and metres, so the scene turns and scales the bodies,
/// which are taken to be in millimetres with `z` upwards. The points
/// themselves keep their values, rounded to single precision.
pub fn glb<M: Borrow<Mesh>>(meshes: &[M], w: &mut impl Write) -> Result<()> {
    let mut bin: Vec<u8> = Vec::new();
    let (mut views, mut accessors, mut prims) = (Vec::new(), Vec::new(), Vec::new());
    for m in meshes.iter().map(M::borrow).filter(|m| !m.triangles.is_empty()) {
        // A glTF vertex has one normal, so points on edges are repeated.
        let mut seen: HashMap<(u32, u32), u32> = HashMap::with_capacity(m.positions.len() * 2);
        let mut verts: Vec<(u32, u32)> = Vec::new();
        let mut index: Vec<u32> = Vec::with_capacity(m.triangles.len() * 3);
        for (t, n) in m.triangles.iter().zip(&m.triangle_normals) {
            for k in 0..3 {
                let key = (t[k], n[k]);
                index.push(*seen.entry(key).or_insert_with(|| {
                    verts.push(key);
                    verts.len() as u32 - 1
                }));
            }
        }
        let point = |v: &(u32, u32)| m.positions[v.0 as usize].map(|x| x as f32);
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in verts.iter().map(point) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let a = accessors.len();
        let n = verts.len();
        let mut view = |bytes: &mut dyn Iterator<Item = [u8; 4]>, target: u32| {
            let from = bin.len();
            bin.extend(bytes.flatten());
            views.push(format!(
                r#"{{"buffer":0,"byteOffset":{from},"byteLength":{},"target":{target}}}"#,
                bin.len() - from
            ));
            views.len() - 1
        };
        let v = view(
            &mut verts.iter().flat_map(point).map(f32::to_le_bytes),
            34962,
        );
        accessors.push(format!(
            r#"{{"bufferView":{v},"componentType":5126,"count":{n},"type":"VEC3","min":{lo:?},"max":{hi:?}}}"#
        ));
        let normals = verts.iter().flat_map(|v| m.normals[v.1 as usize]);
        let v = view(&mut normals.map(f32::to_le_bytes), 34962);
        accessors.push(format!(
            r#"{{"bufferView":{v},"componentType":5126,"count":{n},"type":"VEC3"}}"#
        ));
        let v = view(&mut index.iter().map(|i| i.to_le_bytes()), 34963);
        accessors.push(format!(
            r#"{{"bufferView":{v},"componentType":5125,"count":{},"type":"SCALAR"}}"#,
            index.len()
        ));
        prims.push(format!(
            r#"{{"attributes":{{"POSITION":{a},"NORMAL":{}}},"indices":{}}}"#,
            a + 1,
            a + 2
        ));
    }
    let mut json = String::from(r#"{"asset":{"version":"2.0","generator":"heartwood"}"#);
    // glTF does not allow empty lists.
    if !prims.is_empty() {
        json += &format!(
            concat!(
                r#","scene":0,"scenes":[{{"nodes":[0]}}],"#,
                r#""nodes":[{{"mesh":0,"rotation":[-0.7071067811865476,0,0,0.7071067811865476],"#,
                r#""scale":[0.001,0.001,0.001]}}],"#,
                r#""meshes":[{{"primitives":[{}]}}],"accessors":[{}],"bufferViews":[{}],"#,
                r#""buffers":[{{"byteLength":{}}}]"#
            ),
            prims.join(","),
            accessors.join(","),
            views.join(","),
            bin.len()
        );
    }
    json.push('}');
    while json.len() % 4 != 0 {
        json.push(' ');
    }
    let body = if bin.is_empty() { 0 } else { 8 + bin.len() };
    w.write_all(b"glTF")?;
    w.write_all(&2u32.to_le_bytes())?;
    w.write_all(&count(12 + 8 + json.len() + body)?.to_le_bytes())?;
    w.write_all(&count(json.len())?.to_le_bytes())?;
    w.write_all(b"JSON")?;
    w.write_all(json.as_bytes())?;
    if !bin.is_empty() {
        w.write_all(&count(bin.len())?.to_le_bytes())?;
        w.write_all(b"BIN\0")?;
        w.write_all(&bin)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Frame, vec::vec3};
    use crate::mesh::{MeshOptions, mesh};
    use crate::primitives::{block, cone};

    fn file(f: impl Fn(&mut Vec<u8>) -> Result<()>) -> Vec<u8> {
        let mut v = Vec::new();
        f(&mut v).unwrap();
        v
    }
    fn u32_at(b: &[u8], i: usize) -> usize {
        u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn files_hold_every_triangle_and_point() {
        let m = mesh(&cone(&Frame::WORLD, 3.0, 0.0, 4.0), &MeshOptions::default()).unwrap();
        let (nt, np) = (m.triangles.len(), m.positions.len());
        let b = file(|w| stl(&m, w));
        assert_eq!((b.len(), u32_at(&b, 80)), (84 + 50 * nt, nt));
        let s = String::from_utf8(file(|w| stl_ascii(&m, w))).unwrap();
        assert_eq!(s.matches("vertex ").count(), 3 * nt);
        let s = String::from_utf8(file(|w| obj(&m, w))).unwrap();
        let lines = |p: &str| s.lines().filter(|l| l.starts_with(p)).count();
        assert_eq!(
            (lines("v "), lines("vn "), lines("f ")),
            (np, m.normals.len(), nt)
        );
        assert_eq!(lines("g "), 2);
        // Positions survive the trip through text unchanged.
        let back: Vec<f64> = s
            .lines()
            .filter_map(|l| l.strip_prefix("v "))
            .flat_map(|l| l.split(' ').map(|x| x.parse().unwrap()))
            .collect();
        assert!(back.iter().eq(m.positions.iter().flatten()));
        let b = file(|w| ply(&m, w));
        let head = b.windows(11).position(|w| w == b"end_header\n").unwrap() + 11;
        assert_eq!(b.len(), head + 24 * np + 17 * nt);
    }

    #[test]
    fn a_glb_has_consistent_lengths_and_one_primitive_for_each_body() {
        let o = MeshOptions::default();
        let bodies = [
            block(&Frame::WORLD, vec3(1.0, 2.0, 3.0)),
            cone(&Frame::WORLD, 1.0, 0.5, 2.0),
        ];
        let m = bodies.map(|b| mesh(&b, &o).unwrap());
        let b = file(|w| glb(&m, w));
        assert_eq!(
            (&b[..4], u32_at(&b, 4), u32_at(&b, 8)),
            (&b"glTF"[..], 2, b.len())
        );
        let json = u32_at(&b, 12);
        assert_eq!((json % 4, &b[16..20]), (0, &b"JSON"[..]));
        let text = std::str::from_utf8(&b[20..20 + json]).unwrap();
        assert_eq!(text.matches("POSITION").count(), 2);
        // A block needs four corners for each side.
        assert!(
            text.contains(
                r#""count":24,"type":"VEC3","min":[0.0, 0.0, 0.0],"max":[1.0, 2.0, 3.0]"#
            )
        );
        let bin = u32_at(&b, 20 + json);
        assert_eq!(&b[24 + json..28 + json], b"BIN\0");
        assert_eq!(b.len(), 28 + json + bin);
        assert!(
            text.ends_with(&format!(r#""buffers":[{{"byteLength":{bin}}}]}}"#))
                || text.ends_with(' ')
        );
        assert_eq!(u32_at(&file(|w| glb::<Mesh>(&[], w)), 8) % 4, 0);
    }
}
