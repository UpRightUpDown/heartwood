//! Planes, cylinders, cones, balls and tori in positions that went wrong once:
//! touching, nearly touching, sharing a line or an apex, and of very different
//! size.

use heartwood::audit::{Rng, audit_body};
use heartwood::boolean::{Op, boolean, intersect, subtract, union};
use heartwood::convert::to_nurbs;
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use heartwood::mass::{mass, volume};
use heartwood::math::{Aabb, Frame, Transform, Vec3, powf, sin_cos, vec::vec2, vec::vec3};
use heartwood::primitives::{block, cone, cylinder, prism, sphere, torus};
use heartwood::query::{Side, contains};
use heartwood::sweep::{Path, Profile, SweepError, pipe, revolve};
use heartwood::topo::{Body, check};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const DEG: f64 = PI / 180.0;

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame::WORLD.at(vec3(x, y, z))
}

fn along(o: Vec3, z: Vec3) -> Frame {
    Frame::from_z(o, z)
}

/// The direction at an angle from z, towards an azimuth, in degrees.
fn dir(tilt: f64, azimuth: f64) -> Vec3 {
    let ((s, c), (sa, ca)) = (sin_cos(tilt * DEG), sin_cos(azimuth * DEG));
    vec3(s * ca, s * sa, c)
}

/// How far the edges of a body are from the faces beside them, at most.
fn off(b: &Body) -> f64 {
    let mut worst = 0.0f64;
    for (_, f) in b.faces() {
        for x in f.fins() {
            let g = &b.edge(x.edge).geom;
            for i in 0..=100 {
                let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / 100.0);
                worst = worst.max(f.surface.dist(p).abs());
            }
        }
    }
    worst
}

/// The volumes of the union, the common part and the difference of two bodies.
/// The results are sound, their edges lie on their faces, and the volumes add
/// up.
#[track_caller]
fn all(a: &Body, b: &Body) -> [f64; 3] {
    let v = [Op::Union, Op::Intersect, Op::Subtract].map(|op| {
        let c = boolean(a, b, op).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        check(&c, 1e-6).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        assert!(off(&c) < 1.2e-6, "{op:?}: an edge is {:e} off its face", off(&c));
        volume(&c)
    });
    let (x, y) = (volume(a), volume(b));
    // Surfaces closer than the tolerance count as one, which costs up to the
    // tolerance times their area.
    let slack = |v: f64| 1e-8 * v + 1e-6 * mass(a).area.min(mass(b).area);
    assert!((x + y - v[0] - v[1]).abs() < slack(x + y), "{x} and {y} give {v:?}");
    assert!((x - v[1] - v[2]).abs() < slack(x), "{x} and {y} give {v:?}");
    v
}

#[track_caller]
fn common(a: &Body, b: &Body, want: f64, tol: f64) {
    let v = all(a, b)[1];
    assert!((v - want).abs() < tol, "the common part has the volume {v} and not {want}");
}

/// The curves of two surfaces, how far their points are off either surface, and
/// how far outside the region they reach.
fn curves(a: &Surface, b: &Surface, region: &Aabb) -> (usize, f64, f64) {
    let SurfacePair::Meets { curves, .. } = intersect_surfaces(a, b, region, 1e-7) else {
        return (0, f64::INFINITY, 0.0);
    };
    let (mut worst, mut far) = (0.0f64, 0.0f64);
    for c in &curves {
        for i in 0..=1000 {
            let p = c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / 1000.0);
            worst = worst.max(a.dist(p).abs()).max(b.dist(p).abs());
            far = far.max(region.dist2(p).sqrt());
        }
    }
    (curves.len(), worst, far)
}

fn cube(o: Vec3, r: f64) -> Aabb {
    Aabb { min: o - Vec3::splat(r), max: o + Vec3::splat(r) }
}

/// Moves surfaces to a random position.
struct Turn(Transform, f64);

impl Turn {
    fn new(r: &mut Rng) -> Turn {
        let v = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5).unit();
        Turn(Transform::rotate(Vec3::ZERO, v, r.unit() * TAU), r.unit() * TAU)
    }
    /// The frame `f`, turned.
    fn put(&self, f: Frame) -> Frame {
        let (x, z) = (self.0.dir(f.x), self.0.dir(f.z));
        Frame { o: self.0.point(f.o), x, y: z.cross(x), z }
    }
    /// A direction square to z.
    fn side(&self) -> Vec3 {
        let (s, c) = sin_cos(self.1);
        vec3(c, s, 0.0)
    }
}

/// The apex of a cone that is nearly a cylinder is millions of times farther
/// away than the part of it that matters.
#[test]
fn cones_that_are_nearly_cylinders() {
    let ball = sphere(&at(10.0, 0.0, 25.0), 6.0);
    let rod = cylinder(&along(vec3(-20.0, 1.0, 25.0), Vec3::X), 3.0, 40.0);
    let straight = cylinder(&Frame::WORLD, 10.0, 50.0);
    let want = [&ball, &rod].map(|b| volume(&intersect(&straight, b).unwrap()));
    for taper in [1e-2, 1e-3, 1e-4, 1e-5, 1e-6] {
        let c = cone(&Frame::WORLD, 10.0, 10.0 + taper, 50.0);
        // The wall moves out by half the taper at the height of the ball.
        common(&c, &ball, want[0], 60.0 * taper + 1e-6);
        common(&c, &rod, want[1], 60.0 * taper + 1e-6);
    }
}

/// The tube around the axis that such an arc makes ends in a point there, which
/// no face can hold.
#[test]
fn an_arc_that_touches_the_axis_is_refused() {
    let plane = Frame::from_zx(Vec3::ZERO, -Vec3::Y, Vec3::X);
    let mut d = Profile::on(plane);
    d.circle((1.0, 0.0), 1.0);
    let round = d.build().unwrap();
    let mut d = Profile::on(plane);
    d.move_to((1.0, 1.0)).arc_through((0.0, 0.0), (1.0, -1.0)).close();
    let half = d.build().unwrap();
    for (p, angle) in [(&round, 1.0), (&round, PI), (&half, 1.0), (&half, PI), (&half, TAU)] {
        let e = revolve(p, Vec3::ZERO, Vec3::Z, angle).err();
        assert!(matches!(e, Some(SweepError::TouchesAxis(_))), "{e:?}");
    }
    // A whole turn of the circle has one face without edges, which needs no such point.
    let ring = revolve(&round, Vec3::ZERO, Vec3::Z, TAU).unwrap();
    assert!((volume(&ring) - 2.0 * PI * PI).abs() < 1e-12);
    // An arc that ends on the axis is the usual way to make a ball.
    let mut d = Profile::on(plane);
    d.move_to((0.0, -1.0)).arc_through((1.0, 0.0), (0.0, 1.0)).close();
    let ball = revolve(&d.build().unwrap(), Vec3::ZERO, Vec3::Z, TAU).unwrap();
    assert!((volume(&ball) - 4.0 / 3.0 * PI).abs() < 1e-12);
}

