//! Profiles along free-form paths.

use super::super::bern::{Poly, mul, plus, raised};
use super::super::motion::{Law, Progress, Stretch};
use super::*;
use crate::geom::Surface;
use crate::geom::nurbs::{NurbsCurve, Spacing};

/// Points of a path that turns in space.
fn waves() -> Vec<Point> {
    vec![
        vec3(-6.0, 0.4, 0.2),
        vec3(-2.5, 1.0, -0.6),
        vec3(0.5, -0.8, 0.3),
        vec3(3.5, 0.6, 1.5),
        vec3(6.0, 3.5, 1.0),
    ]
}

fn through(points: &[Point]) -> Path {
    let mut path = Path::start(points[0]);
    path.spline_to(&points[1..]);
    path
}

fn curve(points: &[Point]) -> NurbsCurve {
    NurbsCurve::interpolate(points, 3, Spacing::Chord, (None, None)).unwrap()
}

/// A frame that goes along a curve, by many small steps of the equation that it
/// has to follow. `each` gets the parameter, the length so far, the tangent, the
/// first axis and the curvature.
fn follow(
    c: &NurbsCurve,
    x: Vec3,
    turning: Turning,
    twist: f64,
    mut each: impl FnMut(f64, f64, Vec3, Vec3, Vec3),
) -> Progress {
    let at = |t: f64| {
        let (_, d, dd) = c.d2(t);
        let (v, u) = (d.norm(), d.unit());
        (u, (dd - u * u.dot(dd)) / v, v)
    };
    let slope = |t: f64, x: Vec3| {
        let (u, du, v) = at(t);
        let spin = match turning {
            Turning::Least => twist * v,
            Turning::Upright(up) => {
                let side = up.cross(u);
                up.cross(du).dot(u.cross(side)) / side.norm2()
            }
            Turning::Fixed => unreachable!(),
        };
        (u * -x.dot(du) + u.cross(x) * spin, v)
    };
    let breaks = c.breaks();
    let (mut x, mut l) = (x, 0.0);
    for w in breaks.windows(2) {
        let n = 4000;
        let h = (w[1] - w[0]) / n as f64;
        for i in 0..n {
            // Stay inside of the piece, whose ends belong to two.
            let t = |k: f64| (w[0] + h * (i as f64 + k)).clamp(w[0] + 1e-12, w[1] - 1e-12);
            let (u, du, v) = at(t(0.0));
            each(t(0.0), l, u, x, du / v);
            let (a, p) = slope(t(0.0), x);
            let (b, q) = slope(t(0.5), x + a * (0.5 * h));
            let (e, _) = slope(t(0.5), x + b * (0.5 * h));
            let (d, r) = slope(t(1.0), x + e * h);
            x += (a + b * 2.0 + e * 2.0 + d) * (h / 6.0);
            l += (p + 4.0 * q + r) * h / 6.0;
        }
    }
    let (t, ..) = at(c.domain().1 - 1e-12);
    Progress { length: l, t, x }
}

/// Volume of a sweep of a profile with this area and centroid, whose size grows
/// from one to `scale`.
fn swept(
    c: &NurbsCurve,
    f: &Frame,
    (area, mid): (f64, Vec2),
    turning: Turning,
    twist: f64,
    scale: f64,
) -> f64 {
    let long = follow(c, f.x, Turning::Least, 0.0, |_, _, _, _, _| {}).length;
    let mut all: Vec<(f64, f64)> = Vec::new();
    follow(c, f.x, turning, twist / long, |_, l, t, x, bend| {
        let s = 1.0 + (scale - 1.0) * l / long;
        let mid = (x * mid.x + t.cross(x) * mid.y) * s;
        all.push((l, s * s * area * (1.0 - mid.dot(bend))));
    });
    // Trapezoids are good to about 1e-8 with steps this small.
    let last = (long, 2.0 * all[all.len() - 1].1 - all[all.len() - 2].1);
    all.push(last);
    all.windows(2).map(|w| 0.5 * (w[0].1 + w[1].1) * (w[1].0 - w[0].0)).sum()
}

#[track_caller]
fn about(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() <= 2e-7 * want.abs(), "{what}: got {got}, want {want}");
}

