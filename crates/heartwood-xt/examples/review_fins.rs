//! Which way do the curves of fins run in real files: along the fin or along its edge?
use heartwood_xt::file::File;
use std::collections::BTreeMap;
fn main() {
    let mut n: BTreeMap<String, usize> = BTreeMap::new();
    let list = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    for path in list.lines().filter_map(|l| l.split('\t').next()) {
        let data = std::fs::read(path).unwrap_or_default();
        let Ok(f) = File::parse(&data) else { continue };
        for e in f.nodes().filter(|e| e.kind() == 16 && e.pointer("curve") == 0) {
            *n.entry("tolerant edges".into()).or_default() += 1;
            let Some(first) = e.follow("fin") else { continue };
            let mut at = Some(first);
            for i in 0..2 {
                let Some(x) = at else { break };
                let end = |x: heartwood_xt::file::Node| {
                    x.follow("vertex")
                        .and_then(|v| v.follow("point"))
                        .and_then(|p| p.vector("pvec"))
                };
                let sense = x.letter("sense") as char;
                let Some(c) = x.follow("curve") else {
                    *n.entry(format!("fin {i} {sense} without curve")).or_default() += 1;
                    at = x.follow("other");
                    continue;
                };
                let (q, p) = (end(x), x.follow("backward").and_then(end));
                let cs = c.letter("sense") as char;
                let a = c.vector("point_1");
                let b = c.vector("point_2");
                let dist = |a: [f64; 3], b: [f64; 3]| {
                    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
                };
                let basis = c.follow("basis_curve").map_or("none", |b| b.name());
                let way = match (p, q, a, b) {
                    (Some(p), Some(q), Some(a), Some(b)) if dist(p, q) > 1e-6 => {
                        if dist(p, a) + dist(q, b) < dist(p, b) + dist(q, a) {
                            "along the fin"
                        } else {
                            "against the fin"
                        }
                    }
                    (None, None, ..) => "ring",
                    _ => "closed or unknown",
                };
                *n.entry(format!("fin {i} {sense} {} {basis} {cs}: {way}", c.name()))
                    .or_default() += 1;
                at = x.follow("other");
            }
        }
        for s in
            f.nodes().filter(|s| (50..=69).contains(&s.kind()) || s.kind() == 124 || s.kind() == 38)
        {
            *n.entry(format!("node {}", s.name())).or_default() += 1;
        }
    }
    n.iter().for_each(|(k, n)| println!("{n:8} {k}"));
}
