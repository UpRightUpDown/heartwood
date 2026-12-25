//! Blocks, cylinders, cones, spheres and tori.

use crate::geom::{Curve, Surface};
use crate::math::vec::vec3;
use crate::math::{Frame, Point, Vec3};
use crate::topo::{Body, EdgeGeom, EdgeId, Face, Fin, VertId};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

fn fin(edge: EdgeId, fwd: bool) -> Fin {
    Fin { edge, fwd }
}

/// A block with one corner at the origin of `f` and sides along its axes.
pub fn block(f: &Frame, size: Vec3) -> Body {
    assert!(size.x > 0.0 && size.y > 0.0 && size.z > 0.0, "block sides must be positive");
    let mut b = Body::new();
    let p = |i: usize| {
        f.to_world(vec3(
            if i & 1 != 0 { size.x } else { 0.0 },
            if i & 2 != 0 { size.y } else { 0.0 },
            if i & 4 != 0 { size.z } else { 0.0 },
        ))
    };
    let v: Vec<VertId> = (0..8).map(|i| b.add_vertex(p(i))).collect();
    // Edges join corners that differ in one bit.
    let mut e = [[EdgeId::NONE; 8]; 8];
    for i in 0..8 {
        for bit in [1, 2, 4] {
            if i & bit == 0 {
                e[i][i | bit] = b.add_line(v[i], v[i | bit]);
            }
        }
    }
    let quads: [([usize; 4], Vec3, Vec3); 6] = [
        ([0, 2, 3, 1], -f.z, f.y),
        ([4, 5, 7, 6], f.z, f.x),
        ([0, 1, 5, 4], -f.y, f.x),
        ([2, 6, 7, 3], f.y, f.z),
        ([0, 4, 6, 2], -f.x, f.z),
        ([1, 3, 7, 5], f.x, f.y),
    ];
    for (q, n, x) in quads {
        let fins = (0..4)
            .map(|i| {
                let (a, c) = (q[i], q[(i + 1) % 4]);
                if a < c { fin(e[a][c], true) } else { fin(e[c][a], false) }
            })
            .collect();
        let s = Surface::Plane(Frame::from_zx(p(q[0]), n, x));
        b.add_face(Face::new(s, true, [fins]));
    }
    b
}

/// A block between two opposite corners, along the world axes.
pub fn block_between(a: Point, c: Point) -> Body {
    let (lo, hi) = (a.min(c), a.max(c));
    block(&Frame::WORLD.at(lo), hi - lo)
}

fn ring(b: &mut Body, o: Point, f: &Frame, r: f64) -> EdgeId {
    let g = EdgeGeom::new(Curve::circle(f.at(o), r), 0.0, TAU);
    b.add_edge(Arc::new(g), [VertId::NONE; 2])
}

/// A cylinder standing on the origin of `f` along its z axis.
pub fn cylinder(f: &Frame, r: f64, h: f64) -> Body {
    assert!(r > 0.0 && h > 0.0, "cylinder radius and height must be positive");
    let mut b = Body::new();
    let top = f.o + f.z * h;
    let (lo, hi) = (ring(&mut b, f.o, f, r), ring(&mut b, top, f, r));
    b.add_face(Face::new(
        Surface::Cylinder { f: *f, r },
        true,
        [vec![fin(lo, true)], vec![fin(hi, false)]],
    ));
    b.add_face(Face::new(Surface::Plane(f.flipped()), true, [vec![fin(lo, false)]]));
    b.add_face(Face::new(Surface::Plane(f.at(top)), true, [vec![fin(hi, true)]]));
    b
}

/// A cone or frustum with radius `r0` at the origin of `f` and `r1` at height
/// `h`. One of the radii may be zero.
pub fn cone(f: &Frame, r0: f64, r1: f64, h: f64) -> Body {
    assert!(r0 >= 0.0 && r1 >= 0.0 && r0 + r1 > 0.0 && h > 0.0, "cone sizes must be positive");
    if (r0 - r1).abs() < crate::TOL {
        return cylinder(f, r0.max(r1), h);
    }
    let mut b = Body::new();
    let top = f.o + f.z * h;
    let s = Surface::cone(*f, r0, crate::math::atan2(r1 - r0, h));
    let mut loops = Vec::new();
    if r0 > 0.0 {
        let e = ring(&mut b, f.o, f, r0);
        loops.push(vec![fin(e, true)]);
        b.add_face(Face::new(Surface::Plane(f.flipped()), true, [vec![fin(e, false)]]));
    }
    if r1 > 0.0 {
        let e = ring(&mut b, top, f, r1);
        loops.push(vec![fin(e, false)]);
        b.add_face(Face::new(Surface::Plane(f.at(top)), true, [vec![fin(e, true)]]));
    }
    b.add_face(Face::new(s, true, loops));
    b
}

