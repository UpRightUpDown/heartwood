//! What the reviews of the sweeps found.
//!
//! Each test up to the random ones is one fault, or a case next to one, reduced to a few
//! numbers. Those that run guard its repair, and the ignored ones are open and fail
//! today. The random tests at the end judge sweeps with formulas that share no code with
//! the kernel. `docs/research/review-sweeps.md` is the report of the first review.

use heartwood::TOL;
use heartwood::audit::{Rng, audit_body, winding};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::mass::{mass, volume};
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::query::{Side, closest_point, contains, contains_many, ray};
use heartwood::sweep::*;
use heartwood::topo::{Body, check};
use std::f64::consts::{PI, TAU};
use std::time::Instant;

const W: Frame = Frame::WORLD;

/// The plane through the z axis with x and z as its axes.
const SIDE: Frame =
    Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Z, z: Vec3 { x: 0.0, y: -1.0, z: 0.0 } };

fn circle(f: Frame, r: f64) -> Profile {
    Profile::on(f).circle((0.0, 0.0), r).build().unwrap()
}

fn square(f: Frame, half: f64) -> Profile {
    Profile::on(f).rectangle((-half, -half), (half, half)).build().unwrap()
}

/// A sweep that has to be refused, because its result would be thinner than a
/// tolerance or run into itself.
fn refused(what: &str, r: Result<Body, SweepError>) {
    if let Ok(b) = r {
        panic!("{what}: made, with volume {:e} and audit {:?}", volume(&b), audit_body(&b).err());
    }
}

// --------------------------------------------- wrong bodies without an error

#[test]
fn a_ring_that_was_not_closed() {
    let mut path = Path::start(Vec3::X * 10.0);
    path.arc_through(Vec3::Y * 10.0, Vec3::X * -10.0).arc_through(Vec3::Y * -10.0, Vec3::X * 10.0);
    let r = pipe(&circle(path.start_frame(), 1.0), &path);
    if let Ok(b) = r {
        let want = 20.0 * PI * PI;
        assert!((volume(&b) / want - 1.0).abs() < 1e-9, "{:e}, want {want}", volume(&b));
        audit_body(&b).unwrap();
    }
}

#[test]
fn a_ring_with_a_gap_below_the_tolerance() {
    // The path has a gap of 3e-7, and the inner side of the pipe one of 3e-8.
    let mut path = Path::start(Vec3::X * 10.0);
    path.arc_through(Vec3::X * -10.0, vec3(10.0, -3e-7, 0.0));
    refused("ring", pipe(&circle(path.start_frame(), 9.0), &path));
}

/// The part past the full turn is not all there is of the path.
#[test]
fn a_ring_that_goes_past_its_start() {
    for (big, past) in [(10.0, 5e-7), (100.0, 5e-5), (100.0, 9e-5)] {
        let mut path = Path::start(vec3(big, 0.0, 0.0));
        path.arc_through(vec3(0.0, big, 0.0), vec3(-big, 0.0, 0.0));
        path.arc_through(vec3(0.0, -big, 0.0), vec3(big, past, 0.0));
        refused("ring", pipe(&circle(path.start_frame(), 1.0), &path));
        // The same in a drawing: a disc whose rim runs into the first corner of a wedge.
        let mut d = Profile::on(W);
        d.move_to((big, 0.0)).arc_to((0.0, 0.0), (-big, 0.0), Turn::Left);
        d.arc_to((0.0, 0.0), (big, past), Turn::Left).line_to((3.0 * big, 1.0)).close();
        assert!(d.build().is_err(), "{big} {past}: {:?}", d.build().map(|p| p.area()));
    }
}

