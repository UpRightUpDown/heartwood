//! Distances, clashes, sections and splits: cases C19 to C22.

use crate::cases::{ball, block, menger, rod};
use crate::fuzz::solid;
use crate::report::{Report, root};
use crate::work::{drilled, slab};
use heartwood::boolean::{subtract, subtract_all};
use heartwood::mass::volume;
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec3};
use heartwood::primitives as prim;
use heartwood::relate::{Group, distance, section, split};
use heartwood::topo::Body;
use serde_json::{Value, json};

type Pair = (Body, Body);
/// A name, and what makes the two solids.
type Named = (&'static str, fn() -> Pair);

/// A body moved by `d` and then turned about the point it was moved to.
fn put(b: &Body, d: Vec3, axis: Vec3, angle: f64) -> Body {
    b.transformed(&Transform::rotate(d, axis, angle).after(&Transform::translate(d)))
}

fn turned(b: &Body, o: Vec3, axis: Vec3, angle: f64) -> Body {
    b.transformed(&Transform::rotate(o, axis, angle))
}

/// Copies without anything that was kept from earlier questions.
fn fresh((a, b): &Pair) -> Pair {
    (a.transformed(&Transform::IDENTITY), b.transformed(&Transform::IDENTITY))
}

fn pairs() -> Vec<Named> {
    fn ring(r: f64, q: f64) -> Body {
        prim::torus(&Frame::WORLD, r, q)
    }
    vec![
        ("boxes", || {
            let b = block([20.0, 3.0, 4.0], [30.0, 13.0, 14.0]);
            let turn = turned(&b, vec3(25.0, 8.0, 9.0), vec3(1.0, 2.0, 3.0), 1.0);
            (block([0.0; 3], [10.0; 3]), turn)
        }),
        ("rods", || {
            let b = rod([9.0, 0.0, 0.0], 3.0, 20.0);
            let turn = turned(&b, vec3(9.0, 0.0, 10.0), vec3(1.0, 0.2, 0.0), 0.8);
            (rod([0.0; 3], 2.0, 20.0), turn)
        }),
        ("rings", || {
            (ring(10.0, 3.0), put(&ring(8.0, 2.0), vec3(3.0, 2.0, 9.0), vec3(1.0, 0.3, 0.0), 0.4))
        }),
        ("cone-ring", || {
            let b = put(&ring(8.0, 2.0), vec3(14.0, 2.0, 9.0), vec3(1.0, 0.3, 0.0), 1.1);
            (prim::cone(&Frame::WORLD, 4.0, 1.0, 9.0), b)
        }),
        ("plate10-pin", || (drilled(10), rod([45.0, 45.0, -5.0], 2.5, 20.0))),
        ("plate10-plate10", || {
            let b = turned(&drilled(10), vec3(50.0, 50.0, 0.0), Vec3::Z, 0.3);
            (drilled(10), b.transformed(&Transform::translate(Vec3::Z * 7.0)))
        }),
        ("slab-ball", || (slab(1, Vec3::ZERO), ball([17.0, 21.0, 19.0], 3.0))),
        ("slab-ring", || {
            let b = put(&ring(8.0, 2.0), Vec3::splat(20.0), vec3(1.0, 0.3, 0.0), 0.4);
            (slab(1, Vec3::ZERO), b)
        }),
        ("slab-slab", || (slab(1, Vec3::ZERO), slab(2, vec3(5.0, 3.0, 26.0)))),
    ]
}

/// What OpenCASCADE found for a case.
fn theirs(case: &str, key: &str) -> Value {
    let read = std::fs::read_to_string(root().join("results/occt.json")).ok();
    let rows: Value = read.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let row = rows.as_array().into_iter().flatten().find(|r| r["case"] == case);
    row.map_or(Value::Null, |r| r[key].clone())
}

pub fn run(r: &mut Report) {
    distances(r);
    assembly(r);
    planes(r);
}

fn distances(r: &mut Report) {
    for (name, make) in pairs() {
        let case = format!("C19/{name}");
        let again = format!("{case}/again");
        if !r.wants(&case) && !r.wants(&again) {
            continue;
        }
        let pair = make();
        let other = theirs(&case, "distance").as_f64();
        let facts = |d: &f64| json!({"distance": d, "more_than_occt": other.map(|o| d - o)});
        let ask = |p: &Pair| distance(&p.0, &p.1).map_or(f64::NAN, |d| d.dist);
        // Once for solids that nobody has asked about, and once more.
        r.other(&case, || fresh(&pair), |p| ask(&p), facts);
        r.other(&again, || (), |()| ask(&pair), facts);
    }
    if r.wants("C19/random") {
        let text = std::fs::read_to_string(root().join("pairs.json")).expect("pairs.json");
        let list: Vec<Value> = serde_json::from_str(&text).expect("list of pairs");
        let away = Transform::translate(Vec3::X * 12.0);
        let generic = list.iter().filter(|p| p["lattice"] == false);
        let all: Vec<(String, Pair)> = generic
            .map(|p| (p["id"].to_string(), (solid(&p["a"]), solid(&p["b"]).transformed(&away))))
            .collect();
        let other = theirs("C19/random", "distances");
        let ask = |all: Vec<Pair>| -> Vec<f64> {
            all.iter().map(|p| distance(&p.0, &p.1).map_or(f64::NAN, |d| d.dist)).collect()
        };
        r.other("C19/random", || all.iter().map(|p| fresh(&p.1)).collect(), ask, |d| {
            // How often one kernel found a place closer than the other did.
            let gap = |i: usize| other[&all[i].0].as_f64().map(|o| d[i] - o);
            let count = |f: &dyn Fn(f64) -> bool| (0..d.len()).filter_map(gap).filter(|&g| f(g)).count();
            json!({"pairs": d.len(), "occt_too_far": count(&|g| g < -1e-6),
                "heartwood_too_far": count(&|g| g > 1e-6), "failed": d.iter().filter(|d| d.is_nan()).count(),
                "compared": count(&|_| true)})
        });
    }
}

/// `n` by `n` by `n` parts: plates with a hole, pins that fill it, and pins with
/// play.
fn parts(n: usize) -> Vec<Body> {
    let one = |i: usize, j: usize, k: usize| {
        let [x, y, z] = [10.0 * i as f64, 10.0 * j as f64, 4.0 * k as f64];
        let pin = |z: f64, r: f64, h: f64| rod([x + 5.0, y + 5.0, z], r, h);
        match (i + 2 * j + 3 * k) % 3 {
            0 => {
                subtract(&block([x, y, z], [x + 10.0, y + 10.0, z + 3.0]), &pin(z - 1.0, 2.0, 5.0))
                    .expect("plate with a hole")
            }
            1 => pin(z - 1.0, 2.0, 5.0),
            _ => pin(z - 2.0, 1.9, 6.0),
        }
    };
    (0..n * n * n).map(|k| one(k / n / n, k / n % n, k % n)).collect()
}

fn assembly(r: &mut Report) {
    if !r.wants("C20/assembly1000") {
        return;
    }
    let all = parts(10);
    let copies =
        || -> Vec<Body> { all.iter().map(|b| b.transformed(&Transform::IDENTITY)).collect() };
    r.other(
        "C20/assembly1000",
        copies,
        |all| Group::new(&all).and_then(|g| g.clashes(0.2)).expect("clashes"),
        |c| json!({"parts": 1000, "close": c.pairs.len(), "unclear": c.unclear.len()}),
    );
}

fn planes(r: &mut Report) {
    let menger2 = || subtract_all(&block([0.0; 3], [27.0; 3]), &menger(2)).expect("sponge");
    let bored = || {
        subtract(&block([0.0; 3], [100.0, 60.0, 20.0]), &rod([50.0, 30.0, -5.0], 10.0, 30.0))
            .expect("block with a hole")
    };
    type Case<'a> = (&'a str, &'a dyn Fn() -> Body, Point, Vec3);
    let all: [Case; 6] = [
        ("block-hole", &bored, vec3(50.0, 30.0, 10.0), vec3(0.0, 0.1, 1.0)),
        (
            "torus",
            &|| prim::torus(&Frame::WORLD, 10.0, 3.0),
            vec3(0.0, 0.0, 1.0),
            vec3(0.3, 0.2, 1.0),
        ),
        ("plate32", &|| drilled(32), vec3(0.0, 0.0, 2.5), Vec3::Z),
        ("plate32-across", &|| drilled(32), vec3(160.0, 160.0, 2.5), vec3(1.0, 0.3, 0.2)),
        ("menger2", &menger2, Vec3::splat(13.5), Vec3::splat(1.0)),
        ("slab", &|| slab(1, Vec3::ZERO), vec3(20.0, 20.0, 0.0), vec3(1.0, 0.3, 0.1)),
    ];
    for (name, make, o, n) in all {
        let (a, b) = (format!("C21/{name}"), format!("C22/{name}"));
        if !r.wants(&a) && !r.wants(&b) {
            continue;
        }
        let body = make();
        let copy = || body.transformed(&Transform::IDENTITY);
        r.other(
            &a,
            copy,
            |b| section(&b, o, n).expect("section"),
            |s| {
                let curves: usize = s.outlines.iter().map(|l| l.curves.len()).sum();
                json!({"area": s.area(), "outlines": s.outlines.len(), "curves": curves})
            },
        );
        r.other(
            &b,
            copy,
            |b| split(&b, o, n).expect("split"),
            |p| {
                let v = volume(&p.below) + volume(&p.above);
                json!({"rel_volume_error": (v / volume(&body) - 1.0).abs(),
                "faces": p.below.face_count() + p.above.face_count()})
            },
        );
    }
}