#[test]
fn motions_keep_to_their_law() {
    let c = curve(&waves());
    let arc = NurbsCurve::arc(&tilted(), 3.0, 0.0, 4.0).unwrap();
    let up = vec3(0.1, -0.2, 1.0);
    for (c, turning, twist, grow, tol) in [
        (&c, Turning::Least, 0.0, 0.0, 1e-8),
        (&c, Turning::Least, 0.7, 0.0, 1e-8),
        (&c, Turning::Least, -0.2, 0.05, 1e-5),
        (&c, Turning::Upright(up), 0.0, 0.0, 1e-8),
        (&c, Turning::Upright(up), 0.0, -0.03, 1e-10),
        (&arc, Turning::Least, 0.0, 0.0, 1e-8),
        (&arc, Turning::Least, 0.4, 0.02, 1e-9),
        (&arc, Turning::Upright(up), 0.0, 0.02, 1e-9),
    ] {
        let law = Law { turning, twist, grow, reach: 2.0, tol, far: 10.0 };
        let t0 = c.domain().0;
        let t = c.d1(t0).1.unit();
        let start = Progress { length: 0.0, t, x: t.any_perp() };
        let (mut at, mut all) = (start, Vec::<Stretch>::new());
        for s in c.spans() {
            law.follow(s.points, s.t1 - s.t0, &mut at, &mut all).unwrap();
        }
        let mut ends = vec![t0];
        all.iter().for_each(|s| ends.push(ends[ends.len() - 1] + s.long));
        let (mut worst, mut k) = (0.0f64, 0);
        let end = follow(c, start.x, turning, twist, |t, l, u, x, _| {
            while k + 1 < all.len() && t > ends[k + 1] {
                k += 1;
            }
            let s = &all[k];
            let f = (t - ends[k]) / s.long;
            let size = 1.0 + grow * l;
            let off = s.o.at(f).dist(c.eval(t))
                + 2.0 * (s.a.at(f) - x * size).norm()
                + 2.0 * (s.b.at(f) - u.cross(x) * size).norm();
            worst = worst.max(off);
        });
        assert!(worst <= 2.0 * tol + 2e-11, "{turning:?} {twist} {grow}: {worst:e} for {tol:e}");
        assert!((end.length - at.length).abs() < 1e-10, "length");
        assert!((end.x - at.x).norm() < 1e-10, "end");
        // The bound is of use only if it is not far too large.
        assert!(all.len() < 80, "{} pieces for {tol:e}", all.len());
    }
}

/// A random curve of degree four on a sphere about the origin of `f`: a curve of
/// degree two in a plane, seen from the pole of the sphere. None if its weights are
/// not positive.
fn on_a_sphere(rng: &mut Rng, f: Frame, r: f64) -> Option<NurbsCurve> {
    let mut any = || -> Poly { (0..3).map(|_| 3.0 * rng.unit() - 1.5).collect() };
    let (x, y) = (any(), any());
    let square = plus(&mul(&x, &x), 1.0, &mul(&y, &y));
    let (x, y) = (raised(&x, 4), raised(&y, 4));
    let at = |i: usize| {
        let w = square[i] + 1.0;
        let p = f.o * w + f.dir_to_world(vec3(2.0 * x[i], 2.0 * y[i], square[i] - 1.0)) * r;
        [p.x, p.y, p.z, w]
    };
    let knots = [[0.0; 5], [1.0; 5]].concat();
    NurbsCurve::from_homogeneous(4, knots, (0..5).map(at).collect()).ok()
}

