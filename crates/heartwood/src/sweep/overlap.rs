//! Straight and bent pieces of a pipe that get in each other's way.
//!
//! Lines and circles make this a question about distances, which is answered
//! faster than by the proof in `apart` that all other sweeps need.

use super::contact;
use super::near::close_pairs;
use super::path::{PathError, Piece, Way};
use super::profile::{Segment, Wire};
use crate::TOL;
use crate::math::vec::vec2;
use crate::math::{Aabb, Frame, Point, Transform, Vec2, Vec3};
use std::f64::consts::PI;

/// One piece of a pipe, for [`find`].
pub(super) struct Leg<'a> {
    pub piece: &'a Piece,
    /// The moving frame at the start, with `z` along the path.
    pub f: Frame,
    /// Directions of the planes at the start and at the end.
    pub ends: [Vec3; 2],
    /// Slopes of the sections in these planes.
    pub slopes: [f64; 2],
}

/// Refuses pieces whose sweeps overlap or almost touch.
///
/// Neighbours cannot overlap where they turn by half a turn at most, since
/// the section between them separates them. All others must stay clear of
/// each other. Simple bounds show that for most pairs, and for the rest the
/// surface of each is searched for points in the other.
pub(super) fn find(
    legs: &[Leg],
    closed: bool,
    segs: &[Segment],
    wires: &[Wire],
    reach: f64,
) -> Result<(), PathError> {
    let mut parts: Vec<Part> = Vec::with_capacity(legs.len() + 2);
    for (i, l) in legs.iter().enumerate() {
        let (p, f) = (l.piece, l.f);
        let (start, end) = ((p.a, l.ends[0]), (p.b, l.ends[1]));
        match &p.way {
            Way::Bend(b) if b.angle > PI => {
                let (l, r) = (p.part(0.0, 0.5), p.part(0.5, 1.0));
                let mid = (l.b, l.directions().1);
                let turn = Transform::rotate(b.c, b.axis, 0.5 * b.angle);
                let g = Frame { o: r.a, x: turn.dir(f.x), y: turn.dir(f.y), z: mid.1 };
                parts.push(Part { of: i, piece: l, f, start, end: mid });
                parts.push(Part { of: i, piece: r, f: g, start: mid, end });
            }
            Way::Bend(_) => parts.push(Part { of: i, piece: p.clone(), f, start, end }),
            _ => {
                // Slanted ends reach further than the path.
                let t = p.directions().0;
                let far = l.slopes.map(|s| t * (s * reach));
                let piece = Piece::line(p.a - far[0], p.b + far[1]);
                parts.push(Part { of: i, piece, f, start, end });
            }
        }
    }
    let n = parts.len();
    let boxes: Vec<Aabb> = parts.iter().map(|p| p.piece.hull().grow(reach)).collect();
    for [i, j] in close_pairs(&boxes) {
        if j == i + 1 || closed && i == 0 && j == n - 1 {
            continue;
        }
        let (p, q) = (&parts[i], &parts[j]);
        if apart(&p.piece, &q.piece, 2.0 * reach + TOL)
            || beyond(&q.piece, p.end, 1.0, reach)
            || beyond(&p.piece, q.start, -1.0, reach)
        {
            continue;
        }
        let (a, b) = (p.of as u32, q.of as u32);
        let one = p.enters(q, segs, wires, reach);
        match if one == Entry::None { q.enters(p, segs, wires, reach) } else { one } {
            Entry::None => {}
            Entry::Some => return Err(PathError::Contact(a, b)),
            Entry::Unknown => return Err(PathError::NotProved(a, b)),
        }
    }
    Ok(())
}

/// Whether a part gets into another one.
#[derive(Clone, Copy, PartialEq)]
enum Entry {
    None,
    Some,
    /// It comes so close that it is hard to tell.
    Unknown,
}

/// A piece of a sweep that turns by half a turn at most.
struct Part {
    of: usize,
    /// The path, with the overhang of slanted ends.
    piece: Piece,
    /// The moving frame at the start of the piece.
    f: Frame,
    /// Planes through both ends that hold the sweep between them.
    start: (Point, Vec3),
    end: (Point, Vec3),
}

impl Part {
    /// How far a point is outside the planes at the ends, negative between them.
    fn past_ends(&self, p: Point) -> f64 {
        (self.start.0 - p).dot(self.start.1).max((p - self.end.0).dot(self.end.1))
    }