pub fn sphere(f: &Frame, r: f64) -> Body {
    assert!(r > 0.0, "sphere radius must be positive");
    let mut b = Body::new();
    b.add_face(Face::new(Surface::Sphere { f: *f, r }, true, []));
    b
}

pub fn torus(f: &Frame, major: f64, minor: f64) -> Body {
    assert!(minor > 0.0 && major > minor, "a torus needs major > minor > 0");
    let mut b = Body::new();
    b.add_face(Face::new(Surface::Torus { f: *f, major, minor }, true, []));
    b
}

/// A straight prism over a convex or concave polygon given in the plane of `f`,
/// counter-clockwise.
pub fn prism(f: &Frame, pts: &[crate::math::Vec2], h: f64) -> Body {
    let n = pts.len();
    assert!(n >= 3 && h > 0.0, "a prism needs three corners and a height");
    let mut b = Body::new();
    let at = |i: usize, z: f64| f.to_world(vec3(pts[i].x, pts[i].y, z));
    let lo: Vec<_> = (0..n).map(|i| b.add_vertex(at(i, 0.0))).collect();
    let hi: Vec<_> = (0..n).map(|i| b.add_vertex(at(i, h))).collect();
    let el: Vec<_> = (0..n).map(|i| b.add_line(lo[i], lo[(i + 1) % n])).collect();
    let eh: Vec<_> = (0..n).map(|i| b.add_line(hi[i], hi[(i + 1) % n])).collect();
    let ev: Vec<_> = (0..n).map(|i| b.add_line(lo[i], hi[i])).collect();
    b.add_face(Face::new(
        Surface::Plane(f.flipped()),
        true,
        [(0..n).rev().map(|i| fin(el[i], false)).collect()],
    ));
    b.add_face(Face::new(
        Surface::Plane(f.at(f.o + f.z * h)),
        true,
        [(0..n).map(|i| fin(eh[i], true)).collect()],
    ));
    for i in 0..n {
        let j = (i + 1) % n;
        let x = at(j, 0.0) - at(i, 0.0);
        let s = Surface::Plane(Frame::from_zx(at(i, 0.0), x.cross(f.z), x));
        b.add_face(Face::new(
            s,
            true,
            [vec![fin(el[i], true), fin(ev[j], true), fin(eh[i], false), fin(ev[i], false)]],
        ));
    }
    b
}

