//! Solids and moves that several tests share.
#![allow(dead_code)]

use heartwood::audit::Rng;
use heartwood::boolean::{subtract, union as unite};
use heartwood::mass::mass;
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::mesh::{MeshOptions, mesh_serial};
use heartwood::primitives::*;
use heartwood::topo::Body;

/// Solids with every kind of analytic face, also with poles, an apex, holes and
/// faces that go all the way round.
pub fn parts() -> Vec<(&'static str, Body)> {
    let f = Frame::from_zx(vec3(0.3, -0.2, 0.5), vec3(0.2, -0.4, 0.9), Vec3::X);
    let at = |x: f64, y: f64, z: f64| f.at(f.to_world(vec3(x, y, z)));
    let cut = |a: &Body, b: &Body| subtract(a, b).unwrap();
    let block = block(&f, vec3(4.0, 3.0, 2.0));
    vec![
        ("sphere", sphere(&f, 1.5)),
        ("torus", torus(&f, 3.0, 1.0)),
        ("cylinder", cylinder(&f, 1.2, 2.5)),
        ("cone", cone(&f, 1.5, 0.0, 2.0)),
        ("frustum", cone(&f, 1.5, 0.7, 2.0)),
        ("drilled block", cut(&block, &cylinder(&at(2.0, 1.5, -1.0), 0.6, 4.0))),
        ("block with a dent", cut(&block, &sphere(&at(1.0, 1.0, 2.0), 0.7))),
        ("notched sphere", cut(&sphere(&f, 1.5), &block)),
        ("drilled sphere", cut(&sphere(&f, 1.5), &cylinder(&at(0.2, 0.1, -3.0), 0.5, 6.0))),
        ("cut torus", cut(&torus(&f, 3.0, 1.0), &block)),
        ("drilled torus", cut(&torus(&f, 3.0, 1.0), &cylinder(&at(3.0, 0.0, -3.0), 0.5, 6.0))),
        ("crossing rods", unite(&cylinder(&at(0.0, 0.0, -2.0), 1.0, 4.0), &rod(&f)).unwrap()),
        ("notched cone", cut(&cone(&f, 1.5, 0.0, 2.0), &block)),
    ]
}

fn rod(f: &Frame) -> Body {
    cylinder(&Frame::from_zx(f.o - f.x * 2.0, f.x, f.z), 0.8, 4.0)
}

/// A turn and a small move that put nothing in a special place.
pub fn any_move(rng: &mut Rng) -> Transform {
    let mut r = || rng.unit() - 0.5;
    Transform::rotate(Vec3::ZERO, vec3(r(), r(), r()).unit(), 3.0 * r())
        .after(&Transform::translate(vec3(2.0 * r(), 2.0 * r(), 2.0 * r())))
}

/// What is wrong with the mesh of a body, if anything. Every triangle is within
/// the chord height of the true surface, which says how far off the volume may
/// be.
pub fn mesh_fault(b: &Body, volume: f64, chord: f64) -> Option<String> {
    let m = mesh_serial(b, &MeshOptions { chord, angle: 0.5 }).unwrap();
    if !m.is_closed() {
        return Some("not closed".into());
    }
    if !m.bad_faces.is_empty() {
        return Some(format!("bad faces {:?}", m.bad_faces));
    }
    let off = (m.volume() - volume).abs();
    let most = chord * m.area().max(mass(b).area) + 1e-9 * volume;
    (off > most).then(|| format!("volume {} instead of {volume}", m.volume()))
}
