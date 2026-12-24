//! The cases of `bench/baselines/cases.md`.

use crate::report::Report;
use heartwood::boolean::{BooleanError, intersect, subtract, subtract_all, union};
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec3};
use heartwood::primitives as prim;
use heartwood::topo::Body;
use std::f64::consts::PI;

pub fn block(a: [f64; 3], b: [f64; 3]) -> Body {
    prim::block_between(vec3(a[0], a[1], a[2]), vec3(b[0], b[1], b[2]))
}
pub fn rod(p: [f64; 3], r: f64, h: f64) -> Body {
    prim::cylinder(&Frame::from_z(vec3(p[0], p[1], p[2]), Vec3::Z), r, h)
}
fn rod_along(p: [f64; 3], d: Vec3, r: f64, h: f64) -> Body {
    prim::cylinder(&Frame::from_z(vec3(p[0], p[1], p[2]), d), r, h)
}
pub fn ball(p: [f64; 3], r: f64) -> Body {
    prim::sphere(&Frame::WORLD.at(vec3(p[0], p[1], p[2])), r)
}

pub fn plate(n: usize) -> Body {
    block([0.0; 3], [10.0 * n as f64, 10.0 * n as f64, 5.0])
}
pub fn holes(n: usize) -> Vec<Body> {
    let at = |i, j| rod([10.0 * i as f64 + 5.0, 10.0 * j as f64 + 5.0, -1.0], 3.0, 7.0);
    (0..n * n).map(|k| at(k / n, k % n)).collect()
}
pub fn plate_volume(n: usize) -> f64 {
    (500.0 - 45.0 * PI) * (n * n) as f64
}
fn one_by_one(a: Body, tools: &[Body]) -> Result<Body, BooleanError> {
    tools.iter().try_fold(a, |a, t| subtract(&a, t))
}

/// Tools of a Menger sponge.
pub fn menger(level: u32) -> Vec<Body> {
    let mut out = Vec::new();
    for ax in 0..3 {
        for l in 1..=level {
            let w = 27.0 / 3f64.powi(l as i32);
            let n = 3usize.pow(l - 1);
            for i in 0..n {
                for j in 0..n {
                    let inside = |k| {
                        let p = 3usize.pow(k);
                        i / p % 3 == 1 && j / p % 3 == 1
                    };
                    if (0..l.saturating_sub(1)).any(inside) {
                        continue;
                    }
                    let (u, v) = (3.0 * w * i as f64 + w, 3.0 * w * j as f64 + w);
                    let mut a = [0.0; 3];
                    let mut b = [0.0; 3];
                    (a[ax], b[ax]) = (-1.0, 28.0);
                    let (p, q) = if ax == 0 { (1, 2) } else if ax == 1 { (0, 2) } else { (0, 1) };
                    (a[p], a[q], b[p], b[q]) = (u, v, u + w, v + w);
                    out.push(block(a, b));
                }
            }
        }
    }
    out
}

/// The midpoint rule in `t` with `x = mid - half cos t`, for functions that end
/// like a square root.
fn quad(f: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    let n = 400;
    let h = PI / n as f64;
    // The midpoint rule converges at once for the periodic integrand.
    (0..n)
        .map(|i| {
            let t = (i as f64 + 0.5) * h;
            f(0.5 * (a + b) - 0.5 * (b - a) * t.cos()) * t.sin()
        })
        .sum::<f64>()
        * h
        * 0.5
        * (b - a)
}

/// Simpson's rule, for functions that are smooth up to both ends.
fn smooth_quad(f: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    let n = 400;
    let h = (b - a) / n as f64;
    let weight = |i| if i == 0 || i == n { 1.0 } else { 2.0 + 2.0 * (i % 2) as f64 };
    (0..=n).map(|i| weight(i) * f(a + i as f64 * h)).sum::<f64>() * h / 3.0
}

