//! Rays, sides of points and closest points against exact answers.

#[path = "common/lists.rs"]
mod lists;

use heartwood::audit::Rng;
use heartwood::geom::Surface;
use heartwood::math::{Frame, Point, Vec3, vec::vec3};
use heartwood::primitives::{block, block_between, cone, cylinder, prism, sphere, torus};
use heartwood::query::{
    Entity, Side, closest_many, closest_point, contains, contains_many, first_hit, ray, rays_many,
};
use heartwood::sweep::{Profile, Turn, extrude};
use heartwood::topo::{Body, FaceId};

const W: Frame = Frame::WORLD;

fn tilted() -> Frame {
    Frame::from_zx(vec3(3.0, -2.0, 5.0), vec3(0.3, -0.5, 0.8), vec3(1.0, 0.2, 0.0))
}
/// Where a ray goes in (+) and out (-), in the measure of its direction. All three ways
/// to ask have to agree.
fn marks(b: &Body, o: Point, d: Vec3) -> Vec<(f64, bool)> {
    let hits = ray(b, o, d);
    assert_eq!(rays_many(b, &[(o, d), (o, d)]).get(1), &hits[..]);
    assert_eq!(first_hit(b, o, d), hits.first().copied());
    for h in &hits {
        assert!(h.p.dist(o + d * h.t) < 1e-6, "{h:?}");
    }
    hits.iter().map(|h| (h.t, h.enters)).collect()
}
fn assert_marks(b: &Body, o: Point, d: Vec3, want: &[(f64, bool)]) {
    let got = marks(b, o, d);
    let same = got.len() == want.len()
        && got.iter().zip(want).all(|(x, y)| (x.0 - y.0).abs() < 1e-6 && x.1 == y.1);
    assert!(same, "from {o:?} along {d:?}: {got:?}, not {want:?}");
}

#[test]
fn rays_through_and_along_the_edges_of_blocks() {
    let cube = block(&W, Vec3::splat(1.0));
    let (yes, no) = (true, false);
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    // The direction has any length, and what lies behind does not count.
    assert_marks(&cube, vec3(0.3, 0.4, -4.0), z * 2.0, &[(2.0, yes), (2.5, no)]);
    assert_marks(&cube, vec3(0.3, 0.4, 0.5), z * 0.25, &[(2.0, no)]);
    assert_marks(&cube, vec3(0.3, 0.4, 2.0), z, &[]);
    assert_marks(&cube, vec3(0.3, 0.4, 0.0), z, &[(0.0, yes), (1.0, no)]);
    // Through two edges, and through two corners.
    assert_marks(&cube, vec3(-1.0, -1.0, 0.3), x + y, &[(1.0, yes), (2.0, no)]);
    assert_marks(&cube, vec3(-1.0, -1.0, -1.0), (x + y + z) * 0.5, &[(2.0, yes), (4.0, no)]);
    // From inside towards an edge, from the middle and from right next to it.
    assert_marks(&cube, vec3(0.5, 0.5, 0.3), x + y, &[(0.5, no)]);
    assert_marks(&cube, vec3(1.0 - 5e-6, 1.0 - 5e-6, 0.3), x + y, &[(5e-6, no)]);
    // Past an edge and past a corner.
    assert_marks(&cube, vec3(-1.0, 1.0, 0.3), x + y, &[]);
    assert_marks(&cube, vec3(-1.0, 1.0, 0.5), x + y - z * 0.5, &[]);
    // The face that is crossed most squarely gives the name.
    let names = |o, d| ray(&cube, o, d).iter().map(|h| h.face.0).collect::<Vec<_>>();
    // Faces 2 to 5 look along -y, +y, -x and +x.
    assert_eq!(names(vec3(-3.0, -1.0, 0.3), x * 3.0 + y)[0], 4);
    assert_eq!(names(vec3(-1.0, -3.0, 0.3), x + y * 3.0)[0], 2);
    assert_eq!(names(vec3(4.0, 2.0, 0.3), x * -3.0 - y), [5, 4]);
    // A second cube 0.001 behind the edge of the first one.
    let mut two = cube.clone();
    two.append(&block(&W.at(vec3(1.001, 1.001, 0.0)), Vec3::splat(1.0)));
    let want = [(1.0, yes), (2.0, no), (2.001, yes), (3.001, no)];
    assert_marks(&two, vec3(-1.0, -1.0, 0.3), x + y, &want);
    // A plate of 1e-5.
    let plate = block(&W, vec3(1.0, 1.0, 1e-5));
    assert_eq!(marks(&plate, vec3(0.3, 0.4, 1.0), -z).len(), 2);
    // Over the lower step of a stair and into the upper one: only that is entered.
    let l = [(0.0, 0.0), (3.0, 0.0), (3.0, 2.0), (2.0, 2.0), (2.0, 1.0), (0.0, 1.0)];
    let stair = prism(&W, &l.map(|(x, y)| heartwood::math::vec::vec2(x, y)), 1.0);
    assert_marks(&stair, vec3(-1.0, 1.0, 0.3), x, &[(3.0, yes), (4.0, no)]);
}

