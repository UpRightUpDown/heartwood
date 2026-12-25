//! Distances, clashes, groups, sections and splits against exact answers.

use heartwood::mass::mass;
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::{block, cone, cylinder, sphere, torus};
use heartwood::query::Entity;
use heartwood::relate::{Clash, Group, RelateError, clash, closer_than, distance, section, split};
use heartwood::topo::{Body, FaceId, check};
use heartwood::{Placed, audit::Rng};
use std::f64::consts::PI;

const W: Frame = Frame::WORLD;

fn turned(i: usize) -> Transform {
    let turn = Transform::rotate(Vec3::ZERO, vec3(0.3, -0.5, 0.8), 0.7);
    [Transform::IDENTITY, turn, Transform::translate(vec3(2e5, -1e5, 3e4)).after(&turn)][i]
}
fn cube(x: f64, y: f64, z: f64, side: f64) -> Body {
    block(&W.at(vec3(x, y, z)), Vec3::splat(side))
}
fn both(mut a: Body, b: &Body) -> Body {
    a.append(b);
    a
}
/// A block of 4 with a hollow of 2 in its middle.
fn hollow() -> Body {
    heartwood::boolean::subtract(&cube(-2.0, -2.0, -2.0, 4.0), &cube(-1.0, -1.0, -1.0, 2.0))
        .unwrap()
}

/// Asks everything there is to ask about two solids, both ways round.
fn assert_apart(name: &str, a: &Body, b: &Body, dist: f64, want: Clash) {
    for i in 0..3 {
        let (a, b) = (&a.transformed(&turned(i)), &b.transformed(&turned(i)));
        for (x, y) in [(a, b), (b, a)] {
            let d = distance(x, y).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!((d.clash, clash(x, y)), (want, Ok(want)), "{name} {i}: {d:?}");
            assert!((d.dist - dist).abs() < 1e-9, "{name} {i}: {} {dist}", d.dist);
            assert!((d.p[0].dist(d.p[1]) - d.dist).abs() < 1.1e-7, "{name} {i}: {d:?}");
            for (body, (p, on)) in [x, y].iter().zip(d.p.iter().zip(d.on)) {
                let off = match on {
                    Some(Entity::Face(f)) => body.face(f).surface.dist(*p).abs(),
                    Some(Entity::Edge(e)) => body.edge(e).geom.nearest(*p).1,
                    Some(Entity::Vertex(v)) => body.vertex(v).p.dist(*p),
                    None => 0.0,
                };
                assert!(off < 1e-7, "{name} {i}: {on:?} is not at {p:?}");
            }
            // None is closer than 0 or than the distance, all are closer than a bit more.
            assert_eq!(closer_than(x, y, 0.0), Ok(false), "{name}");
            assert_eq!(closer_than(x, y, dist + 1e-3), Ok(true), "{name}");
            if dist > 0.0 {
                assert_eq!(closer_than(x, y, 0.9 * dist), Ok(false), "{name}");
                assert_eq!(closer_than(x, y, 0.4 * dist), Ok(false), "{name}");
            } else {
                assert_eq!(closer_than(x, y, 1e-9), Ok(true), "{name}");
            }
        }
    }
}

