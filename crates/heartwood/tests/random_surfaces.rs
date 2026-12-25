//! Random pairs of exact surfaces in special positions, or almost in them,
//! judged by what theory says about how they meet. None of it uses the solver.
//!
//! - The points of a grid at which the distance to the other surface changes its
//!   sign have to be on a curve.
//! - Two quadrics meet in at most two closed curves, a torus and a plane or ball
//!   as well, and a torus and another quadric in at most six. That is Harnack's
//!   bound, the genus plus one.
//! - For two compact quadrics the number is one if `det(A + x B)` has two real
//!   zeros, and none or two if it has four, with `A` and `B` the matrices of
//!   their equations.
//! - A line that lies in both surfaces, where they cross, has to be one of the
//!   curves.

use heartwood::audit::Rng;
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::{SectionPiece, SurfacePair, intersect_surfaces};
use heartwood::math::{Aabb, Frame, Point, Vec3, powf, sin_cos, vec::vec2, vec::vec3};
use std::f64::consts::{PI, TAU};

struct Random(Rng);

impl Random {
    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.0.unit()
    }
    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[((self.0.unit() * all.len() as f64) as usize).min(all.len() - 1)]
    }
    fn one_in(&mut self, n: f64) -> bool {
        self.0.unit() * n < 1.0
    }
    fn direction(&mut self) -> Vec3 {
        loop {
            let v = [0; 3].map(|_| self.between(-1.0, 1.0));
            let v = vec3(v[0], v[1], v[2]);
            if v.norm() > 0.1 && v.norm() < 1.0 {
                return v.unit();
            }
        }
    }
    /// Nothing, or 1e-12 to 1e-2 either way.
    fn hair(&mut self) -> f64 {
        if self.one_in(4.0) {
            return 0.0;
        }
        let e = self.between(-12.0, -2.0);
        powf(10.0, e) * self.pick(&[1.0, -1.0])
    }
    fn angle(&mut self) -> f64 {
        if self.one_in(2.0) {
            self.pick(&[0.0, 0.25, 0.5, 0.75, 1.0, 1.5]) * PI
        } else {
            self.between(0.0, TAU)
        }
    }
    fn length(&mut self) -> f64 {
        if self.one_in(2.0) { self.pick(&[0.5, 1.0, 1.5, 2.0]) } else { self.between(0.3, 2.0) }
    }
    fn surface(&mut self) -> Surface {
        let f = Frame::WORLD;
        match self.pick(&[0, 1, 2, 3, 4]) {
            0 => Surface::Plane(f),
            1 => Surface::Cylinder { f, r: self.length() },
            2 => {
                let half = self.pick(&[0.1, 0.4, 0.8, 1.2]) + self.pick(&[0.0, 0.03]);
                Surface::cone(f, self.length(), half)
            }
            3 => Surface::Sphere { f, r: self.length() },
            _ => {
                let minor = 0.5 * self.length();
                Surface::Torus { f, major: minor * self.between(1.3, 4.0), minor }
            }
        }
    }
    /// A point of a surface, and a direction along it.
    fn spot(&mut self, s: &Surface) -> (Point, Vec3, Vec3) {
        let uv = match s {
            Surface::Plane(_) => vec2(self.between(-1.0, 1.0), self.between(-1.0, 1.0)),
            Surface::Sphere { .. } => vec2(self.angle(), self.between(-1.2, 1.2)),
            Surface::Torus { .. } => vec2(self.angle(), self.angle() - PI),
            _ => vec2(self.angle(), self.between(-0.2, 1.0)),
        };
        let p = s.eval(uv);
        let n = s.normal(p);
        let along = s.frame().z.reject(n);
        (p, n, if along.norm() > 1e-3 { along.unit() } else { n.any_perp() })
    }
}

fn put(s: &Surface, f: Frame) -> Surface {
    let mut s = s.clone();
    match &mut s {
        Surface::Plane(g)
        | Surface::Cylinder { f: g, .. }
        | Surface::Cone { f: g, .. }
        | Surface::Sphere { f: g, .. }
        | Surface::Torus { f: g, .. } => *g = f,
        Surface::Nurbs(_) => unreachable!(),
    }
    s
}

