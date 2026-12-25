//! Faults in the kernel that the targets in `fuzz` found and that are not repaired yet.
//! Each test fails, and its reason names the place. Take `#[ignore]` away with the repair.
//!
//! `cargo test -p heartwood --test found_by_fuzzing -- --ignored` runs them.

use heartwood::audit::{Rng, audit_body, winding};
use heartwood::boolean::{intersect, subtract, union};
use heartwood::convert::to_nurbs;
use heartwood::mass::{mass, volume};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Vec3};
use heartwood::mesh::{MeshOptions, mesh};
use heartwood::primitives::{block, cone, cylinder, sphere, torus};
use heartwood::query::{Side, contains, ray};
use heartwood::relate::{clash, distance, split};
use heartwood::sweep::{Profile, revolve};
use heartwood::topo::{Body, EdgeGeom, check};
use std::f64::consts::PI;
use std::sync::Arc;
use std::time::Instant;

/// The side of the block at x = 0 touches the inside of the ring in one point, where four
/// edges of the union meet.
#[test]
#[ignore = "LoopChart::column_in, topo/chart.rs:248: loses a crossing at a corner where four edges meet"]
fn a_point_in_a_union_with_a_torus_is_inside() {
    let a = block(&Frame::WORLD, vec3(5.0, 2.0, 3.0));
    let b = torus(&Frame::WORLD.at(vec3(1.0, 0.5, 1.5)), 3.0, 2.0);
    let c = union(&a, &b).unwrap();
    // The box of the union begins at x = -0.005, so whatever looks at boxes is wrong, too.
    assert_eq!(c.bbox().min.x, -4.0);
    let p = vec3(1.0, 1.5, 2.0);
    assert!((winding(&c, p) - 1.0).abs() < 1e-9);
    assert_eq!(contains(&c, p, 1e-7), Side::In);
}

#[test]
#[ignore = "plane_face, mass.rs:761: measures all faces from one point, which is far from them here"]
fn the_volume_of_lumps_far_from_each_other_is_as_good_as_its_error_says() {
    let near = block(&Frame::WORLD, vec3(4.0, 3.0, 2.0));
    for far in [1e4, 1e5, 1e6, 9e6] {
        let f = Frame::from_zx(vec3(far, 0.0, 0.0), vec3(0.3, 0.5, 1.0), Vec3::X);
        let m = mass(&union(&near, &block(&f, vec3(1.0, 1.0, 1.0))).unwrap());
        let off = (m.volume - 25.0).abs();
        assert!(off <= 10.0 * m.error, "at {far:e} it is off by {off:e}, not {:e}", m.error);
    }
}

/// A whole turn of this circle works.
#[test]
#[ignore = "revolve, sweep/revolve.rs:21: one face for a tube that is pinched at the axis"]
fn part_of_a_ring_without_a_hole_is_sound() {
    let mut draw = Profile::on(Frame::WORLD);
    draw.circle(vec2(1.0, 0.0), 1.0);
    let ring = revolve(&draw.build().unwrap(), Vec3::ZERO, Vec3::Y, 2.0);
    if let Ok(b) = ring {
        assert_eq!(check(&b, 1e-6), Ok(()));
        assert_eq!(audit_body(&b), Ok(()));
    }
}

/// A rod a little thicker than the tolerance, cut along its axis. An error would do.
#[test]
#[ignore = "sew, boolean/sew.rs: gives a flat lump of two faces without any volume"]
fn half_of_a_very_thin_rod_is_a_solid_or_refused() {
    let rod = cylinder(&Frame::from_zx(Vec3::ZERO, Vec3::Y, Vec3::X), 1.000001e-7, 7.5);
    if let Ok(p) = split(&rod, Vec3::ZERO, Vec3::X) {
        for half in [p.below, p.above] {
            assert_eq!(audit_body(&half), Ok(()));
        }
    }
}

/// Close to the origin the block takes a tenth of a millisecond, and ten times as long
/// for each ten times that it is farther out.
#[test]
#[ignore = "refine, mass.rs:562: splits rounding noise into thousands of pieces"]
fn the_volume_of_a_free_form_block_takes_as_long_everywhere() {
    let time = |at: f64| {
        let f = Frame::from_zx(vec3(at, at, at), vec3(0.3, 0.5, 1.0), Vec3::X);
        let b = to_nurbs(&block(&f, vec3(1.0, 7.0, 1.0))).unwrap();
        let clock = Instant::now();
        assert!((volume(&b) - 7.0).abs() < 1e-6);
        clock.elapsed()
    };
    let (near, far) = (time(0.0), time(9e6));
    assert!(far < 100 * near, "{near:?} at the origin and {far:?} far out");
}