/// The sweep starts at one of 11 angles. A touch at just that angle was lost.
#[test]
fn a_touch_at_any_angle() {
    for k in 0..11 {
        let (s, c) = sin_cos(PI - TAU * (k as f64 + 0.137) / 11.0);
        let rod = cylinder(&Frame::from_zx(vec3(0.0, 0.0, -3.0), Vec3::Z, vec3(c, s, 0.0)), 1.0, 6.0);
        // Viviani's body, twice as large as usual.
        common(&rod, &sphere(&at(1.0, 0.0, 0.0), 2.0), 16.0 / 9.0 * (3.0 * PI - 4.0), 1e-9);
    }
}

#[test]
fn a_ring_and_a_plane_or_ball_a_hair_off_its_axis() {
    let ring = torus(&Frame::WORLD, 10.0, 2.0);
    // The part above the height 0.5 is a segment of a circle, turned.
    let segment = 4.0 * libm::acos(0.25) - 0.5 * libm::sqrt(3.75);
    for tilt in [0.0, 1e-10, 1e-9, 3e-9, 1e-8, 1e-7, 1e-6] {
        let f = Frame::from_zx(vec3(0.0, 0.0, 0.5), vec3(tilt, 0.0, 1.0), Vec3::X);
        let o = f.o - (f.x + f.y) * 20.0 - f.z * 10.0;
        let b = block(&Frame { o, ..f }, vec3(40.0, 40.0, 10.0));
        let v = all(&ring, &b)[2];
        assert!((v - 20.0 * PI * segment).abs() < 100.0 * tilt + 1e-6, "{tilt}: {v}");
    }
    let n = 4000;
    let slices = (0..n).map(|i| {
        let (s, c) = sin_cos(PI * (i as f64 + 0.5) / n as f64);
        let out = (10.0 + 2.0 * s).min((100.0 - 4.0 * c * c).sqrt());
        let inner = 10.0 - 2.0 * s;
        PI * (out * out - inner * inner).max(0.0) * 2.0 * s * PI / n as f64
    });
    let want: f64 = slices.sum();
    for d in [0.0, 1e-9, 3e-8, 1e-7, 1e-6] {
        common(&ring, &sphere(&at(d, 0.0, 0.0), 10.0), want, 1e-4);
    }
}

/// Next to a touch the direction of the common curve was rounding noise.
#[test]
fn volumes_next_to_a_touch_add_up() {
    let mut r = Rng::new(7);
    for _ in 0..6 {
        let t = Turn::new(&mut r);
        for (k, gap) in [(1.0, 0.0), (1.0, 1e-7), (100.0, 1e-8), (100.0, 1e-7)] {
            let ball = sphere(&t.put(Frame::WORLD), 2.0 * k);
            let o = t.side() * (k - gap) - Vec3::Z * (3.0 * k);
            let hole = cylinder(&t.put(Frame::WORLD.at(o)), k, 6.0 * k);
            let m = [Op::Subtract, Op::Intersect].map(|op| mass(&boolean(&ball, &hole, op).unwrap()));
            let miss = (volume(&ball) - m[0].volume - m[1].volume).abs();
            assert!(miss < 1e-10 * k * k * k, "{k}, {gap}: {miss}");
        }
    }
}

/// Points of a curve were off both surfaces, by up to thousands of millimetres.
#[test]
fn curves_next_to_a_near_crossing_stay_on_both_surfaces() {
    let mut r = Rng::new(7);
    for i in 0..60 {
        let t = Turn::new(&mut r);
        let e = t.side();
        for gap in [2.2e-10, 1e-8, -2.2e-10] {
            let rod = Surface::Cylinder { f: t.put(Frame::WORLD.at(e * (1.014 - 0.790 - gap))), r: 0.790 };
            let ball = Surface::Sphere { f: t.put(Frame::WORLD), r: 1.014 };
            let (_, d, far) = curves(&rod, &ball, &cube(Vec3::ZERO, 2.0));
            assert!(d < 1.1e-7 && far < 1.0, "rod in ball {i}, {gap}: {d}, {far}");
        }
        for gap in [7.6e-6, 1e-7, -1e-8, -1e-7] {
            for angle in [0.3, FRAC_PI_2] {
                let (s, c) = sin_cos(angle);
                let thick = Surface::Cylinder { f: t.put(Frame::WORLD), r: 2.488 };
                let z = Vec3::Z * c + Vec3::Z.cross(e) * s;
                let f = t.put(along(e * (2.488 - 0.793 - gap), z));
                let (_, d, _) = curves(&thick, &Surface::Cylinder { f, r: 0.793 }, &cube(Vec3::ZERO, 4.0));
                assert!(d < 1.1e-7, "rod in rod {i}, {gap}, {angle}: {d}");
            }
        }
        // A cone with a ruling that touches a ring.
        for (gap, r, side) in [(1e-6, 0.6, 1.0), (1e-8, 0.6, -1.0), (-1e-6, 3.0, -1.0)] {
            let ((s1, c1), (s2, c2), (s, c)) = (sin_cos(t.1 * 1.7), sin_cos(t.1 * 3.1), sin_cos(0.4));
            let ring = Surface::Torus { f: t.put(Frame::WORLD), major: 3.0, minor: 1.0 };
            let n = e * c1 + Vec3::Z * s1;
            let p = e * 3.0 + n * (1.0 + gap);
            let round = Vec3::Z.cross(e);
            let w = round * c2 + n.cross(round) * s2;
            let out = w * s - n * (side * c);
            let f = t.put(along(p - out * r, w * c + n * (side * s)));
            let (_, d, _) = curves(&ring, &Surface::Cone { f, r, sin: s, cos: c }, &cube(t.0.point(p), 1.0));
            assert!(d < 1.5e-7, "cone at ring {i}, {gap}, {side}: {d}");
        }
    }
}

#[test]
fn surfaces_of_very_different_size() {
    let n = vec3(0.3, 0.5, 0.8).unit();
    let small = cube(Vec3::ZERO, 1.5);
    let ball = |o: Vec3, r: f64| Surface::Sphere { f: Frame::WORLD.at(o), r };
    let rod = |o: Vec3, r: f64| Surface::Cylinder { f: along(o, n.any_perp()), r };
    for r in [1e2, 1e4, 1e6] {
        for (a, b) in [(ball(Vec3::ZERO, 1.0), ball(n * (r + 0.3), r)), (rod(Vec3::ZERO, 1.0), rod(n * (r + 0.3), r))] {
            for (a, b) in [(&a, &b), (&b, &a)] {
                let (n, d, _) = curves(a, b, &small);
                assert!(n > 0 && d < 1e-9, "{r}: {n} curves, {d} off");
            }
        }
        // A ball on a ring.
        let o = vec3(r + 0.3, 0.0, 0.2);
        let ring = Surface::Torus { f: Frame::WORLD, major: r, minor: 0.7 };
        let (n, d, _) = curves(&ball(o, 1.0), &ring, &cube(o, 1.5));
        assert!(n > 0 && d < 1e-9, "{r}: {n} curves, {d} off");
    }
}

#[test]
fn long_lines_meet_a_small_ring() {
    let ring = Surface::Torus { f: Frame::WORLD, major: 5.0, minor: 1.5 };
    let mut r = Rng::new(3);
    for _ in 0..60 {
        let mut u = || r.unit() - 0.5;
        let d = vec3(u(), u(), u()).unit();
        let p = vec3(8.0 * u(), 8.0 * u(), 2.0 * u());
        let count = |back: f64, t1: f64| {
            let line = Curve::Line { o: p - d * back, d };
            let z = curve_surface(&line, 0.0, t1, &ring, 1e-7);
            z.points().iter().filter(|z| z.crosses()).count()
        };
        let want = count(20.0, 40.0);
        for l in [1e4, 1e6, 1e7] {
            assert_eq!(count(0.7 * l, 1.4 * l), want, "a line of {l} mm");
        }
    }
}

