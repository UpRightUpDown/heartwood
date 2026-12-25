//! Distances, clashes and sections against closed forms, against each other, and
//! against points spread densely over the solids.

mod common;

use common::{any_move, parts};
use heartwood::audit::Rng;
use heartwood::boolean::{boolean, intersect, subtract, union};
use heartwood::convert::to_nurbs;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::mass::volume;
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, closest_many, closest_point, contains};
use heartwood::relate::{
    Clash, Distance, Group, RelateError, Section, clash, closer_than, distance, section, split,
};
use heartwood::sweep::{ProfileError, extrude, extrude_surface};
use heartwood::topo::{Loc, check::check};
use heartwood::{Body, Placed};
use std::f64::consts::PI;

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame::WORLD.at(vec3(x, y, z))
}

fn along(o: Vec3, z: Vec3) -> Frame {
    Frame::from_z(o, z)
}

/// Points spread over the boundary of a body.
fn boundary(b: &Body, n: usize) -> Vec<Point> {
    let mut out = Vec::new();
    for (_, e) in b.edges() {
        let g = &e.geom;
        out.extend((0..=n).map(|i| g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / n as f64)));
    }
    let bb = b.bbox();
    let s = bb.size();
    for (id, f) in b.faces() {
        for i in 0..n * n {
            // The box of the body, seen along each axis in turn.
            let (x, y) = ((i / n) as f64 / n as f64, (i % n) as f64 / n as f64);
            let q = [vec3(x, y, 0.5), vec3(x, 0.5, y), vec3(0.5, x, y)][i % 3];
            let p = f.surface.closest(bb.min + vec3(q.x * s.x, q.y * s.y, q.z * s.z));
            if b.chart(id).contains(p) {
                out.push(p);
            }
        }
    }
    out
}

/// An upper bound for the distance between two boundaries, close to a least one:
/// from the closest of many points, back and forth between the bodies.
fn upper_bound(a: &Body, b: &Body) -> f64 {
    let points = boundary(a, 14);
    let near = closest_many(b, &points);
    let mut starts: Vec<(f64, Point)> =
        near.iter().map(|c| c.unwrap()).map(|c| (c.dist, c.p)).collect();
    starts.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut best = starts[0].0;
    for (_, mut q) in starts.into_iter().step_by(7).take(12) {
        for _ in 0..200 {
            let p = closest_point(a, q).unwrap();
            let c = closest_point(b, p.p).unwrap();
            q = c.p;
            if c.dist >= best * (1.0 - 1e-12) {
                best = best.min(c.dist);
                break;
            }
            best = c.dist;
        }
    }
    best
}

/// What has to hold for every answer.
fn sound(a: &Body, b: &Body, d: &Distance) {
    let [p, q] = d.p;
    match d.clash {
        Clash::Apart => {
            assert!(d.dist > 1e-7 && (p.dist(q) - d.dist).abs() < 1e-12 * (1.0 + p.norm()))
        }
        _ => assert!(d.dist == 0.0 && p.dist(q) <= 1e-7),
    }
    for (body, p, on) in [(a, p, d.on[0]), (b, q, d.on[1])] {
        match on {
            Some(_) => assert!(matches!(contains(body, p, 2e-7), Side::On(_)), "{d:?}"),
            None => assert!(contains(body, p, 1e-9) == Side::In && d.clash == Clash::Overlap),
        }
    }
}

#[test]
fn simple_solids_are_as_far_apart_as_formulas_say() {
    let check = |a: &Body, b: &Body, want: f64| {
        let mut r = Rng::new(1);
        for k in 0..4 {
            let m = if k == 0 { Transform::IDENTITY } else { any_move(&mut r) };
            let (a, b) = (a.transformed(&m), b.transformed(&m));
            let d = distance(&a, &b).unwrap();
            assert!((d.dist - want).abs() < 1e-11, "{} and not {want}: {d:?}", d.dist);
            assert_eq!(d.clash, Clash::Apart);
            sound(&a, &b, &d);
            assert_eq!(distance(&b, &a).unwrap(), d.swapped());
            assert!(closer_than(&a, &b, want + 1e-9).unwrap());
            assert!(!closer_than(&a, &b, want - 1e-9).unwrap());
            assert_eq!(clash(&a, &b).unwrap(), Clash::Apart);
        }
    };
    let (cube, x) = (block(&Frame::WORLD, vec3(1.0, 1.0, 1.0)), Vec3::X);
    let s2 = 2f64.sqrt();
    // Face to face, edge to edge, corner to corner.
    check(&cube, &block(&at(0.3, 0.2, 3.0), vec3(1.0, 1.0, 1.0)), 2.0);
    check(&cube, &block(&at(0.2, 2.0, 3.0), vec3(1.0, 1.0, 1.0)), 5f64.sqrt());
    check(&cube, &block(&at(3.0, 2.0, 3.0), vec3(1.0, 1.0, 1.0)), 3.0);
    // Two crossed bars, edge to edge.
    let bar = |z: f64, d: Vec3| {
        let f = Frame::from_zx(vec3(0.0, 0.0, z), d, vec3(0.0, 0.0, 1.0) + d.any_perp() * 0.0);
        let turned = Frame { o: f.o - d * 5.0, x: (f.x + f.y) / s2, y: (f.y - f.x) / s2, z: f.z };
        block(&turned, vec3(1.0, 1.0, 10.0))
    };
    check(&bar(0.0, x), &bar(5.0, vec3(0.3, 1.0, 0.0).unit()), 5.0 - s2);
    // Balls, one inside a hollow one, and next to a block.
    let ball = |x: f64, r: f64| sphere(&at(x, 0.0, 0.0), r);
    check(&ball(0.0, 1.0), &ball(5.0, 1.5), 2.5);
    check(&cube, &sphere(&at(0.5, 0.5, 4.0), 1.0), 2.0);
    check(&cube, &sphere(&at(3.0, 3.0, 3.0), 1.0), 12f64.sqrt() - 1.0);
    let hollow = subtract(&ball(0.0, 5.0), &ball(0.0, 4.0)).unwrap();
    check(&hollow, &ball(1.0, 1.0), 2.0);
    check(&hollow, &ball(0.0, 1.0), 3.0);
    // Rods: crossed, side by side, end to end, and one in a hole.
    let rod = |o: Vec3, z: Vec3, r: f64, h: f64| cylinder(&along(o, z), r, h);
    let up = rod(vec3(0.0, 0.0, -5.0), Vec3::Z, 1.0, 10.0);
    check(&up, &rod(vec3(4.0, -5.0, 0.0), Vec3::Y, 0.5, 10.0), 2.5);
    check(&up, &rod(vec3(4.0, 0.0, 0.0), Vec3::Z, 0.5, 9.0), 2.5);
    check(&up, &rod(vec3(0.5, 0.0, 7.0), Vec3::Z, 0.5, 9.0), 2.0);
    let holed = subtract(
        &block(&at(-3.0, -3.0, -1.0), vec3(6.0, 6.0, 2.0)),
        &rod(vec3(0.0, 0.0, -5.0), Vec3::Z, 2.0, 10.0),
    )
    .unwrap();
    check(&up, &holed, 1.0);
    check(&rod(vec3(0.5, 0.0, -5.0), Vec3::Z, 1.0, 10.0), &holed, 0.5);
    // Rings: linked, around a rod, on one axis, and over a block.
    let ring = torus(&Frame::WORLD, 5.0, 1.0);
    check(&ring, &torus(&along(vec3(5.0, 0.0, 0.0), Vec3::Y), 5.0, 1.0), 3.0);
    check(&ring, &up, 3.0);
    check(&ring, &torus(&at(0.0, 0.0, 4.0), 5.0, 1.0), 2.0);
    check(&ring, &torus(&at(0.0, 0.0, 4.0), 8.0, 1.0), 3.0);
    check(&ring, &block(&at(-9.0, -9.0, 3.0), vec3(18.0, 18.0, 1.0)), 2.0);
    check(&ring, &sphere(&Frame::WORLD, 1.0), 3.0);
    // Cones: tip to a face, and side by side.
    let spike = cone(&along(vec3(0.5, 0.5, 5.0), -Vec3::Z), 2.0, 0.0, 3.0);
    check(&cube, &spike, 1.0);
    let tall = |x: f64| cone(&at(x, 0.0, 0.0), 1.0, 0.0, 2.0);
    check(&tall(0.0), &tall(4.0), 2.0);
    let upside = cone(&along(vec3(4.0, 0.0, 2.0), -Vec3::Z), 1.0, 0.0, 2.0);
    check(&tall(0.0), &upside, 3.0 * (4f64 / 5.0).sqrt());
}

