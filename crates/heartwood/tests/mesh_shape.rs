//! Meshes have to have the shape of their body: nothing left out, nothing
//! covered twice, and so the right volume.

mod common;

use common::mesh_fault;
use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean};
use heartwood::convert::to_nurbs;
use heartwood::mass::mass;
use heartwood::math::{Frame, Vec3, vec::vec3};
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
        0 => ("cone", cone(&f, 5.0, 0.0, 10.0), e * (5.0 - 0.5 * h) + Vec3::Z * h, e * 2.0 + Vec3::Z),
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
