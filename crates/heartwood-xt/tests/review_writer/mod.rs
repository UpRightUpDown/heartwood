//! Puts any solid of the kernel into a Parasolid file, for the review of the reader.
//! Which way curves and surfaces run is chosen at random, because a file may have any
//! mixture of senses. It knows the format as far as `common` does.

#![allow(dead_code)]

use crate::common::Val::*;
use crate::common::*;
use heartwood::Body;
use heartwood::audit::Rng;
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::geom::{Curve, Surface};
use heartwood::mass::face_mass;
use heartwood::math::{Frame, Point, Vec3};
use heartwood::topo::{EdgeId, Face, FaceId, Fin, VertId};
use std::f64::consts::{PI, TAU};
use std::collections::{BTreeMap, HashMap};

/// What to leave to chance.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// Turn the sense of curves and surfaces at random.
    pub senses: bool,
    /// The angle between two points of a chart.
    pub chart: f64,
    /// Order of the shells.
    pub shuffle: bool,
    /// How often a surface or curve takes another form that means the same.
    pub odd: f64,
    /// How often an edge has no curve of its own, but one in each of its surfaces.
    pub tolerant: f64,
}

pub const PLAIN: Style = Style { senses: false, chart: 0.2, shuffle: false, odd: 0.0, tolerant: 0.0 };
pub const MIXED: Style = Style { senses: true, chart: 0.35, shuffle: true, odd: 0.0, tolerant: 0.0 };
pub const ODD: Style = Style { odd: 0.5, ..MIXED };
pub const TOLERANT: Style = Style { odd: 0.2, tolerant: 0.5, ..MIXED };

fn a(v: Vec3) -> V3 {
    [v.x, v.y, v.z]
}
fn m(p: Point) -> Val {
    V([p.x * 1e-3, p.y * 1e-3, p.z * 1e-3])
}
fn d(v: Vec3) -> Val {
    V(a(v))
}

fn knots(doc: &mut Doc, list: &[f64]) -> (u32, u32, i64) {
    let mut out: Vec<(f64, i64)> = Vec::new();
    for &k in list {
        match out.last_mut() {
            Some(l) if l.0 == k => l.1 += 1,
            _ => out.push((k, 1)),
        }
    }
    let mult = doc.list(127, out.len(), out.iter().map(|k| N(k.1)).collect());
    let set = doc.list(128, out.len(), out.iter().map(|k| F(k.0)).collect());
    (mult, set, out.len() as i64)
}

fn net(doc: &mut Doc, points: &[[f64; 4]], rational: bool, size: f64) -> u32 {
    let mut out = Vec::new();
    for p in points {
        out.extend([F(p[0] * size), F(p[1] * size), F(p[2] * size)]);
        if rational {
            out.push(F(p[3]));
        }
    }
    doc.list(45, out.len(), out)
}

pub fn b_curve(x: &mut Model, c: &NurbsCurve) -> u32 {
    let r = c.is_rational();
    let points = net(&mut x.doc, c.control_points(), r, 1e-3);
    let (mult, set, n) = knots(&mut x.doc, c.knots());
    let v = vec![
        N(c.degree() as i64),
        D(c.control_points().len() as i64),
        N(3 + r as i64),
        D(n),
        U(1),
        L(false),
        L(c.is_closed()),
        L(r),
        U(1),
        P(points),
        P(mult),
        P(set),
    ];
    let c = x.doc.add(136, v);
    x.shape(134, vec![P(c), P(0)])
}