/// A round pipe from one end of a ring almost to the other. The walls reach beyond the
/// border of their faces, but not over the gap.
#[test]
fn rings_with_a_small_gap() {
    let sound = |b: &Body, want: f64, what: &str| {
        let got = volume(b);
        assert!((got / want - 1.0).abs() < 1e-7, "{what}: {got}, not {want}");
        check(b, 1e-6).unwrap_or_else(|e| panic!("{what}: {e}"));
        audit_body(b).unwrap_or_else(|e| panic!("{what}: {e}"));
    };
    for big in [1.0, 10.0, 100.0] {
        let r = 0.1 * big;
        for gap in [1e-6, 1e-5, 1e-4, 1e-3, 3e-3, 1e-2, 0.1, 0.5] {
            let turns = 1.0 - gap / (TAU * big);
            let h = Helix::new(W, big, 0.0, turns);
            let what = format!("coil, {big}, {gap:e}");
            let b = coil(&circle(h.start_frame(), r), &h);
            // The inner side has a smaller gap than the path.
            sound(
                &b.unwrap_or_else(|e| panic!("{what}: {e}")),
                PI * r * r * TAU * big * turns,
                &what,
            );
        }
    }
    let ring = |n: i32, gap: f64| {
        let big = 100.0;
        let points: Vec<Vec3> = (0..=n)
            .map(|i| {
                let a = (TAU - gap / big) * f64::from(i) / f64::from(n);
                vec3(big * a.cos(), big * a.sin(), 0.0)
            })
            .collect();
        let mut path = Path::start(points[0]);
        path.spline_to(&points[1..]);
        (pipe(&circle(path.start_frame(), 10.0), &path), PI * 100.0 * path.length())
    };
    for (n, gap) in [(48, 0.2), (96, 0.2), (48, 1e-2), (96, 1e-3)] {
        let what = format!("spline, {n}, {gap:e}");
        let (b, want) = ring(n, gap);
        sound(&b.unwrap_or_else(|e| panic!("{what}: {e}")), want, &what);
    }
    // The ends of this curve lean towards each other by 4e-4 each, so the caps cross.
    refused("ring", ring(48, 1e-3).0);
}

/// The same with a profile that leans against the path, so that the wall runs into its
/// ends at a slant.
#[test]
fn leaning_rings_with_a_small_gap() {
    let (big, mut made) = (10.0, 0);
    for lean in [0.05, 0.1, 0.2, 0.4, 0.7, 1.0] {
        for gap in [1e-5, 1e-4, 3e-4, 1e-3, 3e-3, 1e-2, 0.1, 0.5] {
            let turns = 1.0 - gap / (TAU * big);
            let h = Helix::new(W, big, 0.0, turns);
            let s = h.start_frame();
            for way in [s.x, s.y] {
                let g = Frame::from_z(s.o, s.z + way * lean);
                // A leaning ring with a gap that is closed at one side is refused.
                let Ok(b) = coil(&circle(g, 1.0), &h) else { continue };
                made += 1;
                let want = PI * g.z.dot(s.z) * TAU * big * turns;
                sound(&b, want, 1e-7, &format!("lean {lean} along {way:?}, gap {gap:e}"));
            }
        }
    }
    assert!(made >= 50, "only {made} of 96 could be made");
}

/// A turn that almost comes round, of a curve that ends on the axis. The two ends meet
/// there, and next to it they are closer than any margin.
#[test]
fn a_turn_with_a_small_gap_at_its_tips() {
    let mut d = Profile::on(SIDE);
    d.move_to((0.0, -10.0)).spline_to(&[(8.0, -7.0), (11.0, 1.0), (7.0, 8.0), (0.0, 10.0)]);
    let p = d.close().build().unwrap();
    let whole = volume(&revolve(&p, Vec3::ZERO, Vec3::Z, TAU).unwrap());
    for a in [1.2e-3, 1e-2, 0.1] {
        for angle in [a, TAU - a] {
            let b = revolve(&p, Vec3::ZERO, Vec3::Z, angle).unwrap();
            let want = whole * angle / TAU;
            assert!((volume(&b) / want - 1.0).abs() < 1e-9, "{angle}: {}", volume(&b));
            check(&b, 1e-6).unwrap();
            audit_body(&b).unwrap();
        }
    }
    // These had no volume at all.
    for a in [1e-6, 1e-4, 9e-4] {
        for angle in [a, TAU - a] {
            refused(&format!("{angle}"), revolve(&p, Vec3::ZERO, Vec3::Z, angle));
        }
    }
}