#[test]
fn distances_of_every_kind() {
    use Clash::*;
    let one = cube(0.0, 0.0, 0.0, 1.0);
    let rod = |x: f64, y: f64, z: f64, r: f64, h: f64| cylinder(&W.at(vec3(x, y, z)), r, h);
    let ball = |x: f64, y: f64, z: f64, r: f64| sphere(&W.at(vec3(x, y, z)), r);
    let tip = cone(&W, 1.0, 0.0, 2.0);
    let down = Frame { o: vec3(0.0, 0.0, 5.0), x: Vec3::X, y: -Vec3::Y, z: -Vec3::Z };
    let ring = torus(&W, 3.0, 1.0);
    let lying = Frame::from_z(vec3(-2.0, 0.0, 3.0), Vec3::X);
    for (name, a, b, dist, want) in [
        ("face and face", &one, &cube(1.5, 0.2, 0.2, 0.5), 0.5, Apart),
        ("edge and edge", &one, &cube(2.0, 2.0, 0.0, 1.0), 2f64.sqrt(), Apart),
        ("corner and corner", &one, &cube(3.0, 3.0, 2.0, 1.0), 3.0, Apart),
        ("faces that touch", &one, &cube(1.0, 0.2, 0.2, 0.5), 0.0, Touch),
        ("edges that touch", &one, &cube(1.0, 1.0, 0.0, 1.0), 0.0, Touch),
        ("corners that touch", &one, &cube(1.0, 1.0, 1.0, 1.0), 0.0, Touch),
        ("a gap below the tolerance", &one, &cube(1.0 + 5e-8, 0.0, 0.0, 1.0), 0.0, Touch),
        ("a gap of ten times that", &one, &cube(1.0 + 1e-6, 0.0, 0.0, 1.0), 1e-6, Apart),
        ("corners that overlap", &one, &cube(0.999, 0.999, 0.999, 1.0), 0.0, Overlap),
        ("the same solid", &one, &one, 0.0, Overlap),
        // Their boxes overlap, but not in the middle.
        ("one in a hollow", &hollow(), &cube(-0.5, -0.5, -0.5, 1.0), 0.5, Apart),
        ("one that fills a hollow", &hollow(), &cube(-1.0, -1.0, -1.0, 2.0), 0.0, Touch),
        ("one in the wall", &hollow(), &cube(1.25, 1.25, 1.25, 0.5), 0.0, Overlap),
        (
            "one lump of two in the wall",
            &hollow(),
            &both(cube(1.25, 1.25, 1.25, 0.5), &cube(9.0, 0.0, 0.0, 1.0)),
            0.0,
            Overlap,
        ),
        ("a ball in the wall", &hollow(), &ball(1.5, 1.5, 1.5, 0.25), 0.0, Overlap),
        ("balls", &ball(0.0, 0.0, 0.0, 1.0), &ball(3.0, 4.0, 0.0, 2.0), 2.0, Apart),
        ("balls that touch", &ball(0.0, 0.0, 0.0, 1.0), &ball(3.0, 0.0, 0.0, 2.0), 0.0, Touch),
        // One lies along x, the other one stands at y = -2.
        ("crossed rods", &cylinder(&lying, 0.5, 4.0), &rod(0.0, -2.0, 0.0, 0.5, 6.0), 1.0, Apart),
        (
            "rods side by side",
            &rod(0.0, 0.0, 0.0, 1.0, 2.0),
            &rod(3.0, 0.0, 1.0, 1.0, 2.0),
            1.0,
            Apart,
        ),
        (
            "a rod through a rod",
            &rod(0.0, 0.0, 0.0, 1.0, 2.0),
            &rod(0.0, 0.0, -1.0, 0.5, 4.0),
            0.0,
            Overlap,
        ),
        ("tips", &tip, &cone(&down, 1.0, 0.0, 2.0), 1.0, Apart),
        ("a tip over a block", &tip, &cube(-0.5, -0.5, 3.0, 1.0), 1.0, Apart),
        ("a tip that touches", &tip, &cube(-0.5, -0.5, 2.0, 1.0), 0.0, Touch),
        ("a ball in the hole of a ring", &ring, &ball(0.0, 0.0, 0.0, 1.5), 0.5, Apart),
        ("a ring around a rod", &ring, &rod(0.0, 0.0, -5.0, 2.0, 10.0), 0.0, Touch),
        ("a ball in the tube of a ring", &ring, &ball(3.0, 0.0, 0.0, 0.5), 0.0, Overlap),
        ("a ball over a ring", &ring, &ball(0.0, 3.0, 4.0, 1.0), 2.0, Apart),
    ] {
        assert_apart(name, a, b, dist, want);
    }
}

