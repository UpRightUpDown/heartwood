//! A rounded block whose faces are a little off their edges, as in files of
//! other programs, and random tools to cut it with. The example `loose_edges`
//! uses this, too.
#![allow(dead_code)]

use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean, union_all};
use heartwood::geom::Surface;
use heartwood::mass::mass;
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::topo::{Body, EdgeId, Face, Fin, Loop, VertId};
use std::sync::Arc;

/// A block of 40 x 30 x 20 with all edges rounded by 3, turned.
pub fn rounded_block() -> Body {
    let (size, r) = (vec3(40.0, 30.0, 20.0), 3.0);
    let (lo, hi) = (Vec3::splat(r), size - Vec3::splat(r));
    let mut list = Vec::new();
    for out in [Vec3::X, Vec3::Y, Vec3::Z] {
        list.push(block_between(lo - out * r, hi + out * r));
    }
    for i in 0..4 {
        let at = |bit: usize, lo: f64, hi: f64| if i & bit == 0 { lo } else { hi };
        let rod = |o: Vec3, z: Vec3, h: f64| cylinder(&Frame::from_z(o, z), r, h);
        list.push(rod(vec3(lo.x, at(1, lo.y, hi.y), at(2, lo.z, hi.z)), Vec3::X, hi.x - lo.x));
        list.push(rod(vec3(at(1, lo.x, hi.x), lo.y, at(2, lo.z, hi.z)), Vec3::Y, hi.y - lo.y));
        let (x, y) = (at(1, lo.x, hi.x), at(2, lo.y, hi.y));
        list.push(rod(vec3(x, y, lo.z), Vec3::Z, hi.z - lo.z));
        list.extend([lo.z, hi.z].map(|z| sphere(&Frame::from_z(vec3(x, y, z), Vec3::Z), r)));
    }
    let b = union_all(&list).unwrap();
    assert_eq!((b.face_count(), b.edge_count(), b.vertex_count()), (26, 48, 24));
    b.transformed(&Transform::rotate(Vec3::ZERO, vec3(0.3, 0.5, 0.8).unit(), 0.7))
}

/// Moves every surface by up to `off` along each axis, and leaves the edges
/// where they are. The edges still claim to be exact.
pub fn shifted(b: &Body, off: f64, rng: &mut Rng) -> Body {
    let mut out = b.clone();
    let mut r = || off * (2.0 * rng.unit() - 1.0);
    let ids: Vec<_> = b.faces().map(|f| f.0).collect();
    for id in ids {
        let f = out.remove_face(id).unwrap();
        let s = f.surface.transformed(&Transform::translate(vec3(r(), r(), r()))).0;
        let loops = f.loops.iter().map(|l| l.iter().copied().collect::<Vec<Fin>>());
        out.add_face(Face::new(s, f.sense, loops));
    }
    out
}

/// The same body with edges that say how far they are from their faces.
pub fn honest(b: &Body) -> Body {
    let mut out = Body::new();
    let verts: Vec<_> = b.vertices().map(|(id, v)| (id, out.add_vertex_tol(v.p, v.tol))).collect();
    let vert = |v: VertId| verts.iter().find(|x| x.0 == v).map_or(VertId::NONE, |x| x.1);
    let mut edges = Vec::new();
    for (id, e) in b.edges() {
        let g = &e.geom;
        let at = |k: u32| g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / 16.0);
        let off = |s: &Surface| (0..=16).map(|k| s.dist(at(k)).abs()).fold(0.0, f64::max);
        let gap = e.uses.iter().map(|u| off(&b.face(u.face).surface)).fold(0.0, f64::max);
        // A little more for what lies between the samples.
        let g = (**g).clone().with_gap(if gap > 1e-8 { 1.01 * gap } else { 0.0 });
        edges.push((id, out.add_edge(Arc::new(g), e.v.map(vert))));
    }
    for (_, f) in b.faces() {
        let edge = |e: EdgeId| edges.iter().find(|x| x.0 == e).unwrap().1;
        let fins = |l: &Loop| l.iter().map(|x| Fin { edge: edge(x.edge), fwd: x.fwd }).collect();
        out.add_face(Face::new(
            f.surface.clone(),
            f.sense,
            f.loops.iter().map(fins).collect::<Vec<Vec<Fin>>>(),
        ));
    }
    out
}

