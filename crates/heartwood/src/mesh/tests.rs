use super::height::search;
use super::*;
use crate::geom::Curve;
use crate::intersect::{SurfacePair, intersect_surfaces};
use crate::math::vec::{vec2, vec3};
use crate::math::{Aabb, Frame, Point, Transform};
use crate::primitives::*;
use crate::topo::{EdgeGeom, Face, Fin, VertId};
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

fn fin(edge: EdgeId, fwd: bool) -> Fin {
    Fin { edge, fwd }
}

fn opt(chord: f64) -> MeshOptions {
    MeshOptions { chord, angle: 0.6 }
}

fn tilted() -> Frame {
    Frame::from_zx(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.2, 1.0), Vec3::X)
}

/// Everything that must hold for the mesh of any face or body. Returns the
/// mesh and the number of edges on its open boundary.
fn verified(b: &Body, chord: f64) -> (Mesh, usize) {
    let m = mesh_serial(b, &opt(chord));
    assert_eq!(m.bad_faces, vec![], "bad faces");
    assert_eq!(m, mesh(b, &opt(chord)), "threads change the result");
    let mut again = mesh_serial(&torus(&Frame::WORLD, 3.0, 1.0), &opt(0.1));
    mesh_into(b, &opt(chord), &mut again);
    assert_eq!(m, again, "old contents change the result");
    assert!(m.deviation <= chord * (1.0 + 1e-9), "{} for {chord}", m.deviation);
    assert_eq!(m.triangles.len(), m.face_of_triangle.len());
    assert_eq!(m.triangles.len(), m.triangle_normals.len());
    let mut edges: BTreeMap<(u32, u32), i32> = BTreeMap::new();
    for (i, t) in m.triangles.iter().enumerate() {
        let f = b.face(m.face_of_triangle[i]);
        let c = m.corners(i);
        for k in 0..3 {
            *edges.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
            *edges.entry((t[(k + 1) % 3], t[k])).or_insert(0) -= 1;
            let n = m.normals[m.triangle_normals[i][k] as usize].map(|x| x as f64);
            let n = vec3(n[0], n[1], n[2]);
            if f.surface.apex().is_none_or(|a| a.dist(c[k]) > 1e-6) {
                assert!(
                    (n - f.normal(c[k])).norm() < 1e-6,
                    "normal of {:?}",
                    f.surface
                );
            }
        }
        let mean = (c[0] + c[1] + c[2]) / 3.0;
        let d = search(c, 0.9 * m.deviation, |p| f.surface.dist(p).abs());
        assert!(d <= m.deviation * (1.0 + 1e-9) + 1e-12, "{d} off {:?}", f.surface);
        let n = (c[1] - c[0]).cross(c[2] - c[0]);
        let long = (0..3)
            .map(|k| c[k].dist(c[(k + 1) % 3]))
            .fold(0.0, f64::max);
        if n.norm() > 1e-9 * long * long {
            assert!(
                n.dot(f.normal(mean)) > 0.0,
                "flipped triangle on {:?}: {c:?}",
                f.surface
            );
        }
    }
    let open = edges
        .values()
        .map(|n| n.unsigned_abs() as usize)
        .sum::<usize>()
        / 2;
    // The open boundary passes through each of its points once.
    let mut ends: Vec<u32> = edges.iter().filter(|e| *e.1 > 0).map(|e| e.0.0).collect();
    ends.dedup();
    assert_eq!(ends.len(), open);
    assert_eq!(m.is_closed(), open == 0);
    (m, open)
}

/// Checks a closed body, and that its volume error falls with the chord.
fn solid(b: &Body, volume: f64, chord: f64) {
    let mut last = f64::INFINITY;
    for k in 0..3 {
        let h = chord / 4f64.powi(k);
        let (m, open) = verified(b, h);
        assert_eq!(open, 0, "not closed");
        let err = (m.volume() - volume).abs() / volume;
        let bound = 3.0 * h * m.area() / volume;
        assert!(
            err <= bound + 1e-9,
            "volume {} instead of {volume} at {h}",
            m.volume()
        );
        // Four times the chord height is twice the step.
        assert!(err <= last * 0.45 + 1e-9, "{err} after {last}");
        last = err;
    }
}

