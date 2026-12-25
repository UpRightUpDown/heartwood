//! The seams that the writer adds. The reader of Heartwood takes them away again, so it
//! does not notice when one is missing. Euler's formula does. The report is
//! docs/research/break-step.md.

mod by_hand;
mod common;

use by_hand::*;
use common::{Rng, free, same};
use heartwood::Body;
use heartwood::boolean::{subtract_all, union};
use heartwood::convert::to_nurbs;
use heartwood::mass::volume;
use heartwood::math::{Frame as Place, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood_step::{WriteOptions, read, write};

fn text(name: &str, b: &Body) -> String {
    let mut out = Vec::new();
    let messages = write(&[b], &WriteOptions::default(), &mut out).unwrap();
    assert!(messages.is_empty(), "{name}: {messages:?}");
    String::from_utf8(out).unwrap()
}

/// The file has as many vertices, edges and faces as a solid with these shells and
/// handles, and the same body comes back.
fn right(name: &str, b: &Body, shells: i64, handles: i64) {
    let t = text(name, b);
    assert_eq!(euler(&t), 2 * (shells - handles), "{name}");
    let import = read(t.as_bytes()).unwrap();
    assert!(import.warnings.is_empty(), "{name}: {:?}", import.warnings);
    let (got, want) = (import.bodies.iter().map(volume).sum::<f64>(), volume(b));
    assert!((got - want).abs() < 1e-7 * want, "{name}: {got} instead of {want}");
}

#[test]
fn every_face_is_a_disc_with_holes() {
    // Shells and handles where these are not 1 and 0.
    let special = [
        ("torus", 1, 1),
        ("hollow", 2, 1),
        ("two lumps", 2, 0),
        ("torus with peg", 1, 1),
        ("plate", 1, 16),
        ("cut torus", 1, 1),
        ("drilled block", 1, 1),
        ("drilled sphere", 1, 1),
        ("drilled torus", 1, 2),
    ];
    let mut rng = Rng(21);
    let mut list: Vec<(&str, Body)> = common::all().into_iter().map(|x| (x.0, x.1)).collect();
    // These touch themselves in a point, which the formula does not know.
    list.retain(|x| !x.0.contains("without a hole"));
    list.extend(free::parts());
    for (name, b) in list {
        let (_, s, g) = special.into_iter().find(|x| x.0 == name).unwrap_or((name, 1, 0));
        for i in 0..4 {
            let c = if i == 0 { b.clone() } else { b.transformed(&rng.pose()) };
            right(name, &c, s, g);
            if i < 2 && name != "plate" {
                right(name, &to_nurbs(&c).unwrap(), s, g);
            }
        }
    }
}

/// Places around the middle of a body, each with a direction, that are not close to each
/// other.
fn spread(
    rng: &mut Rng,
    n: usize,
    apart: f64,
    one: impl Fn(&mut Rng) -> (Vec3, Vec3),
) -> Vec<(Vec3, Vec3)> {
    let mut out: Vec<(Vec3, Vec3)> = Vec::new();
    for _ in 0..200 {
        let p = one(rng);
        if out.len() < n && out.iter().all(|q| q.0.dist(p.0) > apart) {
            out.push(p);
        }
    }
    out
}

/// Holes that do not go through, so a body keeps its handles. They lie wherever a seam
/// would like to be.
#[test]
fn seams_find_their_way_between_holes() {
    let mut rng = Rng(8);
    let w = Place::WORLD;
    let drill = |b: &Body, holes: &[(Vec3, Vec3)], r: f64| {
        let tools: Vec<Body> =
            holes.iter().map(|&(p, d)| cylinder(&Place::from_z(p - d * 0.3, d), r, 3.0)).collect();
        subtract_all(b, &tools).unwrap()
    };
    for k in 0..60 {
        let n = 1 + k % 8;
        let around = |rng: &mut Rng| {
            let a = rng.unit() * 6.3;
            vec3(a.cos(), a.sin(), 0.0)
        };
        let r = 0.2 + 0.5 * rng.unit();
        let holes = spread(&mut rng, n, 2.6 * r, |rng| {
            let d = rng.vec(1.0).unit();
            (d * 5.0, d)
        });
        let ball = drill(&sphere(&w, 5.0), &holes, r);
        let holes = spread(&mut rng, n, 2.6 * r, |rng| {
            let d = around(rng);
            (d * 4.0 + Vec3::Z * (1.0 + 4.0 * rng.unit()), d)
        });
        let rod = drill(&cylinder(&w, 4.0, 6.0), &holes, r);
        // A rod that goes on as a cone. Both sides have their holes and share a rim.
        let tip =
            union(&cylinder(&w, 4.0, 6.0), &cone(&w.at(Vec3::Z * 6.0), 4.0, 2.0, 5.0)).unwrap();
        let mut both = holes.clone();
        both.extend(spread(&mut rng, n, 2.6 * r, |rng| {
            let (d, z) = (around(rng), 1.0 + 3.0 * rng.unit());
            (d * (4.0 - 0.4 * z) + Vec3::Z * (6.0 + z), d)
        }));
        let tip = drill(&tip, &both, r.min(0.5));
        let holes = spread(&mut rng, n, 2.6 * r, |rng| {
            let (d, a) = (around(rng), rng.unit() * 6.3);
            let e = d * a.cos() + Vec3::Z * a.sin();
            (d * 6.0 + e * 2.5, e)
        });
        let ring = drill(&torus(&w, 6.0, 2.5), &holes, r);
        let pose = if k % 2 == 0 { Transform::IDENTITY } else { rng.pose() };
        for (name, b, handles) in
            [("ball", ball, 0), ("rod", rod, 0), ("tip", tip, 0), ("ring", ring, 1)]
        {
            right(&format!("{name} {k}"), &b.transformed(&pose), 1, handles);
        }
    }
}

/// Flat cuts whose circles run through the poles of the ball, exactly or nearly.
#[test]
fn a_ball_may_have_an_edge_at_its_pole() {
    let f = Place::WORLD;
    for by in [0.0, 1e-9, 1e-7, 1e-5, 1e-3, 1e-2] {
        for second in [false, true] {
            // The plane goes through a place beside the pole, 5 from the middle.
            let normal = vec3(1.0, 0.0, 1.0).unit();
            let pole = vec3(by, 0.0, (25.0 - by * by).sqrt());
            let place = |n: Vec3, p: Vec3| Place::from_z(n * p.dot(n), n);
            let cap = |n: Vec3, p: Vec3| cylinder(&place(n, p), 9.0, 9.0);
            let mut tools = vec![cap(normal, pole)];
            if second {
                tools.push(cap(-normal, -pole));
            }
            let b = subtract_all(&sphere(&f, 5.0), &tools).unwrap();
            right(&format!("{by} {second}"), &b, 1, 0);
        }
    }
}

/// Parts that are smaller than a thousandth of a millimetre have their own vertices.
#[test]
fn tiny_parts_keep_their_vertices_apart() {
    let small = |s: f64| Transform::scale(Vec3::ZERO, s);
    for (name, b) in free::parts() {
        let c = b.transformed(&small(3e-4));
        let t = text(name, &c);
        assert_eq!(euler(&t), euler(&text(name, &b)), "{name}");
        let import = read(t.as_bytes()).unwrap();
        assert!(import.warnings.is_empty(), "{name}: {:?}", import.warnings);
        let back = import.bodies[0].transformed(&small(1.0 / 3e-4));
        same(&b, &back, 1e-3).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}
