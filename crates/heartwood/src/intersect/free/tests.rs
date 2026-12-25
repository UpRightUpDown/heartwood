use super::*;
use crate::geom::nurbs::NurbsSurface;
use crate::intersect::{SurfacePair, intersect_surfaces};
use crate::math::vec::vec3;
use crate::math::{Frame, HALF_PI, Transform, sin_cos};
use std::f64::consts::{PI, TAU};

const TOL: f64 = 1e-7;

/// Small deterministic random number generator (xorshift).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        (0..8).for_each(|_| _ = r.next());
        r
    }
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    fn dir(&mut self) -> Vec3 {
        loop {
            let v = vec3(self.range(-1.0, 1.0), self.range(-1.0, 1.0), self.range(-1.0, 1.0));
            if v.norm() > 0.1 && v.norm() < 1.0 {
                return v.unit();
            }
        }
    }
    fn motion(&mut self, size: f64, off: f64) -> Transform {
        let turn = Transform::rotate(Vec3::ZERO, self.dir(), self.range(0.0, TAU));
        let t = Transform::translate(self.dir() * off);
        t.after(&turn).after(&Transform::scale(Vec3::ZERO, size))
    }
    /// A wavy sheet over the square [-1, 1]^2 with waves of height `h`.
    fn wavy(&mut self, p: usize, q: usize, nu: usize, nv: usize, h: f64) -> NurbsSurface {
        let mut pts = Vec::new();
        for j in 0..nv {
            for i in 0..nu {
                let at = |i: usize, n: usize| 2.0 * i as f64 / (n - 1) as f64 - 1.0;
                let n = nu.max(nv) as f64;
                let side = vec3(self.range(-0.2, 0.2), self.range(-0.2, 0.2), 0.0) / n;
                pts.push(vec3(at(i, nu), at(j, nv), self.range(-h, h)) + side);
            }
        }
        let knots = |p: usize, n: usize| {
            let mut k = vec![0.0; p + 1];
            k.extend((1..n - p).map(|i| i as f64));
            k.extend(vec![(n - p) as f64; p + 1]);
            k
        };
        let w = (self.next() < 0.3)
            .then(|| (0..nu * nv).map(|_| self.range(0.6, 1.6)).collect::<Vec<f64>>());
        NurbsSurface::new(p, q, knots(p, nu), knots(q, nv), pts, w).unwrap()
    }
}

fn everything() -> Aabb {
    Aabb { min: Vec3::splat(-1e9), max: Vec3::splat(1e9) }
}

/// Checks everything that must hold for any result.
fn sound(a: &NurbsSurface, b: Other, t: &FreeTrace, size: f64) {
    let reach = (a.bounds().min.abs().max(a.bounds().max.abs())).max_elem();
    let eps = 1e-10 * size + 1e-14 * reach;
    for l in &t.lines {
        assert!(l.points.len() >= 2 && l.uv[0].len() == l.points.len());
        if l.closed {
            assert!(l.points.len() >= 5 && l.points[0] == l.points[l.points.len() - 1]);
        }
        for (i, (&p, q)) in l.points.iter().zip(&l.uv[0]).enumerate() {
            // A crossing lies in the middle between surfaces that nearly touch,
            // and so can places next to it where the line passes a knot.
            let n = l.points.len();
            let crossing = |i: usize| t.crossings.iter().any(|c| c.p == l.points[i]);
            let near = (i <= 2 && crossing(0)) || (i + 3 >= n && crossing(n - 1));
            let eps = if near { 2.0 * TOL } else { eps };
            let d = a.eval(q.x, q.y).dist(p);
            assert!(d <= eps, "point {i} is {d:e} off the first surface");
            let e = match b {
                Other::Analytic(s) => s.dist(p).abs(),
                Other::Nurbs(s) => s.eval(l.uv[1][i].x, l.uv[1][i].y).dist(p),
            };
            assert!(e <= eps, "point {i} of {} is {e:e} off the second surface", l.points.len());
        }
        // No piece between two points runs over a knot line.
        let over = |s: &NurbsSurface, uv: &[Vec2]| {
            let (us, vs) = s.breaks();
            for (w, p) in uv.windows(2).zip(l.points.windows(2)) {
                let (_, du, dv) = s.d1(w[0].x, w[0].y);
                let room = 2e-3 * p[0].dist(p[1]) + 1e-8 * size;
                for (breaks, a, b, d) in
                    [(us, w[0].x, w[1].x, du.norm()), (vs, w[0].y, w[1].y, dv.norm())]
                {
                    for k in breaks {
                        let least = (k - a.min(b)).min(a.max(b) - k) * d;
                        assert!(least <= room, "runs {least:e} over knot {k} from {a} to {b}");
                    }
                }
            }
        };
        over(a, &l.uv[0]);
        if let Other::Nurbs(b) = b {
            over(b, &l.uv[1]);
        }
        // The curve turns little from one chord to the next.
        for (i, w) in l.points.windows(3).enumerate() {
            let (d, e) = ((w[1] - w[0]).unit(), (w[2] - w[1]).unit());
            let turn = d.cross(e).norm();
            assert!(turn < 0.32 && d.dot(e) > 0.0, "turns by {turn} at {i} of {}", l.points.len());
        }
    }
}

