//! Lofts, sweeps along a curve, springs and threads.

use crate::report::Report;
use heartwood::geom::nurbs::NurbsCurve;
use heartwood::math::{Frame, Point, Vec2, Vec3, sin_cos, vec::vec2, vec::vec3};
use heartwood::sweep::{Draw, Helix, Loft, Path, Profile, coil, pipe};
use std::f64::consts::{PI, TAU};

fn at(h: f64) -> Draw {
    Profile::on(Frame::WORLD.at(vec3(0.0, 0.0, h)))
}

/// Area of a polygon.
fn area(c: &[Vec2]) -> f64 {
    let next = c.iter().cycle().skip(1);
    0.5 * c.iter().zip(next).map(|(a, b)| a.x * b.y - a.y * b.x).sum::<f64>()
}

/// The corners of a regular hexagon, the first at the angle `a`.
fn hexagon(r: f64, a: f64) -> Vec<Vec2> {
    let corner = |k| {
        let (s, c) = sin_cos(a + k as f64 * PI / 3.0);
        vec2(r * c, r * s)
    };
    (0..6).map(corner).collect()
}

pub fn run(r: &mut Report) {
    lofts(r);
    along_a_curve(r);
    helices(r);
}

fn lofts(r: &mut Report) {
    let (low, high) = (hexagon(10.0, 0.0), hexagon(6.0, 0.35));
    let slab = |t: f64| {
        let c: Vec<Vec2> = low.iter().zip(&high).map(|(a, b)| *a * (1.0 - t) + *b * t).collect();
        area(&c)
    };
    let volume = 15.0 / 6.0 * (slab(0.0) + 4.0 * slab(0.5) + slab(1.0));
    let draw = |c: &[Vec2], h: f64| {
        let c: Vec<(f64, f64)> = c.iter().map(|p| (p.x, p.y)).collect();
        at(h).polygon(&c).build().expect("hexagon")
    };
    let two = || {
        let mut l = Loft::new();
        l.profile(&draw(&low, 0.0)).profile(&draw(&high, 15.0)).ruled();
        l
    };
    r.body("C23/ruled", Some(volume), two, |l| l.build());
    let circles = || {
        let mut l = Loft::new();
        for (i, r) in [10.0, 14.0, 8.0, 12.0, 10.0].into_iter().enumerate() {
            l.profile(&at(10.0 * i as f64).circle((0.0, 0.0), r).build().expect("circle"));
        }
        l
    };
    r.body("C23/smooth", None, circles, |l| l.build());
}

fn along_a_curve(r: &mut Report) {
    if !r.wants("C24") && !r.wants("C24/round") && !r.wants("C24/bar") {
        return;
    }
    let poles: Vec<Point> = vec![
        vec3(-12.0, 1.0, 0.0),
        vec3(-8.0, 3.0, -1.0),
        vec3(-3.0, -4.0, 1.0),
        vec3(1.0, 2.0, 4.0),
        vec3(5.0, 5.0, 1.0),
        vec3(9.0, 0.0, -2.0),
        vec3(12.0, 3.0, 0.0),
    ];
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 4.0, 4.0];
    let path = Path::along(&NurbsCurve::new(3, knots, poles, None).expect("path"));
    let f = path.start_frame();
    let f = Frame::from_zx(f.o, f.z, Vec3::Z.cross(f.z));
    let round = || Profile::on(f).circle((0.0, 0.0), 1.0).build().expect("circle");
    let bar = || Profile::on(f).rectangle((-1.0, -0.7), (1.0, 0.7)).build().expect("bar");
    let long = path.length();
    r.body("C24/round", Some(PI * long), round, |p| pipe(&p, &path));
    r.body("C24/bar", Some(2.8 * long), bar, |p| pipe(&p, &path));
}

fn helices(r: &mut Report) {
    let h = Helix::new(Frame::WORLD, 10.0, 4.0, 5.0);
    let wire = || Profile::on(h.start_frame()).circle((0.0, 0.0), 1.0).build().expect("circle");
    let volume = PI * 5.0 * (TAU * 10.0).hypot(4.0);
    r.body("C25/spring", Some(volume), wire, |p| coil(&p, &h));
    let h = Helix::new(Frame::WORLD, 10.0, 2.0, 10.0);
    let side = Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Z, z: -Vec3::Y };
    let corners = [(9.0, -0.8), (10.0, -0.3), (10.0, 0.3), (9.0, 0.8)];
    let ridge = || Profile::on(side).polygon(&corners).build().expect("ridge");
    // Area times the way of the centroid.
    let volume = TAU * 10.0 * (0.6 * 9.5 + 0.5 * (9.0 + 1.0 / 3.0));
    r.body("C25/thread", Some(volume), ridge, |p| coil(&p, &h));
}
