//! Rays, points, meshes and checks on bodies whose edges are a little off their
//! faces.

#[path = "common/loose.rs"]
mod loose;

use heartwood::audit::{AuditFailure, Rng, audit_body, audit_boolean};
use heartwood::boolean::{Op, boolean, subtract};
use heartwood::mass::mass;
use heartwood::math::{Frame, Point, Vec3, vec::vec3};
use heartwood::mesh::{MeshOptions, mesh};
use heartwood::primitives::{block, block_between};
use heartwood::query::{
    RayHit, Side, closest_point, contains, contains_many, first_hit, ray, rays_many,
};
use heartwood::topo::{Body, CheckError, Face, check};
use loose::*;
use std::collections::HashMap;

const GAPS: [f64; 5] = [5e-7, 5e-6, 5e-5, 5e-4, 5e-3];

fn anywhere(rng: &mut Rng) -> Vec3 {
    loop {
        let mut r = || 2.0 * rng.unit() - 1.0;
        let v = vec3(r(), r(), r());
        if (0.1..1.0).contains(&v.norm()) {
            return v.unit();
        }
    }
}

/// A point within a few gaps of an edge or a vertex.
fn at_an_edge(b: &Body, off: f64, rng: &mut Rng) -> Point {
    let edges: Vec<_> = b.edges().collect();
    let g = &edges[(rng.unit() * edges.len() as f64) as usize].1.geom;
    let k = if rng.unit() < 0.2 { rng.unit().round() } else { rng.unit() };
    g.curve.eval(g.t0 + (g.t1 - g.t0) * k) + anywhere(rng) * (3.0 * off * rng.unit())
}

/// The block has no dents, so a ray goes in once and out once. The gaps along
/// its edges must not let one through on either side.
#[test]
fn no_ray_slips_through_an_edge() {
    let exact = rounded_block();
    for off in GAPS {
        let mut rng = Rng::new(7);
        let part = honest(&shifted(&exact, off, &mut rng));
        let rays: Vec<(Point, Vec3)> = (0..4000)
            .map(|_| {
                let (p, d) = (at_an_edge(&part, off, &mut rng), anywhere(&mut rng));
                (p - d * 100.0, d)
            })
            .collect();
        let many = rays_many(&part, &rays);
        for (i, &(o, d)) in rays.iter().enumerate() {
            let hits = ray(&part, o, d);
            assert_eq!(many.get(i), &hits[..], "gap {off:e}, ray {i}");
            assert_eq!(first_hit(&part, o, d), hits.first().copied(), "gap {off:e}, ray {i}");
            let ways: Vec<bool> = hits.iter().map(|h| h.enters).collect();
            assert!(ways.is_empty() || ways == [true, false], "gap {off:e}, ray {i}: {hits:?}");
            let want = ray(&exact, o, d);
            let long = |h: &[RayHit]| if h.is_empty() { 0.0 } else { h[1].t - h[0].t };
            let differ = (long(&hits) - long(&want)).abs();
            if hits.is_empty() != want.is_empty() {
                // At its outline the block is hit or missed by a hair.
                let (b, h) = if hits.is_empty() { (&exact, &want) } else { (&part, &hits) };
                let deep = closest_point(b, (h[0].p + h[1].p) * 0.5).unwrap().dist;
                assert!(deep < 4.0 * off, "gap {off:e}, ray {i}: {hits:?} {want:?}");
                continue;
            }
            let square = |b: &Body, h: &RayHit| b.face(h.face).normal(h.p).dot(d).abs();
            let least = want.iter().map(|h| square(&exact, h)).fold(1.0, f64::min);
            if least > 0.05 {
                assert!(differ < 10.0 * off / least, "gap {off:e}, ray {i}: {hits:?} {want:?}");
            }
        }
    }
}