/// Half of all posts with a draft were refused in the wall of a larger cylinder.
#[test]
fn drafted_posts_in_a_round_wall() {
    let wall = cylinder(&at(0.0, 0.0, -20.0), 200.0, 60.0);
    let o = Frame::WORLD.at(vec3(68.13053762155785, -188.03784151972573, 0.0));
    common(&cone(&o, 5.0, 4.302, 20.0), &wall, 677.485988519, 1e-6);
    let top = 5.0 - 20.0 * libm::tan(2.0 * DEG);
    let mut r = Rng::new(1);
    let mut first = None;
    for _ in 0..40 {
        let (s, c) = sin_cos(r.unit() * TAU);
        let v = volume(&subtract(&wall, &cone(&at(200.0 * c, 200.0 * s, 0.0), 5.0, top, 20.0)).unwrap());
        assert!((v - *first.get_or_insert(v)).abs() < 1e-6, "{v}");
    }
}

#[test]
fn rods_that_are_nearly_parallel() {
    // Two circles of radius 1 and 1.5 with their centres 1 apart, 10 high.
    let (r, q, d) = (1.0f64, 1.5f64, 1.0f64);
    let x = (d * d + r * r - q * q) / (2.0 * d);
    let part = |r: f64, x: f64| r * r * libm::acos(x / r) - x * libm::sqrt(r * r - x * x);
    let lens = part(r, x) + part(q, d - x);
    let a = cylinder(&Frame::WORLD, r, 10.0);
    for tilt in [0.0, 1e-9, 1e-8, 1e-7, 1e-6, 1e-5] {
        for way in [Vec3::X, Vec3::Y] {
            let b = cylinder(&along(vec3(1.0, 0.0, -1.0), Vec3::Z + way * tilt), q, 12.0);
            common(&a, &b, 10.0 * lens, 200.0 * tilt + 1e-7);
        }
    }
}

/// The part of a large ring that a small body can reach is a millionth of it.
#[test]
fn small_bodies_on_a_huge_ring() {
    for k in [1e2, 1e4, 1e6] {
        let ring = torus(&Frame::WORLD, k, 0.3 * k);
        let o = vec3(1.3 * k, 0.0, 0.0);
        // The wall is as good as flat there, and cuts them in the middle.
        let flat = 2.0 * k.recip();
        let post = cone(&along(o - Vec3::X, Vec3::X), 1.0, 0.6, 2.0);
        common(&post, &ring, PI / 3.0 * (1.0 + 0.8 + 0.64), 10.0 * flat);
        let ball = sphere(&Frame::WORLD.at(o), 0.7);
        common(&ball, &ring, 2.0 / 3.0 * PI * 0.343, 10.0 * flat);
        let small = torus(&Frame::WORLD.at(o), 1.8, 0.57);
        common(&small, &ring, PI * PI * 1.8 * 0.57 * 0.57, 40.0 * flat);
    }
    let ring = Surface::Torus { f: Frame::WORLD, major: 4769.0, minor: 1250.0 };
    let o = vec3(6019.0, 0.0, 0.0);
    for z in [Vec3::Z, Vec3::X, Vec3::Y, vec3(0.3, 0.5, 0.7).unit()] {
        let (n, d, _) = curves(&ring, &Surface::Torus { f: along(o, z), major: 1.8, minor: 0.57 }, &cube(o, 2.5));
        assert!(n > 0 && d < 1e-7, "{z:?}: {n} curves, {d} off");
    }
}

/// A wall that is parallel to a ruling cuts a cone in a parabola. On a cone that is
/// nearly a cylinder its vertex is kilometres away, and the moments of the flat face were
/// differences of numbers of that size.
#[test]
fn a_parabola_whose_vertex_is_far_away() {
    for k in [1e-3, 1e-5, 1e-6, 1e-7] {
        let body = cone(&Frame::WORLD, 3.0, 3.0 + 5.0 * k, 5.0);
        let up = vec3(k, 0.0, 1.0);
        let wall = block(&Frame::from_zx(vec3(2.0, -5.0, 0.0) - up, up, Vec3::X), vec3(5.0, 10.0, 7.0));
        // The part of the circle beyond the wall, over the height.
        let piece = |z: f64| {
            let (r, d) = (3.0 + k * z, 2.0 + k * z);
            r * r * (d / r).acos() - d * (r * r - d * d).sqrt()
        };
        let want = 5.0 / 6.0 * (piece(0.0) + 4.0 * piece(2.5) + piece(5.0));
        common(&body, &wall, want, 1e-9);
        let c = intersect(&body, &wall).unwrap();
        // Mirrored in y, and as good as the same from below as from above.
        let m = mass(&c);
        assert!(m.centroid.y.abs() < 1e-9, "{k}: {:?}", m.centroid);
        assert!((m.centroid.z - 2.5).abs() < 5.0 * k + 1e-9, "{k}: {:?}", m.centroid);
    }
}

/// The cap of the thinner rod touches the wall of the thicker one, so closely that
/// rounding tells where the edges end there. A straight edge of a hundredth of a
/// millimetre across the wall was taken for one along the axis, which has no share in
/// the volume.
#[test]
fn a_short_straight_edge_across_a_cylinder() {
    let thick = cylinder(&Frame::from_zx(vec3(1.0, 1.0, 3.0), Vec3::Y, Vec3::Z), 2.0, 2.0);
    let thin = cylinder(&at(0.0, 1.0, 1.0), 1.0, 4.0);
    let bar = block(&at(0.0, 1.0, 2.0), vec3(1.0, 1.0, 3.0));
    // Over the thin rod: the height of the wall of the thick one, from x = 0 to 1.
    let want = {
        let f = |x: f64| (1.0 - x * x).sqrt() * (1.0 + (4.0 - (x - 1.0) * (x - 1.0)).sqrt());
        // With x = sin u the root at 1 is gone, and the midpoint rule converges fast.
        let n = 20000;
        let h = FRAC_PI_2 / n as f64;
        (0..n).map(|i| (i as f64 + 0.5) * h).map(|u| f(u.sin()) * u.cos() * h).sum::<f64>()
    };
    for i in 0..60 {
        let z = vec3(0.3, -0.5, 0.8).unit();
        let turn = Transform::rotate(Vec3::ZERO, z, 0.1 * i as f64);
        let turn = turn.after(&Transform::translate(vec3(0.3, 0.1 * i as f64, -0.7)));
        let [a, b, c] = [&thick, &thin, &bar].map(|b| b.transformed(&turn));
        let c = intersect(&c, &intersect(&a, &b).unwrap()).unwrap();
        check(&c, 1e-6).unwrap();
        assert!((volume(&c) - want).abs() < 1e-8, "{i}: {:e}", volume(&c) - want);
    }
}

