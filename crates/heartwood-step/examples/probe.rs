fn main() {
    let t = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let i = heartwood_step::read(&t).unwrap();
    for b in &i.bodies {
        let b = b.body();
        for (id, f) in b.faces() {
            if let Some(s) = f.surface.free() {
                let s = s.surface();
                println!("{id:?} loops {} patches {} degrees {:?} closed {} {} domain {:?} box {:?}", f.loops.len(), s.patches().count(), s.degrees(), s.closed_u(), s.closed_v(), s.domain(), b.face_bbox(id));
            } else { println!("{id:?} loops {} {:?}", f.loops.len(), f.surface); }
        }
        println!("--");
    }
}