/// How far `p` is from the polyline of the closest line.
fn off_lines(t: &FreeTrace, p: Point) -> f64 {
    let mut best = f64::INFINITY;
    for l in &t.lines {
        for w in l.points.windows(2) {
            let d = w[1] - w[0];
            let s = ((p - w[0]).dot(d) / d.norm2().max(1e-300)).clamp(0.0, 1.0);
            // Lines bend between points by up to a tenth of their distance.
            best = best.min((w[0] + d * s).dist(p) - 0.06 * d.norm());
        }
    }
    best
}

/// Looks for sign changes of the distance on a fine grid of the first surface
/// and checks that each lies on a line. This uses nothing of the tracer.
fn covers(a: &NurbsSurface, b: Other, t: &FreeTrace, n: usize, size: f64) -> usize {
    let ((u0, u1), (v0, v1)) = a.domain();
    let us: Vec<f64> = (0..=n).map(|i| u0 + (u1 - u0) * (i as f64 / n as f64)).collect();
    let vs: Vec<f64> = (0..=n).map(|i| v0 + (v1 - v0) * (i as f64 / n as f64)).collect();
    // Signed distance, or none where the closest point is on the border.
    let signed = |u: f64, v: f64| -> Option<f64> {
        let p = a.eval(u, v);
        match b {
            Other::Analytic(s) => Some(s.dist(p)),
            Other::Nurbs(s) => {
                let q = s.project(p, None);
                let r = p - s.eval(q.x, q.y);
                let d = r.norm();
                let n = s.normal(q.x, q.y);
                let h = r.dot(n);
                (h.abs() > 0.999 * d || d < 1e-12 * size).then_some(h)
            }
        }
    };
    let grid: Vec<Option<f64>> = vs
        .iter()
        .flat_map(|&v| us.iter().map(move |&u| (u, v)))
        .map(|(u, v)| signed(u, v))
        .collect();
    let mut seen = 0;
    let mut check =
        |(ua, va): (f64, f64), fa: Option<f64>, (ub, vb): (f64, f64), fb: Option<f64>| {
            let (Some(fa), Some(fb)) = (fa, fb) else { return };
            if (fa > 0.0) == (fb > 0.0) {
                return;
            }
            let at = |s: f64| (ua + (ub - ua) * s, va + (vb - va) * s);
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..40 {
                let m = 0.5 * (lo + hi);
                let (u, v) = at(m);
                match signed(u, v) {
                    Some(f) if (f > 0.0) == (fa > 0.0) => lo = m,
                    Some(_) => hi = m,
                    None => return,
                }
            }
            let (u, v) = at(lo);
            let p = a.eval(u, v);
            // A jump of the closest point also changes the sign.
            if signed(u, v).is_none_or(|f| f.abs() > 1e-8 * size) {
                return;
            }
            seen += 1;
            let d = off_lines(t, p);
            let near = t.crossings.iter().any(|c| c.p.dist(p) < 1e-3 * size);
            assert!(near || d < 2e-6 * size, "missed {p:?} by {d:e}, {} lines", t.lines.len());
        };
    for j in 0..=n {
        for i in 0..=n {
            let k = j * (n + 1) + i;
            if i < n {
                check((us[i], vs[j]), grid[k], (us[i + 1], vs[j]), grid[k + 1]);
            }
            if j < n {
                check((us[i], vs[j]), grid[k], (us[i], vs[j + 1]), grid[k + n + 1]);
            }
        }
    }
    seen
}

fn run(a: &NurbsSurface, b: Other) -> FreeTrace {
    trace(a, b, &everything(), TOL).unwrap()
}

fn closed(t: &FreeTrace) -> usize {
    t.lines.iter().filter(|l| l.closed).count()
}

/// Sums and products of numbers with twice the usual digits.
mod twice {
    pub type Two = [f64; 2];
    fn split(a: f64) -> Two {
        let c = 134217729.0 * a;
        let hi = c - (c - a);
        [hi, a - hi]
    }
    fn add(a: f64, b: f64) -> Two {
        let s = a + b;
        let c = s - a;
        [s, (a - (s - c)) + (b - c)]
    }
    pub fn sum(a: Two, b: Two) -> Two {
        let s = add(a[0], b[0]);
        add(s[0], s[1] + a[1] + b[1])
    }
    pub fn times(a: Two, b: Two) -> Two {
        let p = a[0] * b[0];
        let ([x, y], [z, w]) = (split(a[0]), split(b[0]));
        let e = ((x * z - p) + x * w + y * z) + y * w;
        add(p, e + a[0] * b[1] + a[1] * b[0])
    }
}

