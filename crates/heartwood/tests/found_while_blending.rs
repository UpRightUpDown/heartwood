//! Bugs in other modules that the random blends ran into. Each test fails for
//! now. Remove `ignore` once the module is fixed.

use heartwood::audit::{audit_body, winding};
use heartwood::boolean::{subtract, union};
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Aabb, Frame, Vec3};
use heartwood::primitives::{block, cylinder, prism};
use heartwood::topo::{Loc, check};
use std::time::{Duration, Instant};

fn curves(a: &Surface, b: &Surface) -> usize {
    let region = Aabb::from_points([vec3(-9.0, -9.0, -9.0), vec3(9.0, 9.0, 9.0)]);
    match intersect_surfaces(a, b, &region, 1e-7) {
        SurfacePair::Meets { curves, .. } => curves.len(),
        SurfacePair::Coincident(_) => 0,
    }
}

#[test]
#[ignore = "boolean: `no such edge` in sew"]
fn a_blind_hole_that_touches_an_inner_corner() {
    let u = [(0, 0), (19, 0), (19, 16), (13, 16), (13, 12), (6, 12), (6, 16), (0, 16)];
    let b = prism(&Frame::WORLD, &u.map(|(x, y)| vec2(x as f64, y as f64)), 19.0);
    // The wall of the hole touches the corner at (6, 12).
    let hole = cylinder(&Frame::WORLD.at(vec3(6.0, 9.0, 5.0)), 3.0, 15.0);
    check(&subtract(&b, &hole).unwrap(), 1e-7).unwrap();
}

#[test]
#[ignore = "intersect: gives up, and returns no curves in a release build"]
fn a_torus_and_the_cylinder_that_continues_its_tube() {
    // They touch along a whole circle, and also cross in two other curves. With
    // a radius of 3.00001 those two are found.
    let t = Surface::Torus { f: Frame::WORLD, major: 5.0, minor: 3.0 };
    let c = Surface::Cylinder { f: Frame::from_z(vec3(5.0, 0.0, 0.0), Vec3::Y), r: 3.0 };
    assert!(curves(&t, &c) >= 2);
}

#[test]
#[ignore = "intersect: gives up, and returns no curves in a release build"]
fn a_torus_that_crosses_its_axis_and_a_cylinder() {
    // The same happens for other places of the cylinder, such as (-2, 0.5), and
    // not for (-1, 1).
    let t = Surface::Torus { f: Frame::WORLD, major: 2.0, minor: 3.0 };
    let c = Surface::Cylinder { f: Frame::WORLD.at(vec3(-2.0, 1.0, 0.0)), r: 3.0 };
    assert!(curves(&t, &c) >= 1);
}

#[test]
#[ignore = "boolean: returns a body that cuts through itself"]
fn a_hole_across_another_one_that_touch_on_the_side() {
    // The holes cross, and at (4, 5, 7) their walls also touch from inside. The
    // result has none of the edges between them. `audit_body` passes it, since
    // few of its points fall into the holes.
    let b = block(&Frame::WORLD, vec3(24.0, 24.0, 16.0));
    let down = cylinder(&Frame::from_z(vec3(6.0, 5.0, -1.0), Vec3::Z), 2.0, 18.0);
    let along = cylinder(&Frame::from_z(vec3(7.0, -1.0, 7.0), Vec3::Y), 3.0, 26.0);
    let b = subtract(&subtract(&b, &down).unwrap(), &along).unwrap();
    // A point inside both holes.
    let w = winding(&b, vec3(6.2, 5.3, 7.4));
    assert!(w.abs() < 1e-6, "winds {w} times");
}

#[test]
#[ignore = "boolean: leaves a face without an area"]
fn a_cut_along_the_line_where_a_tunnel_touches_a_boss() {
    // The tunnel touches the top of the plate and the top of the boss. The side
    // of the last block runs through both lines.
    let b = block(&Frame::WORLD, vec3(20.0, 14.0, 15.0));
    let boss = cylinder(&Frame::WORLD.at(vec3(5.0, 9.0, 14.0)), 2.0, 3.0);
    let tunnel = cylinder(&Frame::from_z(vec3(5.0, -1.0, 16.0), Vec3::Y), 1.0, 16.0);
    let side = block(&Frame::WORLD.at(vec3(5.0, 7.0, 8.0)), vec3(9.0, 8.0, 10.0));
    let b = subtract(&union(&b, &boss).unwrap(), &tunnel).unwrap();
    audit_body(&subtract(&b, &side).unwrap()).unwrap();
}