/// Along a curve on a sphere the direction from the centre is square to the path,
/// and it does not turn about it. So the last section of a bar is known exactly.
/// Volumes and areas cannot see a section that has turned.
#[test]
fn bars_along_curves_on_a_sphere_arrive_without_a_turn() {
    let mut rng = Rng::new(31);
    let (f, r) = (tilted(), 10.0);
    for tolerance in [1e-9, 1e-5] {
        let (mut made, mut worst) = (0, 0.0f64);
        for _ in 0..200 {
            let Some(c) = on_a_sphere(&mut rng, f, r) else { continue };
            let path = Path::along(&c);
            let g = path.start_frame();
            let h = 0.05 + 0.5 * rng.unit();
            let p = Profile::on(g).rectangle((-h, -h), (h, h)).build().unwrap();
            let Ok(b) = pipe_with(&p, &path, &PipeOptions { tolerance, ..Default::default() })
            else {
                continue;
            };
            made += 1;
            // The place, the direction from the centre and the one square to both.
            let at = |t: f64| {
                let (p, d) = c.d1(t);
                let out = (p - f.o).unit();
                (p, out, d.unit().cross(out))
            };
            let ((p, u, v), (q, x, y)) = (at(0.0), at(1.0));
            for (i, j) in [(-h, -h), (h, -h), (h, h), (-h, h)] {
                let e = g.o + g.x * i + g.y * j - p;
                let want = q + x * e.dot(u) + y * e.dot(v);
                let off = b.vertices().map(|v| v.1.p.dist(want)).fold(f64::INFINITY, f64::min);
                worst = worst.max(off);
            }
        }
        println!("{tolerance}: {made} bars, off by {worst:.1e} at most");
        assert!(made >= 60, "only {made} bars were made");
        assert!(worst < 1e-12, "off by {worst:.1e} with a tolerance of {tolerance}");
    }
}

#[test]
fn round_and_square_bars_along_a_curve() {
    let (path, c) = (through(&waves()), curve(&waves()));
    let long = follow(&c, Vec3::X, Turning::Least, 0.0, |_, _, _, _, _| {}).length;
    about(path.length(), long, "length");
    let b = pipe(&round(&path, 0.8, 0.0), &path).unwrap();
    sound(&b, [3, 2, 0]);
    about(mass::volume(&b), 0.64 * PI * long, "round");
    let b = pipe(&round(&path, 0.8, 0.5), &path).unwrap();
    sound(&b, [4, 4, 0]);
    about(mass::volume(&b), (0.64 - 0.25) * PI * long, "hose");
    let p = bar(&path, Vec3::Z, 1.6, 0.9);
    let b = pipe(&p, &path).unwrap();
    sound(&b, [6, 12, 8]);
    about(mass::volume(&b), 1.6 * 0.9 * long, "bar");
    for (turning, twist, scale) in [
        (Turning::Least, 0.0, 0.5),
        (Turning::Least, 4.0, 1.0),
        (Turning::Least, -2.0, 1.4),
        (Turning::Upright(Vec3::Z), 0.0, 1.0),
        (Turning::Upright(vec3(0.0, 1.0, 3.0)), 0.0, 1.3),
    ] {
        let o = PipeOptions { turning, twist, scale, ..Default::default() };
        let b = pipe_with(&p, &path, &o).unwrap();
        sound(&b, [6, 12, 8]);
        let third = (1.0 + scale + scale * scale) / 3.0;
        about(mass::volume(&b), 1.6 * 0.9 * third * long, "volume");
        // Away from the path the way that the profile turns counts.
        let off = Profile::on(p.frame).rectangle((0.2, 0.1), (1.0, 0.8)).build().unwrap();
        let b = pipe_with(&off, &path, &o).unwrap();
        sound(&b, [6, 12, 8]);
        let v = swept(&c, &p.frame, (0.8 * 0.7, vec2(0.6, 0.45)), turning, twist, scale);
        about(mass::volume(&b), v, "volume off the path");
    }
}

