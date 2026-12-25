//! Profiles turned about an axis in their plane.

use super::profile::{EXACT, Profile, Segment, Shape, Wire, dist, perp};
use super::section::{Cut, Rim, arc, fin, on_axis};
use super::{SweepError, carrier, limits, section, spline};
use crate::geom::Surface;
use crate::math::vec::vec2;
use crate::math::{Frame, Point, Vec2, Vec3, sin_cos};
use crate::topo::{Body, EdgeGeom, EdgeId, Face, Fin, VertId};
use crate::{REACH, TOL};
use smallvec::SmallVec;
use std::f64::consts::TAU;
use std::sync::Arc;

/// Turns a profile by `angle` radians about the axis through `origin` along
/// `axis`, right-handed for positive angles.
///
/// The axis must lie in the plane of the profile, and the profile on one side of
/// it. The profile may touch the axis along segments or at corners. Those
/// segments sweep out nothing, and the body is closed there. In a whole turn, a
/// full circle may touch it too. A curve that ends on the axis needs an angle of at least
/// 0.0011, and as much left to a whole turn, unless it is an arc around a point of the
/// axis.
pub fn revolve(p: &Profile, origin: Point, axis: Vec3, angle: f64) -> Result<Body, SweepError> {
    if !(angle.is_finite() && angle != 0.0 && angle.abs() <= TAU + 1e-9) {
        return Err(SweepError::BadAngle);
    }
    limits::starts_within_reach(p)?;
    let f = &p.frame;
    let (o, d) = (f.to_local(origin), f.dir_to_local(axis.unit()));
    let size = p.segs.iter().fold(0.0, |m: f64, s| {
        let b = s.bounds();
        m.max((b.min - o).norm()).max((b.max - o).norm())
    });
    if !(o.is_finite() && d.norm() > 0.5 && d.z.abs() * size <= EXACT && o.z.abs() <= EXACT) {
        return Err(SweepError::BadAxis);
    }
    if size > 4.0 * REACH {
        return Err(SweepError::TooFar);
    }
    let (o, y) = (vec2(o.x, o.y), vec2(d.x, d.y));
    let mut y = y / y.norm();
    let mut angle = angle;
    // Seen with the axis upwards, the profile must be on the right.
    let side = |y: Vec2, sign: f64| {
        let x = -perp(y) * sign;
        p.segs.iter().map(|s| (s.farthest(x) - o).dot(x)).fold(f64::NEG_INFINITY, f64::max)
    };
    if side(y, -1.0) > side(y, 1.0) {
        (y, angle) = (-y, -angle);
    }
    let x = -perp(y);
    let mut segs: Vec<Segment> = p.segs.iter().map(|s| s.seen_from(o, x, y)).collect();
    let whole = (TAU - angle.abs()) * reach(&segs) <= EXACT;
    settle(&mut segs, whole)?;
    if let Some(s) = segs.iter().rfind(|s| whole && beside_axis(s).is_some()) {
        // The circle has moved, and a hole that touches the axis meets its outline.
        limits::still_a_profile(&segs, &p.wires).map_err(|_| SweepError::TouchesAxis(s.id))?;
    }
    let to_world = |d: Vec2| f.x * d.x + f.y * d.y;
    let start = Frame { o: f.o + to_world(o), x: to_world(x), y: to_world(y), z: f.z };
    if whole {
        return limits::within_reach(full(&segs, &p.wires, &start)?);
    }
    // Turning against the axis is the same as starting at the far end.
    let start = if angle < 0.0 { turned(&start, angle) } else { start };
    limits::within_reach(partial(&segs, &p.wires, &start, angle.abs())?)
}

/// The frame turned about its y axis.
fn turned(f: &Frame, angle: f64) -> Frame {
    let (s, c) = sin_cos(angle);
    // Right-handed about y, x goes towards -z.
    let x = f.x * c - f.z * s;
    Frame { o: f.o, x, y: f.y, z: x.cross(f.y) }
}