fn plate(n: usize, r: f64) -> (Body, f64) {
    let s = 10.0 * n as f64;
    let mut b = Body::new();
    let v: Vec<_> = (0..8)
        .map(|i| {
            let on = |bit: usize, x: f64| if i & bit != 0 { x } else { 0.0 };
            b.add_vertex(vec3(on(1, s), on(2, s), on(4, 5.0)))
        })
        .collect();
    let mut e = BTreeMap::new();
    for i in 0..8usize {
        for bit in [1, 2, 4] {
            if i & bit == 0 {
                e.insert((i, i | bit), b.add_line(v[i], v[i | bit]));
            }
        }
    }
    let quad = |q: [usize; 4]| -> Vec<Fin> {
        (0..4)
            .map(|i| {
                let (a, c) = (q[i], q[(i + 1) % 4]);
                if a < c {
                    fin(e[&(a, c)], true)
                } else {
                    fin(e[&(c, a)], false)
                }
            })
            .collect()
    };
    let mut bottom = vec![quad([0, 2, 3, 1])];
    let mut top = vec![quad([4, 5, 7, 6])];
    for i in 0..n * n {
        let c = vec3(
            5.0 + 10.0 * (i % n) as f64,
            5.0 + 10.0 * (i / n) as f64,
            0.0,
        );
        let f = Frame::WORLD.at(c);
        let mut ring = |z: f64| {
            let g = EdgeGeom::new(Curve::circle(f.at(c + Vec3::Z * z), r), 0.0, TAU);
            b.add_edge(Arc::new(g), [VertId::NONE; 2])
        };
        let (lo, hi) = (ring(0.0), ring(5.0));
        bottom.push(vec![fin(lo, true)]);
        top.push(vec![fin(hi, false)]);
        b.add_face(Face::new(
            Surface::Cylinder { f, r },
            false,
            [vec![fin(lo, false)], vec![fin(hi, true)]],
        ));
    }
    let up = Frame::WORLD.at(vec3(0.0, 0.0, 5.0));
    b.add_face(Face::new(
        Surface::Plane(Frame::WORLD.flipped()),
        true,
        bottom,
    ));
    b.add_face(Face::new(Surface::Plane(up), true, top));
    for (q, nrm) in [
        ([0, 1, 5, 4], -Vec3::Y),
        ([2, 6, 7, 3], Vec3::Y),
        ([0, 4, 6, 2], -Vec3::X),
        ([1, 3, 7, 5], Vec3::X),
    ] {
        let o = b.vertex(v[q[0]]).p;
        b.add_face(Face::new(Surface::plane(o, nrm), true, [quad(q)]));
    }
    (b, s * s * 5.0 - (n * n) as f64 * PI * r * r * 5.0)
}

#[test]
fn primitives_are_closed_and_converge() {
    let f = tilted();
    let l = [
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 1.0),
        (1.0, 1.0),
        (1.0, 3.0),
        (0.0, 3.0),
    ];
    let bodies = [
        (block(&f, vec3(1.0, 2.0, 3.0)), 6.0),
        (cylinder(&f, 2.0, 5.0), 20.0 * PI),
        (cone(&f, 3.0, 1.0, 4.0), PI * 4.0 * 13.0 / 3.0),
        (cone(&f, 3.0, 0.0, 4.0), 12.0 * PI),
        (cone(&f, 0.0, 2.0, 4.0), PI * 16.0 / 3.0),
        (sphere(&f, 2.0), PI * 32.0 / 3.0),
        (torus(&f, 4.0, 1.0), 8.0 * PI * PI),
        (prism(&f, &l.map(|p| vec2(p.0, p.1)), 2.0), 12.0),
    ];
    let k: f64 = 2.5;
    let t = Transform::mirror(vec3(1.0, 0.0, 0.0), vec3(1.0, 2.0, 0.3))
        .after(&Transform::rotate(Vec3::ZERO, vec3(1.0, 1.0, 0.0), 1.1))
        .after(&Transform::scale(Vec3::ZERO, k));
    for (b, v) in bodies {
        solid(&b, v, 0.05);
        solid(&b.transformed(&t), v * k.powi(3), 0.05 * k);
        // A chord larger than the body still gives a solid.
        let (m, open) = verified(&b, 100.0);
        assert!(open == 0 && m.volume() > 0.2 * v);
    }
}

#[test]
fn a_plate_with_many_round_holes() {
    let (b, v) = plate(5, 3.0);
    solid(&b, v, 0.05);
    let (b, v) = plate(32, 2.5);
    let m = mesh(&b, &opt(0.05));
    assert!(m.bad_faces.is_empty() && m.is_closed());
    assert!((m.volume() - v).abs() < 0.02 * v);
}

fn add(b: &mut Body, c: Curve, t0: f64, t1: f64, v: [VertId; 2]) -> EdgeId {
    b.add_edge(Arc::new(EdgeGeom::new(c, t0, t1)), v)
}
fn ring(b: &mut Body, c: Curve) -> EdgeId {
    let t = c.period().unwrap();
    add(b, c, 0.0, t, [VertId::NONE; 2])
}