/// Quarter turn, for callers that build frames by hand.
pub const QUARTER: f64 = FRAC_PI_2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Transform, sin_cos, vec::vec2};
    use crate::topo::{Loc, check};

    fn all() -> Vec<Body> {
        let f = Frame::from_zx(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.2, 1.0), Vec3::X);
        vec![
            block(&f, vec3(1.0, 2.0, 3.0)),
            cylinder(&f, 2.0, 5.0),
            cone(&f, 3.0, 1.0, 4.0),
            cone(&f, 3.0, 0.0, 4.0),
            cone(&f, 0.0, 2.0, 4.0),
            sphere(&f, 2.0),
            torus(&f, 4.0, 1.0),
            prism(
                &f,
                &[
                    vec2(0.0, 0.0),
                    vec2(4.0, 0.0),
                    vec2(4.0, 1.0),
                    vec2(1.0, 1.0),
                    vec2(1.0, 3.0),
                    vec2(0.0, 3.0),
                ],
                2.0,
            ),
        ]
    }

    #[test]
    fn primitives_are_valid_and_stay_valid_when_moved_and_mirrored() {
        let t = Transform::mirror(vec3(1.0, 0.0, 0.0), vec3(1.0, 2.0, 0.3))
            .after(&Transform::rotate(Vec3::ZERO, vec3(1.0, 1.0, 0.0), 1.1))
            .after(&Transform::scale(Vec3::ZERO, 2.5));
        for b in all() {
            check(&b, 1e-9).unwrap();
            check(&b.transformed(&t), 1e-9).unwrap();
        }
    }

    #[test]
    fn outward_normals_point_away_from_the_inside() {
        // A point just inside each face is inside every convex primitive.
        for b in &all()[..6] {
            for (id, f) in b.faces() {
                let p = b.chart(id).interior_point().unwrap();
                let q = p - f.normal(p) * 1e-3;
                for (_, g) in b.faces() {
                    let d = g.surface.dist(q);
                    assert!(if g.sense { d < 0.0 } else { d > 0.0 }, "{:?}", g.surface);
                }
            }
        }
    }

    #[test]
    fn locating_points_on_a_face_with_holes() {
        // Annulus: a disc with a round and a square hole.
        let mut b = Body::new();
        let w = Frame::WORLD;
        let e = ring(&mut b, Vec3::ZERO, &w, 5.0);
        let h = ring(&mut b, vec3(2.0, 0.0, 0.0), &w, 1.0);
        let c = [
            vec3(-3.0, -1.0, 0.0),
            vec3(-1.0, -1.0, 0.0),
            vec3(-1.0, 1.0, 0.0),
            vec3(-3.0, 1.0, 0.0),
        ];
        let v: Vec<_> = c.iter().map(|p| b.add_vertex(*p)).collect();
        let sq: Vec<_> = (0..4).map(|i| b.add_line(v[i], v[(i + 1) % 4])).collect();
        let id = b.add_face(Face::new(
            Surface::Plane(w),
            true,
            [
                vec![fin(e, true)],
                vec![fin(h, false)],
                (0..4).rev().map(|i| fin(sq[i], false)).collect(),
            ],
        ));
        let ch = b.chart(id);
        for i in 0..40 {
            for j in 0..40 {
                let p = vec3(-6.0 + i as f64 * 0.3, -6.0 + j as f64 * 0.3, 0.0);
                let (x, y) = (p.x, p.y);
                let on = |d: f64| d.abs() < 1e-7;
                let r1 = (x * x + y * y).sqrt() - 5.0;
                let r2 = ((x - 2.0) * (x - 2.0) + y * y).sqrt() - 1.0;
                let sq = ((x + 2.0).abs() - 1.0).max(y.abs() - 1.0);
                let want = r1 < 0.0 && r2 > 0.0 && sq > 0.0;
                match ch.locate(p, 1e-7) {
                    Loc::In => assert!(want, "{p:?}"),
                    Loc::Out => assert!(!want, "{p:?}"),
                    Loc::On { .. } => assert!(on(r1) || on(r2) || on(sq), "{p:?}"),
                }
            }
        }
        assert_eq!(ch.regions().unwrap()[..], [0, 0, 0]);
    }

    #[test]
    fn locating_points_on_a_sphere_cap_and_a_torus_sleeve() {
        let f = Frame::WORLD;
        // Sphere cap around x, seen on a sphere whose poles are at z.
        let mut b = Body::new();
        let g = Frame::from_z(vec3(1.0, 0.0, 0.0), Vec3::X);
        let e = b.add_edge(
            Arc::new(EdgeGeom::new(Curve::circle(g, 3f64.sqrt()), 0.0, TAU)),
            [VertId::NONE; 2],
        );
        let cap = b.add_face(Face::new(Surface::Sphere { f, r: 2.0 }, true, [vec![fin(e, true)]]));
        let rest =
            b.add_face(Face::new(Surface::Sphere { f, r: 2.0 }, true, [vec![fin(e, false)]]));
        // Torus sleeve between two tube circles at u = 0 and u = 2.
        let t = Surface::Torus { f, major: 5.0, minor: 1.0 };
        let tube = |b: &mut Body, u: f64| {
            let (s, c) = sin_cos(u);
            let e = vec3(c, s, 0.0);
            let fr = Frame { o: e * 5.0, x: e, y: Vec3::Z, z: e.cross(Vec3::Z) };
            b.add_edge(Arc::new(EdgeGeom::new(Curve::circle(fr, 1.0), 0.0, TAU)), [VertId::NONE; 2])
        };
        let (t0, t1) = (tube(&mut b, 0.0), tube(&mut b, 2.0));
        let sleeve =
            b.add_face(Face::new(t.clone(), true, [vec![fin(t0, false)], vec![fin(t1, true)]]));
        assert_eq!(b.chart(sleeve).regions().unwrap()[..], [0, 0]);
        for i in 1..200 {
            let (u, v) = (i as f64 * 0.7131, (i as f64 * 0.377).sin() * 1.5);
            let p = Surface::Sphere { f, r: 2.0 }.eval(vec2(u, v));
            assert_eq!(b.chart(cap).contains(p), p.x > 1.0);
            assert_eq!(b.chart(rest).contains(p), p.x < 1.0);
            let u = u % TAU;
            let q = t.eval(vec2(u, v * 2.0));
            assert_eq!(b.chart(sleeve).contains(q), u < 2.0, "u = {u}");
        }
    }
}
