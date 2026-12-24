//! Bodies and small tools shared by the examples that measure things.
#![allow(dead_code)]

use heartwood::Body;
use heartwood::audit::Rng;
use heartwood::geom::{Curve, Surface};
use heartwood::math::vec::vec3;
use heartwood::math::{Aabb, Frame, Point, Vec3, sin_cos};
use heartwood::boolean::subtract;
use heartwood::primitives::{block, cylinder};
use heartwood::topo::{EdgeGeom, EdgeId, Face, FaceId, Fin, VertId};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fin(edge: EdgeId, fwd: bool) -> Fin {
    Fin { edge, fwd }
}

/// The plate of case C4: a box (0,0,0) (10n,10n,5) with `n` by `n` round holes
/// of radius 3.
pub fn plate(n: usize) -> Body {
    let w = 10.0 * n as f64;
    let mut b = block(&Frame::WORLD, vec3(w, w, 5.0));
    let mut caps = [FaceId(0), FaceId(1)].map(|f| {
        let f = b.remove_face(f).unwrap();
        (f.surface.clone(), f.loops.iter().map(|l| l.to_vec()).collect::<Vec<_>>())
    });
    for k in 0..n * n {
        let c = vec3(10.0 * (k / n) as f64 + 5.0, 10.0 * (k % n) as f64 + 5.0, 0.0);
        let f = Frame::WORLD.at(c);
        let e = [0.0, 5.0].map(|z| {
            let g = EdgeGeom::new(Curve::circle(f.at(c + Vec3::Z * z), 3.0), 0.0, TAU);
            b.add_edge(Arc::new(g), [VertId::NONE; 2])
        });
        caps[0].1.push(vec![fin(e[0], true)]);
        caps[1].1.push(vec![fin(e[1], false)]);
        let wall = [vec![fin(e[0], false)], vec![fin(e[1], true)]];
        b.add_face(Face::new(Surface::Cylinder { f, r: 3.0 }, false, wall));
    }
    for (s, loops) in caps {
        b.add_face(Face::new(s, true, loops));
    }
    b
}