pub fn run(r: &mut Report) {
    let x = Vec3::X;
    let y = Vec3::Y;
    r.body(
        "C1",
        Some(120000.0 - 2000.0 * PI),
        || (block([0.0; 3], [100.0, 60.0, 20.0]), rod([50.0, 30.0, -5.0], 10.0, 30.0)),
        |(a, b)| subtract(&a, &b),
    );
    r.body(
        "C2",
        Some(1875.0),
        || (block([0.0; 3], [10.0; 3]), block([5.0; 3], [15.0; 3])),
        |(a, b)| union(&a, &b),
    );
    r.body(
        "C3",
        Some(5000.0),
        || (block([0.0; 3], [20.0, 20.0, 10.0]), block([20.0, 5.0, 0.0], [30.0, 15.0, 10.0])),
        |(a, b)| union(&a, &b),
    );
    for n in [4, 10, 32] {
        let v = Some(plate_volume(n));
        let make = || (plate(n), holes(n));
        r.body(&format!("C4/N{n}/seq"), v, make, |(a, t)| one_by_one(a, &t));
        r.body(&format!("C4/N{n}/multi"), v, make, |(a, t)| subtract_all(&a, &t));
    }
    if r.wants("C5") {
        let p = one_by_one(plate(32), &holes(32)).expect("plate with holes");
        r.body(
            "C5",
            Some(plate_volume(32) - 5.0 * PI),
            || (p.clone(), rod([10.0, 10.0, -1.0], 1.0, 7.0)),
            |(a, b)| subtract(&a, &b),
        );
    }
    let crossed = || (rod_along([-15.0, 0.0, 0.0], x, 5.0, 30.0), rod_along([0.0, -15.0, 0.0], y, 5.0, 30.0));
    r.body("C6/common", Some(2000.0 / 3.0), crossed, |(a, b)| intersect(&a, &b));
    r.body("C6/fuse", Some(1500.0 * PI - 2000.0 / 3.0), crossed, |(a, b)| union(&a, &b));
    let i1 = quad(|y| 4.0 * ((25.0 - y * y) * (9.0 - y * y)).sqrt(), -3.0, 3.0);
    r.body(
        "C7",
        Some(1360.0 * PI - i1),
        || (rod([0.0, 0.0, -20.0], 5.0, 40.0), rod_along([-20.0, 0.0, 0.0], x, 3.0, 40.0)),
        |(a, b)| union(&a, &b),
    );
    r.body(
        "C8/sphere-box",
        Some(3500.0 * PI / 3.0),
        || (ball([0.0; 3], 10.0), block([0.0; 3], [20.0; 3])),
        |(a, b)| subtract(&a, &b),
    );
    r.body(
        "C8/sphere+sphere",
        Some(7168.0 * PI / 3.0),
        || (ball([0.0; 3], 10.0), ball([12.0, 0.0, 0.0], 10.0)),
        |(a, b)| union(&a, &b),
    );
    let i2 = quad(
        |z| {
            let w = (4.0 - (z - 8.0) * (z - 8.0)).max(0.0).sqrt();
            let r = 10.0 - 0.3 * z;
            2.0 * (w * (r * r - w * w).sqrt() + r * r * (w / r).asin())
        },
        6.0,
        10.0,
    );
    r.body(
        "C8/cone-cylinder",
        Some(1040.0 * PI - i2),
        || (prim::cone(&Frame::WORLD, 10.0, 4.0, 20.0), rod_along([-15.0, 0.0, 8.0], x, 2.0, 30.0)),
        |(a, b)| subtract(&a, &b),
    );
    let ring = || prim::torus(&Frame::WORLD, 10.0, 3.0);
    r.body(
        "C8/torus-box",
        Some(135.0 * PI * PI),
        || (ring(), block([0.0, 0.0, -5.0], [20.0, 20.0, 5.0])),
        |(a, b)| subtract(&a, &b),
    );
    let i3 = quad(
        |x| {
            let w = (4.0 - (x - 10.0) * (x - 10.0)).max(0.0).sqrt();
            smooth_quad(
                |y| {
                    let d = (x * x + y * y).sqrt() - 10.0;
                    2.0 * (9.0 - d * d).sqrt()
                },
                -w,
                w,
            )
        },
        8.0,
        12.0,
    );
    r.body(
        "C8/torus*cylinder",
        Some(i3),
        || (ring(), rod([10.0, 0.0, -5.0], 2.0, 10.0)),
        |(a, b)| intersect(&a, &b),
    );
    for l in [1, 2, 3] {
        let v = Some(19683.0 * (20f64 / 27.0).powi(l as i32));
        let make = || (block([0.0; 3], [27.0; 3]), menger(l));
        r.body(&format!("C9/L{l}/seq"), v, make, |(a, t)| one_by_one(a, &t));
        r.body(&format!("C9/L{l}/multi"), v, make, |(a, t)| subtract_all(&a, &t));
    }
    let b = || block([0.0; 3], [20.0, 20.0, 10.0]);
    let less = 4000.0 - 250.0 * PI;
    r.body("C10/tangent-hole", Some(less), || (b(), rod([5.0, 10.0, -1.0], 5.0, 12.0)), |(a, b)| subtract(&a, &b));
    r.body("C10/tangent-boss", Some(4000.0 + 250.0 * PI), || (b(), rod([5.0, 10.0, 10.0], 5.0, 10.0)), |(a, b)| union(&a, &b));
    r.body("C10/cyl+cyl-tangent", Some(500.0 * PI), || (rod([0.0; 3], 5.0, 10.0), rod([10.0, 0.0, 0.0], 5.0, 10.0)), |(a, b)| union(&a, &b));
    r.body("C10/cyl-cyl-inner-tangent", Some(160.0 * PI), || (rod([0.0; 3], 5.0, 10.0), rod([2.0, 0.0, -1.0], 3.0, 12.0)), |(a, b)| subtract(&a, &b));
    if r.wants("C10") {
        let blind = subtract(&b(), &rod([10.0, 10.0, 5.0], 5.0, 6.0)).expect("blind hole");
        r.body("C10/coincident-wall", Some(less), || (blind.clone(), rod([10.0, 10.0, -1.0], 5.0, 7.0)), |(a, b)| subtract(&a, &b));
        let through = subtract(&b(), &rod([10.0, 10.0, -1.0], 5.0, 12.0)).expect("hole");
        r.body("C10/same-hole-again", Some(less), || (through.clone(), rod([10.0, 10.0, -1.0], 5.0, 12.0)), |(a, b)| subtract(&a, &b));
    }
    let tilt = Transform::rotate(Point::ZERO, vec3(1.0, 2.0, 3.0), 2f64.sqrt());
    for d in [1e-9, 1e-7, 1e-5, 1e-3] {
        let base = [0.0; 3];
        for (name, p, q, v) in [
            ("gap", [2.0, 2.0, 10.0 + d], [8.0, 8.0, 16.0 + d], 1216.0),
            ("overlap", [2.0, 2.0, 10.0 - d], [8.0, 8.0, 16.0], 1216.0),
            ("step", [5.0, 0.0, 0.0], [15.0, 10.0, 10.0 + d], 1500.0 + 100.0 * d),
        ] {
            r.body(
                &format!("C14/{name}/{d:.0e}"),
                Some(v),
                || (block(base, [10.0; 3]).transformed(&tilt), block(p, q).transformed(&tilt)),
                |(a, b)| union(&a, &b),
            );
        }
    }
}