#[test]
fn questions_without_an_answer() {
    use RelateError::*;
    let one = cube(0.0, 0.0, 0.0, 1.0);
    let far = cube(2e7, 0.0, 0.0, 1.0);
    let mut open = one.clone();
    open.remove_face(FaceId(0));
    for (b, why) in [(&Body::new(), Empty), (&far, TooFar), (&open, NotSolid)] {
        assert_eq!(distance(&one, b).unwrap_err(), why);
        assert_eq!(distance(b, &one).unwrap_err(), why);
        assert_eq!(clash(b, &one).unwrap_err(), why);
        assert_eq!(closer_than(&one, b, 1.0).unwrap_err(), why);
        assert_eq!(section(b, Vec3::ZERO, Vec3::Z).unwrap_err(), why);
        assert_eq!(split(b, Vec3::ZERO, Vec3::Z).unwrap_err(), why);
        if why != Empty {
            assert_eq!(Group::new(vec![one.clone(), b.clone()]).err(), Some(why));
        }
    }
    for x in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(closer_than(&one, &one, x), Err(BadNumber));
        assert_eq!(Group::new(vec![one.clone()]).unwrap().clashes(x).unwrap_err(), BadNumber);
    }
    assert_eq!(split(&one, Vec3::ZERO, Vec3::ZERO).unwrap_err(), NoNormal);
    assert_eq!(split(&one, Vec3::X * f64::NAN, Vec3::X).unwrap_err(), BadNumber);
}

/// A group gives the answers of its pairs.
#[test]
fn groups_answer_like_their_pairs() {
    let mut r = Rng::new(4);
    let mut bodies: Vec<Body> = Vec::new();
    for i in 0..40 {
        let mut u = || r.unit();
        let f = Frame::from_z(vec3(u(), u(), u()) * 8.0, vec3(u() - 0.5, u() - 0.5, u() - 0.5));
        bodies.push(match i % 4 {
            0 => sphere(&f, 0.5),
            1 => block(&f, vec3(0.5, 0.8, 1.1)),
            2 => cylinder(&f, 0.3, 1.0),
            _ => Body::new(),
        });
    }
    // Two that are equally far from the origin, two that touch, and one next to them.
    bodies.push(sphere(&W.at(vec3(-3.0, 0.0, 0.0)), 1.0));
    bodies.push(sphere(&W.at(vec3(0.0, -3.0, 0.0)), 1.0));
    bodies.push(cube(-20.0, 0.0, 0.0, 1.0));
    bodies.push(cube(-19.0, 0.0, 0.0, 1.0));
    bodies.push(cube(-17.5, 0.0, 0.0, 1.0));
    let group = Group::new(&bodies[..]).unwrap();
    let placed: Vec<Placed> = bodies.iter().map(|b| Placed::from(b.clone())).collect();
    let copies = Group::of_copies(&placed[..]).unwrap();
    for clearance in [0.0, 0.3, 0.5, 2.0] {
        let mut want = Vec::new();
        for i in 0..bodies.len() {
            for j in i + 1..bodies.len() {
                if let Ok(d) = distance(&bodies[i], &bodies[j])
                    && (d.clash != Clash::Apart || d.dist < clearance)
                {
                    want.push((i, j, d.dist, d.clash));
                }
            }
        }
        assert!(want.iter().any(|x| x.3 == Clash::Touch));
        for g in [&group, &copies] {
            let got = g.clashes(clearance).unwrap();
            assert!(got.unclear.is_empty());
            let got: Vec<_> =
                got.pairs.iter().map(|c| (c.a, c.b, c.distance.dist, c.distance.clash)).collect();
            assert_eq!(got.len(), want.len(), "{clearance}");
            for (x, y) in got.iter().zip(&want) {
                assert!((x.0, x.1, x.3) == (y.0, y.1, y.3) && (x.2 - y.2).abs() < 1e-9);
            }
        }
    }
    for i in 0..60 {
        let p = vec3(r.unit(), r.unit(), r.unit()) * 12.0 - Vec3::splat(2.0);
        let p = if i == 0 { Vec3::ZERO } else { p };
        let probe = sphere(&W.at(p), 0.1);
        let all = bodies.iter().enumerate().filter(|b| !b.1.is_empty());
        let least = all
            .map(|(i, b)| (distance(b, &probe).unwrap().dist, i))
            .fold((f64::INFINITY, 0), |x, y| if y.0 < x.0 { y } else { x });
        let (at, d) = group.nearest(&probe).unwrap().unwrap();
        assert!((d.dist - least.0).abs() < 1e-12 && (d.dist == 0.0 || at == least.1), "{p:?}");
        let near = group.nearest_to_point(p).unwrap().unwrap();
        // The point is inside, or as far from the solid as the ball and its radius.
        assert!((near.dist - 0.1).max(0.0) - least.0 < 1e-9, "{p:?} {near:?} {least:?}");
        assert!((near.p.dist(p) - near.dist).abs() < 1e-12);
    }
    // The first of two that are equally close.
    let two = [sphere(&W.at(Vec3::X * 3.0), 1.0), sphere(&W.at(Vec3::X * -3.0), 1.0)];
    for (a, b) in [(0, 1), (1, 0)] {
        let pair = [two[a].clone(), two[b].clone()];
        let g = Group::new(&pair[..]).unwrap();
        assert_eq!(g.nearest_to_point(Vec3::ZERO).unwrap().unwrap().body, 0);
        assert_eq!(g.nearest(&sphere(&W, 0.5)).unwrap().unwrap().0, 0);
    }
}

