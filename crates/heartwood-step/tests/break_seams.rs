//! The seams that the writer adds. The reader of Heartwood takes them away again, so it
//! does not notice when one is missing. Euler's formula does. The report is
//! docs/research/break-step.md.

mod by_hand;
mod common;

use by_hand::*;
use common::{Rng, free, same};
use heartwood::Body;
use heartwood::boolean::{intersect, subtract, subtract_all, union};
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
    let off = off_faces(&t);
    assert!(off < 1e-9, "{name}: an edge is {off:e} beside its face");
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
        ("ring and shaft", 1, 1),
        ("two halves of a ring", 2, 0),
    ];
    let mut rng = Rng(21);
    let mut list: Vec<(&str, Body)> = common::all().into_iter().map(|x| (x.0, x.1)).collect();
    // These touch themselves in a point, which the formula does not know.
    list.retain(|x| !x.0.contains("without a hole"));
    list.extend(free::parts());
    let w = Place::WORLD;
    let at = |x: f64, y: f64, z: f64| w.at(vec3(x, y, z));
    let ring = torus(&w, 3.0, 1.0);
    let up = torus(&Place::from_z(vec3(5.0, 5.0, 12.5), Vec3::X), 2.0, 1.0);
    let box_ = block(&w, vec3(10.0, 10.0, 10.0));
    let cut = |a: &Body, b: &Body| subtract(a, b).unwrap();
    list.extend([
        // A piece of a ring that is a disc, and the dent that a ring leaves.
        (
            "bite of a ring",
            intersect(&ring, &block(&at(2.5, 0.2, 0.0), vec3(3.0, 0.9, 3.0))).unwrap(),
        ),
        ("dent of a ring", cut(&box_, &up)),
        // A hollow in the shape of a ring, and a shaft that leads into it.
        (
            "ring and shaft",
            cut(
                &box_,
                &union(
                    &torus(&at(5.0, 5.0, 5.0), 3.0, 1.0),
                    &cylinder(&at(8.0, 5.0, 5.0), 0.4, 9.0),
                )
                .unwrap(),
            ),
        ),
        // Two halves of a ring.
        ("two halves of a ring", cut(&ring, &block(&at(-0.1, -9.0, -9.0), vec3(0.2, 18.0, 18.0)))),
    ]);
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
        let off = off_faces(&t);
        assert!(off < 1e-9, "{name}: an edge is {off:e} beside its face");
        assert_eq!(euler(&t), euler(&text(name, &b)), "{name}");
        let import = read(t.as_bytes()).unwrap();
        assert!(import.warnings.is_empty(), "{name}: {:?}", import.warnings);
        let back = import.bodies[0].transformed(&small(1.0 / 3e-4));
        same(&b, &back, 1e-3).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

fn radial(a: f64) -> Vec3 {
    vec3(a.cos(), a.sin(), 0.0)
}

/// Round holes in the side of a rod with radius 4 or of what stands on it. They begin
/// inside, so each is as deep as it is drawn.
fn holes(b: &Body, list: &[(f64, f64, f64)]) -> Body {
    let tools: Vec<Body> = list
        .iter()
        .map(|&(a, z, r)| {
            cylinder(&Place::from_z(radial(a) * 2.8 + Vec3::Z * z, radial(a)), r, 9.0)
        })
        .collect();
    subtract_all(b, &tools).unwrap()
}

/// Two rows of holes that together leave no upright line free. The seam has to go from
/// hole to hole.
#[test]
fn a_seam_goes_by_way_of_holes() {
    let mut rng = Rng(31);
    let step = std::f64::consts::PI / 3.0;
    let rows: Vec<_> = (0..12)
        .map(|i| {
            (step * (i as f64 + if i < 6 { 0.0 } else { 0.5 }), if i < 6 { 3.0 } else { 7.0 }, 1.2)
        })
        .collect();
    let rod = holes(&cylinder(&Place::WORLD, 4.0, 10.0), &rows);
    let mut three = rows.clone();
    three.extend((0..6).map(|i| (step * (i as f64 + 0.2), 11.0, 1.2)));
    let long = holes(&cylinder(&Place::WORLD, 4.0, 14.0), &three);
    for (name, b) in [("two rows", rod), ("three rows", long)] {
        for i in 0..6 {
            let pose = if i == 0 { Transform::IDENTITY } else { rng.pose() };
            right(name, &b.transformed(&pose), 1, 0);
        }
    }
}

/// A rod that goes on as a cone. A hole is in the way where the rim between them starts,
/// and more of them where the seam of the cone would like to be. So the rim gets a second
/// vertex, and it lies before the first one.
#[test]
fn new_vertices_on_an_edge_are_in_order() {
    let w = Place::WORLD;
    let tip = union(&cylinder(&w, 4.0, 6.0), &cone(&w.at(Vec3::Z * 6.0), 4.0, 2.0, 5.0)).unwrap();
    for other in 0..12 {
        let a = 0.5 * other as f64;
        let list = [
            (0.0, 3.0, 0.5),
            (0.0, 8.0, 0.4),
            (std::f64::consts::PI, 8.0, 0.4),
            (a + 0.8, 8.0, 0.3),
            (a + 0.25, 3.0, 0.3),
        ];
        let near = |p: &(f64, f64, f64), q: &(f64, f64, f64)| {
            p.1 == q.1 && (radial(p.0) - radial(q.0)).norm() < 0.35
        };
        let mut own: Vec<(f64, f64, f64)> = Vec::new();
        for h in list {
            if !own.iter().any(|o| near(o, &h)) {
                own.push(h);
            }
        }
        let t = text("tip", &holes(&tip, &own));
        right("tip", &holes(&tip, &own), 1, 0);
        // Together the arcs of every circle go round once.
        assert!(
            arcs(&t).iter().all(|a| (a - std::f64::consts::TAU).abs() < 1e-9),
            "{:?}",
            arcs(&t)
        );
    }
}