/// Two blocks that touch along an edge, one of them turned by half a turn. The
/// same blocks with exact faces take a tenth of a millisecond.
#[test]
#[ignore = "follow, intersect/pierce.rs:188: looks for turning points in rounding noise"]
fn free_form_blocks_that_touch_along_an_edge_are_quick() {
    let back = Frame { o: Vec3::ZERO, x: -Vec3::X, y: -Vec3::Y, z: Vec3::Z };
    let a = to_nurbs(&block(&Frame::WORLD, vec3(7.5, 8.0, 1.0))).unwrap();
    let b = to_nurbs(&block(&back, vec3(1.0, 4.0, 1.0))).unwrap();
    let clock = Instant::now();
    assert!(intersect(&a, &b).unwrap().is_empty());
    let took = clock.elapsed();
    assert!(took.as_millis() < 100, "it took {took:?}");
}

/// A cylinder whose two rims are half circles. An edge without vertices has to close.
#[test]
#[ignore = "check, topo/check.rs:49: does not look whether an edge without vertices closes"]
fn a_rim_that_does_not_close_is_no_solid() {
    let whole = cylinder(&Frame::WORLD, 1.0, 2.0);
    let mut half = Body::new();
    for (_, e) in whole.edges() {
        half.add_edge(Arc::new(EdgeGeom::new(e.geom.curve.clone(), 0.0, PI)), e.v);
    }
    for (_, f) in whole.faces() {
        half.add_face(f.clone());
    }
    assert!(check(&half, 1e-6).is_err());
}

/// The foot of the peg touches the ring all around its hole. The face of the ring stays and
/// gets a slit there, two loops on one circle. What lies between them counts as empty then,
/// so the ring has no area, no volume and no inside.
#[test]
#[ignore = "Chart::side_by_gap, topo/chart.rs:962: a torus face with a slit counts as empty"]
fn a_peg_in_the_hole_of_a_ring_does_not_swallow_the_ring() {
    let ring = torus(&Frame::WORLD, 2.0, 1.0);
    for (peg, v) in
        [(cylinder(&Frame::WORLD, 1.0, 1.0), PI), (cone(&Frame::WORLD, 1.0, 0.0, 1.0), PI / 3.0)]
    {
        let both = 4.0 * PI * PI + v;
        match union(&ring, &peg) {
            // The peg may reach into the ring, so this is the most there can be.
            Ok(u) => assert!((39.0..=both + 1e-6).contains(&volume(&u)), "{}", volume(&u)),
            Err(_) => continue,
        }
    }
}

/// The rim of the cut runs through both poles of the ball. The solid is right, and only its
/// measures are wrong.
#[test]
#[ignore = "free_face, mass.rs:1620: an edge that runs through a pole in its middle"]
fn half_a_free_form_ball_has_half_its_volume() {
    let ball = to_nurbs(&sphere(&Frame::WORLD, 1.0)).unwrap();
    for n in [Vec3::X, Vec3::Y] {
        let p = split(&ball, Vec3::ZERO, n).unwrap();
        for half in [p.below, p.above] {
            assert!((volume(&half) - 2.0 / 3.0 * PI).abs() < 1e-6, "{}", volume(&half));
        }
    }
}

/// The plane goes through the point (0, 0, 1), which is a pole.
#[test]
#[ignore = "free_face, mass.rs:1620: an edge that runs through a pole in its middle"]
fn part_of_a_ball_keeps_its_volume_as_a_free_form() {
    let p = split(&sphere(&Frame::WORLD, 1.0), Vec3::X, vec3(1.0, 1.0, 1.0)).unwrap();
    for part in [p.below, p.above] {
        let free = to_nurbs(&part).unwrap();
        let (v, w) = (volume(&part), volume(&free));
        assert!((v - w).abs() < 1e-6, "{v} became {w}");
    }
}

/// Going in and coming out take turns.
#[test]
#[ignore = "ray, query.rs:158: gives both hits of a ray through the tip of a cone"]
fn a_ray_through_the_tip_of_a_cone_comes_out_once() {
    let c = cone(&Frame::WORLD, 1.0, 0.0, 1.0);
    let hits: Vec<bool> = ray(&c, vec3(0.0, 0.0, -1.0), Vec3::Z).iter().map(|h| h.enters).collect();
    assert_eq!(hits, [true, false]);
}