/// The closed curves in which two surfaces meet.
fn meet(a: &Surface, b: &Surface) -> Vec<Curve> {
    let region = Aabb {
        min: Vec3::splat(-30.0),
        max: Vec3::splat(30.0),
    };
    match intersect_surfaces(a, b, &region, 1e-7) {
        SurfacePair::Meets { curves, .. } => {
            assert!(curves.iter().all(|c| c.closed));
            curves.into_iter().map(|c| c.curve).collect()
        }
        _ => panic!("the surfaces coincide"),
    }
}

#[test]
fn a_cylinder_and_a_cone_cut_by_oblique_planes() {
    for slope in [0.3, 1.7] {
        let f = Frame::WORLD;
        let o = vec3(0.0, 0.0, 5.0);
        let up = vec3(0.0, slope, 1.0).unit();
        let (r, k) = (2.0, 1.0 / up.z);
        let mut b = Body::new();
        let lo = ring(&mut b, Curve::circle(f, r));
        let g = Frame::from_zx(o, up, up.cross(Vec3::X));
        let hi = ring(
            &mut b,
            Curve::Ellipse {
                f: g,
                a: r * k,
                b: r,
            },
        );
        b.add_face(Face::new(
            Surface::Cylinder { f, r },
            true,
            [vec![fin(lo, true)], vec![fin(hi, false)]],
        ));
        b.add_face(Face::new(
            Surface::Plane(f.flipped()),
            true,
            [vec![fin(lo, false)]],
        ));
        b.add_face(Face::new(Surface::Plane(g), true, [vec![fin(hi, true)]]));
        solid(&b, PI * r * r * 5.0, 0.02);
    }
    // The tip of a cone below an oblique plane.
    let s = Surface::cone(Frame::WORLD, 1.0, 0.5);
    let g = Frame::from_z(vec3(0.0, 0.0, 3.0), vec3(0.4, 0.1, 1.0));
    let curve = meet(&s, &Surface::Plane(g)).remove(0);
    let along = curve.plane().unwrap().1.dot(g.z) > 0.0;
    let mut b = Body::new();
    let e = ring(&mut b, curve.clone());
    b.add_face(Face::new(s.clone(), true, [vec![fin(e, !along)]]));
    b.add_face(Face::new(Surface::Plane(g), true, [vec![fin(e, along)]]));
    let Curve::Ellipse { a, b: c, .. } = curve else {
        panic!("{curve:?}")
    };
    let height = (g.o - s.apex().unwrap()).dot(g.z);
    solid(&b, PI * a * c * height / 3.0, 0.02);
}

#[test]
fn a_sphere_octant_and_a_torus_elbow() {
    let r = 3.0;
    for f in [Frame::WORLD, tilted()] {
        let mut b = Body::new();
        let ax = [f.x, f.y, f.z];
        let v = ax.map(|a| b.add_vertex(f.o + a * r));
        let o = b.add_vertex(f.o);
        let arcs: Vec<_> = (0..3)
            .map(|i| {
                let j = (i + 1) % 3;
                let c = Frame {
                    o: f.o,
                    x: ax[i],
                    y: ax[j],
                    z: ax[i].cross(ax[j]),
                };
                add(&mut b, Curve::circle(c, r), 0.0, FRAC_PI_2, [v[i], v[j]])
            })
            .collect();
        let spokes = v.map(|v| b.add_line(o, v));
        b.add_face(Face::new(
            Surface::Sphere { f, r },
            true,
            [arcs.iter().map(|&e| fin(e, true)).collect::<Vec<_>>()],
        ));
        for i in 0..3 {
            let j = (i + 1) % 3;
            let s = Surface::plane(f.o, -ax[i].cross(ax[j]));
            let l = vec![
                fin(spokes[j], true),
                fin(arcs[i], false),
                fin(spokes[i], false),
            ];
            b.add_face(Face::new(s, true, [l]));
        }
        solid(&b, PI * r * r * r / 6.0, 0.03);
    }
    for (span, sense) in [(FRAC_PI_2, true), (0.01, true), (5.5, true)] {
        let f = tilted();
        let mut b = Body::new();
        let mut tube = |u: f64| {
            let (s, c) = sin_cos(u);
            let e = f.x * c + f.y * s;
            let g = Frame {
                o: f.o + e * 5.0,
                x: e,
                y: f.z,
                z: e.cross(f.z),
            };
            (ring(&mut b, Curve::circle(g, 1.0)), g)
        };
        let ((e0, g0), (e1, g1)) = (tube(0.3), tube(0.3 + span));
        let t = Surface::Torus {
            f,
            major: 5.0,
            minor: 1.0,
        };
        b.add_face(Face::new(
            t,
            sense,
            [vec![fin(e0, false)], vec![fin(e1, true)]],
        ));
        b.add_face(Face::new(Surface::Plane(g0), true, [vec![fin(e0, true)]]));
        b.add_face(Face::new(
            Surface::Plane(g1.flipped()),
            true,
            [vec![fin(e1, false)]],
        ));
        solid(&b, PI * 5.0 * span, 0.03);
    }
}

