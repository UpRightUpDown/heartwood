//! The layout of a face: where a point lies, and which loops bound one region.
//!
//! Each test notices a fault that somebody put into the code on purpose and that no
//! other test saw. `docs/research/break-booleans.md` lists them.

use heartwood::TOL;
use heartwood::boolean::{intersect, subtract, subtract_all, union};
use heartwood::geom::Surface;
use heartwood::mass::volume;
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use heartwood::topo::{Body, Chart, FaceId, Loc, LoopChart, check};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

fn boxed(x: f64, y: f64, z: f64, a: f64, b: f64, c: f64) -> Body {
    block_between(vec3(x, y, z), vec3(x + a, y + b, z + c))
}
fn turned() -> Transform {
    Transform::rotate(vec3(1.0, 2.0, 0.5), vec3(0.3, -0.5, 0.8).unit(), 0.777)
}
/// The face on a surface through `p` with the normal `n` there.
fn face_at(b: &Body, p: Point, n: Vec3) -> FaceId {
    let on =
        |f: &heartwood::topo::Face| f.surface.dist(p).abs() < 1e-6 && f.normal(p).dot(n) > 0.99;
    let mut all = b.faces().filter(|f| on(f.1)).map(|f| f.0);
    all.find(|id| b.chart(*id).may_contain(p)).unwrap()
}

/// A point near a corner belongs to the edge that is nearer, whatever comes first in
/// the loop, and with a tree of the edges as well as without.
#[test]
fn a_point_near_a_corner_is_on_the_nearer_edge() {
    // A comb has many edges, so its top gets a tree.
    let slots: Vec<Body> =
        (0..8).map(|i| boxed(1.0 + 2.0 * i as f64, 1.0, -1.0, 1.0, 5.0, 3.0)).collect();
    let comb = subtract_all(&boxed(0.0, 0.0, 0.0, 17.0, 4.0, 1.0), &slots).unwrap();
    for (b, corners) in [
        (
            boxed(0.0, 0.0, 0.0, 17.0, 4.0, 1.0),
            vec![(0.0, 0.0), (17.0, 0.0), (17.0, 4.0), (0.0, 4.0)],
        ),
        (
            comb,
            vec![
                (0.0, 0.0),
                (17.0, 0.0),
                (17.0, 4.0),
                (0.0, 4.0),
                (1.0, 1.0),
                (4.0, 1.0),
                (4.0, 4.0),
            ],
        ),
    ] {
        for t in [Transform::IDENTITY, turned()] {
            let b = b.transformed(&t);
            let top = face_at(&b, t.point(vec3(0.5, 0.5, 1.0)), t.dir(Vec3::Z));
            let (face, chart) = (b.face(top), b.chart(top));
            for round in 0..5 {
                for &(x, y) in &corners {
                    for (dx, dy) in [(0.2, 0.7), (0.7, 0.2), (-0.2, 0.7), (0.7, -0.2), (-0.7, -0.2)]
                    {
                        let p = t.point(vec3(x + dx * TOL, y + dy * TOL, 1.0));
                        let Loc::On { lp, fin, t: at } = chart.locate(p, TOL) else {
                            panic!("{x} {y} {dx} {dy} is not at the border, round {round}")
                        };
                        let g = &b.edge(face.loops[lp as usize][fin as usize].edge).geom;
                        let least = face.fins().map(|x| b.edge(x.edge).geom.nearest(p).1);
                        let least = least.fold(f64::INFINITY, f64::min);
                        assert!((g.curve.eval(at).dist(p) - least).abs() < 1e-3 * TOL);
                        // The same point with less patience is not on the border.
                        assert!(!matches!(chart.locate(p, 0.1 * TOL), Loc::On { .. }));
                    }
                }
            }
        }
    }
}