/// The same between a wall and its next turn, which is above it, and with a frame that
/// has turned by the time it comes back. These were right before, too.
#[test]
fn a_spring_that_almost_touches_itself() {
    let sound = |b: &Body, want: f64, what: &str| {
        let got = volume(b);
        assert!((got / want - 1.0).abs() < 1e-9, "{what}: {got}, not {want}");
        check(b, 1e-6).unwrap_or_else(|e| panic!("{what}: {e}"));
        audit_body(b).unwrap_or_else(|e| panic!("{what}: {e}"));
    };
    let h = Helix::new(W, 10.0, 2.0, 2.5);
    let turn = (TAU * 10.0).hypot(2.0);
    for gap in [0.1, 1e-2, 1e-3] {
        let half = 0.5 * (2.0 - gap) * TAU * 10.0 / turn;
        let mut bar = Profile::on(h.start_frame());
        bar.rectangle((-0.4, -half), (0.4, half));
        let b = coil(&bar.build().unwrap(), &h).unwrap();
        sound(&b, 1.6 * half * 2.5 * turn, &format!("spring, {gap:e}"));
    }
    for gap in [0.05, 1e-3] {
        // The curve is about 107.7 times as fast as `a` at the gap.
        let at = |a: f64| vec3(100.0 * a.cos(), 100.0 * a.sin(), 20.0 * (2.0 * a).sin());
        let points: Vec<Vec3> =
            (0..=400).map(|i| at((TAU - gap / 107.7) * f64::from(i) / 400.0)).collect();
        let mut path = Path::start(points[0]);
        path.spline_to(&points[1..]);
        let b = pipe(&square(path.start_frame(), 10.0), &path).unwrap();
        sound(&b, 400.0 * path.length(), &format!("ring, {gap:e}"));
    }
}

/// The same across a wall: a tube with a slit along it. This was right before, too.
#[test]
fn a_tube_with_a_narrow_slit() {
    let points = [vec3(0.0, 0.0, 0.0), vec3(2.0, 1.0, 9.0), vec3(-1.0, 3.0, 20.0)];
    let mut path = Path::start(points[0]);
    path.spline_to(&points[1..]);
    for gap in [1e-5f64, 1e-3, 1e-2, 0.05, 0.3] {
        let (a, b) = ((0.5 * gap).asin(), (0.5 * gap / 0.8).asin());
        let at = |r: f64, a: f64| (r * a.cos(), r * a.sin());
        let mut d = Profile::on(path.start_frame());
        d.move_to(at(1.0, a)).arc_to((0.0, 0.0), at(1.0, -a), Turn::Left);
        d.line_to(at(0.8, -b)).arc_to((0.0, 0.0), at(0.8, b), Turn::Right).close();
        let p = d.build().unwrap();
        let b = pipe(&p, &path).unwrap_or_else(|e| panic!("{gap:e}: {e}"));
        let mut mid = Profile::on(path.start_frame());
        mid.circle((0.0, 0.0), 1.0).circle((0.0, 0.0), 0.8);
        let whole = volume(&pipe(&mid.build().unwrap(), &path).unwrap());
        // The slit takes out a strip that hardly moves off the path's length.
        let got = volume(&b);
        assert!(got < whole && got > whole * (1.0 - 0.3 * gap) - 1e-9, "{gap:e}: {got}, {whole}");
        check(&b, 1e-6).unwrap_or_else(|e| panic!("{gap:e}: {e}"));
        audit_body(&b).unwrap_or_else(|e| panic!("{gap:e}: {e}"));
    }
}

/// Both circles are farther than the tolerance from each other, but the turn puts both
/// on the axis.
#[test]
fn a_hole_and_its_rim_next_to_the_axis() {
    let mut d = Profile::on(SIDE);
    d.circle((2.0 - 9e-8, 0.0), 2.0).circle((1.0 + 9e-8, 0.0), 1.0);
    refused("ring", revolve(&d.build().unwrap(), Vec3::ZERO, Vec3::Z, TAU));
}

#[test]
fn a_spiral_ramp_pushed_into_its_next_turn() {
    let rim = |r: f64| Helix::new(W, r, 2.0, 1.6).curve(1e-6).unwrap();
    let ramp = NurbsSurface::ruled(&rim(1.0), &rim(3.0)).unwrap();
    // One turn is 2 high, and the slab 3.
    let r = extrude_surface(&ramp, Vec3::Z * 3.0);
    if let Ok(b) = &r {
        // Above the start, inside the first turn and the second.
        let w = winding(b, vec3(2.0, 0.1, 2.5));
        assert!((w - 1.0).abs() < 1e-3, "winds {w} times");
    }
    refused("ramp", r);
}

#[test]
fn a_ring_turned_by_next_to_nothing() {
    let p = Profile::on(W).circle((3.0, 0.0), 1.0).build().unwrap();
    for angle in [1e-9, 1e-8, TAU - 1e-8] {
        refused(&format!("angle {angle:e}"), revolve(&p, Vec3::ZERO, Vec3::Y, angle));
    }
}

#[test]
fn a_belly_next_to_the_axis() {
    // The gap is 5e-7 at the corners and 5e-8 at the belly.
    let mut d = Profile::on(W);
    d.move_to((10.0, 3.0)).arc_through((1.0, 0.0), (10.0, -3.0)).close();
    refused("belly", revolve(&d.build().unwrap(), Vec3::ZERO, Vec3::Y, TAU - 5e-8));
}

