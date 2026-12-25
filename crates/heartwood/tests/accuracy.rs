//! Numerical functions on inputs that were hard for them, against values from arithmetic
//! with 77 digits. The tool in `tools/accuracy` found the inputs, and research note 18
//! says how. A test that is ignored names a fault that is still there.

// The reference values keep more digits than fit, so that they can be checked.
#![allow(clippy::excessive_precision)]

use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean};
use heartwood::geom::nurbs::NurbsCurve;
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::surfaces::line_quadric;
use heartwood::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use heartwood::math::poly::{Params, Zeros, bernstein_roots, find_root, nodes, turning_points};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Aabb, Frame, Point, Transform, Vec3, sin_cos};
use heartwood::primitives::{cone, cylinder, sphere, torus};
use heartwood::query::{Side, closest_point, contains};
use heartwood::{Body, mass, topo};
use std::sync::Arc;

fn volume(b: &Body) -> f64 {
    mass::volume(b)
}

fn cut(a: &Body, b: &Body) -> Body {
    boolean(a, b, Op::Subtract).unwrap()
}

/// A position that is square to nothing.
fn turned() -> Transform {
    Transform::rotate(Vec3::ZERO, vec3(0.3, -0.7, 0.5), 1.1)
}

fn ball_box(c: Point, h: f64) -> Aabb {
    Aabb { min: c - Vec3::splat(h), max: c + Vec3::splat(h) }
}

/// How far the curves of two surfaces are from them, looked at in `n` places each. Fails
/// if there are none.
fn off(a: &Surface, b: &Surface, region: &Aabb, n: usize) -> f64 {
    let SurfacePair::Meets { curves, .. } = intersect_surfaces(a, b, region, 1e-7) else {
        panic!("no curves");
    };
    assert!(!curves.is_empty());
    let at = |c: &heartwood::intersect::SectionPiece, i: usize| {
        let p = c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / n as f64);
        a.dist(p).abs().max(b.dist(p).abs())
    };
    curves.iter().flat_map(|c| (0..=n).map(move |i| at(c, i))).fold(0.0, f64::max)
}

#[test]
fn sines_are_right_to_the_last_digit() {
    for (x, s, c) in [
        (1e4, -0.30561438888825214136, -0.95215536825901485124),
        (0.7, 0.64421768723769101971, 0.76484218728448845486),
        (3.0, 0.1411200080598672221, -0.98999249660044545727),
        (1e-5, 9.9999999998333341514e-6, 0.99999999995),
    ] {
        let got = sin_cos(x);
        assert!((got.0 - s).abs() <= f64::EPSILON * f64::abs(s), "{x}");
        assert!((got.1 - c).abs() <= f64::EPSILON * f64::abs(c), "{x}");
    }
}

#[test]
fn a_root_is_found_beside_one_at_the_end() {
    // Next to 1 there is a second place where the polynomial is almost zero.
    let c = [
        f64::from_bits(0x3fdd891e851a2a5f),
        f64::from_bits(0xbff1d38a0524e380),
        f64::from_bits(0xbca0f02f73c75740),
    ];
    let mut roots = Vec::new();
    bernstein_roots(&c, &mut |t| roots.push(t));
    assert!(roots.iter().any(|t| (t - 0.17157287525380991322).abs() < 1e-14), "{roots:?}");
    // A root on the first cut.
    roots.clear();
    bernstein_roots(&[-0.9742, 0.5129, 0.0], &mut |t| roots.push(t));
    assert!(roots.iter().any(|t| (t - 0.48709999999999997744).abs() < 1e-15), "{roots:?}");
}

#[test]
fn a_turning_point_is_found_where_the_slope_at_an_end_is_almost_zero() {
    // The values of `x (1 - x)^2`, whose slope is zero at 1 and at a third.
    let vals: Vec<f64> = nodes(3).iter().map(|x| x * (1.0 - x) * (1.0 - x)).collect();
    let mut turns = Params::new();
    turning_points(&vals, 1e-16, |t| turns.push(t));
    assert!(turns.iter().any(|t| (t - 1.0 / 3.0).abs() < 1e-14), "{turns:?}");
}