fn solid(r: &mut Rng, far: f64) -> Body {
    let mut v = || vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
    let f = Frame::from_zx(v() * far, v(), v());
    let mut k = || 0.5 + 1.5 * r.unit();
    let (a, b, c) = (k(), k(), k());
    match (k() * 1e3) as u32 % 5 {
        0 => block(&f, vec3(a, b, c) * 1.5),
        1 => cylinder(&f, a, 2.0 * b),
        2 => cone(&f, a, if b < 1.0 { 0.0 } else { 0.4 * a }, 2.0 * c),
        3 => sphere(&f, a),
        _ => torus(&f, 1.0 + a, 0.4 * b),
    }
}

/// No pair of points is closer than the distance, and it is reached.
#[test]
fn random_solids_are_not_closer_anywhere() {
    let mut r = Rng::new(50);
    let mut apart = 0;
    while apart < 250 {
        let (a, b) = (solid(&mut r, 9.0), solid(&mut r, 9.0));
        let d = distance(&a, &b).unwrap();
        sound(&a, &b, &d);
        assert_eq!(distance(&b, &a).unwrap(), d.swapped());
        assert_eq!(clash(&a, &b).unwrap(), d.clash);
        if d.clash == Clash::Apart {
            let most = upper_bound(&a, &b);
            assert!(d.dist <= most + 1e-9, "{} but {most}: {d:?}", d.dist);
            assert!(closer_than(&a, &b, d.dist + 1e-6).unwrap());
            assert!(!closer_than(&a, &b, d.dist - 1e-6).unwrap());
            apart += 1;
        }
    }
}

/// Solids with holes, notches and curved edges of all kinds.
#[test]
fn parts_with_curved_edges_are_not_closer_anywhere() {
    let mut r = Rng::new(51);
    let all = parts();
    let mut apart = 0;
    for (i, (name, a)) in all.iter().enumerate() {
        for (other, b) in &all[i..] {
            for _ in 0..2 {
                let away = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5).unit();
                let m =
                    Transform::translate(away * (3.0 + 4.0 * r.unit())).after(&any_move(&mut r));
                let b = b.transformed(&m);
                let d = distance(a, &b).unwrap();
                sound(a, &b, &d);
                assert_eq!(distance(&b, a).unwrap(), d.swapped());
                if d.clash == Clash::Apart {
                    let most = upper_bound(a, &b);
                    assert!(d.dist <= most + 1e-9, "{name}, {other}: {} but {most}", d.dist);
                    apart += 1;
                }
            }
        }
    }
    assert!(apart > 80, "{apart}");
}

/// The volume that two solids share tells whether they overlap.
#[test]
fn clashes_agree_with_the_volume_of_the_intersection() {
    let mut r = Rng::new(52);
    let mut seen = [0; 3];
    for _ in 0..600 {
        let (a, b) = (solid(&mut r, 5.0), solid(&mut r, 5.0));
        let Ok(both) = intersect(&a, &b) else { continue };
        let v = if both.is_empty() { 0.0 } else { volume(&both) };
        let c = clash(&a, &b).unwrap();
        seen[c as usize] += 1;
        assert_eq!(c == Clash::Overlap, v > 0.0, "{c:?}, {v}");
        assert_eq!(clash(&b, &a).unwrap(), c);
    }
    assert!(seen[0] > 100 && seen[2] > 100, "{seen:?}");
}

/// Solids on a grid, where faces, edges and corners meet exactly. A smaller copy
/// tells what the touching ones share: nothing.
#[test]
fn solids_that_only_touch_are_told_from_those_that_overlap() {
    let mut r = Rng::new(53);
    let mut seen = [0; 3];
    for i in 0..700 {
        let mut n = |k: f64| (k * r.unit()).floor();
        let mut one = || {
            let axis = [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::Z][n(4.0) as usize];
            let f =
                Frame::from_zx(vec3(n(5.0), n(5.0), n(5.0)), axis, vec3(axis.z, axis.x, axis.y));
            let (a, b, c) = (1.0 + n(3.0), 1.0 + n(3.0), 1.0 + n(3.0));
            match n(6.0) as u32 {
                0..=2 => block(&f, vec3(a, b, c)),
                3 => cylinder(&f, a, b),
                4 => sphere(&f, a),
                _ => torus(&f, 1.0 + a, 1.0),
            }
        };
        let (a, b) = (one(), one());
        let c = clash(&a, &b).unwrap_or_else(|e| panic!("{i}: {e}"));
        seen[c as usize] += 1;
        let d = distance(&a, &b).unwrap();
        assert_eq!(d.clash, c, "{i}");
        sound(&a, &b, &d);
        match boolean(&a, &b, heartwood::boolean::Op::Intersect) {
            Ok(both) => {
                let v = if both.is_empty() { 0.0 } else { volume(&both) };
                assert_eq!(c == Clash::Overlap, v > 1e-6, "{i}: {c:?}, {v}");
            }
            Err(e) => println!("{i}: {e}"),
        }
        let most = upper_bound(&a, &b);
        if c != Clash::Overlap {
            assert!(d.dist <= most + 1e-9, "{i}: {} {most}", d.dist);
        }
    }
    assert!(seen.iter().all(|&n| n > 60), "{seen:?}");
}

#[test]
fn touching_in_every_way() {
    let cube = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
    let check = |b: &Body, want: Clash| {
        let m = Transform::rotate(vec3(1.0, 2.0, 0.5), vec3(0.3, 0.5, 0.8), 0.7);
        for (a, b) in [(cube.clone(), b.clone()), (cube.transformed(&m), b.transformed(&m))] {
            assert_eq!(clash(&a, &b).unwrap(), want);
            assert_eq!(clash(&b, &a).unwrap(), want);
            let d = distance(&a, &b).unwrap();
            assert_eq!((d.dist, d.clash), (0.0, want));
            sound(&a, &b, &d);
        }
    };
    let unit = |x: f64, y: f64, z: f64| block(&at(x, y, z), vec3(2.0, 2.0, 2.0));
    use Clash::{Overlap, Touch};
    // Faces, edges and corners.
    check(&unit(2.0, 0.5, 0.5), Touch);
    check(&unit(2.0, 2.0, 0.5), Touch);
    check(&unit(2.0, 2.0, 2.0), Touch);
    check(&unit(2.0 + 0.5e-7, 0.0, 0.0), Touch);
    check(&unit(2.0 - 0.5e-7, 0.0, 0.0), Touch);
    check(&unit(2.0 - 1e-6, 0.0, 0.0), Overlap);
    // The same solid, one inside, one that shares a face from inside.
    check(&cube.clone(), Overlap);
    check(&unit(1.0, 0.0, 0.0), Overlap);
    check(&block(&at(0.5, 0.5, 0.5), vec3(1.0, 1.0, 1.0)), Overlap);
    check(&block(&at(0.0, 0.5, 0.5), vec3(1.0, 1.0, 1.0)), Overlap);
    check(&block(&at(0.0, 0.0, 0.0), vec3(1.0, 1.0, 1.0)), Overlap);
    // A ball, a rod and a ring on a face, and a ball in it.
    check(&sphere(&at(1.0, 1.0, 3.0), 1.0), Touch);
    check(&sphere(&at(1.0, 1.0, 2.9), 1.0), Overlap);
    check(&sphere(&at(1.0, 1.0, 1.0), 1.0), Overlap);
    check(&cylinder(&along(vec3(0.0, 1.0, 3.0), Vec3::X), 1.0, 2.0), Touch);
    check(&torus(&at(1.0, 1.0, 2.2), 0.6, 0.2), Touch);
    // A corner that points at a face, and one that goes in.
    check(&cone(&along(vec3(1.0, 1.0, 4.0), -Vec3::Z), 1.0, 0.0, 2.0), Touch);
    check(&cone(&along(vec3(1.0, 1.0, 3.9), -Vec3::Z), 1.0, 0.0, 2.0), Overlap);
}