/// However it is asked, a point is on one side only.
#[test]
fn a_point_is_on_one_side() {
    let exact = rounded_block();
    for off in GAPS {
        let mut rng = Rng::new(8);
        let part = honest(&shifted(&exact, off, &mut rng));
        let points: Vec<Point> = (0..6000)
            .map(|i| match i % 3 {
                0 => at_an_edge(&part, off, &mut rng),
                1 => at_an_edge(&part, 10.0 * off, &mut rng),
                _ => at_an_edge(&part, 0.1 / 3.0, &mut rng),
            })
            .collect();
        // The first ones are answered with rays, the others with cells.
        let first: Vec<Side> =
            points.iter().map(|&p| contains(&honest(&part), p, 1e-7)).take(300).collect();
        let many = contains_many(&part, &points, 1e-7);
        assert_eq!(first[..], many[..300], "gap {off:e}");
        for (i, &p) in points.iter().enumerate() {
            assert_eq!(contains(&part, p, 1e-7), many[i], "gap {off:e}, point {i}");
            let near = closest_point(&exact, p).unwrap();
            let got = closest_point(&part, p).unwrap();
            assert!((near.dist - got.dist).abs() < 4.0 * off, "gap {off:e}: {near:?} {got:?}");
            if near.dist > 4.0 * off {
                assert_eq!(many[i], contains(&exact, p, 1e-7), "gap {off:e}, point {i}");
            }
            let edge = |b: &Body| {
                let gap = |e: &heartwood::topo::Edge| e.geom.nearest(p).1 - e.geom.gap;
                b.edges().map(|(_, e)| gap(e)).fold(f64::INFINITY, f64::min)
            };
            if edge(&part) < 0.0 {
                assert!(matches!(many[i], Side::On(_)), "gap {off:e}, point {i}: {:?}", many[i]);
            }
        }
    }
}

/// An edge is judged by the gap that it states. A body that is worse than it says
/// does not pass.
#[test]
fn a_body_is_checked_by_its_own_gaps() {
    let exact = rounded_block();
    for off in GAPS {
        let mut rng = Rng::new(9);
        let secret = shifted(&exact, off, &mut rng);
        let part = honest(&secret);
        check(&part, 1e-4 * off).unwrap_or_else(|e| panic!("gap {off:e}: {e}"));
        audit_body(&part).unwrap_or_else(|e| panic!("gap {off:e}: {e}"));
        assert!(matches!(check(&secret, 1e-8), Err(CheckError::EdgeOffFace(..))), "gap {off:e}");
        if off > 1e-4 {
            assert!(matches!(audit_body(&secret), Err(AuditFailure::Open(_))), "gap {off:e}");
        }
        for i in 0..40 {
            let tool = tool(i % 4, &mut rng);
            for op in [Op::Subtract, Op::Union, Op::Intersect] {
                let got = boolean(&part, &tool, op).unwrap();
                check(&got, f64::max(1e-7, 1e-4 * off))
                    .unwrap_or_else(|e| panic!("gap {off:e}, {op:?} {i}: {e}"));
                audit_body(&got).unwrap_or_else(|e| panic!("gap {off:e}, {op:?} {i}: {e}"));
                audit_boolean(&part, &tool, &got, |a, b| op.keeps(a, b), 100, i as u64)
                    .unwrap_or_else(|e| panic!("gap {off:e}, {op:?} {i}: {e}"));
            }
        }
    }
}

/// Every side of a triangle belongs to one other triangle, and the mesh stays
/// with the faces.
#[test]
fn meshes_are_closed_at_loose_edges() {
    let exact = rounded_block();
    for off in GAPS {
        let mut rng = Rng::new(10);
        let part = honest(&shifted(&exact, off, &mut rng));
        for i in 0..60 {
            let tool = if i % 2 == 0 {
                tool(i / 2 % 4, &mut rng)
            } else {
                flush_tool(i / 2 % 3, &mut rng)
            };
            let op = [Op::Subtract, Op::Union, Op::Intersect][i / 8 % 3];
            let Ok(body) = boolean(&part, &tool, op) else { continue };
            for chord in [0.1, 0.01, 1e-3] {
                let m = mesh(&body, &MeshOptions { chord, ..MeshOptions::default() });
                assert!(m.is_closed(), "gap {off:e}, {op:?} {i}, chord {chord}");
                if chord < 0.5 * off {
                    // Finer than the edges can tell. Faces may overlap a little.
                    continue;
                }
                assert!(m.bad_faces.is_empty(), "gap {off:e}, {op:?} {i}: {:?}", m.bad_faces);
                let mut sides = HashMap::new();
                for t in &m.triangles {
                    for k in 0..3 {
                        *sides.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
                    }
                }
                let closed =
                    sides.iter().all(|(&(a, b), &n)| n == 1 && sides.contains_key(&(b, a)));
                assert!(closed, "gap {off:e}, {op:?} {i}, chord {chord}: a side is open");
                let at = |k: u32| {
                    let [x, y, z] = m.positions[k as usize];
                    vec3(x, y, z)
                };
                let cone = |t: &[u32; 3]| at(t[0]).dot(at(t[1]).cross(at(t[2]))) / 6.0;
                let volume: f64 = m.triangles.iter().map(cone).sum();
                let whole = mass(&body);
                let room = 1.5 * (chord + 2.0 * off) * whole.area;
                assert!(
                    (volume - whole.volume).abs() < room,
                    "gap {off:e}, {op:?} {i}, chord {chord}: {volume} for {}",
                    whole.volume
                );
                for (t, &f) in m.triangles.iter().zip(&m.face_of_triangle) {
                    let mid = (at(t[0]) + at(t[1]) + at(t[2])) * (1.0 / 3.0);
                    let d = body.face(f).surface.dist(mid).abs();
                    assert!(
                        d < 1.05 * chord + 1.8 * body.gap(),
                        "gap {off:e}, {op:?} {i}, chord {chord}: {d}"
                    );
                }
            }
        }
    }
}

