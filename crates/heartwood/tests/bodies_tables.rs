//! What a body keeps, what an edit clears, and what moving and joining bodies keeps.

#[path = "common/lists.rs"]
mod lists;

use heartwood::geom::{Curve, Surface};
use heartwood::mass::mass;
use heartwood::math::{Aabb, Frame, Point, Transform, Vec3, sin_cos, vec::vec3};
use heartwood::primitives::{block, cone, cylinder, sphere, torus};
use heartwood::query::{Side, contains};
use heartwood::topo::{Body, EdgeGeom, FaceId, VertId, check};
use lists::Lists;
use std::f64::consts::PI;

const W: Frame = Frame::WORLD;

#[test]
fn moving_and_joining_keep_tags_and_tolerances() {
    let mut l = Lists::of(&block(&W, Vec3::splat(2.0)));
    l.verts[5].1 = 1e-6;
    let plain = l.body();
    let mut b = Body::new();
    plain.vertices().for_each(|(_, v)| _ = b.add_vertex_tol(v.p, v.tol));
    plain.edges().for_each(|(_, e)| _ = b.add_edge(e.geom.clone(), e.v));
    for (id, f) in plain.faces() {
        b.add_face(f.clone().with_tag(70 + id.0 as u64));
    }
    let tags = |b: &Body| b.faces().map(|(_, f)| f.tag).collect::<Vec<_>>();
    let want: Vec<u64> = (70..76).collect();
    let large = b.transformed(&Transform::scale(Vec3::ZERO, 10.0));
    assert_eq!(tags(&large), want);
    assert!((large.vertex(VertId(5)).tol - 1e-5).abs() < 1e-20);
    let mut two = sphere(&W.at(Vec3::splat(9.0)), 1.0);
    two.append(&b);
    assert_eq!(tags(&two)[1..], want);
    assert_eq!(two.vertex(VertId(5)).tol, 1e-6);
    assert_eq!(two.shells().iter().map(|s| s.len()).collect::<Vec<_>>(), [1, 6]);
}

/// Every edge leads from each of its faces to the other one.
#[test]
fn the_face_beyond_an_edge() {
    let b = block(&W, Vec3::splat(1.0));
    for (id, f) in b.faces() {
        for x in f.fins() {
            let mate = b.edge(x.edge).mate(x.fwd);
            assert!(mate.face != id && mate.fwd != x.fwd);
        }
    }
}

#[test]
fn edges_and_vertices_go_when_nobody_uses_them() {
    let mut b = block(&W, Vec3::splat(1.0));
    for f in 0..6 {
        assert!(b.remove_face(FaceId(f)).is_some());
        assert!(b.remove_face(FaceId(f)).is_none());
    }
    assert!(b.is_empty() && b.is_closed() && b.bbox().is_empty());
    let (edges, verts): (Vec<_>, Vec<_>) =
        (b.edges().map(|e| e.0).collect(), b.vertices().map(|v| v.0).collect());
    edges[1..].iter().for_each(|&e| b.remove_edge(e));
    assert_eq!(b.edge_count(), 1);
    verts.iter().for_each(|&v| b.remove_vertex(v));
    assert_eq!(b.vertex_count(), 2, "the ends of the edge that is left");
    b.remove_edge(edges[0]);
    verts.iter().for_each(|&v| b.remove_vertex(v));
    assert_eq!((b.edge_count(), b.vertex_count()), (0, 0));
}

/// What was worked out for one version may not show in the next one.
#[test]
fn an_edit_clears_what_was_worked_out() {
    let small = block(&W, Vec3::splat(1.0));
    let mut b = small.clone();
    let p = vec3(5.5, 0.5, 0.5);
    for _ in 0..200 {
        assert_eq!(contains(&b, p, 1e-9), Side::Out);
    }
    assert!(b.bbox().max.x == 1.0 && b.is_closed() && (mass(&b).volume - 1.0).abs() < 1e-14);
    b.append(&block(&W.at(Vec3::X * 5.0), Vec3::splat(1.0)));
    assert_eq!(contains(&b, p, 1e-9), Side::In);
    assert_eq!(b.bbox().max.x, 6.0);
    assert!((mass(&b).volume - 2.0).abs() < 1e-14);
    b.remove_face(FaceId(7));
    assert!(!b.is_closed() && mass(&b).volume.is_nan() && mass(&b).area > 10.9);
    assert_eq!(contains(&b, p, 1e-9), Side::Out, "an open body has no inside");
    assert_eq!(small.bbox().max.x, 1.0);
    // In a chunk of its own nothing else changes either.
    let mut many = Body::new();
    for i in 0..40 {
        many.append(&block(&W.at(Vec3::X * (2.0 * i as f64)), Vec3::splat(1.0)));
    }
    assert!((mass(&many).volume - 40.0).abs() < 1e-10 && many.bbox().max.x == 79.0);
    for f in 0..6 {
        many.remove_face(FaceId(39 * 6 + f));
    }
    assert!((mass(&many).volume - 39.0).abs() < 1e-10 && many.bbox().max.x == 77.0);
}

