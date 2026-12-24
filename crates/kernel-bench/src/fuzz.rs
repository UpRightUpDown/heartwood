//! The random pairs of C18. `fuzz.py` judges the answers.

use crate::case::guard;
use crate::folder;
use crate::kernel::{Error, Frame, Kernel, Res, Shape};
use crate::measure::Times;
use serde_json::{Value, json};

fn shape(v: &Value) -> Shape {
    let d = |i: usize| v["dims"][i].as_f64().unwrap();
    let turn = |r: usize, c: usize| v["rot"][r][c].as_f64().unwrap();
    let axis = |c: usize| [turn(0, c), turn(1, c), turn(2, c)];
    let at = Frame {
        o: std::array::from_fn(|i| v["t"][i].as_f64().unwrap()),
        x: axis(0),
        y: axis(1),
        z: axis(2),
    };
    match v["kind"].as_str().unwrap() {
        "box" => Shape::Block { at, size: [d(0), d(1), d(2)] },
        "cylinder" => Shape::Cylinder { at, r: d(0), h: d(1) },
        "sphere" => Shape::Sphere { at, r: d(0) },
        "cone" => Shape::Cone { at, r0: d(0), r1: d(1), h: d(2) },
        "torus" => Shape::Torus { at, major: d(0), minor: d(1) },
        k => panic!("unknown solid {k}"),
    }
}

/// How often each boolean runs after the first run, which is dropped.
const RUNS: usize = 5;

/// One boolean, every run on new solids.
fn boolean<K: Kernel>(k: &mut K, op: &str, a: &Shape, b: &Shape) -> Res<Value> {
    let mut times = Times::default();
    let mut row = json!({});
    for run in 0..=RUNS {
        let (x, y) = (k.make(a)?, k.make(b)?);
        let out = times.add(|| match op {
            "union" => k.union(&x, &y),
            "common" => k.common(&x, &y),
            _ => k.cut(&x, &y),
        })?;
        if run == 0 {
            times = Times::default();
            let issue = match guard(|| k.check(&out)) {
                Ok(found) => found,
                Err(Error::Unsupported) => None,
                Err(e) => Some(format!("the check gave up: {e:?}")),
            };
            row = json!({"volume": k.volume(&out)?, "issue": issue});
        }
    }
    row.as_object_mut().unwrap().extend(times.row().as_object().unwrap().clone());
    Ok(row)
}

fn pair<K: Kernel>(k: &mut K, p: &Value) -> Res<Value> {
    let (a, b) = (shape(&p["a"]), shape(&p["b"]));
    let mut row = json!({"id": p["id"]});
    for (key, s) in [("va", &a), ("vb", &b)] {
        let s = k.make(s)?;
        row[key] = json!(k.volume(&s)?);
    }
    for op in ["union", "common", "cut"] {
        row[op] = match guard(|| boolean(k, op, &a, &b)) {
            Ok(r) => r,
            Err(Error::Refused(e)) => json!({"error": e.chars().take(200).collect::<String>()}),
            Err(e) => return Err(e),
        };
        k.reset();
    }
    Ok(row)
}

pub fn run<K: Kernel>(k: &mut K, from: usize, to: usize) {
    let text = std::fs::read_to_string(folder().join("pairs.json")).expect("pairs.json");
    let pairs: Vec<Value> = serde_json::from_str(&text).expect("pairs.json");
    for p in pairs.iter().take(to).skip(from) {
        let row = guard(|| pair(k, p));
        println!("{}", row.unwrap_or_else(|e| json!({"id": p["id"], "error": format!("{e:?}")})));
    }
}
