// TEMPORARY
fn main() {
    for f in std::env::args().skip(1) {
        let got = heartwood_step::read(&std::fs::read(&f).unwrap()).unwrap();
        for w in &got.warnings { println!("  {} {}", w.line, w.message) }
        for b in &got.bodies {
            println!("{f}: volume {} check {:?} audit {:?}", heartwood::mass::mass(b).volume, heartwood::topo::check(b, 1e-4).err(), heartwood::audit::audit_body(b).err());
            for (_, v) in b.vertices() { println!("   vertex {:?} {:.1e}", v.p, v.tol) }
            for (id, f) in b.faces() {
                let c = b.chart(id);
                println!("   {} area {:.6} volume {:.6} edges {}", match &f.surface { heartwood::geom::Surface::Nurbs(_) => "free", heartwood::geom::Surface::Plane(_) => "plane", heartwood::geom::Surface::Cone{..} => "cone", _ => "other" }, heartwood::mass::face_mass(b, id).area, heartwood::mass::face_mass(b, id).volume, f.loops.iter().map(|l| l.len()).sum::<usize>());
                let _ = c;
                if std::env::var("EDGES").is_ok() { for x in f.loops.iter().flat_map(|l| l.iter()) { let e = b.edge(x.edge); println!("        {} {:?} -> {:?}  v {:?} {}", match &e.geom.curve { heartwood::geom::Curve::Line{..} => "line", heartwood::geom::Curve::Section(_) => "section", heartwood::geom::Curve::Nurbs(_) => "nurbs", _ => "conic" }, e.geom.start(), e.geom.end(), e.v, x.fwd) } 
                 if let Some(s) = f.surface.free() { println!("        poles {:?}", s.poles()) } println!("        apex {:?}", f.surface.apex()); }
            }
        }
    }
}
