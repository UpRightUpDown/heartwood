use heartwood::mass::*; use heartwood::math::{Frame, Transform}; use heartwood::math::vec::vec3; use heartwood::primitives::*;
use heartwood::boolean::{Op, boolean};
use std::f64::consts::PI;
fn main() {
    let f = Frame::from_zx(vec3(3.0, -2.0, 5.0), vec3(0.3, -0.5, 0.8), vec3(1.0, 0.2, 0.0));
    let _ = Transform::IDENTITY;
    for d in [1e-1, 1e-3, 1e-4, 1e-5, 1e-6, 1e-7] {
        let (a, b, h) = (56.0f64, 56.0 + d, 85.0);
        let c = cone(&f, a, b, h);
        let want = PI * h / 3.0 * (a * a + a * b + b * b);
        let cut = boolean(&c, &block(&f.at(f.to_world(vec3(0.0, -100.0, -1.0))), vec3(200.0, 200.0, 200.0)), Op::Intersect);
        let slanted = boolean(&c, &block(&Frame::from_zx(f.to_world(vec3(-100.0, -100.0, 20.0)), f.z + f.x * 0.2, f.x), vec3(300.0, 300.0, 300.0)), Op::Subtract);
        println!("{d:e}: whole {:.2e} half {:.2e} slanted {:?} area {:?}", volume(&c) / want - 1.0, cut.as_ref().map_or(f64::NAN, |c| 2.0 * volume(c) / want - 1.0),
            slanted.as_ref().map(|s| (volume(s), mass(s).error)), slanted.as_ref().map(|s| mass(s).area));
    }
}
