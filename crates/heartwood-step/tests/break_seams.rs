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
use std::f64::consts::PI;

fn text(name: &str, b: &Body) -> String {
    let mut out = Vec::new();
    let messages = write(&[b], &WriteOptions::default(), &mut out).unwrap();
    assert!(messages.is_empty(), "{name}: {messages:?}");
    String::from_utf8(out).unwrap()
}

/// The file has as many vertices, edges and faces as a solid with these shells and
/// handles, and the same body comes back.
fn right(name: &str, b: &Body, shells: i64, handles: i64) {
    right_with(name, b, shells, handles, volume(b));
}
/// The same for a body whose volume is known.
fn right_with(name: &str, b: &Body, shells: i64, handles: i64, want: f64) {
    let t = text(name, b);
    assert_eq!(euler(&t), 2 * (shells - handles), "{name}");
    let off = off_faces(&t);
    assert!(off < 1e-9, "{name}: an edge is {off:e} beside its face");
    let import = read(t.as_bytes()).unwrap();
    assert!(import.warnings.is_empty(), "{name}: {:?}", import.warnings);
    let got = import.bodies.iter().map(|b| volume(b)).sum::<f64>();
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
        ("bored barrel", 1, 1),
        ("bored flare", 1, 1),
        ("hollow barrel", 2, 0),
        ("hollow flare", 2, 0),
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
            // A torus that meets its axis has no such form.
            if i < 2
                && name != "plate"
                && let Ok(c) = to_nurbs(&c)
            {
                right(name, &c, s, g);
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

/// A ball with eight round holes of radius 0.5, whose bottoms are 4 from the middle, and
/// its volume. The rims pass a pole of each axis that the kernel itself would try for a
/// ball, at this angle.
fn dimpled(by: f64) -> (Body, f64) {
    let axes = [
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.7, 0.4],
        [0.5, -1.0, 0.6],
        [-0.3, 0.5, 1.0],
        [1.0, 0.2, -0.9],
        [0.9, -0.8, -0.35],
    ];
    let a = 0.1f64.asin() + by;
    let tools = axes.map(|z| {
        let z = vec3(z[0], z[1], z[2]).unit();
        let side = z.cross(vec3(0.3, 0.5, -0.8)).unit();
        let d = z * a.cos() + side * a.sin();
        cylinder(&Place::from_z(d * 4.0, d), 0.5, 3.0)
    });
    let b = subtract_all(&sphere(&Place::WORLD, 5.0), &tools).unwrap();
    // Each hole is a cylinder and the cap of the ball over it.
    let h = 5.0 - 24.75f64.sqrt();
    let hole = PI * (0.25 * (1.0 - h) + h * h * (5.0 - h / 3.0));
    (b, PI * 500.0 / 3.0 - 8.0 * hole)
}

/// What is left for a seam are the axes of the holes.
#[test]
fn a_ball_may_have_edges_at_all_poles_but_those_of_its_edges() {
    for by in [0.0, 1e-7, 1e-4, 4e-4] {
        let (b, want) = dimpled(by);
        right_with(&format!("{by}"), &b, 1, 0, want);
    }
}

/// A seam that ended at a pole 0.002 beside the rim of a hole would leave a sliver there.
#[test]
fn a_seam_of_a_ball_does_not_end_next_to_an_edge() {
    let a = 0.1f64.asin() + 4e-4;
    let d = vec3(a.sin(), 0.0, a.cos());
    let tool = cylinder(&Place::from_z(d * 4.0, d), 0.5, 3.0);
    let t = text("", &subtract(&sphere(&Place::WORLD, 5.0), &tool).unwrap());
    let line = |id: &str| t.lines().find_map(|l| l.strip_prefix(&format!("{id}="))).unwrap();
    let mut on = 0;
    for v in t.lines().filter_map(|l| l.split_once("=VERTEX_POINT('',")) {
        let p = line(v.1.trim_end_matches(");"));
        let p = p.trim_start_matches("CARTESIAN_POINT('',(").trim_end_matches("));");
        let p: Vec<f64> = p.split(',').map(|x| x.parse().unwrap()).collect();
        let p = vec3(p[0], p[1], p[2]);
        let (up, out) = (p.dot(d), p.cross(d).norm());
        let off = (out - 0.5).hypot(up - 24.75f64.sqrt());
        assert!(!(1e-9..0.005).contains(&off), "{p:?} is {off} beside the rim");
        on += (off < 1e-9) as usize;
    }
    assert_eq!(on, 1);
}

#[test]
#[ignore = "the volume is 255.6 and not 517.4: work_surface in chart.rs:1249 of the kernel has \
            eight axes to choose from, and takes the best one even if an edge runs through its pole"]
fn a_ball_with_edges_at_all_poles_keeps_its_volume() {
    for by in [0.0, 1e-9, 1e-7, 1e-4] {
        let (b, want) = dimpled(by);
        let got = volume(&b);
        assert!((got - want).abs() < 1e-6, "{by}: {got} instead of {want}");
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

/// A rod that goes on as a cone. Holes are in the way where the rim between them starts and
/// opposite, and one more on each side of the rim at the next place that is tried, which
/// is 2.4 further on. So the rim gets two new vertices, once with the second one before
/// the first. A round notch in the rim makes it an edge with two ends, on which the order
/// is not the same all the way round.
#[test]
fn new_vertices_on_an_edge_are_in_order() {
    let w = Place::WORLD;
    let tip = union(&cylinder(&w, 4.0, 6.0), &cone(&w.at(Vec3::Z * 6.0), 4.0, 2.0, 5.0)).unwrap();
    for (a, b) in [(2.4, 4.8), (4.8, 2.4)] {
        let list = [0.0, PI].iter().flat_map(|&a| [(a, 3.0, 0.5), (a, 8.0, 0.4)]);
        let list = list.chain([(0.0, 6.0, 0.2)]);
        let list: Vec<_> = list.chain([(a, 3.0, 0.4), (b, 8.0, 0.3)]).collect();
        let b = holes(&tip, &list);
        right("tip", &b, 1, 0);
        // Together the arcs of a circle go round once, and those of the rim as far as the
        // notch lets them.
        let rim = 2.0 * (PI - 0.05f64.asin());
        let all = arcs(&text("tip", &b));
        let is = |x: f64| all.iter().filter(|a| (*a - x).abs() < 1e-9).count();
        assert!(is(rim) == 1 && is(2.0 * PI) + 1 == all.len(), "{all:?}");
        // All of this in a tenth of a thousandth of the size.
        let small = b.transformed(&Transform::scale(Vec3::ZERO, 1e-4));
        let t = text("small", &small);
        assert_eq!(euler(&t), 2);
        assert!(off_faces(&t) < 1e-9);
        assert_eq!(
            t.matches("=VERTEX_POINT(").count(),
            text("", &b).matches("=VERTEX_POINT(").count()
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

/// The side of a hole just reaches over the place where the rod would have its seam. The
/// hole is tilted upwards by some angles, so that the outermost place of its rim is not
/// always one at which the search looks.
#[test]
fn a_seam_does_not_cut_through_the_side_of_a_hole() {
    // Seen from the axis the hole reaches this far to either side.
    let (r, half) = (0.5, (0.5f64 / 4.0).asin());
    let all = [1e-2, 1e-3, 1e-4, 1e-5, 1e-6, -1e-5, -1e-3];
    for (by, tilt) in all.iter().flat_map(|&by| [0.0, 0.2, 0.37, 0.5, 0.63].map(|t| (by, t))) {
        let d = radial(half - by) * f64::cos(tilt) + Vec3::Z * tilt.sin();
        let tool = cylinder(&Place::from_z(d * 2.8 + Vec3::Z * 2.0, d), r, 9.0);
        let b = subtract(&cylinder(&Place::WORLD, 4.0, 9.0), &tool).unwrap();
        for (form, b) in [("rod", b.clone()), ("free-form rod", to_nurbs(&b).unwrap())] {
            let name = format!("{form} {by} {tilt}");
            right(&name, &b, 1, 0);
            let t = text(&name, &b);
            // The seam of the rod starts at z = 0. Every other edge from there to a higher
            // place would be on the hole, which does not reach down so far.
            let place = |id: &str| {
                let l = t.lines().find(|l| l.starts_with(&format!("{id}="))).unwrap();
                let l = l.split_once('(').unwrap().1;
                l.trim_end_matches(");").split(',').skip(1).map(str::to_string).collect()
            };
            let corner = |id: &str| -> Vec3 {
                let v: Vec<String> = place(id);
                let p: Vec<String> = place(&v[0]);
                let p = p.iter().map(|x| x.trim_matches(['(', ')']).parse().unwrap());
                let p: Vec<f64> = p.collect();
                vec3(p[0], p[1], p[2])
            };
            let mut n = 0;
            for l in t.lines().filter(|l| l.contains("=EDGE_CURVE('',")) {
                let v: Vec<&str> = l.split(',').skip(1).take(2).collect();
                let (p, q) = (corner(v[0]), corner(v[1]));
                if (p.z == 0.0) == (q.z == 0.0) {
                    continue;
                }
                n += 1;
                // How far the line passes the axis of the hole, if on the same side of the
                // rod. It is not so close that others see the two as one.
                let (p, mid) = (vec3(p.x, p.y, 0.0), radial(half - by));
                let side = (p - mid * p.dot(mid)).norm();
                let far = p.dot(mid) < 0.0;
                assert!(far || side > r + 5e-6, "{name}: a seam {side} beside the hole");
            }
            assert_eq!(n, 1, "{name}");
        }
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

/// A post with a round front from (0, 0) to (2, 0), which is two faces, one over the
/// other. Both are on one spline surface, which goes only from `low` to `high`.
fn post(low: f64, high: f64) -> String {
    let mut h = Hand::default();
    let mut frame = Frame::default();
    let bow = |z: f64| [[0.0, 0.0, z], [1.0, -1.0, z], [2.0, 0.0, z]];
    let back = |z: f64| [[2.0, 2.0, z], [0.0, 2.0, z]];
    let ring = |z: f64| vec![bow(z)[0], bow(z)[2], back(z)[0], back(z)[1]];
    for z in [0.0, 1.0, 2.0] {
        let ends = ",(3,3),(0.,1.),.UNSPECIFIED.";
        let c = h.spline("B_SPLINE_CURVE_WITH_KNOTS", 2, &bow(z), ends);
        let v = [0, 2].map(|i| frame.vertex(&mut h, bow(z)[i]));
        frame.join(v, h.edge(v[0], v[1], c));
    }
    let rows: Vec<_> = (0..3)
        .map(|i| format!("({})", [low, high].map(|z| format!("#{}", h.point(bow(z)[i]))).join(",")))
        .collect();
    let s = h.add(&format!(
        "B_SPLINE_SURFACE_WITH_KNOTS('',2,1,({}),.UNSPECIFIED.,.F.,.F.,.F.,(3,3),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.)",
        rows.join(",")
    ));
    let mut faces = Vec::new();
    for z in [0.0, 1.0] {
        let (p, q) = (bow(z), bow(z + 1.0));
        let uses = frame.around(&mut h, &[p[0], p[2], q[2], q[0]]);
        let b = h.bound(&uses);
        faces.push(h.face(&[b], s, true));
    }
    let (a, m, b) = (ring(0.0), ring(1.0), ring(2.0));
    for f in [
        a.iter().rev().copied().collect(),
        b.clone(),
        vec![a[1], a[2], b[2], b[1], m[1]],
        vec![a[2], a[3], b[3], b[2]],
        vec![a[3], a[0], m[0], b[0], b[3]],
    ] {
        faces.push(frame.flat(&mut h, &f, false));
    }
    let solid = h.solid(&faces);
    h.text(&[solid])
}

/// The heights over which each spline surface of a file goes.
fn heights(t: &str) -> Vec<[f64; 2]> {
    let line = |id: &str| t.lines().find_map(|l| l.strip_prefix(&format!("{id}="))).unwrap();
    let z =
        |id: &str| line(id).trim_end_matches("));").rsplit(',').next().unwrap().parse().unwrap();
    t.lines()
        .filter_map(|l| l.split_once("=B_SPLINE_SURFACE_WITH_KNOTS('',2,1,(("))
        .map(|(_, l)| {
            let all = l.split("))").next().unwrap().split([',', '(', ')']);
            all.filter(|x| !x.is_empty())
                .map(z)
                .fold([9.0, -9.0], |r: [f64; 2], z: f64| [r[0].min(z), r[1].max(z)])
        })
        .collect()
}

/// A surface in a file may end up to a thousandth before the edges of its face. What is
/// written reaches them.
#[test]
fn a_surface_that_ends_before_its_face_is_written_longer() {
    let gap = 4e-4;
    for (low, high) in [(0.0, 2.0), (gap, 2.0), (0.0, 2.0 - gap), (gap, 2.0 - gap)] {
        let b = with_volume(&post(low, high), 28.0 / 3.0);
        let t = text("post", &b);
        let all = heights(&t);
        assert!(!all.is_empty());
        // Each face has a surface for all of its height.
        for z in [[0.0, 1.0], [1.0, 2.0]] {
            let whole = |s: &&[f64; 2]| s[0] < z[0] + 1e-9 && s[1] > z[1] - 1e-9;
            assert!(all.iter().any(|s| whole(&s)), "{low} {high}: {all:?}");
        }
        with_volume(&t, 28.0 / 3.0);
    }
}

/// A free-form rod whose lower half has lost its front and whose upper half its back, with
/// a slot between the two on one side. What is left of the round face goes further than
/// once round without closing, so no upright line is free of it. The writer cannot cut
/// such a face, and says so.
#[test]
fn a_face_that_overlaps_itself_all_the_way_round_is_refused() {
    let b = to_nurbs(&cylinder(&Place::WORLD, 4.0, 2.0)).unwrap();
    let tools = [
        block_between(vec3(-9.0, -9.0, -1.0), vec3(9.0, -2.0, 1.0)),
        block_between(vec3(-9.0, 2.0, 1.0), vec3(9.0, 9.0, 3.0)),
        block_between(vec3(2.9, -9.0, 0.8), vec3(9.0, 9.0, 1.2)),
    ];
    let b = subtract_all(&b, &tools).unwrap();
    let mut out = Vec::new();
    let messages = write(&[&b], &WriteOptions::default(), &mut out);
    let messages = format!("{messages:?}");
    assert!(messages.contains("found no seam"), "{messages}");
}

/// A rod with a diamond that stands out on the left of a place on its wall, and a hollow
/// one on the right of it. Both have a corner there. Holes leave no other upright line
/// free, and a line through this corner would come to a vertex that the boundary passes
/// twice. Which of the two holes it joins would then depend on their order.
#[test]
fn a_seam_does_not_go_through_a_corner_that_two_holes_share() {
    for flip in [1.0, -1.0] {
        let d = |y: f64, z: f64| vec3(0.0, y, z).unit();
        // A block from the corner to the side `s`, turned by 45 degrees about x.
        let diamond = |s: f64| {
            let f = Place::from_zx(vec3(3.0, 0.0, 3.0), d(s, -s), d(s, s));
            block(&f, vec3(1.0, 2.0, 1.0))
        };
        let (out, hollow) = (diamond(flip), diamond(-flip));
        let b = union(&cylinder(&Place::WORLD, 4.0, 6.0), &out).unwrap();
        let b = subtract(&b, &hollow).unwrap();
        let n = 7;
        let fence: Vec<_> = (0..2 * n)
            .map(|k| (0.65 + (k as f64) * 0.38, if k % 2 == 0 { 1.5 } else { 4.5 }, 0.95))
            .collect();
        let b = holes(&b, &fence);
        right(&format!("{flip}"), &b, 1, 0);
        let t = text("rod", &b);
        let id = |l: &str| l.split('=').next().unwrap().to_owned();
        let point = |l: &str| {
            let p = l.split_once("=CARTESIAN_POINT('',(")?.1.trim_end_matches("));");
            let p: Vec<f64> = p.split(',').map(|x| x.parse().unwrap()).collect();
            Some(vec3(p[0], p[1], p[2]).dist(vec3(4.0, 0.0, 3.0)))
        };
        let near = t.lines().filter(|l| point(l).is_some_and(|d| d < 1e-6)).map(id);
        let ends: Vec<String> = near.map(|p| format!("=VERTEX_POINT('',{p});")).collect();
        let vertex = t.lines().find(|l| ends.iter().any(|e| l.ends_with(e))).map(id).unwrap();
        // Two edges on the wall for each diamond, and one from the corner outwards and one
        // inwards.
        let uses = |l: &&str| {
            l.split_once("=EDGE_CURVE('',")
                .is_some_and(|e| e.1.split(',').take(2).any(|v| v == vertex))
        };
        assert_eq!(t.lines().filter(uses).count(), 6);
    }
}

/// What is left of the wall of a free-form rod after a flat cut has a gap from 230 to 350
/// degrees. The surface could start in its middle, but it already has a joint at 270.
#[test]
fn a_closed_surface_starts_at_a_joint_if_it_can() {
    let b = to_nurbs(&cylinder(&Place::WORLD, 4.0, 2.0)).unwrap();
    let side = radial(f64::to_radians(290.0));
    let f = Place::from_z(side * 2.0, side);
    let b = subtract(&b, &cylinder(&f, 9.0, 9.0)).unwrap();
    let t = text("rod", &b);
    let mut joints =
        t.lines().filter_map(|l| l.split_once("B_SPLINE_SURFACE_WITH_KNOTS((")?.1.split_once(')'));
    // Four quarters of a circle, and nothing between their joints.
    assert_eq!(joints.next().map(|j| j.0), Some("3,2,2,2,3"));
    assert!(joints.next().is_none());
    right("rod", &b, 1, 0);
}

/// A free-form ball that lacks an eighth, turned about an axis by some angles and moved by
/// ten metres.
#[test]
fn a_free_form_ball_far_away_gets_its_seam() {
    let notch = block_between(Vec3::ZERO, vec3(9.0, 9.0, 9.0));
    let b = to_nurbs(&subtract(&sphere(&Place::WORLD, 5.0), &notch).unwrap()).unwrap();
    for i in 0..40 {
        let turn = Transform::rotate(Vec3::ZERO, vec3(1.0, 2.0, 0.5), 0.1 * i as f64);
        let b = b.transformed(&Transform::translate(Vec3::X * 1e4).after(&turn));
        right(&format!("{i}"), &b, 1, 0);
    }
}

/// Holes in a ring that together leave neither a straight line round its tube free nor one
/// round its axis. OpenCASCADE called such a file invalid, since the ring was written
/// without a seam. The seams go from hole to hole, and the ring stays one face. The same
/// ring is also a hollow in a block, where its face is on the other side, and a free-form
/// face.
#[test]
fn a_ring_full_of_holes_gets_its_seams() {
    let mut rng = Rng(40);
    let w = Place::WORLD;
    let block = block_between(vec3(-15.0, -15.0, -5.0), vec3(15.0, 15.0, 5.0));
    // Each row leaves gaps, and the next ones cover them.
    for (count, step, r) in [(40, 7, 1.3), (50, 9, 1.1)] {
        let tools: Vec<Body> = (0..count)
            .map(|k| {
                let (u, v) = (
                    2.0 * PI * k as f64 / count as f64,
                    2.0 * PI * (k * step % count) as f64 / count as f64,
                );
                let d = radial(u) * v.cos() + Vec3::Z * v.sin();
                cylinder(&Place::from_z(radial(u) * 10.0 + d * 2.5, d), r, 2.0)
            })
            .collect();
        let ring = subtract_all(&torus(&w, 10.0, 3.0), &tools).unwrap();
        let hollow = subtract(&block, &ring).unwrap();
        for (name, b, shells) in [("ring", ring, 1), ("hollow", hollow, 2)] {
            for i in 0..2 {
                let pose = if i == 0 { Transform::IDENTITY } else { rng.pose() };
                let b = b.transformed(&pose);
                let name = format!("{name} with {count} holes, {i}");
                right(&name, &b, shells, 1);
                right(&format!("{name}, free-form"), &to_nurbs(&b).unwrap(), shells, 1);
            }
        }
    }
}