#[test]
fn rays_through_round_bodies() {
    for f in [W, tilted()] {
        let at = |x: f64, y: f64, z: f64| f.to_world(vec3(x, y, z));
        let pair = |lo: f64, hi: f64| [(lo, true), (hi, false)];
        let ring = torus(&f, 3.0, 1.0);
        let (ball, rod) = (sphere(&f, 2.0), cylinder(&f, 2.0, 1.0));
        for y in [0.0, 0.7, 1.7, 1.999_9, 2.000_1, 2.9, 3.9, 3.999, 4.001] {
            // Half of the length of a chord at this distance from the middle.
            let half = |r: f64| (r * r - y * y).max(0.0).sqrt();
            let (outer, inner, small) = (half(4.0), half(2.0), half(2.0));
            let mut want: Vec<(f64, bool)> = Vec::new();
            if outer > 0.0 {
                want.push((9.0 - outer, true));
                if inner > 0.0 {
                    want.extend([(9.0 - inner, false), (9.0 + inner, true)]);
                }
                want.push((9.0 + outer, false));
            }
            assert_marks(&ring, at(-9.0, y, 0.0), f.x, &want);
            let want = pair(9.0 - small, 9.0 + small);
            let want = if small > 0.0 { &want[..] } else { &[] };
            assert_marks(&ball, at(-9.0, y, 0.0), f.x, want);
            assert_marks(&rod, at(-9.0, y, 0.5), f.x, want);
        }
        // Lines that only touch.
        assert_marks(&ball, at(-9.0, 2.0, 0.0), f.x, &[]);
        assert_marks(&rod, at(-9.0, 2.0, 0.5), f.x, &[]);
        // Up through the tube of the ring, and through its hole.
        for x in [2.1, 2.5, 3.0, 3.9] {
            let half = (1.0 - (x - 3.0f64).powi(2)).sqrt();
            assert_marks(&ring, at(0.0, x, -5.0), f.z, &pair(5.0 - half, 5.0 + half));
        }
        assert_marks(&ring, at(0.3, 1.0, -5.0), f.z, &[]);
        // Rods and cones along their axis.
        let tip = cone(&f, 1.0, 0.0, 2.0);
        assert_marks(&tip, at(0.0, 0.0, -1.0), f.z, &pair(1.0, 3.0));
        assert_marks(&tip, at(0.25, 0.0, -1.0), f.z, &pair(1.0, 2.5));
        assert_marks(&tip, at(-3.0, 0.0, 1.0), f.x, &pair(2.5, 3.5));
        assert_marks(&tip, at(-3.0, 0.0, 2.0), f.x, &[]);
        assert_marks(&tip, at(-3.0, 0.0, 2.5), f.x, &[]);
    }
}