pub fn b_surface(x: &mut Model, s: &NurbsSurface) -> u32 {
    let r = s.is_rational();
    // In the file the second index runs fastest, in the kernel the first.
    let (nu, nv) = s.counts();
    let list = s.control_points();
    let list: Vec<_> = (0..nu).flat_map(|i| (0..nv).map(move |j| list[j * nu + i])).collect();
    let points = net(&mut x.doc, &list, r, 1e-3);
    let (ku, kv) = s.knots();
    let ((um, us, un), (vm, vs, vn)) = (knots(&mut x.doc, ku), knots(&mut x.doc, kv));
    let ((du, dv), (nu, nv)) = (s.degrees(), s.counts());
    let v = vec![
        L(false),
        L(false),
        N(du as i64),
        N(dv as i64),
        D(nu as i64),
        D(nv as i64),
        U(1),
        U(1),
        D(un),
        D(vn),
        L(r),
        L(s.closed_u()),
        L(s.closed_v()),
        U(1),
        N(3 + r as i64),
        P(points),
        P(um),
        P(vm),
        P(us),
        P(vs),
    ];
    let s = x.doc.add(126, v);
    x.shape(124, vec![P(s), P(0)])
}

pub fn surface(x: &mut Model, s: &Surface) -> u32 {
    match s {
        Surface::Plane(f) => x.shape(50, vec![m(f.o), d(f.z), d(f.x)]),
        Surface::Cylinder { f, r } => x.shape(51, vec![m(f.o), d(f.z), F(r * 1e-3), d(f.x)]),
        Surface::Cone { f, r, sin, cos } => {
            x.shape(52, vec![m(f.o), d(f.z), F(r * 1e-3), F(*sin), F(*cos), d(f.x)])
        }
        Surface::Sphere { f, r } => x.shape(53, vec![m(f.o), F(r * 1e-3), d(f.z), d(f.x)]),
        Surface::Torus { f, major, minor } => {
            x.shape(54, vec![m(f.o), d(f.z), F(major * 1e-3), F(minor * 1e-3), d(f.x)])
        }
        Surface::Nurbs(s) => b_surface(x, s.surface()),
    }
}

/// Points along a curve that are so close that its direction turns little.
pub fn chart(c: &Curve, t0: f64, t1: f64, angle: f64) -> Vec<Point> {
    let n = 2000;
    let at = |i: usize| t0 + (t1 - t0) * i as f64 / n as f64;
    let mut out = vec![c.eval(t0)];
    let mut last = c.d1(t0).1.unit();
    let len = t1 - t0;
    let mut from = t0;
    for i in 1..n {
        let (p, dir) = c.d1(at(i));
        let dir = dir.unit();
        if dir.angle(last) > angle || at(i) - from > 0.34 * len {
            out.push(p);
            (last, from) = (dir, at(i));
        }
    }
    out.push(c.eval(t1));
    out
}

/// An intersection curve between two surfaces that are in the file.
pub fn between(x: &mut Model, sides: [u32; 2], points: &[Point], ring: bool) -> u32 {
    let mut v = vec![F(0.0), F(1.0), D(points.len() as i64), F(1e-5), F(0.1), NoF, NoF];
    v.extend(points.iter().map(|&q| m(q)));
    let list = x.doc.list(40, points.len(), v);
    let kind = C(if ring { b'H' } else { b'L' });
    let start = x.doc.list(41, 1, vec![kind.clone(), m(points[0])]);
    let end = x.doc.list(41, 1, vec![kind, m(points[points.len() - 1])]);
    x.shape(38, vec![P(sides[0]), P(sides[1]), P(list), P(start), P(end)])
}

fn curve(x: &mut Model, b: &Body, e: EdgeId, sides: [u32; 2], st: &Style) -> u32 {
    let e = b.edge(e);
    match &e.geom.curve {
        Curve::Line { o, d: along } => x.shape(30, vec![m(*o), d(*along)]),
        Curve::Circle { f, r } => x.shape(31, vec![m(f.o), d(f.z), d(f.x), F(r * 1e-3)]),
        Curve::Ellipse { f, a, b } => {
            x.shape(32, vec![m(f.o), d(f.z), d(f.x), F(a * 1e-3), F(b * 1e-3)])
        }
        Curve::Nurbs(c) => b_curve(x, c),
        c => {
            let points = chart(c, e.geom.t0, e.geom.t1, st.chart);
            between(x, sides, &points, e.is_ring())
        }
    }
}

