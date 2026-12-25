use heartwood::mass::*; use heartwood::math::Frame; use heartwood::math::vec::vec3; use heartwood::primitives::*; use heartwood::math::Vec3;
use heartwood::boolean::{Op, boolean};
fn main() {
    for (d, tilt) in [(1e-5, 0.2), (1e-6, 0.2), (1e-6, 0.02), (1e-7, 0.2)] {
        let c = cone(&Frame::WORLD, 56.0, 56.0 + d, 85.0);
        let cut = boolean(&c, &block(&Frame::from_zx(vec3(-100.0, -100.0, 20.0), vec3(tilt, 0.0, 1.0), Vec3::X), vec3(300.0, 300.0, 300.0)), Op::Subtract).unwrap();
        println!("d {d:e} tilt {tilt}");
        for (id, f) in cut.faces() {
            let m = face_mass(&cut, id);
            println!("  face {} area {:.6} volume {:.6} {}", id.0, m.area, m.volume, &format!("{:?}", f.surface)[..5]);
            for x in f.fins() { let e = cut.edge(x.edge); println!("    {} {} {}", &format!("{:?}", e.geom.curve)[..7], e.geom.t0, e.geom.t1); }
        }
    }
}
