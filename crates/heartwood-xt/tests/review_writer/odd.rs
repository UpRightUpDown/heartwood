//! Other ways to say the same: offsets, sweeps, blends, B-splines and trimmed curves
//! in the place of simple shapes, and edges with curves in the parameters of their
//! surfaces.

use super::*;
use heartwood::geom::nurbs::Spacing;
use heartwood::math::Aabb;
use heartwood::math::vec::vec3;

fn cs(a: f64) -> (f64, f64) {
    (a.cos(), a.sin())
}

fn line(x: &mut Model, o: Point, along: Vec3) -> u32 {
    x.shape(30, vec![m(o), d(along)])
}
fn circle(x: &mut Model, f: &Frame, r: f64) -> u32 {
    x.shape(31, vec![m(f.o), d(f.z), d(f.x), F(r * 1e-3)])
}
fn spun(x: &mut Model, profile: u32, axis: &Frame) -> u32 {
    let v = vec![P(profile), m(axis.o), d(axis.z), NoV, NoV, NoF, NoF, d(axis.x), F(1.0)];
    x.shape(68, v)
}

/// A surface in another form, and whether that has the same natural normal. A spun
/// surface has that of its profile times the motion, a swept one that of its profile
/// times the direction.
pub fn surface(x: &mut Model, s: &Surface, near: Aabb, r: &mut Rng) -> (u32, bool) {
    let any = r.unit();
    let turn = r.unit() < 0.5;
    let sign = if turn { -1.0 } else { 1.0 };
    let size = near.diagonal();
    // An offset from another surface whose sense is chosen at random.
    if any < 0.3 {
        let small = match s {
            Surface::Plane(_) | Surface::Cone { .. } => size,
            Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => *r,
            Surface::Torus { major, minor, .. } => (major - minor).min(*minor),
            Surface::Nurbs(_) => return (super::surface(x, s), true),
        };
        let by = 0.4 * small * (r.unit() - 0.5);
        let base = match s.clone() {
            Surface::Plane(f) => Surface::Plane(f.at(f.o - f.z * by)),
            Surface::Cylinder { f, r } => Surface::Cylinder { f, r: r - by },
            Surface::Sphere { f, r } => Surface::Sphere { f, r: r - by },
            Surface::Torus { f, major, minor } => Surface::Torus { f, major, minor: minor - by },
            Surface::Cone { f, r, sin, cos } => {
                let at = |r: f64| f.at(f.o + f.z * ((r - (r - by * cos)) / sin * cos * 0.0));
                let _ = at;
                // The point of the base goes along the normal, away from the axis and back.
                let (o, r) = (f.o + f.z * (by * sin), r - by * cos);
                // Keep the radius from falling below zero.
                let up = if r < 0.0 { -r * cos / sin } else { 0.0 };
                Surface::Cone { f: f.at(o + f.z * up), r: r + up * sin / cos, sin, cos }
            }
            s => s,
        };
        let base = super::surface(x, &base);
        if turn {
            x.doc.node(base).values[6] = C(b'-');
        }
        return (x.shape(60, vec![C(b'V'), L(true), P(base), F(sign * by * 1e-3), F(1.0)]), true);
    }
    match s {
        Surface::Plane(f) if any < 0.5 => {
            let (c, s) = cs(TAU * r.unit());
            let along = f.x * c + f.y * s;
            let by = f.z.cross(along) * sign;
            let l = line(x, f.o, along);
            (x.shape(67, vec![P(l), d(by), F(1.0)]), !turn)
        }
        Surface::Plane(f) if any < 0.6 => {
            // A line turned about an axis that it is square to.
            let axis = Frame { z: f.z * sign, y: f.y * sign, ..f.at(f.o - f.x * (3.0 * size)) };
            let l = line(x, f.o, f.x);
            // Along x times the motion, which is y or -y.
            (spun(x, l, &axis), !turn)
        }
        Surface::Cylinder { f, r: q } if any < 0.45 => {
            let c = circle(x, f, *q);
            (x.shape(67, vec![P(c), d(f.z * sign), F(1.0)]), !turn)
        }
        Surface::Cylinder { f, r: q } if any < 0.6 => {
            let l = line(x, f.o + f.y * *q, f.z * sign);
            // z times the motion about z points to the axis.
            (spun(x, l, f), turn)
        }
        Surface::Cylinder { f, r: q } if any < 0.75 => {
            let spine = line(x, f.o, f.z * sign);
            (blend(x, f, spine, *q, turn), true)
        }
        Surface::Torus { f, major, minor } if any < 0.6 => {
            let up = Frame { o: f.o + f.x * *major, x: f.x, y: f.z, z: f.x.cross(f.z) };
            let c = circle(x, &up, *minor);
            (spun(x, c, f), false)
        }
        Surface::Torus { f, major, minor } if any < 0.8 => {
            let spine = circle(x, f, *major);
            (blend(x, f, spine, *minor, turn), true)
        }
        Surface::Cone { f, r: q, sin, cos } if any < 0.7 => {
            let l = line(x, f.o + f.x * *q, (f.z * *cos + f.x * *sin) * sign);
            (spun(x, l, f), turn)
        }
        Surface::Sphere { f, r: q } if any < 0.6 => {
            let up = Frame { o: f.o, x: f.x, y: f.z, z: f.x.cross(f.z) };
            let Ok(half) = NurbsCurve::arc(&up, *q, -PI / 2.0, PI / 2.0) else {
                return (super::surface(x, s), true);
            };
            let c = b_curve(x, &half);
            (spun(x, c, f), false)
        }
        s => {
            let Some(p) = patch(s, near, r) else { return (super::surface(x, s), true) };
            (b_surface(x, &p), true)
        }
    }
}