#[test]
#[ignore = "boolean: an edge ends at a vertex that is not in the body"]
fn a_block_beside_the_line_where_a_block_touches_a_boss() {
    // The far block touches the side of the boss along a line, and the top one
    // begins above the end of that line.
    let boss = cylinder(&Frame::WORLD.at(vec3(5.0, 10.0, 14.0)), 2.0, 3.0);
    let far = block(&Frame::WORLD.at(vec3(5.0, 0.0, 16.0)), vec3(8.0, 8.0, 2.0));
    let top = block(&Frame::WORLD.at(vec3(3.0, 11.0, 17.0)), vec3(4.0, 9.0, 9.0));
    let b = union(&union(&boss, &far).unwrap(), &top).unwrap();
    check(&b, 1e-6).unwrap();
}

#[test]
#[ignore = "intersect: a curve with 61,368 nodes"]
fn a_fat_torus_and_a_cylinder_near_its_axis() {
    // Every later step on such a curve takes seconds.
    let t = Surface::Torus { f: Frame::WORLD, major: 1.0, minor: 3.0 };
    let c = Surface::Cylinder { f: Frame::WORLD.at(vec3(2.0, 1.0, 0.0)), r: 3.0 };
    let region = Aabb::from_points([vec3(-9.0, -9.0, -9.0), vec3(9.0, 9.0, 9.0)]);
    let SurfacePair::Meets { curves, .. } = intersect_surfaces(&t, &c, &region, 1e-7) else {
        panic!("they are different surfaces");
    };
    for c in curves {
        if let Curve::Section(s) = &c.curve {
            assert!(s.nodes.len() < 5000, "{} nodes", s.nodes.len());
        }
    }
}

#[test]
#[ignore = "intersect: up to half a second for one curve and one torus"]
fn a_section_curve_and_a_thin_torus() {
    let a = Surface::Cylinder { f: Frame::WORLD, r: 3.0 };
    let b = Surface::Cylinder { f: Frame::from_z(vec3(1.5, 0.0, 3.0), Vec3::Y), r: 1.5 };
    let region = Aabb::from_points([vec3(-9.0, -9.0, -9.0), vec3(9.0, 9.0, 9.0)]);
    let SurfacePair::Meets { curves, .. } = intersect_surfaces(&a, &b, &region, 1e-7) else {
        panic!("the cylinders cross");
    };
    let g = &curves[0];
    for minor in [0.3, 0.02] {
        let t = Surface::Torus { f: Frame::WORLD, major: 3.0 + minor, minor };
        let clock = Instant::now();
        curve_surface(&g.curve, g.t0, g.t1, &t, 1e-7);
        assert!(clock.elapsed() < Duration::from_millis(1), "{:?} at {minor}", clock.elapsed());
    }
}

#[test]
#[ignore = "topo::chart: a point outside of a face counts as inside"]
fn a_point_in_line_with_a_straight_edge() {
    // A round pocket that cuts the side `x = 0`. Its floor ends there in a
    // straight edge, and the arc ends 1e-16 off that line. A point further along
    // the line is outside of the floor.
    let (x, r) = (0.38f64, 1.0f64);
    let side = block(&Frame::WORLD, vec3(12.0, 13.0, 6.0));
    let pocket = cylinder(&Frame::WORLD.at(vec3(x, 6.0, 3.0)), r, 4.0);
    let b = subtract(&side, &pocket).unwrap();
    let is_floor = |s: &Surface| matches!(s, Surface::Plane(f) if (f.o.z - 3.0).abs() < 1e-9);
    let floor = b.faces().find(|(_, f)| is_floor(&f.surface)).unwrap().0;
    let end = 6.0 + (r * r - x * x).sqrt();
    assert_eq!(b.chart(floor).locate(vec3(0.0, end + 0.05, 3.0), 1e-7), Loc::Out);
}