    /// The point of the profile that comes past `p`.
    fn flat(&self, p: Point) -> Vec2 {
        let w = match self.piece.bend() {
            None => p - self.f.o,
            Some(b) => {
                let (out, w) = (self.piece.a - b.c, p - b.c);
                let h = b.axis * w.dot(b.axis);
                out * ((w - h).norm() / out.norm() - 1.0) + h
            }
        };
        vec2(w.dot(self.f.x), w.dot(self.f.y))
    }

    /// Whether the wall of this part gets into another one.
    ///
    /// The distance from the other part changes no faster than the point it is
    /// measured from. So a patch of the wall is clear when its middle is farther
    /// away than the patch is large, and is cut in half otherwise.
    fn enters(&self, other: &Part, segs: &[Segment], wires: &[Wire], reach: f64) -> Entry {
        let finest = 2e-4 * reach;
        let long = match self.piece.bend() {
            None => self.piece.length(),
            Some(b) => (self.piece.a.dist(b.c) + reach) * b.angle,
        };
        let mut todo: Vec<(usize, [f64; 2], [f64; 2])> =
            (0..segs.len()).map(|k| (k, [0.0, 1.0], [0.0, 1.0])).collect();
        while let Some((k, u, v)) = todo.pop() {
            let mid = |r: [f64; 2]| 0.5 * (r[0] + r[1]);
            let q = segs[k].point_at(mid(u));
            let at = self.f.x * q.x + self.f.y * q.y;
            let p = match self.piece.bend() {
                None => self.piece.part(0.0, mid(v)).b + at,
                Some(b) => {
                    let turn = Transform::rotate(b.c, b.axis, b.angle * mid(v));
                    turn.point(self.piece.a + at)
                }
            };
            let wide = 0.5 * (u[1] - u[0]) * segs[k].length();
            let deep = 0.5 * (v[1] - v[0]) * long;
            let size = wide + deep;
            let ends = self.past_ends(p).max(other.past_ends(p));
            if ends > size {
                continue;
            }
            let x = other.flat(p);
            if x.norm() - reach > size {
                continue;
            }
            let off = ends.max(contact::distance(segs, wires, x));
            if off > size + TOL {
                continue;
            }
            if off <= 0.0 {
                return Entry::Some;
            }
            if size <= finest {
                return Entry::Unknown;
            }
            let halves = |r: [f64; 2]| [[r[0], mid(r)], [mid(r), r[1]]];
            if wide >= deep {
                todo.extend(halves(u).map(|u| (k, u, v)));
            } else {
                todo.extend(halves(v).map(|v| (k, u, v)));
            }
        }
        Entry::None
    }
}

/// Whether two pieces are farther than `need` from each other everywhere.
fn apart(p: &Piece, q: &Piece, need: f64) -> bool {
    // Middle of a stretch, and a radius around it that holds the stretch.
    let ball = |p: &Piece, a: f64, b: f64| {
        let part = p.part(a, b);
        let mid = p.part(a, 0.5 * (a + b)).b;
        (mid, mid.dist(part.a).max(mid.dist(part.b)))
    };
    let mut todo = vec![((0.0, 1.0), (0.0, 1.0))];
    while let Some((s, t)) = todo.pop() {
        let ((m, r), (n, o)) = (ball(p, s.0, s.1), ball(q, t.0, t.1));
        let d = m.dist(n);
        if d - r - o > need {
            continue;
        }
        if d <= need || r + o <= 1e-3 * need {
            return false;
        }
        let halves = |x: (f64, f64)| {
            let m = 0.5 * (x.0 + x.1);
            [(x.0, m), (m, x.1)]
        };
        if r >= o {
            todo.extend(halves(s).map(|s| (s, t)));
        } else {
            todo.extend(halves(t).map(|t| (s, t)));
        }
    }
    true
}

/// Whether the sweep along a piece stays on one side of a plane: ahead of it for
/// `side = 1`, behind it for `side = -1`.
fn beyond(p: &Piece, (o, n): (Point, Vec3), side: f64, reach: f64) -> bool {
    // A section with direction `t` sticks out by `reach |n x t|`.
    let room = |x: Point, t: Vec3| (x - o).dot(n) * side - reach * n.cross(t).norm();
    let Some(b) = p.bend() else {
        let t = p.directions().0;
        return room(p.a, t) >= 0.0 && room(p.b, t) >= 0.0;
    };
    let steps = 32;
    let half = 0.5 * b.angle / steps as f64;
    let change = half * (p.a.dist(b.c) + reach);
    (0..steps).all(|i| {
        let part = p.part(0.0, (i as f64 + 0.5) / steps as f64);
        room(part.b, part.directions().1) >= change
    })
}