#[test]
fn a_profile_that_shrinks_to_less_than_the_tolerance() {
    let mut straight = Path::start(Vec3::ZERO);
    straight.line_to(Vec3::Z * 10.0);
    let mut bent = Path::start(Vec3::ZERO);
    bent.spline_to(&[vec3(3.0, 0.0, 5.0), vec3(3.0, 1.0, 10.0)]);
    for path in [straight, bent] {
        for scale in [1e-8, 1e-12] {
            let o = PipeOptions { scale, ..Default::default() };
            refused(
                &format!("scale {scale:e}"),
                pipe_with(&square(path.start_frame(), 1.0), &path, &o),
            );
        }
    }
}

#[test]
fn slabs_of_no_thickness() {
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(vec3(1.0, 0.0, 5e-8));
    let o = PipeOptions { turning: Turning::Fixed, ..Default::default() };
    let p = Profile::on(SIDE).rectangle((2.0, 0.0), (3.0, 1.0)).build().unwrap();
    let low =
        Loft::new().profile(&square(W, 1.0)).profile(&square(W.at(Vec3::Z * 5e-8), 1.0)).build();
    let all = [
        ("loft", low),
        ("shift", pipe_with(&square(W, 1.0), &path, &o)),
        ("coil", coil(&p, &Helix::new(W, 2.0, 5.0, 1e-9))),
    ];
    let made: Vec<&str> = all.iter().filter(|r| r.1.is_ok()).map(|r| r.0).collect();
    assert!(made.is_empty(), "made: {made:?}");
}

#[test]
fn a_slant_that_brings_walls_together() {
    // The walls are 0.01 apart in the profile and 1e-8 across the direction.
    let p = Profile::on(W).rectangle((0.0, 0.0), (0.01, 1.0)).build().unwrap();
    refused("slant", extrude(&p, vec3(1000.0, 0.0, 1e-3)));
}

#[test]
fn joined_lines_drift_away() {
    let (r, step, n) = (2.0, 1e-6, 4000);
    let at = |i: usize| {
        let a = i as f64 * step / r;
        (r * libm::cos(a), r * libm::sin(a))
    };
    let mut d = Profile::on(W);
    d.move_to(at(0));
    (1..=n).for_each(|i| _ = d.line_to(at(i)));
    d.line_to((3.0, 0.004)).line_to((3.0, 0.0)).close();
    let p = d.build().unwrap();
    let segs = p.wires().next().unwrap().0;
    let gap = |q: (f64, f64)| {
        let to = |s: &Segment| {
            let (d, w) = (s.b - s.a, heartwood::math::Vec2::from(q) - s.a);
            (w - d * (w.dot(d) / d.dot(d)).clamp(0.0, 1.0)).norm()
        };
        segs.iter().map(to).fold(f64::INFINITY, f64::min)
    };
    let worst = (0..=n).map(|i| gap(at(i))).fold(0.0, f64::max);
    assert!(worst <= TOL, "a corner of the drawing is {worst:e} off the profile");
}

#[test]
fn bodies_beyond_reach() {
    refused("long", extrude(&square(W, 1.0), Vec3::Z * 1e300));
    refused("far", extrude(&square(W, 1.0), Vec3::Z * 1e12));
    let p = Profile::on(W).rectangle((1e12, 0.0), (2e12, 1e12)).build().unwrap();
    refused("wide", revolve(&p, Vec3::ZERO, Vec3::Y, 1.0));
}

// -------------------------------- faults of the kernel that sweeps bring out

/// A spline turned about an axis that it ends on.
fn nose() -> Body {
    let mut d = Profile::on(SIDE);
    d.move_to((0.0, 0.0)).line_to((10.0, 0.0));
    d.bezier_to(&[(10.0, 5.0), (5.0, 7.0), (0.0, 10.0)]).close();
    revolve(&d.build().unwrap(), Vec3::ZERO, Vec3::Z, TAU).unwrap()
}

fn dome() -> Body {
    let mut l = Loft::new();
    l.profile(&circle(W, 10.0)).point(Vec3::Z * 10.0).start(Vec3::Z);
    l.build().unwrap()
}

#[test]
fn rays_next_to_a_tip() {
    let all = [
        ("nose", nose(), vec3(-4.4, 4.7, -0.5), vec3(-0.001, 0.039, 9.9)),
        ("dome", dome(), vec3(-0.3, 2.0, -0.5), vec3(-0.012, -0.013, 9.9)),
    ];
    for (name, b, from, to) in all {
        // In through the floor, and out next to the tip.
        assert_eq!(ray(&b, from, to - from).len(), 2, "{name}");
    }
}

