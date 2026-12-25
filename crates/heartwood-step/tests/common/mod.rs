//! Bodies for the tests, and a way to compare them.
#![allow(dead_code)]

pub mod free;

use heartwood::Body;
use heartwood::boolean::subtract;
use heartwood::geom::{Curve, SectionCurve, Surface};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Point, Transform, Vec3, sin_cos};
use heartwood::primitives::*;
use heartwood::sweep::{Profile, revolve};
use heartwood::topo::{EdgeGeom, EdgeId, Face, Fin, VertId, check};
use std::f64::consts::TAU;
use std::sync::Arc;

pub fn fin(edge: EdgeId, fwd: bool) -> Fin {
    Fin { edge, fwd }
}

pub fn ring(b: &mut Body, f: Frame, r: f64) -> EdgeId {
    b.add_edge(Arc::new(EdgeGeom::new(Curve::circle(f, r), 0.0, TAU)), [VertId::NONE; 2])
}

/// A square plate with `n` times `n` round holes.
pub fn plate(n: usize) -> Body {
    let (pitch, r, h) = (10.0, 3.17, 7.3);
    let size = pitch * n as f64;
    let mut b = Body::new();
    let c = |i: usize, z: f64| {
        let (x, y) = [(0.0, 0.0), (size, 0.0), (size, size), (0.0, size)][i];
        vec3(x, y, z)
    };
    let lo: Vec<_> = (0..4).map(|i| b.add_vertex(c(i, 0.0))).collect();
    let hi: Vec<_> = (0..4).map(|i| b.add_vertex(c(i, h))).collect();
    let el: Vec<_> = (0..4).map(|i| b.add_line(lo[i], lo[(i + 1) % 4])).collect();
    let eh: Vec<_> = (0..4).map(|i| b.add_line(hi[i], hi[(i + 1) % 4])).collect();
    let ev: Vec<_> = (0..4).map(|i| b.add_line(lo[i], hi[i])).collect();
    let mut bottom = vec![(0..4).rev().map(|i| fin(el[i], false)).collect::<Vec<_>>()];
    let mut top = vec![(0..4).map(|i| fin(eh[i], true)).collect::<Vec<_>>()];
    for i in 0..4 {
        let j = (i + 1) % 4;
        let x = c(j, 0.0) - c(i, 0.0);
        b.add_face(Face::new(
            Surface::Plane(Frame::from_zx(c(i, 0.0), x.cross(Vec3::Z), x)),
            true,
            [vec![fin(el[i], true), fin(ev[j], true), fin(eh[i], false), fin(ev[i], false)]],
        ));
    }
    for i in 0..n * n {
        let o = vec3((i % n) as f64 + 0.5, (i / n) as f64 + 0.5, 0.0) * pitch;
        let f = Frame::WORLD.at(o);
        let (a, z) = (ring(&mut b, f, r), ring(&mut b, f.at(o + Vec3::Z * h), r));
        b.add_face(Face::new(
            Surface::Cylinder { f, r },
            false,
            [vec![fin(a, false)], vec![fin(z, true)]],
        ));
        bottom.push(vec![fin(a, true)]);
        top.push(vec![fin(z, false)]);
    }
    b.add_face(Face::new(Surface::Plane(Frame::WORLD.flipped()), true, bottom));
    b.add_face(Face::new(Surface::Plane(Frame::WORLD.at(vec3(0.0, 0.0, h))), true, top));
    b
}

/// The same body with its inside and outside exchanged.
pub fn inside_out(b: &Body) -> Body {
    let mut out = Body::new();
    let v: Vec<_> = b.vertices().map(|(_, v)| out.add_vertex(v.p)).collect();
    for (_, e) in b.edges() {
        out.add_edge(e.geom.clone(), e.v.map(|x| if x.is_none() { x } else { v[x.0 as usize] }));
    }
    for (_, f) in b.faces() {
        let turn =
            |l: &heartwood::topo::Loop| l.iter().rev().map(|x| fin(x.edge, !x.fwd)).collect();
        let loops: Vec<Vec<Fin>> = f.loops.iter().map(turn).collect();
        out.add_face(Face::new(f.surface.clone(), !f.sense, loops));
    }
    out
}

