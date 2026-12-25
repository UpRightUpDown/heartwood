use heartwood::topo::FaceId;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let text = std::fs::read(&a[0]).unwrap();
    let (t, _) = heartwood_step::read_assembly(&text, &Default::default()).unwrap();
    let b = &t.solids[0].body;
    let f = b.face(FaceId(a[1].parse().unwrap()));
    let s = f.surface.free().unwrap();
    let from = { let (_, (x, y)) = s.surface().domain(); 0.5 * (x + y) };
    for x in f.loops[0].iter() {
        let g = &b.edge(x.edge).geom;
        let (n, h) = (4000, (g.t1 - g.t0) / 4000.0);
        let (mut way, mut by_speed, mut worst) = (0.0, 0.0, (0.0f64, 0.0));
        let mut last = s.foot_of(g.curve.eval(g.t0), None);
        for i in 0..n {
            let t = g.t0 + h * (i as f64 + 0.5);
            let (p, d) = g.curve.d1(t);
            let m = s.foot_of(p, Some(last));
            let next = s.foot_of(g.curve.eval(g.t0 + h * (i as f64 + 1.0)), Some(m));
            let (_, du, dv) = s.surface().d1(m.x, m.y);
            let (e, ff, gg) = (du.norm2(), du.dot(dv), dv.norm2());
            let speed = (d.dot(du) * gg - d.dot(dv) * ff) / (e * gg - ff * ff);
            way += (m.y - from) * (next.x - last.x);
            by_speed += (m.y - from) * speed * h;
            let off = (speed * h - (next.x - last.x)).abs();
            if off > worst.0 { worst = (off, t); }
            last = next;
        }
        println!("e{:<4} fwd {} by steps {way:12.5} by speed {by_speed:12.5} worst step {:.1e} at t {:.6} of {:.6}..{:.6}", x.edge.0, x.fwd, worst.0, worst.1, g.t0, g.t1);
    }
}