/// For each circle of a file how far its edges go round together.
fn arcs(t: &str) -> Vec<f64> {
    let all: std::collections::HashMap<&str, &str> = t
        .lines()
        .filter(|l| l.starts_with('#'))
        .map(|l| l.trim_end_matches(");").split_once('=').unwrap())
        .collect();
    let ids = |s: &str| -> Vec<&str> {
        all[s].split(['(', ')', ',']).filter(|x| x.starts_with('#')).collect()
    };
    let place = |id: &str| {
        let x: Vec<f64> = all[id]
            .split_once(",(")
            .unwrap()
            .1
            .trim_end_matches(')')
            .split(',')
            .map(|x| x.parse().unwrap())
            .collect();
        vec3(x[0], x[1], x[2])
    };
    let mut sums: std::collections::HashMap<&str, f64> = Default::default();
    for e in all.keys().filter(|e| all[**e].starts_with("EDGE_CURVE(")) {
        let e = ids(e);
        if !all[e[2]].starts_with("CIRCLE(") {
            continue;
        }
        let f = ids(ids(e[2])[0]);
        let (o, z, x) = (place(f[0]), place(f[1]), place(f[2]));
        let angle = |v: &str| {
            let p = place(ids(v)[0]) - o;
            p.dot(z.cross(x)).atan2(p.dot(x))
        };
        let turn = std::f64::consts::TAU;
        let way = (angle(e[1]) - angle(e[0])).rem_euclid(turn);
        *sums.entry(e[2]).or_default() += if e[0] == e[1] { turn } else { way };
    }
    sums.into_values().collect()
}

/// The side of a hole just reaches over the place where the rod would have its seam.
#[test]
fn a_seam_does_not_cut_through_the_side_of_a_hole() {
    // Seen from the axis the hole reaches this far to either side.
    let (r, half) = (0.5, (0.5f64 / 4.0).asin());
    for by in [1e-2, 1e-3, 1e-4, 1e-5, 1e-6, -1e-5, -1e-3] {
        let b = holes(&cylinder(&Place::WORLD, 4.0, 6.0), &[(half - by, 3.0, r)]);
        right(&format!("{by}"), &b, 1, 0);
        let t = text("rod", &b);
        // The seam of the rod starts at z = 0. It passes outside of the hole.
        let mut n = 0;
        for l in t.lines().filter(|l| l.contains("=LINE('',")) {
            let id = l.split(',').nth(1).unwrap();
            let p = t.lines().find(|l| l.starts_with(&format!("{id}="))).unwrap();
            let p = p.split_once(",(").unwrap().1.trim_end_matches("));");
            let p: Vec<f64> = p.split(',').map(|x| x.parse().unwrap()).collect();
            if p[2] != 0.0 {
                continue;
            }
            n += 1;
            // How far the line passes the axis of the hole.
            let side = (vec3(p[0], p[1], 0.0)
                - radial(half - by) * vec3(p[0], p[1], 0.0).dot(radial(half - by)))
            .norm();
            assert!(side > r - 1e-9, "{by}: a seam {side} beside the hole");
        }
        assert_eq!(n, 1);
    }
}

/// Holes at the pole of a free-form ball and close to it, and cuts that pass it closely.
#[test]
fn free_faces_may_have_edges_near_their_poles() {
    let ball = to_nurbs(&sphere(&Place::WORLD, 2.0)).unwrap();
    let mut rng = Rng(12);
    for (r, x) in [(4e-3, 0.0), (3e-3, 6e-3), (0.1, 0.0), (0.1, 0.099), (0.1, 0.101), (0.5, 0.45)] {
        let rod = cylinder(&Place::WORLD.at(vec3(x, 0.0, 1.0)), r, 5.0);
        let b = subtract(&ball, &rod).unwrap();
        for i in 0..3 {
            let pose = if i == 0 { Transform::IDENTITY } else { rng.pose() };
            right(&format!("hole {r} {x}"), &b.transformed(&pose), 1, 0);
        }
    }
    for by in [1e-3, 1e-2, 0.1, 0.5] {
        for side in [1.0, -1.0] {
            let cut = block(&Place::WORLD.at(vec3(by, -5.0, -5.0)), vec3(9.0, 10.0, 10.0));
            let b = if side > 0.0 { subtract(&ball, &cut) } else { intersect(&ball, &cut) };
            right(&format!("cut {by} {side}"), &b.unwrap(), 1, 0);
        }
    }
}