#[test]
fn crossed_cylinders_with_exact_intersection_curves() {
    let (r, q, h) = (2.0, 1.0, 4.0);
    let side = Surface::Cylinder { f: Frame::WORLD, r };
    let drill = Surface::Cylinder {
        f: Frame::from_z(Vec3::ZERO, Vec3::X),
        r: q,
    };
    let mut b = Body::new();
    let level = |z: f64| Frame::WORLD.at(vec3(0.0, 0.0, z));
    let (lo, hi) = (
        ring(&mut b, Curve::circle(level(-h), r)),
        ring(&mut b, Curve::circle(level(h), r)),
    );
    let mut outer = vec![vec![fin(lo, true)], vec![fin(hi, false)]];
    let mut inner = Vec::new();
    for c in meet(&side, &drill) {
        // The hole is to the right of its boundary, seen from outside.
        let (p, d) = c.d1(0.0);
        let into = side.normal(p).cross(d);
        let fwd = drill.normal(p).dot(into) > 0.0;
        let e = ring(&mut b, c);
        outer.push(vec![fin(e, fwd)]);
        inner.push(vec![fin(e, !fwd)]);
    }
    assert_eq!(inner.len(), 2);
    b.add_face(Face::new(side, true, outer));
    b.add_face(Face::new(drill, false, inner));
    b.add_face(Face::new(
        Surface::Plane(level(-h).flipped()),
        true,
        [vec![fin(lo, false)]],
    ));
    b.add_face(Face::new(
        Surface::Plane(level(h)),
        true,
        [vec![fin(hi, true)]],
    ));
    // Common volume of the two cylinders, with y = q sin a.
    let n = 4000;
    let common: f64 = (0..n)
        .map(|i| {
            let (s, c) = sin_cos(-FRAC_PI_2 + PI * (i as f64 + 0.5) / n as f64);
            4.0 * (r * r - q * q * s * s).sqrt() * q * c * q * c * PI / n as f64
        })
        .sum();
    solid(&b, PI * r * r * 2.0 * h - common, 0.02);
}

#[test]
fn a_torus_cut_in_two_by_a_plane() {
    // Planes that cut off a cap, cut a slot through the hole, or slice level.
    let f = tilted();
    let t = Surface::Torus {
        f,
        major: 4.0,
        minor: 1.0,
    };
    for (o, n) in [
        (f.x * 4.4, f.x),
        (f.x * 4.4, f.x + f.z * 0.3),
        (f.x * 1.1, f.x),
        (f.z * 0.4, f.z),
        (Vec3::ZERO, f.x + f.y * 0.4),
        (Vec3::ZERO, f.z + f.x * 0.1),
    ] {
        let p = Surface::plane(f.o + o, n);
        let mut volume = 0.0;
        for keep in [false, true] {
            // The part of the torus on the side of the normal, or the rest.
            let mut b = Body::new();
            let (mut on_torus, mut on_plane) = (Vec::new(), Vec::new());
            for c in meet(&t, &p) {
                let (x, d) = c.d1(0.1);
                let into = t.normal(x).cross(d);
                let fwd = (into.dot(p.normal(x)) > 0.0) == keep;
                let e = ring(&mut b, c);
                on_torus.push(vec![fin(e, fwd)]);
                on_plane.push(vec![fin(e, !fwd)]);
            }
            b.add_face(Face::new(t.clone(), true, on_torus));
            b.add_face(Face::new(p.clone(), !keep, on_plane));
            let (m, open) = verified(&b, 0.004);
            assert_eq!(open, 0);
            assert!(m.volume() > 0.0);
            volume += m.volume();
        }
        let whole = 8.0 * PI * PI;
        assert!((volume - whole).abs() < 0.01 * whole, "{volume} of {whole}");
    }
}