/// A cylinder cut off by a slanted plane: one end is an ellipse.
pub fn slanted_cylinder() -> Body {
    let (r, h, tilt) = (2.0, 5.0, 0.4);
    let mut b = Body::new();
    let f = Frame::WORLD;
    let lo = ring(&mut b, f, r);
    let (s, c) = sin_cos(tilt);
    let g = Frame::from_zx(vec3(0.0, 0.0, h), vec3(-s, 0.0, c), vec3(c, 0.0, s));
    let e = Curve::Ellipse { f: g, a: r / c, b: r };
    let hi = b.add_edge(Arc::new(EdgeGeom::new(e, 0.0, TAU)), [VertId::NONE; 2]);
    b.add_face(Face::new(
        Surface::Cylinder { f, r },
        true,
        [vec![fin(lo, true)], vec![fin(hi, false)]],
    ));
    b.add_face(Face::new(Surface::Plane(f.flipped()), true, [vec![fin(lo, false)]]));
    b.add_face(Face::new(Surface::Plane(g), true, [vec![fin(hi, true)]]));
    b
}

/// Half a cylinder: its curved face needs no seam but crosses the zero angle.
pub fn half_cylinder() -> Body {
    let (r, h) = (3.0, 4.0);
    let mut b = Body::new();
    let quarter = TAU / 4.0;
    let at = |z: f64| Frame::WORLD.at(vec3(0.0, 0.0, z));
    let p = |y: f64, z: f64| vec3(0.0, y * r, z);
    let v = [p(-1.0, 0.0), p(1.0, 0.0), p(-1.0, h), p(1.0, h)].map(|p| b.add_vertex(p));
    let arc = |b: &mut Body, z: f64, a, c| {
        b.add_edge(Arc::new(EdgeGeom::new(Curve::circle(at(z), r), -quarter, quarter)), [a, c])
    };
    let (a0, a1) = (arc(&mut b, 0.0, v[0], v[1]), arc(&mut b, h, v[2], v[3]));
    let (l0, l1) = (b.add_line(v[0], v[1]), b.add_line(v[2], v[3]));
    let (u0, u1) = (b.add_line(v[0], v[2]), b.add_line(v[1], v[3]));
    b.add_face(Face::new(
        Surface::Cylinder { f: at(0.0), r },
        true,
        [vec![fin(a0, true), fin(u1, true), fin(a1, false), fin(u0, false)]],
    ));
    b.add_face(Face::new(
        Surface::Plane(Frame::from_z(Vec3::ZERO, -Vec3::X)),
        true,
        [vec![fin(l0, false), fin(u0, true), fin(l1, true), fin(u1, false)]],
    ));
    b.add_face(Face::new(
        Surface::Plane(at(0.0).flipped()),
        true,
        [vec![fin(l0, true), fin(a0, false)]],
    ));
    b.add_face(Face::new(Surface::Plane(at(h)), true, [vec![fin(a1, true), fin(l1, false)]]));
    b
}