/// Vertical lines through a plate whose outline has lines, arcs that bulge out and in,
/// whole circles and an ellipse. The answer is that of the flat outline.
#[test]
fn lines_through_a_plate_with_every_kind_of_edge() {
    let mut d = Profile::on(W);
    // A block from 0 to 8 and 0 to 4 with a bump of radius 1 on top, a bay of radius 1 at
    // the bottom and a nose of radius 2 on the right.
    d.move_to((0.0, 0.0)).line_to((3.0, 0.0)).arc_to((4.0, 0.0), (5.0, 0.0), Turn::Right);
    d.line_to((8.0, 0.0)).arc_to((8.0, 2.0), (8.0, 4.0), Turn::Left);
    d.line_to((5.0, 4.0)).arc_to((4.0, 4.0), (3.0, 4.0), Turn::Left).line_to((0.0, 4.0)).close();
    d.circle((7.0, 2.0), 0.8);
    for i in 0..4 {
        d.circle((0.5 + 0.7 * i as f64, 3.0), 0.3);
    }
    let plate = extrude(&d.build().unwrap(), Vec3::Z).unwrap();
    // The ellipse is where a slanted rod goes through.
    let slant = Frame::from_z(vec3(1.5, 1.2, -5.0), vec3(0.6, 0.0, 0.8));
    let plate = heartwood::boolean::subtract(&plate, &cylinder(&slant, 0.4, 14.0));
    let round = |x: f64, y: f64, a: f64, b: f64, r: f64| (x - a).hypot(y - b) - r;
    // Distance beyond the outline of what is there at the height z.
    let past = |x: f64, y: f64, z: f64| {
        let body = (-x).max(x - 8.0).max(-y).max(y - 4.0);
        let body = body.min(round(x, y, 4.0, 4.0, 1.0)).min(round(x, y, 8.0, 2.0, 2.0));
        let mut out = body.max(-round(x, y, 4.0, 0.0, 1.0)).max(-round(x, y, 7.0, 2.0, 0.8));
        for i in 0..4 {
            out = out.max(-round(x, y, 0.5 + 0.7 * i as f64, 3.0, 0.3));
        }
        // Across the rod the ellipse is as wide as the rod, along it by 1/0.8.
        let along = (x - (1.5 + 0.75 * (z + 5.0))) * 0.8;
        out.max(0.4 - along.hypot(y - 1.2))
    };
    let plate = plate.unwrap();
    let mut r = Rng::new(3);
    let mut rays = Vec::new();
    let mut points = Vec::new();
    while rays.len() < 6000 {
        let (x, y) = (11.0 * r.unit() - 0.5, 6.0 * r.unit() - 0.5);
        let (low, high) = (past(x, y, 0.0), past(x, y, 1.0));
        // The rod cuts neither end or both.
        if low.abs() > 1e-6 && high.abs() > 1e-6 && (low < 0.0) == (high < 0.0) {
            rays.push((vec3(x, y, -1.0), low < 0.0));
        }
        let z = 1.2 * r.unit() - 0.1;
        let deep = past(x, y, z).max(-z).max(z - 1.0);
        if deep.abs() > 1e-6 {
            points.push((vec3(x, y, z), if deep < 0.0 { Side::In } else { Side::Out }));
        }
    }
    let hits = rays_many(&plate, &rays.iter().map(|x| (x.0, Vec3::Z)).collect::<Vec<_>>());
    for (i, (o, inside)) in rays.iter().enumerate() {
        let h = hits.get(i);
        let ends = h.first().is_some_and(|h| (h.t - 1.0).abs() < 1e-9)
            && h.last().is_some_and(|h| (h.t - 2.0).abs() < 1e-9);
        assert_eq!(ends, *inside, "{o:?} {h:?}");
        assert!(h.windows(2).all(|w| w[0].enters != w[1].enters) && h.len().is_multiple_of(2));
    }
    let sides = contains_many(&plate, &points.iter().map(|x| x.0).collect::<Vec<_>>(), 1e-9);
    for ((p, want), got) in points.iter().zip(sides) {
        assert_eq!(got, *want, "{p:?}");
    }
    // Next to the outline, in two distances from the bottom of the plate, whose number
    // is lower than that of every wall.
    let rim: Vec<(f64, f64, f64, f64)> = vec![
        (1.0, 0.0, 0.0, -1.0),
        (4.0, 5.0, 0.0, 1.0),
        (4.0, 1.0, 0.0, -1.0),
        (10.0, 2.0, 1.0, 0.0),
        (7.8, 2.0, -1.0, 0.0),
        (0.0, 1.0, -1.0, 0.0),
        (2.0, 4.0, 0.0, 1.0),
    ];
    for (x, y, out, up) in rim {
        for tol in [1e-6, 1e-4, 1e-2] {
            for (k, on) in [(0.9, true), (1.1, false), (-0.9, true), (-1.1, false)] {
                let p = vec3(x + out * k * tol, y + up * k * tol, 0.5);
                let got = contains(&plate, p, tol);
                assert_eq!(matches!(got, Side::On(_)), on, "{p:?} {tol} {got:?}");
                let many = contains_many(&plate, &[p; 3], tol);
                assert_eq!(many, [got; 3]);
            }
        }
    }
}

