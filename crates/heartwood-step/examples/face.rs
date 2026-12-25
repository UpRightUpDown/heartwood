use heartwood::mass::face_mass;
use heartwood::topo::FaceId;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let text = std::fs::read(&a[0]).unwrap();
    let (t, w) = heartwood_step::read_assembly(&text, &Default::default()).unwrap();
    for w in &w { println!("  {w}"); }
    for id in &a[1..] {
        let id = FaceId(id.parse().unwrap());
        let b = &t.solids[std::env::var("SOLID").map_or(0, |s| s.parse().unwrap())].body;
        let f = b.face(id);
        let s = format!("{:?}", f.surface);
        if std::env::var("BAD").is_ok() && b.chart(id).bounded() && face_mass(b, id).area > 0.0 { continue; }
        println!("face {} sense {} bounded {} area {:.6} {}", id.0, f.sense, b.chart(id).bounded(), face_mass(b, id).area, &s[..s.len().min(330)]);
        for l in &f.loops {
            println!(" loop");
            for x in l.iter() {
                let e = b.edge(x.edge);
                let g = &e.geom;
                let c = format!("{:?}", g.curve);
                let (p, m, q) = (g.start(), g.mid(), g.end());
                println!("  e{} fwd {} t {:.7}..{:.7} v {:?} ({:.6} {:.6} {:.6}) ({:.6} {:.6} {:.6}) ({:.6} {:.6} {:.6}) {}", x.edge.0, x.fwd, g.t0, g.t1, e.v.map(|v| v.0 as i32), p.x, p.y, p.z, m.x, m.y, m.z, q.x, q.y, q.z, c.split([' ', '(']).next().unwrap());
            }
        }
    }
}
