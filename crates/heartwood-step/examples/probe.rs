use heartwood::mass::face_mass;
use std::time::Instant;
fn main() {
    let slow = std::env::var("AREA").is_ok();
    let (mut n, mut t_read, mut t_ask) = (0, 0.0, 0.0);
    let list = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    for p in list.lines() {
        let p = p.to_string();
        let Ok(text) = std::fs::read(&p) else { continue };
        let t = Instant::now();
        let Ok((a, _)) = heartwood_step::read_assembly(&text, &Default::default()) else { continue };
        t_read += t.elapsed().as_secs_f64();
        for (k, s) in a.solids.iter().enumerate() {
            for (id, f) in s.body.faces() {
                n += 1;
                let t = Instant::now();
                let good = s.body.chart(id).bounded();
                t_ask += t.elapsed().as_secs_f64();
                let area = if slow || !good { face_mass(&s.body, id).area } else { 1.0 };
                if !good || area <= 0.0 {
                    println!("{p} solid {k} face {} {} loops {} bounded {good} area {area:.6}", id.0, &format!("{:?}", f.surface).split([' ', '(']).next().unwrap(), f.loops.len());
                }
            }
        }
    }
    println!("{n} faces, read {t_read:.3} s, asked {t_ask:.3} s");
}