/// The bound on rounding errors holds up to the highest degree.
#[test]
fn points_are_no_farther_off_than_the_bound_on_rounding() {
    use twice::{Two, sum, times};
    let mut r = Rng::new(31);
    let mut worst = 0.0f64;
    for p in 1..=crate::geom::nurbs::MAX_DEGREE {
        for rational in [false, true] {
            let q = 1 + (7 * p) % crate::geom::nurbs::MAX_DEGREE;
            let net: Vec<[f64; 4]> = (0..(p + 1) * (q + 1))
                .map(|_| {
                    let w = if rational { r.range(0.1, 10.0) } else { 1.0 };
                    let [x, y, z] = [0, 1, 2].map(|_| r.range(-10.0, 10.0));
                    [x * w, y * w, z * w, w]
                })
                .collect();
            let knots = |n: usize| [vec![0.0; n + 1], vec![1.0; n + 1]].concat();
            let s = NurbsSurface::from_homogeneous(p, q, knots(p), knots(q), net.clone()).unwrap();
            let mut side = super::Side::new(&s, Vec3::ZERO, (s.domain(), 0.0), 0.0, 0.0);
            side.patch(0, 0);
            let bound = super::rounding(&s, 10.0);
            for _ in 0..100 {
                let (u, v) = (r.next(), r.next());
                let got = side.d1(0, u, v).0;
                // De Casteljau, with exact differences for `1 - x`.
                let mix = |c: &mut Vec<[Two; 4]>, x: f64| {
                    let rest = sum([1.0, 0.0], [-x, 0.0]);
                    while c.len() > 1 {
                        for i in 0..c.len() - 1 {
                            let (a, b) = (c[i], c[i + 1]);
                            c[i] = std::array::from_fn(|k| {
                                sum(times(a[k], rest), times(b[k], [x, 0.0]))
                            });
                        }
                        c.pop();
                    }
                    c[0]
                };
                let row = |j: usize| {
                    let own = net[j * (p + 1)..][..p + 1].iter();
                    mix(&mut own.map(|h| h.map(|x| [x, 0.0])).collect(), u)
                };
                let h = mix(&mut (0..=q).map(row).collect(), v);
                let off = [0, 1, 2].map(|k: usize| {
                    sum(h[k], times(h[3], [-[got.x, got.y, got.z][k], 0.0]))[0] / h[3][0]
                });
                worst = worst.max(vec3(off[0], off[1], off[2]).norm() / bound);
            }
        }
    }
    println!("at most {worst} of the bound");
    assert!(worst < 1.0, "{worst} times the bound");
}

#[test]
fn a_plane_cuts_a_wavy_sheet() {
    for seed in 0..40 {
        let mut r = Rng::new(seed);
        let a = r.wavy(3, 3, 8, 8, 0.3);
        let b = Surface::plane(vec3(0.0, 0.0, r.range(-0.1, 0.1)), r.dir());
        let t = run(&a, Other::Analytic(&b));
        sound(&a, Other::Analytic(&b), &t, 1.0);
        covers(&a, Other::Analytic(&b), &t, 80, 1.0);
    }
}

fn analytic(r: &mut Rng, kind: usize) -> Surface {
    let o = r.dir() * r.range(0.0, 0.8);
    let f = Frame::from_z(o, r.dir());
    match kind {
        0 => Surface::Plane(f),
        1 => Surface::Cylinder { f, r: r.range(0.1, 1.2) },
        2 => Surface::cone(f, r.range(0.1, 0.8), r.range(0.1, 1.2)),
        3 => Surface::Sphere { f, r: r.range(0.1, 1.2) },
        _ => {
            let major = r.range(0.3, 1.0);
            Surface::Torus { f, major, minor: major * r.range(0.1, 0.8) }
        }
    }
}

fn wavy_against_analytic(kind: usize, seeds: std::ops::Range<u64>) -> usize {
    let mut seen = 0;
    for seed in seeds {
        let mut r = Rng::new(1000 * kind as u64 + seed);
        let (p, q) = (2 + (seed % 4) as usize, 2 + (seed % 3) as usize);
        let (nu, nv) = (p + 1 + (seed % 7) as usize, q + 1 + (seed % 5) as usize);
        let a = r.wavy(p, q, nu, nv, 0.4);
        let b = analytic(&mut r, kind);
        let size: f64 = [1.0, 1e-3, 1e4, 30.0][seed as usize % 4];
        let off = [0.0, 0.0, 1e3, 1e5][(seed / 4) as usize % 4] * size.min(10.0);
        let m = r.motion(size, off);
        let (a, b) = (a.transformed(&m), b.transformed(&m).0);
        let t = match trace(&a, Other::Analytic(&b), &everything(), TOL.min(1e-5 * size)) {
            Ok(t) => t,
            Err(e) => panic!("seed {seed}: {e:?}"),
        };
        println!("kind {kind} seed {seed}: {} lines", t.lines.len());
        sound(&a, Other::Analytic(&b), &t, size);
        seen += covers(&a, Other::Analytic(&b), &t, 60, size);
    }
    seen
}

#[test]
fn wavy_sheets_against_planes() {
    assert!(wavy_against_analytic(0, 0..60) > 1000);
}
#[test]
fn wavy_sheets_against_cylinders() {
    assert!(wavy_against_analytic(1, 0..60) > 1000);
}
#[test]
fn wavy_sheets_against_cones() {
    assert!(wavy_against_analytic(2, 0..60) > 1000);
}
#[test]
fn wavy_sheets_against_spheres() {
    assert!(wavy_against_analytic(3, 0..60) > 1000);
}
#[test]
fn wavy_sheets_against_tori() {
    assert!(wavy_against_analytic(4, 0..60) > 1000);
}