fn blend(x: &mut Model, f: &Frame, spine: u32, r: f64, turn: bool) -> u32 {
    let sides =
        [f.x, f.y].map(|n| super::surface(x, &Surface::Plane(Frame::from_z(f.o + n * r, n))));
    let by = F(if turn { -r } else { r } * 1e-3);
    let mut v = vec![C(b'R'), P(sides[0]), P(sides[1]), P(spine), by.clone(), by, F(1.0), F(1.0)];
    v.extend([P(0), P(0), P(0), P(0)]);
    x.shape(56, v)
}

/// The surface as a B-spline that covers a box, with its seam anywhere.
fn patch(s: &Surface, near: Aabb, r: &mut Rng) -> Option<NurbsSurface> {
    let from = TAU * r.unit();
    let round = (from, from + TAU);
    let corners: Vec<Point> = (0..8)
        .map(|i| {
            let pick = |k: usize, a: f64, b: f64| if i >> k & 1 == 1 { b } else { a };
            vec3(
                pick(0, near.min.x, near.max.x),
                pick(1, near.min.y, near.max.y),
                pick(2, near.min.z, near.max.z),
            )
        })
        .collect();
    let range = |g: &dyn Fn(Point) -> f64| {
        let r = corners.iter().map(|&p| g(p));
        let r = r.fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x)));
        let pad = 0.01 * (r.1 - r.0) + 1e-3 * near.diagonal();
        (r.0 - pad, r.1 + pad)
    };
    match s {
        Surface::Plane(f) => {
            NurbsSurface::plane_patch(f, range(&|p| f.to_local(p).x), range(&|p| f.to_local(p).y))
        }
        Surface::Cylinder { f, r } => {
            NurbsSurface::cylinder_patch(f, *r, round, range(&|p| f.to_local(p).z))
        }
        Surface::Cone { f, r, sin, cos } => {
            let (lo, hi) = range(&|p| f.to_local(p).z);
            // Not beyond the tip.
            let tip = -r * cos / sin;
            NurbsSurface::cone_patch(f, *r, sin.atan2(*cos), round, (lo.max(tip), hi))
        }
        Surface::Sphere { f, r } => NurbsSurface::sphere_patch(f, *r, round, (-PI / 2.0, PI / 2.0)),
        Surface::Torus { f, major, minor } => {
            NurbsSurface::torus_patch(f, *major, *minor, round, (1.0, 1.0 + TAU))
        }
        Surface::Nurbs(_) => return None,
    }
    .ok()
}

fn trimmed(x: &mut Model, basis: u32, ends: [Point; 2], at: [f64; 2]) -> u32 {
    x.shape(133, vec![P(basis), m(ends[0]), m(ends[1]), F(at[0]), F(at[1])])
}

