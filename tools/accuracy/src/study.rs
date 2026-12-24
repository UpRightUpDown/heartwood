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

/// A ring with a thin slit in its surface, where the rim of a countersink dips into it.
/// Then a ball is cut out of the ring far from the slit.
pub fn slit() {
    use heartwood::query::{Side, contains};
    let mut r = Rng::new(9);
    let mut bad = [0; 4];
    for k in 0..400 {
        let t = turned(&mut r);
        let ring = torus(&Frame::WORLD, 10.0, 3.0).transformed(&t);
        let (u, v) = (r.range(0.0, 6.28), r.range(-3.1, 3.1));
        let s = heartwood::geom::Surface::Torus { f: Frame::WORLD, major: 10.0, minor: 3.0 };
        let p = s.eval(heartwood::math::vec::vec2(u, v));
        let n = s.normal(p);
        let a = n.any_perp();
        let w = r.range(0.0, 6.28);
        let d = a * w.cos() + n.cross(a) * w.sin();
        // The tool leans by some angle, and its lowest point is a little below the
        // skin of the ring.
        let lean = r.range(0.3, 1.2);
        let z = n * lean.cos() + d * lean.sin();
        let e = n.reject(z).unit();
        let deep = r.size(-3.0, -0.5);
        let rod = cone(&Frame::from_z(p - n * deep + e, z), 1.0, 0.2, if k % 2 == 0 { 0.2 } else { 1.0 }).transformed(&t);
        let Ok(b) = boolean(&ring, &rod, Op::Subtract) else { bad[3] += 1; continue };
        // The middle of the tube on the other side is inside.
        let far = t.point(vec3(-10.0 * u.cos(), -10.0 * u.sin(), 0.0));
        let wrong = contains(&b, far, 1e-7) != Side::In;
        bad[0] += wrong as i32;
        let ball = sphere(&Frame::WORLD.at(far), 1.0);
        let want = mass::volume(&b) - mass::volume(&ball);
        match boolean(&b, &ball, Op::Subtract) {
            Ok(c) => {
                let off = mass::volume(&c) - want;
                if off.abs() > 1e-6 {
                    bad[1] += 1;
                    if bad[1] < 4 {
                        println!("case {k}: slit {deep:.1e} deep at u {u} v {v} w {w} lean {lean}: volume off by {off}, check {}, audit {}", topo::check(&c, 1e-6).is_ok(), heartwood::audit::audit_body(&c).is_ok());
                    }
                }
            }
            Err(_) => bad[2] += 1,
        }
    }
    println!("of 400 rings with a slit: the inside test is wrong in {}, the next cut is wrong in {} and refused in {}, the first is refused in {}", bad[0], bad[1], bad[2], bad[3]);
}

/// Rings and tools whose axes are almost the same, and cones cut almost along a ruling.
pub fn nearly() {
    let mut r = Rng::new(5);
    let half = |z: Vec3, p: Vec3, l: f64| cylinder(&Frame::from_z(p, z), l, l);
    for e in [0.0, 1e-10, 1e-9, 3e-9, 6e-9, 1e-8, 3e-8, 1e-7, 1e-6] {
        for k in 0..2 {
            let t = if k == 0 { Transform::IDENTITY } else { turned(&mut r) };
            let ring = torus(&Frame::WORLD, 10.0, 3.0).transformed(&t);
            let tool = half(vec3(0.3 * e, e, 1.0).unit(), vec3(0.0, 0.0, 1.0), 40.0).transformed(&t);
            println!("ring cut by a plane tilted by {e:e}, turn {k}: {}", verdict(&ring, &tool, |_| None));
            let ball = sphere(&Frame::WORLD.at(vec3(e, 0.0, 1.0)), 10.0).transformed(&t);
            println!("ring and ball {e:e} mm off its axis, turn {k}: {}", verdict(&ring, &ball, |_| None));
            let at = |z: f64| vec3(e, 0.0, z);
            for (name, tool) in [
                ("rod", cylinder(&Frame::from_z(at(-20.0), Vec3::Z), 10.0, 40.0)),
                ("cone", cone(&Frame::from_z(at(-10.0), Vec3::Z), 5.0, 15.0, 20.0)),
                ("ring", torus(&Frame::WORLD.at(at(1.0)), 9.0, 3.0)),
                ("tilted rod", cylinder(&Frame::from_z(at(-20.0), vec3(0.0, e, 1.0)), 10.0, 40.0)),
                ("small ball", sphere(&Frame::WORLD.at(at(0.0)), 7.5)),
            ] {
                println!("ring and {name} {e:e} off its axis, turn {k}: {}", verdict(&ring, &tool.transformed(&t), |_| None));
            }
        }
    }
    for e in [0.0, 1e-13, 1e-11, 1e-10, 1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4] {
        for h in [0.01, 1.0] {
            let body = cone(&Frame::WORLD, 0.0, 50.0, 100.0);
            // The plane is parallel to the ruling in the plane of x and z but for `e`,
            // at the distance `h` from the tip.
            let a = 0.5f64.atan() + e;
            let n = vec3(-a.cos(), 0.0, a.sin());
            let p = vec3(20.0, 0.0, 40.0);
            let tool = half(n, p + n * h, 300.0);
            println!("cone cut {h} from its tip, {e:e} off a ruling: {}", verdict(&body, &tool, |_| None));
        }
    }
}
