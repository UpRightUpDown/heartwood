//! In which face of a map a point lies.
//!
//! The first piece to the left of a point names its face. Two things can spoil that:
//! a line that runs through a node or along the end of a curve, and two pieces that
//! the line meets so close together that rounding orders them.
//!
//! **The line avoids nodes.** Let `room` be the distance from the point to the nearest
//! piece. The open disc with that radius meets no piece, so all of it lies in one face,
//! and every point in it has the same answer. So the point may move up and down in the
//! disc before the line is drawn, to a height that is no corner's.
//!
//! **Close pieces are ordered by the map.** Two pieces closer than the tolerance have a
//! node in common, and near it the map says how they lie, not the places. A line that
//! crosses such a bundle goes from face to face: what lies behind one piece lies before
//! the next. So the first piece is the one whose near side lies behind no other.
//!
//! **Two answers.** The same is asked once more with a line that goes up. The two lines
//! meet different pieces at different places. If the answers differ there is none. If a
//! line has no answer, as next to a place where two curves touch, winding numbers have one.

use super::curve::{closest, noise};
use super::map::{Half, Map};
use super::tree::Rect;
use super::wind::winding;
use crate::TOL;
use crate::math::Vec2;
use crate::math::vec::vec2;
use crate::sweep::contact::cross;
use crate::sweep::profile::{Shape, dist};
use smallvec::SmallVec;

/// Where the point moves to, as shares of the room that it has. They have no simple
/// ratio to each other, so what is drawn on a grid does not meet them again.
const MOVES: [f64; 8] = [0.3819, -0.5278, 0.1459, -0.2361, 0.7135, -0.8291, 0.0573, -0.0917];

/// Pieces closer than this to a hit take part in it.
const BUNDLE: f64 = 1.5 * TOL;

/// What a line meets first.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Look {
    Nothing,
    /// The first piece, as the half that has the point on its left.
    First(Half),
    Unsure,
}

/// The first pieces to the left of a point and above it, each as the half that has the
/// point on its left. `None` inside when there is no such piece, and outside when no line
/// gives a clear answer.
pub(super) type Around = [Option<Option<Half>>; 2];

impl Map {
    /// The distance from `p` to the nearest piece, or `cap` if that is less.
    pub(super) fn room(&self, p: Vec2, cap: f64, skip: impl Fn(usize) -> bool) -> f64 {
        let best = std::cell::Cell::new(cap);
        self.tree().visit_near(
            |r| {
                let x = (r.lo.x - p.x).max(p.x - r.hi.x).max(0.0);
                let y = (r.lo.y - p.y).max(p.y - r.hi.y).max(0.0);
                x.max(y)
            },
            &best,
            |e| {
                if !(self.loose[e] || skip(e)) {
                    best.set(best.get().min(dist(closest(&self.edges[e].seg, p).1, p)));
                }
            },
        );
        best.get()
    }

    /// What lies to the left of `p` and above it. `room` is a distance from `p` that no
    /// piece reaches, and `side` names the face or the loop to the left of a half. No
    /// piece to be skipped may lie above any point just left of `p`.
    pub(super) fn around(
        &self,
        p: Vec2,
        room: f64,
        side: &dyn Fn(Half) -> u32,
        skip: &dyn Fn(usize) -> bool,
    ) -> Around {
        let first = |up: bool| {
            MOVES.iter().find_map(|&k| {
                let by = 0.9 * room * k;
                let q = if up { vec2(p.x - by.abs(), p.y) } else { vec2(p.x, p.y + by) };
                match self.shoot(q, up, 0.05 * by.abs(), side, skip) {
                    Look::Nothing => Some(None),
                    Look::First(h) => Some(Some(h)),
                    Look::Unsure => None,
                }
            })
        };
        [first(false), first(true)]
    }

    /// The loop around the point `p`, by winding numbers. `None` inside when there is
    /// none. This looks at every loop, and is asked when the lines give no answer.
    ///
    /// Loops with an area lie side by side or within each other, so of those that go
    /// around the point the smallest is the closest one. The point must have room.
    pub(super) fn inmost(&self, p: Vec2, skip: &dyn Fn(usize) -> bool) -> Option<Option<u32>> {
        let mut best: Option<(f64, u32)> = None;
        for (l, &(start, area)) in self.loops.iter().enumerate() {
            if area <= 0.0 || skip(start as usize / 2) {
                continue;
            }
            match winding(self, &self.way(start), p)? {
                0 => {}
                1 if best.is_none_or(|b| area < b.0) => best = Some((area, l as u32)),
                1 => {}
                _ => return None,
            }
        }
        Some(best.map(|b| b.1))
    }