#[test]
fn shifts_are_exact() {
    let o = PipeOptions { turning: Turning::Fixed, ..Default::default() };
    // Free-form and round paths, a slanted line and kinks.
    let mut path = Path::start(vec3(1.0, 0.0, 0.0));
    path.spline_to(&[vec3(2.0, 1.0, 2.0), vec3(0.0, 1.5, 4.0)]);
    path.line_to(vec3(3.0, 1.0, 5.0)).arc_through(vec3(3.6, 1.0, 6.0), vec3(3.0, 1.0, 7.0));
    for f in [W.at(Vec3::X), Frame { x: Vec3::Y, y: Vec3::X, z: -Vec3::Z, ..W.at(Vec3::X) }] {
        let p = Profile::on(f).rectangle((-1.0, -0.5), (1.0, 0.5)).build().unwrap();
        let b = pipe_with(&p, &path, &o).unwrap();
        // The side along the slope of the line stays flat.
        sound(&b, [14, 28, 16]);
        near(mass::volume(&b), 14.0, "volume");
        let r = Profile::on(f).circle((0.1, 0.2), 0.7).build().unwrap();
        let b = pipe_with(&r, &path, &o).unwrap();
        sound(&b, [5, 4, 0]);
        near(mass::volume(&b), 0.49 * PI * 7.0, "round");
        let shrunk = pipe_with(&p, &path, &PipeOptions { scale: 0.5, ..o });
        let b = shrunk.unwrap();
        sound(&b, [14, 28, 16]);
    }
    // A straight one is an extrusion.
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(vec3(1.0, 0.0, 3.0));
    let p = el(W);
    let b = pipe_with(&p, &path, &o).unwrap();
    sound(&b, [8, 18, 12]);
    near(mass::volume(&b), 27.0, "slanted");
    assert!(b.faces().all(|f| matches!(f.1.surface, Surface::Plane(_))));
    // Back over itself.
    let mut path = Path::start(Vec3::ZERO);
    path.arc_through(vec3(1.0, 0.0, 1.0), vec3(2.0, 0.0, 0.0));
    let e = pipe_with(&p, &path, &o).unwrap_err();
    assert_eq!(e, SweepError::Path(PathError::TooTight(0)));
}

#[test]
fn straight_bars_that_grow_or_twist() {
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(vec3(0.0, 0.0, 6.0));
    let mut p = Profile::on(W);
    let p = p.rectangle((-1.0, -1.0), (1.0, 1.0)).circle((0.0, 0.0), 0.5).build().unwrap();
    let go = |twist: f64, scale: f64| {
        pipe_with(&p, &path, &PipeOptions { twist, scale, ..Default::default() }).unwrap()
    };
    let area = 4.0 - 0.25 * PI;
    // Planes and a cone.
    let b = go(0.0, 0.5);
    sound(&b, [7, 14, 8]);
    near(mass::volume(&b), area * 6.0 * 1.75 / 3.0, "frustum");
    let free = |b: &Body| b.faces().filter(|f| matches!(f.1.surface, Surface::Nurbs(_))).count();
    assert_eq!(free(&b), 0);
    let b = go(3.0, 1.0);
    sound(&b, [7, 14, 8]);
    about(mass::volume(&b), area * 6.0, "twisted");
    let b = go(-1.0, 2.0);
    sound(&b, [7, 14, 8]);
    about(mass::volume(&b), area * 6.0 * 7.0 / 3.0, "twisted and grown");
}

#[test]
fn free_form_pieces_between_lines_and_arcs() {
    let mut path = Path::start(vec3(-4.0, 0.0, 0.0));
    path.line_to(Vec3::ZERO).spline_to(&[vec3(3.0, 1.0, 0.0), vec3(5.0, 4.0, 0.0)]);
    path.tangent_arc_to(vec3(3.0, 7.0, 0.0));
    let b = pipe(&bar(&path, Vec3::Z, 1.0, 1.0), &path).unwrap();
    // All flat pieces of the top and of the bottom are one face.
    sound(&b, [10, 24, 16]);
    about(mass::volume(&b), path.length(), "volume");
    let top = b.faces().filter(|f| matches!(&f.1.surface, Surface::Plane(f) if f.z.z.abs() > 0.9));
    assert_eq!(top.count(), 2);
    let o = PipeOptions { twist: 2.0, scale: 0.7, ..Default::default() };
    let b = pipe_with(&bar(&path, Vec3::Z, 1.0, 1.0), &path, &o).unwrap();
    sound(&b, [14, 28, 16]);
    about(mass::volume(&b), path.length() * (1.0 + 0.7 + 0.49) / 3.0, "twisted");
    // A curve that is a line and an arc with a corner between them.
    let line = NurbsCurve::line(Vec3::ZERO, Vec3::X * 4.0, 0.0, 1.0).unwrap();
    let mut path = Path::start(Vec3::ZERO);
    path.curve_to(&line.elevate_degree(2).unwrap());
    let f = Frame { o: vec3(4.0, 3.0, 0.0), ..W };
    path.curve_to(&NurbsCurve::arc(&f, 3.0, -FRAC_PI_2, 0.5).unwrap());
    let b = pipe(&round(&path, 1.0, 0.0), &path).unwrap();
    sound(&b, [4, 3, 0]);
    assert!(!b.faces().any(|f| matches!(f.1.surface, Surface::Nurbs(_))));
    near(mass::volume(&b), PI * (4.0 + 3.0 * (0.5 + FRAC_PI_2)), "volume");
}