#[test]
fn cone_wedges_with_the_apex_on_the_boundary() {
    for span in [0.7, PI, 4.4, 6.1] {
        let (r, h) = (2.0, 3.0);
        let mut b = Body::new();
        let s = Surface::cone(Frame::WORLD, r, -crate::math::atan2(r, h));
        let (sn, cs) = sin_cos(span);
        let dir = [Vec3::X, vec3(cs, sn, 0.0)];
        let v = dir.map(|d| b.add_vertex(d * r));
        let (tip, o) = (b.add_vertex(Vec3::Z * h), b.add_vertex(Vec3::ZERO));
        let arc = add(&mut b, Curve::circle(Frame::WORLD, r), 0.0, span, v);
        let rule = v.map(|v| b.add_line(v, tip));
        let foot = v.map(|v| b.add_line(o, v));
        let axis = b.add_line(o, tip);
        b.add_face(Face::new(
            s,
            true,
            [vec![
                fin(arc, true),
                fin(rule[1], true),
                fin(rule[0], false),
            ]],
        ));
        let base = vec![fin(foot[1], true), fin(arc, false), fin(foot[0], false)];
        b.add_face(Face::new(
            Surface::Plane(Frame::WORLD.flipped()),
            true,
            [base],
        ));
        for (i, up) in [(0, false), (1, true)] {
            let n = Vec3::Z.cross(dir[i]) * if up { 1.0 } else { -1.0 };
            let mut l = vec![fin(foot[i], true), fin(rule[i], true), fin(axis, false)];
            if up {
                l = vec![fin(axis, true), fin(rule[i], false), fin(foot[i], false)];
            }
            b.add_face(Face::new(Surface::plane(Vec3::ZERO, n), true, [l]));
        }
        solid(&b, r * r * h * span / 6.0, 0.02);
    }
}

/// A loop around a rectangle of surface parameters, with the inside to the
/// left when seen along the natural normal.
fn patch(b: &mut Body, s: &Surface, u: [f64; 2], v: [f64; 2]) -> Vec<Fin> {
    let f = s.frame();
    let c = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(i, j)| b.add_vertex(s.eval(vec2(u[i], v[j]))));
    let mut around = |v: f64, ends: [VertId; 2]| {
        let p = s.eval(vec2(0.0, v)) - f.o;
        let (r, z) = (p.dot(f.x), p.dot(f.z));
        add(b, Curve::circle(f.at(f.o + f.z * z), r), u[0], u[1], ends)
    };
    let (e0, e2) = (around(v[0], [c[0], c[1]]), around(v[1], [c[3], c[2]]));
    let mut along = |u: f64, ends: [VertId; 2]| {
        let (sn, cs) = sin_cos(u);
        let e = f.x * cs + f.y * sn;
        let g = Frame {
            o: f.o,
            x: e,
            y: f.z,
            z: e.cross(f.z),
        };
        match s {
            Surface::Sphere { r, .. } => add(b, Curve::circle(g, *r), v[0], v[1], ends),
            Surface::Torus { major, minor, .. } => add(
                b,
                Curve::circle(g.at(f.o + e * *major), *minor),
                v[0],
                v[1],
                ends,
            ),
            _ => b.add_line(ends[0], ends[1]),
        }
    };
    let (e1, e3) = (along(u[1], [c[1], c[2]]), along(u[0], [c[0], c[3]]));
    vec![fin(e0, true), fin(e1, true), fin(e2, false), fin(e3, false)]
}

fn reversed(l: Vec<Fin>) -> Vec<Fin> {
    l.into_iter().rev().map(|x| fin(x.edge, !x.fwd)).collect()
}

fn patch_area(s: &Surface, u: [f64; 2], v: [f64; 2]) -> f64 {
    let (du, dv) = (u[1] - u[0], v[1] - v[0]);
    let ds = sin_cos(v[1]).0 - sin_cos(v[0]).0;
    match s {
        Surface::Cylinder { r, .. } => r * du * dv,
        Surface::Cone { r, sin, .. } => du * dv * (r + sin * 0.5 * (v[0] + v[1])),
        Surface::Sphere { r, .. } => r * r * du * ds,
        Surface::Torus { major, minor, .. } => minor * du * (major * dv + minor * ds),
        _ => unreachable!(),
    }
}

/// Length of the open boundary of a mesh.
fn rim(m: &Mesh) -> f64 {
    let mut edges: BTreeMap<(u32, u32), f64> = BTreeMap::new();
    for (i, t) in m.triangles.iter().enumerate() {
        let c = m.corners(i);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if edges.remove(&(b, a)).is_none() {
                edges.insert((a, b), c[k].dist(c[(k + 1) % 3]));
            }
        }
    }
    edges.values().sum()
}

