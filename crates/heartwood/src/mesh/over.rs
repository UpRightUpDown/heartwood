//! How far a free-form surface is from the edges and triangles of its mesh.
//!
//! All heights that are at most the limit are bounds and not estimates, for the
//! reasons in [`super::sure`]. Where the bound that the corners give is not good
//! enough the surface is evaluated in the middle, which makes the doubt in both
//! halves eight times smaller. The only exceptions are the cells of the table
//! for which there is no bound, those that touch a pole or a joint at which the
//! parameters jump. There several places are looked at.

use super::bend::{Bends, Map};
use super::refine::{largest, peak};
use super::sure::{CROSS, EDGE, INSIDE, OVER};
use crate::geom::nurbs::NurbsSurface;
use crate::math::vec::vec2;
use crate::math::{Point, Vec2, Vec3};

/// Part of the limit by which a height may be off that was found by looking for
/// the foot of a point.
const OFF: f64 = 1e-3;

/// The surface may be higher between the places that were looked at than at any
/// of them. Only used where there is no bound.
const BETWEEN: f64 = 1.05;

/// A place on the surface with its outward normal.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub p: Point,
    pub n: Vec3,
}

/// A place on the surface as the end of an edge: with its parameters, as seen
/// from the other end, and the cell of the table that holds them.
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    pub spot: Spot,
    pub q: Vec2,
    pub cell: [u16; 2],
}

/// Heights of the surface over the chord between two places.
#[derive(Clone, Copy, Debug, Default)]
pub struct Arch {
    /// In the middle, as far as the normals at the ends can tell. Positive when
    /// the surface bends away from its outside.
    pub mid: f64,
    /// Bound of the size anywhere, or some size above the limit.
    pub most: f64,
}

/// A place on a line or a triangle whose foot on the surface is known.
#[derive(Clone, Copy)]
struct Node {
    p: Point,
    /// Height of the surface above it, with the sign of [`Arch::mid`].
    h: f64,
    /// Normal at the foot, and its parameters and cell.
    n: Vec3,
    q: Vec2,
    cell: [u16; 2],
}

/// Largest size on [0, 1] of the quadratic with the values `a` and `b` at the
/// ends that is `c y (1 - y)` above the straight line between them.
fn hump(a: f64, b: f64, c: f64) -> f64 {
    let ends = a.abs().max(b.abs());
    let off = b - a;
    if off.abs() >= c.abs() {
        return ends;
    }
    ends.max((0.5 * (a + b) + 0.25 * c + 0.25 * off * off / c).abs())
}

/// Largest size over a triangle of the quadratic with the values `h` at the
/// corners that is `m` above the straight line in the middle of each edge, the
/// first of which runs from corner 0 to 1.
fn dome(h: [f64; 3], m: [f64; 3]) -> f64 {
    let edges = [0, 1, 2].map(|k| hump(h[k], h[(k + 1) % 3], 4.0 * m[k]));
    let most = largest(edges);
    // Where the slope is zero, in parts of the way to corners 1 and 2.
    let (a, b, c) = (8.0 * m[0], 4.0 * (m[0] + m[2] - m[1]), 8.0 * m[2]);
    let (u, v) = (h[1] - h[0] + 4.0 * m[0], h[2] - h[0] + 4.0 * m[2]);
    let det = a * c - b * b;
    let (x, y) = ((u * c - v * b) / det, (a * v - b * u) / det);
    if x > 0.0 && y > 0.0 && x + y < 1.0 {
        most.max((h[0] + 0.5 * (u * x + v * y)).abs())
    } else {
        most
    }
}

/// Whether a triangle looks in quite another direction than the surface at one
/// of its corners.
pub fn tilted(c: [&Spot; 3]) -> bool {
    let n = (c[1].p - c[0].p).cross(c[2].p - c[0].p);
    let least = 0.25 * n.norm2();
    c.iter().any(|c| {
        let up = n.dot(c.n);
        up <= 0.0 || up * up < least
    })
}

/// The outward normal at a place with the given derivatives.
#[inline]
pub fn outward(srf: &NurbsSurface, map: Map, q: Vec2, du: Vec3, dv: Vec3) -> Vec3 {
    let n = du.cross(dv);
    let l2 = n.norm2();
    if l2 > 1e-14 * du.norm2() * dv.norm2() && l2 > 0.0 {
        n * (map.flip / l2.sqrt())
    } else {
        let uv = map.uv(q);
        srf.normal(uv.x, uv.y) * map.flip
    }
}