#[test]
fn a_root_is_found_whatever_the_values_at_the_ends_are() {
    // The least value there is becomes zero when it is halved.
    let g = |t: f64| if t == 1.0 { 5e-324 } else { t - 0.3 };
    assert!((find_root(g, 0.0, g(0.0), 1.0, g(1.0)) - 0.3).abs() < 1e-15);
    // Twenty halvings of the way are not enough here.
    for n in 2..=9 {
        let g = |t: f64| (t * 1e-7).powi(n) - (3e-7f64).powi(n);
        let t = find_root(g, 0.0, g(0.0), 1e7, g(1e7));
        assert!((t - 3.0).abs() < 1e-13, "{t} for {n}");
    }
}

#[test]
fn the_nearest_point_of_a_ring_is_on_it_also_from_its_axis() {
    for k in 1..400 {
        let z =
            vec3(0.1 + 0.37 * k as f64 % 1.0, 0.71 * k as f64 % 1.0, 0.13 * k as f64 % 1.0 - 0.5);
        let ring = Surface::Torus { f: Frame::from_z(Vec3::ZERO, z), major: 10.0, minor: 3.0 };
        let h = 0.31 * k as f64;
        let p = ring.frame().z * h;
        let want = f64::hypot(h, 10.0) - 3.0;
        assert!((ring.dist(p) - want).abs() < 1e-13, "{} for {want}", ring.dist(p));
        assert!(ring.dist(ring.closest(p)).abs() < 1e-13, "{z:?} {h}");
    }
}

#[test]
fn a_line_almost_along_a_cylinder_meets_it() {
    let s = Surface::Cylinder { f: Frame::WORLD, r: 1.0 };
    for e in [1e-7, 1e-8, 1e-9] {
        // It starts 1e4 steps before it leaves the cylinder.
        let t = line_quadric(vec3(1.0 - 1e4 * e, 0.0, 0.0), vec3(e, 0.0, 1.0), &s);
        assert!(t.iter().any(|t| (t - 1e4).abs() < 1e-15 / e), "{t:?} at {e}");
    }
}

#[test]
fn curves_of_two_surfaces_lie_on_both() {
    // Nearly parallel planes.
    let a = Surface::Plane(Frame::from_z(vec3(3.0, 40.0, -7.0), vec3(0.3, -0.7, 0.5)));
    let b = Surface::Plane(Frame::from_z(vec3(3.0, 40.0, -7.0), vec3(0.3, -0.7 + 3e-7, 0.5)));
    assert!(off(&a, &b, &ball_box(vec3(3.0, 40.0, -7.0), 100.0), 8) < 1e-9);
    // A plane along a cylinder whose origin is 16 m away.
    let z = vec3(0.3, -0.7, 0.5).unit();
    let rod = Surface::Cylinder { f: Frame::from_z(Vec3::ZERO, z), r: 5.0 };
    let side = z.any_perp();
    let plane = Surface::Plane(Frame::from_z(side * 2.0 + z * 16500.0, side + z * 6e-10));
    assert!(off(&rod, &plane, &ball_box(Vec3::ZERO, 8.0), 8) < 2e-8);
    // A plane that passes the tip of a cone at a tiny distance, far from the origin.
    let o = vec3(300.0, -200.0, 8964.0);
    let tip = Surface::cone(Frame::from_z(o, z), 0.0, 0.4);
    let plane = Surface::Plane(Frame::from_z(o + z * 1e-6, z.cross(side) + z * 0.5));
    assert!(off(&tip, &plane, &ball_box(o, 40.0), 32) < 1e-8);
}

#[test]
fn a_ring_is_cut_by_a_plane_that_is_almost_square_to_its_axis() {
    // The part of the ring above the height 1: 40 pi times the area of a cap of the tube.
    let above = 518.37583370295636450;
    for t in [Transform::IDENTITY, turned()] {
        let ring = torus(&Frame::WORLD, 10.0, 3.0).transformed(&t);
        for e in [0.0, 1e-10, 1e-9, 3e-9, 6e-9, 1e-8, 3e-8, 1e-7] {
            let f = Frame::from_z(vec3(0.0, 0.0, 1.0), vec3(0.3 * e, e, 1.0));
            let tool = cylinder(&f, 40.0, 40.0).transformed(&t);
            let both = boolean(&ring, &tool, Op::Intersect).unwrap();
            assert!((volume(&both) - above).abs() < 1e-7, "tilted by {e}: {}", volume(&both));
            let rest = volume(&ring) - above;
            assert!((volume(&cut(&ring, &tool)) - rest).abs() < 1e-7, "tilted by {e}");
        }
    }
}