fn near(a: Point, b: Point) -> bool {
    a.dist(b) < 1e-9
}

/// The box of a face holds the far points of its surface that are in the face, and not
/// those of the rest of the surface.
#[test]
fn boxes_of_round_faces() {
    let f = Frame::from_z(vec3(1.0, 2.0, 3.0), vec3(1.0, 2.0, 2.0));
    // A disc with this normal and radius reaches so far along the axes.
    let disc = |r: f64| {
        let n = f.z;
        vec3((1.0 - n.x * n.x).sqrt(), (1.0 - n.y * n.y).sqrt(), (1.0 - n.z * n.z).sqrt()) * r
    };
    let one = Vec3::splat(1.0);
    let ends = |a: Point, r: f64, b: Point, s: f64| {
        let (x, y) = (disc(r), disc(s));
        Aabb { min: (a - x).min(b - y), max: (a + x).max(b + y) }
    };
    let top = f.o + f.z * 4.0;
    for (body, want) in [
        (cylinder(&f, 2.0, 4.0), ends(f.o, 2.0, top, 2.0)),
        (cone(&f, 2.0, 0.5, 4.0), ends(f.o, 2.0, top, 0.5)),
        (cone(&f, 2.0, 0.0, 4.0), ends(f.o, 2.0, top, 0.0)),
        (sphere(&f, 2.0), Aabb { min: f.o - one * 2.0, max: f.o + one * 2.0 }),
        (torus(&f, 3.0, 1.0), Aabb { min: f.o - disc(3.0) - one, max: f.o + disc(3.0) + one }),
    ] {
        let got = body.bbox();
        assert!(near(got.min, want.min) && near(got.max, want.max), "{got:?} {want:?}");
    }
    // A ball without its top.
    let low = heartwood::boolean::subtract(
        &sphere(&W, 2.0),
        &block(&W.at(vec3(-3.0, -3.0, 1.0)), Vec3::splat(6.0)),
    );
    let got = low.unwrap().bbox();
    assert!(near(got.min, one * -2.0) && near(got.max, vec3(2.0, 2.0, 1.0)), "{got:?}");
}

/// The closest point of a piece of a curve against 20,000 points of it.
#[test]
fn closest_points_of_pieces_of_curves() {
    let f = Frame::from_zx(vec3(0.3, 0.1, -0.2), vec3(0.2, 0.1, 1.0), vec3(1.0, 0.4, 0.0));
    let curves = [
        (Curve::Circle { f, r: 2.0 }, 0.3, 1.9),
        (Curve::Circle { f, r: 2.0 }, 0.3, 5.9),
        (Curve::Ellipse { f, a: 3.0, b: 1.0 }, 0.2, 3.3),
        (Curve::Ellipse { f, a: 3.0, b: 1.0 }, 2.0, 7.5),
        (Curve::Hyperbola { f, a: 1.0, b: 0.7 }, -1.0, 2.0),
        (Curve::Parabola { f, focal: 0.3 }, -2.0, 1.0),
        (Curve::line(f.o, f.o + f.x), -1.0, 2.0),
    ];
    for (c, t0, t1) in curves {
        let g = EdgeGeom::new(c, t0, t1);
        let n = 20_000;
        let all: Vec<Point> =
            (0..=n).map(|i| g.curve.eval(t0 + (t1 - t0) * i as f64 / n as f64)).collect();
        for i in 0..60 {
            let (s, c) = sin_cos(i as f64 * 0.7);
            let p = f.to_world(vec3(4.0 * c, 3.0 * s, 0.2) * (0.05 + i as f64 / 40.0));
            let (t, d) = g.nearest(p);
            assert!((t0..=t1).contains(&t) && (g.curve.eval(t).dist(p) - d).abs() < 1e-14);
            let least = all.iter().map(|q| q.dist(p)).fold(f64::INFINITY, f64::min);
            assert!(d <= least + 1e-12, "{:?} from {p:?}: {d} at {t}, but {least}", g.curve);
        }
    }
}

/// A mirror turns loops around, and the body stays a solid of the same size.
#[test]
fn mirrored_bodies_are_solids() {
    let part = heartwood::boolean::subtract(
        &block(&W, vec3(4.0, 3.0, 2.0)),
        &cone(&W.at(vec3(1.0, 1.0, -1.0)), 0.3, 0.9, 4.0),
    )
    .unwrap();
    let volume = 24.0 - PI * 2.0 / 3.0 * (0.45 * 0.45 + 0.45 * 0.75 + 0.75 * 0.75);
    let t = Transform::mirror(vec3(0.0, 1.0, 0.0), vec3(1.0, 2.0, 0.3));
    for b in [part.clone(), part.transformed(&t), part.transformed(&t).transformed(&t)] {
        check(&b, 1e-9).unwrap();
        assert!((mass(&b).volume - volume).abs() < 1e-12);
    }
    let wall = part.transformed(&t);
    let cones = wall.faces().filter(|f| matches!(f.1.surface, Surface::Cone { .. }));
    assert_eq!(cones.map(|f| f.1.sense).collect::<Vec<_>>(), [false]);
}