/// On an edge or a corner the face with the lowest number counts, for a body that is
/// asked for the first time and for one that has kept its cells.
#[test]
fn the_lowest_face_gives_its_name() {
    let size = Vec3::splat(2.0);
    let warm = block(&W, size);
    for _ in 0..100 {
        contains(&warm, Vec3::splat(1.0), 1e-9);
    }
    for i in 0..27 {
        let p = vec3((i % 3) as f64, (i / 3 % 3) as f64, (i / 9) as f64);
        // Bottom, top, -y, +y, -x, +x.
        let on = [p.z == 0.0, p.z == 2.0, p.y == 0.0, p.y == 2.0, p.x == 0.0, p.x == 2.0];
        let want = on.iter().position(|x| *x).map_or(Side::In, |f| Side::On(FaceId(f as u32)));
        assert_eq!(contains(&warm, p, 1e-9), want);
        assert_eq!(contains(&block(&W, size), p, 1e-9), want);
        let c = closest_point(&warm, p).unwrap();
        let sides = on.iter().filter(|x| **x).count();
        match c.on {
            Entity::Face(f) => assert_eq!(
                (sides <= 1, f.0),
                (true, on.iter().position(|x| *x).unwrap_or(0) as u32)
            ),
            Entity::Edge(_) => assert_eq!(sides, 2),
            Entity::Vertex(_) => assert_eq!(sides, 3),
        }
        assert_eq!(c.dist, if sides == 0 { 1.0 } else { 0.0 });
    }
    // Far from the origin rounding is larger than the tolerance asked for.
    let far = block(&W.at(Vec3::splat(9e6)), size);
    for _ in 0..100 {
        assert_eq!(contains(&far, vec3(9e6 + 1.0, 9e6 + 1.0, 9e6), 0.0), Side::On(FaceId(0)));
    }
}

/// Lumps side by side whose distances are known, with points close to them and between.
#[test]
fn many_points_among_round_lumps() {
    let mut r = Rng::new(9);
    let mut all = Body::new();
    let mut lumps: Vec<(usize, Frame)> = Vec::new();
    for i in 0..27 {
        let mut u = || r.unit() - 0.5;
        let o = vec3((i % 3) as f64, (i / 3 % 3) as f64, (i / 9) as f64) * 3.0;
        let f = Frame::from_zx(o, vec3(u(), u(), u()), vec3(u(), u(), u()));
        all.append(&match i % 5 {
            0 => sphere(&f, 1.0),
            1 => torus(&f, 0.9, 0.4),
            2 => cylinder(&f, 0.6, 0.9),
            3 => cone(&f, 0.8, 0.0, 1.1),
            _ => block(&f, vec3(0.8, 0.6, 0.7)),
        });
        lumps.push((i % 5, f));
    }
    // Below zero inside. Outside it is no distance, but above zero.
    let depth = |p: Point| {
        let one = |(kind, f): &(usize, Frame)| {
            let q = f.to_local(p);
            let rho = q.x.hypot(q.y);
            match kind {
                0 => q.norm() - 1.0,
                1 => (rho - 0.9).hypot(q.z) - 0.4,
                2 => (rho - 0.6).max(-q.z).max(q.z - 0.9),
                3 => ((rho * 1.1 + q.z * 0.8 - 0.88) / 1.1f64.hypot(0.8)).max(-q.z),
                _ => (-q.x).max(q.x - 0.8).max(-q.y).max(q.y - 0.6).max(-q.z).max(q.z - 0.7),
            }
        };
        lumps.iter().map(one).fold(f64::INFINITY, f64::min)
    };
    let mut points = Vec::new();
    for i in 0..60_000 {
        let mut p = vec3(r.unit(), r.unit(), r.unit()) * 8.4 - Vec3::splat(1.2);
        // Every other one is moved close to a surface.
        if i % 2 == 0 {
            let (id, f) = all.faces().nth(i / 2 % all.face_count()).unwrap();
            let near = f.surface.closest(all.face_bbox(id).center() + (p - Vec3::splat(3.0)) * 0.3);
            let n = f.surface.normal(near);
            p = near + n * [1e-2, -1e-2, 1e-4, -1e-4, 3e-6, -3e-6][i / 2 % 6];
        }
        if depth(p).abs() > 1e-6 {
            points.push(p);
        }
    }
    let sides = contains_many(&all, &points, 1e-9);
    let closest = closest_many(&all, &points[..4000]);
    for (i, (p, got)) in points.iter().zip(&sides).enumerate() {
        let want = if depth(*p) < 0.0 { Side::In } else { Side::Out };
        assert_eq!(*got, want, "{p:?}");
        if i < 4000 {
            assert_eq!(contains(&all, *p, 1e-9), want, "{p:?}");
            assert_eq!(closest[i], closest_point(&all, *p), "{p:?}");
        }
    }
    // The same for a tolerance that is large and one that is larger than the cells allow.
    for tol in [1e-3, 0.05] {
        let some = &points[..3000];
        for (p, got) in some.iter().zip(contains_many(&all, some, tol)) {
            assert_eq!(got, contains(&all, *p, tol));
            let q = closest_point(&all, *p).unwrap();
            // Next to an edge the tolerance may count up to 1.41 times.
            if q.dist < 0.999 * tol {
                assert!(matches!(got, Side::On(_)), "{p:?} {} {got:?}", q.dist);
            } else if q.dist > 1.42 * tol {
                assert!(!matches!(got, Side::On(_)), "{p:?} {} {got:?}", q.dist);
            }
        }
    }
}

