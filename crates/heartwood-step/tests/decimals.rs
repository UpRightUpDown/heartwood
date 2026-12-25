//! Files with few decimals. Other systems write six to eight of them, so an edge misses the
//! pole of its surface by a little, and two surfaces that nearly touch cross elsewhere.

mod common;

use common::Rng;
use heartwood::Body;
use heartwood::boolean::{intersect, subtract};
use heartwood::convert::to_nurbs;
use heartwood::mass::mass;
use heartwood::math::{Frame, vec::vec3};
use heartwood::primitives::{block, cone, cylinder, sphere};
use heartwood_step::{WriteOptions, read, write};

/// The file of a body whose points and directions have `n` decimals.
fn text(b: &Body, n: usize) -> String {
    let mut out = Vec::new();
    write(&[b], &WriteOptions::default(), &mut out).unwrap();
    let short = |l: &str| {
        if !l.contains("=CARTESIAN_POINT(") && !l.contains("=DIRECTION(") {
            return format!("{l}\n");
        }
        let (head, x) = l.split_once(",(").unwrap();
        let x = x.trim_end_matches("));").split(',').map(|x| x.parse::<f64>().unwrap());
        let x: Vec<String> = x.map(|x| format!("{x:.n$}")).collect();
        format!("{head},({}));\n", x.join(","))
    };
    String::from_utf8(out).unwrap().lines().map(short).collect()
}

/// Reads a body in some poses with four to nine decimals. The volume may be off by what
/// moving every face by a few times the last decimal does. The planes start up to 20 mm away
/// from the part, so the last decimal of a direction moves them by more than one. With six
/// decimals or more nothing may be left out. Returns the largest tolerance for each number
/// of decimals.
fn right(name: &str, b: &Body, poses: usize) -> Vec<f64> {
    let mut largest = vec![0.0f64; 10];
    let free = to_nurbs(b).unwrap();
    for (kind, body) in [("exact", b), ("free-form", &free)] {
        let mut rng = Rng(5);
        for i in 0..poses {
            let pose = rng.pose();
            let (body, m) = (body.transformed(&pose), mass(&b.transformed(&pose)));
            for n in 4..10 {
                let what = format!("{kind} {name}, pose {i}, {n} decimals");
                let got = read(text(&body, n).as_bytes()).unwrap();
                let Some(part) = got.bodies.first() else {
                    assert!(n < 6, "{what}: {:?}", got.warnings);
                    continue;
                };
                let (v, slack) = (mass(part).volume, 10f64.powi(-(n as i32)) * m.area);
                let off = (v - m.volume).abs();
                assert!(off < 6.0 * slack + 1e-7 * m.volume, "{what}: {v}, not {}", m.volume);
                largest[n] = largest[n].max(got.tolerances[0]);
            }
        }
    }
    largest
}

/// The edges of these parts end in the pole of a ball or in the tip of a cone, pass over it
/// or pass it by.
#[test]
fn an_edge_may_miss_a_pole_by_the_last_decimal() {
    let w = Frame::WORLD;
    let at = |x: f64, y: f64, z: f64| w.at(vec3(x, y, z));
    let quarter = block(&at(0.0, 0.0, -9.0), vec3(9.0, 9.0, 18.0));
    let eighth = block(&at(0.0, 0.0, 0.5), vec3(9.0, 9.0, 18.0));
    let half = block(&at(0.0, -9.0, -9.0), vec3(9.0, 18.0, 18.0));
    for (name, b) in [("ball", sphere(&w, 2.0)), ("cone", cone(&w, 2.0, 0.0, 3.0))] {
        right(&format!("quarter of a {name}"), &intersect(&b, &quarter).unwrap(), 4);
        right(&format!("{name} without a quarter"), &subtract(&b, &quarter).unwrap(), 4);
        right(&format!("eighth of a {name}"), &intersect(&b, &eighth).unwrap(), 4);
        right(&format!("{name} without an eighth"), &subtract(&b, &eighth).unwrap(), 4);
        right(&format!("half a {name}"), &intersect(&b, &half).unwrap(), 4);
        for x in [0.7, 0.7001] {
            let rod = cylinder(&at(x, 0.0, -9.0), 0.7, 18.0);
            right(&format!("rod at {x} through a {name}"), &intersect(&b, &rod).unwrap(), 1);
        }
    }
}

/// Where two faces meet at an angle of 0.0015, an error of 1e-6 in one of them moves the
/// place where they cross by nearly 1e-3. The edge of the file is closer to them than that.
#[test]
fn edges_between_faces_that_nearly_touch_stay_where_the_file_has_them() {
    let w = Frame::WORLD;
    let low = w.at(vec3(-9.0, -9.0, -9.0));
    for angle in [0.0015f64, 0.005, 0.02, 0.08, 0.3] {
        let r = 2.0 * angle.cos();
        let slab = block(&low, vec3(18.0, 9.0 + r, 18.0));
        let b = intersect(&cylinder(&w, 2.0, 3.0), &slab).unwrap();
        let rod = cylinder(&w.at(vec3(0.0, 0.0, -9.0)), r, 18.0);
        let c = intersect(&sphere(&w, 2.0), &rod).unwrap();
        for b in [b, c] {
            let off = right(&format!("part at {angle}"), &b, 4);
            for (n, off) in off.into_iter().enumerate() {
                let most = 30.0 * 10f64.powi(-(n as i32)) + heartwood::TOL;
                assert!(off < most, "{angle}, {n} decimals: {off:e}");
            }
        }
    }
}