/// The file of a solid.
pub fn export(b: &Body, st: &Style, r: &mut Rng) -> Doc {
    let mut x = model(b, st, r);
    x.body();
    if st.tolerant > 0.0 {
        odd::tolerant(&mut x.doc, st, r);
    }
    x.doc
}

pub fn model(b: &Body, st: &Style, r: &mut Rng) -> Model {
    let mut x = Model::new(Pose::HOME);
    let flip = |r: &mut Rng| st.senses && r.unit() < 0.5;
    let mut points = BTreeMap::new();
    for (id, v) in b.vertices() {
        points.insert(id.0, x.points.len());
        x.points.push(a(v.p));
    }
    let mut surfaces: HashMap<FaceId, (u32, bool)> = HashMap::new();
    let mut around: HashMap<u32, Vec<FaceId>> = HashMap::new();
    for (id, f) in b.faces() {
        let (s, same) = if r.unit() < st.odd {
            odd::surface(&mut x, &f.surface, b.face_bbox(id), r)
        } else {
            (surface(&mut x, &f.surface), true)
        };
        let turned = flip(r);
        if turned {
            x.doc.node(s).values[6] = C(b'-');
        }
        // The normal of the file is turned by the sense and by the form.
        surfaces.insert(id, (s, turned == same));
        for u in f.fins() {
            around.entry(u.edge.0).or_default().push(id);
        }
    }
    let mut edges = HashMap::new();
    for (id, e) in b.edges() {
        let Some(sides) = around.get(&id.0) else { continue };
        let sides = [surfaces[&sides[0]].0, surfaces[&sides[sides.len() - 1]].0];
        let mut run = true;
        let c = if r.unit() < st.odd {
            (|| odd::curve(&mut x, b, id, sides, st, r))().map(|c| {
                run = c.1;
                c.0
            })
        } else {
            None
        };
        let c = c.unwrap_or_else(|| curve(&mut x, b, id, sides, st));
        let turned = flip(r);
        if turned {
            x.doc.node(c).values[6] = C(b'-');
        }
        let ends = (!e.is_ring()).then(|| {
            let [p, q] = e.v.map(|v| points[&v.0]);
            if turned == run { [q, p] } else { [p, q] }
        });
        let turned = turned == run;
        edges.insert(id.0, (x.edges.len(), turned));
        x.edges.push(Edge { curve: c, ends });
    }
    // Each piece of the boundary with its volume, and the lump that it belongs to.
    let mut shells = b.shells();
    if st.shuffle {
        for i in (1..shells.len()).rev() {
            shells.swap(i, (r.unit() * (i + 1) as f64) as usize);
        }
    }
    let volume = |s: &Vec<FaceId>| -> f64 { s.iter().map(|&f| face_mass(b, f).volume).sum() };
    let boxes: Vec<_> = shells
        .iter()
        .map(|s| s.iter().fold(heartwood::math::Aabb::EMPTY, |a, &f| a.union(b.face_bbox(f))))
        .collect();
    let volumes: Vec<f64> = shells.iter().map(volume).collect();
    let outer: Vec<usize> = (0..shells.len()).filter(|&i| volumes[i] > 0.0).collect();
    x.shells.clear();
    for (i, s) in shells.iter().enumerate() {
        let home = if volumes[i] > 0.0 {
            i
        } else {
            let c = boxes[i].center();
            let holds = outer.iter().copied().filter(|&o| boxes[o].contains(c));
            holds.min_by(|&p, &q| volumes[p].total_cmp(&volumes[q])).unwrap_or(i)
        };
        let lump = outer.iter().position(|&o| o == home).unwrap_or(0);
        x.shells.push((lump, Vec::new()));
        for &f in s {
            let (surface, turned) = surfaces[&f];
            let face = b.face(f);
            let loops = face.loops.iter().map(|l| {
                let fin = |u: &Fin| {
                    let (e, back) = edges[&u.edge.0];
                    (e, u.fwd != back)
                };
                l.iter().map(fin).collect()
            });
            let loops = loops.collect();
            x.face(surface, face.sense != turned, loops);
        }
    }
    x
}