/// Two cubes that touch at a corner have a vertex each there. When another solid gets to
/// this place the edges of both go to one vertex, and the other one has to go.
#[test]
fn two_vertices_at_one_place_become_one() {
    use heartwood::boolean::{intersect, subtract, union};
    let mut a = block(&W, Vec3::splat(2.0));
    a.append(&block(&W.at(Vec3::splat(2.0)), Vec3::splat(2.0)));
    for x in [vec3(2.0, 1.0, 1.0), vec3(1.0, 2.0, 2.0), vec3(2.0, 2.0, 1.0), vec3(0.0, 2.0, 1.0)] {
        for y in [vec3(4.0, 3.0, 2.0), vec3(2.0, 4.0, 2.0), vec3(3.0, 0.0, 3.0)] {
            let size = (y - x).abs();
            if size.x.min(size.y).min(size.z) == 0.0 {
                continue;
            }
            let b = heartwood::primitives::block_between(x, y);
            let shared = |o: f64| {
                let past =
                    |i: usize| (x[i].max(y[i]).min(o + 2.0) - x[i].min(y[i]).max(o)).max(0.0);
                past(0) * past(1) * past(2)
            };
            let (common, whole) = (shared(0.0) + shared(2.0), size.x * size.y * size.z);
            for (got, want) in [
                (union(&a, &b), 16.0 + whole - common),
                (subtract(&a, &b), 16.0 - common),
                (subtract(&b, &a), whole - common),
                (intersect(&a, &b), common),
            ] {
                let got = got.unwrap();
                assert_eq!(check(&got, 1e-9), Ok(()), "{x:?} {y:?}");
                let volume = if got.is_empty() { 0.0 } else { mass(&got).volume };
                assert!((volume - want).abs() < 1e-12, "{x:?} {y:?}: {volume} {want}");
            }
        }
    }
}

/// A clone of a face that gets other loops may not answer with the layout of the old ones.
#[test]
fn a_clone_of_a_face_forgets_its_layout() {
    let (small, large) = (block(&W, Vec3::splat(1.0)), block(&W, Vec3::splat(4.0)));
    let far = vec3(3.0, 3.0, 0.0);
    assert!(!small.chart(FaceId(0)).contains(far));
    let mut b = Body::new();
    large.vertices().for_each(|v| _ = b.add_vertex(v.1.p));
    large.edges().for_each(|e| _ = b.add_edge(e.1.geom.clone(), e.1.v));
    for (id, f) in large.faces() {
        let mut g = small.face(id).clone();
        (g.surface, g.loops) = (f.surface.clone(), f.loops.clone());
        b.add_face(g);
    }
    assert!(b.chart(FaceId(0)).contains(far));
    assert_eq!(b.face_bbox(FaceId(0)).max, vec3(4.0, 4.0, 0.0));
}

/// Versions of a ball share the loops of their cuts, and a loop keeps its layout. The
/// layout depends on the axis, which moves when a cut comes near a pole. The answers have
/// to be those of a body that was put together anew.
#[test]
fn cuts_of_a_ball_in_any_order() {
    let mut r = heartwood::audit::Rng::new(21);
    let ways = [Vec3::X, Vec3::Z, -Vec3::Z, Vec3::Y, -Vec3::X, vec3(1.0, 1.0, 1.0)];
    for first in 0..ways.len() {
        let mut b = sphere(&W, 2.0);
        for k in 0..ways.len() {
            let z = ways[(first + k) % ways.len()].unit();
            let f = Frame::from_z(z * 1.7, z);
            // A square pin that goes 0.3 deep into the ball.
            let pin = block(&f.at(f.o - (f.x + f.y) * 0.3), vec3(0.6, 0.6, 1.0));
            b = heartwood::boolean::subtract(&b, &pin).unwrap();
            check(&b, 1e-9).unwrap();
            let new = Lists::of(&b.transformed(&Transform::IDENTITY)).body();
            let (x, y) = (mass(&b), mass(&new));
            assert!((x.volume - y.volume).abs() < 1e-12 && (x.area - y.area).abs() < 1e-12);
            let id = new.faces().position(|f| matches!(f.1.surface, Surface::Sphere { .. }));
            let id = FaceId(id.unwrap() as u32);
            let old = b.faces().find(|f| matches!(f.1.surface, Surface::Sphere { .. })).unwrap().0;
            for _ in 0..200 {
                let p = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5).unit() * 2.0;
                assert_eq!(b.chart(old).contains(p), new.chart(id).contains(p), "{p:?}");
            }
        }
    }
}