/// Puts corners that are next to the axis `x = 0` right on it, and refuses
/// segments beyond it. A full circle may touch the axis when the turn is a `whole`
/// one, which makes a ring without a hole. It is then moved to touch it exactly.
fn settle(segs: &mut [Segment], whole: bool) -> Result<(), SweepError> {
    for s in segs.iter_mut() {
        if s.farthest(vec2(-1.0, 0.0)).x < -TOL {
            return Err(SweepError::CrossesAxis(s.id));
        }
        if let Some(circle) = beside_axis(s).filter(|_| whole) {
            *s = circle;
            continue;
        }
        let snap = |p: Vec2| if p.x <= TOL { vec2(0.0, p.y) } else { p };
        let (a, b) = (snap(s.a), snap(s.b));
        if (a, b) == (s.a, s.b) {
            continue;
        }
        if s.is_ring() {
            return Err(SweepError::TouchesAxis(s.id));
        }
        *s = s.with_ends(a, b).ok_or(SweepError::TooThin(s.id))?;
    }
    let fine = |s: &Segment| s.is_line() || whole && beside_axis(s).is_some() || clear(s, TOL);
    match segs.iter().find(|s| !fine(s)) {
        Some(s) => Err(SweepError::TouchesAxis(s.id)),
        None => Ok(()),
    }
}

/// A full circle that comes as close as `TOL` to the axis `x = 0`, moved so that its
/// centre is exactly one radius from it.
fn beside_axis(s: &Segment) -> Option<Segment> {
    let Shape::Arc { c, r, sweep } = s.shape else { return None };
    if !s.is_ring() || (c.x - r).abs() > TOL {
        return None;
    }
    let a = vec2((s.a.x + r - c.x).max(0.0), s.a.y);
    Some(Segment { a, b: a, shape: Shape::Arc { c: vec2(r, c.y), r, sweep }, id: s.id })
}

/// Whether a segment comes closer than `room` to the axis `x = 0` only next to ends
/// on it, and leaves it at an angle there. Then the control points of small enough
/// pieces are farther than `room` from the axis, or within a wedge that starts at
/// such an end.
fn clear(s: &Segment, room: f64) -> bool {
    const SLOPE: f64 = 1e-3;
    let off = |p: Vec2| {
        let beside = |e: Vec2| e.x == 0.0 && p.x >= SLOPE * dist(p, e);
        p.x > room || beside(s.a) || beside(s.b)
    };
    let mut todo: Vec<(spline::Net, u32)> =
        spline::nets_of(s).into_iter().map(|n| (n, 0)).collect();
    while let Some((net, depth)) = todo.pop() {
        if net.iter().all(|h| off(spline::place(h))) {
            continue;
        }
        // No piece as small as this one can bend away from the axis.
        if depth == 40 {
            return false;
        }
        todo.extend(spline::halves(&net).map(|n| (n, depth + 1)));
    }
    true
}

fn wall(s: &Segment, f: &Frame) -> Result<carrier::Wall, SweepError> {
    carrier::revolved(s, f)
}

/// A whole turn. Corners become rings, and corners on the axis nothing.
pub(super) fn full(segs: &[Segment], wires: &[Wire], f: &Frame) -> Result<Body, SweepError> {
    let mut b = Body::new();
    let mut rings: Vec<EdgeId> = Vec::with_capacity(segs.len());
    for s in segs {
        rings.push(if s.is_ring() || s.a.x == 0.0 {
            EdgeId::NONE
        } else {
            let g = Frame { o: f.o + f.y * s.a.y, x: f.x, y: -f.z, z: f.y };
            let e = arc(g, s.a.x, TAU, Point::ZERO, Point::ZERO);
            b.add_edge(Arc::new(e), [VertId::NONE; 2])
        });
    }
    for w in wires {
        for k in w.range().filter(|&k| !on_axis(&segs[k])) {
            let over = wall(&segs[k], f)?;
            let (e0, e1) = (rings[k], rings[w.next(k)]);
            let loops: [&[Fin]; 2] = [&[fin(e0, true)], &[fin(e1, false)]];
            let (from, to) = (e0.is_none() as usize, 1 + e1.is_some() as usize);
            section::wall(&mut b, over, loops.get(from..to).unwrap_or(&[]));
        }
    }
    Ok(b)
}