/// A plug in its hole touches all round. A thinner one does not.
#[test]
fn plugs_in_holes() {
    let plate = block(&at(-5.0, -5.0, 0.0), vec3(10.0, 10.0, 3.0));
    let rod = |r: f64| cylinder(&at(0.0, 0.0, -1.0), r, 5.0);
    let holed = subtract(&plate, &rod(2.0)).unwrap();
    assert_eq!(clash(&holed, &rod(2.0)).unwrap(), Clash::Touch);
    assert_eq!(clash(&holed, &rod(2.1)).unwrap(), Clash::Overlap);
    let d = distance(&holed, &rod(1.75)).unwrap();
    assert!((d.dist - 0.25).abs() < 1e-12 && d.clash == Clash::Apart);
    // An L and a block in its corner share two walls and no space.
    let l = subtract(&plate, &block(&at(0.0, -6.0, 1.0), vec3(6.0, 12.0, 3.0))).unwrap();
    assert_eq!(clash(&l, &block(&at(0.0, 0.0, 1.0), vec3(2.0, 2.0, 5.0))).unwrap(), Clash::Touch);
    assert_eq!(
        clash(&l, &block(&at(-0.1, 0.0, 1.1), vec3(2.0, 2.0, 5.0))).unwrap(),
        Clash::Overlap
    );
    // Two lumps, one of which is inside the other solid.
    let mut two = sphere(&at(50.0, 0.0, 0.0), 1.0);
    two.append(&sphere(&at(3.0, 3.0, 1.75), 0.5));
    assert_eq!(clash(&l, &two).unwrap(), Clash::Apart);
    assert_eq!(clash(&plate, &two).unwrap(), Clash::Overlap);
}

#[test]
fn groups_agree_with_pairs_and_any_number_of_threads() {
    let mut r = Rng::new(54);
    let mut bodies: Vec<Body> = (0..120).map(|_| solid(&mut r, 30.0)).collect();
    bodies.insert(7, Body::new());
    let group = Group::new(&bodies).unwrap();
    for clearance in [0.0, 0.8] {
        let found = group.clashes(clearance).unwrap();
        assert!(found.unclear.is_empty());
        let mut want = Vec::new();
        for i in 0..bodies.len() {
            for j in i + 1..bodies.len() {
                if i == 7 || j == 7 {
                    continue;
                }
                let d = distance(&bodies[i], &bodies[j]).unwrap();
                if d.clash != Clash::Apart || d.dist < clearance {
                    want.push((i, j, d.clash, d.dist));
                }
            }
        }
        let got: Vec<_> =
            found.pairs.iter().map(|c| (c.a, c.b, c.distance.clash, c.distance.dist)).collect();
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(&want) {
            assert!((g.0, g.1, g.2) == (w.0, w.1, w.2) && (g.3 - w.3).abs() < 1e-12, "{g:?} {w:?}");
        }
        assert!(got.len() > 10);
        for threads in [1, 2, 5] {
            // Bodies that nobody has asked about.
            let fresh: Vec<Body> =
                bodies.iter().map(|b| b.transformed(&Transform::IDENTITY)).collect();
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            let again = pool.install(|| Group::new(&fresh).unwrap().clashes(clearance).unwrap());
            assert!(again == found, "{threads} threads");
        }
    }
    for _ in 0..60 {
        let b = solid(&mut r, 45.0);
        let (i, d) = group.nearest(&b).unwrap().unwrap();
        let all = bodies.iter().filter(|x| !x.is_empty()).map(|x| distance(x, &b).unwrap().dist);
        assert!((all.fold(f64::INFINITY, f64::min) - d.dist).abs() < 1e-12);
        sound(&bodies[i], &b, &d);
        let p = b.bbox().center();
        let n = group.nearest_to_point(p).unwrap().unwrap();
        let far = |x: &Body| {
            if contains(x, p, 0.0) == Side::In { 0.0 } else { closest_point(x, p).unwrap().dist }
        };
        let least = bodies.iter().filter(|x| !x.is_empty()).map(far).fold(f64::INFINITY, f64::min);
        assert!(n.dist == least && far(&bodies[n.body]) == least);
    }
}

/// Copies all around, all as far away. Rounding makes some a little closer.
#[test]
fn the_first_of_several_that_are_equally_close_is_nearest() {
    let ball = sphere(&Frame::WORLD, 1.0);
    let mut r = Rng::new(82);
    for n in [2, 5, 12] {
        let turn =
            |k: usize| Transform::rotate(Vec3::ZERO, Vec3::Z, k as f64 * 2.0 * PI / n as f64);
        for k in 0..4 {
            let m = if k == 0 { Transform::IDENTITY } else { any_move(&mut r) };
            let around = |far: f64| (0..n).map(move |k| turn(k).point(vec3(far, 0.0, 0.0)));
            for far in [5.0, 2.0, 1.0] {
                let moved = |c: Vec3| ball.transformed(&m.after(&Transform::translate(c)));
                let bodies: Vec<Body> = around(far).map(moved).collect();
                let group = Group::new(&bodies[..]).unwrap();
                let (i, d) = group.nearest(&moved(Vec3::ZERO)).unwrap().unwrap();
                assert_eq!(i, 0, "{n} {far}");
                assert!((d.dist - (far - 2.0).max(0.0)).abs() < 1e-9);
                let p = group.nearest_to_point(m.point(Vec3::ZERO)).unwrap().unwrap();
                assert_eq!(p.body, 0, "{n} {far}");
            }
        }
    }
}

#[test]
fn bad_input_is_refused_in_words() {
    let cube = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
    let none = Body::new();
    let far = block(&at(2e7, 0.0, 0.0), vec3(1.0, 1.0, 1.0));
    let nan = block(&at(f64::NAN, 0.0, 0.0), vec3(1.0, 1.0, 1.0));
    let odd = sphere(&at(0.0, f64::NAN, 0.0), 1.0);
    for (b, want) in [(&none, RelateError::Empty), (&far, RelateError::TooFar)] {
        assert_eq!(distance(&cube, b), Err(want.clone()));
        assert_eq!(distance(b, &cube), Err(want.clone()));
        assert_eq!(clash(b, &cube), Err(want.clone()));
        assert_eq!(closer_than(b, &cube, 1.0), Err(want));
    }
    for b in [&nan, &odd] {
        // Whatever comes out, it comes out, and is no answer.
        assert!(distance(&cube, b).is_err());
        assert!(clash(b, &cube).is_err());
    }
    for c in [f64::NAN, f64::INFINITY, -1.0] {
        assert_eq!(closer_than(&cube, &cube, c), Err(RelateError::BadNumber));
        assert_eq!(
            Group::new(std::slice::from_ref(&cube)).unwrap().clashes(c),
            Err(RelateError::BadNumber)
        );
    }
    assert!(!closer_than(&cube, &cube, 0.0).unwrap());
    assert!(closer_than(&cube, &cube, 1e-300).unwrap());
    let group = Group::new(&[]).unwrap();
    assert_eq!(group.nearest_to_point(Vec3::ZERO), Ok(None));
    assert_eq!(group.nearest(&cube), Ok(None));
    assert!(group.clashes(1.0).unwrap().pairs.is_empty());
    assert_eq!(group.nearest_to_point(vec3(f64::NAN, 0.0, 0.0)), Err(RelateError::BadNumber));
    // Too far to measure is no reason to say that there is nothing.
    let group = Group::new(std::slice::from_ref(&cube)).unwrap();
    assert_eq!(group.nearest_to_point(vec3(1e10, 0.5, 0.5)).unwrap().unwrap().dist, 1e10 - 1.0);
    for x in [1e30, 1e200, f64::MAX] {
        assert_eq!(group.nearest_to_point(vec3(x, 0.0, 0.0)), Err(RelateError::BadNumber));
    }
    let two = [cube.clone(), cube.transformed(&Transform::translate(vec3(5.0, 0.0, 0.0)))];
    for clearance in [4.1, 1e10, 1e30, 1e200, f64::MAX] {
        assert!(closer_than(&two[0], &two[1], clearance).unwrap(), "{clearance:e}");
        let found = Group::new(&two).unwrap().clashes(clearance).unwrap();
        assert_eq!(found.pairs.len(), 1, "{clearance:e}");
    }
    let bodies = [far];
    assert_eq!(Group::new(&bodies).err(), Some(RelateError::TooFar));
    assert_eq!(RelateError::Empty.to_string(), "a body has no faces");
}