/// The part of case C11/bracket-fillet2: an L profile with one inner and one
/// outer rounded corner, 30 deep, with all edges of the end `y = 0` rounded.
pub fn bracket() -> Body {
    const R: f64 = 2.0;
    let mut b = Body::new();
    // Corners of the profile in x and z, with the solid on the left.
    let p = [
        (14.0, 0.0),
        (40.0, 0.0),
        (40.0, 8.0),
        (14.0, 8.0),
        (8.0, 14.0),
        (8.0, 40.0),
        (0.0, 40.0),
        (0.0, 14.0),
    ];
    let n = p.len();
    // Arcs about (14, 14): from corner 3 to 4 around the outside, and from
    // corner 7 to 0 around the inside.
    let round = |i: usize| match i {
        3 => Some(6.0),
        7 => Some(14.0),
        _ => None,
    };
    let c = vec3(14.0, 0.0, 14.0);
    let at = |q: (f64, f64), y: f64| vec3(q.0, y, q.1);
    // Direction into the solid along each side of the profile.
    let into = |i: usize, q: (f64, f64)| -> Vec3 {
        let (a, z) = (at(p[i], 0.0), at(p[(i + 1) % n], 0.0));
        match round(i) {
            None => -Vec3::Y.cross(z - a).unit(),
            Some(r) if r < 10.0 => (at(q, 0.0) - c).unit(),
            Some(_) => (c - at(q, 0.0)).unit(),
        }
    };
    // Corners of the small end, two radii of the rounding further in.
    let inner: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let (d, e) = (into((i + n - 1) % n, p[i]), into(i, p[i]));
            // A sharp corner moves in both ways, a smooth one along its normal.
            let d = if d.dot(e) > 0.5 { d } else { d + e };
            (p[i].0 + d.x * R, p[i].1 + d.z * R)
        })
        .collect();
    let far: Vec<VertId> = p.iter().map(|&q| b.add_vertex(at(q, 30.0))).collect();
    let mid: Vec<VertId> = p.iter().map(|&q| b.add_vertex(at(q, R))).collect();
    let near: Vec<VertId> = inner.iter().map(|&q| b.add_vertex(at(q, 0.0))).collect();
    let side = |b: &mut Body, i: usize, v: &[VertId], grow: f64| {
        let (v0, v1) = (v[i], v[(i + 1) % n]);
        let Some(r) = round(i) else { return (b.add_line(v0, v1), true) };
        let y = b.vertex(v0).p.y;
        // Quarter circles from -z to -x about -y; angles from x towards z.
        let f = Frame { o: c + Vec3::Y * y, x: Vec3::X, y: Vec3::Z, z: -Vec3::Y };
        let g = Arc::new(EdgeGeom::new(Curve::circle(f, r + grow), PI, 1.5 * PI));
        // Corner 3 is below the centre and corner 7 to the left of it.
        if i == 3 { (b.add_edge(g, [v1, v0]), false) } else { (b.add_edge(g, [v0, v1]), true) }
    };
    let grow = |i: usize| match round(i) {
        Some(r) if r < 10.0 => R,
        Some(_) => -R,
        None => 0.0,
    };
    let e_far: Vec<_> = (0..n).map(|i| side(&mut b, i, &far, 0.0)).collect();
    let e_mid: Vec<_> = (0..n).map(|i| side(&mut b, i, &mid, 0.0)).collect();
    let e_near: Vec<_> = (0..n).map(|i| side(&mut b, i, &near, grow(i))).collect();
    let along: Vec<EdgeId> = (0..n).map(|i| b.add_line(mid[i], far[i])).collect();
    // Between two roundings: a quarter circle at a smooth corner, a quarter of
    // an ellipse at a sharp one. Both start at the small end.
    let seam: Vec<EdgeId> = (0..n)
        .map(|i| {
            let o = at(inner[i], R);
            let d = at(p[i], R) - o;
            let (x, y) = (-Vec3::Y, d.unit());
            let f = Frame { o, x: y, y: x, z: y.cross(x) };
            let k = if d.norm() > 1.1 * R {
                Curve::Ellipse { f, a: d.norm(), b: R }
            } else {
                Curve::circle(f, R)
            };
            // From the side at angle 0 to the end at a quarter turn.
            b.add_edge(Arc::new(EdgeGeom::new(k, 0.0, FRAC_PI_2)), [mid[i], near[i]])
        })
        .collect();
    let turn = |x: (EdgeId, bool)| fin(x.0, !x.1);
    let plain = |x: (EdgeId, bool)| fin(x.0, x.1);
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, z) = (at(p[i], 0.0), at(p[j], 0.0));
        let way = into(i, p[i]);
        let axis = Frame { o: c, x: Vec3::X, y: Vec3::Z, z: -Vec3::Y };
        let (wall, wall_sense, rim, rim_sense) = match round(i) {
            None => {
                let d = (z - a).unit();
                let f = Frame::from_zx(a, -way, d);
                let g = Frame::from_zx(a + way * R + Vec3::Y * R, d, way);
                (Surface::Plane(f), true, Surface::Cylinder { f: g, r: R }, true)
            }
            Some(r) => {
                let outer = r > 10.0;
                let f = axis.at(c + Vec3::Y * R);
                (
                    Surface::Cylinder { f: axis, r },
                    outer,
                    Surface::Torus { f, major: r + grow(i), minor: R },
                    true,
                )
            }
        };
        b.add_face(Face::new(
            wall,
            wall_sense,
            [vec![turn(e_mid[i]), fin(along[i], true), plain(e_far[i]), fin(along[j], false)]],
        ));
        b.add_face(Face::new(
            rim,
            rim_sense,
            [vec![turn(e_near[i]), fin(seam[i], false), plain(e_mid[i]), fin(seam[j], true)]],
        ));
    }
    let end = |y: f64, z: Vec3| Surface::Plane(Frame::from_zx(vec3(0.0, y, 0.0), z, Vec3::X));
    let small: Vec<Fin> = e_near.iter().map(|&e| plain(e)).collect();
    let large: Vec<Fin> = e_far.iter().rev().map(|&e| turn(e)).collect();
    b.add_face(Face::new(end(0.0, -Vec3::Y), true, [small]));
    b.add_face(Face::new(end(30.0, Vec3::Y), true, [large]));
    b
}

/// The body with a small hole drilled along z.
pub fn drilled(b: &Body) -> Body {
    // Between four holes of the plates, and through the foot of the bracket.
    let at = if b.face_count() < 100 { vec3(25.0, 15.0, -1.0) } else { vec3(10.0, 10.0, -1.0) };
    subtract(b, &cylinder(&Frame::WORLD.at(at), 1.0, 10.0)).unwrap()
}

/// The points and directions of case C16.
pub fn queries(b: &Body, count: usize) -> (Vec<Point>, Vec<Vec3>) {
    let (lo, hi) = (b.bbox().min, b.bbox().max);
    let pad = (hi - lo) * 0.05;
    let bb = Aabb { min: lo - pad, max: hi + pad };
    let s = bb.size();
    let mut r = Rng::new(16);
    let points =
        (0..count).map(|_| bb.min + vec3(s.x * r.unit(), s.y * r.unit(), s.z * r.unit())).collect();
    let dirs = (0..count)
        .map(|_| {
            let z = 2.0 * r.unit() - 1.0;
            let (sin, cos) = sin_cos(TAU * r.unit());
            let q = (1.0 - z * z).sqrt();
            vec3(q * cos, q * sin, z)
        })
        .collect();
    (points, dirs)
}

/// Median and fastest time of repeated runs, in microseconds.
pub fn time(mut f: impl FnMut()) -> (f64, f64) {
    time_with(|| (), |()| f())
}

/// The same for work that needs a new input each time. Making it does not count.
pub fn time_with<I>(mut input: impl FnMut() -> I, mut f: impl FnMut(I)) -> (f64, f64) {
    let mut t = Vec::new();
    let end = Instant::now() + Duration::from_millis(700);
    while t.len() < 7 || (Instant::now() < end && t.len() < 5000) {
        let i = input();
        let s = Instant::now();
        f(i);
        t.push(s.elapsed().as_secs_f64() * 1e6);
    }
    t.sort_by(f64::total_cmp);
    (t[t.len() / 2], t[0])
}