#[test]
fn windows_in_every_curved_surface() {
    // FUZZ and SEED in the environment give longer runs than the default.
    let env = |name: &str, or: u64| std::env::var(name).map_or(or, |n| n.parse().unwrap());
    windows(env("SEED", 77), env("FUZZ", 36) as usize, 0..4);
}

#[test]
fn windows_that_were_further_off_than_the_chord() {
    // Triangles inside a torus were judged by four points each, and one of
    // these was 1.02 times the chord height away.
    windows(1051, 144, 3..4);
    // Strips on a cylinder that are narrower than the chord height.
    windows(1083, 144, 0..1);
}

/// Checks faces with random rectangular windows, on some of the surfaces.
fn windows(mut seed: u64, cases: usize, surfaces_to_check: std::ops::Range<usize>) {
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let f = tilted();
    let surfaces = [
        Surface::Cylinder { f, r: 2.0 },
        Surface::cone(f, 2.0, 0.4),
        Surface::Sphere { f, r: 2.0 },
        Surface::Torus {
            f,
            major: 4.0,
            minor: 1.2,
        },
    ];
    for (k, s) in surfaces.iter().enumerate() {
        for case in 0..cases {
            let mut b = Body::new();
            // The rectangle that is cut into cells, one window in each.
            let torus = k == 3;
            let whole = case % 3 == 0;
            let high = if torus { 5.0 } else { 1.1 };
            let u0 = noise() * TAU;
            let u = [u0, u0 + if whole { TAU } else { 0.3 + 5.4 * noise() }];
            let v = [
                -high * (0.2 + 0.8 * noise()) * 0.5,
                high * (0.2 + 0.8 * noise()) * 0.5,
            ];
            let mut loops = Vec::new();
            let mut area = patch_area(s, u, v);
            if whole {
                for (v, fwd) in [(v[0], true), (v[1], false)] {
                    let p = s.eval(vec2(0.0, v)) - f.o;
                    let c = Curve::circle(f.at(f.o + f.z * p.dot(f.z)), p.dot(f.x));
                    loops.push(vec![fin(ring(&mut b, c), fwd)]);
                }
            } else {
                loops.push(patch(&mut b, s, u, v));
            }
            let (n, m) = (1 + (noise() * 4.0) as usize, 1 + (noise() * 3.0) as usize);
            for i in 0..n * m {
                if noise() < 0.3 {
                    continue;
                }
                let mut span = |r: [f64; 2], i: usize, n: usize| {
                    let w = (r[1] - r[0]) / n as f64;
                    let a = r[0] + w * i as f64;
                    [
                        a + w * (0.05 + 0.4 * noise()),
                        a + w * (0.55 + 0.4 * noise()),
                    ]
                };
                let (wu, wv) = (span(u, i % n, n), span(v, i / n, m));
                area -= patch_area(s, wu, wv);
                loops.push(reversed(patch(&mut b, s, wu, wv)));
            }
            let sense = case % 2 == 0;
            if !sense {
                loops = loops.into_iter().map(reversed).collect();
            }
            // On a closed surface the outside of the boundary is a face too.
            let inverse = case % 4 == 1 && k >= 2;
            if inverse {
                loops = loops.into_iter().map(reversed).collect();
                if loops.len() > 1 {
                    continue;
                }
                area = match s {
                    Surface::Sphere { r, .. } => 4.0 * PI * r * r,
                    _ => 4.0 * PI * PI * 4.0 * 1.2,
                } - area;
            }
            if !surfaces_to_check.contains(&k) {
                continue;
            }
            b.add_face(Face::new(s.clone(), sense, loops));
            let chord = [0.05, 0.01, 0.002][case % 3];
            let (m, _) = verified(&b, chord);
            // The straight edges cut off slivers of the face that are as wide as
            // the chord height, and are two thirds of that on average. The rest
            // is flatter than the surface. With radii of at least one that takes
            // less than the chord height away from every unit of area.
            let most = chord * (0.67 * rim(&m) + area);
            let err = (m.area() - area).abs();
            assert!(
                err < most,
                "{s:?} case {case}: area {} not {area}, more than {most} off",
                m.area()
            );
        }
    }
}