#[test]
fn a_group_of_copies_agrees_with_a_group_of_bodies() {
    let mut r = Rng::new(55);
    let kinds: Vec<Placed> = (0..5).map(|_| Placed::from(solid(&mut r, 0.0))).collect();
    let copies: Vec<Placed> = (0..150)
        .map(|i| {
            let turn = Transform::rotate(Vec3::ZERO, vec3(r.unit(), r.unit(), 0.1), 6.0 * r.unit());
            let to = vec3(r.unit(), r.unit(), r.unit()) * 30.0;
            kinds[i % 5].moved(&Transform::translate(to).after(&turn))
        })
        .collect();
    let bodies: Vec<Body> = copies.iter().map(|c| c.body().clone()).collect();
    let (one, two) = (Group::of_copies(&copies).unwrap(), Group::new(&bodies).unwrap());
    for clearance in [0.0, 0.8] {
        assert_eq!(one.clashes(clearance), two.clashes(clearance));
    }
    for _ in 0..100 {
        let p = vec3(r.unit(), r.unit(), r.unit()) * 40.0;
        assert_eq!(one.nearest_to_point(p), two.nearest_to_point(p));
    }
    let other = solid(&mut r, 90.0);
    assert_eq!(one.nearest(&other), two.nearest(&other));
    let far = kinds[0].moved(&Transform::translate(vec3(1e9, 0.0, 0.0)));
    assert_eq!(Group::of_copies(vec![far]).err(), Some(RelateError::TooFar));
}

/// A slab with a wavy top, 40 by 40, about 30 thick.
fn slab(seed: u64, shift: Vec3, height: f64) -> Body {
    let mut r = Rng::new(seed);
    let knots = [0.0, 0.0, 0.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 40.0, 40.0, 40.0];
    let at = [0.0, 8.0 / 3.0, 8.0, 16.0, 24.0, 32.0, 112.0 / 3.0, 40.0];
    let points: Vec<Point> =
        (0..64).map(|k| vec3(at[k % 8], at[k / 8], height * (r.unit() - 0.5)) + shift).collect();
    let s = NurbsSurface::new(3, 3, knots.to_vec(), knots.to_vec(), points, None).unwrap();
    extrude_surface(&s, vec3(0.0, 0.0, -20.0)).unwrap()
}

/// The same solids once with planes, cylinders and so on, and once with free-form
/// surfaces. These run side by side in all the ways that simple solids do.
#[test]
fn free_form_copies_are_as_far_apart_as_the_originals() {
    let mut r = Rng::new(60);
    let mut seen = 0;
    for i in 0..60 {
        let (a, b) = (solid(&mut r, 9.0), solid(&mut r, 9.0));
        let want = distance(&a, &b).unwrap();
        let (x, y) = (to_nurbs(&a).unwrap(), to_nurbs(&b).unwrap());
        for (a, b) in [(&a, &y), (&x, &b), (&x, &y)] {
            let d = distance(a, b).unwrap();
            assert_eq!(d.clash, want.clash, "{i}");
            assert!((d.dist - want.dist).abs() < 2e-8, "{i}: {} {}", d.dist, want.dist);
            sound(a, b, &d);
            assert_eq!(distance(b, a).unwrap(), d.swapped());
            seen += (d.clash == Clash::Apart) as usize;
        }
    }
    assert!(seen > 60, "{seen}");
}

#[test]
fn free_form_solids_side_by_side() {
    let pairs = [
        // Families of equally close places: walls about one axis, and parallel ones.
        (
            cylinder(&at(0.0, 0.0, 0.0), 1.0, 4.0),
            subtract(
                &block(&at(-3.0, -3.0, 1.0), vec3(6.0, 6.0, 1.0)),
                &cylinder(&at(0.0, 0.0, 0.0), 1.5, 4.0),
            )
            .unwrap(),
            0.5,
        ),
        (
            sphere(&Frame::WORLD, 1.0),
            subtract(&sphere(&Frame::WORLD, 3.0), &sphere(&Frame::WORLD, 2.0)).unwrap(),
            1.0,
        ),
        (torus(&Frame::WORLD, 5.0, 1.0), torus(&at(0.0, 0.0, 4.0), 5.0, 1.0), 2.0),
        (
            block(&at(0.0, 0.0, 0.0), vec3(2.0, 2.0, 2.0)),
            block(&at(0.5, 0.5, 3.0), vec3(2.0, 2.0, 2.0)),
            1.0,
        ),
    ];
    for (k, (a, b, want)) in pairs.iter().enumerate() {
        let (a, b) = (to_nurbs(a).unwrap(), to_nurbs(b).unwrap());
        let d = distance(&a, &b).unwrap();
        assert!((d.dist - want).abs() < 2e-8, "{k}: {}", d.dist);
        sound(&a, &b, &d);
    }
    // One wavy surface over the same one.
    let (a, b) = (slab(1, Vec3::ZERO, 4.0), slab(1, vec3(0.0, 0.0, 23.0), 4.0));
    let d = distance(&a, &b).unwrap();
    let most = upper_bound(&a, &b);
    assert!(d.dist <= most + 1e-9 && d.dist > 1.0, "{} {most}", d.dist);
}

#[test]
fn wavy_slabs_are_not_closer_anywhere() {
    let mut r = Rng::new(61);
    for seed in 0..6 {
        let a = slab(seed, Vec3::ZERO, 4.0);
        let turn = Transform::rotate(
            vec3(20.0, 20.0, 0.0),
            vec3(1.0, 0.2 * r.unit(), 0.0),
            0.3 * r.unit(),
        );
        let b = slab(seed + 10, vec3(10.0 * r.unit(), 5.0, 33.0), 4.0).transformed(&turn);
        let ball = sphere(&at(15.0, 12.0 + seed as f64, 9.0), 2.0);
        let ring = torus(&along(vec3(20.0, 20.0, 12.0), vec3(0.2, 0.3, 1.0)), 6.0, 1.0);
        for b in [&b, &ball, &ring] {
            let d = distance(&a, b).unwrap();
            sound(&a, b, &d);
            assert_eq!(distance(b, &a).unwrap(), d.swapped());
            let most = upper_bound(&a, b);
            assert!(d.dist <= most + 1e-9, "{seed}: {} {most}", d.dist);
        }
    }
}

/// The outlines close, lie in the plane and on the faces that they name, and have the
/// solid on their left.
fn sound_section(b: &Body, s: &Section) {
    let f = &s.frame;
    assert!(s.outlines.first().is_none_or(|l| !l.hole));
    for l in &s.outlines {
        let round = l.curves.iter().flat_map(|c| {
            let (g, ends) = (&c.geom, if c.fwd { [0.0, 1.0] } else { [1.0, 0.0] });
            let at = move |k: i32| ends[0] + (ends[1] - ends[0]) * f64::from(k) / 60.0;
            (0..60).map(move |k| g.curve.eval(g.t0 + (g.t1 - g.t0) * at(k)) - f.o)
        });
        let round: Vec<Vec3> = round.collect();
        let next = round.iter().cycle().skip(1);
        let area: f64 = round.iter().zip(next).map(|(p, q)| 0.5 * p.cross(*q).dot(f.z)).sum();
        assert!(l.hole == (area < 0.0) || area.abs() < 1e-3, "hole {} {area}", l.hole);
        for (i, c) in l.curves.iter().enumerate() {
            let next = &l.curves[(i + 1) % l.curves.len()];
            assert!(c.ends()[1].dist(next.ends()[0]) < 2e-7, "{l:?}");
            for k in [0.0, 0.31, 0.5, 0.83] {
                let g = &c.geom;
                let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * k);
                assert!((p - f.o).dot(f.z).abs() < 2e-7);
                assert!(b.face(c.face).surface.dist(p).abs() < 2e-7);
                assert!(b.chart(c.face).locate(p, 1e-6) != Loc::Out);
            }
        }
    }
}

/// The derivative of the volume below the plane, from both parts of a split.
fn slope(b: &Body, o: Point, n: Vec3) -> f64 {
    let h = 1e-3;
    let at = |k: f64| {
        let p = split(b, o + n * (k * h), n).unwrap();
        let (v, w) = (volume(&p.below), volume(&p.above));
        assert!((v + w - volume(b)).abs() < 1e-9 * volume(b), "{v} {w}");
        v
    };
    // Exact for cubics.
    (at(0.5) - at(-0.5)) * (27.0 / 24.0 / h) - (at(1.5) - at(-1.5)) / (24.0 * h)
}