/// A face with many edges is asked with a search tree after a while. The answers
/// stay the same in line with corners whose edges do not quite meet.
#[test]
fn a_large_face_knows_its_loose_corners() {
    let (off, mut asked) = (2e-3, 0);
    let plate = block_between(vec3(0.0, 0.0, 0.0), vec3(60.0, 30.0, 10.0));
    for seed in 0..8 {
        let mut rng = Rng::new(seed);
        let (mut part, mut twin) = (honest(&shifted(&plate, off, &mut rng)), plate.clone());
        for i in 0..24 {
            // Each takes a leaning shaving off the rim, at a few degrees to it. That is
            // where a small gap moves a corner far.
            let far = i % 2 == 1;
            let o = vec3(4.0 + 2.2 * i as f64, if far { 30.0 } else { 0.0 }, 10.0);
            let n = vec3(0.05, if far { 0.7 } else { -0.7 }, 0.7).unit();
            let f = Frame::from_zx(o, n, Vec3::X);
            let f = f.at(o - f.x * 1.8 - f.y * 1.5);
            let slot = block(&f, vec3(2.0, 3.0, 2.0));
            (part, twin) = (subtract(&part, &slot).unwrap(), subtract(&twin, &slot).unwrap());
        }
        let top = |b: &Body| {
            let up = |f: &Face| f.normal(vec3(30.0, 20.0, 10.0)).z > 0.9;
            b.faces().filter(|(_, f)| up(f)).max_by_key(|(_, f)| f.fins().count()).unwrap().0
        };
        let (f, g) = (top(&part), top(&twin));
        assert!(part.face(f).fins().count() >= 24);
        let frame = part.face(f).surface.frame();
        let ends: Vec<_> = part.face(f).fins().map(|x| part.edge(x.edge).geom.start()).collect();
        for _ in 0..4000 {
            let c = ends[(rng.unit() * ends.len() as f64) as usize];
            // The offsets of the corners are of any size up to the gap.
            let aside =
                off * 0.1f64.powf(4.0 * rng.unit()) * if rng.unit() < 0.5 { 1.0 } else { -1.0 };
            let along = frame.x * aside + frame.y * (60.0 * (rng.unit() - 0.5));
            let p = part.face(f).surface.closest(c + along);
            if twin.face(g).fins().all(|x| twin.edge(x.edge).geom.nearest(p).1 > 10.0 * off) {
                let want = twin.chart(g).locate(twin.face(g).surface.closest(p), 1e-7);
                assert_eq!(part.chart(f).locate(p, 1e-7), want, "{p:?}");
                asked += 1;
            }
        }
    }
    assert!(asked > 16000);
}

/// The search tree of a new body is made by whoever needs it first. Searches that
/// run at that moment still find every face.
#[test]
fn searches_side_by_side_find_every_face() {
    let exact = rounded_block();
    for seed in 0..300 {
        let mut rng = Rng::new(seed);
        let part = honest(&shifted(&exact, 5e-4, &mut rng));
        let rays: Vec<(Point, Vec3)> = (0..4096)
            .map(|_| {
                let (p, d) = (at_an_edge(&part, 5e-4, &mut rng), anywhere(&mut rng));
                (p - d * 100.0, d)
            })
            .collect();
        let hit = |i: usize| !rays_many(&part, &rays[i..i + 1]).get(0).is_empty();
        let many = rays_many(&part, &rays);
        // A block of rays that missed faces misses all of them.
        for i in (0..rays.len()).step_by(512) {
            let count = (i..i + 512).filter(|&k| !many.get(k).is_empty()).count();
            assert!(count > 100, "body {seed}, block {i}: {count}, {}", hit(i));
        }
    }
}