#[test]
fn closest_points_of_tips_arcs_and_lines() {
    for f in [W, tilted()] {
        let at = |x: f64, y: f64, z: f64| f.to_world(vec3(x, y, z));
        let near = |b: &Body, p: Point, q: Point| {
            let c = closest_point(b, p).unwrap();
            assert!(c.p.dist(q) < 1e-9 && (c.dist - p.dist(q)).abs() < 1e-9, "{c:?}, not {q:?}");
            c.on
        };
        // Above the tip of a cone, up to where its side is closer again.
        let tip = cone(&f, 1.0, 0.0, 2.0);
        for (x, z) in [(0.0, 3.0), (1.0, 4.0), (0.4, 2.3), (1.9, 3.0)] {
            near(&tip, at(x, 0.0, z), at(0.0, 0.0, 2.0));
        }
        // Square to the side, which falls by 2 for every 1 outwards.
        near(&tip, at(1.5, 0.0, 1.5), at(0.5, 0.0, 1.0));
        // A half disc of radius 2, from -x over y to x.
        let mut d = Profile::on(f);
        d.move_to((-2.0, 0.0)).line_to((2.0, 0.0)).arc_to((0.0, 0.0), (-2.0, 0.0), Turn::Left);
        let half = extrude(&d.close().build().unwrap(), f.z).unwrap();
        assert!(matches!(near(&half, at(0.0, 5.0, 2.0), at(0.0, 2.0, 1.0)), Entity::Edge(_)));
        assert!(matches!(near(&half, at(3.0, 4.0, 2.0), at(1.2, 1.6, 1.0)), Entity::Edge(_)));
        assert!(matches!(near(&half, at(5.0, -1.0, 2.0), at(2.0, 0.0, 1.0)), Entity::Vertex(_)));
        assert!(matches!(near(&half, at(-5.0, -1.0, -1.0), at(-2.0, 0.0, 0.0)), Entity::Vertex(_)));
        assert!(matches!(near(&half, at(1.0, -3.0, 2.0), at(1.0, 0.0, 1.0)), Entity::Edge(_)));
        assert!(matches!(near(&half, at(1.0, -3.0, 0.5), at(1.0, 0.0, 0.5)), Entity::Face(_)));
        assert!(matches!(near(&half, at(3.0, 4.0, 0.5), at(1.2, 1.6, 0.5)), Entity::Face(_)));
        // Right on an edge, or next to it by less than the tolerance.
        let cube = block(&f, Vec3::splat(2.0));
        for off in [0.0, 6e-8, -6e-8] {
            let on = closest_point(&cube, at(1.0, off, 0.0)).unwrap().on;
            assert!(matches!(on, Entity::Edge(_)), "{off} {on:?}");
        }
        let ends = [(0.0, 0.0), (2.0, 2.0), (-1.0, 0.0), (3.0, 2.0)];
        for (x, want) in ends {
            let on = near(&cube, at(x, -1.0, -1.0), at(want, 0.0, 0.0));
            assert!(matches!(on, Entity::Vertex(_)), "{x}: {on:?}");
        }
    }
    let bar = block_between(Vec3::ZERO, vec3(4.0, 1.0, 1.0));
    assert!(closest_point(&bar, Vec3::X * f64::NAN).is_none());
    assert!(closest_point(&Body::new(), Vec3::X).is_none());
    assert!(bar.faces().all(|f| matches!(f.1.surface, Surface::Plane(_))));
}

