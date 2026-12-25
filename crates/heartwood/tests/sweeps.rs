//! Free-form profiles, lofts, pipes along curves, springs and threads, as a user
//! of the crate meets them: made, moved, cut and joined.

mod common;

use common::any_move;
use heartwood::audit::{Rng, audit_body};
use heartwood::boolean::{Op, boolean};
use heartwood::mass::volume;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::{block_between, cylinder};
use heartwood::sweep::*;
use heartwood::topo::{Body, check};
use std::f64::consts::{PI, TAU};

const W: Frame = Frame::WORLD;

fn at(h: f64) -> Frame {
    W.at(vec3(0.0, 0.0, h))
}

/// The plane through the z axis with x and z as its axes.
fn side() -> Frame {
    Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Z, z: -Vec3::Y }
}

const RIDGE: [(f64, f64); 4] = [(2.0, -0.6), (3.0, -0.2), (3.0, 0.2), (2.0, 0.6)];

fn thread() -> Body {
    let p = Profile::on(side()).polygon(&RIDGE).build().unwrap();
    coil(&p, &Helix::new(at(-2.0), 0.0, 1.6, 2.5)).unwrap()
}

fn spring() -> Body {
    let h = Helix::new(at(-2.0), 2.4, 1.8, 2.2);
    coil(&Profile::on(h.start_frame()).circle((0.0, 0.0), 0.6).build().unwrap(), &h).unwrap()
}

fn wavy() -> Draw {
    let mut d = Profile::on(at(-2.0));
    d.move_to((-2.5, -2.0)).line_to((2.0, -2.0));
    d.spline_to(&[(3.2, -0.5), (2.2, 0.8), (2.6, 2.2)]).line_to((-2.5, 2.0)).close();
    d
}

fn curved() -> Path {
    let mut path = Path::start(vec3(-4.0, 0.5, -1.0));
    path.spline_to(&[vec3(-1.5, 1.5, 0.0), vec3(1.0, -1.0, 0.8), vec3(4.0, 0.4, 0.2)]);
    path
}

/// One of each kind, all about four across and around the origin.
fn kinds() -> Vec<(&'static str, Body)> {
    let prism = extrude(&wavy().build().unwrap(), Vec3::Z * 4.0).unwrap();
    let mut d = Profile::on(side());
    d.move_to((1.0, -2.0)).spline_to(&[(3.0, -1.0), (2.0, 0.5), (2.8, 2.0)]);
    d.line_to((1.0, 2.0)).close();
    let vase = revolve(&d.build().unwrap(), Vec3::ZERO, Vec3::Z, TAU).unwrap();
    let ring = |h: f64, r: f64| Profile::on(at(h)).circle((0.0, 0.0), r).build().unwrap();
    let foot = Profile::on(at(-2.0)).rectangle((-2.5, -2.0), (2.5, 2.0)).build().unwrap();
    let hopper = Loft::new().profile(&foot).profile(&ring(2.0, 1.2)).ruled().build().unwrap();
    let mut bottle = Loft::new();
    for (h, r) in [(-2.5, 2.0), (-1.0, 2.8), (1.0, 1.4), (2.5, 2.0)] {
        bottle.profile(&ring(h, r));
    }
    let path = curved();
    let round = Profile::on(path.start_frame()).circle((0.0, 0.0), 0.9).build().unwrap();
    let bar = Profile::on(path.start_frame()).rectangle((-0.9, -0.6), (0.9, 0.6)).build().unwrap();
    let o = PipeOptions { twist: 2.0, scale: 0.7, ..Default::default() };
    vec![
        ("prism", prism),
        ("vase", vase),
        ("hopper", hopper),
        ("bottle", bottle.build().unwrap()),
        ("hose", pipe(&round, &path).unwrap()),
        ("twisted bar", pipe_with(&bar, &path, &o).unwrap()),
        ("spring", spring()),
        ("thread", thread()),
    ]
}

/// Makes all three booleans, checks them, and gives their volumes.
fn combine(a: &Body, b: &Body, what: &str) -> [f64; 3] {
    let v = [Op::Union, Op::Intersect, Op::Subtract].map(|op| {
        let r = boolean(a, b, op).unwrap_or_else(|e| panic!("{what}: {op:?}: {e:?}"));
        check(&r, 1e-7).unwrap_or_else(|e| panic!("{what}: {op:?}: {e}"));
        audit_body(&r).unwrap_or_else(|e| panic!("{what}: {op:?}: {e}"));
        volume(&r)
    });
    let (x, y) = (volume(a), volume(b));
    assert!((x + y - v[0] - v[1]).abs() < 1e-6 * (x + y), "{what}: {x} and {y} give {v:?}");
    assert!((x - v[1] - v[2]).abs() < 1e-6 * x, "{what}: {x} and {y} give {v:?}");
    v
}

fn moved_and_combined(seed: u64, with: impl Fn(usize) -> Vec<Body>) {
    let mut rng = Rng::new(seed);
    for (i, (name, a)) in kinds().into_iter().enumerate() {
        check(&a, 1e-7).unwrap();
        audit_body(&a).unwrap();
        for (k, b) in with(i).into_iter().enumerate() {
            let (s, t) = (any_move(&mut rng), any_move(&mut rng));
            let what = format!("{name}, tool {k}, seed {seed}");
            combine(&a.transformed(&s), &b.transformed(&t), &what);
        }
    }
}

#[test]
fn moved_and_cut_by_blocks_and_rods() {
    let tools = |_| {
        vec![
            block_between(vec3(0.2, -6.0, -6.0), vec3(6.0, 6.0, 6.0)),
            cylinder(&Frame::from_z(vec3(0.4, -6.0, 0.3), Vec3::Y), 1.1, 12.0),
        ]
    };
    moved_and_combined(61, tools);
}