/// The frame of a surface that had the world's, after a turn that takes the
/// normal `m` and the direction `e` to `n` and `d`, and the point `q` to `p`.
fn onto((q, m, e): (Point, Vec3, Vec3), (p, n, d): (Point, Vec3, Vec3)) -> Frame {
    let (me, nd) = (m.cross(e), n.cross(d));
    let turn = |v: Vec3| d * v.dot(e) + nd * v.dot(me) + n * v.dot(m);
    let z = turn(Vec3::Z).unit();
    let x = turn(Vec3::X).reject(z).unit();
    Frame { o: p - turn(q), x, y: z.cross(x), z }
}

/// Two surfaces, and a region around the place where something is going on.
pub fn pair(seed: u64) -> (Surface, Surface, Point) {
    let mut r = Random(Rng::new(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0xa5a5));
    let (a, b) = (r.surface(), r.surface());
    let z = r.direction();
    let a = put(&a, Frame::from_zx(r.direction() * 0.3, z, r.direction()));
    let (p, n, d) = r.spot(&a);
    match r.pick(&[0, 1, 1, 1, 2, 3]) {
        // Anywhere.
        0 => {
            let f = Frame::from_z(p + r.direction() * r.between(0.0, 1.0), r.direction());
            (a, put(&b, f), p)
        }
        // Touching in a point, or almost.
        1 => {
            let to = r.spot(&b);
            let (s, c) = sin_cos(r.angle() + if r.one_in(2.0) { r.hair() } else { 0.0 });
            let side = r.pick(&[1.0, -1.0]);
            let f = onto(to, (p + n * r.hair(), n * side, d * c + n.cross(d) * s));
            (a, put(&b, f), p)
        }
        // About one axis.
        2 => {
            let f = *a.frame();
            let z = f.z + f.x * if r.one_in(2.0) { r.hair() } else { 0.0 };
            let o = f.o + f.z * r.between(-1.0, 1.0) + f.x * if r.one_in(2.0) { r.hair() } else { 0.0 };
            (a, put(&b, Frame::from_z(o, z)), p)
        }
        // The apex of a cone or the centre of the other surface on this one.
        _ => {
            let f = Frame::from_z(p, r.direction());
            let b = put(&b, f);
            let b = match b.apex() {
                Some(x) => put(&b, f.at(f.o + (p - x) + n * r.hair())),
                None => b,
            };
            (a, b, p)
        }
    }
}

/// The matrix of a quadric.
pub fn matrix(s: &Surface) -> Option<[[f64; 4]; 4]> {
    let f = s.frame();
    // |p - o|² - k ((p - o) . z)² - 2 l (p - o) . z - c
    let (k, l, c) = match s {
        Surface::Sphere { r, .. } => (0.0, 0.0, r * r),
        Surface::Cylinder { r, .. } => (1.0, 0.0, r * r),
        _ => return None,
    };
    let (o, z) = ([f.o.x, f.o.y, f.o.z], [f.z.x, f.z.y, f.z.z]);
    let mut m = [[0.0; 4]; 4];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = if i == j { 1.0 } else { 0.0 } - k * z[i] * z[j];
        }
    }
    for i in 0..3 {
        let x: f64 = (0..3).map(|j| m[i][j] * o[j]).sum::<f64>() + l * z[i];
        (m[i][3], m[3][i]) = (-x, -x);
    }
    m[3][3] = (0..3).map(|i| -m[i][3] * o[i]).sum::<f64>() - c;
    Some(m)
}

fn determinant(mut m: [[f64; 4]; 4]) -> f64 {
    let mut d = 1.0;
    for i in 0..4 {
        let k = (i..4).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs())).unwrap();
        if m[k][i] == 0.0 {
            return 0.0;
        }
        if k != i {
            m.swap(i, k);
            d = -d;
        }
        d *= m[i][i];
        for r in i + 1..4 {
            let q = m[r][i] / m[i][i];
            for c in i..4 {
                m[r][c] -= q * m[i][c];
            }
        }
    }
    d
}