#[test]
fn sections_and_splits() {
    // A block of 8 by 4 by 2 with a round hole, and a rod in the hole.
    let plate = block(&W, vec3(8.0, 4.0, 2.0));
    let plate =
        heartwood::boolean::subtract(&plate, &cylinder(&W.at(vec3(4.0, 2.0, -1.0)), 1.0, 4.0));
    let all = both(plate.unwrap(), &cylinder(&W.at(vec3(4.0, 2.0, 0.0)), 0.5, 2.0));
    let flat = 32.0 - PI + 0.25 * PI;
    for i in 0..3 {
        let t = turned(i);
        let b = all.transformed(&t);
        let cut = |o: Vec3, n: Vec3| section(&b, t.point(o), t.dir(n)).unwrap();
        for n in [Vec3::Z, Vec3::Z * -3.0, Vec3::Z * 1e-200] {
            let s = cut(vec3(0.0, 0.0, 0.7), n);
            assert!((s.area() - flat).abs() < 1e-8, "{}", s.area());
            // The outer boundary, its hole, and the rod.
            assert_eq!(s.outlines.iter().map(|o| o.hole).collect::<Vec<_>>(), [false, true, false]);
            let p = s.profile().unwrap();
            assert!((p.area() - flat).abs() < 1e-8);
        }
        // Outer boundaries run counter-clockwise.
        let s = cut(vec3(0.0, 2.0, 0.0), Vec3::Y);
        assert!((s.area() - 2.0 * 7.0).abs() < 1e-8 && s.outlines.len() == 3);
        for o in &s.outlines {
            let twice: Vec3 = o
                .curves
                .iter()
                .map(|c| c.ends()[0].cross(c.ends()[1]))
                .fold(Vec3::ZERO, |x, y| x + y);
            assert!(twice.dot(s.frame.z) > 0.0 && !o.hole);
        }
        // In a face the solid below the plane counts.
        for (z, n, want) in [
            (2.0, 1.0, flat),
            (2.0, -1.0, 0.0),
            (0.0, 1.0, 0.0),
            (0.0, -1.0, flat),
            (5.0, 1.0, 0.0),
        ] {
            let s = cut(Vec3::Z * z, Vec3::Z * n);
            assert!((s.area() - want).abs() < 1e-8, "{z} {n}: {}", s.area());
            assert_eq!(s.is_empty(), want == 0.0);
        }
        for (z, below) in [(-1.0, 0.0), (0.0, 0.0), (0.5, 0.25), (2.0, 1.0), (3.0, 1.0)] {
            let parts = split(&b, t.point(Vec3::Z * z), t.dir(Vec3::Z)).unwrap();
            for (x, share) in [(&parts.below, below), (&parts.above, 1.0 - below)] {
                assert_eq!(x.is_empty(), share == 0.0);
                if share > 0.0 {
                    check(x, 1e-6).unwrap();
                    assert!((mass(x).volume - 2.0 * flat * share).abs() < 1e-7);
                }
            }
            if below == 0.25 {
                assert!(mass(&parts.below).centroid.dist(t.point(vec3(4.0, 2.0, 0.25))) < 1e-8);
            }
        }
    }
    // A half disc gives a profile with an arc that runs the right way.
    let half = split(&cylinder(&W, 2.0, 1.0), Vec3::ZERO, Vec3::X).unwrap();
    for (b, n) in [(&half.below, 1.0), (&half.above, 1.0), (&half.below, -1.0), (&half.above, -1.0)]
    {
        let s = section(b, Vec3::Z * 0.5, Vec3::Z * n).unwrap();
        assert!((s.profile().unwrap().area() - 2.0 * PI).abs() < 1e-11);
        assert!((s.area() - 2.0 * PI).abs() < 1e-11);
    }
}