/// One round bar through another, thicker one, joined: the holes in the thick
/// bar's side are exact intersection curves, and lie in the way of a seam.
pub fn crossed_bars(offset: f64) -> Body {
    let (r, big, len) = (1.0, 2.0, 5.0);
    let mut b = Body::new();
    let thick = Surface::Cylinder { f: Frame::WORLD, r: big };
    let axis = Frame::from_zx(vec3(0.0, offset, 0.0), Vec3::X, Vec3::Y);
    let thin = Surface::Cylinder { f: axis, r };
    let mut faces = Vec::new();
    let mut holes = Vec::new();
    for side in [1.0, -1.0] {
        let n = 24;
        let points: Vec<Point> = (0..=n)
            .map(|i| {
                let (s, c) = sin_cos(TAU * (i % n) as f64 / n as f64);
                let (y, z) = (offset + r * c, r * s);
                vec3(side * (big * big - y * y).sqrt(), y, z)
            })
            .collect();
        let c = SectionCurve::new(thick.clone(), thin.clone(), &points, true);
        let end = c.domain().1;
        let e = b.add_edge(
            Arc::new(EdgeGeom::new(Curve::Section(Arc::new(c)), 0.0, end)),
            [VertId::NONE; 2],
        );
        let f = Frame { o: vec3(side * len, offset, 0.0), x: Vec3::Y, y: Vec3::Z, z: Vec3::X };
        let tip = ring(&mut b, f, r);
        // Both run from y to z, which is anticlockwise seen from +x.
        let plus = side > 0.0;
        faces.push(Face::new(thin.clone(), true, [vec![fin(e, plus)], vec![fin(tip, !plus)]]));
        let cap = if plus { f } else { f.flipped() };
        faces.push(Face::new(Surface::Plane(cap), true, [vec![fin(tip, plus)]]));
        holes.push(vec![fin(e, !plus)]);
    }
    let f = |z: f64| Frame::WORLD.at(vec3(0.0, 0.0, z));
    let (lo, hi) = (ring(&mut b, f(-4.0), big), ring(&mut b, f(4.0), big));
    let mut loops = vec![vec![fin(lo, true)], vec![fin(hi, false)]];
    loops.append(&mut holes);
    faces.push(Face::new(thick, true, loops));
    faces.push(Face::new(Surface::Plane(f(-4.0).flipped()), true, [vec![fin(lo, false)]]));
    faces.push(Face::new(Surface::Plane(f(4.0)), true, [vec![fin(hi, true)]]));
    for f in faces {
        b.add_face(f);
    }
    b
}

/// A ball with `n` flat cuts, one along each of some directions.
pub fn cut_ball(n: usize) -> Body {
    let r = 5.0;
    let dirs =
        [vec3(0.0, 0.0, 1.0), vec3(1.0, 0.2, 0.0), vec3(-0.3, -1.0, -0.2), vec3(-0.5, 0.6, -0.7)];
    let mut b = Body::new();
    let mut loops = Vec::new();
    for d in &dirs[..n] {
        let f = Frame::from_z(d.unit() * 4.0, *d);
        let e = ring(&mut b, f, 3.0);
        b.add_face(Face::new(Surface::Plane(f), true, [vec![fin(e, true)]]));
        loops.push(vec![fin(e, false)]);
    }
    b.add_face(Face::new(Surface::Sphere { f: Frame::WORLD, r }, true, loops));
    b
}

/// A piece of a torus between two flat ends.
pub fn elbow(angle: f64) -> Body {
    let (major, minor) = (6.0, 1.5);
    let mut b = Body::new();
    let end = |u: f64| {
        let (s, c) = sin_cos(u);
        let e = vec3(c, s, 0.0);
        Frame { o: e * major, x: e, y: Vec3::Z, z: e.cross(Vec3::Z) }
    };
    let (f0, f1) = (end(0.0), end(angle));
    let (a, z) = (ring(&mut b, f0, minor), ring(&mut b, f1, minor));
    // `e x z` points backwards along the bend.
    let t = Surface::Torus { f: Frame::WORLD, major, minor };
    b.add_face(Face::new(t, true, [vec![fin(a, false)], vec![fin(z, true)]]));
    b.add_face(Face::new(Surface::Plane(f0), true, [vec![fin(a, true)]]));
    b.add_face(Face::new(Surface::Plane(f1.flipped()), true, [vec![fin(z, false)]]));
    b
}

/// A disc with a rounded rim: the outer half of a torus between two flats.
pub fn rounded_disc() -> Body {
    let (major, minor) = (6.0, 1.5);
    let mut b = Body::new();
    let at = |z: f64| Frame::WORLD.at(vec3(0.0, 0.0, z));
    let (lo, hi) = (ring(&mut b, at(-minor), major), ring(&mut b, at(minor), major));
    let t = Surface::Torus { f: Frame::WORLD, major, minor };
    b.add_face(Face::new(t, true, [vec![fin(lo, true)], vec![fin(hi, false)]]));
    b.add_face(Face::new(Surface::Plane(at(-minor).flipped()), true, [vec![fin(lo, false)]]));
    b.add_face(Face::new(Surface::Plane(at(minor)), true, [vec![fin(hi, true)]]));
    b
}