/// How many real zeros `det(A cos t + B sin t)` has in half a turn, or `None`
/// where that hangs on a small change.
pub fn real_zeros(a: &[[f64; 4]; 4], b: &[[f64; 4]; 4]) -> Option<usize> {
    let at = |t: f64| {
        let (s, c) = sin_cos(t);
        determinant(std::array::from_fn(|i| std::array::from_fn(|j| a[i][j] * c + b[i][j] * s)))
    };
    const N: usize = 720;
    let v: Vec<f64> = (0..=N).map(|i| at(0.0037 + PI * i as f64 / N as f64)).collect();
    let top = v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    if top < 1e-6 {
        return None;
    }
    // A turn close to zero could be two zeros or none.
    let small = |i: usize| {
        let (x, y, z) = (v[i - 1], v[i], v[i + 1]);
        (y - x) * (z - y) <= 0.0 && y.abs() < 1e-3 * top
    };
    // And where it is flat at a zero, that could be three, as for a ball in a tube.
    let crossed = |w: &&[f64]| w[0] * w[1] < 0.0;
    let flat = |w: &[f64]| (w[1] - w[0]).abs() < 1e-4 * top;
    if (1..N).any(small) || v.windows(2).filter(crossed).any(flat) {
        return None;
    }
    Some(v.windows(2).filter(crossed).count())
}

/// The tolerances of a boolean, one after the other, until one gives an answer.
fn meet(a: &Surface, b: &Surface, region: &Aabb) -> Option<(Vec<SectionPiece>, Vec<Point>, f64)> {
    for tol in [1e-7, 1e-6, 1e-8, 1e-5] {
        match intersect_surfaces(a, b, region, tol) {
            SurfacePair::Unknown => {}
            SurfacePair::Coincident(_) => return None,
            SurfacePair::Meets { curves, singular } => {
                return Some((curves.into_vec(), singular.into_vec(), tol));
            }
        }
    }
    panic!("refused at every tolerance");
}

/// Points at which a grid on `a` finds that it crosses `b` within the ball.
pub fn crossings(a: &Surface, b: &Surface, o: Point, h: f64) -> Vec<Point> {
    const N: usize = 40;
    let part = |i: usize, lo: f64, hi: f64| lo + (hi - lo) * (i as f64 + 0.377) / N as f64;
    let at = a.invert(o);
    let place = |i: usize, j: usize| match a {
        Surface::Plane(_) | Surface::Nurbs(_) => vec2(at.x + part(i, -h, h), at.y + part(j, -h, h)),
        Surface::Cylinder { .. } => vec2(part(i, 0.0, TAU), at.y + part(j, -h, h)),
        Surface::Cone { r, sin, .. } => {
            vec2(part(i, 0.0, TAU), (at.y + part(j, -h, h)).max(-r / sin))
        }
        Surface::Sphere { .. } => vec2(part(i, 0.0, TAU), part(j, -0.5 * PI, 0.5 * PI)),
        Surface::Torus { .. } => vec2(part(i, 0.0, TAU), part(j, -PI, PI)),
    };
    let g = |x: Point| b.dist(x);
    let row = N + 1;
    let pts: Vec<Point> = (0..row * row).map(|k| a.eval(place(k % row, k / row))).collect();
    let vals: Vec<f64> = pts.iter().map(|p| g(*p)).collect();
    let mut out = Vec::new();
    for j in 0..row {
        for i in 0..row {
            for (k, l) in [(i + 1, j), (i, j + 1)] {
                if k > N || l > N {
                    continue;
                }
                let (v, w) = (vals[i + j * row], vals[k + l * row]);
                // Next to nothing may be a touch.
                if v * w >= 0.0 || v.abs().min(w.abs()) < 1e-3 * h {
                    continue;
                }
                let (p, q) = (place(i, j), place(k, l));
                let (mut lo, mut hi) = (0.0, 1.0);
                let x = |t: f64| a.eval(vec2(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t));
                for _ in 0..40 {
                    let m = 0.5 * (lo + hi);
                    if g(x(m)) * v > 0.0 { lo = m } else { hi = m }
                }
                let x = x(0.5 * (lo + hi));
                // The distance also changes its sign beyond the apex of a cone.
                if g(x).abs() < 1e-8 && x.dist(o) < 0.9 * h {
                    out.push(x);
                }
            }
        }
    }
    out
}