/// Two links of a chain. The centre of each ring lies on the centre circle of the other
/// or in its hole, and where the first is the case the direction from one to the other
/// vanishes. That once passed for a joint of two bends, and no curve was found.
#[test]
fn a_ring_through_the_centre_of_another() {
    for other in [2.0, 3.0] {
        let a = torus(&Frame::from_zx(vec3(1.0, 3.0, 0.0), Vec3::Y, Vec3::Z), 2.0, 1.0);
        let b = torus(&Frame::from_zx(vec3(1.0, 3.0 - other, 0.0), Vec3::X, Vec3::Y), other, 1.0);
        for turn in [Transform::IDENTITY, Transform::rotate(Vec3::ZERO, vec3(0.3, -0.5, 0.8).unit(), 0.9)] {
            let (a, b) = (a.transformed(&turn), b.transformed(&turn));
            let (v, w) = (all(&a, &b), all(&b, &a));
            assert!((v[0] - w[0]).abs() < 1e-6 && (v[1] - w[1]).abs() < 1e-6, "{v:?} {w:?}");
            assert!(v[1] > 1.0, "{v:?}");
        }
    }
}

/// Runs a hundredth of a millimetre apart once took half a minute.
#[test]
fn a_pipe_that_comes_back_close_beside_itself() {
    for gap in [0.1, 0.01, 0.001] {
        let mut d = Profile::on(Frame::from_zx(Vec3::ZERO, Vec3::X, Vec3::Y));
        d.rectangle((-1.0, -1.0), (1.0, 1.0));
        let w = 2.0 + gap;
        let mut path = Path::start(Vec3::ZERO);
        path.line_to(vec3(40.0, 0.0, 0.0)).line_to(vec3(40.0, w, 0.0)).line_to(vec3(0.0, w, 0.0));
        let start = std::time::Instant::now();
        let b = pipe(&d.build().unwrap(), &path).unwrap();
        assert!((volume(&b) - 4.0 * (80.0 + w)).abs() < 1e-9, "{}", volume(&b));
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    }
}

/// Flat faces that are flush but for a few nanometres. A point of one was not
/// found in the other, and the block counted as outside.
#[test]
fn a_block_sunk_flush_into_a_cylinder() {
    let rod = cylinder(&Frame::WORLD, 2.0, 5.0);
    for gap in [0.0, 1e-10, 7e-9, 5e-8, 9e-8] {
        for up in [gap, -gap] {
            let f = Frame::from_zx(vec3(0.3, -0.8, 5.0 + up), -Vec3::Z, vec3(-1.0, 1.0, 0.0));
            common(&rod, &block(&f, vec3(1.2, 1.5, 2.0)), 3.6, 1e-6);
        }
    }
}

/// A cone from its apex along `d`, between two distances on its axis.
fn tip(p: Vec3, d: Vec3, half: f64, from: f64, to: f64) -> Body {
    let t = libm::tan(half * DEG);
    cone(&along(p + d.unit() * from, d), from * t, to * t, to - from)
}

/// Pairs in which a cone's apex lies on the other surface, or a ruling in both.
/// The volumes of the common parts were counted along lines, and 1.729218 comes
/// from OpenCASCADE.
fn apexes() -> Vec<(&'static str, Body, Body, f64)> {
    let ball = || sphere(&Frame::WORLD, 1.0);
    let rod = || cylinder(&at(0.0, 0.0, -3.0), 1.0, 6.0);
    let on_ball = |t: f64, half: f64| tip(Vec3::Z, -dir(t, 20.0), half, 0.0, 3.0);
    let on_rod = |t: f64, half: f64| {
        let ((s, c), (sa, ca)) = (sin_cos(t * DEG), sin_cos(0.4));
        tip(Vec3::X, -vec3(c, s * sa, s * ca), half, 0.0, 3.0)
    };
    let shared = |a: f64| tip(vec3(1.0, 0.0, -2.0), dir(25.0, a), 25.0, 0.0, 3.5);
    let wall = || cylinder(&at(0.0, 0.0, -30.0), 5.0, 60.0);
    let post = |a: f64| tip(vec3(5.0, 0.0, -30.0), dir(5.0, a), 5.0, 20.0, 45.0);
    let one = |half: f64| tip(Vec3::ZERO, Vec3::Z, half, 0.0, 2.0);
    let two = |t: f64, half: f64| tip(Vec3::ZERO, dir(t, 10.0), half, 0.0, 2.0);
    let lean = || tip(vec3(0.0, 0.0, -2.0), dir(25.0, 180.0), 25.0, 0.0, 4.0);
    let other = |a: f64| tip(vec3(0.0, 0.0, -1.0), dir(20.0, a), 20.0, 0.0, 3.0);
    vec![
        ("ball, straight", ball(), on_ball(0.0, 30.0), 1.8325957),
        ("ball, tilted 10", ball(), on_ball(10.0, 30.0), 1.7619959),
        ("ball, tilted 30", ball(), on_ball(30.0, 30.0), 1.2753277),
        ("ball, cusp", ball(), on_ball(60.0, 30.0), 0.3763366),
        ("ball, node", ball(), on_ball(60.0, 45.0), 0.9833417),
        ("ball, tilted 80", ball(), on_ball(80.0, 30.0), 0.0800957),
        ("rod, straight", rod(), on_rod(0.0, 30.0), 2.2672492),
        ("rod, tilted 10", rod(), on_rod(10.0, 30.0), 2.3593567),
        ("rod, cusp", rod(), on_rod(60.0, 30.0), 4.4452115),
        ("rod, node", rod(), on_rod(70.0, 45.0), 6.7813215),
        ("one apex, equal", one(30.0), two(40.0, 30.0), 0.6073332),
        ("one apex", one(30.0), two(30.0, 20.0), 0.4765858),
        ("one apex, inside", one(30.0), two(10.0, 20.0), 1.0878339),
        ("one apex, apart", one(25.0), two(50.0, 25.0), 0.0),
        ("shared ruling, rod 90", rod(), shared(90.0), 1.729218),
        ("shared ruling, rod 130", rod(), shared(130.0), 4.2149940),
        ("shared ruling, rod 50", rod(), shared(50.0), 0.3415118),
        ("touch along a ruling, rod", rod(), shared(180.0), 6.9083547),
        ("touch from outside, rod", rod(), shared(0.0), 0.0),
        ("post in a wall 90", wall(), post(90.0), 181.3192770),
        ("post in a wall 130", wall(), post(130.0), 444.2892350),
        ("post in a wall 180", wall(), post(180.0), 666.2908372),
        ("shared ruling, cones 80", lean(), other(80.0), 0.8616169),
        ("shared ruling, cones 130", lean(), other(130.0), 2.6184125),
        ("touch along a ruling, cones", lean(), other(180.0), 3.7456235),
    ]
}

#[test]
fn cones_with_their_apex_on_the_other_surface() {
    let t = Transform::rotate(Vec3::ZERO, vec3(0.3, -0.5, 0.7).unit(), 1.234);
    let t = Transform::translate(vec3(3.0, -7.0, 11.0)).after(&t);
    for (name, a, b, want) in apexes() {
        for (a, b) in [(&a, &b), (&b, &a), (&a.transformed(&t), &b.transformed(&t))] {
            println!("{name}");
            common(a, b, want, 1e-6 * want + 1e-7);
            for op in [Op::Intersect, Op::Subtract] {
                audit_body(&boolean(a, b, op).unwrap()).unwrap_or_else(|e| panic!("{name}, {op:?}: {e}"));
            }
        }
    }
}