/// The hole of a ring is outside, and so is a point above the tip of a cone. The kernel says
/// so, and the audit does not: 1 for the ring and -0.028 for the cone. A point that is 1e-6
/// beside the axis is fine.
#[test]
#[ignore = "solid_angle, audit.rs:153: a point on the axis, where the surface has no closest normal"]
fn points_on_the_axis_are_outside_for_the_audit() {
    let axis = vec3(1.0, 1.0, 1.0);
    let f = Frame::from_z(Vec3::ZERO, axis);
    let above = axis.unit() * 1.05;
    let found = [(torus(&f, 2.0, 1.0), axis), (cone(&f, 1.0, 0.0, 1.0), above)].map(|(b, p)| {
        assert_eq!(contains(&b, p, 1e-7), Side::Out);
        winding(&b, p)
    });
    assert!(found.iter().all(|w| w.abs() < 1e-6), "{found:?}");
    // Inside of a free-form ball, below its pole, the audit says -1.
    let ball = to_nurbs(&sphere(&Frame::WORLD.at(vec3(36.0, 1.0, 1.0)), 1.0)).unwrap();
    assert!((winding(&ball, vec3(36.0, 1.0, 1.99)) - 1.0).abs() < 1e-6);
}

/// The radii of this cone differ by little more than the tolerance, so its tip is 257
/// kilometres away. With a difference of 1e-6 no point is wrong.
#[test]
#[ignore = "contains, query.rs, for a cone whose tip is very far away; primitives.rs:85 could make a cylinder"]
fn points_in_a_cone_that_is_nearly_a_cylinder_are_told_apart() {
    let f = Frame::from_zx(vec3(6.0, 6.0, 6.0), vec3(-1.0, -1.0, -1.0), vec3(2.0, -1.0, -1.0));
    let c = cone(&f, 6.0, 6.0 + 1.4e-7, 6.0);
    let mut rng = Rng::new(3);
    let mut any = || 14.0 * rng.unit() - 3.0;
    let points: Vec<Vec3> = (0..3000).map(|_| vec3(any(), any(), any())).collect();
    let wrong = |p: &&Vec3| (contains(&c, **p, 1e-7) == Side::In) != (winding(&c, **p) > 0.5);
    assert_eq!(points.iter().filter(wrong).count(), 0);
}

#[test]
#[ignore = "Draw::build, sweep/draw.rs:60: takes any finite number, also far beyond REACH"]
fn a_profile_beyond_all_reach_is_refused() {
    let mut draw = Profile::on(Frame::WORLD);
    let far = f64::MAX;
    draw.polygon(&[vec2(far, far), vec2(-1e6, far), vec2(6.5, -5.5), vec2(1.0, 0.2)]);
    if let Ok(p) = draw.build() {
        assert!(p.area().is_finite(), "{}", p.area());
    }
}

/// A small ring and a cone 100 metres out, which was stopped after five minutes. The same
/// bodies near the origin take less than a millisecond. The angles of this ring are only
/// known to about 3e-9 there. Its cut boundary becomes 67,526 segments with 9,012 turning
/// points, all of them rounding, and every turning point looks at every segment.
#[test]
#[ignore = "Chart::torus_links, topo/chart.rs:1154: takes rounding above NARROW for turning points"]
fn a_small_ring_far_out_does_not_take_for_ever() {
    let ring = Frame {
        o: vec3(100000.00959083482, 0.008176724820262958, -0.008403663404434675),
        x: vec3(0.004153547104572819, -0.018795895396118468, 0.9998147140159062),
        y: vec3(0.9764429079749691, 0.21577591956793066, 8.673617379884035e-19),
        z: vec3(-0.21573593931432977, 0.9762619867898535, 0.019249354204537165),
    };
    let stump = Frame {
        o: vec3(100000.00731961835, 0.00027001513414969924, -0.016236377819605168),
        x: vec3(0.9930663468107862, -0.0648920569340577, 0.09802169034834275),
        y: vec3(-1.3877787807814457e-17, -0.8338352521369792, -0.5520133805386067),
        z: vec3(0.11755522460477619, 0.5481859112021464, -0.8280537276817207),
    };
    let top = vec3(100000.00845820432, 0.005579492351109922, -0.024256526297890005);
    let ring = torus(&ring, 0.03238108871436935, 0.005);
    let stump = cone(&stump, 0.025914817479117558, 0.007774445243735267, top.dist(stump.o));
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(union(&ring, &stump).is_ok()));
    assert!(receive.recv_timeout(std::time::Duration::from_secs(10)).is_ok());
}