#[test]
fn a_fat_ring_is_cut_along_both_circles() {
    // The inner circle is so much smaller that the tilt shows less there.
    let above = 2.6456243957699116915;
    let ring = torus(&Frame::WORLD, 1.0, 0.9);
    for e in [1e-9, 1e-8, 5e-8, 1e-7, 2e-7, 4e-7, 1e-6, 1e-5] {
        let tool = cylinder(&Frame::from_z(vec3(0.0, 0.0, 0.5), vec3(0.0, e, 1.0)), 4.0, 4.0);
        let both = boolean(&ring, &tool, Op::Intersect).unwrap();
        assert!((volume(&both) - above).abs() < 1e-7, "tilted by {e}: {}", volume(&both) - above);
    }
}

#[test]
fn a_shallow_cut_through_a_ring_is_kept() {
    let ring = torus(&Frame::WORLD, 10.0, 3.0);
    for e in [0.0, 1e-9, 5e-9, 1e-8] {
        let f = Frame::from_z(vec3(0.0, 0.0, 3.0 - 3e-6), vec3(0.0, e, 1.0));
        let both = boolean(&ring, &cylinder(&f, 40.0, 4.0), Op::Intersect).unwrap();
        assert!(
            (volume(&both) / 1.06629174521421e-6 - 1.0).abs() < 1e-3,
            "tilted by {e}: {}",
            volume(&both)
        );
    }
}

#[test]
fn a_plane_may_touch_a_ring_where_its_own_cut_pinches() {
    // The cut is a crescent whose ends meet in the one point that the plane touches.
    let ring = torus(&Frame::WORLD, 10.0, 3.0);
    for (d, e, want) in [(1e-4, 1e-5, 0.000246334781517213), (1e-3, 1e-4, 0.00778941016866523)] {
        let tool = cylinder(&Frame::from_z(vec3(0.0, 0.0, 3.0 - d), vec3(0.0, e, 1.0)), 40.0, 4.0);
        let both = boolean(&ring, &tool, Op::Intersect).unwrap();
        assert!((volume(&both) / want - 1.0).abs() < 1e-4, "{} for {want}", volume(&both));
        let rest = volume(&ring) - want;
        assert!((volume(&cut(&ring, &tool)) - rest).abs() < 1e-7);
    }
}

#[test]
fn a_ring_is_cut_by_a_ball_that_is_almost_on_its_axis() {
    // By integrals over the height.
    let common = 701.56762296114781659;
    for t in [Transform::IDENTITY, turned()] {
        let ring = torus(&Frame::WORLD, 10.0, 3.0).transformed(&t);
        for e in [0.0, 1e-9, 1e-8, 3e-8, 1e-7, 3e-7, 1e-6] {
            let ball = sphere(&Frame::WORLD.at(vec3(e, 0.0, 1.0)), 10.0).transformed(&t);
            let both = boolean(&ring, &ball, Op::Intersect).unwrap();
            assert!((volume(&both) - common).abs() < 1e-9, "{e} off the axis: {}", volume(&both));
        }
    }
}

/// A ring with a thin slit in its skin, made by the rim of a flat cone, and a point in
/// its tube on the other side.
fn ring_with_slit(u: f64, v: f64, w: f64, lean: f64, deep: f64) -> (Body, Body, Point) {
    let ring = torus(&Frame::WORLD, 10.0, 3.0);
    let s = Surface::Torus { f: Frame::WORLD, major: 10.0, minor: 3.0 };
    let p = s.eval(vec2(u, v));
    let n = s.normal(p);
    let a = n.any_perp();
    let turn = |x: Vec3, y: Vec3, by: f64| x * sin_cos(by).1 + y * sin_cos(by).0;
    let z = turn(n, turn(a, n.cross(a), w), lean);
    let tool = cone(&Frame::from_z(p - n * deep + n.reject(z).unit(), z), 1.0, 0.2, 0.2);
    let far = s.eval(vec2(u, 0.0)) * (-10.0 / 13.0);
    (ring, tool, far)
}