/// Where a free-form wall ends on the axis, the chart of its face takes two ends that are
/// closer than 1e-3 radians for one (`join` in `topo/chart.rs`). A face between such ends
/// would be empty. This is a little more than that.
const AT_A_TIP: f64 = 1.1e-3;

/// A turn by less than a whole one, from the frame `f` on.
fn partial(segs: &[Segment], wires: &[Wire], f: &Frame, angle: f64) -> Result<Body, SweepError> {
    // Both ends must be apart all along a segment, but for where it starts or ends on
    // the axis. A line is closest to it at a corner.
    let room = TOL / angle.min(TAU - angle);
    let thick = |s: &Segment| {
        let corners = [s.a.x, s.b.x].into_iter().all(|x| x == 0.0 || limits::turns(x, angle));
        let far = limits::turns(s.farthest(vec2(1.0, 0.0)).x, angle);
        // This was asked with `TOL` before.
        corners && far && (s.is_line() || room <= TOL || clear(s, room))
    };
    if let Some(s) = segs.iter().find(|s| !on_axis(s) && !thick(s)) {
        return Err(SweepError::TooThin(s.id));
    }
    let end = turned(f, angle);
    let mut b = Body::new();
    let half = (angle - std::f64::consts::PI).abs() * reach(segs) <= EXACT;
    if half && segs.iter().any(on_axis) && wires.iter().all(|w| plain(segs, w)) {
        return half_turn(segs, wires, f, &end, b);
    }
    let r0 = Rim::new(&mut b, segs, wires, &Cut::square(*f));
    let r1 = Rim::sharing(&mut b, segs, wires, &Cut::square(end), Some(&r0));
    let ways = ways(&mut b, segs, f, angle, |k| [r0.verts[k], r1.verts[k]]);
    for w in wires {
        for k in w.range().filter(|&k| !on_axis(&segs[k])) {
            let over = wall(&segs[k], f)?;
            let tip = over.0.free().is_some_and(|s| !s.poles().is_empty());
            if tip && angle.min(TAU - angle) < AT_A_TIP {
                return Err(SweepError::TooThin(segs[k].id));
            }
            let (e0, e1) = (r0.edges[k], r1.edges[k]);
            if segs[k].is_ring() {
                section::wall(&mut b, over, &[&[fin(e0, false)], &[fin(e1, true)]]);
                continue;
            }
            let mut around: SmallVec<[Fin; 4]> = SmallVec::new();
            around.push(fin(e0, false));
            around.extend(along(ways[k], true));
            around.push(fin(e1, true));
            around.extend(along(ways[w.next(k)], false));
            section::wall(&mut b, over, &[&around]);
        }
    }
    r0.cap(&mut b, wires, *f, true);
    r1.cap(&mut b, wires, end.flipped(), false);
    Ok(b)
}

fn along(e: EdgeId, fwd: bool) -> Option<Fin> {
    e.is_some().then_some(fin(e, fwd))
}

fn reach(segs: &[Segment]) -> f64 {
    segs.iter().map(|s| s.farthest(vec2(1.0, 0.0)).x).fold(0.0, f64::max)
}

/// The arcs on which the corners go around the axis.
fn ways(
    b: &mut Body,
    segs: &[Segment],
    f: &Frame,
    angle: f64,
    ends: impl Fn(usize) -> [VertId; 2],
) -> Vec<EdgeId> {
    let mut out = Vec::with_capacity(segs.len());
    for (k, s) in segs.iter().enumerate() {
        out.push(if s.is_ring() || s.a.x == 0.0 {
            EdgeId::NONE
        } else {
            let v = ends(k);
            let g = Frame { o: f.o + f.y * s.a.y, x: f.x, y: -f.z, z: f.y };
            let e = arc(g, s.a.x, angle, b.vertex(v[0]).p, b.vertex(v[1]).p);
            b.add_edge(Arc::new(e), v)
        });
    }
    out
}