#[test]
fn points_next_to_a_tip() {
    // The side falls by 3 on 5 at the tip, so 0.001 below it the body is less than
    // 0.002 wide, and all of these points are outside.
    let at = |i: i32, j: i32| vec3(0.0025 * i as f64, 0.0025 * j as f64, 9.999);
    let pts: Vec<Vec3> = (0..1681).map(|k| at(k / 41 - 20, k % 41 - 20)).collect();
    let pts: Vec<Vec3> = pts.into_iter().filter(|p| p.x.hypot(p.y) > 0.01).collect();
    let wrong = |sides: Vec<Side>| sides.iter().filter(|s| **s != Side::Out).count();
    // A new body for each point has no cells yet.
    let fresh = wrong(pts.iter().step_by(20).map(|&p| contains(&nose(), p, TOL)).collect());
    let body = nose();
    let used = wrong(pts.iter().map(|&p| contains(&body, p, TOL)).collect());
    let many = wrong(contains_many(&nose(), &pts, TOL));
    assert_eq!([fresh, used, many], [0; 3], "of {} points", pts.len());
}

#[test]
fn an_audit_of_a_dome() {
    let b = dome();
    check(&b, TOL).unwrap();
    audit_body(&b).unwrap();
}

#[test]
fn a_spring_of_120_turns() {
    let h = Helix::new(W, 10.0, 2.0, 120.0);
    let b = coil(&circle(h.start_frame(), 0.5), &h).unwrap();
    let want = PI * 0.25 * 120.0 * (20.0 * PI).hypot(2.0);
    assert!((volume(&b) / want - 1.0).abs() < 1e-7);
}

#[test]
#[ignore = "the volume of a small free-form body far from the origin takes seconds"]
fn a_volume_far_from_the_origin() {
    let h = Helix::new(W.at(vec3(7e4, -4e4, 3e4)), 0.3, 0.2, 1.5);
    let p = Profile::on(h.start_frame()).rectangle((-0.05, -0.03), (0.05, 0.03)).build().unwrap();
    let b = coil(&p, &h).unwrap();
    let t = Instant::now();
    let v = volume(&b);
    // At the origin it is 2 ms.
    assert!(t.elapsed().as_secs_f64() < 0.2, "{:?} for a volume of {v}", t.elapsed());
}

// ------------------------------------------------ refusals of ordinary inputs

#[test]
fn an_arc_with_six_digits() {
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(Vec3::Z * 10.0);
    path.arc_through(vec3(1.464466, 0.0, 13.535534), vec3(5.0, 0.0, 15.0));
    path.line_to(vec3(20.0, 0.0, 15.0));
    let b = pipe(&circle(W, 1.0), &path).unwrap();
    assert!((volume(&b) / (PI * path.length()) - 1.0).abs() < 1e-5);
}

#[test]
fn rounded_paths_far_from_the_origin() {
    let mut rng = Rng::new(301);
    let mut bad = Vec::new();
    for i in 0..60 {
        let mut r = || 2.0 * rng.unit() - 1.0;
        let o = vec3(r(), r(), r()) * 5e6;
        let pts: Vec<Vec3> =
            (0..4).map(|k| o + vec3(8.0 * k as f64, 4.0 * r(), 4.0 * r())).collect();
        let path = Path::rounded(&pts, 1.0);
        if let Err(e) = pipe(&circle(path.start_frame(), 0.3), &path) {
            bad.push((i, e));
        }
    }
    assert!(bad.is_empty(), "{} of 60: {:?}", bad.len(), bad[0]);
}

// -------------------------------------------------- random tests that pass

/// A frame turned by any angle, up to `far` from the origin.
fn any_frame(rng: &mut Rng, far: f64) -> Frame {
    let mut r = || 2.0 * rng.unit() - 1.0;
    let t = Transform::rotate(Vec3::ZERO, vec3(r(), r(), r()).unit(), 3.0 * r());
    let o = vec3(r(), r(), r()) * far;
    Frame { o, x: t.dir(Vec3::X), y: t.dir(Vec3::Y), z: t.dir(Vec3::Z) }
}