#[test]
fn a_ring_with_a_thin_slit_keeps_its_inside() {
    let (ring, tool, far) = ring_with_slit(
        4.157868875757664,
        -2.6492114826121895,
        4.463444345683452,
        0.8696680057825938,
        1.0e-3,
    );
    let b = cut(&ring, &tool);
    assert_eq!(contains(&b, far, 1e-7), Side::In);
    let c = cut(&b, &sphere(&Frame::WORLD.at(far), 1.0));
    let ball = 4.0 / 3.0 * std::f64::consts::PI;
    assert!((volume(&b) - volume(&c) - ball).abs() < 1e-9);
}

#[test]
fn a_slit_with_sharp_ends_in_a_ring_is_cut() {
    for (u, v, w, lean, deep) in [
        (4.145602575790592, 0.4746185620426866, 2.3867499402190706, 1.0407151276763682, 2.9e-2),
        (5.950444272993001, 2.242322779923009, 0.43315024304483674, 0.8417337477192566, 1.0e-3),
    ] {
        let (ring, tool, _) = ring_with_slit(u, v, w, lean, deep);
        let common = boolean(&ring, &tool, Op::Intersect).unwrap();
        let b = cut(&ring, &tool);
        assert!(volume(&common) > 0.0);
        assert!((volume(&ring) - volume(&b) - volume(&common)).abs() < 1e-9);
        topo::check(&b, 1e-7).unwrap();
    }
}

#[test]
fn a_flat_face_along_the_axes_holds_its_points_though_its_edges_are_a_little_off() {
    // The edge of the new face is a circle square to the rod, and the face is tilted by
    // so little that this makes no difference to the tolerance.
    let rod = cylinder(&Frame::from_z(vec3(0.0, 0.0, -2.0), Vec3::Z), 1.0, 4.0);
    let tool = cylinder(&Frame::from_z(Vec3::ZERO, vec3(1.9e-9, 0.0, 1.0)), 1.5, 4.0);
    let b = cut(&rod, &tool);
    for i in 0..400 {
        let (s, c) = sin_cos(i as f64);
        let r = 0.99 * (i as f64 / 400.0).sqrt();
        let near = closest_point(&b, vec3(r * c, r * s, 0.5)).unwrap();
        assert!((near.dist - 0.5).abs() < 1e-8, "{near:?}");
        assert_eq!(contains(&b, vec3(r * c, r * s, -0.01), 1e-7), Side::In);
        assert_eq!(contains(&b, vec3(r * c, r * s, 0.01), 1e-7), Side::Out);
    }
}

#[test]
#[ignore = "the faces agree where they overlap and not beyond, and the union is refused with Labels"]
fn a_small_tilted_face_does_not_tilt_the_large_one_it_joins() {
    let big = cylinder(&Frame::WORLD, 30.0, 10.0);
    // Flush with the bottom of the large one, off by 1e-8 rad.
    let small = cylinder(&Frame::from_z(vec3(29.5, 0.0, 0.0), vec3(1e-8, 0.0, 1.0)), 1.0, 5.0);
    for (a, b) in [(&big, &small), (&small, &big)] {
        let c = boolean(a, b, Op::Union).unwrap();
        topo::check(&c, 1e-7).unwrap();
        let common = boolean(a, b, Op::Intersect).unwrap();
        let sum = volume(&big) + volume(&small) - volume(&common);
        assert!((volume(&c) - sum).abs() < 1e-6, "{}", volume(&c) - sum);
    }
}

#[test]
#[ignore = "the search over the angle steps over the curves of cylinders that are almost parallel, and the cut is refused"]
fn almost_parallel_rods_are_cut() {
    let a = cylinder(&Frame::WORLD, 10.0, 30.0);
    // The common part of two circles of 10 and 8 at a distance of 12, times the length.
    let (r, q, d) = (10.0f64, 8.0f64, 12.0f64);
    let x = (d * d + r * r - q * q) / (2.0 * d);
    let lens = r * r * (x / r).acos() + q * q * ((d - x) / q).acos() - d * (r * r - x * x).sqrt();
    for e in [0.0, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4] {
        let b = cylinder(&Frame::from_z(vec3(12.0, 0.0, -5.0), vec3(0.0, e, 1.0)), 8.0, 40.0);
        let c = boolean(&a, &b, Op::Intersect).unwrap();
        // The rod moves aside by `e` times the height, which changes the distance by
        // half the square of that.
        assert!(
            (volume(&c) - 30.0 * lens).abs() < 1e-3,
            "tilted by {e}: {}",
            volume(&c) - 30.0 * lens
        );
    }
}