/// A tool that shares faces with the block: a box between some of its sides, or
/// a rod or ball that fits into one of its rounded edges and corners.
pub fn flush_tool(kind: usize, rng: &mut Rng) -> Body {
    let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
    let size = [40.0, 30.0, 20.0];
    // Between the sides on some axes, and anywhere on others.
    let span = |i: usize, r: &mut dyn FnMut(f64, f64) -> f64| {
        let (mut lo, mut hi) = (r(-2.0, 0.7 * size[i]), 0.0);
        if r(0.0, 1.0) < 0.5 {
            lo = 0.0;
        }
        hi += lo + r(1.0, size[i]);
        if r(0.0, 1.0) < 0.5 { (lo, size[i].max(lo + 1.0)) } else { (lo, hi) }
    };
    let b = match kind {
        0 => {
            let s = [0, 1, 2].map(|i| span(i, &mut r));
            block_between(vec3(s[0].0, s[1].0, s[2].0), vec3(s[0].1, s[1].1, s[2].1))
        }
        1 => {
            // Along x, y or z, in one of the four rounded edges there.
            let axis = r(0.0, 3.0) as usize;
            let z = [Vec3::X, Vec3::Y, Vec3::Z][axis];
            let at = |i: usize, r: &mut dyn FnMut(f64, f64) -> f64| {
                if r(0.0, 1.0) < 0.5 { 3.0 } else { size[i] - 3.0 }
            };
            let mut o = [0.0; 3];
            for (i, o) in o.iter_mut().enumerate() {
                *o = if i == axis { r(-2.0, 0.5 * size[i]) } else { at(i, &mut r) };
            }
            cylinder(&Frame::from_z(vec3(o[0], o[1], o[2]), z), 3.0, r(1.0, 45.0))
        }
        _ => {
            let at = |s: f64, r: &mut dyn FnMut(f64, f64) -> f64| {
                if r(0.0, 1.0) < 0.5 { 3.0 } else { s - 3.0 }
            };
            let o = vec3(at(40.0, &mut r), at(30.0, &mut r), at(20.0, &mut r));
            sphere(&Frame::from_z(o, Vec3::Z), 3.0)
        }
    };
    b.transformed(&Transform::rotate(Vec3::ZERO, vec3(0.3, 0.5, 0.8).unit(), 0.7))
}

/// A rod, box, ball or cone somewhere at the block.
pub fn tool(kind: usize, rng: &mut Rng) -> Body {
    let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
    let p = vec3(r(-1.0, 41.0), r(-1.0, 31.0), r(-1.0, 21.0));
    let z = vec3(r(-1.0, 1.0), r(-1.0, 1.0), r(-1.0, 1.0)).unit();
    let f = Frame::from_z(p, z);
    let b = match kind {
        0 => cylinder(&f.at(p - z * r(5.0, 60.0)), r(0.3, 6.0), r(5.0, 120.0)),
        1 => block(&f, vec3(r(1.0, 20.0), r(1.0, 20.0), r(1.0, 40.0))),
        2 => sphere(&f, r(0.5, 9.0)),
        _ => {
            let tip = if r(0.0, 1.0) < 0.3 { 0.0 } else { r(0.5, 6.0) };
            cone(&f, r(0.5, 6.0), tip, r(2.0, 40.0))
        }
    };
    b.transformed(&Transform::rotate(Vec3::ZERO, vec3(0.3, 0.5, 0.8).unit(), 0.7))
}

/// How much more a boolean on `loose` changes the volume than the same boolean
/// on `exact`, beyond what faces explain that are off by `off`. More than
/// rounding means that the result is wrong.
pub fn excess(exact: &Body, loose: &Body, got: &Body, tool: &Body, op: Op, off: f64) -> f64 {
    let want = boolean(exact, tool, op).unwrap();
    let base = |b: &Body| if op == Op::Intersect { 0.0 } else { mass(b).volume };
    let d = (mass(got).volume - base(loose)) - (mass(&want).volume - base(exact));
    let common = mass(&boolean(exact, tool, Op::Intersect).unwrap()).area;
    d.abs() - 2.0 * off * common
}