/// Corners of a star around the origin.
fn star(rng: &mut Rng, n: usize, size: f64) -> Vec<(f64, f64)> {
    let turn = rng.unit();
    let corner = |k: usize| {
        let a = TAU * (k as f64 + turn + 0.6 * rng.unit()) / n as f64;
        let r = size * (0.4 + 0.6 * rng.unit());
        (r * libm::cos(a), r * libm::sin(a))
    };
    (0..n).map(corner).collect()
}

/// Area and centroid of a polygon.
fn polygon(p: &[(f64, f64)]) -> (f64, f64, f64) {
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    for (i, p0) in p.iter().enumerate() {
        let p1 = p[(i + 1) % p.len()];
        let c = p0.0 * p1.1 - p0.1 * p1.0;
        (a, x, y) = (a + c, x + c * (p0.0 + p1.0), y + c * (p0.1 + p1.1));
    }
    (0.5 * a, x / (3.0 * a), y / (3.0 * a))
}

fn sound(b: &Body, want: f64, close: f64, what: &str) {
    check(b, TOL).unwrap_or_else(|e| panic!("{what}: {e}"));
    audit_body(b).unwrap_or_else(|e| panic!("{what}: {e}"));
    let v = volume(b);
    assert!((v / want - 1.0).abs() <= close, "{what}: volume {v:e}, want {want:e}");
}

/// The volume is the flow of the centroid through the section, which is steady
/// along a helix. Points of the walls come from the motion itself.
#[test]
fn random_coils_against_the_motion() {
    let mut rng = Rng::new(302);
    let mut fine = 0;
    for i in 0..60 {
        let size = libm::pow(10.0, -1.5 + 4.5 * rng.unit());
        let f = any_frame(&mut rng, if i % 3 == 0 { 100.0 * size } else { 0.0 });
        let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
        let turns = r(0.1, 4.0);
        let h = Helix {
            frame: f,
            radius: size * r(1.0, 5.0),
            pitch: size * r(-3.5, 3.5),
            turns,
            widening: if i % 2 == 0 { 0.0 } else { size * r(-0.1, 0.4) },
            left_handed: i % 5 == 0,
        };
        let s = h.start_frame();
        let lean = f.x * r(-0.7, 0.7) + f.y * r(-0.7, 0.7) + f.z * r(-0.7, 0.7);
        let g = if i % 4 < 2 { s } else { Frame::from_z(s.o, s.z + lean) };
        let pts = star(&mut rng, 5, 0.6 * size);
        let Ok(b) = coil(&Profile::on(g).polygon(&pts).build().unwrap(), &h) else { continue };
        fine += 1;
        let (area, x, y) = polygon(&pts);
        let angle = TAU * turns * if h.left_handed { -1.0 } else { 1.0 };
        let c = g.to_world(vec3(x, y, 0.0)) - f.o + f.x * (0.5 * h.widening * turns);
        let speed = f.z.cross(c) * angle + (f.z * h.pitch + f.x * h.widening) * turns;
        sound(&b, (area * speed.dot(g.z)).abs(), 1e-6, &format!("coil {i}"));
        for _ in 0..20 {
            let (k, u, v) = ((5.0 * rng.unit()) as usize, rng.unit(), rng.unit());
            let (p, q) = (pts[k], pts[(k + 1) % 5]);
            let at = vec3(p.0 + (q.0 - p.0) * u, p.1 + (q.1 - p.1) * u, 0.0);
            let out = g.to_world(at) - f.o + f.x * (h.widening * turns * v);
            let turn = Transform::rotate(Vec3::ZERO, f.z, angle * v);
            let at = f.o + turn.dir(out) + f.z * (h.pitch * turns * v);
            let off = closest_point(&b, at).unwrap().dist;
            assert!(off <= 1e-9 + 1e-11 * size, "coil {i}: the wall is {off:e} off");
        }
    }
    assert!(fine >= 40, "only {fine} of 60 could be made");
}

/// The distance between two stretches of lines, and whether it is reached
/// between their ends.
fn between([a, b]: [Vec3; 2], [c, d]: [Vec3; 2]) -> (f64, bool) {
    let gap = |s: f64, t: f64| a.lerp(b, s).dist(c.lerp(d, t));
    let (mut s, mut t, mut wide) = (0.5, 0.5, 0.5);
    for _ in 0..60 {
        let mut best = (gap(s, t), s, t);
        for k in 0..81 {
            let step = |i: i32, x: f64| (x + wide * (i - 4) as f64 / 4.0).clamp(0.0, 1.0);
            let (x, y) = (step(k / 9, s), step(k % 9, t));
            if gap(x, y) < best.0 {
                best = (gap(x, y), x, y);
            }
        }
        (s, t, wide) = (best.1, best.2, 0.7 * wide);
    }
    let within = |x: f64| x > 0.0 && x < 1.0;
    (gap(s, t), within(s) && within(t))
}