fn wavy_against_wavy(seeds: std::ops::Range<u64>) -> usize {
    let mut seen = 0;
    for seed in seeds {
        let mut r = Rng::new(77_000 + seed);
        let (p, q) = (2 + (seed % 3) as usize, 1 + (seed % 4) as usize);
        let a = r.wavy(3, p, 7, p + 1 + (seed % 5) as usize, 0.4);
        let b = r.wavy(q, 3, q + 1 + (seed % 6) as usize, 6, 0.4);
        // Some cross at a large angle and some lie nearly on each other.
        let tilt = Transform::rotate(Vec3::ZERO, r.dir(), [0.1, 0.5, 1.5, 3.0][seed as usize % 4]);
        let b = b.transformed(&tilt);
        let size: f64 = [1.0, 1e-3, 1e4, 30.0][seed as usize % 4];
        let off = [0.0, 1e3, 0.0, 1e5][(seed / 4) as usize % 4] * size.min(10.0);
        let m = r.motion(size, off);
        let (a, b) = (a.transformed(&m), b.transformed(&m));
        let t = match trace(&a, Other::Nurbs(&b), &everything(), TOL.min(1e-5 * size)) {
            Ok(t) => t,
            Err(e) => panic!("seed {seed}: {e:?}"),
        };
        println!("seed {seed}: {} lines", t.lines.len());
        sound(&a, Other::Nurbs(&b), &t, size);
        seen += covers(&a, Other::Nurbs(&b), &t, 40, size);
    }
    seen
}

#[test]
fn wavy_sheets_against_each_other_0() {
    assert!(wavy_against_wavy(0..12) > 100);
}
#[test]
fn wavy_sheets_against_each_other_1() {
    assert!(wavy_against_wavy(12..24) > 100);
}
#[test]
fn wavy_sheets_against_each_other_2() {
    assert!(wavy_against_wavy(24..36) > 100);
}
#[test]
fn wavy_sheets_against_each_other_3() {
    assert!(wavy_against_wavy(36..48) > 100);
}

#[test]
#[ignore = "takes long; run with --ignored"]
fn very_many_wavy_sheets() {
    std::thread::scope(|s| {
        for kind in 0..5 {
            s.spawn(move || wavy_against_analytic(kind, 60..1000));
        }
        s.spawn(|| wavy_against_wavy(48..400));
    });
}

#[test]
fn flat_ripples_have_the_same_branches_as_high_ones() {
    for seed in 0..12 {
        let mut r = Rng::new(500 + seed);
        let a = r.wavy(3, 3, 9, 9, 0.3);
        let b = r.wavy(3, 3, 9, 9, 0.3);
        let flat = |s: &NurbsSurface, k: f64| {
            let points = s.control_points().iter().map(|h| [h[0], h[1], h[2] * k, h[3]]).collect();
            let (p, q) = s.degrees();
            let (u, v) = s.knots();
            NurbsSurface::from_homogeneous(p, q, u.to_vec(), v.to_vec(), points).unwrap()
        };
        let plane = Surface::plane(Vec3::ZERO, Vec3::Z);
        let count = |t: &FreeTrace| (t.lines.len(), closed(t), t.crossings.len());
        let (one, two) = (flat(&a, 1.0), flat(&b, 1.0));
        let high = count(&run(&one, Other::Analytic(&plane)));
        let both = count(&run(&one, Other::Nurbs(&two)));
        for k in [1e-1, 1e-2, 1e-3, 1e-4] {
            let (a, b) = (flat(&a, k), flat(&b, k));
            for (o, want) in [(Other::Analytic(&plane), high), (Other::Nurbs(&b), both)] {
                // With a tolerance as flat as the ripples nothing changes.
                let t = trace(&a, o, &everything(), TOL * k).unwrap();
                assert_eq!(count(&t), want, "seed {seed}, {k}");
                // With the usual one, places within it may count as crossings,
                // and a loop that is less deep does not count. Both cannot be
                // when the branches are the same on both sides of it.
                let t = run(&a, o);
                sound(&a, o, &t, 1.0);
                let same = [-1.1 * TOL, 1.1 * TOL].into_iter().all(|z| {
                    let moved = a.transformed(&Transform::translate(Vec3::Z * z));
                    count(&run(&moved, o)) == want
                });
                let good = count(&t) == want || !same || !t.crossings.is_empty();
                assert!(good, "seed {seed}, {k}: {:?} {want:?}", count(&t));
            }
        }
    }
}

/// An analytic surface and an exact NURBS copy of the part near the origin.
fn twin(kind: usize, f: Frame, r: f64, s: f64) -> (Surface, NurbsSurface) {
    let turn = (0.0, TAU);
    match kind {
        0 => (
            Surface::Plane(f),
            NurbsSurface::plane_patch(&f, (-20.0, 20.0), (-20.0, 20.0)).unwrap(),
        ),
        1 => (
            Surface::Cylinder { f, r },
            NurbsSurface::cylinder_patch(&f, r, turn, (-20.0, 20.0)).unwrap(),
        ),
        2 => {
            // From the apex on.
            let (sn, cs) = sin_cos(s);
            let v0 = -r * cs / sn;
            (Surface::cone(f, r, s), NurbsSurface::cone_patch(&f, r, s, turn, (v0, 20.0)).unwrap())
        }
        3 => (
            Surface::Sphere { f, r },
            NurbsSurface::sphere_patch(&f, r, turn, (-HALF_PI, HALF_PI)).unwrap(),
        ),
        _ => (
            Surface::Torus { f, major: r, minor: s },
            NurbsSurface::torus_patch(&f, r, s, turn, (-PI, PI)).unwrap(),
        ),
    }
}