#[test]
fn a_ball_with_flats_and_a_drilled_cone() {
    let r = 2.0;
    let f = tilted();
    let s = Surface::Sphere { f, r };
    for h in [1.2, 1.45, 1.9] {
        let mut b = Body::new();
        let mut on_ball = Vec::new();
        let q = (r * r - h * h).sqrt();
        for z in [f.x, f.y, f.z, -f.x, -f.y, -f.z] {
            // Flats further out than the diagonal of a cube face do not meet.
            if h < 1.42 && z.dot(f.x).abs() < 0.5 {
                continue;
            }
            let g = Frame::from_z(f.o + z * h, z);
            let e = ring(&mut b, Curve::circle(g, q));
            on_ball.push(vec![fin(e, false)]);
            b.add_face(Face::new(Surface::Plane(g), true, [vec![fin(e, true)]]));
        }
        let n = on_ball.len() as f64;
        b.add_face(Face::new(s.clone(), true, on_ball));
        let cap = PI * (r - h) * (r - h) * (2.0 * r + h) / 3.0;
        solid(&b, 4.0 / 3.0 * PI * r * r * r - n * cap, 0.03);
    }
    // A cone with its apex and a hole across the axis below it.
    let s = Surface::cone(Frame::WORLD, 3.0, -0.5);
    let drill = Surface::Cylinder {
        f: Frame::from_z(vec3(0.0, 0.0, 1.5), Vec3::X),
        r: 0.7,
    };
    let mut b = Body::new();
    let base = ring(&mut b, Curve::circle(Frame::WORLD, 3.0));
    let (mut outer, mut inner) = (vec![vec![fin(base, true)]], Vec::new());
    for c in meet(&s, &drill) {
        let (p, d) = c.d1(0.0);
        let fwd = drill.normal(p).dot(s.normal(p).cross(d)) > 0.0;
        let e = ring(&mut b, c);
        outer.push(vec![fin(e, fwd)]);
        inner.push(vec![fin(e, !fwd)]);
    }
    assert_eq!(inner.len(), 2);
    b.add_face(Face::new(s, true, outer));
    b.add_face(Face::new(drill, false, inner));
    b.add_face(Face::new(
        Surface::Plane(Frame::WORLD.flipped()),
        true,
        [vec![fin(base, false)]],
    ));
    let fine = mesh(&b, &opt(0.0002)).volume();
    solid(&b, fine, 0.03);
}

#[test]
fn a_wall_thinner_than_the_chord_is_sampled_more_finely() {
    let (r, q, h) = (5.0, 4.996, 2.0);
    let mut b = Body::new();
    let turned = Frame::from_zx(Vec3::ZERO, Vec3::Z, vec3(1.0, 0.13, 0.0));
    let mut pair = |r: f64, f: Frame| {
        (
            ring(&mut b, Curve::circle(f, r)),
            ring(&mut b, Curve::circle(f.at(Vec3::Z * h), r)),
        )
    };
    let ((a0, a1), (b0, b1)) = (pair(r, Frame::WORLD), pair(q, turned));
    let f = Frame::WORLD;
    b.add_face(Face::new(
        Surface::Cylinder { f, r },
        true,
        [vec![fin(a0, true)], vec![fin(a1, false)]],
    ));
    b.add_face(Face::new(
        Surface::Cylinder { f, r: q },
        false,
        [vec![fin(b0, false)], vec![fin(b1, true)]],
    ));
    b.add_face(Face::new(
        Surface::Plane(f.flipped()),
        true,
        [vec![fin(a0, false)], vec![fin(b0, true)]],
    ));
    b.add_face(Face::new(
        Surface::Plane(f.at(Vec3::Z * h)),
        true,
        [vec![fin(a1, true)], vec![fin(b1, false)]],
    ));
    let (m, open) = verified(&b, 0.05);
    assert_eq!(open, 0);
    let v = PI * (r * r - q * q) * h;
    assert!((m.volume() - v).abs() < 0.2 * v);
}

#[test]
fn a_face_that_crosses_itself_is_reported_and_the_mesh_stays_closed() {
    // A hole that sticks out of the plate it is in.
    let mut b = block(&Frame::WORLD, vec3(4.0, 4.0, 1.0));
    let c = Frame::WORLD.at(vec3(4.0, 2.0, 0.0));
    let (lo, hi) = (
        ring(&mut b, Curve::circle(c, 1.0)),
        ring(&mut b, Curve::circle(c.at(vec3(4.0, 2.0, 1.0)), 1.0)),
    );
    let find = |b: &Body, z: f64| {
        b.faces()
            .find(|(_, f)| f.normal(Vec3::ZERO).z == z)
            .unwrap()
            .0
    };
    for (z, e, fwd) in [(-1.0, lo, true), (1.0, hi, false)] {
        let id = find(&b, z);
        let f = b.remove_face(id).unwrap();
        let mut loops: Vec<Vec<Fin>> = f.loops.iter().map(|l| l.to_vec()).collect();
        loops.push(vec![fin(e, fwd)]);
        b.add_face(Face::new(f.surface.clone(), true, loops));
    }
    let wall = Surface::Cylinder { f: c, r: 1.0 };
    b.add_face(Face::new(
        wall,
        false,
        [vec![fin(lo, false)], vec![fin(hi, true)]],
    ));
    let m = mesh(&b, &opt(0.01));
    assert_eq!(m.bad_faces.len(), 2);
    assert!(m.is_closed());
    assert!((m.volume() - (16.0 - PI)).abs() < 0.1);
}

