fn main() {
    let t = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let i = heartwood_step::read(&t).unwrap();
    let b = i.bodies[0].body();
    for (_, e) in b.edges() {
        let g = &e.geom;
        let p = g.start();
        if (p.x + 139.2664).abs() < 1e-2 && (p.y - 69.85).abs() < 1e-3 && (p.z - 45.1227).abs() < 1e-2 && (g.end().x + 133.69).abs() < 0.1 {
            println!("{} from {} to {}", matches!(g.curve, heartwood::geom::Curve::Section(_)), g.t0, g.t1);
            for k in 0..=40 { let t = g.t0 + (g.t1 - g.t0) * k as f64 / 40.0; let p = g.curve.eval(t); println!("{:.4} {:.4} {:.4}", p.x, p.y, p.z); }
            if let heartwood::geom::Curve::Section(s) = &g.curve { for n in &s.nodes { println!("node {} {:?} dir {:?}", n.t, n.p, n.d); } }
        }
    }
}
