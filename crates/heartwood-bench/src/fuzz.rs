//! Booleans on the 500 fixed pairs of `pairs.json`, checked three ways: the
//! volumes have to add up, the overlap has to match an independent reference,
//! and winding numbers at sample points have to agree with the inputs.

use crate::report::root;
use heartwood::audit::{audit_body, audit_boolean};
use heartwood::boolean::{Op, boolean};
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives as prim;
use heartwood::mass::volume;
use heartwood::topo::{Body, check};
use serde_json::Value;
use std::time::Instant;

fn solid(v: &Value) -> Body {
    let d: Vec<f64> = v["dims"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    let row = |i: usize| -> Vec3 {
        let r = &v["rot"][i];
        vec3(r[0].as_f64().unwrap(), r[1].as_f64().unwrap(), r[2].as_f64().unwrap())
    };
    let (a, b, c) = (row(0), row(1), row(2));
    let t = &v["t"];
    let o = vec3(t[0].as_f64().unwrap(), t[1].as_f64().unwrap(), t[2].as_f64().unwrap());
    let f = Frame { o, x: vec3(a.x, b.x, c.x), y: vec3(a.y, b.y, c.y), z: vec3(a.z, b.z, c.z) };
    match v["kind"].as_str().unwrap() {
        "box" => prim::block(&f, vec3(d[0], d[1], d[2])),
        "cylinder" => prim::cylinder(&f, d[0], d[1]),
        "sphere" => prim::sphere(&f, d[0]),
        "cone" => prim::cone(&f, d[0], d[1], d[2]),
        "torus" => prim::torus(&f, d[0], d[1]),
        k => panic!("unknown solid {k}"),
    }
}

/// Runs one pair. Returns what is wrong, and the time in milliseconds.
fn pair(p: &Value, loud: bool) -> (Vec<String>, [f64; 3]) {
    let (a, b) = (solid(&p["a"]), solid(&p["b"]));
    let (va, vb) = (p["vol_a"].as_f64().unwrap(), p["vol_b"].as_f64().unwrap());
    let overlap = p["ref_overlap"].as_f64();
    let exact = p["ref_method"] == "lines";
    let mut bad = Vec::new();
    let mut ms = [0.0; 3];
    let mut vols = [f64::NAN; 3];
    for (k, op) in [Op::Union, Op::Intersect, Op::Subtract].into_iter().enumerate() {
        let t = Instant::now();
        let mut out = boolean(&a, &b, op);
        ms[k] = t.elapsed().as_secs_f64() * 1e3;
        for _ in 0..4 {
            let t = Instant::now();
            out = boolean(&a, &b, op);
            ms[k] = ms[k].min(t.elapsed().as_secs_f64() * 1e3);
        }
        let out = match out {
            Ok(o) => o,
            Err(e) => {
                bad.push(format!("{op:?} refused: {e}"));
                continue;
            }
        };
        if let Err(e) = check(&out, 1e-6) {
            bad.push(format!("{op:?} invalid: {e}"));
            continue;
        }
        if let Err(e) = audit_body(&out) {
            bad.push(format!("{op:?} audit: {e}"));
        }
        if let Err(e) = audit_boolean(&a, &b, &out, |x, y| op.keeps(x, y), 40, 7) {
            bad.push(format!("{op:?} audit: {e}"));
        }
        vols[k] = volume(&out);
        if loud {
            println!("{op:?}: {} faces, {} edges, volume {}", out.face_count(), out.edge_count(), vols[k]);
        }
    }
    let scale = va + vb;
    let [u, i, s] = vols;
    if (u + i - va - vb).abs() > 1e-7 * scale {
        bad.push(format!("union {u} + overlap {i} is not {}", va + vb));
    }
    if (s + i - va).abs() > 1e-7 * scale {
        bad.push(format!("difference {s} + overlap {i} is not {va}"));
    }
    if let Some(o) = overlap {
        let tol = if exact { 2e-4 } else { 2e-2 };
        if (i - o).abs() > tol * scale {
            bad.push(format!("overlap {i}, reference {o}"));
        }
    }
    (bad, ms)
}

pub fn run(one: Option<usize>) {
    let text = std::fs::read_to_string(root().join("pairs.json")).expect("pairs.json");
    let pairs: Vec<Value> = serde_json::from_str(&text).unwrap();
    std::panic::set_hook(Box::new(|_| {}));
    let mut failed = 0;
    let mut total = 0.0;
    let mut times = Vec::new();
    for (i, p) in pairs.iter().enumerate() {
        if one.is_some_and(|o| o != i) {
            continue;
        }
        let r = std::panic::catch_unwind(|| pair(p, one.is_some()));
        let (bad, ms) = r.unwrap_or_else(|e| {
            let m = e.downcast_ref::<String>().cloned();
            let m = m.or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
            (vec![format!("panic: {}", m.unwrap_or_default())], [0.0; 3])
        });
        total += ms.iter().sum::<f64>();
        times.extend(ms);
        if !bad.is_empty() {
            failed += 1;
            println!("{i:>4} {} x {}{}: {}", p["a"]["kind"].as_str().unwrap(), p["b"]["kind"].as_str().unwrap(),
                if p["lattice"] == true { " lattice" } else { "" }, bad.join("; "));
        }
    }
    times.sort_by(f64::total_cmp);
    println!("{failed} pairs failed. {total:.1} ms for all operations, median {:.4} ms, slowest {:.3} ms",
        times[times.len() / 2], times.last().unwrap());
}