/// Two blocks that overlap by 1e-6, one of them turned by about three degrees. Two of their
/// faces share an edge of only that length, and become one face although their planes
/// differ. The result has an edge that is 1.8 off this face.
#[test]
#[ignore = "merge_faces, boolean/sew.rs:146: takes two planes for one when their common edge is very short"]
fn faces_at_an_angle_stay_apart_when_their_common_edge_is_short() {
    let (sin, cos) = (0.05486230382886804, 0.9984939296853982);
    let turned = Frame {
        o: vec3(0.0, 0.0, 32.5),
        x: vec3(0.0, -sin, cos),
        y: vec3(0.0, -cos, -sin),
        z: Vec3::X,
    };
    let a = block(&Frame::WORLD.at(vec3(1e-6 - 1.0, -9.5, 0.0)), vec3(1.0, 9.5, 32.5));
    if let Ok(both) = union(&a, &block(&turned, vec3(32.5, 32.5, 32.5))) {
        assert_eq!(check(&both, 1e-6), Ok(()));
    }
}

/// The part of a cone in the corner of a block. The radii of the cone differ by little more
/// than the tolerance, so its tip is 240 kilometres away. Its mesh has the right volume.
#[test]
#[ignore = "ruled_face, mass.rs:1348: a cone whose tip is very far away"]
fn a_cone_that_is_nearly_a_cylinder_has_the_right_volume() {
    let f = Frame::from_zx(vec3(6.0, 6.0, 6.0), vec3(-1.0, -1.0, -1.0), Vec3::X);
    let part =
        intersect(&block(&Frame::WORLD, vec3(5.0, 5.0, 9.0)), &cone(&f, 6.0, 6.0 + 1.5e-7, 6.0));
    let part = part.unwrap();
    let mesh = mesh(&part, &MeshOptions { chord: 1e-4, angle: 0.1 });
    assert!((mesh.volume() - volume(&part)).abs() < 0.01, "{} {}", mesh.volume(), volume(&part));
}

/// A plate as thin as a hundred tolerances and a block beside it.
#[test]
#[ignore = "clash and distance, relate/decide.rs: they measure a contact of nearly the tolerance in two ways"]
fn clash_and_distance_agree_about_a_thin_plate() {
    let f = Frame::from_zx(Vec3::Z, -Vec3::Z, vec3(2.0, -1.0, 0.0));
    let plate = block(&f, vec3(1.0, 1e-5, 1.0));
    let other = block(&Frame::WORLD.at(vec3(-1.0, 1.05e-7, 0.0)), vec3(1.0, 1.0, 1.0));
    assert_eq!(clash(&plate, &other).unwrap(), distance(&plate, &other).unwrap().clash);
}

/// A slab of a ring. The face of the ring in it has three borders, and becomes three faces
/// that cover each other: the volume comes out as 80.2, and the whole ring has 39.5. With
/// 1.4999 instead of 1.5 it is 7.93, as it should be.
#[test]
#[ignore = "Chart::torus_links, topo/chart.rs:1154: loops of one region whose turning points share a place"]
fn a_slab_of_a_ring_is_smaller_than_the_ring() {
    let ring = torus(&Frame::WORLD, 2.0, 1.0);
    let slab = block(&Frame::WORLD.at(vec3(-9.0, 0.5, -9.0)), vec3(18.0, 1.0, 18.0));
    let (part, rest) = (intersect(&ring, &slab).unwrap(), subtract(&ring, &slab).unwrap());
    assert_eq!(part.face_count(), 4);
    assert!((volume(&part) + volume(&rest) - volume(&ring)).abs() < 1e-6, "{}", volume(&part));
}

/// A cone hangs from a block. Its axis leans by 1e-7 from two sides of the block, so one
/// side cuts its wall in a hyperbola that passes very close to the tip.
#[test]
#[ignore = "ruled_face, mass.rs:1348: a cone face with a corner beside the tip has the right area and a wrong volume"]
fn a_cone_that_leans_a_little_has_the_right_volume() {
    let down = Frame { o: Vec3::ZERO, x: Vec3::X, y: -Vec3::Z, z: Vec3::Y };
    let block = block(&down, vec3(32.5, 32.5, 32.5));
    let r = 1.2318861389160156;
    let with = |lean: f64| {
        let f = Frame::from_zx(vec3(0.0, 0.0, -r), vec3(-lean, 0.0, -1.0), Vec3::X);
        volume(&union(&cone(&f, r, 0.0, r), &block).unwrap())
    };
    let (straight, leaning) = (with(0.0), with(1e-7));
    assert!((straight - leaning).abs() < 0.01, "{straight} became {leaning}");
}
