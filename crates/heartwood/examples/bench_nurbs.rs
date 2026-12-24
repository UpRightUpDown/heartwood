//! Times NURBS evaluation and projection. Run with
//! `cargo run --release --example bench_nurbs`.

use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface, Spacing};
use heartwood::math::{Frame, Point, Vec2, Vec3, sin_cos};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::hint::black_box;
use std::time::Instant;

/// Prints the best time per call over many short runs. The best one is the
/// least disturbed by other programs and by slow cores.
fn time(name: &str, calls: usize, mut run: impl FnMut()) {
    let mut best = f64::INFINITY;
    let start = Instant::now();
    let mut runs = 0;
    while runs < 15 || start.elapsed().as_millis() < 200 {
        let start = Instant::now();
        run();
        best = best.min(start.elapsed().as_nanos() as f64 / calls as f64);
        runs += 1;
    }
    println!("{name:<44}{best:>12.1} ns");
}

/// Calls `f` for every item and keeps the compiler from dropping the results.
fn all<T, R>(items: &[T], f: impl Fn(&T) -> R) {
    for x in items {
        black_box(f(x));
    }
}

/// The textbook method on the original control net, for comparison: basis
/// functions by the Cox-de Boor recurrence, then a double sum.
struct Textbook {
    knots: Vec<f64>,
    net: Vec<[f64; 4]>,
    n: usize,
}

impl Textbook {
    fn basis(&self, t: f64) -> (usize, [f64; 4], [f64; 4]) {
        let u = &self.knots;
        let k = u.partition_point(|&x| x <= t).clamp(4, self.n) - 1;
        let (mut b, mut low) = ([0.0; 4], [0.0; 4]);
        b[0] = 1.0;
        for r in 1..=3 {
            if r == 3 {
                low = b;
            }
            let mut carry = 0.0;
            for j in 0..r {
                let (right, left) = (u[k + 1 + j], u[k + 1 + j - r]);
                let share = b[j] / (right - left);
                b[j] = carry + (right - t) * share;
                carry = (t - left) * share;
            }
            b[r] = carry;
        }
        let mut d = [0.0; 4];
        for j in 0..3 {
            let share = 3.0 * low[j] / (u[k + 1 + j] - u[k + j - 2]);
            d[j] -= share;
            d[j + 1] += share;
        }
        (k - 3, b, d)
    }
    fn d1(&self, u: f64, v: f64) -> [[f64; 4]; 3] {
        let (i, bu, du) = self.basis(u);
        let (j, bv, dv) = self.basis(v);
        let mut out = [[0.0; 4]; 3];
        for b in 0..4 {
            for a in 0..4 {
                let c = &self.net[(j + b) * self.n + i + a];
                for l in 0..4 {
                    out[0][l] += c[l] * bu[a] * bv[b];
                    out[1][l] += c[l] * du[a] * bv[b];
                    out[2][l] += c[l] * bu[a] * dv[b];
                }
            }
        }
        out
    }
}

