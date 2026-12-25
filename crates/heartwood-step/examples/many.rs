use heartwood::Body;
use heartwood::math::{Frame, Transform, vec::vec3};
use heartwood::primitives::*;
use heartwood::topo::{Face, Fin};
use std::time::Instant;
fn inside_out(b: &Body) -> Body {
    let mut out = Body::new();
    let v: Vec<_> = b.vertices().map(|(_, v)| out.add_vertex(v.p)).collect();
    for (_, e) in b.edges() {
        out.add_edge(e.geom.clone(), e.v.map(|x| if x.is_none() { x } else { v[x.0 as usize] }));
    }
    for (_, f) in b.faces() {
        let loops: Vec<Vec<Fin>> =
            f.loops.iter().map(|l| l.iter().rev().map(|x| Fin { edge: x.edge, fwd: !x.fwd }).collect()).collect();
        out.add_face(Face::new(f.surface.clone(), !f.sense, loops));
    }
    out
}
fn main() {
    for n in [8i32, 16, 32] {
        let count = n * n * n;
        let ball = sphere(&Frame::WORLD, 1.0);
        let small = inside_out(&sphere(&Frame::WORLD, 0.5));
        let mut hollow = Body::new();
        let l = 3.0 * n as f64;
        let mut sponge = block_between(vec3(-2.0, -2.0, -2.0), vec3(l, l, l));
        let mut chess = Body::new();
        let cube = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
        let r#in = inside_out(&ball);
        for i in 0..count {
            let (x, y, z) = (i % n, i / n % n, i / n / n);
            let t = Transform::translate(vec3(3.0 * x as f64, 3.0 * y as f64, 3.0 * z as f64));
            hollow.append(&ball.transformed(&t));
            hollow.append(&small.transformed(&t));
            sponge.append(&r#in.transformed(&t));
            if (x + y + z) % 2 == 0 { chess.append(&cube.transformed(&Transform::translate(vec3(x as f64, y as f64, z as f64)))); }
        }
        for (name, b) in [("hollow balls", &hollow), ("sponge", &sponge), ("chess", &chess)] {
            let t = Instant::now();
            let mut out = Vec::new();
            heartwood_step::write(&[b], &Default::default(), &mut out).unwrap();
            let w = t.elapsed().as_secs_f64() * 1e3;
            let t = Instant::now();
            let i = heartwood_step::read(&out).unwrap();
            println!("{name} {count}: written {w:.0} ms, read {:.0} ms, {} bodies {:?}", t.elapsed().as_secs_f64() * 1e3, i.bodies.len(), i.warnings.first().map(|w| w.to_string()));
        }
    }
}
