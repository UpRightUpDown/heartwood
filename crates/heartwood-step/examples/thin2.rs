use heartwood::mass::*;
fn main() {
    let t = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let i = heartwood_step::read(&t).unwrap();
    for w in &i.warnings { println!("{}", w.message) }
    for b in &i.bodies {
        let m = mass(b); println!("volume {} area {} error {}", m.volume, m.area, m.error);
        for (id, v) in b.vertices() { println!("v {id:?} {:?} {:.2e}", v.p, v.tol); }
        for (id, f) in b.faces() {
            let m = face_mass(b, id);
            println!("{id:?} area {} volume {} err {:.1e} {:?}", m.area, m.volume, m.error, f.surface);
            for x in f.loops.iter().flat_map(|l| l.iter()) { let e = b.edge(x.edge); println!("   {:?} {} gap {:.2e} {:?} -> {:?} {:?}", x.edge, x.fwd, e.geom.gap, e.geom.start(), e.geom.end(), e.v); }
        }
    }
}