/// Points just outside the box of a loop or of an edge, but within the tolerance.
#[test]
fn a_point_beside_the_box_of_an_edge_is_on_it() {
    let b = boxed(0.0, 0.0, 0.0, 2.0, 2.0, 1.0);
    let top = b.chart(face_at(&b, vec3(1.0, 1.0, 1.0), Vec3::Z));
    for p in
        [vec3(-0.6 * TOL, 1.0, 1.0), vec3(1.0, 2.0 + 0.6 * TOL, 1.0), vec3(1.0, -0.6 * TOL, 1.0)]
    {
        assert!(matches!(top.locate(p, TOL), Loc::On { .. }), "{p:?}");
        assert!(matches!(top.locate(p + Vec3::Z * 0.6 * TOL, TOL), Loc::On { .. }), "{p:?}");
        assert_eq!(top.locate(p, 0.5 * TOL), Loc::Out);
    }
}

/// Two holes in one plate. Below the widest part of each lies the other one, so the
/// way down from hole to hole goes in a circle before it leads out.
#[test]
fn holes_that_lie_below_each_other() {
    let hook =
        [(0., 5.), (21., 5.), (21., 1.), (13., 1.), (13., 0.), (22., 0.), (22., 6.), (0., 6.)];
    let hook = prism(&Frame::WORLD.at(vec3(0.0, 0.0, -1.0)), &hook.map(|p| vec2(p.0, p.1)), 3.0);
    let bar = boxed(8.0, 2.0, -1.0, 12.0, 1.0, 3.0);
    let plate = boxed(-2.0, -2.0, 0.0, 26.0, 10.0, 1.0);
    let areas = 22.0 + 4.0 + 9.0;
    for t in [Transform::IDENTITY, Transform::rotate(Vec3::ZERO, Vec3::Z, PI), turned()] {
        let [plate, hook, bar] = [&plate, &hook, &bar].map(|b| b.transformed(&t));
        let one = subtract(&subtract(&plate, &hook).unwrap(), &bar).unwrap();
        let all = subtract(&plate, &union(&hook, &bar).unwrap()).unwrap();
        let both = subtract_all(&plate, &[bar, hook]).unwrap();
        for b in [one, all, both] {
            check(&b, 1e-6).unwrap();
            assert!((volume(&b) - (260.0 - areas - 12.0)).abs() < 1e-9, "{}", volume(&b));
            assert_eq!(b.face_count(), 6 + 8 + 4);
            for (id, f) in b.faces().filter(|f| f.1.loops.len() > 1) {
                let groups = b.chart(id).regions().unwrap();
                assert!(groups.iter().all(|g| *g == groups[0]), "{:?} in {f:?}", groups);
            }
        }
    }
}

/// A circle that runs clockwise around nothing bounds no region of a plane, and on a
/// ball it bounds the rest.
#[test]
fn a_hole_without_an_outer_border_bounds_no_region() {
    let rod = cylinder(&Frame::WORLD, 1.0, 1.0);
    let rim = rod.edges().find(|e| e.1.geom.mid().z > 0.5).unwrap().1.geom.clone();
    let chart = |s: &Surface, fwd: bool| {
        let l = LoopChart::new(s, true, [(rim.clone(), fwd)]);
        Chart::from_loops(s.clone(), true, [Arc::new(l)].into_iter().collect())
    };
    let plane = Surface::plane(Vec3::Z, Vec3::Z);
    let ball = Surface::Sphere { f: Frame::WORLD, r: 2f64.sqrt() };
    let ccw = {
        let (p, d) = rim.curve.d1(rim.t0);
        (p - Vec3::Z).cross(d).z > 0.0
    };
    assert!(chart(&plane, ccw).regions().is_some());
    assert!(chart(&plane, !ccw).regions().is_none());
    assert!(chart(&ball, ccw).regions().is_some());
    assert!(chart(&ball, !ccw).regions().is_some());
    // Above and below the circle, one of the two holds the point.
    for (p, above) in [(vec3(0.0, 0.0, 2f64.sqrt()), true), (vec3(2f64.sqrt(), 0.0, 0.0), false)] {
        assert_eq!(chart(&ball, ccw).contains(p), above);
        assert_eq!(chart(&ball, !ccw).contains(p), !above);
    }
}

