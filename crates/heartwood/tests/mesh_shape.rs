//! Meshes have to have the shape of their body: nothing left out, nothing
//! covered twice, and so the right volume.

mod common;

use common::mesh_fault;
use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean, subtract};
use heartwood::convert::to_nurbs;
use heartwood::mass::mass;
use heartwood::math::{
    Frame, Vec3,
    vec::{vec2, vec3},
};
use heartwood::mesh::triangulate::orient2d;
use heartwood::mesh::{MeshOptions, mesh_serial};
use heartwood::primitives::*;
use heartwood::topo::Body;
use std::f64::consts::{PI, TAU};

/// A body with a place on its side and the outward normal there.
fn round_body(rng: &mut Rng, kind: usize) -> (&'static str, Body, Vec3, Vec3) {
    let a = TAU * rng.unit();
    let e = vec3(a.cos(), a.sin(), 0.0);
    let h = 1.0 + 8.0 * rng.unit();
    let f = Frame::WORLD;
    match kind {
        0 => {
            ("cone", cone(&f, 5.0, 0.0, 10.0), e * (5.0 - 0.5 * h) + Vec3::Z * h, e * 2.0 + Vec3::Z)
        }
        1 => ("cylinder", cylinder(&f, 5.0, 10.0), e * 5.0 + Vec3::Z * h, e),
        2 => {
            let n = e * (0.15 * h).cos() + Vec3::Z * (0.15 * h).sin();
            ("ball", sphere(&f, 5.0), n * 5.0, n)
        }
        _ => {
            let n = e * h.cos() + Vec3::Z * h.sin();
            ("torus", torus(&f, 5.0, 2.0), e * 5.0 + n * 2.0, n)
        }
    }
}

/// A tool that reaches `depth` below a place on a surface: the edge of a box, a
/// rod that lies on it, or a ball.
fn shallow(rng: &mut Rng, kind: usize, at: Vec3, out: Vec3, depth: f64) -> (&'static str, Body) {
    let o = out.unit();
    let t = o.any_perp();
    let turn = PI * rng.unit();
    let along = t * turn.cos() + o.cross(t) * turn.sin();
    let low = at - o * depth;
    match kind {
        0 => {
            // Both sides at the edge are at 45 degrees to the normal.
            let s = along.cross(o);
            let (x, y) = ((o + s).unit(), (o - s).unit());
            let z = x.cross(y);
            ("edge", block(&Frame { o: low - z * 2.0, x, y, z }, vec3(4.0, 4.0, 4.0)))
        }
        1 => ("rod", cylinder(&Frame::from_z(low + o * 0.5 - along * 2.0, along), 0.5, 4.0)),
        _ => ("ball", sphere(&Frame::from_z(low + o * 0.7, along), 0.7)),
    }
}

/// The faces around a shallow notch have loops with two or three corners, and
/// some of them have no area at all. They must not change what else is inside
/// the face, such as the tip of a cone.
#[test]
fn shallow_notches_do_not_change_the_shape() {
    let mut rng = Rng::new(3);
    let mut wrong = Vec::new();
    let mut seen = 0;
    for case in 0..720 {
        let (name, body, at, out) = round_body(&mut rng, case % 4);
        let depth = 10f64.powf(-4.0 + 2.7 * rng.unit());
        let (tool, t) = shallow(&mut rng, case / 4 % 3, at, out, depth);
        let Ok(both) = boolean(&body, &t, Op::Intersect) else { continue };
        let common = mass(&both).volume;
        for op in [Op::Subtract, Op::Intersect] {
            let Ok(b) = boolean(&body, &t, op) else { continue };
            if b.is_empty() {
                continue;
            }
            let volume = if op == Op::Subtract { mass(&body).volume - common } else { common };
            for chord in [0.1, 0.01] {
                let free = (case % 5 == 0).then(|| to_nurbs(&b).unwrap());
                for (b, like) in [(Some(&b), ""), (free.as_ref(), " as nurbs")] {
                    let Some(b) = b else { continue };
                    seen += 1;
                    if let Some(e) = mesh_fault(b, volume, chord) {
                        wrong.push(format!("{case}: {op:?} {name}{like} and {tool}, {depth:.5} deep, chord {chord}: {e}"));
                    }
                }
            }
        }
    }
    assert!(seen > 2500, "{seen} meshes only");
    assert!(wrong.is_empty(), "{} of {seen} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// A plate with a slot that is thinner than the chord height between two arcs.
/// The chords of the arcs cross, and the region between them would be covered
/// twice. The edges have to get finer until they do not.
#[test]
fn thin_slots_do_not_cross_themselves() {
    let mut wrong = Vec::new();
    for wall in [0.006, 0.003, 0.0015] {
        for i in 0..60 {
            let big = 5.02 + 2.48 * i as f64 / 59.0;
            let (s, c) = 0.3f64.sin_cos();
            let e = vec3(c, s, 0.0);
            let up = |x: f64, z: f64| Frame::from_zx(e * x + Vec3::Z * z, Vec3::Z, e);
            let moon = subtract(
                &cylinder(&up(0.0, -1.0), 5.0, 4.0),
                &cylinder(&up(big - 5.0 + wall, -2.0), big, 6.0),
            );
            let plate =
                block(&Frame { o: vec3(-9.0, -9.0, 0.0), ..Frame::WORLD }, vec3(18.0, 18.0, 2.0));
            let body = subtract(&plate, &moon.unwrap()).unwrap();
            let m = mesh_serial(&body, &MeshOptions { chord: 0.01, angle: 0.5 });
            // The edges around the top, which are those without a partner in it.
            let mut rim = Vec::new();
            for t in &m.triangles {
                if t.iter().all(|&i| m.positions[i as usize][2] == 2.0) {
                    rim.extend((0..3).map(|k| (t[k], t[(k + 1) % 3])));
                }
            }
            let all: std::collections::HashSet<_> = rim.iter().copied().collect();
            rim.retain(|&(a, b)| !all.contains(&(b, a)));
            let at = |i: u32| vec2(m.positions[i as usize][0], m.positions[i as usize][1]);
            let apart =
                |a, b, c, d| orient2d(at(a), at(b), at(c)) * orient2d(at(a), at(b), at(d)) < 0.0;
            let cross =
                |&(a, b): &(u32, u32), &(c, d): &(u32, u32)| apart(a, b, c, d) && apart(c, d, a, b);
            let n =
                rim.iter().map(|x| rim.iter().filter(|y| cross(x, y)).count()).sum::<usize>() / 2;
            if n > 0 || !m.is_closed() || !m.bad_faces.is_empty() {
                wrong.push(format!(
                    "wall {wall}, radius {big:.3}: {n} crossings, bad {:?}",
                    m.bad_faces
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