/// A frame somewhere, turned any way.
pub fn anywhere(r: &mut Rng, far: f64) -> Frame {
    let mut v = || Vec3::new(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
    let (o, z) = (v() * far, v().unit());
    Frame::from_zx(o, z, v())
}

/// Files with surfaces and curves that no body of the kernel has: offsets, sweeps,
/// blends, curves in surfaces, B-splines, folded rings and hollows.
pub mod odd;

/// The same model in the text of version 5059, from the 1990s. There shells do not say
/// what is material, and fins have no sense.
pub fn old(d: &Doc) -> Vec<u8> {
    let about = ": TRANSMIT FILE created by modeller version 504068";
    let mut out = format!("T{} {about}15 SCH_504068_50590 ", about.len());
    let shells: Vec<u32> = d.nodes.iter().filter(|n| n.kind == 13).map(|n| n.index).collect();
    for n in d.nodes.iter().filter(|n| n.kind != 19) {
        let v = &n.values;
        let pick = |list: &[usize]| list.iter().map(|&i| v[i].clone()).collect::<Vec<_>>();
        let values = match n.kind {
            12 => {
                let mut o = pick(&[0, 1, 2, 3, 4, 5, 7, 8, 6]);
                o.extend([D(1), P(0), P(0), P(0), D(1), P(shells[0]), P(0), P(0), P(0)]);
                o
            }
            13 => {
                let at = shells.iter().position(|&s| s == n.index).unwrap();
                let mut o = pick(&[0, 1, 2]);
                o.push(P(shells.get(at + 1).copied().unwrap_or(0)));
                o.extend(pick(&[4, 5, 6]));
                o
            }
            14 => pick(&[0, 1, 3, 4, 5, 6, 7, 8, 2, 9, 10]),
            16 => pick(&[0, 1, 3, 4, 5, 6, 2, 7, 8]),
            17 => pick(&[1, 2, 3, 4, 5, 6, 7]),
            18 => pick(&[0, 1, 2, 3, 4, 5, 6]),
            _ => v.clone(),
        };
        out += &format!("{} ", n.kind);
        if let Some(c) = n.count {
            out += &format!("{c} ");
        }
        out += &format!("{} ", n.index);
        for v in &values {
            out += &word(v);
        }
    }
    (out + "1 0 ").into_bytes()
}

/// A value as it stands in a text.
pub fn word(v: &Val) -> String {
    match v {
        P(i) => format!("{i} "),
        D(i) | N(i) | U(i) => format!("{i} "),
        C(c) => (*c as char).to_string(),
        L(x) => if *x { "T" } else { "F" }.into(),
        F(x) => format!("{x:e} "),
        V(v) => format!("{:e} {:e} {:e} ", v[0], v[1], v[2]),
        NoF | NoV => "?".into(),
    }
}

/// The solid with each of its balls and cylinders as a spline whose seam is at `from`.
pub fn as_splines(b: &Body, from: f64) -> Body {
    let bb = b.bbox();
    let mut out = Body::new();
    let v: Vec<_> = b.vertices().map(|(id, v)| (id, out.add_vertex(v.p))).collect();
    let v = |x: VertId| v.iter().find(|w| w.0 == x).map_or(VertId::NONE, |w| w.1);
    let e: Vec<_> = b.edges().map(|(id, e)| (id, out.add_edge(e.geom.clone(), e.v.map(v)))).collect();
    let all = (from, from + TAU);
    for (_, f) in b.faces() {
        let s = match &f.surface {
            Surface::Sphere { f, r } => NurbsSurface::sphere_patch(f, *r, all, (-PI / 2.0, PI / 2.0)),
            Surface::Cylinder { f, r } => {
                let z = f.to_local(bb.center()).z;
                let d = bb.diagonal();
                NurbsSurface::cylinder_patch(f, *r, all, (z - d, z + d))
            }
            _ => {
                out.add_face(Face::new(f.surface.clone(), f.sense, same_loops(f, &e)));
                continue;
            }
        };
        out.add_face(Face::new(Surface::nurbs(&s.unwrap()).unwrap(), f.sense, same_loops(f, &e)));
    }
    out
}

fn same_loops(f: &Face, e: &[(EdgeId, EdgeId)]) -> Vec<Vec<Fin>> {
    let new = |u: &Fin| Fin { edge: e.iter().find(|x| x.0 == u.edge).unwrap().1, fwd: u.fwd };
    f.loops.iter().map(|l| l.iter().map(new).collect()).collect()
}

/// A can that a plane cuts with the slope `k`, and whose upper rim a ball of radius `r` has
/// rounded. The centre of the ball moves on an ellipse.
pub fn rolled(big: f64, h: f64, k: f64, r: f64) -> Doc {
    const X: V3 = [1.0, 0.0, 0.0];
    const Y: V3 = [0.0, 1.0, 0.0];
    const Z: V3 = [0.0, 0.0, 1.0];
    let mut m = Model::new(Pose::HOME);
    let n = unit([-k, 0.0, 1.0]);
    let side = m.cylinder([0.0; 3], Z, X, big);
    let (low, top) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, h], n, Y));
    // The centres lie on a cylinder of radius 9 and on the plane moved down by 1.
    let small = big - r;
    let centre = [0.0, 0.0, h - r / n[2]];
    let slope = |q: f64| (unit([-q, 0.0, 1.0]), unit([1.0, 0.0, q]), (1.0 + q * q).sqrt());
    let (up, along, long) = slope(k);
    let path = m.ellipse(centre, up, along, small * long, small);
    let on_top = m.ellipse(add(centre, by(n, r)), up, along, small * long, small);
    // On the side the height is that of the centre, so the slope is a little less.
    let (up, along, long) = slope(k * small / big);
    let on_side = m.ellipse(centre, up, along, big * long, big);
    let mut v = vec![C(b'R'), P(side), P(top), P(path)];
    v.extend([F(-r * 1e-3), F(-r * 1e-3), F(1.0), F(1.0), P(0), P(0), P(0), P(0)]);
    let blend = m.shape(56, v);
    let foot = m.circle([0.0; 3], Z, X, big);
    let [foot, on_top, on_side] = [foot, on_top, on_side].map(|c| m.ring(c));
    m.face(side, true, vec![vec![(foot, true)], vec![(on_side, false)]]);
    m.face(low, false, vec![vec![(foot, false)]]);
    m.face(blend, true, vec![vec![(on_side, true)], vec![(on_top, false)]]);
    m.face(top, true, vec![vec![(on_top, true)]]);
    m.finish()
}

