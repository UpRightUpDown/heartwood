//! Looks closely at the solids of one file: which fail the audit, and where.
use heartwood::audit::audit_body;
use heartwood::mass::{face_mass, mass};
fn main() {
    let data = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let x = heartwood_xt::read(&data).unwrap();
    for w in &x.warnings {
        println!("{w}");
    }
    let all = std::env::args().nth(2).is_some();
    for (i, s) in x.assembly.solids.iter().enumerate() {
        let free = s.body.faces().any(|f| f.1.surface.free().is_some());
        let a = audit_body(&s.body);
        let m = mass(&s.body);
        if a.is_ok() && !all {
            continue;
        }
        println!(
            "solid {i} {:?} {} faces, free {free}, volume {} area {} off {:.1e} shells {}: {a:?}",
            s.name,
            s.body.face_count(),
            m.volume,
            m.area,
            s.tolerance,
            s.body.shells().len()
        );
        if s.body.face_count() < 200 {
            for (id, f) in s.body.faces() {
                let k = face_mass(&s.body, id);
                println!(
                    "  {} {:?} sense {} loops {:?} area {} volume {}",
                    id.0,
                    f.surface,
                    f.sense,
                    f.loops
                        .iter()
                        .map(|l| l.iter().map(|u| (u.edge.0, u.fwd)).collect::<Vec<_>>())
                        .collect::<Vec<_>>(),
                    k.area,
                    k.volume
                );
            }
            for (id, e) in s.body.edges() {
                let c = format!("{:?}", e.geom.curve);
                println!(
                    "  e{} {} {}..{} {:?}",
                    id.0,
                    c.chars().take(230).collect::<String>(),
                    e.geom.t0,
                    e.geom.t1,
                    e.v
                );
            }
        }
    }
}
