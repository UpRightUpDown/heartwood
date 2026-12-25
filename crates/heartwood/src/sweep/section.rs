//! A profile placed in space, and the edges and caps that come from it.

use super::carrier::Wall;
use super::profile::{EXACT, Segment, Shape, Wire, perp};
use super::spline;
use crate::geom::{Curve, Surface};
use crate::math::{Aabb, Frame, Point, Vec2, Vec3, atan2, sin_cos};
use crate::topo::{Body, EdgeGeom, EdgeId, Face, Fin, Loop, VertId};
use smallvec::SmallVec;
use std::f64::consts::TAU;
use std::sync::Arc;

#[inline]
pub(super) fn fin(edge: EdgeId, fwd: bool) -> Fin {
    Fin { edge, fwd }
}

/// Adds the face over a segment, with a slice of fins for each loop.
#[inline]
pub(super) fn wall(b: &mut Body, (surface, sense): Wall, loops: &[&[Fin]]) {
    b.add_face(Face::with_loops(surface, sense, loops.iter().map(|&l| Loop::from(l))));
}

/// A plane cut through a sweep. The point `(x, y)` of the profile lands on
/// `o + x X + y Y + (x g.x + y g.y) Z`. A cut square to the sweep has `g = 0`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cut {
    pub f: Frame,
    pub g: Vec2,
}

impl Cut {
    pub fn square(f: Frame) -> Cut {
        Cut { f, g: Vec2::default() }
    }
    pub fn is_square(&self) -> bool {
        self.g == Vec2::default()
    }

    #[inline]
    pub fn dir(&self, d: Vec2) -> Vec3 {
        let v = self.f.x * d.x + self.f.y * d.y;
        if self.is_square() { v } else { v + self.f.z * self.g.dot(d) }
    }
    #[inline]
    pub fn at(&self, p: Vec2) -> Point {
        self.f.o + self.dir(p)
    }

    /// Frame of the plane, with `z` on the side of the sweep's direction.
    pub fn plane(&self) -> Frame {
        if self.is_square() {
            return self.f;
        }
        let z = self.f.z - self.f.x * self.g.x - self.f.y * self.g.y;
        Frame::from_zx(self.f.o, z, self.f.x)
    }

    /// The curve of a segment and its range. It runs the way the segment does.
    pub fn curve(&self, s: &Segment) -> (Curve, f64, f64) {
        match s.shape {
            Shape::Spline(ref c) => {
                let c = spline::mapped(c, |p| self.at(p));
                let (t0, t1) = c.domain();
                (Curve::Nurbs(Arc::new(c)), t0, t1)
            }
            Shape::Line => {
                let (p, q) = (self.at(s.a), self.at(s.b));
                (Curve::line(p, q), 0.0, p.dist(q))
            }
            Shape::Arc { c, r, sweep } if self.is_square() => {
                let (x, way) = ((s.a - c) / r, sweep.signum());
                let f = Frame {
                    o: self.at(c),
                    x: self.dir(x),
                    y: self.dir(perp(x) * way),
                    z: self.f.z * way,
                };
                (Curve::Circle { f, r }, 0.0, sweep.abs())
            }
            Shape::Arc { c, r, sweep } => self.conic(c, (s.a - c) / r, r, r, 0.0, sweep),
            Shape::Ellipse { c, u, a, b, from, sweep } => self.conic(c, u, a, b, from, sweep),
        }
    }

    fn conic(&self, c: Vec2, u: Vec2, a: f64, b: f64, from: f64, sweep: f64) -> (Curve, f64, f64) {
        // The curve is c + p cos t + q sin t. The axes of the ellipse are where
        // the distance from the centre is largest and smallest.
        let way = sweep.signum();
        let (p, q) = (self.dir(u * a), self.dir(perp(u) * (b * way)));
        let top = 0.5 * atan2(2.0 * p.dot(q), p.norm2() - q.norm2());
        let (sn, cs) = sin_cos(top);
        let (p, q) = (p * cs + q * sn, q * cs - p * sn);
        let (a, b) = (p.norm(), q.norm());
        let (x, y) = (p / a, q / b);
        let f = Frame { o: self.at(c), x, y, z: x.cross(y) };
        let t0 = from * way - top;
        let curve = if a - b <= EXACT {
            Curve::Circle { f, r: 0.5 * (a + b) }
        } else {
            Curve::Ellipse { f, a, b }
        };
        (curve, t0, t0 + sweep.abs())
    }

    /// The edge of a segment whose ends lie at `p` and `q`.
    pub fn edge(&self, s: &Segment, p: Point, q: Point) -> EdgeGeom {
        if s.is_line() {
            return line(p, q);
        }
        match self.curve(s) {
            (Curve::Circle { f, r }, 0.0, t1) => arc(f, r, t1, p, q),
            (c, t0, t1) => EdgeGeom::new(c, t0, t1),
        }
    }
}