/// A round pipe with sharp corners is refused when two of its pieces are closer
/// than two radii, and made when they are farther than their mitres reach.
#[test]
fn random_mitred_pipes_against_distances() {
    let mut rng = Rng::new(303);
    let (mut fine, mut met) = (0, 0);
    for i in 0..400 {
        let m = 4 + i % 3;
        let mut pts = vec![Vec3::ZERO];
        for _ in 0..m {
            let mut r = || 8.0 * rng.unit() - 4.0;
            pts.push(pts[pts.len() - 1] + vec3(r(), r(), r()));
        }
        let path = Path::rounded(&pts, 0.0);
        let r = libm::pow(10.0, -1.5 + 1.2 * rng.unit());
        let mut close = (f64::INFINITY, false);
        for a in 0..m {
            for b in a + 2..m {
                let d = between([pts[a], pts[a + 1]], [pts[b], pts[b + 1]]);
                close = if d.0 < close.0 { d } else { close };
            }
        }
        match pipe(&circle(path.start_frame(), r), &path) {
            Ok(b) => {
                fine += 1;
                assert!(!close.1 || close.0 > 1.9999 * r, "pipe {i}: made with a gap of {close:?}");
                sound(&b, PI * r * r * path.length(), 1e-9, &format!("pipe {i}"));
            }
            Err(SweepError::Path(PathError::Contact(..) | PathError::NotProved(..))) => {
                met += 1;
                let lean = |k: usize| {
                    let (d, e) = ((pts[k] - pts[k - 1]).unit(), (pts[k + 1] - pts[k]).unit());
                    r / (0.5 + 0.5 * d.dot(e)).sqrt()
                };
                let far = (1..m).map(lean).fold(r, f64::max);
                assert!(close.0 <= 2.002 * far, "pipe {i}: refused with a gap of {close:?}");
            }
            Err(_) => {}
        }
    }
    assert!(fine >= 300 && met >= 10, "{fine} made, {met} met themselves");
}

/// Two arcs of one radius about different centres are two walls and not one.
#[test]
fn a_pipe_with_the_section_of_a_lens() {
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(Vec3::Z * 7.0);
    let mut d = Profile::on(W);
    // Radius 5, with the centres 6 apart.
    d.move_to((-4.0, 0.0)).arc_through((0.0, -2.0), (4.0, 0.0));
    d.arc_through((0.0, 2.0), (-4.0, 0.0)).close();
    let b = pipe(&d.build().unwrap(), &path).unwrap();
    assert_eq!(b.face_count(), 4);
    let half = libm::acos(0.6);
    sound(&b, 7.0 * (50.0 * half - 24.0), 1e-12, "lens");
}

/// Two bends with one centre and one radius that meet at an angle have different
/// axes. They are no single bend, and only lines can meet at an angle.
#[test]
fn two_bends_about_different_axes() {
    let mut path = Path::start(Vec3::X * 10.0);
    path.arc_through(vec3(6.0, 8.0, 0.0), Vec3::Y * 10.0);
    path.arc_through(vec3(0.0, 8.0, 6.0), Vec3::Z * 10.0);
    let e = pipe(&circle(path.start_frame(), 1.0), &path).err();
    let Some(SweepError::Path(PathError::Kink(1, angle))) = e else { panic!("{e:?}") };
    assert!((angle - 0.5 * PI).abs() < 1e-9);
}

/// A tube gets thinner, turns round and comes up through its own first cap, where it
/// ends inside. Its walls do not meet, only a wall and the cap do.
#[test]
fn tubes_that_come_back_through_their_first_cap() {
    let mut rng = Rng::new(306);
    for i in 0..40 {
        let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
        let (x, y) = (r(-2.5, 2.5), r(-2.5, 2.5));
        let mut path = Path::start(Vec3::ZERO);
        // The first piece goes straight up, so the cap is flat.
        path.line_to(Vec3::Z * 20.0).spline_to(&[
            vec3(15.0, 0.0, 40.0),
            vec3(30.0, 0.0, 10.0),
            vec3(15.0, 0.5 * y, -25.0),
            vec3(x, y, -10.0),
        ]);
        let (from, end) = (path.end(), vec3(x, y, r(2.0, 6.0)));
        let below = path.clone();
        path.spline_to(&[vec3(x, y, -5.0), end]);
        let p = circle(W, 5.0);
        let o = PipeOptions { scale: 0.05, ..Default::default() };
        assert!(from.z < -5.0 && pipe_with(&p, &below, &o).is_ok(), "tube {i}: stops below");
        let e = pipe_with(&p, &path, &o).err();
        let met = matches!(e, Some(SweepError::Path(PathError::Contact(..))));
        assert!(met, "tube {i}: {e:?}");
    }
}

