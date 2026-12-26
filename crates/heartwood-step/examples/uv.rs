use heartwood::boolean::*;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let w = Frame::WORLD;
    let mut all = Vec::new();
    for (r1, r2, o, z) in [
        (1.0, 1.0, Vec3::ZERO, Vec3::X), (1.0, 0.7, Vec3::ZERO, Vec3::X), (1.0, 1.0, vec3(4.0, 0.0, 0.0), Vec3::Y), (1.0, 1.0, vec3(4.0, 0.0, 0.0), Vec3::X),
        (1.0, 1.0, vec3(8.0, 0.0, 0.0), Vec3::Y), (1.0, 1.0, vec3(3.0, 1.0, 0.0), vec3(1.0, 1.0, 1.0)), (1.0, 1.2, vec3(0.5, 0.0, 0.3), vec3(1.0, 0.2, 0.3)),
        (1.0, 1.0, vec3(4.0, 0.0, 0.0), Vec3::Z), (1.0, 1.0, vec3(2.0, 0.0, 0.0), Vec3::Z), (1.0, 1.0, vec3(0.0, 0.0, 1.0), Vec3::Z), (1.0, 0.5, vec3(0.0, 0.0, 1.0), Vec3::Z), (1.0, 2.0, vec3(0.0, 0.0, 0.0), Vec3::X), (2.0, 2.0, vec3(4.0, 0.0, 0.0), Vec3::X),
    ] {
        let (a, b) = (torus(&w, 4.0, r1), torus(&Frame::from_z(o, z), 4.0, r2));
        for (n, x) in [("union", union(&a, &b)), ("minus", subtract(&a, &b)), ("back", subtract(&b, &a)), ("both", intersect(&a, &b))] {
            all.push((format!("{n}_{r1}_{r2}_{o:?}_{z:?}"), x));
        }
    }
    let mut seed = 7u64;
    let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 100000) as f64 / 100000.0 };
    let n: usize = std::env::var("N").map_or(0, |x| x.parse().unwrap());
    for k in 0..n {
        let (a, b) = (torus(&w, 4.0, 0.4 + 1.5 * next()), torus(&Frame::from_z(vec3(6.0 * next() - 3.0, 6.0 * next() - 3.0, 3.0 * next()), vec3(next() - 0.5, next() - 0.5, next() - 0.5)), 2.0 + 3.0 * next(), 0.4 + 1.4 * next()));
        for (n, x) in [("union", union(&a, &b)), ("minus", subtract(&a, &b)), ("both", intersect(&a, &b))] {
            all.push((format!("{n}_{k}"), x));
        }
    }
    for (i, (name, x)) in all.into_iter().enumerate() {
        let b = match x { Ok(b) => b, Err(e) => { println!("{i} {name}: {e}"); continue } };
        if b.faces().count() == 0 { continue }
        let mut out = Vec::new();
        let said = heartwood_step::write(&[&b], &Default::default(), &mut out).unwrap();
        std::fs::write(format!("{dir}/x{i}.stp"), &out).unwrap();
        let back = heartwood_step::read(&out).unwrap();
        let v = heartwood::mass::volume(&b);
        let got: f64 = back.bodies.iter().map(|b| heartwood::mass::volume(b.body())).sum();
        if !said.is_empty() || !back.warnings.is_empty() || (v - got).abs() > 1e-6 * v {
            println!("{i} {name}: said {:?} volume {v} came back {got} {:?}", said.iter().map(|x| x.to_string()).collect::<Vec<_>>(), back.warnings.iter().map(|w| w.message.clone()).collect::<Vec<_>>());
            for (id, f) in b.faces() { println!("     {id:?} loops {:?}", f.loops.iter().map(|l| l.len()).collect::<Vec<_>>()); }
        }
    }
}