#[test]
fn sections_have_the_area_that_the_volume_grows_by() {
    let mut r = Rng::new(70);
    for (name, b) in parts() {
        let bb = b.bbox();
        let mut seen = 0;
        while seen < 5 {
            let n = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5).unit();
            let o = bb.center() + bb.size() * (0.6 * (r.unit() - 0.5));
            let s = section(&b, o, n * 3.0).unwrap_or_else(|e| panic!("{name}: {e}"));
            sound_section(&b, &s);
            let want = slope(&b, o, n);
            assert!((s.area() - want).abs() < 2e-5 * (1.0 + want), "{name}: {} {want}", s.area());
            // The other way round it is the same.
            let back = section(&b, o, -n).unwrap();
            assert!((back.area() - s.area()).abs() < 1e-9, "{name}: {} {}", back.area(), s.area());
            assert_eq!(back.outlines.len(), s.outlines.len());
            // Extruded, it has the volume of a prism.
            match s.profile() {
                Ok(p) if !s.is_empty() => {
                    assert!((p.area() - s.area()).abs() < 1e-8 * (1.0 + s.area()), "{name}");
                    if let Ok(prism) = extrude(&p, n * 2.0) {
                        assert!((volume(&prism) - 2.0 * s.area()).abs() < 1e-8 * (1.0 + s.area()));
                    }
                }
                Ok(_) => unreachable!("an empty section is no profile"),
                Err(RelateError::Curve(f)) => assert!(!b.face(f).surface.is_plane(), "{name}"),
                Err(RelateError::Profile(ProfileError::Empty)) => assert!(s.is_empty()),
                Err(e) => panic!("{name}: {e}"),
            }
            seen += !s.is_empty() as usize;
        }
    }
}

#[test]
fn sections_of_simple_solids_have_known_areas_and_curves() {
    let mut r = Rng::new(71);
    for k in 0..5 {
        let m = if k == 0 { Transform::IDENTITY } else { any_move(&mut r) };
        let cut = |b: &Body, o: Vec3, n: Vec3| {
            let b = b.transformed(&m);
            let s = section(&b, m.point(o), m.dir(n)).unwrap();
            sound_section(&b, &s);
            s
        };
        let near =
            |s: &Section, want: f64| assert!((s.area() - want).abs() < 1e-9, "{} {want}", s.area());
        let ring = torus(&Frame::WORLD, 5.0, 1.0);
        // Across the ring and along it.
        let s = cut(&ring, Vec3::ZERO, Vec3::X);
        near(&s, 2.0 * PI);
        assert_eq!(s.outlines.len(), 2);
        let s = cut(&ring, Vec3::ZERO, Vec3::Z);
        near(&s, 20.0 * PI);
        assert!(s.outlines.len() == 2 && s.outlines[1].hole);
        assert_eq!(extrude(&s.profile().unwrap(), m.dir(Vec3::Z)).unwrap().face_count(), 4);
        near(
            &cut(&cylinder(&Frame::WORLD, 2.0, 10.0), vec3(0.0, 0.0, 5.0), vec3(0.6, 0.0, 0.8)),
            4.0 * PI / 0.8,
        );
        near(&cut(&sphere(&Frame::WORLD, 2.0), vec3(1.0, 1.0, 0.0), vec3(1.0, 1.0, 0.0)), 2.0 * PI);
        let spike = cone(&Frame::WORLD, 1.0, 0.0, 2.0);
        near(&cut(&spike, Vec3::ZERO, Vec3::X), 2.0);
        // A parabola: two thirds of its box.
        let steep = vec3(2.0, 0.0, 1.0);
        let s = cut(&spike, Vec3::ZERO, steep);
        near(&s, 2.0 / 3.0 * 2.0 * (0.25f64 + 1.0).sqrt());
        assert!(matches!(s.profile(), Err(RelateError::Curve(_))));
    }
}

/// The box around a loop is not always a tight one, so with a thin wall the hole can have
/// the larger box.
#[test]
fn holes_of_thin_rings_are_told_from_their_outlines() {
    for wall in [0.1, 0.01, 1e-3] {
        let inner = to_nurbs(&sphere(&Frame::WORLD, 5.0 - wall)).unwrap();
        let ball = subtract(&sphere(&Frame::WORLD, 5.0), &inner).unwrap();
        let tube = torus(&Frame::WORLD, 5.0, 1.0);
        let tube = subtract(&tube, &torus(&Frame::WORLD, 5.0, 1.0 - wall)).unwrap();
        for x in [0.3, 2.0, 4.3] {
            // Up to the inner radius of the tube, which is 4, the plane cuts it twice.
            for (b, rings) in [(&ball, 1), (&tube, if x < 4.0 { 2 } else { 1 })] {
                let s = section(b, vec3(x, 0.0, 0.0), vec3(1.0, 0.13, 0.2)).unwrap();
                sound_section(b, &s);
                assert_eq!(s.outlines.iter().filter(|l| l.hole).count(), rings);
                assert_eq!(s.outlines.len(), 2 * rings);
            }
        }
    }
}

/// Planes in faces, along edges and through corners.
#[test]
fn planes_in_special_places_cut_what_is_right_below() {
    let cube = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
    let steps = union(
        &block(&Frame::WORLD, vec3(4.0, 2.0, 1.0)),
        &block(&Frame::WORLD, vec3(1.0, 2.0, 2.0)),
    )
    .unwrap();
    let mut r = Rng::new(72);
    for k in 0..5 {
        let m = if k == 0 { Transform::IDENTITY } else { any_move(&mut r) };
        let cut = |b: &Body, o: Vec3, n: Vec3, want: f64| {
            let b = b.transformed(&m);
            let s = section(&b, m.point(o), m.dir(n)).unwrap();
            sound_section(&b, &s);
            assert!((s.area() - want).abs() < 1e-6, "{k}: {} and not {want}", s.area());
            assert_eq!(s.is_empty(), want == 0.0);
            if want > 0.0 {
                assert!((s.profile().unwrap().area() - want).abs() < 1e-6);
            }
            let p = split(&b, m.point(o), m.dir(n)).unwrap();
            for x in [&p.below, &p.above] {
                check(x, 1e-6).unwrap();
            }
            assert!((volume(&p.below) + volume(&p.above) - volume(&b)).abs() < 1e-6);
            s
        };
        let up = Vec3::Z;
        // In the top and the bottom, seen from both sides.
        let top = cut(&cube, vec3(0.0, 0.0, 2.0), up, 4.0);
        assert!(
            top.outlines[0]
                .curves
                .iter()
                .all(|c| cube.face(c.face).surface.normal(Vec3::ZERO).z == 0.0)
        );
        cut(&cube, vec3(0.0, 0.0, 2.0), -up, 0.0);
        cut(&cube, Vec3::ZERO, up, 0.0);
        cut(&cube, Vec3::ZERO, -up, 4.0);
        // Off by less than the tolerance.
        cut(&cube, vec3(0.0, 0.0, 2.0 + 0.4e-7), up, 4.0);
        // Along two edges, touching one edge, and touching a corner.
        cut(&cube, Vec3::ZERO, vec3(1.0, -1.0, 0.0), 32f64.sqrt());
        cut(&cube, vec3(2.0, 2.0, 0.0), vec3(1.0, 1.0, 0.0), 0.0);
        cut(&cube, vec3(2.0, 2.0, 2.0), vec3(1.0, 1.0, 1.0), 0.0);
        // Through three corners, and through an edge and across.
        cut(&cube, vec3(2.0, 0.0, 0.0), vec3(1.0, 1.0, 1.0), 12f64.sqrt());
        cut(&cube, vec3(0.0, 0.0, 1.0), vec3(1.0, 0.0, 2.0), 20f64.sqrt());
        // In the lower step: the part under the upper step belongs to it from below.
        cut(&steps, vec3(0.0, 0.0, 1.0), up, 8.0);
        cut(&steps, vec3(0.0, 0.0, 1.0), -up, 2.0);
        // Two rods side by side that touch: the outlines meet in one point.
        let mut two = cylinder(&at(0.0, 0.0, 0.0), 1.0, 2.0);
        two.append(&cylinder(&at(2.0, 0.0, 0.0), 1.0, 2.0));
        let s = cut(&two, vec3(0.0, 0.0, 2.0), -up, 0.0);
        assert!(s.is_empty());
        // Through the tip of a cone, along its wall, and through the tip only.
        let spike = cone(&Frame::WORLD, 1.0, 0.0, 2.0);
        cut(&spike, vec3(0.0, 0.0, 2.0), vec3(1.0, 0.0, 0.0), 2.0);
        cut(&spike, vec3(0.0, 0.0, 2.0), vec3(2.0, 0.0, 1.0), 0.0);
        cut(&spike, vec3(0.0, 0.0, 2.0), up, 0.0);
        // Touching a ball, a rod and a ring, and lying on the ring.
        cut(&sphere(&Frame::WORLD, 1.0), vec3(0.0, 0.0, 1.0), up, 0.0);
        cut(&cylinder(&Frame::WORLD, 1.0, 3.0), vec3(1.0, 0.0, 0.0), Vec3::X, 0.0);
        cut(&torus(&Frame::WORLD, 5.0, 1.0), vec3(0.0, 0.0, 1.0), up, 0.0);
    }
}