/// Directions spread evenly over a ball.
fn around(n: usize) -> impl Iterator<Item = Vec3> {
    (0..n).map(move |i| {
        let z = 1.0 - (2 * i + 1) as f64 / n as f64;
        let (r, a) = ((1.0 - z * z).sqrt(), 2.399963229728653 * i as f64);
        vec3(r * a.cos(), r * a.sin(), z)
    })
}

/// A face with so many edges that it gets a tree. On a ball the columns are no straight
/// lines, so the tree must not be asked about them.
#[test]
fn a_ball_with_many_dimples() {
    let r: f64 = 5.0;
    let ball = sphere(&Frame::WORLD, r);
    // Each dimple is a small ball around a point of the large one.
    let tools: Vec<Body> = around(40).map(|d| sphere(&Frame::WORLD.at(d * r), 0.5)).collect();
    let golf = subtract_all(&ball, &tools).unwrap();
    check(&golf, 1e-6).unwrap();
    // The common part of two balls, one centred on the other.
    let q: f64 = 0.5;
    let lens = PI * q.powi(3) * (2.0 / 3.0 - q / (4.0 * r));
    let want = 4.0 / 3.0 * PI * r.powi(3) - 40.0 * lens;
    assert!((volume(&golf) - want).abs() < 1e-9 * want, "{} and not {want}", volume(&golf));
    for t in [Transform::IDENTITY, turned()] {
        let golf = golf.transformed(&t);
        // Many faces ask the ball for its edges, which builds the tree.
        let mut dice = Body::new();
        around(12)
            .for_each(|d| dice.append(&boxed(4.9 * d.x, 4.9 * d.y, 4.9 * d.z, 0.1, 0.1, 0.1)));
        check(&intersect(&golf, &dice.transformed(&t)).unwrap(), 1e-6).unwrap();
        let id = golf.faces().max_by_key(|f| f.1.loops.len()).unwrap().0;
        assert_eq!(golf.face(id).loops.len(), 40);
        for d in around(997) {
            let near = around(40).map(|c| (c * r).dist(d * r)).fold(f64::INFINITY, f64::min);
            if (near - q).abs() < 1e-3 {
                continue;
            }
            let want = if near > q { Loc::In } else { Loc::Out };
            assert_eq!(golf.chart(id).locate(t.point(d * r), TOL), want, "{d:?}");
        }
    }
}

/// A circle on a ball that is tilted a little against the axis of the ball is not
/// one of constant height.
#[test]
fn a_ball_cut_by_a_plane_that_is_tilted_a_little() {
    let r = 5.0;
    let ball = sphere(&Frame::WORLD, r);
    for tilt in [0.001, 0.02, 0.3] {
        let n = vec3(tilt, 0.0, 1.0).unit();
        let f = Frame::from_z(n * 1.0, n);
        let slab = block(&f.at(f.to_world(vec3(-9.0, -9.0, 0.0))), vec3(18.0, 18.0, 9.0));
        let cap = intersect(&ball, &slab).unwrap();
        let bowl = subtract(&ball, &slab).unwrap();
        let h = r - 1.0;
        assert!((volume(&cap) - PI * h * h * (r - h / 3.0)).abs() < 1e-9);
        for (body, sign) in [(&cap, 1.0), (&bowl, -1.0)] {
            let id = body.faces().find(|f| !f.1.surface.is_plane()).unwrap().0;
            for i in 0..90 {
                let a = TAU * i as f64 / 90.0;
                for off in [-0.3, -0.004, -1e-4, 1e-4, 0.004, 0.3] {
                    // At the height `off` over the plane.
                    let z: f64 = 1.0 + off;
                    let p = n * z + (f.x * a.cos() + f.y * a.sin()) * (r * r - z * z).sqrt();
                    let want = if off * sign > 0.0 { Loc::In } else { Loc::Out };
                    assert_eq!(body.chart(id).locate(p, TOL), want, "tilt {tilt}, {off} at {a}");
                }
            }
        }
    }
}