/// The curve of an edge in another form, and whether that runs the same way.
pub fn curve(
    x: &mut Model,
    b: &Body,
    e: EdgeId,
    sides: [u32; 2],
    st: &Style,
    r: &mut Rng,
) -> Option<(u32, bool)> {
    let edge = b.edge(e);
    let g = &edge.geom;
    let any = r.unit();
    let ends = [g.start(), g.end()];
    if any < 0.3 {
        // As it is, but trimmed.
        let c = super::curve(x, b, e, sides, st);
        let k = if matches!(g.curve, Curve::Line { .. }) { 1e-3 } else { 1.0 };
        // In all 5,956 such curves of the real files whose basis has a negative sense,
        // the trimmed curve runs against the parameter of its basis.
        if any < 0.15 {
            x.doc.node(c).values[6] = C(b'-');
            let [a, b] = ends;
            return Some((trimmed(x, c, [b, a], [g.t1 * k, g.t0 * k]), false));
        }
        return Some((trimmed(x, c, ends, [g.t0 * k, g.t1 * k]), true));
    }
    let (f, p, q) = match &g.curve {
        Curve::Circle { f, r } => (*f, *r, *r),
        Curve::Ellipse { f, a, b } => (*f, *a, *b),
        Curve::Line { o, d } if any < 0.6 => {
            // Twice as long as the edge, so that the vertices cut it.
            let len = 0.5 * (g.t1 - g.t0);
            let c = NurbsCurve::line(*o + *d * (g.t0 - len), *o + *d * (g.t1 + len), 0.0, 1.0);
            let back = any < 0.45;
            let c = c.ok()?;
            return Some((b_curve(x, &if back { c.reversed() } else { c }), !back));
        }
        _ => return None,
    };
    if any < 0.45 && !edge.is_ring() {
        // Exactly the part that the edge uses.
        let c = NurbsCurve::ellipse_arc(&f, p, q, g.t0, g.t1).ok()?;
        let back = any < 0.37;
        return Some((b_curve(x, &if back { c.reversed() } else { c }), !back));
    }
    if any < 0.8 {
        // All of it, with its ends anywhere, so that an edge can run over them.
        let from = TAU * r.unit();
        let c = NurbsCurve::ellipse_arc(&f, p, q, from, from + TAU).ok()?;
        let back = any < 0.6;
        return Some((b_curve(x, &if back { c.reversed() } else { c }), !back));
    }
    // Between its surfaces.
    if edge.is_ring() {
        let points = chart(&g.curve, g.t0, g.t1, st.chart);
        return Some((between(x, sides, &points, true), true));
    }
    let points = chart(&g.curve, g.t0, g.t1, st.chart);
    Some((between(x, sides, &points, false), true))
}

/// Gives some edges a curve in the parameters of each of their surfaces, in the place
/// of one in space.
pub fn tolerant(doc: &mut Doc, st: &Style, r: &mut Rng) {
    let edges: Vec<u32> = doc.nodes.iter().filter(|n| n.kind == 16).map(|n| n.index).collect();
    for e in edges {
        if r.unit() < st.tolerant {
            let _ = one_tolerant(doc, e);
        }
    }
}

fn pointer(v: &Val) -> u32 {
    if let P(i) = v { *i } else { 0 }
}
fn real(v: &Val) -> f64 {
    if let F(x) = v { *x } else { f64::NAN }
}
fn vector(v: &Val) -> Vec3 {
    let V(v) = v else { return vec3(f64::NAN, 0.0, 0.0) };
    vec3(v[0], v[1], v[2])
}

/// A curve of the file as points in metres along the edge.
fn sampled(doc: &mut Doc, curve: u32, ends: Option<[Vec3; 2]>, n: usize) -> Option<Vec<Vec3>> {
    let c = doc.node(curve).clone();
    let along = matches!(c.values[6], C(b'+'));
    match c.kind {
        30 => {
            let [a, b] = ends?;
            Some((0..=n).map(|i| a.lerp(b, i as f64 / n as f64)).collect())
        }
        31 | 32 => {
            let f =
                Frame::from_zx(vector(&c.values[7]), vector(&c.values[8]), vector(&c.values[9]));
            let (a, b) = (real(&c.values[10]), real(&c.values[if c.kind == 31 { 10 } else { 11 }]));
            let angle = |p: Vec3| {
                let q = f.to_local(p);
                (q.y / b).atan2(q.x / a)
            };
            let (t0, t1) = match ends {
                None => (0.0, if along { TAU } else { -TAU }),
                Some([p, q]) => {
                    let (t0, mut t1) = (angle(p), angle(q));
                    if along {
                        while t1 <= t0 {
                            t1 += TAU;
                        }
                    } else {
                        while t1 >= t0 {
                            t1 -= TAU;
                        }
                    }
                    (t0, t1)
                }
            };
            let at = |i: usize| {
                let t = t0 + (t1 - t0) * i as f64 / n as f64;
                f.o + f.x * (a * t.cos()) + f.y * (b * t.sin())
            };
            Some((0..=n).map(at).collect())
        }
        _ => None,
    }
}