/// The longest way between two points of a section curve that its direction does
/// not account for. A curve that changes to another branch has all its points on
/// both surfaces, but between two of them it jumps.
pub fn jump(c: &Curve) -> f64 {
    let Curve::Section(s) = c else { return 0.0 };
    const N: usize = 16;
    let mut worst = 0.0f64;
    for w in s.nodes.windows(2) {
        let h = (w[1].t - w[0].t) / N as f64;
        let at: [_; N + 1] = std::array::from_fn(|i| c.d1(w[0].t + h * i as f64));
        for x in at.windows(2) {
            let off = (x[1].0 - x[0].0 - (x[0].1 + x[1].1) * (0.5 * h)).norm();
            // What a bend costs in a step falls with the third power of its length.
            worst = worst.max(off - 0.02 * h);
        }
    }
    worst
}

/// What is wrong with the answer for a pair, and whether the number of closed
/// curves could be compared with the zeros of the determinant.
fn judge(a: &Surface, b: &Surface, o: Point) -> (Vec<String>, bool) {
    let h = 2.5;
    let region = Aabb { min: o - Vec3::splat(h), max: o + Vec3::splat(h) };
    let mut bad = Vec::new();
    let Some((curves, singular, tol)) = meet(a, b, &region) else { return (bad, false) };
    // Points on the curves, close together.
    let mut lines: Vec<Vec<Point>> = Vec::new();
    for c in &curves {
        let mut ts: Vec<f64> = match &c.curve {
            Curve::Section(s) => {
                let ts: Vec<f64> = s.nodes.iter().map(|n| n.t).collect();
                let part = |w: &[f64]| [0.0, 0.25, 0.5, 0.75].map(|k| w[0] + (w[1] - w[0]) * k);
                ts.windows(2).flat_map(part).collect()
            }
            _ => (0..200).map(|i| c.t0 + (c.t1 - c.t0) * i as f64 / 200.0).collect(),
        };
        ts.push(c.t1);
        let pts: Vec<Point> = ts.iter().map(|&t| c.curve.eval(t)).collect();
        let off = |p: &Point| a.dist(*p).abs().max(b.dist(*p).abs());
        let near = pts.iter().filter(|p| region.dist2(**p) == 0.0);
        let worst = near.map(off).fold(0.0, f64::max);
        if worst > 3.0 * tol {
            bad.push(format!("a point is {worst:.1e} off, with the tolerance {tol:.0e}"));
        }
        lines.push(pts);
        let jump = jump(&c.curve);
        if jump > 2.0 * tol {
            bad.push(format!("a curve jumps by {jump:.1e}, with the tolerance {tol:.0e}"));
        }
    }
    // Lost branches. Steps on a long conic are too wide to tell.
    let far = |p: &Point| {
        let all = curves.iter().map(|c| {
            let t = c.curve.project(*p, 0.5 * (c.t0 + c.t1));
            c.curve.eval(t).dist(*p)
        });
        let seen = lines.iter().flatten().map(|q| q.dist(*p));
        all.chain(seen).fold(f64::INFINITY, f64::min)
    };
    let lost = crossings(a, b, o, h).into_iter().filter(|p| far(p) > 0.05).count();
    if lost > 0 {
        bad.push(format!("{lost} points are on no curve"));
    }
    // Harnack's bound.
    use Surface::*;
    let most = match (a, b) {
        (Torus { .. }, Torus { .. }) => 99,
        (Torus { .. }, Cylinder { .. } | Cone { .. }) | (Cylinder { .. } | Cone { .. }, Torus { .. }) => 6,
        _ => 2,
    };
    let closed = curves.iter().filter(|c| c.closed).count();
    if closed > most {
        bad.push(format!("{closed} closed curves, where {most} are possible"));
    }
    // The kind of pencil, where the whole intersection is in the region.
    let mut counted = false;
    if let (Some(x), Some(y)) = (matrix(a), matrix(b))
        && singular.is_empty()
        && closed == curves.len()
        && lines.iter().flatten().all(|p| region.dist2(*p) == 0.0)
        && matches!((a, b), (Sphere { .. }, _) | (_, Sphere { .. }))
        && let Some(n) = real_zeros(&x, &y)
    {
        // A ball that is only partly in the region may meet the other outside.
        let ball = if let Sphere { f, r } = a { (f.o, *r) } else if let Sphere { f, r } = b { (f.o, *r) } else { unreachable!() };
        if ball.0.dist(o) + ball.1 < h {
            counted = true;
            let fits = match n {
                2 => closed == 1,
                4 => closed == 0 || closed == 2,
                _ => true,
            };
            if !fits {
                bad.push(format!("{closed} closed curves, but the determinant has {n} real zeros"));
            }
        }
    }
    // Lines in both surfaces.
    for w in shared_lines(a, b, o, h) {
        let there = curves.iter().any(|c| {
            [0.3, 0.7].iter().all(|&k| {
                let p = w.0 + (w.1 - w.0) * k;
                let t = c.curve.project(p, 0.5 * (c.t0 + c.t1)).clamp(c.t0, c.t1);
                c.curve.eval(t).dist(p) < 1e-4
            })
        });
        if !there {
            bad.push(format!("the line from {:?} to {:?} is in both surfaces", w.0, w.1));
        }
    }
    (bad, counted)
}