pub(super) fn line(p: Point, q: Point) -> EdgeGeom {
    let l = p.dist(q);
    let bbox = Aabb { min: p.min(q), max: p.max(q) };
    EdgeGeom { curve: Curve::Line { o: p, d: (q - p) / l }, t0: 0.0, t1: l, gap: 0.0, bbox }
}

/// The arc of a circle from angle 0 to `t1`, with its ends at `p` and `q`.
///
/// Most edges of a sweep are lines and arcs, so their boxes are worked out here
/// without any angles.
pub(super) fn arc(f: Frame, r: f64, t1: f64, p: Point, q: Point) -> EdgeGeom {
    let ring = t1 >= TAU;
    let (mut lo, mut hi) = if ring { (f.o, f.o) } else { (p.min(q), p.max(q)) };
    let end = Vec2::new((q - f.o).dot(f.x), (q - f.o).dot(f.y));
    let half = t1 <= std::f64::consts::PI;
    let within = |d: Vec2| {
        if half { d.y >= 0.0 && d.cross(end) >= 0.0 } else { d.y >= 0.0 || end.cross(d) <= 0.0 }
    };
    let axis = |x: f64, y: f64, o: f64, lo: &mut f64, hi: &mut f64| {
        let d = Vec2::new(x, y);
        let w = r * d.norm();
        if ring || within(d) {
            *hi = hi.max(o + w);
        }
        if ring || within(-d) {
            *lo = lo.min(o - w);
        }
    };
    axis(f.x.x, f.y.x, f.o.x, &mut lo.x, &mut hi.x);
    axis(f.x.y, f.y.y, f.o.y, &mut lo.y, &mut hi.y);
    axis(f.x.z, f.y.z, f.o.z, &mut lo.z, &mut hi.z);
    let bbox = Aabb { min: lo, max: hi };
    EdgeGeom { curve: Curve::Circle { f, r }, t0: 0.0, t1, gap: 0.0, bbox }
}

/// Handles of the edges and corners of a profile on one cut, in the order of
/// its segments. A whole circle has no corner.
pub(super) struct Rim {
    pub verts: Vec<VertId>,
    pub edges: Vec<EdgeId>,
}

impl Rim {
    pub fn new(b: &mut Body, segs: &[Segment], wires: &[Wire], cut: &Cut) -> Rim {
        Rim::sharing(b, segs, wires, cut, None)
    }

    /// The rim of a turned profile. What lies on the axis `x = 0` stays where it
    /// is, so it is taken from the rim before the turn.
    pub fn sharing(
        b: &mut Body,
        segs: &[Segment],
        wires: &[Wire],
        cut: &Cut,
        before: Option<&Rim>,
    ) -> Rim {
        let verts = corners(b, segs, cut, before);
        let mut edges = Vec::with_capacity(segs.len());
        for w in wires {
            for k in w.range() {
                let s = &segs[k];
                if let Some(old) = before
                    && on_axis(s)
                {
                    edges.push(old.edges[k]);
                    continue;
                }
                let (u, v) = (verts[k], verts[w.next(k)]);
                let g = if s.is_ring() {
                    cut.edge(s, Point::ZERO, Point::ZERO)
                } else {
                    cut.edge(s, b.vertex(u).p, b.vertex(v).p)
                };
                edges.push(b.add_edge(Arc::new(g), [u, v]));
            }
        }
        Rim { verts, edges }
    }

    /// The loop of a wire on this rim, along the wire or against it.
    pub fn around(&self, w: &Wire, fwd: bool) -> Loop {
        let edges = &self.edges[w.range()];
        let fins: SmallVec<[Fin; 16]> = if fwd {
            edges.iter().map(|&e| fin(e, true)).collect()
        } else {
            edges.iter().rev().map(|&e| fin(e, false)).collect()
        };
        Loop::from(&fins[..])
    }

    /// Adds a flat face for each outer boundary with its holes.
    pub fn cap(&self, b: &mut Body, wires: &[Wire], plane: Frame, fwd: bool) {
        for region in regions(wires) {
            let loops = region.iter().map(|w| self.around(w, fwd));
            b.add_face(Face::with_loops(Surface::Plane(plane), true, loops));
        }
    }
}

/// The corners of a profile on a cut.
pub(super) fn corners(
    b: &mut Body,
    segs: &[Segment],
    cut: &Cut,
    before: Option<&Rim>,
) -> Vec<VertId> {
    let corner = |(k, s): (usize, &Segment)| match before {
        _ if s.is_ring() => VertId::NONE,
        Some(old) if s.a.x == 0.0 => old.verts[k],
        _ => b.add_vertex(cut.at(s.a)),
    };
    segs.iter().enumerate().map(corner).collect()
}

/// Whether a segment of a profile to be turned lies on the axis `x = 0`.
#[inline]
pub(super) fn on_axis(s: &Segment) -> bool {
    s.is_line() && s.a.x == 0.0 && s.b.x == 0.0
}

/// Outer boundaries, each with its holes.
pub(super) fn regions(wires: &[Wire]) -> impl Iterator<Item = &[Wire]> {
    wires.chunk_by(|_, next| next.hole)
}