/// A ray along the lower step of a stair, from its open end and from behind the upper
/// step. Going there it is in the solid from 2 to 3, coming back from 3 to 0.
#[test]
#[ignore = "a ray that leaves a solid along a face counts as inside until the face ends"]
fn a_ray_along_a_step_is_the_same_both_ways() {
    let l = [(0.0, 0.0), (3.0, 0.0), (3.0, 2.0), (2.0, 2.0), (2.0, 1.0), (0.0, 1.0)];
    let stair = prism(&W, &l.map(|(x, y)| heartwood::math::vec::vec2(x, y)), 1.0);
    let there = marks(&stair, vec3(-1.0, 1.0, 0.3), Vec3::X);
    let back = marks(&stair, vec3(4.0, 1.0, 0.3), -Vec3::X);
    let inside = |m: &[(f64, bool)]| m.iter().map(|x| if x.1 { -x.0 } else { x.0 }).sum::<f64>();
    assert!((inside(&there) - inside(&back)).abs() < 1e-9, "{there:?} {back:?}");
}

/// The same edges and corners as above in a block that lies askew, where rounding puts
/// the two faces of an edge at slightly different places along the ray.
#[test]
fn rays_through_the_edges_of_blocks_that_lie_askew() {
    let mut r = Rng::new(12);
    for i in 0..200 {
        let mut u = || r.unit() - 0.5;
        let far = [1.0, 1e4][i % 2];
        let f = Frame::from_zx(vec3(u(), u(), u()) * far, vec3(u(), u(), u()), vec3(u(), u(), u()));
        let at = |x: f64, y: f64, z: f64| f.to_world(vec3(x, y, z));
        let cube = block(&f, Vec3::splat(1.0));
        let (through, long) = (f.x + f.y, 2f64.sqrt());
        let pair = [(long, true), (2.0 * long, false)];
        assert_marks(&cube, at(-1.0, -1.0, 0.3), through / long, &pair);
        assert_marks(&cube, at(-1.0, -1.0, -1.0), through + f.z, &[(1.0, true), (2.0, false)]);
        assert_marks(&cube, at(0.5, 0.5, 0.3), through, &[(0.5, false)]);
        assert_marks(&cube, at(-1.0, 1.0, 0.3), through, &[]);
    }
}

/// Two lumps with a face in one place. The ray leaves one and enters the other there,
/// and the face with the lower number comes first.
#[test]
fn rays_from_one_lump_into_the_next() {
    let (one, two) = (block(&W, Vec3::splat(1.0)), block(&W.at(Vec3::X), Vec3::splat(1.0)));
    let join = |a: &Body, b: &Body| {
        let mut x = a.clone();
        x.append(b);
        x
    };
    let (o, d) = (vec3(0.5, 0.3, 0.4), Vec3::X);
    assert_marks(&join(&one, &two), o, d, &[(0.5, false), (0.5, true), (1.5, false)]);
    assert_marks(&join(&two, &one), o, d, &[(0.5, true), (0.5, false), (1.5, false)]);
}

/// The second lump turns an edge to the first one, 3.5e-7 away. That is less than the
/// ray can tell apart, so it goes from one into the other, however it is asked. It starts
/// close by, where the tree over the faces knows such a gap from none.
#[test]
fn a_ray_over_a_gap_that_is_too_narrow() {
    let size = Vec3::splat(0.01);
    let mut b = block(&W, size);
    let askew = Frame::from_zx(vec3(0.01 + 3.5e-7, 0.005, 0.0), Vec3::Z, vec3(1.0, -1.0, 0.0));
    b.append(&block(&askew, size));
    let far = 0.001 + 3.5e-7 + 0.01 * 2f64.sqrt();
    assert_marks(&b, vec3(0.009, 0.005, 0.003), Vec3::X, &[(far, false)]);
}

