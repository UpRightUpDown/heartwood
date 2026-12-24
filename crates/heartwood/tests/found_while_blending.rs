//! Bugs in other modules that the random blends ran into. Each test fails for
//! now. Remove `ignore` once the module is fixed.

use heartwood::boolean::subtract;
use heartwood::geom::Surface;
use heartwood::intersect::{SurfacePair, intersect_surfaces};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Aabb, Frame, Vec3};
use heartwood::primitives::{cylinder, prism};
use heartwood::topo::check;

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