/// A torus with a round peg on top: the torus keeps both its closed directions
/// and has a hole in the way of the seams.
pub fn torus_with_peg() -> Body {
    let (major, minor, r) = (5.0, 1.5, 0.6);
    let mut b = Body::new();
    let ring_face = Surface::Torus { f: Frame::WORLD, major, minor };
    let f = Frame::WORLD.at(vec3(major, 0.0, 0.0));
    let peg = Surface::Cylinder { f, r };
    let n = 24;
    let points: Vec<Point> = (0..=n)
        .map(|i| {
            let (s, c) = sin_cos(TAU * (i % n) as f64 / n as f64);
            let (x, y) = (major + r * c, r * s);
            let off = (x * x + y * y).sqrt() - major;
            vec3(x, y, (minor * minor - off * off).sqrt())
        })
        .collect();
    let c = SectionCurve::new(ring_face.clone(), peg.clone(), &points, true);
    let end = c.domain().1;
    let g = EdgeGeom::new(Curve::Section(Arc::new(c)), 0.0, end);
    let foot = b.add_edge(Arc::new(g), [VertId::NONE; 2]);
    let top = f.at(vec3(major, 0.0, 3.0));
    let tip = ring(&mut b, top, r);
    b.add_face(Face::new(ring_face, true, [vec![fin(foot, false)]]));
    b.add_face(Face::new(peg, true, [vec![fin(foot, true)], vec![fin(tip, false)]]));
    b.add_face(Face::new(Surface::Plane(top), true, [vec![fin(tip, true)]]));
    b
}

