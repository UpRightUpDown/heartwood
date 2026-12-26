// TEMPORARY: what kinds of edges are off, and the volume against the one that is known.
use heartwood::geom::{Curve, Surface};
use heartwood::mass::mass;
fn kind(s: &Surface) -> &'static str { match s { Surface::Plane { .. } => "plane", Surface::Cylinder { .. } => "cyl", Surface::Cone { .. } => "cone", Surface::Sphere { .. } => "ball", Surface::Torus { .. } => "torus", _ => "free" } }
fn main() {
    for p in std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap().lines() {
        let text = std::fs::read(p).unwrap();
        let name = p.rsplit("nist/").next().unwrap();
        let t = String::from_utf8_lossy(&text);
        let acc = t.split("UNCERTAINTY_MEASURE_WITH_UNIT(").nth(1).map(|x| x.chars().take(40).collect::<String>()).unwrap_or_default();
        let (a, _) = heartwood_step::read_assembly(&text, &Default::default()).unwrap();
        println!("{name} accuracy {}", acc.replace('\n', ""));
        for s in &a.solids {
            let b = &s.body;
            let m = mass(b);
            let mut n = std::collections::BTreeMap::new();
            for (_, e) in b.edges() {
                let (mut w, mut ks) = (0.0f64, vec![]);
                for u in &e.uses { let f = b.face(u.face); ks.push(kind(&f.surface));
                    for i in 0..=16 { w = w.max(f.surface.dist(e.geom.curve.eval(e.geom.t0 + (e.geom.t1 - e.geom.t0) * i as f64 / 16.0)).abs()); } }
                ks.sort();
                let c = match e.geom.curve { Curve::Line { .. } => "line", Curve::Circle { .. } => "circle", Curve::Ellipse { .. } => "ellipse", Curve::Nurbs(_) => "nurbs", _ => "section" };
                let k = format!("{c} {}", ks.join("/"));
                let x = n.entry(k).or_insert((0, 0, 0.0f64)); x.0 += 1; if w > 1e-7 { x.1 += 1; } x.2 = x.2.max(w);
            }
            println!("   volume {:.4} area {:.4} faces {} tolerance {:.1e}", m.volume, m.area, b.face_count(), s.tolerance);
            for (k, x) in n { if x.1 > 0 { println!("      {k}: {} of {} off, most {:.1e}", x.1, x.0, x.2); } }
        }
    }
}