/// A square frame, 4 wide with an opening of 2, that starts at the height z and is 1 high.
fn frame(z: f64) -> Body {
    let plate = block(&W.at(vec3(-2.0, -2.0, z)), vec3(4.0, 4.0, 1.0));
    let hole = block(&W.at(vec3(-1.0, -1.0, z - 1.0)), vec3(2.0, 2.0, 3.0));
    heartwood::boolean::subtract(&plate, &hole).unwrap()
}

/// Solids that overlap although the middle of their common box is empty, none has a
/// corner in the other one, or all of their faces run along each other.
#[test]
fn overlaps_that_the_middle_does_not_show() {
    use Clash::*;
    let one = frame(0.0);
    let bar = |x: f64| block(&W.at(vec3(x, -0.25, -3.0)), vec3(0.5, 0.5, 6.0));
    let fork = both(bar(-1.75), &bar(1.25));
    let pins = both(
        cylinder(&W.at(vec3(-1.5, 0.0, -3.0)), 0.3, 6.0),
        &cylinder(&W.at(vec3(1.5, 0.0, -3.0)), 0.3, 6.0),
    );
    let balls =
        both(sphere(&W.at(vec3(-1.5, 0.0, 1.2)), 0.4), &sphere(&W.at(vec3(1.5, 0.0, 1.2)), 0.4));
    for (name, a, b, dist, want) in [
        ("a frame and itself", &one, &one, 0.0, Overlap),
        ("frames that overlap by 1e-4", &one, &frame(1.0 - 1e-4), 0.0, Overlap),
        ("frames that touch", &one, &frame(1.0), 0.0, Touch),
        ("frames with a gap", &one, &frame(1.0 + 1e-4), 1e-4, Apart),
        ("a fork through a frame", &one, &fork, 0.0, Overlap),
        ("pins through a frame", &one, &pins, 0.0, Overlap),
        ("balls in the top of a frame", &one, &balls, 0.0, Overlap),
        ("a bar in the opening", &one, &bar(-0.25), 0.75, Apart),
    ] {
        assert_apart(name, a, b, dist, want);
    }
}