/// A closed path that does not lie in a plane.
fn ring() -> Vec<Point> {
    let at = |i: usize| {
        let (s, c) = sin_cos(TAU * i as f64 / 7.0);
        vec3(5.0 * c, 4.0 * s, 1.2 * (2.0 * s * c) + 0.3 * c)
    };
    (0..7).map(at).collect()
}

#[test]
fn closed_free_form_paths() {
    let path = Path::closed_spline(&ring());
    let b = pipe(&round(&path, 0.8, 0.0), &path).unwrap();
    sound(&b, [1, 0, 0]);
    about(mass::volume(&b), 0.64 * PI * path.length(), "round");
    let p = bar(&path, Vec3::Z, 1.4, 0.8);
    for twist in [0.0, TAU, -TAU] {
        let o = PipeOptions { twist, ..Default::default() };
        let b = pipe_with(&p, &path, &o).unwrap();
        sound(&b, [4, 4, 0]);
        about(mass::volume(&b), 1.4 * 0.8 * path.length(), "bar");
    }
    let o = PipeOptions { turning: Turning::Upright(Vec3::Z), ..Default::default() };
    let b = pipe_with(&p, &path, &o).unwrap();
    sound(&b, [4, 4, 0]);
    about(mass::volume(&b), 1.4 * 0.8 * path.length(), "upright");
    // In a plane the sides stay flat.
    let flat: Vec<Point> = ring().iter().map(|p| vec3(p.x, p.y, 0.0)).collect();
    let path = Path::closed_spline(&flat);
    let b = pipe(&bar(&path, Vec3::Z, 1.4, 0.8), &path).unwrap();
    sound(&b, [4, 4, 0]);
    about(mass::volume(&b), 1.4 * 0.8 * path.length(), "flat");
    // Lines and arcs that bring the profile back turned.
    let start = vec3(4.0, 0.0, 0.0);
    let corners = [vec3(9.0, 0.0, 0.0), vec3(9.0, 7.0, 0.0), vec3(0.0, 9.0, 6.0), Vec3::ZERO];
    let mut path = Path::rounded(&[&[start], &corners[..], &[start]].concat(), 2.0);
    path.close();
    let b = pipe(&bar(&path, Vec3::Z, 1.0, 1.0), &path).unwrap();
    sound(&b, [b.face_count(), 2 * b.face_count(), b.face_count()]);
    about(mass::volume(&b), path.length(), "rounded");
}

#[track_caller]
fn err(r: Result<Body, SweepError>) -> PathError {
    match r {
        Err(SweepError::Path(e)) => {
            assert!(!e.to_string().is_empty());
            e
        }
        Err(e) => panic!("{e}"),
        Ok(b) => panic!("a body with {} faces", b.face_count()),
    }
}

