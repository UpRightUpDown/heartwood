use heartwood::mass::face_mass;
use heartwood::topo::FaceId;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let text = std::fs::read(&a[0]).unwrap();
    let (t, _) = heartwood_step::read_assembly(&text, &Default::default()).unwrap();
    let id = FaceId(a[1].parse().unwrap());
    let b = &t.solids[0].body;
    let f = b.face(id);
    let s = f.surface.free().unwrap();
    println!("domain {:?} border {:?} closed {} {} ends {:?} degree", s.surface().domain(), s.border(), s.surface().closed_u(), s.surface().closed_v(), s.ends());
    println!("area {}", face_mass(b, id).area);
    let mut shoe = 0.0;
    let mut last: Option<heartwood::math::Vec2> = None;
    for x in f.loops[0].iter() {
        let g = &b.edge(x.edge).geom;
        print!("e{:<4}", x.edge.0);
        for i in 0..=8 {
            let k = if x.fwd { i as f64 / 8.0 } else { 1.0 - i as f64 / 8.0 };
            let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * k);
            let uv = s.foot_of(p, None);
            let near = s.foot_of(p, last);
            if let Some(l) = last { shoe += 0.5 * (l.x * uv.y - l.y * uv.x); }
            last = Some(uv);
            print!(" ({:.4} {:.4} {:.0e} {:.0e})", uv.x, uv.y, s.eval(uv).dist(p), (near.x - uv.x).hypot(near.y - uv.y));
        }
        println!();
    }
    println!("shoelace {shoe} sense {}", f.sense);
    let ((u0, u1), (v0, v1)) = s.border();
    let n = 400;
    let mut area = 0.0;
    let ch = b.chart(id);
    for i in 0..n { for j in 0..n {
        let (u, v) = (u0 + (u1 - u0) * (i as f64 + 0.5) / n as f64, v0 + (v1 - v0) * (j as f64 + 0.5) / n as f64);
        let (p, du, dv) = s.surface().d1(u, v);
        if ch.contains(p) { area += du.cross(dv).norm() * (u1 - u0) * (v1 - v0) / (n * n) as f64; }
    } }
    println!("area by {n} x {n} samples {area}");
}