/// Whether a wire only meets the axis at the ends of segments that lie on it.
fn plain(segs: &[Segment], w: &Wire) -> bool {
    w.range().all(|k| {
        let j = w.next(k);
        segs[j].a.x != 0.0 || on_axis(&segs[k]) != on_axis(&segs[j])
    })
}

/// Half a turn of a profile with an edge on the axis. Both caps lie in one plane
/// and meet along that edge, so they are one face. A segment that runs straight
/// through the axis there, seen with its image, gives one edge.
fn half_turn(
    segs: &[Segment],
    wires: &[Wire],
    f: &Frame,
    end: &Frame,
    mut b: Body,
) -> Result<Body, SweepError> {
    let cuts = [Cut::square(*f), Cut::square(*end)];
    // Segments whose image goes on from them through the axis, by the end on it.
    let through = |k: usize| -> Option<bool> {
        let s = &segs[k];
        let flat = match s.shape {
            Shape::Line => (s.a.y - s.b.y).abs() <= EXACT,
            Shape::Arc { c, .. } => c.x.abs() <= EXACT,
            Shape::Ellipse { .. } | Shape::Spline(_) => false,
        };
        (flat && !on_axis(s) && (s.a.x == 0.0 || s.b.x == 0.0)).then_some(s.a.x == 0.0)
    };
    let mut before = vec![0; segs.len()];
    for w in wires {
        for k in w.range() {
            before[w.next(k)] = k;
        }
    }
    // Corners. One on the axis is left out when the edges there become one.
    let mut verts = [vec![VertId::NONE; segs.len()], vec![VertId::NONE; segs.len()]];
    for (k, s) in segs.iter().enumerate().filter(|(_, s)| !s.is_ring()) {
        if s.a.x > 0.0 {
            for i in 0..2 {
                verts[i][k] = b.add_vertex(cuts[i].at(s.a));
            }
        } else if through(k).is_none() && through(before[k]).is_none() {
            verts[0][k] = b.add_vertex(cuts[0].at(s.a));
            verts[1][k] = verts[0][k];
        }
    }
    let ways = ways(&mut b, segs, f, std::f64::consts::PI, |k| [verts[0][k], verts[1][k]]);
    // The edges of the cap: those of the profile, those of its image, or one for
    // both, which runs from the profile to the image.
    let mut edges = [vec![EdgeId::NONE; segs.len()], vec![EdgeId::NONE; segs.len()]];
    let mut loops: Vec<Vec<Fin>> = Vec::new();
    for w in wires {
        for k in w.range().filter(|&k| !on_axis(&segs[k])) {
            let (s, j) = (&segs[k], w.next(k));
            let Some(from_axis) = through(k) else {
                for i in 0..2 {
                    let (u, v) = (verts[i][k], verts[i][j]);
                    let at = |v: VertId| if v.is_none() { Point::ZERO } else { b.vertex(v).p };
                    let g = cuts[i].edge(s, at(u), at(v));
                    edges[i][k] = b.add_edge(Arc::new(g), [u, v]);
                }
                continue;
            };
            let (g, v) = joined(s, from_axis, f, &b, [&verts[0], &verts[1]], k, j);
            edges[0][k] = b.add_edge(Arc::new(g), v);
        }
        if w.range().any(|k| on_axis(&segs[k])) {
            // Each run between two stretches on the axis closes with its image.
            for from in w.range().filter(|&k| on_axis(&segs[before[k]]) && !on_axis(&segs[k])) {
                let mut run = vec![from];
                while !on_axis(&segs[w.next(run[run.len() - 1])]) {
                    run.push(w.next(run[run.len() - 1]));
                }
                let mut l: Vec<Fin> = Vec::with_capacity(2 * run.len());
                // An edge for both halves runs with the wire when it goes to
                // the axis. It comes up once, from the half it is met in first.
                for &k in &run {
                    match through(k) {
                        Some(true) if run.len() > 1 => {}
                        t => l.push(fin(edges[0][k], t != Some(true))),
                    }
                }
                for &k in run.iter().rev() {
                    match through(k) {
                        Some(false) => {}
                        Some(true) if run.len() == 1 => {}
                        Some(true) => l.push(fin(edges[0][k], false)),
                        None => l.push(fin(edges[1][k], false)),
                    }
                }
                loops.push(l);
            }
        } else {
            loops.push(w.range().map(|k| fin(edges[0][k], true)).collect());
            loops.push(w.range().rev().map(|k| fin(edges[1][k], false)).collect());
        }
        for k in w.range().filter(|&k| !on_axis(&segs[k])) {
            let over = wall(&segs[k], f)?;
            let mut around: SmallVec<[Fin; 4]> = SmallVec::new();
            match through(k) {
                None => {
                    if segs[k].is_ring() {
                        let (e0, e1) = (fin(edges[0][k], false), fin(edges[1][k], true));
                        section::wall(&mut b, over, &[&[e0], &[e1]]);
                        continue;
                    }
                    around.push(fin(edges[0][k], false));
                    around.extend(along(ways[k], true));
                    around.push(fin(edges[1][k], true));
                }
                Some(from_axis) => {
                    around.extend(along(ways[k], true));
                    around.push(fin(edges[0][k], from_axis));
                }
            }
            around.extend(along(ways[w.next(k)], false));
            section::wall(&mut b, over, &[&around]);
        }
    }
    // Lumps that do not touch each other each need a face of their own.
    let mut loops = loops.into_iter();
    for region in section::regions(wires) {
        let runs = |w: &Wire| w.range().filter(|&k| on_axis(&segs[k])).count();
        let touches = region.iter().any(|w| runs(w) > 0);
        let count: usize = region.iter().map(|w| if runs(w) > 0 { runs(w) } else { 2 }).sum();
        let mine: Vec<Vec<Fin>> = loops.by_ref().take(count).collect();
        if touches {
            b.add_face(Face::new(Surface::Plane(*f), true, mine));
        } else {
            // The profile's loops and those of its image alternate.
            for i in 0..2 {
                let own = mine.iter().skip(i).step_by(2).cloned();
                b.add_face(Face::new(Surface::Plane(*f), true, own));
            }
        }
    }
    Ok(b)
}