/// A ball at every angle around half a disc, whose arc can start at any angle.
#[test]
fn distances_from_arcs_at_every_angle() {
    use heartwood::sweep::{Profile, Turn, extrude};
    for k in 0..12 {
        let (s, c) = heartwood::math::sin_cos(0.5 * k as f64);
        let f = Frame { o: Vec3::ZERO, x: vec3(c, s, 0.0), y: vec3(-s, c, 0.0), z: Vec3::Z };
        let mut d = Profile::on(f);
        d.move_to((2.0, 0.0)).arc_to((0.0, 0.0), (-2.0, 0.0), Turn::Left).close();
        let half = extrude(&d.build().unwrap(), Vec3::Z).unwrap();
        for i in 0..24 {
            let (s, c) = heartwood::math::sin_cos(0.26 * i as f64 + 0.1);
            let (x, y) = (6.0 * c, 6.0 * s);
            // Above the disc by 3, so that its rim or its straight side is closest.
            let ball = sphere(&W.at(f.to_world(vec3(x, y, 4.0))), 0.5);
            let flat = if y > 0.0 { 4.0 } else { (x.abs() - 2.0).max(0.0).hypot(y) };
            let want = flat.hypot(3.0) - 0.5;
            for d in [distance(&half, &ball).unwrap(), distance(&ball, &half).unwrap()] {
                assert!((d.dist - want).abs() < 1e-9, "{k} {i}: {} {want}", d.dist);
            }
        }
    }
}

/// Of 24 balls that are equally far from a point the first one is named, whatever their
/// order is. There are too many of them for one node of the tree.
#[test]
fn the_first_of_many_that_are_equally_close() {
    let mut at = Vec::new();
    for i in 0..24 {
        let sign = |k: usize| if i >> k & 1 == 1 { 1.0 } else { -1.0 };
        let long = |k: usize| if i / 8 == k { 3.0 } else { 6.0 } * sign(k);
        at.push(vec3(long(0), long(1), long(2)));
    }
    let balls: Vec<Body> = at.iter().map(|v| sphere(&W.at(*v), 1.0)).collect();
    // Equal to the last bit.
    let far = |b: &Body| heartwood::query::closest_point(b, Vec3::ZERO).unwrap().dist.to_bits();
    let balls: Vec<Body> = balls.iter().filter(|b| far(b) == far(&balls[0])).cloned().collect();
    assert!(balls.len() > 8, "{}", balls.len());
    let n = balls.len();
    for first in 0..n {
        let all: Vec<Body> = (0..n).map(|i| balls[(first + 5 * i) % n].clone()).collect();
        let g = Group::new(all).unwrap();
        assert_eq!(g.nearest_to_point(Vec3::ZERO).unwrap().unwrap().body, 0, "{first}");
    }
}

/// Every outer boundary comes before its holes, and arcs of the solid's own edges run the
/// right way, whatever side they are seen from.
#[test]
fn outlines_come_in_order_and_run_the_right_way() {
    let plate = block(&W, vec3(8.0, 4.0, 2.0));
    let b = [2.0, 6.0].iter().fold(plate, |b, x| {
        let hole = cylinder(&W.at(vec3(*x, 2.0, -1.0)), 1.0, 4.0);
        heartwood::boolean::subtract(&b, &hole).unwrap()
    });
    let s = section(&b, Vec3::splat(1.0), Vec3::Z).unwrap();
    let curves: Vec<_> = s.outlines.iter().map(|o| (o.hole, o.curves.len())).collect();
    assert_eq!(curves, [(false, 4), (true, 1), (true, 1)]);
    // A disc cut beside its middle, and the same with rims that run the other way round.
    let small = 4.0 * heartwood::math::acos(0.3) - 0.6 * (4.0f64 - 0.36).sqrt();
    let mirror = Transform::mirror(Vec3::ZERO, Vec3::Y);
    for disc in [cylinder(&W, 2.0, 1.0), cylinder(&W, 2.0, 1.0).transformed(&mirror)] {
        let parts = split(&disc, Vec3::X * 0.6, Vec3::X).unwrap();
        for (b, want) in [(&parts.below, 4.0 * PI - small), (&parts.above, small)] {
            for (z, n) in [(0.0, -1.0), (1.0, 1.0), (0.5, -1.0), (0.5, 1.0)] {
                let s = section(b, Vec3::Z * z, Vec3::Z * n).unwrap();
                assert!((s.area() - want).abs() < 1e-11, "{z} {n}");
                assert!((s.profile().unwrap().area() - want).abs() < 1e-11, "{z} {n}");
            }
        }
    }
}