#[test]
fn planes_as_far_away_as_numbers_go() {
    let b = block_between(Vec3::ZERO, vec3(1.0, 2.0, 3.0));
    for far in [1e3, 1e300, 1.7e308] {
        for n in [vec3(1.0, -1.0, 0.0), vec3(1.0, 1.0, 1.0), Vec3::Z] {
            for side in [1.0, -1.0] {
                // The solid is against the normal of a plane that is far along it.
                let p = split(&b, n * (side * far), n).unwrap();
                let volumes = if side > 0.0 { [6.0, 0.0] } else { [0.0, 6.0] };
                assert_eq!([volume(&p.below), volume(&p.above)], volumes, "{far:e} {n:?} {side}");
                let area = section(&b, n * (side * far), n).unwrap().area();
                assert!(area == 0.0 && area.is_sign_positive(), "{far:e} {n:?} {side}");
            }
        }
    }
}

#[test]
fn sections_refuse_bad_planes_and_bodies() {
    let cube = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
    let err = |b: &Body, o: Vec3, n: Vec3| {
        let e = split(b, o, n).map(|_| ()).unwrap_err();
        assert_eq!(section(b, o, n).map(|_| ()).unwrap_err(), e);
        assert!(!e.to_string().is_empty());
        e
    };
    assert_eq!(err(&cube, Vec3::ZERO, Vec3::ZERO), RelateError::NoNormal);
    assert_eq!(err(&cube, Vec3::ZERO, vec3(f64::NAN, 0.0, 1.0)), RelateError::BadNumber);
    assert_eq!(err(&cube, vec3(f64::INFINITY, 0.0, 0.0), Vec3::Z), RelateError::BadNumber);
    assert_eq!(err(&Body::new(), Vec3::ZERO, Vec3::Z), RelateError::Empty);
    let far = block(&at(0.0, 0.0, 3e7), vec3(1.0, 1.0, 1.0));
    assert_eq!(err(&far, Vec3::ZERO, Vec3::Z), RelateError::TooFar);
    // A plane far away misses, however far, and a normal can have any length.
    assert!(section(&cube, vec3(0.0, 0.0, 1e300), Vec3::Z).unwrap().is_empty());
    assert!(
        (section(&cube, vec3(0.0, 0.0, 1.0), Vec3::Z * 1e200).unwrap().area() - 4.0).abs() < 1e-12
    );
    // Close to the end of the reach.
    let edge = block(&at(9.9e6, 9.9e6, -9.9e6), vec3(5.0, 4.0, 3.0));
    let s = section(&edge, vec3(0.0, 0.0, -9.9e6 + 1.0), Vec3::Z).unwrap();
    assert!((s.area() - 20.0).abs() < 1e-6, "{}", s.area());
}

#[test]
fn sections_of_free_form_solids() {
    let b = slab(3, Vec3::ZERO, 4.0);
    for (o, n) in [
        (vec3(20.0, 20.0, 0.0), Vec3::Z),
        (vec3(20.0, 20.0, 0.0), vec3(1.0, 0.3, 0.1)),
        (vec3(20.0, 20.0, -10.0), Vec3::Z),
    ] {
        let s = section(&b, o, n).unwrap();
        sound_section(&b, &s);
        let want = slope(&b, o, n.unit());
        assert!((s.area() - want).abs() < 1e-4 * (1.0 + want), "{} {want}", s.area());
    }
}

/// Far from the origin and at any size the answers are the same, up to what is left
/// of the digits there.
#[test]
fn place_and_size_make_no_difference() {
    let mut r = Rng::new(62);
    for _ in 0..60 {
        let (a, b) = (solid(&mut r, 9.0), solid(&mut r, 9.0));
        let d = distance(&a, &b).unwrap();
        let far = Transform::translate(vec3(9e6, -8e6, 7e6)).after(&any_move(&mut r));
        let e = distance(&a.transformed(&far), &b.transformed(&far)).unwrap();
        assert!((d.dist - e.dist).abs() < 5e-8, "{} {}", d.dist, e.dist);
        for k in [1e-3, 1e4] {
            let grow = Transform::scale(Vec3::ZERO, k);
            let e = distance(&a.transformed(&grow), &b.transformed(&grow)).unwrap();
            assert!(
                (d.dist * k - e.dist).abs() < 1e-11 * k.max(1.0),
                "{k}: {} {}",
                d.dist * k,
                e.dist
            );
        }
    }
}

/// Free-form copies of solids on a grid, where walls lie in line and axes meet.
#[test]
fn free_form_copies_on_a_grid() {
    let mut r = Rng::new(63);
    let mut seen = 0;
    for i in 0..60 {
        let mut n = |k: f64| (k * r.unit()).floor();
        let mut one = |far: f64| {
            let axis = [Vec3::X, Vec3::Y, Vec3::Z][n(3.0) as usize];
            let f = Frame::from_zx(
                vec3(n(3.0) + far, n(3.0), n(3.0)),
                axis,
                vec3(axis.z, axis.x, axis.y),
            );
            let (a, b, c) = (1.0 + n(2.0), 1.0 + n(3.0), 1.0 + n(3.0));
            match n(6.0) as u32 {
                0 => block(&f, vec3(a, b, c)),
                1 | 2 => cylinder(&f, a, b),
                3 => sphere(&f, a),
                4 => cone(&f, a, 0.0, b),
                _ => torus(&f, 1.0 + a, 1.0),
            }
        };
        let (a, b) = (one(0.0), one(8.0));
        let want = distance(&a, &b).unwrap();
        let d = distance(&to_nurbs(&a).unwrap(), &to_nurbs(&b).unwrap());
        let d = d.unwrap_or_else(|e| panic!("{i}: {e}"));
        assert!(
            d.clash == want.clash && (d.dist - want.dist).abs() < 2e-8,
            "{i}: {} {}",
            d.dist,
            want.dist
        );
        seen += (d.clash == Clash::Apart) as usize;
    }
    assert!(seen > 40, "{seen}");
}

/// The distance is `want`, here and in other places, whichever solid comes first.
fn far_by(a: &Body, b: &Body, want: f64, what: &str) {
    let mut r = Rng::new(64);
    let far = Transform::translate(vec3(3e4, -5e4, 2e4)).after(&any_move(&mut r));
    for m in [Transform::IDENTITY, any_move(&mut r), far] {
        let (a, b) = (a.transformed(&m), b.transformed(&m));
        let slack = 1e-9 + 1e-14 * m.point(Vec3::ZERO).norm() * 10.0;
        for (a, b) in [(&a, &b), (&b, &a)] {
            let d = distance(a, b).unwrap();
            assert!((d.dist - want).abs() < slack, "{what}: {} and not {want}", d.dist);
            assert_eq!(closer_than(a, b, want + 1e-7), Ok(true), "{what}");
            assert_eq!(closer_than(a, b, want - 1e-7), Ok(false), "{what}");
        }
    }
}

/// A block around a solid, without the solid.
fn mould(tool: &Body, wall: f64) -> Body {
    let (b, w) = (tool.bbox(), vec3(wall, wall, wall));
    subtract(&block_between(b.min - w, b.max + w), tool).unwrap()
}

