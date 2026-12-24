//! A rounded block whose faces are a little off their edges, as in files of
//! other programs, and random tools to cut it with. The example `loose_edges`
//! uses this, too.
#![allow(dead_code)]

use heartwood::audit::{Rng, closure};
use heartwood::boolean::{Op, boolean, point_in_body, union_all};
use heartwood::mass::{mass, reference_point};
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::topo::{Body, Face, Fin};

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
    // The volume of a body with gaps depends on the point it is measured from.
    let moved = reference_point(got).dist(reference_point(loose));
    // So the slits along the edges that the tool covers count, too: faces on
    // both sides, each off by less than 2 `off`, seen from that point.
    let about = reference_point(loose);
    let slits: f64 = exact
        .edges()
        .map(|(_, e)| {
            let g = &e.geom;
            let points = (0..24).map(|k| g.curve.eval(g.t0 + (g.t1 - g.t0) * (k as f64 + 0.5) / 24.0));
            let covered = points.filter(|&p| point_in_body(tool, p, 1e-9) == Some(true));
            covered.map(|p| 4.0 * off * p.dist(about) / 3.0).sum::<f64>() * g.length_hint() / 24.0
        })
        .sum();
    d.abs() - 2.0 * off * common - closure(loose).norm() * moved - slits
}