#[test]
fn free_form_paths_that_cannot_be_followed() {
    use PathError::*;
    let path = through(&waves());
    let p = bar(&path, Vec3::Z, 1.0, 1.0);
    let with = |change: &dyn Fn(&mut PipeOptions)| {
        let mut o = PipeOptions::default();
        change(&mut o);
        err(pipe_with(&p, &path, &o))
    };
    for bad in [f64::NAN, f64::INFINITY] {
        assert_eq!(with(&|o| o.twist = bad), BadTwist);
        assert_eq!(with(&|o| o.scale = bad), BadScale);
    }
    assert_eq!(with(&|o| o.scale = 0.0), BadScale);
    assert_eq!(with(&|o| o.tolerance = f64::NAN), BadTolerance);
    assert_eq!(with(&|o| o.tolerance = 0.0), BadTolerance);
    assert_eq!(with(&|o| (o.turning, o.twist) = (Turning::Fixed, 1.0)), BadTwist);
    assert_eq!(with(&|o| o.turning = Turning::Upright(Vec3::ZERO)), AlongGuide(0));
    let up = path.start_frame().z;
    assert_eq!(with(&|o| o.turning = Turning::Upright(up)), AlongGuide(0));
    let ring = Path::closed_spline(&ring());
    let q = bar(&ring, Vec3::Z, 1.0, 1.0);
    let o = PipeOptions { twist: 1.0, ..Default::default() };
    assert_eq!(err(pipe_with(&q, &ring, &o)), BadTwist);
    let o = PipeOptions { scale: 2.0, ..Default::default() };
    assert_eq!(err(pipe_with(&q, &ring, &o)), BadScale);
    // Points that make no curve.
    for bad in [vec![], vec![Vec3::ZERO; 2], vec![Vec3::X, Vec3::splat(f64::NAN)]] {
        let mut path = Path::start(Vec3::ZERO);
        path.spline_to(&bad);
        assert_eq!(err(pipe(&p, &path)), BadPiece(0), "{bad:?}");
        assert!(pipe(&p, &Path::closed_spline(&bad)).is_err());
    }
    let mut far = Path::start(Vec3::X);
    far.curve_to(&curve(&waves()));
    assert_eq!(err(pipe(&p, &far)), BadPiece(0));
    // Corners, a cusp, and a curve that turns back.
    let mut kink = Path::start(Vec3::ZERO);
    kink.line_to(Vec3::X).curve_to(&curve(&[Vec3::X, vec3(1.5, 2.0, 0.0), vec3(3.0, 3.0, 1.0)]));
    let p = |path: &Path| bar(path, Vec3::Z, 0.2, 0.2);
    assert!(matches!(err(pipe(&p(&kink), &kink)), Kink(1, _)));
    let bezier = |c: &[Point]| {
        let n = c.len();
        let knots = [vec![0.0; n], vec![1.0; n]].concat();
        Path::along(&NurbsCurve::new(n - 1, knots, c.to_vec(), None).unwrap())
    };
    let x = |x: f64, y: f64| vec3(x, y, 0.0);
    let cusp = bezier(&[x(0.0, 0.0), x(4.0, 3.0), x(0.0, 3.0), x(4.0, 0.0)]);
    let e = err(pipe(&p(&cusp), &cusp));
    assert!(matches!(e, Stops(0) | TooTight(0)), "{e:?}");
    // Too tight for the profile, but not for a thinner one.
    let bend = bezier(&[x(0.0, 0.0), x(4.0, 0.0), x(4.0, 4.0)]);
    let wide = bar(&bend, Vec3::Z, 7.0, 0.2);
    assert_eq!(err(pipe(&wide, &bend)), TooTight(0));
    let high = bar(&bend, Vec3::Z, 0.2, 7.0);
    sound(&pipe(&high, &bend).unwrap(), [6, 12, 8]);
    sound(&pipe(&bar(&bend, Vec3::Z, 2.0, 2.0), &bend).unwrap(), [6, 12, 8]);
    // A loop that runs through itself, and one that does not.
    let cross = |h: f64| {
        let path = through(&[
            x(-6.0, -4.0),
            x(3.0, 2.0),
            vec3(0.0, 6.0, 0.5 * h),
            vec3(-3.0, 2.0, h),
            vec3(6.0, -4.0, h),
        ]);
        pipe(&round(&path, 0.5, 0.0), &path)
    };
    assert_eq!(err(cross(0.3)), Contact(0, 0));
    sound(&cross(3.0).unwrap(), [3, 2, 0]);
}