/// A point well inside a face is inside, also in faces with a wide hole or with a border
/// that goes round.
#[test]
fn points_inside_faces_of_many_shapes() {
    let washer = subtract(
        &cylinder(&Frame::WORLD, 3.0, 1.0),
        &cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -1.0)), 2.0, 3.0),
    )
    .unwrap();
    let band =
        intersect(&sphere(&Frame::WORLD, 3.0), &boxed(-4.0, -4.0, 1.0, 8.0, 8.0, 1e-3)).unwrap();
    let ring = torus(&Frame::WORLD, 3.0, 1.0);
    let sliced = subtract(&ring, &boxed(-5.0, -5.0, 0.0, 10.0, 10.0, 2.0)).unwrap();
    let piece = intersect(&ring, &boxed(0.0, 0.0, -2.0, 5.0, 5.0, 4.0)).unwrap();
    let spike = cone(&Frame::WORLD, 1.0, 0.0, 3.0);
    let blunt = subtract(&spike, &boxed(-2.0, -2.0, 2.0, 4.0, 4.0, 2.0)).unwrap();
    for b in [washer, band, ring, sliced, piece, spike, blunt] {
        for t in [Transform::IDENTITY, Transform::translate(vec3(-0.7, 1.9, 0.3))] {
            let b = b.transformed(&t);
            for (id, f) in b.faces() {
                let p = b.chart(id).interior_point().unwrap();
                assert!(f.surface.dist(p).abs() < 1e-12 * (1.0 + p.norm()));
                assert_eq!(b.chart(id).locate(p, 1e-5), Loc::In, "{p:?} in {f:?}");
                // One side of the face is inside the solid and the other is not.
                let n = f.normal(p) * 1e-5;
                assert_eq!(heartwood::boolean::point_in_body(&b, p - n, 1e-9), Some(true), "{p:?}");
                assert_eq!(
                    heartwood::boolean::point_in_body(&b, p + n, 1e-9),
                    Some(false),
                    "{p:?}"
                );
            }
        }
    }
}

/// How far the point that stands for a face is from its border.
fn clearance(b: &Body, id: FaceId) -> f64 {
    let p = b.chart(id).interior_point().unwrap();
    let edges = b.face(id).fins().map(|x| b.edge(x.edge).geom.nearest(p).1);
    edges.fold(f64::INFINITY, f64::min)
}

/// `Chart::interior_point` takes the widest gap of all columns, and two columns through
/// a wall that is upright but for rounding are as wide as any other, or wider by the last
/// bit. The point is then 0 away from the border on five of the six faces.
#[test]
#[ignore = "the point well inside a square lies on its border"]
fn points_well_inside_the_faces_of_a_turned_cube() {
    let f = Frame::from_zx(Vec3::ZERO, vec3(1.0, 2.0, 2.0), vec3(2.0, 1.0, -2.0));
    let cube = block(&f, vec3(1.0, 1.0, 1.0));
    for (id, _) in cube.faces() {
        assert!(clearance(&cube, id) > 0.1, "face {}: {:e}", id.0, clearance(&cube, id));
    }
}

/// The widest column of a washer is the one that just misses the hole, so the point is
/// 6.7e-6 from the rim of the hole although the ring is a hundredth wide.
#[test]
#[ignore = "the point well inside a washer lies next to its hole"]
fn a_point_well_inside_a_washer() {
    let hole = cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -1.0)), 2.99, 3.0);
    let washer = subtract(&cylinder(&Frame::WORLD, 3.0, 1.0), &hole).unwrap();
    for (id, _) in washer.faces().filter(|f| f.1.surface.is_plane()) {
        assert!(clearance(&washer, id) > 1e-3, "{:e}", clearance(&washer, id));
    }
}