#[test]
fn moved_and_joined_with_each_other() {
    moved_and_combined(62, |i| vec![kinds().swap_remove((i + 3) % 8).1]);
}

#[track_caller]
fn near(got: f64, want: f64, tol: f64) {
    assert!((got - want).abs() <= tol * want, "got {got}, want {want}");
}

/// The part of a thread on one side of a plane, against an integral over the
/// angle about the axis.
#[test]
fn a_thread_cut_along_its_axis() {
    let c = 0.7;
    // Height of the ridge at a distance from the axis, times that distance, from
    // there to the crest.
    let rest = |r: f64| {
        let all = |r: f64| 2.0 * (1.4 * r * r / 2.0 - 0.4 * r * r * r / 3.0);
        if r >= 3.0 { 0.0 } else { all(3.0) - all(r.max(2.0)) }
    };
    let n = 400_000;
    let mut want = 0.0;
    for i in 0..n {
        let x = (TAU * 2.5 * (i as f64 + 0.5) / n as f64).cos();
        if x > 0.0 {
            want += rest(c / x) * TAU * 2.5 / n as f64;
        }
    }
    let half = block_between(vec3(c, -9.0, -9.0), vec3(9.0, 9.0, 9.0));
    let v = combine(&thread(), &half, "thread");
    near(v[1], want, 1e-7);
}

/// A thread on a core, which it only touches with its inner wall.
#[test]
fn a_thread_and_a_core_with_a_common_wall() {
    let core = cylinder(&at(-4.0), 2.0, 9.0);
    let v = combine(&core, &thread(), "bolt");
    near(v[0], volume(&core) + volume(&thread()), 1e-9);
    assert!(v[1].abs() < 1e-9, "{}", v[1]);
}

#[test]
fn a_ruled_loft_drilled_through() {
    let hexagon = |h: f64, r: f64, a: f64| {
        let c: Vec<(f64, f64)> =
            (0..6).map(|k| a + k as f64 * PI / 3.0).map(|a| (r * a.cos(), r * a.sin())).collect();
        Profile::on(at(h)).polygon(&c).build().unwrap()
    };
    let (p, q) = (hexagon(0.0, 4.0, 0.0), hexagon(5.0, 3.0, 0.3));
    let b = Loft::new().profile(&p).profile(&q).ruled().build().unwrap();
    let v = combine(&b, &cylinder(&at(-1.0), 1.5, 7.0), "nut");
    near(v[2], volume(&b) - 2.25 * PI * 5.0, 1e-9);
}

/// Every level section of a twisted bar is the same but turned, so what a rod on
/// its axis takes out is the same at every height.
#[test]
fn a_twisted_bar_with_a_rod_on_its_axis() {
    let p = Profile::on(at(0.0)).rectangle((-2.0, -1.0), (2.0, 1.0)).build().unwrap();
    let b = coil(&p, &Helix::new(W, 0.0, 12.0, 0.4)).unwrap();
    near(volume(&b), 8.0 * 4.8, 1e-9);
    let r: f64 = 1.5;
    let v = combine(&b, &cylinder(&at(-1.0), r, 7.0), "drill");
    // A disc without the two caps that stick out of the bar.
    let caps = 2.0 * (r * r * (1.0 / r).acos() - (r * r - 1.0).sqrt());
    near(v[1], (PI * r * r - caps) * 4.8, 1e-9);
}

/// Numbers that make no shape give an error in words and never a panic.
#[test]
fn numbers_that_make_no_shape() {
    let bad = [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e300, -1e300, 1e-300, 0.0, -1.0];
    let path = curved();
    let p = Profile::on(path.start_frame()).circle((0.0, 0.0), 0.5).build().unwrap();
    let words = |r: Result<Body, SweepError>| match r {
        Ok(b) => check(&b, 1e-6).unwrap(),
        Err(e) => assert!(e.to_string().len() > 10, "{e:?}"),
    };
    for x in bad {
        for o in [
            PipeOptions { twist: x, ..Default::default() },
            PipeOptions { scale: x, ..Default::default() },
            PipeOptions { tolerance: x, ..Default::default() },
            PipeOptions { turning: Turning::Upright(vec3(x, x, 0.0)), ..Default::default() },
        ] {
            words(pipe_with(&p, &path, &o));
        }
        let h = Helix::new(side(), 2.0, 1.0, 2.0);
        for h in [
            Helix { radius: x, ..h },
            Helix { pitch: x, ..h },
            Helix { turns: x, ..h },
            Helix { widening: x, ..h },
        ] {
            words(coil(&Profile::on(W).circle((2.0, 0.0), 0.3).build().unwrap(), &h));
        }
        let mut d = Profile::on(W);
        d.move_to((0.0, 0.0)).spline_to(&[(1.0, x), (2.0, 0.0)]).line_to((1.0, -1.0)).close();
        if let Ok(p) = d.build() {
            words(extrude(&p, Vec3::Z));
            words(Loft::new().profile(&p).point(vec3(x, 0.0, 3.0)).build());
        }
        let ring = Profile::on(W).circle((0.0, 0.0), 1.0).build().unwrap();
        words(Loft::new().profile(&ring).point(vec3(0.0, x, 3.0)).build());
        let top = Profile::on(at(3.0)).circle((0.0, 0.0), 1.0).build().unwrap();
        words(Loft::new().profile(&ring).profile(&top).start(vec3(0.0, x, x)).build());
        let mut path = Path::start(Vec3::ZERO);
        path.spline_to(&[vec3(0.0, 1.0, x), vec3(0.0, 2.0, 3.0)]);
        words(pipe(&ring, &path));
    }
}