#[test]
#[ignore = "between nodes that are far apart next to a near touch the curve leaves its surfaces by 3e-4 mm"]
fn a_curve_next_to_a_near_touch_lies_on_its_surfaces() {
    let ball = Surface::Sphere {
        f: Frame::from_zx(
            vec3(-0.3929485259235839, 0.4295595962292311, 0.31400785874774295),
            vec3(0.6351679004650888, -0.400569769309556, -0.27969573900926026),
            vec3(-0.37814810864698617, -0.7487053624344604, 12.262778006465052),
        ),
        r: 2.9514571916692285,
    };
    let ring = Surface::Torus {
        f: Frame::from_zx(
            vec3(-1.9823649592050139, -1.5460877544300877, -2.1960227492231414),
            vec3(0.3785492642247583, 0.9160054324125085, 0.13279496783766834),
            vec3(0.8417230473997693, -0.400364411388319, 0.3622301058301627),
        ),
        major: 2.951457133277634,
        minor: 0.12571506737450036,
    };
    let region = ball_box(
        vec3(-1.3074225488211366, -2.36224340679123, 0.5938619010150119),
        0.13279496783766942,
    );
    assert!(off(&ball, &ring, &region, 200) < 1e-7, "{}", off(&ball, &ring, &region, 200));
}

#[test]
fn a_long_line_meets_a_small_ring() {
    let s = Surface::Torus { f: Frame::WORLD, major: 2e-3, minor: 1e-3 };
    let d = vec3(1.0, 0.0, 0.0);
    let c = Curve::Line { o: vec3(0.0, 0.0, 0.0), d };
    let Zeros::At(z) = curve_surface(&c, -437.0, 391.0, &s, 1e-7) else { panic!() };
    assert_eq!(z.len(), 4, "{z:?}");
}

/// A conic that runs through the middle of the tube of a small ring goes in and out.
#[test]
fn a_long_conic_meets_a_small_ring() {
    for size in [1e4, 1e5, 3e5] {
        let f = Frame::from_z(vec3(1.0, 2.0, 3.0), vec3(0.2, 0.5, 0.9));
        for c in [
            Curve::Circle { f, r: size },
            Curve::Ellipse { f, a: size, b: 0.4 * size },
            Curve::Parabola { f, focal: 0.1 * size },
            Curve::Hyperbola { f, a: 0.5 * size, b: 0.3 * size },
        ] {
            for i in 0..25 {
                // The parameter of a parabola is a length.
                let far = if matches!(c, Curve::Parabola { .. }) { size } else { 1.0 };
                let t = far * (0.03 + 0.07 * f64::from(i));
                let (p, d) = c.d1(t);
                // The curve crosses the tube square to its circle.
                let mut ring = Frame::from_z(p, d);
                ring.o = p - ring.x * 0.8;
                let s = Surface::Torus { f: ring, major: 0.8, minor: 0.3 };
                let Zeros::At(z) = curve_surface(&c, 0.0, 2.0 * far, &s, 1e-7) else { panic!() };
                let w = 0.3 / d.norm();
                let near = |x: f64| z.iter().filter(|z| (z.t - x).abs() < 0.1 * w).count();
                assert_eq!((near(t - w), near(t + w)), (1, 1), "{c:?} at {t}: {z:?}");
            }
        }
    }
}

/// The arc itself is short, and only its circle is far larger than the ring.
#[test]
fn a_short_arc_of_a_long_circle_meets_a_small_ring() {
    let mut r = Rng::new(3);
    for big in [1e3, 1e4, 1e5, 1e6] {
        let f = Frame::from_zx(vec3(-big, 0.0, 0.0), Vec3::Z, Vec3::X);
        for c in [Curve::Circle { f, r: big }, Curve::Ellipse { f, a: big, b: 0.9 * big }] {
            for i in 0..200 {
                let axis = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
                let mut ring = Frame::from_z(vec3(0.0, 8.0 * r.unit() - 4.0, 0.0), axis);
                ring.o = ring.o + ring.x;
                let s = Surface::Torus { f: ring, major: 1.0, minor: 0.3 };
                let end = 10.0 / big;
                let found = curve_surface(&c, -end, end, &s, 1e-7);
                let crossings = found.points().iter().filter(|z| z.crosses()).count();
                let side = |k: i32| s.dist(c.eval(end * f64::from(k) / 2000.0)) > 0.0;
                let least = (-2000..2000).filter(|&k| side(k) != side(k + 1)).count();
                assert!(crossings >= least, "{c:?}, {i}: {crossings} of {least}");
            }
        }
    }
}