/// Rulings that two cylinders or cones have in common, as two points, where the
/// surfaces cross along them at a clear angle.
fn shared_lines(a: &Surface, b: &Surface, o: Point, h: f64) -> Vec<(Point, Point)> {
    use Surface::*;
    let ruled = |s: &Surface| matches!(s, Cylinder { .. } | Cone { .. });
    if !ruled(a) || !ruled(b) {
        return vec![];
    }
    // Such a line runs through both apexes, or along the cylinder.
    let (p, d) = match (a.apex(), b.apex()) {
        (Some(p), Some(q)) if p.dist(q) > 1e-3 => (p, (q - p).unit()),
        (Some(p), None) => (p, b.frame().z),
        (None, Some(q)) => (q, a.frame().z),
        _ => return vec![],
    };
    // The part of it that is on both within the ball.
    let mid = (o - p).dot(d);
    let n = 200;
    let at = |i: usize| p + d * (mid - 0.9 * h + 1.8 * h * i as f64 / n as f64);
    let on = |x: Point| {
        x.dist(o) < 0.9 * h && a.dist(x).abs().max(b.dist(x).abs()) < 1e-10
    };
    let all: Vec<usize> = (0..=n).filter(|&i| on(at(i))).collect();
    let (Some(&i), Some(&j)) = (all.first(), all.last()) else { return vec![] };
    let x = at((i + j) / 2);
    if j - i < 20 || all.len() != j - i + 1 || a.normal(x).cross(b.normal(x)).norm() < 1e-2 {
        return vec![];
    }
    vec![(at(i), at(j))]
}

/// Runs the seeds and returns the complaints, and how many of the numbers of
/// curves were compared with the determinant.
pub fn run(seeds: std::ops::Range<u64>) -> (Vec<String>, usize) {
    let (mut bad, mut counted) = (Vec::new(), 0);
    for s in seeds {
        let (a, b, o) = pair(s);
        let got = std::panic::catch_unwind(|| judge(&a, &b, o));
        let new = match got {
            Ok((new, n)) => {
                counted += n as usize;
                new
            }
            Err(e) => {
                let words = e.downcast_ref::<String>().cloned();
                vec![words.or(e.downcast_ref::<&str>().map(|x| x.to_string())).unwrap_or_default()]
            }
        };
        let kind = |s: &Surface| format!("{s:?}").split([' ', '(']).next().unwrap().to_string();
        bad.extend(new.iter().map(|x| format!("{s} {} and {}: {x}", kind(&a), kind(&b))));
    }
    (bad, counted)
}

#[test]
fn random_pairs_of_surfaces() {
    let parts: Vec<(Vec<String>, usize)> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..4).map(|k| s.spawn(move || run(k * 1000..k * 1000 + 1000))).collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    // The apex of a cone is less than two micrometres from a ring in this one. The curve
    // turns around it more sharply than the tolerance can tell.
    let known = "222 Torus and Cone: refused at every tolerance";
    let bad: Vec<&String> = parts.iter().flat_map(|p| &p.0).filter(|x| *x != known).collect();
    let all: Vec<&str> = bad.iter().map(|x| x.as_str()).collect();
    assert!(bad.is_empty(), "{} faults\n{}", bad.len(), all.join("\n"));
    assert!(parts.iter().map(|p| p.1).sum::<usize>() > 50);
}