fn main() {
    let n = 20;
    let wave = |x: f64, y: f64| Vec3::new(x, y, sin_cos(3.0 * x).0 * sin_cos(2.0 * y).1);
    let grid: Vec<Point> = (0..n * n)
        .map(|k| wave((k % n) as f64 / 5.0, (k / n) as f64 / 5.0))
        .collect();
    let s = NurbsSurface::interpolate_grid(&grid, n, 3, 3).unwrap();
    let weights = (0..n * n).map(|k| 1.0 + 0.1 * (k % 7) as f64).collect();
    let (ku, kv) = (s.knots().0.to_vec(), s.knots().1.to_vec());
    let pts = s
        .control_points()
        .iter()
        .map(|h| Vec3::new(h[0], h[1], h[2]))
        .collect();
    let r = NurbsSurface::new(3, 3, ku.clone(), kv, pts, Some(weights)).unwrap();
    let textbook = Textbook {
        knots: ku,
        net: s.control_points().to_vec(),
        n,
    };

    let ((_, u1), (_, v1)) = s.domain();
    const M: usize = 5000;
    let at: Vec<(f64, f64)> = (0..M)
        .map(|k| {
            let k = k as f64;
            (
                u1 * (k * 0.618_033_988_7).fract(),
                v1 * (k * 0.754_877_666_2).fract(),
            )
        })
        .collect();
    println!("bicubic surface, {n} x {n} points, parameters in random order");
    time("  textbook de Boor, point + 2 derivatives", M, || {
        all(&at, |&(u, v)| textbook.d1(u, v));
    });
    for (name, s) in [("polynomial", &s), ("rational", &r)] {
        time(&format!("  {name} eval"), M, || {
            all(&at, |&(u, v)| s.eval(u, v));
        });
        time(&format!("  {name} d1"), M, || {
            all(&at, |&(u, v)| s.d1(u, v));
        });
        time(&format!("  {name} d2"), M, || {
            all(&at, |&(u, v)| s.d2(u, v));
        });
        time(&format!("  {name} normal"), M, || {
            all(&at, |&(u, v)| s.normal(u, v));
        });
        let ts: Vec<f64> = (0..200).map(|i| u1 * i as f64 / 199.0).collect();
        let mut out = vec![Point::ZERO; 200 * 200];
        time(&format!("  {name} eval_grid, per point"), 200 * 200, || {
            s.eval_grid(&ts, &ts, &mut out);
            black_box(&out);
        });
        let mut out = vec![(Point::ZERO, Vec3::ZERO, Vec3::ZERO); 200 * 200];
        time(&format!("  {name} d1_grid, per point"), 200 * 200, || {
            s.d1_grid(&ts, &ts, &mut out);
            black_box(&out);
        });
        let near: Vec<(Point, Vec2)> = at[..2000]
            .iter()
            .map(|&(u, v)| {
                (
                    s.eval(u, v) + s.normal(u, v) * 0.1,
                    Vec2::new(u + 0.01, v - 0.01),
                )
            })
            .collect();
        time(&format!("  {name} project_local"), near.len(), || {
            all(&near, |&(p, h)| s.project_local(p, h));
        });
        time(&format!("  {name} project, global"), near.len(), || {
            all(&near, |&(p, _)| s.project(p, None));
        });
    }
    time("  build from control points", 1, || {
        let (ku, kv) = (s.knots().0.to_vec(), s.knots().1.to_vec());
        let pts = s.control_points().to_vec();
        black_box(NurbsSurface::from_homogeneous(3, 3, ku, kv, pts).unwrap());
    });
    time("  interpolate_grid", 1, || {
        black_box(NurbsSurface::interpolate_grid(&grid, n, 3, 3).unwrap());
    });

    for degree in [2, 5, 9] {
        let s = NurbsSurface::interpolate_grid(&grid, n, degree, degree).unwrap();
        time(&format!("  degree {degree} x {degree} d1"), M, || {
            all(&at, |&(u, v)| s.d1(u, v))
        });
    }

    println!("cubic curve, 50 points");
    let row: Vec<Point> = (0..50)
        .map(|i| wave(i as f64 / 10.0, i as f64 / 20.0))
        .collect();
    let c = NurbsCurve::interpolate(&row, 3, Spacing::Chord, (None, None)).unwrap();
    let t1 = c.domain().1;
    let ts: Vec<f64> = at.iter().map(|x| x.0 / u1 * t1).collect();
    time("  eval", M, || all(&ts, |&t| c.eval(t)));
    time("  d1", M, || all(&ts, |&t| c.d1(t)));
    time("  d2", M, || all(&ts, |&t| c.d2(t)));
    let near: Vec<(Point, f64)> = ts[..2000]
        .iter()
        .map(|&t| (c.eval(t) + Vec3::new(0.1, 0.05, 0.1), t + 0.01))
        .collect();
    time("  project from a hint", near.len(), || {
        all(&near, |&(p, t)| c.project(p, Some(t), c.domain()));
    });
    time("  project, global", near.len(), || {
        all(&near, |&(p, _)| c.project(p, None, c.domain()));
    });

    let dense: Vec<Point> = (0..2000)
        .map(|i| wave(i as f64 / 400.0, i as f64 / 800.0))
        .collect();
    time("  interpolate 50 points", 1, || {
        black_box(NurbsCurve::interpolate(&row, 3, Spacing::Chord, (None, None)).unwrap());
    });
    time("  fit 2000 points to 1e-5", 1, || {
        black_box(NurbsCurve::fit(&dense, 3, 1e-5).unwrap());
    });

    println!("points at equal distance from everything");
    let ball = NurbsSurface::sphere_patch(&Frame::WORLD, 1.0, (0.0, TAU), (-FRAC_PI_2, FRAC_PI_2))
        .unwrap();
    time("  centre of a sphere, global project", 100, || {
        all(&[Vec3::ZERO; 100], |&p| ball.project(p, None));
    });
    let cone = NurbsSurface::cone_patch(&Frame::WORLD, 1.0, 0.4, (0.0, TAU), (0.0, 5.0)).unwrap();
    time("  axis of a cone, global project", 100, || {
        all(&[Vec3::Z * 4.0; 100], |&p| cone.project(p, None));
    });
}