/// The last section of a pipe along a spline, against a frame that is followed
/// with 20,000 double reflections.
#[test]
fn last_sections_against_double_reflection() {
    use heartwood::geom::nurbs::{NurbsCurve, Spacing};
    let mut rng = Rng::new(304);
    for i in 0..20 {
        let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
        let pts: Vec<Vec3> =
            (0..5).map(|k| vec3(6.0 * k as f64, r(-4.0, 4.0), r(-4.0, 4.0))).collect();
        let (twist, scale) = (r(-9.0, 9.0), r(0.3, 2.0));
        let c = NurbsCurve::interpolate(&pts, 3, Spacing::Chord, (None, None)).unwrap();
        let path = Path::along(&c);
        let f = path.start_frame();
        let p = Profile::on(f).rectangle((-0.3, -0.2), (0.3, 0.2)).build().unwrap();
        let o = PipeOptions { twist, scale, ..Default::default() };
        let b = pipe_with(&p, &path, &o).unwrap();
        let (t0, t1) = c.domain();
        let (mut x, mut at, mut t) = (f.x, c.eval(t0), c.d1(t0).1.unit());
        let mirror = |v: Vec3, n: Vec3| {
            if n == Vec3::ZERO { v } else { v - n * (2.0 * v.dot(n) / n.norm2()) }
        };
        for k in 1..=20_000 {
            let (q, d) = c.d1(t0 + (t1 - t0) * k as f64 / 2e4);
            let (n, d) = (q - at, d.unit());
            x = mirror(mirror(x, n), d - mirror(t, n));
            (at, t) = (q, d);
        }
        let y = t.cross(x);
        let (sn, cs) = (libm::sin(twist), libm::cos(twist));
        let (x, y) = ((x * cs + y * sn) * scale, (y * cs - x * sn) * scale);
        for (u, v) in [(-0.3, -0.2), (0.3, -0.2), (0.3, 0.2), (-0.3, 0.2)] {
            let q = at + x * u + y * v;
            let off = b.vertices().map(|w| w.1.p.dist(q)).fold(f64::INFINITY, f64::min);
            assert!(off < 1e-11, "pipe {i}: a corner is {off:e} off");
        }
    }
}

/// A loft is the same body with its sections in the other order.
#[test]
fn lofts_back_and_forth() {
    let mut rng = Rng::new(305);
    for i in 0..60 {
        let size = libm::pow(10.0, -2.0 + 6.0 * rng.unit());
        let f = any_frame(&mut rng, if i % 3 == 0 { 1e3 * size } else { 0.0 });
        let base = star(&mut rng, 3 + i % 4, size);
        let mut all: Vec<Profile> = Vec::new();
        for k in 0..2 + i % 3 {
            let mut r = || 2.0 * rng.unit() - 1.0;
            let up = f.z * (2.0 * k as f64) + (f.x * r() + f.y * r()) * 0.4;
            let g = Frame::from_zx(f.o + up * size, f.z + (f.x * r() + f.y * r()) * 0.3, f.x);
            let pts: Vec<(f64, f64)> =
                base.iter().map(|p| (p.0 * (1.0 + 0.1 * r()), p.1 * (1.0 + 0.1 * r()))).collect();
            all.push(Profile::on(g).polygon(&pts).build().unwrap());
        }
        all.push(circle(f.at(f.o + f.z * (2.0 * all.len() as f64 * size)), 0.7 * size));
        for ruled in [false, true] {
            let build = |all: &mut dyn Iterator<Item = &Profile>| {
                let mut l = Loft::new();
                all.for_each(|p| _ = l.profile(p));
                if ruled {
                    l.ruled();
                }
                l.build().unwrap()
            };
            let (a, b) = (mass(&build(&mut all.iter())), mass(&build(&mut all.iter().rev())));
            assert!((a.volume / b.volume - 1.0).abs() < 1e-9, "loft {i}, ruled {ruled}");
            assert!((a.area / b.area - 1.0).abs() < 1e-7, "loft {i}, ruled {ruled}");
        }
    }
}