/// A ring in a groove of its own form, off its place by far less than its size. What
/// tells the narrow side from the wide one is then of second order in small numbers.
#[test]
fn rings_almost_in_the_middle_of_a_groove() {
    for r in [10.0, 100.0, 1000.0] {
        let groove = mould(&torus(&Frame::WORLD, r, 2.1), 3.0);
        for d in [1e-6, 1e-5, 1e-4, 1e-3, 1e-2] {
            // Tilted, so that one end rises by d.
            let half = 0.5 * d / r;
            let turned =
                torus(&along(Vec3::ZERO, vec3(2.0 * half, 0.0, 1.0 - half * half)), r, 2.0);
            let tilt = libm::atan(2.0 * half / (1.0 - half * half));
            let rise = 2.0 * r * libm::sin(0.5 * tilt);
            far_by(&groove, &turned, 0.1 - rise, &format!("{r} tilted {d:e}"));
            let moved = torus(&at(0.6 * d, 0.0, 0.8 * d), r, 2.0);
            far_by(&groove, &moved, 0.1 - d, &format!("{r} moved {d:e}"));
        }
    }
    // The rims of a disc and of a pipe over it.
    for d in [1e-6, 1e-4, 1e-2] {
        let pipe = subtract(
            &cylinder(&at(0.0, 0.0, 1.0), 12.0, 2.0),
            &cylinder(&at(0.0, 0.0, 0.0), 10.1, 4.0),
        );
        let disc = cylinder(&at(0.8 * d, 0.6 * d, -1.0), 10.0, 1.0);
        far_by(&pipe.unwrap(), &disc, (1.0 + (0.1 - d) * (0.1 - d)).sqrt(), &format!("rims {d:e}"));
    }
}

/// The tip of a slender cone is kilometres away, and says little about its wall.
#[test]
fn slender_cones() {
    // A cone of radius 5 at height 0.
    let slender = |f: &Frame, r: f64, half: f64, low: f64, high: f64| {
        let k = libm::tan(half);
        cone(&f.at(f.o + f.z * low), r + k * low, r + k * high, high - low)
    };
    for half in [1e-7, 1e-6, 1e-5, 1e-3, 0.1] {
        let hole = mould(&slender(&Frame::WORLD, 5.0, half, -20.0, 20.0), 3.0);
        let (k, cos) = (libm::tan(half), libm::cos(half));
        for d in [1e-7, 1e-6, 1e-4, 1e-2, 0.5] {
            let ring = torus(&at(0.6 * d, 0.8 * d, 2.0), 3.0, 1.0);
            let want = (5.0 + 2.0 * k - 3.0 - d) * cos - 1.0;
            far_by(&hole, &ring, want, &format!("ring {half:e} {d:e}"));
        }
    }
    for (half, lean) in [(1e-6, 1e-3), (1e-4, 3e-3), (1e-3, 0.02), (1e-6, 0.5), (0.1, 0.5)] {
        let first = slender(&Frame::WORLD, 5.0, half, -30.0, 1000.0);
        let dir = vec3(0.0, libm::sin(lean), libm::cos(lean));
        // A rod that passes by. The distance of its axis from the other axis, less the
        // radius there, is least where this is.
        let (k, cos) = (libm::tan(half), libm::cos(half));
        let rod = cylinder(&along(vec3(8.0, 0.0, 0.0) - dir * 900.0, dir), 1.0, 1800.0);
        let q = k * dir.z / dir.y;
        let want = (8.0 * (1.0 - q * q).sqrt() - 5.0) * cos - 1.0;
        far_by(&first, &rod, want, &format!("rod {half:e} {lean:e}"));
        // Another cone. Both touch planes with one normal.
        for other in [0.3 * half, -0.2 * half] {
            let n =
                vec3(0.0, (libm::sin(other) + libm::sin(half) * dir.z) / dir.y, -libm::sin(half));
            let x = (1.0 - n.norm2()).sqrt();
            let f = along(vec3(12.0, 0.0, 0.0), if other < 0.0 { -dir } else { dir });
            let low = (2.0 / libm::tan(other.abs())).min(900.0);
            let second = slender(&f, 3.0, other.abs(), -low, 900.0);
            let want = 12.0 * x - 5.0 * cos - 3.0 * libm::cos(other);
            far_by(&first, &second, want, &format!("cones {half:e} {lean:e} {other:e}"));
        }
    }
}

/// Next to the axis of a large hole or the centre of a large hollow, the distance from
/// the wall changes as fast as anywhere, though hardly by comparison with its size.
#[test]
fn small_free_form_balls_in_the_middle_of_large_hollows() {
    for (big, small) in [(100.0, 1e-3), (100.0, 1.0), (1e4, 1e-2), (1e4, 1.0), (1e4, 100.0)] {
        let o = Vec3::ZERO;
        let hole = mould(&cylinder(&at(0.0, 0.0, -2.0 * big), big, 4.0 * big), big);
        let hollow = mould(&sphere(&Frame::WORLD, big), big);
        for c in
            [o, vec3(0.0, 0.0, 0.2), vec3(0.3, 0.0, 0.2), vec3(-0.5, 0.7, 0.0), vec3(3.0, 4.0, 1.0)]
        {
            let c = c * small;
            let ball = sphere(&along(c, vec3(0.2, 0.3, 0.9)), small);
            let ball = to_nurbs(&ball).unwrap();
            let off = (c.x * c.x + c.y * c.y).sqrt();
            for (wall, off) in [(&hole, off), (&hollow, c.norm())] {
                let d = distance(wall, &ball).unwrap();
                let want = big - small - off;
                assert!(
                    (d.dist - want).abs() < 2e-9,
                    "{big:e} {small:e} {c:?}: {:e}",
                    d.dist - want
                );
                assert_eq!(closer_than(wall, &ball, want + 1e-7), Ok(true));
                assert_eq!(closer_than(wall, &ball, want - 1e-7), Ok(false));
            }
        }
    }
}

/// A shell of one solid in the material of another, where the box of the shell is
/// larger than the shell and sticks out of the other solid.
#[test]
fn solids_all_inside_others_overlap_them() {
    let ring = torus(&Frame::WORLD, 5.0, 1.0);
    let notch = cylinder(&at(6.0, 0.0, -3.0), 0.7, 6.0);
    let ring = to_nurbs(&subtract(&ring, &notch).unwrap()).unwrap();
    let ball = to_nurbs(&sphere(&along(Vec3::ZERO, vec3(1.0, 2.0, 3.0)), 1.0)).unwrap();
    let mut r = Rng::new(65);
    for (inner, half) in [(&ring, vec3(6.0, 6.0, 1.0)), (&ball, vec3(1.0, 1.0, 1.0))] {
        for margin in [1e-6, 1e-3, 0.1, 1.0] {
            let e = half + vec3(margin, margin, margin);
            let outer = block_between(-e, e);
            for m in [Transform::IDENTITY, any_move(&mut r)] {
                let (a, b) = (outer.transformed(&m), inner.transformed(&m));
                for (a, b) in [(&a, &b), (&b, &a)] {
                    assert_eq!(clash(a, b), Ok(Clash::Overlap), "margin {margin:e}");
                    let d = distance(a, b).unwrap();
                    assert_eq!((d.dist, d.clash), (0.0, Clash::Overlap), "margin {margin:e}");
                    sound(a, b, &d);
                    assert_eq!(closer_than(a, b, 0.1 * margin), Ok(true), "margin {margin:e}");
                }
            }
        }
    }
}

/// A ring pressed a little into a plate goes in along a narrow band. A ball goes in
/// around a point.
#[test]
fn a_shallow_dent_is_an_overlap() {
    let mut r = Rng::new(66);
    for size in [0.1, 1.0, 30.0] {
        let plate = block_between(vec3(-3.0, -3.0, -2.0) * size, vec3(3.0, 3.0, 0.0) * size);
        for depth in [1e-3 * size, 1e-5, 3e-6, 1e-6, 5e-7] {
            let ring = torus(&at(0.1, 0.2, 0.3 * size - depth), size, 0.3 * size);
            let ball = sphere(&at(0.1, 0.2, size - depth), size);
            for b in [ring, ball] {
                for m in [Transform::IDENTITY, any_move(&mut r)] {
                    let (a, b) = (plate.transformed(&m), b.transformed(&m));
                    assert_eq!(clash(&a, &b), Ok(Clash::Overlap), "{size} {depth:e}");
                    assert_eq!(clash(&b, &a), Ok(Clash::Overlap), "{size} {depth:e}");
                }
            }
        }
    }
}