/// The same with the apex a little off the other surface, on both sides of it
/// and of the tolerance.
#[test]
fn cones_with_their_apex_close_to_the_other_surface() {
    for (name, a, b, want) in apexes() {
        for d in [1e-12, 1e-10, 1e-8, 9e-8, 1.1e-7, 1e-6, 1e-5] {
            for way in [vec3(0.6, 0.1, 0.8), vec3(-0.6, -0.1, -0.8)] {
                println!("{name}, moved by {d:e} towards {way:?}");
                let b = b.transformed(&Transform::translate(way * d));
                common(&a, &b, want, 1e-6 * want + 100.0 * d + 1e-6);
            }
        }
    }
}

/// The volume of a face took the angle around the apex from quadrature, which
/// cannot see an edge that passes it by a tenth of a micrometre.
#[test]
fn a_cone_that_lies_along_the_wall_of_another() {
    let a = cone(&Frame::WORLD, 0.9557344166416744, 0.8412473812625962, 6.0);
    let z = vec3(0.1476815890818991, 0.47060297265621176, -0.8698982643811758);
    let o = vec3(-0.5383098474356394, -1.7153808775252375, 6.061880601073702);
    let b = cone(&along(o, z), 3.0, 0.0, 5.534513496827963);
    common(&a, &b, 9.4512612, 1e-6);
    let u = union(&a, &b).unwrap();
    assert!((volume(&u) - 57.9478690).abs() < 1e-5, "{}", volume(&u));
}

/// Asks both orders of two solids for their common part, and whether a point that is
/// clearly in both is in it.
#[track_caller]
fn in_common(a: &Body, b: &Body, p: Vec3) {
    for (x, y) in [(a, b), (b, a)] {
        let c = intersect(x, y).unwrap();
        audit_body(&c).unwrap();
        assert_eq!(contains(&c, p, 0.0), Side::In, "{p:?}");
    }
}

/// An outside audit found the common part empty, because the curve was lost next to
/// an apex 10,000 radii away.
#[test]
fn a_ball_on_the_wall_of_a_slender_cone() {
    let ball = sphere(&at(10.0, 0.0, 10.0), 1.0);
    for wider in [1.0, 0.1, 0.02, 0.01, 0.005, 0.002, 0.0002] {
        in_common(&cone(&Frame::WORLD, 10.0, 10.0 + wider, 20.0), &ball, vec3(9.5, 0.0, 10.0));
    }
}

/// The same audit: the circle in which the two meet was measured from the centre of
/// the large ball, where its place is rounded to more than its size.
#[test]
fn a_tiny_ball_on_a_huge_one() {
    for (huge, tiny) in
        [(1e6, 1e-3), (1e5, 1e-3), (1e4, 1e-3), (1e3, 1e-3), (1e6, 1e-2), (1e6, 0.1), (1e6, 1.0)]
    {
        let (a, b) = (sphere(&Frame::WORLD, huge), sphere(&at(huge, 0.0, 0.0), tiny));
        in_common(&a, &b, vec3(huge - 0.5 * tiny, 0.0, 0.0));
    }
}

/// Two lenses, one so flat that only a coarse tolerance is sure of it, and one that a
/// coarse tolerance takes for a touch. The second one may not go missing.
#[test]
fn a_flat_lens_beside_a_flatter_one() {
    let two = |x: f64, y: f64| {
        union(&sphere(&at(x, 0.0, 0.0), 10.0), &sphere(&at(y, 50.0, 0.0), 10.0)).unwrap()
    };
    let (a, b) = (two(0.0, 0.0), two(20.0 - 1.05e-7, 20.0 - 8e-7));
    let p = vec3(10.0 - 4e-7, 50.0, 0.0);
    if let Ok(c) = intersect(&a, &b) {
        assert_eq!(contains(&c, p, 0.0), Side::In);
    }
}

/// A ball as thick as the tube of a ring fills it only when its centre is on the
/// centre circle. A millionth beside it, the two cross along curves that hug the
/// circle where they would touch.
#[test]
fn a_ball_a_little_beside_the_middle_of_a_tube() {
    let ring = torus(&Frame::WORLD, 10.0, 1.0);
    for k in 2..=12 {
        let h = powf(10.0, -7.0 + 0.5 * k as f64);
        let ball = sphere(&at(10.0, 0.0, h), 1.0);
        let p = vec3(10.0, 0.0, 1.0 + 0.5 * h);
        for (op, want) in [(Op::Union, Side::In), (Op::Intersect, Side::Out)] {
            let c = boolean(&ring, &ball, op).unwrap();
            audit_body(&c).unwrap();
            assert_eq!(contains(&c, p, 0.0), want, "{op:?} with the ball {h:e} higher");
        }
    }
}

/// Two rods that meet at a millionth of a radian, millions of radii away. The curve
/// was right where it was measured and off both of them at its ends.
#[test]
fn ends_of_long_curves_are_on_both_surfaces() {
    let a = Surface::Cylinder { f: Frame::WORLD, r: 1.0 };
    let b = Surface::Cylinder { f: along(Vec3::ZERO, vec3(1e-6, 0.0, 1.0)), r: 2.0 };
    let region = Aabb { min: vec3(-1.0, -1.0, -4e6), max: vec3(1.0, 1.0, 4e6) };
    let (n, off, _) = curves(&a, &b, &region);
    assert!(n > 0 && off < 1e-7, "{n} curves, {off:e} off");
}

/// A rod as thin as a hair through the tube of a ring cuts out two tiny loops. Too
/// thin to tell, it is refused, and it never goes missing.
#[test]
fn hairs_through_a_ring() {
    let ring = Surface::Torus { f: Frame::WORLD, major: 10.0, minor: 3.0 };
    let region = Aabb { min: vec3(-13.0, -13.0, -20.0), max: vec3(13.0, 13.0, 20.0) };
    for (x, z) in [(10.0, Vec3::Z), (9.0, vec3(0.3, 0.2, 1.0).unit())] {
        for k in 0..=14 {
            let r = powf(10.0, -0.5 * k as f64);
            let rod = Surface::Cylinder { f: along(vec3(x, 0.0, 0.0), z), r };
            match intersect_surfaces(&ring, &rod, &region, 1e-7) {
                SurfacePair::Meets { .. } => {
                    let (n, off, _) = curves(&ring, &rod, &region);
                    assert!(n == 2 && off < 1e-7, "{r:e}: {n} curves, {off:e} off");
                }
                _ => assert!(r < 5e-6, "{r:e} is thick enough"),
            }
        }
    }
}

/// Two cones of the same angle side by side meet in one hyperbola, however far they are
/// apart. Every line on one of them meets the other only once, and the second time at
/// infinity.
#[test]
fn cones_of_one_angle_side_by_side() {
    let taper = |o: Vec3| Surface::cone(at(o.x, o.y, o.z), 1.0, 0.6435);
    for i in 0..24 {
        for k in 0..=11 {
            let d = dir(90.0, 15.0 * i as f64 + 0.3) * powf(10.0, -0.5 * k as f64);
            let (a, b) = (taper(Vec3::ZERO), taper(d + vec3(0.0, 0.0, 0.7 * d.x)));
            // The turning point of the hyperbola is close to the two apexes.
            let (n, off, _) = curves(&a, &b, &cube(Vec3::ZERO, 3.0));
            assert!(n == 1 && off < 1e-7, "{d:?}: {n} curves, {off:e} off");
        }
    }
}