    /// The first piece on a line from `p` to the left, or upwards.
    fn shoot(
        &self,
        p: Vec2,
        up: bool,
        least: f64,
        side: &dyn Fn(Half) -> u32,
        skip: &dyn Fn(usize) -> bool,
    ) -> Look {
        // Turned by a quarter, up is left.
        let (ax, ay) = (vec2(0.0, -1.0), vec2(1.0, 0.0));
        let turned = |v: Vec2| if up { vec2(-v.y, v.x) } else { v };
        let q = turned(p);
        let span = |r: &Rect| {
            if up { (-r.hi.y, -r.lo.y, r.lo.x, r.hi.x) } else { (r.lo.x, r.hi.x, r.lo.y, r.hi.y) }
        };
        let mut hits: SmallVec<[(f64, Half); 8]> = SmallVec::new();
        let limit = std::cell::Cell::new(f64::INFINITY);
        // The closest place where a piece ends next to the line.
        let mut doubt = f64::INFINITY;
        self.tree().visit_near(
            |r| {
                let (x0, x1, y0, y1) = span(r);
                let on = (y0 <= q.y) & (y1 >= q.y) & (x0 <= q.x);
                if on { q.x - x1 } else { f64::INFINITY }
            },
            &limit,
            |e| {
                if self.loose[e] || skip(e) {
                    return;
                }
                let s = &self.edges[e].seg;
                let (a, b) = (turned(s.a), turned(s.b));
                let size = match s.shape {
                    Shape::Arc { r, .. } => r,
                    Shape::Ellipse { a, b, .. } => a.max(b),
                    _ => 0.0,
                };
                // Closer to the height of an end, rounding could tell which side of it
                // the line is on.
                let blur = (8.0 * noise(vec2(p.norm(), size))).min(least);
                if (a.y - q.y).abs() <= blur || (b.y - q.y).abs() <= blur {
                    let (_, x1, ..) = span(&super::arrange::rect(s));
                    doubt = doubt.min((q.x - x1).max(0.0));
                }
                let old = hits.len();
                if s.is_line() {
                    if (a.y > q.y) != (b.y > q.y) {
                        let x = a.x + (b.x - a.x) * ((q.y - a.y) / (b.y - a.y));
                        if x < q.x {
                            hits.push((q.x - x, 2 * e as Half + (b.y > q.y) as Half));
                        }
                    }
                } else {
                    let mut emit = |d: f64, up: bool| hits.push((d, 2 * e as Half + up as Half));
                    if up {
                        cross(&s.seen_from(Vec2::default(), ax, ay), q, true, &mut emit)
                    } else {
                        cross(s, q, true, &mut emit)
                    }
                }
                for h in &hits[old..] {
                    limit.set(limit.get().min(h.0 + 64.0 * TOL));
                }
            },
        );
        let near = hits.iter().map(|h| h.0).fold(f64::INFINITY, f64::min);
        if doubt < f64::INFINITY && doubt <= near + 64.0 * TOL {
            return Look::Unsure;
        }
        let Some(&(_, first)) = hits.iter().find(|h| h.0 == near) else { return Look::Nothing };
        // All pieces that come close to the place of the first hit.
        let x = if up { vec2(p.x, p.y + near) } else { vec2(p.x - near, p.y) };
        let mut bundle: SmallVec<[usize; 8]> = SmallVec::new();
        let mut least = f64::INFINITY;
        let about = Rect { lo: x, hi: x }.grow(BUNDLE);
        self.tree().visit(
            |r| r.overlaps(&about),
            |e| {
                let other = e != first as usize / 2 && !(self.loose[e] || skip(e));
                let off = if other { dist(closest(&self.edges[e].seg, x).1, x) } else { BUNDLE };
                if off < BUNDLE {
                    bundle.push(e);
                    least = least.min(off);
                }
            },
        );
        // Pieces that are farther apart than the tolerance have no contact here, so their
        // places are in the right order.
        if least > TOL + noise(x) {
            return Look::First(first);
        }
        bundle.push(first as usize / 2);
        let mut some: SmallVec<[Half; 8]> = hits
            .iter()
            .filter(|h| h.0 <= near + 64.0 * TOL && bundle.contains(&(h.1 as usize / 2)))
            .map(|h| h.1)
            .collect();
        if some.len() == 1 {
            return Look::First(first);
        }
        // The one whose near side is behind no other, and then all others in a row.
        let mut starts = some.iter().enumerate().filter(|&(i, &h)| {
            some.iter().enumerate().all(|(j, &k)| i == j || side(k ^ 1) != side(h))
        });
        let (Some((_, &start)), None) = (starts.next(), starts.next()) else {
            return Look::Unsure;
        };
        let mut now = side(start);
        while !some.is_empty() {
            let Some(k) = some.iter().position(|&h| side(h) == now) else { return Look::Unsure };
            now = side(some.swap_remove(k) ^ 1);
        }
        Look::First(start)
    }
}
