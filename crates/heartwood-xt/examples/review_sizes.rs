//! One line for each Parasolid file of a list: time, bodies, and for each solid in its
//! place volume, area, centre and faces, for a comparison with another kernel.
use heartwood::audit::audit_body;
use heartwood::mass::mass;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list = std::fs::read_to_string(&args[0]).unwrap();
    let lines: Vec<&str> = list.lines().collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(l) = lines.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let path = l.split('\t').next().unwrap();
                    let data = std::fs::read(path).unwrap_or_default();
                    eprintln!("START {path}");
                    let t = Instant::now();
                    let got = heartwood_xt::read(&data);
                    let ms = t.elapsed().as_millis();
                    eprintln!("END {path}");
                    match got {
                        Err(e) => println!("{path}\t{ms}\tREFUSED\t{e}"),
                        Ok(x) => {
                            let a = &x.assembly;
                            let mut out = String::new();
                            let placed = a.placed();
                            for p in placed.iter().take(3000) {
                                let b = a.body(p);
                                let m = b.mass();
                                let c = m.centroid;
                                out += &format!(
                                    "{:e},{:e},{:e},{:e},{:e},{};",
                                    m.volume,
                                    m.area,
                                    c.x,
                                    c.y,
                                    c.z,
                                    a.solids[p.solid].body.face_count()
                                );
                            }
                            let mut bad = 0;
                            for s in &a.solids {
                                let quick = s.body.face_count() < 400
                                    && s.body.faces().all(|f| f.1.surface.free().is_none());
                                bad += (quick && audit_body(&s.body).is_err()) as usize;
                                let m = mass(&s.body);
                                bad += (m.volume.is_nan() || m.volume <= 0.0) as usize;
                            }
                            let w: Vec<String> = x.warnings.iter().map(|w| w.to_string()).collect();
                            println!(
                                "{path}\t{ms}\t{}/{} audit {bad}\t{}\t{out}",
                                a.solids.len(),
                                x.bodies,
                                w.join(" | ")
                            );
                        }
                    }
                }
            });
        }
    });
}
