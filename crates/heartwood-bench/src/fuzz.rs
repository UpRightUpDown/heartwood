//! Booleans on the 500 fixed pairs of `pairs.json`, checked three ways: the
//! volumes have to add up, the overlap has to match an independent reference,
//! and winding numbers at sample points have to agree with the inputs.

use heartwood::audit::{audit_body, audit_boolean};
use heartwood::boolean::{Op, boolean};
use heartwood::mass::volume;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives as prim;
use heartwood::topo::{Body, check};
use kernel_bench::folder;
use serde_json::Value;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn solid(v: &Value) -> Body {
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

/// Prints the topology of a body.
fn dump(b: &Body) {
    for (id, f) in b.faces() {
        let s = format!("{:?}", f.surface);
        let kind = s.split(&[' ', '(', '{'][..]).next().unwrap();
        println!("face {} {kind} sense {} loops:", id.0, f.sense);
        for l in &f.loops {
            let v: Vec<String> = l
                .iter()
                .map(|x| format!("{}{}", if x.fwd { "+" } else { "-" }, x.edge.0))
                .collect();
            println!("    {}", v.join(" "));
        }
    }
    for (id, e) in b.edges() {
        let s = format!("{:?}", e.geom.curve);
        let kind = s.split(&[' ', '(', '{'][..]).next().unwrap();
        let (p, q, m) = (e.geom.start(), e.geom.end(), e.geom.mid());
        let f = |p: Vec3| format!("({:.4} {:.4} {:.4})", p.x, p.y, p.z);
        println!(
            "edge {} {kind} v {:?} uses {:?} {} {} {}",
            id.0,
            e.v.map(|v| v.0 as i32),
            e.uses.iter().map(|u| (u.face.0, u.fwd)).collect::<Vec<_>>(),
            f(p),
            f(m),
            f(q)
        );
    }
}

/// Runs one pair and says what is wrong.
fn pair(p: &Value, loud: bool) -> Vec<String> {
    let (a, b) = (solid(&p["a"]), solid(&p["b"]));
    let (va, vb) = (p["vol_a"].as_f64().unwrap(), p["vol_b"].as_f64().unwrap());
    let overlap = p["ref_overlap"].as_f64();
    let exact = p["ref_method"] == "lines";
    let mut bad = Vec::new();
    let mut vols = [f64::NAN; 3];
    for (k, op) in [Op::Union, Op::Intersect, Op::Subtract].into_iter().enumerate() {
        let out = match boolean(&a, &b, op) {
            Ok(o) => o,
            Err(e) => {
                bad.push(format!("{op:?} refused: {e}"));
                continue;
            }
        };
        if loud {
            dump(&out);
        }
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
            println!(
                "{op:?}: {} faces, {} edges, volume {}",
                out.face_count(),
                out.edge_count(),
                vols[k]
            );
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
    bad
}

/// The fixed pairs.
pub fn pairs() -> Vec<Value> {
    let text = std::fs::read_to_string(folder().join("pairs.json")).expect("pairs.json");
    serde_json::from_str(&text).unwrap()
}

/// Runs all pairs, or one of them in detail. Says whether every answer was
/// right. For the times see `rows fuzz`.
pub fn run(one: Option<usize>) -> bool {
    let pairs = pairs();
    std::panic::set_hook(Box::new(|_| {}));
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    let work = || {
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(p) = pairs.get(i) else { return };
            if one.is_some_and(|o| o != i) {
                continue;
            }
            let r = std::panic::catch_unwind(|| pair(p, one.is_some()));
            let r = r.unwrap_or_else(|e| {
                let m = e.downcast_ref::<String>().cloned();
                let m = m.or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                vec![format!("panic: {}", m.unwrap_or_default())]
            });
            done.lock().unwrap().push((i, r));
        }
    };
    let threads = match one {
        Some(_) => 1,
        None => std::thread::available_parallelism().map_or(1, |n| n.get().min(8)),
    };
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(work);
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    let count = done.len();
    done.retain(|(_, bad)| !bad.is_empty());
    for (i, bad) in &done {
        let p = &pairs[*i];
        let kind = |s: &str| p[s]["kind"].as_str().unwrap().to_string();
        let grid = if p["lattice"] == true { " lattice" } else { "" };
        println!("{i:>4} {} x {}{grid}: {}", kind("a"), kind("b"), bad.join("; "));
    }
    println!("{} of {count} pairs failed", done.len());
    done.is_empty()
}

#[cfg(test)]
mod tests {
    /// OCCT gives a wrong or invalid result for each of these.
    #[test]
    fn pairs_that_defeat_occt() {
        let pairs = super::pairs();
        for i in [109, 198, 308, 457] {
            assert_eq!(super::pair(&pairs[i], false), Vec::<String>::new(), "pair {i}");
        }
    }
}