/// A block over a wavy bottom, which starts at the origin. `rows` has the heights of the
/// control points along it, one row for each step across.
fn over_waves(rows: &[&[f64]], long: f64, wide: f64, up: f64) -> Body {
    let (p, q) = (rows[0].len() - 1, rows.len() - 1);
    let at = |i: usize, j: usize| {
        vec3(long * i as f64 / p as f64, wide * j as f64 / q as f64, rows[j][i])
    };
    let points = (0..=q).flat_map(|j| (0..=p).map(move |i| at(i, j))).collect();
    let knots = |n: usize| [vec![0.0; n + 1], vec![1.0; n + 1]].concat();
    let bottom = NurbsSurface::new(p, q, knots(p), knots(q), points, None).unwrap();
    extrude_surface(&bottom, vec3(0.0, 0.0, up)).unwrap()
}

/// A block over a wavy bottom, 10 long and 1 wide. Its height at `t`, from 0 to 1 along
/// it, is `9.504 t - 7200 q` with `q = w^3 / 6 + 3 w^2 / 64` and `w = t^2 - t`.
///
/// The derivative of `q` is `t (t - 1/4) (t - 1/2) (t - 3/4) (t - 1)`, so the long edges
/// have one and the same tangent at their start, middle and end. The lowest place is at
/// `t = 0.2` and has the height -1.824.
fn wavy_block() -> Body {
    // The powers of t from 0 to 6, and the control points for them.
    let q = [0.0, 0.0, 3.0 / 64.0, -1.0 / 6.0 - 3.0 / 32.0, 0.5 + 3.0 / 64.0, -0.5, 1.0 / 6.0];
    let choose = |n: usize, k: usize| (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64);
    let height = |i: usize| -> f64 {
        let power = |k: usize| -7200.0 * q[k] + if k == 1 { 9.504 } else { 0.0 };
        (0..=i).map(|k| power(k) * choose(i, k) / choose(6, k)).sum()
    };
    let row: [f64; 7] = std::array::from_fn(height);
    over_waves(&[&row, &row], 10.0, 1.0, 30.0)
}

#[test]
fn edges_that_turn_to_and_fro() {
    for big in [3.0, 20.0, 300.0] {
        // A rod along the block, beside its edge and 1 below its lowest place.
        let low = -2.824 - big;
        let rod = cylinder(&along(vec3(-5.0, -0.5, low), Vec3::X), big, 20.0);
        let want = f64::hypot(0.5, -1.824 - low) - big;
        far_by(&wavy_block(), &to_nurbs(&rod).unwrap(), want, &format!("rod {big}"));
    }
}

/// The curved face of the rod has cells as long as the rod, and the bottom of the block
/// has much smaller ones.
#[test]
fn a_long_rod_under_small_waves() {
    let rows = [[4.0, 1.0, -2.0, -3.0, 2.0], [1.0, 0.0, -2.0, 2.0, -2.0]];
    let waves = over_waves(&[&rows[0], &rows[1]], 12.0, 12.0, 40.0);
    let rod = cylinder(&along(vec3(-20.0, 6.0, -8.0), Vec3::X), 0.5, 50.0);
    // How far a place of the bottom is from the middle of the rod.
    let far = |u: f64, v: f64| {
        let height = |r: &[f64; 5]| {
            let c = [1.0, 4.0, 6.0, 4.0, 1.0];
            (0..5)
                .map(|i| c[i] * u.powi(i as i32) * (1.0 - u).powi(4 - i as i32) * r[i])
                .sum::<f64>()
        };
        f64::hypot(12.0 * v - 6.0, (1.0 - v) * height(&rows[0]) + v * height(&rows[1]) + 8.0)
    };
    // The closest place of a fine grid, and then of ever finer ones around it.
    let (mut best, mut step) = ((f64::INFINITY, 0.5, 0.5), 0.5 / 200.0);
    while step > 1e-9 {
        let (_, u, v) = best;
        for k in 0..401 * 401 {
            let on = |x: f64, i: i32| (x + step * f64::from(i - 200)).clamp(0.0, 1.0);
            let (u, v) = (on(u, k / 401), on(v, k % 401));
            best = if far(u, v) < best.0 { (far(u, v), u, v) } else { best };
        }
        step *= 0.05;
    }
    far_by(&waves, &to_nurbs(&rod).unwrap(), best.0 - 0.5, "waves over a rod");
}

/// Many places of the two faces are about equally far from each other. They are too many
/// to look at, and none of them matters once the closest place is known.
#[test]
fn a_rod_under_the_edge_of_a_wavy_block() {
    let rows = [[-2.0, 3.0, 2.0, 2.0, 2.0], [3.0, 1.0, -4.0, 2.0, -1.0]];
    let waves = over_waves(&[&rows[0], &rows[1]], 12.0, 12.0, 40.0);
    let rod = cylinder(&along(vec3(-20.0, 3.0, -6.0), Vec3::X), 0.5, 50.0);
    // The edge over the rod is a line that rises by 5 over 12.
    far_by(&waves, &to_nurbs(&rod).unwrap(), 63.0 / 13.0 - 0.5, "an edge over a rod");
}

/// A rod lies in the top of a block, three times the tolerance deep.
#[test]
fn what_overlaps_a_little_has_a_common_part() {
    let slab = block(&Frame::WORLD, vec3(6.0, 6.0, 2.0));
    let rod = cylinder(&along(vec3(2.0, 3.0, 3.0 - 3e-7), Vec3::X), 1.0, 2.0);
    assert_eq!(clash(&slab, &rod).unwrap(), Clash::Overlap);
    // A strip of a circle with the width 2 w is 2/3 of its box.
    let deep: f64 = 3e-7;
    let want = 2.0 * 4.0 / 3.0 * deep * (2.0 * deep).sqrt();
    let got = volume(&intersect(&slab, &rod).unwrap());
    assert!((got - want).abs() < 0.5 * want, "{got:e} instead of {want:e}");
}

/// A plane through the middle of a ring that touches it in two places cuts it in two
/// circles that cross. Just beside it, the curves turn sharply near these two places.
fn beside_two_circles(ring: &Body, by: &[f64]) {
    let n = vec3(-1.0, 0.0, 24f64.sqrt()) / 5.0;
    for &h in by {
        match split(ring, n * h, n) {
            Ok(p) => {
                check(&p.below, 1e-7).unwrap_or_else(|e| panic!("{h:e}, below: {e}"));
                check(&p.above, 1e-7).unwrap_or_else(|e| panic!("{h:e}, above: {e}"));
                let (got, want) = (volume(&p.below) + volume(&p.above), volume(ring));
                assert!((got - want).abs() < 1e-5 * want, "{h:e}: {got} instead of {want}");
            }
            // It may say that it cannot.
            Err(e) => println!("{h:e}: {e}"),
        }
    }
}

#[test]
fn a_ring_is_cut_beside_two_circles() {
    beside_two_circles(&torus(&Frame::WORLD, 5.0, 1.0), &[-3e-6, -1e-6, 1e-6, 3e-6]);
}

#[test]
fn a_free_form_ring_is_cut_beside_two_circles() {
    beside_two_circles(&to_nurbs(&torus(&Frame::WORLD, 5.0, 1.0)).unwrap(), &[-3e-8, 3e-8]);
}

// Known faults in what these queries are built on. Each test fails, and its reason names
// the place. Take `#[ignore]` away with the repair.
// `cargo test -p heartwood --test relate -- --ignored` runs them.

/// The rod reaches 1.32 into the block, and both share 1.98 cubic millimetres.
#[test]
#[ignore = "Piece::new, intersect/pierce.rs: three tangents stand for the turn of a whole piece, so crossings are missed"]
fn a_rod_through_the_waves_of_a_block_clashes() {
    let rod = cylinder(&along(vec3(-5.0, 0.0, -3.5), Vec3::X), 3.0, 20.0);
    assert_eq!(clash(&wavy_block(), &to_nurbs(&rod).unwrap()).unwrap(), Clash::Overlap);
}

/// Close to where a plane touches a ring from outside, it cuts it in an ellipse.
#[test]
#[ignore = "Around::parting, boolean/label.rs: looks for the side of a face farther away than the face is wide"]
fn a_plane_just_inside_a_ring_has_a_section() {
    let ring = torus(&Frame::WORLD, 5.0, 1.0);
    for h in [1.5e-7, 3e-7, 5e-7] {
        let got = section(&ring, vec3(6.0 - h, 0.0, 0.0), Vec3::X).unwrap().area();
        let want = 2.0 * std::f64::consts::PI * h * 6f64.sqrt();
        assert!((got - want).abs() < 0.1 * want, "{h:e}: {got:e} instead of {want:e}");
    }
}
