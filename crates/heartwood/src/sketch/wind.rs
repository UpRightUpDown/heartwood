//! How often a closed way goes around a point.
//!
//! Every piece turns around the point by the angle between its ends, as seen from
//! there, and by whole turns if the point lies between the piece and its chord. For
//! arcs that takes a comparison with the circle. A free-form piece stays
//! within the box of its control points. If the point is outside of that box, so are
//! the piece and its chord, which then turn by the same. Otherwise the piece is halved.
//!
//! No line is drawn here and no order is used, so this can judge a map.

use super::map::{Half, Map};
use crate::math::vec::vec2;
use crate::math::{Vec2, atan2};
use crate::sweep::profile::{Segment, Shape, norm2, perp};
use crate::sweep::spline::{Net, halves, nets, place};
use smallvec::SmallVec;
use std::f64::consts::TAU;

/// The angle from `a` to `b` as seen from `p`.
fn angle(a: Vec2, b: Vec2, p: Vec2) -> f64 {
    let (d, e) = (a - p, b - p);
    atan2(d.cross(e), d.dot(e))
}

fn turn(s: &Segment, p: Vec2) -> Option<f64> {
    let chord = angle(s.a, s.b, p);
    // From within the circle all of an arc runs one way around, by less than a whole
    // turn. So an angle of the other sign lacks one. On the chord itself the angle is
    // half a turn with either sign, and both give the same.
    let round = |inside: bool, sweep: f64| {
        let lacks = s.is_ring() || chord * sweep < 0.0;
        if inside && lacks { chord + TAU.copysign(sweep) } else { chord }
    };
    Some(match s.shape {
        Shape::Line => chord,
        Shape::Arc { c, r, sweep } => round(norm2(p - c) < r * r, sweep),
        Shape::Ellipse { c, u, a, b, sweep, .. } => {
            let d = p - c;
            round(norm2(vec2(d.dot(u) / a, d.dot(perp(u)) / b)) < 1.0, sweep)
        }
        Shape::Spline(ref c) => {
            let mut sum = 0.0;
            let mut todo: SmallVec<[(Net, u32); 8]> = nets(c).map(|n| (n, 0)).collect();
            while let Some((net, depth)) = todo.pop() {
                let all = |f: &dyn Fn(Vec2) -> bool| net.iter().all(|h| f(place(h)));
                let clear = all(&|q| q.x > p.x)
                    || all(&|q| q.x < p.x)
                    || all(&|q| q.y > p.y)
                    || all(&|q| q.y < p.y);
                if clear {
                    sum += angle(place(&net[0]), place(&net[net.len() - 1]), p);
                } else if depth > 50 {
                    return None;
                } else {
                    todo.extend(halves(&net).map(|n| (n, depth + 1)));
                }
            }
            sum
        }
    })
}

/// How often a closed way goes around `p`, counter-clockwise. `None` when the point is
/// too close to a piece to tell.
pub(super) fn winding(map: &Map, ring: &[Half], p: Vec2) -> Option<i32> {
    let mut sum = 0.0;
    for &h in ring {
        let part = turn(&map.edges[h as usize / 2].seg, p)?;
        sum += if h & 1 == 0 { part } else { -part };
    }
    let turns = sum / TAU;
    ((turns - turns.round()).abs() < 1e-3).then(|| turns.round() as i32)
}