/// Two cones that have parallel lines, beside each other. On the way to them both roots
/// go to infinity together, and rounding made dozens of curves of that place.
#[test]
fn cones_with_parallel_lines() {
    let mut r = Rng::new(3);
    let (sin, cos) = sin_cos(0.6435 - 0.4);
    for _ in 0..16 {
        let t = Turn::new(&mut r);
        for k in 0..=7 {
            let h = powf(10.0, -2.0 - 0.5 * k as f64);
            let a = Surface::cone(t.put(Frame::WORLD), 0.0, 0.6435);
            let b = Surface::cone(t.put(along(vec3(0.0, h, 0.0), vec3(sin, 0.0, cos))), 0.0, 0.4);
            let (n, off, _) = curves(&a, &b, &cube(Vec3::ZERO, 3.0));
            assert!(n == 1 && off < 1e-7, "{h:e} beside: {n} curves, {off:e} off");
        }
    }
}

/// A slender cone that shares the apex and one line with a wider one, moved by a hair.
/// The boolean dropped the curve in which they cross when the edges knew nothing of it,
/// and the tip that sticks out stayed on.
#[test]
fn cones_with_almost_one_apex() {
    let (outer, inner) = (0.6435011087932844, 0.4);
    let ((so, co), (si, ci)) = (sin_cos(outer), sin_cos(inner));
    let (sin, cos) = sin_cos(outer - inner);
    let z = vec3(sin, 0.0, cos);
    let wide = cone(&Frame::WORLD, 0.0, 4.0 * so / co, 4.0);
    // How deep a point near the apex `o` is inside of a cone.
    let depth = |p: Vec3, o: Vec3, z: Vec3, (s, c): (f64, f64)| {
        let q = p - o;
        q.dot(z) * s - q.reject(z).norm() * c
    };
    let mut r = Rng::new(7);
    for k in 0..=6 {
        for way in [Vec3::X, -Vec3::X, Vec3::Y, vec3(0.48, 0.6, 0.64), vec3(-0.48, 0.6, -0.64)] {
            let h = powf(10.0, -5.5 + 0.25 * k as f64);
            let o = way * h;
            let slim = cone(&along(o, z), 0.0, 2.0 * si / ci, 2.0);
            let t = Transform::rotate(vec3(3.0, 4.0, -5.0), vec3(0.3, -0.7, 0.5), 1.1);
            let [Ok(c), Ok(turned)] =
                [intersect(&wide, &slim), intersect(&wide.transformed(&t), &slim.transformed(&t))]
            else {
                continue;
            };
            for _ in 0..500 {
                let p = vec3(r.unit() - 0.3, r.unit() - 0.5, r.unit() - 0.2) * (8.0 * h);
                let d = [depth(p, Vec3::ZERO, Vec3::Z, (so, co)), depth(p, o, z, (si, ci))];
                if d[0].abs().min(d[1].abs()) > 2e-6 {
                    let want = if d[0].min(d[1]) > 0.0 { Side::In } else { Side::Out };
                    assert_eq!(contains(&c, p, 0.0), want, "moved by {o:?}, at {p:?}, {d:?} deep");
                    let q = t.point(p);
                    assert_eq!(contains(&turned, q, 0.0), want, "turned, moved by {o:?}, at {p:?}, {d:?} deep");
                }
            }
        }
    }
}

/// Such a cone turned by a hair stays within the larger tolerances of the other one from
/// where they last cross to where the next branch comes from infinity. Both ends of the
/// curve ran on into that gap, over each other.
#[test]
fn a_gap_that_runs_off_to_infinity() {
    let (outer, inner) = (0.6435011087932844, 0.4);
    let ((so, co), (si, ci), (s, c)) = (sin_cos(outer), sin_cos(inner), sin_cos(outer - inner));
    for (k, h) in [(1, 1e-3), (2, 1e-3), (3, -1e-3)] {
        let t = Transform::rotate(vec3(3.0, 4.0, -5.0), vec3(0.3, -0.7, 0.5), k as f64);
        let m = t.after(&Transform::rotate(vec3(so, 0.0, co), Vec3::Z, h));
        let wide = Surface::Cone { f: along(t.point(Vec3::ZERO), t.dir(Vec3::Z)), r: 0.0, sin: so, cos: co };
        let slim =
            Surface::Cone { f: along(m.point(Vec3::ZERO), m.dir(vec3(s, 0.0, c))), r: 0.0, sin: si, cos: ci };
        for tol in [1e-7, 1e-6, 1e-5] {
            let SurfacePair::Meets { curves, singular } =
                intersect_surfaces(&wide, &slim, &cube(t.point(Vec3::Z), 1.0), tol)
            else {
                panic!("nothing at {tol:e}");
            };
            assert!(singular.is_empty() && curves.len() == 1, "{} curves at {tol:e}", curves.len());
        }
    }
}

/// Two rings that are nearly the same stand at a tiny angle where they cross. The
/// curves were cut into tens of thousands of pieces there.
#[test]
fn nearly_equal_rings_need_few_nodes() {
    let ring = |f: Frame, minor: f64| Surface::Torus { f, major: 2.0, minor };
    let a = ring(Frame::WORLD, 0.7);
    for k in 2..=12 {
        let h = powf(10.0, -0.5 * k as f64);
        for b in [ring(at(h, 0.0, 0.0), 0.7), ring(along(Vec3::ZERO, vec3(h, 0.0, 1.0).unit()), 0.7)] {
            let SurfacePair::Meets { curves, .. } = intersect_surfaces(&a, &b, &cube(Vec3::ZERO, 3.0), 1e-7)
            else {
                continue;
            };
            let nodes = curves.iter().map(|c| if let Curve::Section(s) = &c.curve { s.nodes.len() } else { 0 });
            let n: usize = nodes.sum();
            assert!(n < 4000, "{n} nodes for rings {h:e} apart");
        }
    }
}

/// The wall of a cone and a rod along it, turned by a hair and not quite touching it,
/// come within the tolerance of each other twice. The curve between was cut close to
/// the contact, at a point of the other branch, and jumped there. All its points were on
/// both surfaces, so that nothing but the volumes told, which were up to 0.01 off.
#[test]
fn a_rod_along_the_wall_of_a_cone() {
    let a = cone(&Frame::WORLD, 2.0, 5.0, 4.0);
    let (wall, out) = (vec3(0.6, 0.0, 0.8), vec3(0.8, 0.0, -0.6));
    for r in [1.0, 2.0, 3.0] {
        for lift in [1e-8, -1e-8] {
            for turn in [3e-3, 2e-3, 1e-3] {
                let z = (wall + Vec3::Y * turn).unit();
                let touch = vec3(2.0, 0.0, 0.0) + wall * 2.0;
                let b = cylinder(&along(touch - out * (r - lift) - z * 1.5, z), r, 3.0);
                all(&a, &b);
            }
        }
    }
}