/// Every test body with its name and its volume, where that is easy to say.
pub fn all() -> Vec<(&'static str, Body, Option<f64>)> {
    use std::f64::consts::PI;
    let f = Frame::from_zx(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.2, 1.0), Vec3::X);
    let mut hollow = block_between(vec3(-10.0, -10.0, -10.0), vec3(10.0, 10.0, 10.0));
    hollow.append(&inside_out(&torus(&f, 4.0, 1.0)));
    let mut two = sphere(&f, 2.0);
    two.append(&cylinder(&f.at(vec3(9.0, 0.0, 0.0)), 1.0, 1.0));
    let l = [
        vec2(0.0, 0.0),
        vec2(4.0, 0.0),
        vec2(4.0, 1.0),
        vec2(1.0, 1.0),
        vec2(1.0, 3.0),
        vec2(0.0, 3.0),
    ];
    let cap = PI * 1.0 * (3.0 * 5.0 - 1.0) / 3.0;
    let ball = 4.0 / 3.0 * PI * 125.0;
    vec![
        ("block", block(&f, vec3(1.0, 2.0, 3.0)), Some(6.0)),
        ("cylinder", cylinder(&f, 2.0, 5.0), Some(20.0 * PI)),
        ("frustum", cone(&f, 3.0, 1.0, 4.0), Some(PI * 4.0 * 13.0 / 3.0)),
        ("cone up", cone(&f, 3.0, 0.0, 4.0), Some(12.0 * PI)),
        ("cone down", cone(&f, 0.0, 2.0, 4.0), Some(PI * 16.0 / 3.0)),
        ("sphere", sphere(&f, 2.0), Some(PI * 32.0 / 3.0)),
        ("torus", torus(&f, 4.0, 1.0), Some(8.0 * PI * PI)),
        ("ring without a hole", horn(&f), Some(16.0 * PI * PI)),
        ("a cut ring without a hole", cut_horn(&f), None),
        ("prism", prism(&f, &l, 2.0), Some(12.0)),
        ("hollow", hollow, Some(8000.0 - 8.0 * PI * PI)),
        ("two lumps", two, Some(PI * 32.0 / 3.0 + PI)),
        ("slanted cylinder", slanted_cylinder(), Some(20.0 * PI)),
        ("half cylinder", half_cylinder(), Some(18.0 * PI)),
        ("crossed bars", crossed_bars(0.0), None),
        ("crossed bars off centre", crossed_bars(0.3), None),
        ("ball, 1 cut", cut_ball(1), Some(ball - cap)),
        ("ball, 2 cuts", cut_ball(2), Some(ball - 2.0 * cap)),
        ("ball, 3 cuts", cut_ball(3), Some(ball - 3.0 * cap)),
        ("elbow", elbow(1.3), Some(1.3 * 6.0 * PI * 2.25)),
        ("long elbow", elbow(5.0), Some(5.0 * 6.0 * PI * 2.25)),
        ("torus with peg", torus_with_peg(), None),
        (
            "rounded disc",
            rounded_disc(),
            Some(PI * 36.0 * 3.0 + PI * 2.25 * PI * 6.0 + 4.0 / 3.0 * PI * 3.375),
        ),
        ("plate", plate(4), Some((1600.0 - 16.0 * PI * 3.17 * 3.17) * 7.3)),
        ("barrel", bulge(-3.0, 5.0), Some(bulge_volume(-3.0, 5.0))),
        ("flare", bulge(3.0, 18f64.sqrt()), Some(bulge_volume(3.0, 18f64.sqrt()))),
        ("bored barrel", bored(-3.0, 5.0, 0.5), None),
        ("bored flare", bored(3.0, 18f64.sqrt(), 1.0), None),
        ("notched barrel", notched(-3.0, 5.0, 1.8), None),
        ("notched flare", notched(3.0, 18f64.sqrt(), 7.0), None),
        ("hollow barrel", around(&bulge(-3.0, 5.0)), Some(8000.0 - bulge_volume(-3.0, 5.0))),
        ("hollow flare", around(&bulge(2.0, 5.0)), Some(8000.0 - bulge_volume(2.0, 5.0))),
    ]
}

/// A solid of revolution between two flat ends 6 apart. Its side is part of a tube that is
/// wider than its ring: the outer part, or with a negative radius of the ring the inner one.
pub fn bulge(major: f64, minor: f64) -> Body {
    let end = major + (minor * minor - 9.0).sqrt();
    let mut p = Profile::on(Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Z, z: -Vec3::Y });
    p.move_to(vec2(0.0, -3.0)).line_to(vec2(end, -3.0));
    p.arc_through(vec2(major + minor, 0.0), vec2(end, 3.0)).line_to(vec2(0.0, 3.0)).close();
    revolve(&p.build().unwrap(), Vec3::ZERO, Vec3::Z, TAU).unwrap()
}

/// The integral of the area of its slices.
pub fn bulge_volume(major: f64, minor: f64) -> f64 {
    let (m, r2, h) = (major, minor * minor, 3.0_f64);
    let tube = h * (r2 - h * h).sqrt() + r2 * heartwood::math::atan2(h, (r2 - h * h).sqrt());
    TAU * ((m * m + r2) * h - h * h * h / 3.0 + m * tube)
}

/// The same with a hole across, in the way of a seam.
fn bored(major: f64, minor: f64, r: f64) -> Body {
    let f = Frame::from_zx(vec3(-20.0, 0.1, 0.2), Vec3::X, Vec3::Y);
    subtract(&bulge(major, minor), &cylinder(&f, r, 40.0)).unwrap()
}

/// The same with a groove along its side that leaves the face no way round.
fn notched(major: f64, minor: f64, at: f64) -> Body {
    let f = Frame::WORLD.at(vec3(at, 0.0, -20.0));
    subtract(&bulge(major, minor), &cylinder(&f, 0.7, 40.0)).unwrap()
}

/// A block with a hollow.
fn around(b: &Body) -> Body {
    let mut out = block_between(vec3(-10.0, -10.0, -10.0), vec3(10.0, 10.0, 10.0));
    out.append(&inside_out(b));
    out
}

