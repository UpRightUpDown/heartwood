//! How often a closed way goes around a point.
//!
//! The chords of all pieces are a polygon. How often it goes around the point follows from
//! the chords that pass a half line, counted by exact comparisons. A piece adds one more
//! turn, or takes one away, if the point lies between it and its chord. For arcs that takes
//! a comparison with the circle and the side of the chord. A free-form piece stays within
//! the box of its control points, and so does its chord. If the point is outside of that
//! box it is not between them. Otherwise the piece is halved.
//!
//! No order of pieces is used, and it does not matter which one is closest. So this can
//! judge a map.

use super::map::{Half, Map};
use crate::math::Vec2;
use crate::math::vec::vec2;
use crate::sweep::profile::{Segment, Shape, norm2, perp};
use crate::sweep::spline::{Net, halves, nets, place};
use smallvec::SmallVec;

/// On which side of the line from `a` to `b` a point is: positive on the left. A point on
/// the line counts as one that is a little higher, and on an upright line as one that is a
/// little farther to the right.
fn side(a: Vec2, b: Vec2, p: Vec2) -> f64 {
    let d = b - a;
    let s = d.cross(p - a);
    if s != 0.0 {
        s
    } else if d.x != 0.0 {
        d.x
    } else {
        -d.y
    }
}

/// What a chord adds to the number of times that a chain of chords goes around `p`: one if
/// it passes the half line to the left of the point upwards or downwards.
fn chord(a: Vec2, b: Vec2, p: Vec2) -> i32 {
    // An end at the height of the point is below it, as the point counts as a little higher.
    match (a.y > p.y, b.y > p.y) {
        (false, true) if side(a, b, p) < 0.0 => -1,
        (true, false) if side(a, b, p) > 0.0 => 1,
        _ => 0,
    }
}

/// What a segment adds to that number, together with its chord. That is nothing if the
/// point is above or below its box, or to the left of it.
pub(super) fn turn(s: &Segment, p: Vec2) -> Option<i32> {
    // The closed way along an arc and back over its chord goes around the points within the
    // circle on the side of the arc.
    let round = |inside: bool, sweep: f64| {
        let between = inside && (s.is_ring() || side(s.a, s.b, p) * sweep < 0.0);
        chord(s.a, s.b, p) + if between { sweep.signum() as i32 } else { 0 }
    };
    Some(match s.shape {
        Shape::Line => chord(s.a, s.b, p),
        Shape::Arc { c, r, sweep } => round(norm2(p - c) < r * r, sweep),
        Shape::Ellipse { c, u, a, b, sweep, .. } => {
            let d = p - c;
            round(norm2(vec2(d.dot(u) / a, d.dot(perp(u)) / b)) < 1.0, sweep)
        }
        Shape::Spline(ref c) => {
            let mut sum = 0;
            // Pieces with their ends. Those that follow each other have to agree on the
            // place where they meet, to the last bit.
            let nets: SmallVec<[Net; 8]> = nets(c).collect();
            let mut todo: SmallVec<[(Net, Vec2, Vec2, u32); 8]> = SmallVec::new();
            for (k, net) in nets.iter().enumerate() {
                let from = if k == 0 { s.a } else { place(&net[0]) };
                let to = nets.get(k + 1).map_or(s.b, |n| place(&n[0]));
                todo.push((net.clone(), from, to, 0));
            }
            while let Some((net, from, to, depth)) = todo.pop() {
                let all =
                    |f: &dyn Fn(Vec2) -> bool| f(from) && f(to) && net.iter().all(|h| f(place(h)));
                let clear = all(&|q| q.x > p.x)
                    || all(&|q| q.x < p.x)
                    || all(&|q| q.y > p.y)
                    || all(&|q| q.y <= p.y);
                if clear {
                    sum += chord(from, to, p);
                } else if depth > 50 {
                    return None;
                } else {
                    let [l, r] = halves(&net);
                    let mid = place(&r[0]);
                    todo.push((l, from, mid, depth + 1));
                    todo.push((r, mid, to, depth + 1));
                }
            }
            sum
        }
    })
}

/// How often a closed way goes around `p`, counter-clockwise. `None` when the point is
/// too close to a piece to tell.
pub(super) fn winding(map: &Map, ring: &[Half], p: Vec2) -> Option<i32> {
    let mut sum = 0;
    for &h in ring {
        let part = turn(&map.edges[h as usize / 2].seg, p)?;
        sum += if h & 1 == 0 { part } else { -part };
    }
    Some(sum)
}
