//! Times the intersection of free-form surfaces with other surfaces. Run with
//! `cargo run --release --example bench_free`.

use heartwood::audit::Rng;
use heartwood::geom::Surface;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::intersect::free::{Other, trace};
use heartwood::math::{Aabb, Frame, Transform, Vec3};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::hint::black_box;
use std::time::Instant;

/// Prints the fastest and the median time of many runs, and what was found.
fn time(name: &str, a: &NurbsSurface, b: Other, region: &Aabb) {
    let mut times = Vec::new();
    let start = Instant::now();
    while times.len() < 11 || start.elapsed().as_millis() < 300 {
        let start = Instant::now();
        black_box(&trace(black_box(a), b, region, 1e-7)).as_ref().ok();
        times.push(start.elapsed().as_nanos() as f64 * 1e-3);
    }
    times.sort_by(f64::total_cmp);
    let found = match trace(a, b, region, 1e-7) {
        Ok(t) => {
            let points: usize = t.lines.iter().map(|l| l.points.len()).sum();
            format!("{} lines, {} crossings, {points} points", t.lines.len(), t.crossings.len())
        }
        Err(e) => e.to_string(),
    };
    println!("{name:<44}{:>10.1}{:>10.1}   {found}", times[0], times[times.len() / 2]);
}

/// A bicubic sheet over the square [-1, 1]^2 with `n` x `n` control points at
/// random heights up to `h`.
fn wavy(seed: u64, n: usize, h: f64) -> NurbsSurface {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        2.0 * ((state >> 11) as f64 / (1u64 << 53) as f64) - 1.0
    };
    (0..20).for_each(|_| _ = next());
    let at = |i: usize| 2.0 * i as f64 / (n - 1) as f64 - 1.0;
    let points = (0..n * n).map(|k| Vec3::new(at(k % n), at(k / n), h * next())).collect();
    let mut knots = vec![0.0; 4];
    knots.extend((1..n - 3).map(|i| i as f64));
    knots.extend([(n - 3) as f64; 4]);
    NurbsSurface::new(3, 3, knots.clone(), knots, points, None).unwrap()
}

/// The surface of case C13 in `bench/baselines/cases.md`.
fn grid(seed: u64, shift: Vec3) -> NurbsSurface {
    let mut rng = Rng::new(seed);
    let knots = [0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0];
    let at = [0.0, 8.0 / 3.0, 8.0, 16.0, 24.0, 32.0, 112.0 / 3.0, 40.0];
    let mut heights = [[0.0; 8]; 8];
    heights.iter_mut().flatten().for_each(|z| *z = 10.0 + 6.0 * (rng.unit() - 0.5));
    let points =
        (0..64).map(|k| Vec3::new(at[k % 8], at[k / 8], heights[k % 8][k / 8]) + shift).collect();
    NurbsSurface::new(3, 3, knots.to_vec(), knots.to_vec(), points, None).unwrap()
}

fn main() {
    let all = Aabb { min: Vec3::splat(-100.0), max: Vec3::splat(100.0) };
    let (top, bottom) = (grid(1, Vec3::ZERO), grid(2, Vec3::new(15.0, 12.0, 2.0)));
    println!("{:<44}{:>10}{:>10}   (microseconds)", "", "fastest", "median");
    time("C13, 5 x 5 spans, nearly parallel", &top, Other::Nurbs(&bottom), &all);

    let region = Aabb { min: Vec3::splat(-10.0), max: Vec3::splat(10.0) };
    let f = Frame::from_z(Vec3::new(0.05, 0.1, 0.02), Vec3::new(0.2, 0.1, 1.0).unit());
    let side = Frame::from_z(Vec3::new(0.05, 0.1, 0.3), Vec3::new(1.0, 0.3, 0.1).unit());
    let others = [
        ("plane", Surface::Plane(f)),
        ("cylinder", Surface::Cylinder { f: side, r: 0.4 }),
        ("cone", Surface::cone(f, 0.5, 0.4)),
        ("sphere", Surface::Sphere { f, r: 0.7 }),
        ("torus", Surface::Torus { f, major: 0.6, minor: 0.2 }),
    ];
    for (n, label) in [(4, "one bicubic patch"), (11, "8 x 8 spans")] {
        let a = wavy(4, n, 0.5);
        for (name, b) in &others {
            time(&format!("{label}, {name}"), &a, Other::Analytic(b), &region);
        }
        let b = wavy(7, n, 0.5);
        time(&format!("{label}, the same kind"), &a, Other::Nurbs(&b), &region);
    }
    // The heights above are extreme for this many spans. These are not.
    let turned = Transform::rotate(Vec3::ZERO, Vec3::new(1.0, 0.3, 0.0).unit(), 0.3);
    let (a, b) = (wavy(4, 11, 0.1), wavy(7, 11, 0.1));
    time("8 x 8 gentle spans, the same kind", &a, Other::Nurbs(&b), &region);
    time(
        "8 x 8 gentle spans, turned by 0.3 rad",
        &a,
        Other::Nurbs(&b.transformed(&turned)),
        &region,
    );
    let (a, b) = (wavy(4, 35, 0.2), wavy(7, 35, 0.2));
    time("32 x 32 spans, plane", &a, Other::Analytic(&others[0].1), &region);
    time("32 x 32 spans, the same kind", &a, Other::Nurbs(&b), &region);

    let (a, b) = (wavy(4, 11, 0.5), wavy(7, 11, 0.5));
    let small = Aabb { min: Vec3::ZERO, max: Vec3::ZERO }.grow(0.02);
    let far = Aabb { min: Vec3::splat(4.0), max: Vec3::splat(5.0) };
    time("8 x 8 spans, the same kind, small region", &a, Other::Nurbs(&b), &small);
    time("8 x 8 spans, the same kind, region elsewhere", &a, Other::Nurbs(&b), &far);
    let above = Surface::plane(Vec3::new(0.0, 0.0, 0.6), Vec3::Z);
    time("8 x 8 spans, a plane just above", &a, Other::Analytic(&above), &region);

    let turn = (0.0, TAU);
    let upright = Frame::from_z(Vec3::ZERO, Vec3::Z);
    let tilted = Frame::from_z(Vec3::new(0.1, 0.2, 0.3), Vec3::new(1.0, 0.2, 0.4).unit());
    let cylinder = |f: &Frame, r| NurbsSurface::cylinder_patch(f, r, turn, (-3.0, 3.0)).unwrap();
    let (c, d) = (cylinder(&upright, 1.0), cylinder(&tilted, 0.6));
    time("two NURBS cylinders", &c, Other::Nurbs(&d), &region);
    let ball = NurbsSurface::sphere_patch(&tilted, 1.0, turn, (-FRAC_PI_2, FRAC_PI_2)).unwrap();
    time("NURBS cylinder, NURBS sphere", &c, Other::Nurbs(&ball), &region);
}