/// A surface and the table of how it bends.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub srf: &'a NurbsSurface,
    pub map: Map,
    pub bends: &'a Bends,
}

impl Look<'_> {
    /// Distance from the surface of a point that is about at the parameters
    /// `q`, positive on the inside.
    pub fn gap(&self, p: Point, q: Vec2) -> f64 {
        match self.foot(p, q, 0.0) {
            Ok(foot) => foot.h,
            Err(far) => far,
        }
    }

    /// The foot of a point that is about at the parameters `q`, so close that
    /// the height is right to a small part of `limit`. Only the distance from
    /// some place on the surface where the parameters do not span a plane.
    fn foot(&self, p: Point, q: Vec2, limit: f64) -> Result<Node, f64> {
        let mut uv = self.map.uv(q);
        let mut k = 0;
        loop {
            let (s, du, dv) = self.srf.d1(uv.x, uv.y);
            let w = p - s;
            let (e, f, g) = (du.norm2(), du.dot(dv), dv.norm2());
            let det = e * g - f * f;
            if !(det > 1e-12 * e * g) {
                return Err(w.norm());
            }
            let n = du.cross(dv) / det.sqrt();
            let up = w.dot(n);
            // The foot is right below. A small way to the side matters little:
            // it changes the height by its square times half the curvature, and
            // the slope along an edge by the turn of the normal over it. Edges
            // are shorter than the radius of the curvature, so both are less
            // than a thousandth of the height.
            let near = 0.02 * up.abs().max(0.2 * limit);
            k += 1;
            if w.norm2() - up * up <= near * near || k == 6 {
                let to = self.map.q(uv);
                // On a closed surface the parameters stay on the same turn.
                let turn = |a: f64, b: f64| a + ((b - a) / std::f64::consts::TAU).round() * std::f64::consts::TAU;
                let [cx, cy] = self.bends.closed;
                let q = vec2(
                    if cx { turn(to.x, q.x) } else { to.x },
                    if cy { turn(to.y, q.y) } else { to.y },
                );
                return Ok(Node {
                    p,
                    h: -up * self.map.flip,
                    n: n * self.map.flip,
                    q,
                    cell: self.bends.cell_of(q),
                });
            }
            let (a, b) = (w.dot(du), w.dot(dv));
            let step = vec2((a * g - b * f) / det, (b * e - a * f) / det);
            uv = self.srf.confine(uv + step);
        }
    }

    /// Heights over the edge between two places.
    #[inline]
    pub fn over(&self, a: &Stop, b: &Stop, limit: f64) -> Arch {
        let e = b.spot.p - a.spot.p;
        let (s, t) = (e.dot(a.spot.n), e.dot(b.spot.n));
        let mid = 0.125 * (t - s);
        let sure = self.bends.sure.between(&[a.cell, b.cell]);
        let doubt = sure.wild(b.q - a.q, s.abs().max(t.abs()), EDGE).doubt(OVER);
        let m = mid.abs();
        if m + doubt <= limit {
            Arch { mid, most: m + doubt }
        } else if m - doubt > limit {
            Arch { mid, most: m }
        } else {
            let [a, b] = [a, b].map(Node::from);
            let most = self.line(&a, &b, limit, 0);
            Arch { mid, most }
        }
    }

    /// Bound of the height over the line between two places, or some height
    /// above the limit.
    #[cold]
    fn line(&self, a: &Node, b: &Node, limit: f64, depth: u32) -> f64 {
        let e = b.p - a.p;
        let (s, t) = (e.dot(a.n), e.dot(b.n));
        let m = hump(a.h, b.h, 0.5 * (t - s));
        let sure = self.bends.sure.between(&[a.cell, b.cell]);
        if depth > 0 {
            let doubt = sure.wild(b.q - a.q, s.abs().max(t.abs()), EDGE).doubt(OVER) + OFF * limit;
            if m + doubt <= limit {
                return m + doubt;
            }
            if m - doubt > limit {
                return m;
            }
            if depth >= 3 && self.bends.sure.unknown(&[a.cell, b.cell]) {
                return BETWEEN * m;
            }
            if depth == 10 {
                return m.max(1.01 * limit);
            }
        }
        match self.foot(a.p.lerp(b.p, 0.5), (a.q + b.q) * 0.5, limit) {
            Ok(mid) if mid.h.abs() <= limit => {
                let one = self.line(a, &mid, limit, depth + 1);
                if one > limit {
                    return one;
                }
                one.max(self.line(&mid, b, limit, depth + 1))
            }
            Ok(mid) => mid.h.abs(),
            Err(far) => BETWEEN * m.max(far),
        }
    }

    /// Bound of the height inside the triangle between three places, or some
    /// height above the limit. The heights in the middle of the edges are given
    /// as in [`Arch::mid`], the first for the edge from corner 0 to 1.
    #[inline]
    pub fn inside(&self, c: [&Stop; 3], mids: [f64; 3], limit: f64) -> f64 {
        let m = peak(mids).max(largest(mids));
        let sure = self.bends.sure.between(&c.map(|c| c.cell));
        let (up, down) = mids.iter().fold((0f64, 0f64), |(a, b), &m| (a.max(m), b.max(-m)));
        // From a corner to a place on the other side the slope goes from at most
        // 4 times one of these to twice the height minus that.
        let steep = 4.0 * up.max(down) + 2.0 * up.min(down);
        let doubt = sure.wild(widest(c.map(|c| c.q)), steep, CROSS).doubt(INSIDE);
        if m + doubt <= limit {
            m + doubt
        } else if m - doubt > limit {
            m
        } else {
            let c = c.map(Node::from);
            self.patch([&c[0], &c[1], &c[2]], limit, 0)
        }
    }

    /// Bound of the height over the triangle between three places, or some
    /// height above the limit.
    #[cold]
    fn patch(&self, c: [&Node; 3], limit: f64, depth: u32) -> f64 {
        let ends = [0, 1, 2].map(|k| (c[k], c[(k + 1) % 3]));
        let cells = c.map(|c| c.cell);
        if depth > 0 {
            let mut steep = 0f64;
            let mids = ends.map(|(a, b)| {
                let e = b.p - a.p;
                let (s, t) = (e.dot(a.n), e.dot(b.n));
                steep = steep.max(s.abs()).max(t.abs());
                0.125 * (t - s)
            });
            let h = c.map(|c| c.h);
            let m = dome(h, mids);
            let most = |v: [f64; 3]| v[0].max(v[1]).max(v[2]);
            let steep = steep + 2.0 * (most(h) + most(h.map(|h| -h)) + largest(mids));
            let sure = self.bends.sure.between(&cells);
            let doubt = sure.wild(widest(c.map(|c| c.q)), steep, CROSS).doubt(INSIDE) + OFF * limit;
            if m + doubt <= limit {
                return m + doubt;
            }
            if m - doubt > limit {
                return m;
            }
            if self.bends.sure.unknown(&cells) {
                return BETWEEN * m;
            }
            if depth == 6 {
                return m.max(1.01 * limit);
            }
        }
        let mut mids = [*c[0]; 3];
        for (mid, (a, b)) in mids.iter_mut().zip(ends) {
            match self.foot(a.p.lerp(b.p, 0.5), (a.q + b.q) * 0.5, limit) {
                Ok(foot) if foot.h.abs() <= limit => *mid = foot,
                Ok(foot) => return foot.h.abs(),
                Err(far) => return BETWEEN * far,
            }
        }
        let [x, y, z] = &mids;
        let mut most = 0f64;
        for t in [[x, y, z], [c[0], x, z], [x, c[1], y], [z, y, c[2]]] {
            most = most.max(self.patch(t, limit, depth + 1));
            if most > limit {
                break;
            }
        }
        most
    }
}

impl From<&Stop> for Node {
    fn from(s: &Stop) -> Node {
        Node {
            p: s.spot.p,
            h: 0.0,
            n: s.spot.n,
            q: s.q,
            cell: s.cell,
        }
    }
}

/// The largest steps between three places in each parameter.
#[inline]
fn widest(q: [Vec2; 3]) -> Vec2 {
    let one = |a: f64, b: f64, c: f64| a.max(b).max(c) - a.min(b).min(c);
    vec2(one(q[0].x, q[1].x, q[2].x), one(q[0].y, q[1].y, q[2].y))
}