/// A file of parts in each other, each with two places for the one below it.
pub fn nested(levels: usize) -> Doc {
    let mut m = Model::new(Pose::HOME);
    m.block([0.0; 3], [1.0; 3], false);
    let mut inner = m.body();
    let mut d = m.doc;
    for k in 0..levels {
        let (top, one, two) = (d.later(), d.later(), d.later());
        let mut v = vec![D(0), P(0), P(0), P(0)];
        v.extend([0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0].map(F));
        v.extend([V([0.01 * (k + 1) as f64, 0.0, 0.0]), F(1.0), D(3), NoV]);
        let motion = d.add(100, v);
        for (i, next, motion) in [(one, two, 0), (two, 0, motion)] {
            let v = vec![D(0), P(0), U(1), P(inner), P(motion), P(top), P(next), P(0), P(0), P(0)];
            d.fill(i, 11, v);
        }
        assembly(&mut d, top, one);
        inner = top;
    }
    d
}

/// Fills in an assembly whose first instance is `first`.
pub fn assembly(d: &mut Doc, top: u32, first: u32) {
    let mut v = vec![D(1)];
    v.extend((0..7).map(|_| P(0)));
    v.extend([F(1e3), F(1e-8), P(0), P(0), P(0), U(1), P(0), U(1), P(first)]);
    d.fill(top, 10, v);
}