/// The ray goes from edge to edge of a cube. Half way it passes a hollow ball at 5e-8,
/// so the middle does not tell whether the way there is inside.
#[test]
fn a_ray_that_nearly_touches_a_hollow_on_its_way() {
    let mut l = lists::Lists::of(&block(&W, Vec3::splat(2.0)));
    let ball = sphere(&W.at(vec3(1.0, 1.0, 1.5 + 5e-8)), 0.5);
    l = l.with(lists::Lists::of(&ball).turned());
    let along = Vec3::X + Vec3::Y;
    assert_marks(&l.body(), vec3(-1.0, -1.0, 1.0), along, &[(1.0, true), (3.0, false)]);
}

/// A body with 60 lumps whose faces have their numbers in a mixed order, asked about its
/// corners when it is new and when it has cells.
#[test]
fn the_lowest_of_many_faces_gives_its_name() {
    let mut l = lists::Lists::default();
    let mut r = Rng::new(6);
    for i in 0..60 {
        let at = vec3((i % 4) as f64, (i / 4 % 4) as f64, (i / 16) as f64) * 2.0;
        l = l.with(lists::Lists::of(&block(&W.at(at), Vec3::splat(1.0))));
    }
    for i in (1..l.faces.len()).rev() {
        l.faces.swap(i, (r.next_u64() % (i as u64 + 1)) as usize);
    }
    let warm = l.body();
    for _ in 0..1000 {
        contains(&warm, Vec3::splat(1.5), 1e-9);
    }
    for (_, v) in warm.vertices().step_by(7) {
        let on = |f: &heartwood::topo::Face| {
            f.fins().any(|x| warm.edge(x.edge).v.iter().any(|w| warm.vertex(*w).p == v.p))
        };
        let want = Side::On(warm.faces().find(|f| on(f.1)).unwrap().0);
        assert_eq!(contains(&warm, v.p, 1e-9), want);
        assert_eq!(contains(&l.body(), v.p, 1e-9), want);
    }
}

/// Far out, a tolerance below rounding is widened in the same way for a new body and for
/// one with cells.
#[test]
fn points_on_a_face_far_from_the_origin() {
    let f = Frame { o: vec3(3e6, -4e6, 5e6), ..tilted() };
    let warm = block(&f, Vec3::splat(2.0));
    for _ in 0..1000 {
        contains(&warm, f.to_world(Vec3::splat(1.0)), 1e-9);
    }
    for i in 0..100 {
        let p = f.to_world(vec3(0.5 + 0.01 * i as f64, 1.1, 0.0));
        assert_eq!(contains(&warm, p, 1e-12), Side::On(FaceId(0)));
        assert_eq!(contains(&block(&f, Vec3::splat(2.0)), p, 1e-12), Side::On(FaceId(0)));
    }
}

/// Closest points of single edges, with their ends.
#[test]
fn closest_points_of_single_edges() {
    use heartwood::query::nearest_on;
    let mut d = Profile::on(W);
    d.move_to((2.0, 0.0)).arc_to((0.0, 0.0), (0.0, 2.0), Turn::Left).close();
    let cap = extrude(&d.build().unwrap(), Vec3::Z).unwrap();
    let round = |b: &Body, z: f64| {
        let flat = |e: &heartwood::topo::Edge| (e.geom.mid().z - z).abs() < 1e-12;
        let arc = |e: &heartwood::topo::Edge| {
            matches!(e.geom.curve, heartwood::geom::Curve::Circle { .. })
        };
        b.edges().find(|e| flat(e.1) && arc(e.1)).unwrap().0
    };
    let e = round(&cap, 0.0);
    for (p, q, corner) in [
        (vec3(3.0, 4.0, 1.0), vec3(1.2, 1.6, 0.0), false),
        (vec3(5.0, -1.0, 0.0), vec3(2.0, 0.0, 0.0), true),
        (vec3(-1.0, 5.0, 0.0), vec3(0.0, 2.0, 0.0), true),
        // Beyond the centre the nearer end counts.
        (vec3(-1.0, -3.0, 0.0), vec3(2.0, 0.0, 0.0), true),
        (vec3(-3.0, -1.0, 0.0), vec3(0.0, 2.0, 0.0), true),
    ] {
        let c = nearest_on(&cap, e, p);
        assert!(c.p.dist(q) < 1e-12 && (c.dist - p.dist(q)).abs() < 1e-12, "{p:?} {c:?}");
        assert_eq!(matches!(c.on, Entity::Vertex(_)), corner);
    }
}