/// The edge that a segment through the axis makes with its image, from the
/// corner on the profile to the one on the image. A half circle from the axis to
/// the axis gives a ring.
fn joined(
    s: &Segment,
    from_axis: bool,
    f: &Frame,
    b: &Body,
    verts: [&[VertId]; 2],
    k: usize,
    j: usize,
) -> (EdgeGeom, [VertId; 2]) {
    let outer = if from_axis { j } else { k };
    let v = [verts[0][outer], verts[1][outer]];
    let Shape::Arc { c, r, sweep } = s.shape else {
        return (super::section::line(b.vertex(v[0]).p, b.vertex(v[1]).p), v);
    };
    // The loop runs from the profile over the pole to the image.
    let p = if from_axis { s.b } else { s.a };
    let way = if from_axis { -sweep.signum() } else { sweep.signum() };
    let x = (p - c) / r;
    let up = perp(x) * way;
    let dir = |d: Vec2| f.x * d.x + f.y * d.y;
    let g = Frame { o: f.o + dir(c), x: dir(x), y: dir(up), z: f.z * way };
    if s.a.x == 0.0 && s.b.x == 0.0 {
        return (arc(g, r, TAU, Point::ZERO, Point::ZERO), [VertId::NONE; 2]);
    }
    let (from, to) = (b.vertex(v[0]).p, b.vertex(v[1]).p);
    (arc(g, r, 2.0 * sweep.abs(), from, to), v)
}