/// Random paths, profiles and ways of turning.
fn random_ways(seed: u64) {
    let mut rng = Rng::new(seed);
    let mut fine = 0;
    for i in 0..24usize {
        let size = any_size(&mut rng);
        let f = any_frame(&mut rng, size);
        let closed = i % 4 == 3;
        let n =
            if closed { 5 + (rng.unit() * 4.0) as usize } else { 3 + (rng.unit() * 5.0) as usize };
        let mut c: Vec<Point> = Vec::new();
        for k in 0..n {
            let (s, x) = sin_cos(TAU * k as f64 / n as f64);
            let mut r = || (rng.unit() - 0.5) * 1.5;
            let p = if closed {
                vec3(4.0 * x + r(), 4.0 * s + r(), r())
            } else {
                vec3(2.5 * k as f64 + r(), 2.0 * r(), 2.0 * r())
            };
            c.push(f.to_world(p * size));
        }
        let path = if closed { Path::closed_spline(&c) } else { through(&c) };
        let g = path.start_frame();
        let r = size * (0.2 + 0.5 * rng.unit());
        let mut d = Profile::on(if i.is_multiple_of(3) { g.flipped() } else { g });
        // Shapes with their centroids on the path.
        let area = match i % 5 {
            0 => {
                d.circle((0.0, 0.0), r).circle((0.0, 0.0), 0.6 * r);
                PI * r * r * 0.64
            }
            1 => {
                d.rectangle((-r, -0.5 * r), (r, 0.5 * r));
                2.0 * r * r
            }
            2 => {
                d.ellipse((0.0, 0.0), (r, 0.7 * r), 0.3);
                PI * r * r * 0.7
            }
            3 => {
                d.rounded_rectangle((-r, -0.6 * r), (r, 0.6 * r), 0.2 * r);
                r * r * (2.4 - 0.16 + 0.04 * PI)
            }
            _ => {
                let p: Vec<Vec2> = (0..6)
                    .map(|k| {
                        let (s, c) = sin_cos(TAU * k as f64 / 6.0);
                        vec2(r * c, r * s)
                    })
                    .collect();
                d.closed_spline(&p);
                f64::NAN
            }
        };
        let turns = if closed { TAU * (rng.unit() * 3.0).floor() } else { 5.0 * rng.unit() };
        let scale = if closed { 1.0 } else { 0.5 + rng.unit() };
        let o = match i % 3 {
            0 => PipeOptions::default(),
            1 => PipeOptions { twist: turns, scale, ..Default::default() },
            _ => PipeOptions { turning: Turning::Upright(f.z), ..Default::default() },
        };
        let p = d.build().unwrap();
        let what = format!("seed {seed}, case {i}");
        match pipe_with(&p, &path, &o) {
            Ok(b) => {
                fine += 1;
                let s = if closed { (1, 0) } else { (3, 2) };
                let k = p.segs.len();
                match (i % 5, closed) {
                    (0, _) => sound(&b, [s.0 + 1, 2 * s.1, 0]),
                    (2 | 4, _) => sound(&b, [s.0, s.1, 0]),
                    (_, true) => sound(&b, [k, k, 0]),
                    (_, false) => sound(&b, [k + 2, 3 * k, 2 * k]),
                }
                let third = (1.0 + o.scale + o.scale * o.scale) / 3.0;
                if area.is_finite() {
                    about(mass::volume(&b), area * path.length() * third, &what);
                }
            }
            Err(SweepError::Path(PathError::TooTight(0) | PathError::Contact(0, 0))) => {}
            Err(SweepError::Path(PathError::AlongGuide(0))) if i % 3 == 2 => {}
            Err(e) => panic!("{what}: {e}"),
        }
    }
    assert!(fine >= 14, "only {fine} of 24 could be made");
}

#[test]
fn random_ways_1() {
    random_ways(31);
}
#[test]
fn random_ways_2() {
    random_ways(32);
}
#[test]
fn random_ways_3() {
    random_ways(33);
}

#[test]
fn booleans_of_bars_along_a_curve() {
    let path = through(&waves());
    combine_with_everything(&pipe(&bar(&path, Vec3::Z, 2.0, 1.4), &path).unwrap());
}
#[test]
fn booleans_of_hoses_along_a_curve() {
    let path = through(&waves());
    combine_with_everything(&pipe(&round(&path, 1.0, 0.6), &path).unwrap());
}
#[test]
fn booleans_of_twisted_bars() {
    let path = through(&waves());
    let o = PipeOptions { twist: 3.0, scale: 0.7, ..Default::default() };
    combine_with_everything(&pipe_with(&bar(&path, Vec3::Z, 2.0, 1.4), &path, &o).unwrap());
}
#[test]
fn booleans_of_closed_bars() {
    let path = Path::closed_spline(&ring().iter().map(|&p| p * 0.8).collect::<Vec<_>>());
    combine_with_everything(&pipe(&bar(&path, Vec3::Z, 1.4, 0.8), &path).unwrap());
    combine_with_everything(&pipe(&round(&path, 0.8, 0.0), &path).unwrap());
}