/// Numbers that look random but are the same on every run.
pub struct Rng(pub u64);

/// A ring whose tube just reaches the axis.
fn horn(f: &Frame) -> Body {
    let mut draw = Profile::on(Frame { o: f.o, x: f.x, y: f.z, z: -f.y });
    draw.circle(vec2(2.0, 0.0), 2.0);
    revolve(&draw.build().unwrap(), f.o, f.z, TAU).unwrap()
}

/// The part of it on one side of a plane beside its axis.
fn cut_horn(f: &Frame) -> Body {
    let corner = f.at(f.o - f.x * 9.0 + f.y - f.z * 9.0);
    subtract(&horn(f), &block(&corner, vec3(18.0, 9.0, 18.0))).unwrap()
}

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn vec(&mut self, s: f64) -> Vec3 {
        vec3(self.unit() - 0.5, self.unit() - 0.5, self.unit() - 0.5) * (2.0 * s)
    }
    /// A turn about any axis and a shift.
    pub fn turn(&mut self) -> Transform {
        let t = Transform::rotate(Vec3::ZERO, self.vec(1.0), self.unit() * TAU);
        Transform::translate(self.vec(100.0)).after(&t)
    }
    pub fn pose(&mut self) -> Transform {
        let t = Transform::rotate(Vec3::ZERO, self.vec(1.0), self.unit() * TAU);
        let t = Transform::translate(self.vec(100.0)).after(&t);
        let t = Transform::scale(Vec3::ZERO, 0.2 + 3.0 * self.unit()).after(&t);
        if self.next().is_multiple_of(2) {
            Transform::mirror(Vec3::ZERO, self.vec(1.0)).after(&t)
        } else {
            t
        }
    }
}

/// Compares two bodies: counts, and each face, edge and vertex of `a` against
/// the closest one of `b`.
pub fn same(a: &Body, b: &Body, tol: f64) -> Result<(), String> {
    let count = |b: &Body| {
        let loops: usize = b.faces().map(|f| f.1.loops.len()).sum();
        let rings = b.edges().filter(|e| e.1.is_ring()).count();
        (b.face_count(), b.edge_count(), b.vertex_count(), loops, rings)
    };
    if count(a) != count(b) {
        return Err(format!(
            "faces, edges, vertices, loops, rings: {:?} and {:?}",
            count(a),
            count(b)
        ));
    }
    for (id, f) in a.faces() {
        let bb = a.face_bbox(id);
        // The box of an intersection curve is padded, by an amount that depends
        // on where its nodes are.
        let section = f.fins().any(|x| matches!(a.edge(x.edge).geom.curve, Curve::Section(_)));
        let slack = if section { 0.1 * bb.diagonal() } else { 10.0 * tol };
        let found = b.faces().any(|(j, g)| {
            let c = b.face_bbox(j);
            let same = f.surface.coincides(&g.surface, &bb, tol);
            (bb.min.dist(c.min) + bb.max.dist(c.max) < slack)
                && f.loops.len() == g.loops.len()
                && same.is_some_and(|s| s == (f.sense == g.sense))
        });
        if !found {
            return Err(format!("no match for face {id:?} on {:?}", f.surface));
        }
    }
    for (id, e) in a.edges() {
        let found = b.edges().any(|(_, g)| {
            e.is_ring() == g.is_ring()
                && (0..5).all(|k| {
                    let t = e.geom.t0 + (e.geom.t1 - e.geom.t0) * k as f64 / 5.0;
                    g.geom.nearest(e.geom.curve.eval(t)).1 < tol
                })
        });
        if !found {
            return Err(format!("no match for edge {id:?}"));
        }
    }
    for (id, v) in a.vertices() {
        if !b.vertices().any(|(_, w)| w.p.dist(v.p) < tol) {
            return Err(format!("no match for vertex {id:?}"));
        }
    }
    check(b, tol).map_err(|e| e.to_string())
}
