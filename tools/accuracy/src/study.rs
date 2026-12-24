//! Bodies for which an error of a function matters, drawn by hand.
use crate::search::Rng;
use heartwood::boolean::{Op, boolean};
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::primitives::*;
use heartwood::{Body, mass, topo};

fn verdict(a: &Body, b: &Body, want: impl Fn(Op) -> Option<f64>) -> String {
    let (va, vb) = (mass::volume(a), mass::volume(b));
    let mut out = vec![];
    let mut v = [f64::NAN; 3];
    for (i, op) in [Op::Union, Op::Subtract, Op::Intersect].into_iter().enumerate() {
        let r = std::panic::catch_unwind(|| boolean(a, b, op));
        out.push(match r {
            Err(_) => "panic".into(),
            Ok(Err(e)) => format!("refused ({e})").chars().take(60).collect(),
            Ok(Ok(c)) => {
                v[i] = mass::volume(&c);
                let ok = topo::check(&c, 1e-6).is_ok();
                let off = want(op).map_or(0.0, |w| v[i] - w);
                format!("{} faces, check {ok}, volume off {off:.1e}", c.face_count())
            }
        });
    }
    let law = v[0] + v[2] - va - vb;
    let cut = v[1] + v[2] - va;
    format!("{} | laws {law:.1e} {cut:.1e}", out.join("; "))
}

fn turned(r: &mut Rng) -> Transform {
    let d = vec3(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
    Transform::rotate(Vec3::ZERO, d, r.range(0.0, 3.0))
}

/// Crossed cylinders that touch from inside in one point.
pub fn touching() {
    let mut r = Rng::new(3);
    for (big, small) in [(2.0, 1.2), (20.0, 12.0), (50.0, 30.0), (200.0, 120.0), (283.0, 200.0)] {
        for k in 0..6 {
            let t = if k == 0 { Transform::IDENTITY } else { turned(&mut r) };
            let l = 1.5 * big;
            let a = cylinder(&Frame::from_z(vec3(0.0, 0.0, -l), Vec3::Z), big, 2.0 * l).transformed(&t);
            let b = cylinder(&Frame::from_z(vec3(-l, big - small, 0.0), Vec3::X), small, 2.0 * l).transformed(&t);
            println!("{big}/{small} turn {k}: {}", verdict(&a, &b, |_| None));
        }
    }
}

/// Cylinders whose axes are nearly parallel.
pub fn parallel() {
    let mut r = Rng::new(4);
    for e in [0.0, 1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2] {
        for k in 0..3 {
            let t = if k == 0 { Transform::IDENTITY } else { turned(&mut r) };
            let a = cylinder(&Frame::from_z(vec3(0.0, 0.0, 0.0), Vec3::Z), 10.0, 30.0).transformed(&t);
            let b = cylinder(&Frame::from_z(vec3(12.0, 0.0, -5.0), vec3(0.3 * e, e, 1.0)), 8.0, 40.0).transformed(&t);
            // The common part of parallel ones is a lens times the length.
            let (d, p, q) = (12.0f64, 10.0f64, 8.0f64);
            let (x, y) = ((d * d + p * p - q * q) / (2.0 * d), (d * d + q * q - p * p) / (2.0 * d));
            let lens = p * p * (x / p).acos() + q * q * (y / q).acos() - d * (p * p - x * x).sqrt();
            println!("tilt {e:e} turn {k}: {}", verdict(&a, &b, |op| (op == Op::Intersect).then_some(30.0 * lens)));
        }
    }
}