/// A cut from the outline of a face to a hole ends at the closest corner of each. The
/// step there comes from the boundary and can be longer than the others.
#[test]
fn cuts_to_a_hole_are_as_close_to_the_surface_as_all_edges() {
    let ring = torus(&Frame::from_zx(vec3(-0.2, 1.0, -0.04), vec3(-0.625, 0.166, -0.339), Vec3::Y), 1.658, 0.816);
    let rod = cylinder(&Frame::from_zx(vec3(-0.483, 1.106, 0.873), vec3(1.65, 0.778, 0.664), -Vec3::X), 1.653, 1.0);
    let ball = sphere(&Frame::WORLD, 1.0);
    let hole = cylinder(&Frame::from_zx(vec3(0.3, 0.2, -2.0), vec3(0.1, 0.2, 1.0), Vec3::X), 0.3, 4.0);
    for (a, b) in [(&ring, &rod), (&ball, &hole)] {
        let b = crate::boolean::subtract(a, b).unwrap();
        for k in 0..60 {
            let chord = 0.02 * crate::math::powi(0.87, k);
            let m = mesh(&b, &opt(chord));
            assert!(m.bad_faces.is_empty() && m.deviation <= chord * (1.0 + 1e-9), "{} for {chord}", m.deviation / chord);
        }
    }
}

/// Bodies with every kind of face, exact and in free form.
fn all_kinds() -> Vec<(&'static str, Body)> {
    let f = tilted();
    let exact = [
        ("sphere", sphere(&f, 1.5)),
        ("torus", torus(&f, 3.0, 1.0)),
        ("cylinder", cylinder(&f, 1.2, 2.5)),
        ("cone", cone(&f, 1.5, 0.0, 2.0)),
        ("frustum", cone(&f, 1.5, 0.7, 2.0)),
        ("plate", plate(2, 1.0).0),
    ];
    let free = |(n, b): &(&'static str, Body)| (*n, crate::convert::to_nurbs(b).unwrap());
    let free: Vec<_> = exact.iter().map(free).collect();
    exact.into_iter().chain(free).collect()
}

#[test]
fn a_mesh_with_too_many_points_is_an_error() {
    for (name, b) in all_kinds() {
        let m = mesh(&b, &opt(0.001));
        let n = m.positions.len();
        assert_eq!(mesh_within(&b, &opt(0.001), n / 2), Err(TooManyPoints), "{name}");
        assert!(mesh_within(&b, &opt(0.001), 2 * n) == Ok(m), "{name}: the limit changes the mesh");
    }
}

#[test]
fn a_chord_that_is_far_too_small_is_reported() {
    for (name, b) in all_kinds() {
        for chord in [1e-9, 1e-14, 1e-300] {
            // Steps around a circle are at least 1e-4. Where that is too much for
            // the chord height the face is reported.
            let got = mesh_within(&b, &opt(chord), 20_000);
            let ok = got.as_ref().is_ok_and(|m| m.bad_faces.is_empty());
            assert!(!ok, "{name} at {chord:e}: {} points", got.unwrap().positions.len());
        }
    }
}

#[test]
fn a_mesh_that_is_missing_does_not_look_right() {
    let b = torus(&tilted(), 3.0, 1.0);
    let mut m = mesh(&b, &opt(0.1));
    assert!(run(&b, &opt(1e-9), false, 1000, &mut m).is_err());
    let m = Mesh::missing(&b);
    assert_eq!(m.bad_faces.len(), 1);
    assert_eq!((m.triangles.len(), m.deviation), (0, f64::INFINITY));
}

#[test]
fn edges_and_vertices_without_faces_are_left_out() {
    let mut b = sphere(&Frame::WORLD, 1.0);
    let n = mesh(&b, &opt(0.01)).positions.len();
    let (p, q) = (b.add_vertex(Point::X * 5.0), b.add_vertex(Point::Y * 5.0));
    b.add_line(p, q);
    assert_eq!(mesh(&b, &opt(0.01)).positions.len(), n);
    assert_eq!(mesh(&Body::new(), &opt(0.01)), Mesh::default());
}