fn one_tolerant(doc: &mut Doc, e: u32) -> Option<()> {
    let edge = doc.node(e).clone();
    let first = pointer(&edge.values[3]);
    let curve = pointer(&edge.values[6]);
    let mut made = Vec::new();
    for fin in [first, pointer(&doc.node(first).values[5])] {
        let f = doc.node(fin).clone();
        let fwd = matches!(f.values[9], C(b'+'));
        let back = doc.node(pointer(&f.values[3])).clone();
        let (p, q) = (pointer(&back.values[4]), pointer(&f.values[4]));
        let ends = (p != 0).then(|| {
            [p, q].map(|v| {
                let at = pointer(&doc.node(v).values[5]);
                vector(&doc.node(at).values[5])
            })
        });
        // From the fin to the direction of the edge.
        let ends = ends.map(|[a, b]| if fwd { [a, b] } else { [b, a] });
        // In all 1,604 such edges of the real files each curve runs along its fin.
        let mut points = sampled(doc, curve, ends, 96)?;
        let mut ends = ends;
        if !fwd {
            points.reverse();
            ends = ends.map(|[a, b]| [b, a]);
        }
        let face = pointer(&doc.node(pointer(&f.values[1])).values[3]);
        let surface = pointer(&doc.node(face).values[7]);
        let s = doc.node(surface).clone();
        let v = |i: usize| vector(&s.values[i]);
        let (f, w) = match s.kind {
            50 => (Frame::from_zx(v(7), v(8), v(9)), 0.0),
            51 => (Frame::from_zx(v(7), v(8), v(10)), 0.0),
            53 => (Frame::from_zx(v(7), v(9), v(10)), real(&s.values[8])),
            54 => (Frame::from_zx(v(7), v(8), v(11)), real(&s.values[9])),
            _ => return None,
        };
        let mut flat: Vec<Vec3> = Vec::new();
        for p in points {
            let q = f.to_local(p);
            let u = q.y.atan2(q.x);
            let mut new = match s.kind {
                50 => vec3(q.x, q.y, 0.0),
                51 => vec3(u, q.z, 0.0),
                53 => vec3(u, (q.z / w).clamp(-1.0, 1.0).asin(), 0.0),
                _ => vec3(u, q.z.atan2(q.x.hypot(q.y) - w), 0.0),
            };
            // Without jumps, also over a seam.
            if let Some(l) = flat.last() {
                if s.kind != 50 {
                    new.x += TAU * ((l.x - new.x) / TAU).round();
                }
                if s.kind == 54 {
                    new.y += TAU * ((l.y - new.y) / TAU).round();
                }
                if l.dist(new) > 1.0 && s.kind != 50 {
                    return None;
                }
            }
            flat.push(new);
        }
        let c = NurbsCurve::interpolate(&flat, 3, Spacing::Chord, (None, None)).ok()?;
        made.push((fin, surface, c, ends));
    }
    for (fin, surface, c, ends) in made {
        // Two coordinates for each control point.
        let list: Vec<Val> = c.control_points().iter().flat_map(|h| [F(h[0]), F(h[1])]).collect();
        let n = c.control_points().len();
        let points = doc.list(45, list.len(), list);
        let (mult, set, k) = knots(doc, c.knots());
        let (deg, count) = (N(c.degree() as i64), D(n as i64));
        let (no, yes) = (L(false), U(1));
        let v = vec![
            deg,
            count,
            N(2),
            D(k),
            yes.clone(),
            no.clone(),
            no.clone(),
            no,
            yes,
            P(points),
            P(mult),
            P(set),
        ];
        let c2 = doc.add(136, v);
        let head = || vec![D(0), P(0), P(0), P(0), P(0), P(0), C(b'+')];
        let mut v = head();
        v.extend([P(c2), P(0)]);
        let flat = doc.add(134, v);
        let mut v = head();
        v.extend([P(surface), P(flat), P(0), NoF]);
        let on = doc.add(137, v);
        let (lo, hi) = c.domain();
        let mut v = head();
        let end = |i: usize| ends.map_or(NoV, |e| V(a(e[i])));
        v.extend([P(on), end(0), end(1), F(lo), F(hi)]);
        let cut = doc.add(133, v);
        doc.node(fin).values[7] = P(cut);
    }
    let edge = doc.node(e);
    edge.values[6] = P(0);
    edge.values[2] = F(1e-7);
    Some(())
}