#[test]
fn a_long_spline_meets_a_thin_ring() {
    // Far from the ring its polynomial grows with the fourth power of the distance. The
    // rounding of those values is larger than the depth of the whole tube.
    let bent = [(0.0, 0.0, 0.0), (0.3, 0.2, 0.1), (0.7, -0.1, 0.2), (1.0, 0.1, 0.0)];
    let straight = [0.0, 1.0, 2.0, 3.0].map(|k| (0.3 * k, 0.1 * k, 0.05 * k));
    for (row, long, major, minor) in [
        (bent, 1e4, 0.2, 0.05),
        (bent, 1e5, 3.0, 0.5),
        (bent, 1e5, 1.0, 0.1),
        (bent, 1e6, 0.8, 0.3),
        (straight, 1e5, 0.8, 0.01),
        (straight, 1e6, 0.8, 0.3),
        (straight, 1e6, 0.8, 0.01),
    ] {
        let row = row.map(|(x, y, z)| vec3(x, y, z) * long).to_vec();
        let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let c = Curve::Nurbs(Arc::new(NurbsCurve::new(3, knots, row, None).unwrap()));
        for i in 0..40 {
            let t = 0.02 + 0.96 * i as f64 / 39.0;
            let (sin, cos) = sin_cos(i as f64);
            let mut f = Frame::from_z(Vec3::ZERO, vec3(cos, sin, 0.3 * sin));
            f.o = c.eval(t) - f.x * major;
            let s = Surface::Torus { f, major, minor };
            let Zeros::At(found) = curve_surface(&c, 0.0, 1.0, &s, 1e-7) else { panic!() };
            // Where the curve is near the ring, small steps show each change of side.
            let (w, n) = (4.0 * major / long, 4000);
            let at = |k: i32| t + w * k as f64 / n as f64;
            for k in -n..n {
                if (s.dist(c.eval(at(k))) > 0.0) != (s.dist(c.eval(at(k + 1))) > 0.0) {
                    let hit = found.iter().any(|z| at(k - 1) < z.t && z.t < at(k + 2));
                    assert!(hit, "{} is missing for a ring at {t} of {long}", at(k));
                }
            }
        }
    }
}

#[test]
#[ignore = "Newton's method runs away from the closest point of a parabola"]
fn the_closest_point_of_a_parabola_is_found_from_far() {
    let c = Curve::Parabola { f: Frame::WORLD, focal: 0.01 };
    for (x, y) in [(-1e4, 1e4), (-3e3, 2e4), (1e4, 1e4), (2e4, 1e3), (-1e4, 10.0)] {
        let p = vec3(x, y, 7.0);
        let known = (0..=40000)
            .map(|i| c.eval((i - 20000) as f64 * 5e-3).dist(p))
            .fold(f64::INFINITY, f64::min);
        let got = c.eval(c.project(p, 0.0)).dist(p);
        assert!(got <= known + 1e-7, "{got} where {known} is known, from {p:?}");
    }
}

#[test]
#[ignore = "the claimed error leaves out the rounding of the place"]
fn the_claimed_error_of_a_volume_holds_far_from_the_origin() {
    // A disc at 1 m from the origin that is as large as a grain of rice.
    let f = Frame::from_zx(
        vec3(-1035.3143045236234, 1035.314173166224, 1028.5745770749102),
        vec3(-0.9996617546802886, 0.5, 1.0000000049706386),
        vec3(0.05373875689105171, 74.05735357670753, 1035.314173166224),
    );
    let m = mass::mass(&cylinder(&f, 0.0740675882120343, 0.0015773819035154667));
    let want = 0.000027185863598767337597;
    assert!(
        (m.volume - want).abs() <= m.error + 1e-15 * want,
        "{} for {want}, claimed {}",
        m.volume,
        m.error
    );
}