/// Compares with the analytic pair: the same number of closed curves and
/// crossings, for `a` as a NURBS surface and for both.
fn same_as_analytic(
    a: (Surface, NurbsSurface),
    b: (Surface, NurbsSurface),
    lines: usize,
    crossings: usize,
) {
    let region = Aabb { min: Vec3::splat(-15.0), max: Vec3::splat(15.0) };
    let SurfacePair::Meets { curves, singular } = intersect_surfaces(&a.0, &b.0, &region, TOL)
    else {
        panic!("coincident")
    };
    assert_eq!((curves.len(), singular.len()), (lines, crossings), "analytic {:?} {:?}", a.0, b.0);
    let tries = [
        (&a.1, Other::Analytic(&b.0)),
        (&b.1, Other::Analytic(&a.0)),
        (&a.1, Other::Nurbs(&b.1)),
        (&b.1, Other::Nurbs(&a.1)),
    ];
    for (n, (s, o)) in tries.into_iter().enumerate() {
        let t = match trace(s, o, &region, TOL) {
            Ok(t) => t,
            Err(e) => panic!("try {n}: {e:?} {:?} {:?}", a.0, b.0),
        };
        sound(s, o, &t, 10.0);
        let got = (t.lines.len(), t.crossings.len());
        assert_eq!(got, (lines, crossings), "try {n}: {:?} {:?}", a.0, b.0);
        // Points of the analytic curves lie on the lines.
        for c in &curves {
            for i in 0..50 {
                let p = c.curve.eval(c.t0 + (c.t1 - c.t0) * (i as f64 + 0.5) / 50.0);
                if region.contains(p) {
                    let d = off_lines(&t, p);
                    assert!(d < 1e-6, "try {n}: missed {p:?} by {d}");
                }
            }
        }
        // And points of the lines on the analytic surfaces.
        for l in &t.lines {
            for p in &l.points {
                assert!(a.0.dist(*p).abs().max(b.0.dist(*p).abs()) < 2.0 * TOL);
            }
        }
    }
}

fn at(o: Vec3, z: Vec3) -> Frame {
    Frame::from_z(o, z)
}

#[test]
fn copies_of_quadrics_cut_by_planes() {
    let cyl = || twin(1, at(Vec3::ZERO, Vec3::Z), 2.0, 0.0);
    let ball = || twin(3, at(vec3(1.0, 0.0, 0.0), Vec3::Z), 3.0, 0.0);
    let plane = |o: Vec3, n: Vec3| twin(0, at(o, n), 0.0, 0.0);
    same_as_analytic(plane(Vec3::ZERO, Vec3::Z), cyl(), 1, 0);
    same_as_analytic(plane(vec3(1.0, 0.0, 0.0), Vec3::X), cyl(), 2, 0);
    same_as_analytic(plane(vec3(0.0, 0.0, 0.0), Vec3::X), cyl(), 2, 0);
    same_as_analytic(plane(Vec3::ZERO, vec3(1.0, 0.3, 1.0)), cyl(), 1, 0);
    same_as_analytic(plane(vec3(0.0, 0.0, 1.0), vec3(1.0, 1.0, 1.0)), ball(), 1, 0);
    // Through both poles, along the seam, and along the equator.
    same_as_analytic(plane(vec3(1.0, 0.0, 0.0), vec3(0.3, 1.0, 0.0)), ball(), 1, 0);
    same_as_analytic(plane(vec3(1.0, 0.0, 0.0), Vec3::Y), ball(), 1, 0);
    same_as_analytic(plane(vec3(1.0, 0.0, 0.0), Vec3::X), ball(), 1, 0);
    same_as_analytic(plane(vec3(1.0, 0.0, 0.0), Vec3::Z), ball(), 1, 0);
}

#[test]
fn copies_of_cones_cut_by_planes() {
    let cone = || twin(2, at(vec3(0.0, 0.0, -5.0), Vec3::Z), 1.0, 0.5);
    let plane = |o: Vec3, n: Vec3| twin(0, at(o, n), 0.0, 0.0);
    same_as_analytic(plane(Vec3::ZERO, Vec3::Z), cone(), 1, 0);
    same_as_analytic(plane(Vec3::ZERO, vec3(0.3, 0.0, 1.0)), cone(), 1, 0);
    same_as_analytic(plane(vec3(1.0, 0.0, 0.0), vec3(1.0, 0.1, 0.1)), cone(), 1, 0);
}

#[test]
fn copies_of_tori_cut_by_planes() {
    let tor = || twin(4, at(Vec3::ZERO, Vec3::Z), 5.0, 1.0);
    let plane = |o: Vec3, n: Vec3| twin(0, at(o, n), 0.0, 0.0);
    same_as_analytic(plane(vec3(0.0, 0.0, 0.5), Vec3::Z), tor(), 2, 0);
    same_as_analytic(plane(Vec3::ZERO, Vec3::Z), tor(), 2, 0);
    same_as_analytic(plane(Vec3::ZERO, Vec3::X), tor(), 2, 0);
    same_as_analytic(plane(vec3(4.5, 0.0, 0.0), Vec3::X), tor(), 1, 0);
    same_as_analytic(plane(vec3(3.0, 0.0, 0.0), Vec3::X), tor(), 2, 0);
    // A figure of eight, and two circles that cross twice.
    same_as_analytic(plane(vec3(4.0, 0.0, 0.0), Vec3::X), tor(), 2, 1);
    let s = 1.0 / 5.0;
    let n = vec3(-s, 0.0, (1.0f64 - s * s).sqrt());
    same_as_analytic(plane(Vec3::ZERO, n), tor(), 4, 2);
}