/// The trees over the faces keep their boxes in single precision, which has steps of 6e-5
/// at this size. A ray that hits a block next to its side may not get lost for that.
#[test]
fn rays_next_to_the_sides_of_large_blocks() {
    let mut r = Rng::new(8);
    for _ in 0..200 {
        let side = 1000.0 + r.unit();
        let mut b = block(&W.at(Vec3::splat(-0.5 * side)), Vec3::splat(side));
        // Together they have enough faces for a tree.
        b.append(&block(&W.at(Vec3::splat(-0.25 * side)), Vec3::splat(1.0)));
        let end = 0.5 * side - 1e-6 - 2e-5 * r.unit();
        let mut rays = Vec::new();
        for _ in 0..6 {
            rays.extend([(-end, 300.0), (end, 300.0), (300.0, -end), (300.0, end)]);
        }
        let rays: Vec<_> = rays.iter().map(|(x, y)| (vec3(*x, *y, -2.0 * side), Vec3::Z)).collect();
        for (o, d) in &rays {
            assert_eq!(ray(&b, *o, *d).len(), 2, "{o:?} {side}");
        }
        assert!(rays_many(&b, &rays).iter().all(|h| h.len() == 2), "{side}");
    }
}

/// A face that grows keeps its number, and the tree still knows its old box. It counts
/// once all the same.
#[test]
fn rays_through_a_face_that_has_grown() {
    let plate = block(&W, vec3(80.0, 80.0, 5.0));
    let pins = (0..64).fold(Body::new(), |mut all, i| {
        let at = vec3(10.0 * (i % 8) as f64 + 5.0, 10.0 * (i / 8) as f64 + 5.0, -1.0);
        all.append(&cylinder(&W.at(at), 3.0, 7.0));
        all
    });
    let drilled = heartwood::boolean::subtract(&plate, &pins).unwrap();
    let more = block(&W.at(vec3(80.0, 0.0, 0.0)), vec3(20.0, 80.0, 5.0));
    let long = heartwood::boolean::union(&drilled, &more).unwrap();
    assert_eq!(long.face_count(), 70);
    for x in [1.0, 41.0, 79.0, 81.0, 99.0] {
        for _ in 0..12 {
            assert_marks(&long, vec3(x, 1.0, -5.0), Vec3::Z, &[(5.0, true), (10.0, false)]);
        }
    }
    assert_marks(&long, vec3(-5.0, 1.0, 2.0), Vec3::X, &[(5.0, true), (105.0, false)]);
}

/// The cells of this body are cubes of 2. A ball of radius 1.2 lies almost in the middle
/// of one, so its surface is in the corners of that cell and nowhere near its sides.
#[test]
fn points_in_a_cell_around_a_ball() {
    for off in [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::X, -Vec3::Y, -Vec3::Z] {
        let o = Vec3::splat(1.0) + off * 0.01;
        let mut all = sphere(&W.at(o), 1.2);
        for i in 0..8 {
            let at = |k: usize| if i >> k & 1 == 1 { 3.9 } else { -3.9 };
            all.append(&sphere(&W.at(vec3(at(0), at(1), at(2))), 0.1));
        }
        assert_eq!((all.bbox().min, all.bbox().max), (Vec3::splat(-4.0), Vec3::splat(4.0)));
        let mut r = Rng::new(31);
        let points: Vec<Point> =
            (0..2000).map(|_| vec3(r.unit(), r.unit(), r.unit()) * 2.0).collect();
        for (p, got) in points.iter().zip(contains_many(&all, &points, 1e-12)) {
            let want = if o.dist(*p) < 1.2 { Side::In } else { Side::Out };
            assert_eq!(got, want, "{p:?}");
        }
    }
}

/// On a cone that falls by 1e-3 over a radius of 1, a place that is 5e-5 inside its rim
/// is only 5e-8 higher. It is on the face all the same.
#[test]
fn a_place_near_the_rim_of_a_flat_cone() {
    let b = cone(&W, 1.0, 0.0, 1e-3);
    let round = b.faces().find(|f| !f.1.surface.is_plane()).unwrap();
    for x in [5e-5, 2e-5, 5e-6] {
        let foot = vec3(1.0 - x, 0.0, 1e-3 * x);
        let c = closest_point(&b, foot + round.1.normal(foot) * 0.1).unwrap();
        assert_eq!(c.on, Entity::Face(round.0), "{x}");
        assert!(c.p.dist(foot) < 1e-10, "{x}: {c:?}");
    }
}
