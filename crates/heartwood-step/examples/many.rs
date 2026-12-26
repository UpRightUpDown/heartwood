use std::time::Instant;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    all.sort();
    for p in all {
        let t = std::fs::read(&p).unwrap();
        let s = Instant::now();
        let i = heartwood_step::read(&t);
        let took = s.elapsed();
        let Ok(i) = i else { println!("{:?} error", p.file_name()); continue };
        println!("{:?} {} bodies, read {:?}, {:?}", p.file_name().unwrap(), i.bodies.len(), took, i.warnings.iter().map(|w| w.message.clone()).collect::<Vec<_>>());
        for b in &i.bodies {
            let b = b.body();
            let ends = heartwood::math::Aabb::from_points(b.vertices().map(|v| v.1.p));
            let s = Instant::now();
            let v = heartwood::mass::volume(b);
            let tv = s.elapsed();
            let s = Instant::now();
            let a = heartwood::audit::audit_body(b);
            println!("   vertices {:.3e} box {:.3e} volume {v} in {tv:?}, audit {:?} in {:?}", ends.diagonal(), b.bbox().diagonal(), a.map_err(|e| e.to_string()), s.elapsed());
        }
    }
}