#[test]
fn copies_of_crossed_cylinders() {
    let a = || twin(1, at(Vec3::ZERO, Vec3::Z), 2.0, 0.0);
    let other = |o: Vec3, z: Vec3, r: f64| twin(1, at(o, z), r, 0.0);
    same_as_analytic(a(), other(Vec3::ZERO, vec3(1.0, 0.2, 0.4), 1.0), 2, 0);
    same_as_analytic(a(), other(vec3(0.0, 2.0, 0.0), Vec3::X, 1.0), 1, 0);
    same_as_analytic(a(), other(vec3(0.0, 1.0, 0.0), Vec3::X, 1.0), 2, 1);
    same_as_analytic(a(), other(vec3(0.0, 3.0, 0.0), Vec3::X, 1.0), 0, 0);
}

#[test]
fn copies_of_balls_and_tori() {
    let t = || twin(4, at(Vec3::ZERO, Vec3::Z), 5.0, 1.5);
    let ball = |o: Vec3, r: f64| twin(3, at(o, Vec3::Z), r, 0.0);
    same_as_analytic(ball(Vec3::ZERO, 3.0), ball(vec3(1.0, 2.0, 3.0), 2.0), 1, 0);
    same_as_analytic(ball(Vec3::ZERO, 3.0), ball(vec3(0.0, 0.0, 3.0), 2.0), 1, 0);
    // Inside the tube, and just through its wall.
    same_as_analytic(t(), ball(vec3(5.0, 1.0, 0.3), 1.0), 0, 0);
    same_as_analytic(t(), ball(vec3(5.0, 1.0, 0.3), 1.2), 1, 0);
    let cyl = |o: Vec3, z: Vec3, r: f64| twin(1, at(o, z), r, 0.0);
    // One tiny loop, or none.
    same_as_analytic(t(), cyl(vec3(0.0, 7.5 - 1e-4, 0.0), Vec3::X, 1.0), 1, 0);
    same_as_analytic(t(), cyl(vec3(0.0, 7.5 + 1e-4, 0.0), Vec3::X, 1.0), 0, 0);
}

fn dome(height: f64) -> NurbsSurface {
    let mut pts = Vec::new();
    for j in 0..4 {
        for i in 0..4 {
            let inner = (1..3).contains(&i) && (1..3).contains(&j);
            pts.push(vec3(
                i as f64 / 1.5 - 1.0,
                j as f64 / 1.5 - 1.0,
                if inner { height } else { 0.0 },
            ));
        }
    }
    let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    NurbsSurface::new(3, 3, k.clone(), k, pts, None).unwrap()
}

#[test]
fn a_bump_that_barely_pokes_through_leaves_a_tiny_loop() {
    let a = dome(1.0);
    let top = a.eval(0.5, 0.5).z;
    for d in [1e-2, 1e-3, 1e-4, 1e-5, 1e-6, 3e-7] {
        for turn in [0.0, 0.3] {
            let n = Transform::rotate(Vec3::ZERO, Vec3::Z, turn);
            let level = |z: f64| Frame {
                o: vec3(0.01, 0.02, z),
                x: n.dir(Vec3::X),
                y: n.dir(Vec3::Y),
                z: Vec3::Z,
            };
            let flat =
                |z: f64| NurbsSurface::plane_patch(&level(z), (-2.0, 2.0), (-2.0, 2.0)).unwrap();
            let (low, high) = (flat(top - d), flat(top + d));
            let t = run(&a, Other::Analytic(&Surface::Plane(level(top - d))));
            assert_eq!((t.lines.len(), closed(&t)), (1, 1), "{d}");
            let t = run(&a, Other::Nurbs(&low));
            assert_eq!((t.lines.len(), closed(&t)), (1, 1), "{d}");
            sound(&a, Other::Nurbs(&low), &t, 1.0);
            let t = run(&low, Other::Nurbs(&a));
            assert_eq!((t.lines.len(), closed(&t)), (1, 1), "{d}");
            assert_eq!(run(&a, Other::Nurbs(&high)).lines.len(), 0);
            assert_eq!(run(&a, Other::Analytic(&Surface::Plane(level(top + d)))).lines.len(), 0);
        }
    }
    // Touching from below is left out.
    let level = Surface::plane(vec3(0.0, 0.0, top), Vec3::Z);
    let t = run(&a, Other::Analytic(&level));
    assert_eq!((t.lines.len(), t.crossings.len()), (0, 0));
}

/// `z = (x^2 - y^2) / 2` over the square [-1, 1]^2.
fn saddle() -> NurbsSurface {
    let c = [-1.0, 0.0, 1.0];
    let s = [1.0, -1.0, 1.0];
    let pts = (0..9).map(|k| vec3(c[k % 3], c[k / 3], 0.5 * (s[k % 3] - s[k / 3]))).collect();
    let k = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    NurbsSurface::new(2, 2, k.clone(), k, pts, None).unwrap()
}