/// Newton's method halved its steps where the distance to one of two surfaces grew. Where
/// they are nearly the same that is so on the way to the curve, and it stopped halfway.
#[test]
fn rods_that_are_nearly_the_same() {
    let mut r = Rng::new(5);
    let rod = |f: Frame| Surface::Cylinder { f, r: 0.5 };
    for tilt in [1e-5, 3e-6, 1e-6] {
        for shift in [0.0, 1e-6, 3e-6] {
            for turned in 0..4 {
                let t = if turned > 0 { Turn::new(&mut r) } else { Turn(Transform::rotate(Vec3::ZERO, Vec3::Z, 0.0), 0.0) };
                let b = along(vec3(0.6 * shift, 0.8 * shift, 0.0), vec3(tilt, 0.0, 1.0).unit());
                let (n, off, _) = curves(&rod(t.put(Frame::WORLD)), &rod(t.put(b)), &cube(Vec3::ZERO, 8.0));
                assert!(n >= 2 && off < 1e-12, "tilt {tilt:e}, shift {shift:e}: {n} curves, {off:e} off");
            }
        }
    }
}

/// Surfaces whose frames lie far from where they meet, or that meet at a tiny angle. The
/// place was read at the origin of a frame, or it came from a difference of nearly equal
/// numbers, and the curves were up to 0.002 off.
#[test]
fn surfaces_with_far_origins_or_tiny_angles() {
    let mut r = Rng::new(9);
    let mut bad = vec![];
    for turned in 0..6 {
        let t = if turned > 0 { Turn::new(&mut r) } else { Turn(Transform::rotate(Vec3::ZERO, Vec3::Z, 0.0), 0.0) };
        let turn = |s: Surface| match s {
            Surface::Plane(f) => Surface::Plane(t.put(f)),
            Surface::Cylinder { f, r } => Surface::Cylinder { f: t.put(f), r },
            Surface::Cone { f, r, sin, cos } => Surface::Cone { f: t.put(f), r, sin, cos },
            s => s,
        };
        let mut test = |name: &str, a: Surface, b: Surface, size: f64| {
            let (a, b) = (turn(a), turn(b));
            for (a, b) in [(&a, &b), (&b, &a)] {
                let (n, off, _) = curves(a, b, &cube(Vec3::ZERO, size));
                // Axes within a tenth of the tolerance count as one.
                if n == 0 || off > 1.1e-8 {
                    bad.push(format!("{name}, {turned}: {n} curves, {off:e} off"));
                }
            }
        };
        // A plane that is square to an axis up to a hair, and starts 10 m away.
        let tilted = |tilt: f64| Surface::Plane(along(vec3(1e4, 0.0, -1e4 * tilt), vec3(tilt, 0.0, 1.0).unit()));
        let rod = |f: Frame, r: f64| Surface::Cylinder { f, r };
        test("plane and rod", tilted(4e-11), rod(at(0.0, 0.0, 3.0), 50.0), 60.0);
        test("plane and cone", tilted(1e-10), Surface::cone(at(0.0, 0.0, -0.1), 0.1, 1.1), 2.0);
        // Two axes that are one at the far origin of the second, but not here.
        let far = along(vec3(0.0, 0.0, -2500.0), vec3(7e-11, 0.0, 1.0).unit());
        test("two cones", Surface::cone(Frame::WORLD, 5.0, 0.4), Surface::cone(far, 30.0, -0.01), 10.0);
        test("cone and rod", Surface::cone(Frame::WORLD, 5.0, 0.4), rod(far, 5.0), 10.0);
        // Planes that meet at an angle of 2e-9.
        let steep = Surface::Plane(along(vec3(500.0, 30.0, 600.0), vec3(2e-9, 0.0, 1.0).unit()));
        test("two planes", Surface::Plane(at(400.0, -300.0, 600.0)), steep, 1000.0);
        // The ellipse of a plane along a slender cone.
        let slender = Surface::cone(at(0.0, 0.0, 0.0), 3.2, 1.2e-5);
        let slope = Surface::Plane(along(vec3(1.0, 0.0, 0.0), vec3(1.0, 0.0, 2.1e-5).unit()));
        test("plane and slender cone", slope, slender, 1e4);
        // The hyperbola of a plane through a cone that is nearly flat, once close beside
        // its apex and with the region far to the side, once at a large size.
        let flat = Surface::cone(at(3e4, 0.0, 700.0), 0.0, FRAC_PI_2 - 1.2e-5);
        let beside = Surface::Plane(along(vec3(3e4, 1.2e-7, 700.0), vec3(0.0, 0.85, 0.52).unit()));
        test("plane beside the apex of a flat cone", beside, flat, 5e4);
        let flat = Surface::cone(at(9e5, 0.0, 0.0), 8e4, FRAC_PI_2 - 1.2e-6);
        let upright = Surface::Plane(along(vec3(1e5, 0.0, 0.0), vec3(0.8, 0.57, 0.19).unit()));
        test("plane and large flat cone", upright, flat, 6e5);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// A rod cut by a ring in a slender S: the curve starts and ends along its chord, and in
/// the middle it was 0.2 beside the cubic between two nodes. Only one of three turning
/// points was found, and the next cut beside them went missing without an error.
#[test]
fn a_ring_that_cuts_a_rod_in_an_s() {
    let rod = cylinder(&along(Vec3::ZERO, Vec3::Y), 7.04145, 11.0925);
    let o = vec3(-4.40334, 3.4417, 12.9324);
    let ring = torus(&Frame::from_zx(o, -Vec3::X, Vec3::Y), 6.7667, 4.5853);
    let body = union(&rod, &ring).unwrap();
    let whole = volume(&body);
    for x in [0.12, 0.15] {
        for y in [3.2, 3.36, 3.53] {
            // A small ball on the wall, clear of the ring.
            let p = vec3(x, y, (7.04145f64 * 7.04145 - x * x).sqrt());
            let q = p - o;
            let rho = (q.y * q.y + q.z * q.z).sqrt() - 6.7667;
            assert!((rho * rho + q.x * q.x).sqrt() > 4.5853 + 0.02);
            let ball = sphere(&Frame::WORLD.at(p), 0.02);
            let want = volume(&intersect(&rod, &ball).unwrap());
            let cut = subtract(&body, &ball).unwrap_or_else(|e| panic!("at {x}, {y}: {e}"));
            check(&cut, 1e-6).unwrap();
            assert!((whole - volume(&cut) - want).abs() < 1e-9, "at {x}, {y}: {want} and not {}", whole - volume(&cut));
        }
    }
}

/// An edge can start more than a whole turn after the first point of its closed curve,
/// when the solid it comes from was cut before. The face between such edges was laid out
/// without the nodes, and one point in sixteen got the wrong side.
#[test]
fn an_edge_that_starts_in_the_second_turn_of_its_curve() {
    let ring = torus(&along(vec3(4.0, 1.0, 4.0), Vec3::X), 2.0, 1.0);
    let foot = Frame::from_zx(vec3(2.0, 0.0, 0.0), Vec3::X, Vec3::Y);
    let wedge = prism(&foot, &[vec2(0.0, 0.0), vec2(4.0, 3.0), vec2(4.0, 4.0)], 3.0);
    let body = union(&subtract(&ring, &wedge).unwrap(), &wedge).unwrap();
    let mut r = Rng::new(3);
    for _ in 0..2000 {
        let p = vec3(1.0 + 6.0 * r.unit(), -3.0 + 8.0 * r.unit(), 8.0 * r.unit());
        let q = p - vec3(4.0, 1.0, 4.0);
        let rho = (q.y * q.y + q.z * q.z).sqrt() - 2.0;
        let deep = 1.0 - (rho * rho + q.x * q.x).sqrt();
        let side = contains(&wedge, p, 1e-6);
        if deep.abs() < 1e-6 || matches!(side, Side::On(_)) {
            continue;
        }
        let want = if deep > 0.0 || side == Side::In { Side::In } else { Side::Out };
        assert_eq!(contains(&body, p, 0.0), want, "at {p:?}");
    }
}

/// Crossing rods whose radii differ by 0.2 to 1 tolerances. Their two loops pass each
/// other closely twice. They were joined there, and one of the four arcs was 0.006 too
/// long, which neither `check` nor the audit saw.
#[test]
fn crossing_rods_of_almost_one_size() {
    let mut r = Rng::new(11);
    let found = (vec3(-0.8139993921669708, -2.429201055396807, -2.1976366406640553),
        vec3(-0.7175568317259043, 0.3747958395613925, -0.5870607054563889));
    for i in 0..12 {
        let (o, z) = if i == 0 {
            found
        } else {
            let mut v = || vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
            (v() * 10.0, v())
        };
        let f = along(o, z);
        for d in [0.0, 1e-8, 3e-8, 1e-7, 2e-7, 1e-6] {
            let rod = |z: Vec3, r: f64| cylinder(&along(o - z * 5.0, z), r, 10.0);
            let (a, b) = (rod(f.z, 2.0 + d), rod(f.x, 2.0));
            // The common part of two rods of radius 2, and how it grows with one of them.
            let want = 128.0 / 3.0 + 32.0 * d;
            for (op, want) in [
                (Op::Intersect, want),
                (Op::Union, volume(&a) + volume(&b) - want),
                (Op::Subtract, volume(&a) - want),
            ] {
                let m = mass(&boolean(&a, &b, op).unwrap());
                assert!((m.volume - want).abs() < 2e-6 && m.error < 1e-7, "{i} {d} {op:?}: {m:?} for {want}");
            }
        }
    }
}

/// Cones with a common apex meet in rulings, where nothing but the leading term of the
/// equation has a sign.
#[test]
fn cones_with_a_common_apex() {
    for (one, two, lean) in [
        (0.5, 0.5, 0.22), (0.4, 0.7, 0.5), (1.0, 0.6, 0.7), (1.2, 1.0, 0.7), (0.5, 0.5, 0.75),
        (0.4, 0.7, 0.9), (1.0, 0.6, 1.3), (1.2, 1.0, 1.7),
    ] {
        for f in [Frame::WORLD, along(vec3(3.2542742, -1.7963133, -1.626798), vec3(0.3, -0.7, 0.5))] {
            for lift in [0.0, 1e-8, 1e-6] {
                let cut = |half: f64| 5.0 * sin_cos(half).0 / sin_cos(half).1;
                let (s, c) = sin_cos(lean);
                let g = along(f.o + f.z * lift, f.z * c + f.x * s);
                let (a, b) = (cone(&f, 0.0, cut(one), 5.0), cone(&g, 0.0, cut(two), 5.0));
                let part = |a: &Body, b: &Body, op| {
                    let body = boolean(a, b, op).unwrap_or_else(|e| panic!("{one} {two} {lean} {lift} {op:?}: {e}"));
                    check(&body, 1e-7).unwrap();
                    volume(&body)
                };
                let both = part(&a, &b, Op::Intersect);
                let sums = [
                    (part(&a, &b, Op::Union) + both, volume(&a) + volume(&b)),
                    (part(&a, &b, Op::Subtract) + both, volume(&a)),
                    (part(&b, &a, Op::Subtract) + both, volume(&b)),
                ];
                for (got, want) in sums {
                    assert!(both > 0.0 && (got - want).abs() < 1e-6, "{one} {two} {lean} {lift}: {got} for {want}");
                }
            }
        }
    }
}

/// A ring that touches a sharp edge along a whole circle is cut open there, and nothing
/// of it is missing. Its area was taken as zero, so the volume was that of a body from
/// which nothing had been taken.
#[test]
fn a_ring_that_touches_an_edge_all_around() {
    let block = block(&at(-6.0, -6.0, -6.0), vec3(12.0, 12.0, 12.0));
    let hole = cone(&at(0.0, 0.0, 1.0), 2.0, 1.0, 1.0);
    let ring = torus(&Frame::WORLD, 2.0, 1.0);
    for t in [Transform::IDENTITY, Transform::rotate(vec3(1.0, 2.0, 0.5), vec3(0.3, -0.5, 0.8), 0.777)] {
        let [block, hole, exact] = [&block, &hole, &ring].map(|b| b.transformed(&t));
        let want = volume(&block) - volume(&hole) - volume(&exact);
        for ring in [&exact, &to_nurbs(&exact).unwrap()] {
            for (one, two) in [(&hole, ring), (ring, &hole)] {
                let cut = subtract(&subtract(&block, one).unwrap(), two).unwrap();
                check(&cut, 1e-7).unwrap();
                audit_body(&cut).unwrap();
                assert!((volume(&cut) - want).abs() < 1e-9, "{} for {want}", volume(&cut));
            }
        }
    }
}

/// A plane that cuts the top of a ring in a crescent, thinner than the way between the
/// nodes. Points of the curve were up to 0.009 off the ring, and the place of a point on
/// the curve was found on the other side of the crescent.
#[test]
fn thin_crescents_on_large_rings() {
    let mut bad = vec![];
    for (major, minor) in [(10.0, 1.0), (1000.0, 10.0), (1000.0, 1.0)] {
        for depth in [1e-5, 1e-4, 1e-3, 1e-2] {
            let ring = Surface::Torus { f: Frame::WORLD, major, minor };
            // It touches the top circle at y = 0 and is `depth` below it at x = major.
            let plane = Surface::plane(vec3(0.0, 0.0, minor), vec3(depth / major, 0.0, 1.0).unit());
            let half = (2.0f64 * minor * depth).sqrt();
            let h = 1.2 * (major + minor);
            let region = Aabb { min: Vec3::splat(-h), max: Vec3::splat(h) };
            let SurfacePair::Meets { curves, .. } = intersect_surfaces(&ring, &plane, &region, 1e-7) else {
                panic!("the same surface")
            };
            let side = |p: Vec3| (p.x * p.x + p.y * p.y).sqrt() - major;
            let (mut off, mut jumps, mut lost) = (0.0f64, 0, 0.0f64);
            for c in &curves {
                let n = 2000;
                let at = |i: usize| c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / n as f64);
                for i in 0..n {
                    let (p, q) = (at(i), at(i + 1));
                    off = off.max(ring.dist(p).abs().max(plane.dist(p).abs()));
                    // Away from the tips the two sides are far from the top circle.
                    let (a, b) = (side(p), side(q));
                    jumps += usize::from(a * b < 0.0 && a.abs().min(b.abs()) > 0.2 * half);
                    if i % 20 == 0 {
                        lost = lost.max(c.curve.eval(c.curve.project(p, c.t0)).dist(p));
                    }
                }
            }
            if curves.is_empty() || off > 1e-9 || jumps > 0 || lost > 1e-9 {
                bad.push(format!("{major} {minor} {depth}: {} curves, {off:e} off, {jumps} jumps, {lost:e} from its place", curves.len()));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