#[test]
fn branches_cross_at_a_saddle() {
    let a = saddle();
    for turn in [0.0, 0.4] {
        let f = |z: f64| {
            let n = Transform::rotate(Vec3::ZERO, Vec3::Z, turn);
            Frame { o: vec3(0.0, 0.0, z), x: n.dir(Vec3::X), y: n.dir(Vec3::Y), z: Vec3::Z }
        };
        for (z, lines, crossings) in
            [(0.0, 4, 1), (5e-8, 4, 1), (3e-7, 2, 0), (-3e-7, 2, 0), (1e-3, 2, 0), (0.2, 2, 0)]
        {
            let flat = NurbsSurface::plane_patch(&f(z), (-2.0, 2.0), (-2.0, 2.0)).unwrap();
            let plane = Surface::Plane(f(z));
            for (s, o) in [
                (&a, Other::Analytic(&plane)),
                (&a, Other::Nurbs(&flat)),
                (&flat, Other::Nurbs(&a)),
            ] {
                let t = run(s, o);
                assert_eq!((t.lines.len(), t.crossings.len()), (lines, crossings), "{z}");
                sound(s, o, &t, 1.0);
                for c in &t.crossings {
                    assert!(c.p.norm() < 1e-6, "{c:?}");
                    for l in &t.lines {
                        assert!(l.points[0] == c.p || l.points[l.points.len() - 1] == c.p);
                    }
                }
            }
        }
    }
}

#[test]
fn contact_along_a_curve_is_left_out_and_over_an_area_is_an_error() {
    let along = |a: &NurbsSurface, b: Other| {
        let got = trace(a, b, &everything(), TOL).unwrap();
        assert!(got.lines.is_empty() && got.crossings.is_empty(), "{got:?}");
    };
    let area = |a: &NurbsSurface, b: Other| {
        let got = trace(a, b, &everything(), TOL);
        assert!(matches!(got, Err(FreeError::Overlap(_))), "{got:?}");
    };
    let (c, cyl) = twin(1, at(Vec3::ZERO, Vec3::Z), 2.0, 0.0);
    let (p, plane) = twin(0, at(vec3(2.0, 0.0, 0.0), Vec3::X), 0.0, 0.0);
    along(&cyl, Other::Analytic(&p));
    along(&cyl, Other::Nurbs(&plane));
    along(&plane, Other::Analytic(&c));
    along(&plane, Other::Nurbs(&cyl));
    // Both of its poles are away from the circle.
    let (b, ball) = twin(3, at(Vec3::ZERO, vec3(1.0, 0.2, 0.7)), 2.0, 0.0);
    along(&cyl, Other::Analytic(&b));
    along(&cyl, Other::Nurbs(&ball));
    along(&ball, Other::Nurbs(&cyl));
    let mut r = Rng::new(5);
    let w = r.wavy(3, 3, 8, 8, 0.3);
    area(&w, Other::Nurbs(&w));
    area(&w, Other::Nurbs(&w.swapped()));
    area(&cyl, Other::Analytic(&c));
    area(&cyl, Other::Nurbs(&twin(1, at(vec3(0.0, 0.0, 1.0), -Vec3::Z), 2.0, 0.0).1));
    // Two parts of one surface, with a common area and with a common edge.
    let ((u0, u1), v) = w.domain();
    let part = |a: f64, b: f64| w.trimmed((u0 + (u1 - u0) * a, u0 + (u1 - u0) * b), v).unwrap();
    area(&part(0.0, 0.6), Other::Nurbs(&part(0.4, 1.0)));
    along(&part(0.0, 0.5), Other::Nurbs(&part(0.5, 1.0)));
    assert!(run(&part(0.0, 0.4), Other::Nurbs(&part(0.6, 1.0))).lines.is_empty());
}

#[test]
fn surfaces_that_share_an_edge_at_an_angle_meet_in_it() {
    let f = |x: Vec3, y: Vec3| Frame { o: Vec3::ZERO, x, y, z: x.cross(y) };
    let a = NurbsSurface::plane_patch(&f(Vec3::X, Vec3::Y), (0.0, 1.0), (0.0, 1.0)).unwrap();
    for z in [vec3(0.0, 0.0, 1.0), vec3(-0.6, 0.0, 0.8), vec3(0.6, 0.0, 0.8)] {
        let b = NurbsSurface::plane_patch(&f(z, Vec3::Y), (0.0, 1.0), (0.0, 1.0)).unwrap();
        let t = run(&a, Other::Nurbs(&b));
        assert_eq!(t.lines.len(), 1, "{z:?}");
        let l = &t.lines[0];
        let len: f64 = l.points.windows(2).map(|w| w[0].dist(w[1])).sum();
        assert!((len - 1.0).abs() < 1e-9 && l.points.iter().all(|p| p.x.abs() + p.z.abs() < 1e-9));
        sound(&a, Other::Nurbs(&b), &t, 1.0);
    }
}

#[test]
fn a_small_region_gives_only_what_is_near_it() {
    let mut r = Rng::new(9);
    let a = r.wavy(3, 3, 12, 12, 0.2);
    let b = Surface::plane(Vec3::ZERO, Vec3::Z);
    let all = run(&a, Other::Analytic(&b));
    assert!(all.lines.len() > 2);
    for l in &all.lines {
        let p = l.points[l.points.len() / 2];
        let region = Aabb { min: p, max: p }.grow(0.02);
        let t = trace(&a, Other::Analytic(&b), &region, TOL).unwrap();
        assert!(!t.lines.is_empty() && off_lines(&t, p) < 1e-9);
        for q in t.lines.iter().flat_map(|l| &l.points) {
            assert!(q.dist(p) < 0.5);
        }
    }
    let far = Aabb { min: Vec3::splat(3.0), max: Vec3::splat(4.0) };
    assert!(trace(&a, Other::Analytic(&b), &far, TOL).unwrap().lines.is_empty());
}

#[test]
fn surfaces_that_touch_at_a_pole() {
    let ball = twin(3, at(Vec3::ZERO, Vec3::Z), 2.0, 0.0);
    for (d, lines) in [(0.0, 0), (1e-4, 0), (-1e-4, 1), (-1e-2, 1)] {
        let f = at(vec3(0.3, 0.2, 2.0 + d), vec3(0.0, 0.0, 1.0));
        same_as_analytic(ball.clone(), twin(0, f, 0.0, 0.0), lines, 0);
        // The poles of both balls on each other.
        let top = twin(3, at(vec3(0.0, 0.0, 3.0 + d), Vec3::Z), 1.0, 0.0);
        same_as_analytic(ball.clone(), top, lines, 0);
        // A ball in a trough, touching it with its pole. It is smaller.
        let trough = twin(1, at(vec3(0.0, 0.0, -1.0 + d), Vec3::X), 3.0, 0.0);
        same_as_analytic(ball.clone(), trough, if lines > 0 { 1 } else { 0 }, 0);
    }
}

#[test]
fn a_plane_through_the_tip_of_a_nurbs_cone() {
    let (_, cone) = twin(2, at(vec3(0.0, 0.0, -5.0), Vec3::Z), 1.0, 0.5);
    let (sn, cs) = sin_cos(0.5);
    let tip = vec3(0.0, 0.0, -5.0 - cs / sn);
    let region = Aabb { min: Vec3::splat(-15.0), max: Vec3::splat(15.0) };
    for (n, reaches) in [(vec3(1.0, 0.2, 0.1), true), (vec3(0.1, 0.2, 1.0), false)] {
        let (plane, sheet) = twin(0, at(tip, n), 0.0, 0.0);
        for o in [Other::Analytic(&plane), Other::Nurbs(&sheet)] {
            let t = trace(&cone, o, &region, TOL).unwrap();
            sound(&cone, o, &t, 10.0);
            if !reaches {
                assert!(t.lines.is_empty(), "{}", t.lines.len());
                continue;
            }
            // Two straight lines that end in the tip.
            assert_eq!(t.lines.len(), 2);
            for l in &t.lines {
                let ends = [l.points[0], l.points[l.points.len() - 1]];
                assert!(ends.iter().any(|p| p.dist(tip) < TOL), "{ends:?}");
            }
        }
    }
}

#[test]
fn a_plane_through_the_tip_of_a_cone() {
    let cone = Surface::cone(at(vec3(0.1, 0.2, -1.0), Vec3::Z), 1.0, 0.5);
    let tip = cone.apex().unwrap();
    let f = Frame { o: tip, x: Vec3::Y, y: Vec3::Z, z: Vec3::X };
    let a = NurbsSurface::plane_patch(&f, (-3.0, 3.1), (-3.0, 3.2)).unwrap();
    let t = run(&a, Other::Analytic(&cone));
    assert_eq!((t.lines.len(), t.crossings.len()), (2, 1));
    sound(&a, Other::Analytic(&cone), &t, 1.0);
}

#[test]
fn lines_are_cut_at_the_creases_of_a_surface() {
    // A roof with a sharp ridge along y.
    let pts = vec![
        vec3(-1.0, -1.0, 0.0),
        vec3(0.0, -1.0, 1.0),
        vec3(1.0, -1.0, 0.0),
        vec3(-1.0, 1.0, 0.0),
        vec3(0.0, 1.0, 1.0),
        vec3(1.0, 1.0, 0.0),
    ];
    let a =
        NurbsSurface::new(1, 1, vec![0.0, 0.0, 1.0, 2.0, 2.0], vec![0.0, 0.0, 1.0, 1.0], pts, None)
            .unwrap();
    let b = Surface::plane(vec3(0.0, 0.1, 0.5), vec3(0.2, 1.0, 0.1));
    let t = run(&a, Other::Analytic(&b));
    assert_eq!(t.lines.len(), 2);
    sound(&a, Other::Analytic(&b), &t, 1.0);
}

#[test]
fn the_same_bits_every_time() {
    let mut r = Rng::new(3);
    let (a, b) = (r.wavy(3, 3, 9, 9, 0.3), r.wavy(3, 3, 9, 9, 0.3));
    let bits = |t: &FreeTrace| -> Vec<u64> {
        let p = t.lines.iter().flat_map(|l| &l.points);
        p.flat_map(|p| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()]).collect()
    };
    let first = bits(&run(&a, Other::Nurbs(&b)));
    assert!(!first.is_empty());
    let again: Vec<_> = std::thread::scope(|s| {
        [0, 1]
            .map(|_| s.spawn(|| bits(&run(&a, Other::Nurbs(&b)))))
            .map(|h| h.join().unwrap())
            .into()
    });
    assert!(again.iter().all(|x| *x == first));
}
