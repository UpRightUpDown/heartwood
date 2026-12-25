//! Moving the boundary of a profile outwards or inwards by a distance.
//!
//! Every segment moves sideways, and around each corner an arc leads from the end of
//! one to the start of the next. That closed path crosses itself wherever something
//! vanishes, splits or joins. It is what a boundary and a circle of the radius `d`
//! make when they are added up, direction by direction, and so its winding number
//! about a point `x` counts how many parts the region has within the disc of radius
//! `d` around `x`. For a region without holes that is at least one exactly where the
//! region, grown by `d`, is. A profile is made of such regions: its outer boundaries
//! and its holes.
//!
//! When a region shrinks, the outside of it grows, and the count is one less. There
//! is one exception. A region that fits into the disc as a whole counts as if the
//! disc fitted into the region. Such a region vanishes, and it is found on its own.
//!
//! So nothing has to be known about which side vanishes when. The arrangement cuts
//! the path where it crosses itself, and the winding numbers choose the faces.

use super::arrange::{Source, arrange};
use super::closed::closed;
use super::curve::{beside, closest};
use super::map::{Half, Map, NONE};
use super::outline::outline;
use super::parallel::parallel;
use super::{Fault, SketchError};
use crate::math::{Vec2, atan2, hypot, sin_cos, sq};
use crate::sweep::Profile;
use crate::sweep::profile::{EXACT, Segment, SegmentId, Shape, dist, perp};
use crate::{REACH, TOL};
use std::f64::consts::PI;

/// What happens at a corner that the boundary moves away from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Corners {
    /// An arc around the old corner. Every point of the new boundary has the full
    /// distance from the old one and no more.
    Round,
    /// Both sides go on in straight lines until they meet. A tip that would be
    /// farther from the old corner than `limit` times the distance is left round, and
    /// so is one that is farther than 1000 times the distance.
    Sharp { limit: f64 },
}

/// The tip of a cusp would lie at infinity. A corner whose tip is farther away than
/// this many times the distance is round, whatever the limit.
const FARTHEST: f64 = 1000.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct OffsetOptions {
    pub corners: Corners,
    /// How far the offset of an ellipse or a spline may be from the true one. The
    /// bound holds for every point. Lines and arcs are exact.
    pub tolerance: f64,
}

impl Default for OffsetOptions {
    fn default() -> OffsetOptions {
        OffsetOptions { corners: Corners::Round, tolerance: 0.1 * TOL }
    }
}

/// Marks the arc or the lines around a corner. The name of such a segment is that of the
/// segment before the corner, with this added to the number of the segment.
pub const CORNER: u32 = 1 << 31;

/// The profile with its boundary moved by `distance`, outwards when it is positive
/// and inwards when it is negative, with round corners. `None` when nothing is left.
///
/// Holes get smaller when the boundary moves outwards. Parts may join, split or
/// vanish.
pub fn offset(p: &Profile, distance: f64) -> Result<Option<Profile>, SketchError> {
    offset_with(p, distance, &OffsetOptions::default())
}

/// As [`offset`], with a choice of corners and tolerance.
pub fn offset_with(
    p: &Profile,
    distance: f64,
    options: &OffsetOptions,
) -> Result<Option<Profile>, SketchError> {
    let limit = match options.corners {
        Corners::Round => 0.0,
        Corners::Sharp { limit } => limit,
    };
    let fine = distance.is_finite() && options.tolerance > 0.0 && limit >= 0.0;
    if !(fine && options.tolerance.is_finite()) {
        return Err(SketchError::BadNumber);
    }
    if distance.abs() <= EXACT {
        return Ok(Some(p.clone()));
    }
    // The first segment of each path, and what it goes around.
    let mut roots: Vec<Segment> = Vec::with_capacity(2 * p.segs.len());
    // The segment of the profile that each one comes from, for errors.
    let mut named: Vec<u32> = Vec::with_capacity(2 * p.segs.len());
    // The path that each segment is in.
    let mut path: Vec<u32> = Vec::with_capacity(2 * p.segs.len());
    let mut paths: Vec<Path> = Vec::new();
    let mut lumps = 0;
    // Whether the outer boundary around the holes that follow is still there.
    let mut alive = false;
    for w in &p.wires {
        if w.hole && !alive {
            continue;
        }
        let wire = &p.segs[w.range()];
        let shrinks = w.hole == (distance > 0.0);
        let first = roots.len();
        let there = !(shrinks && thinner(wire, distance));
        if there {
            draw(wire, distance, limit, options.tolerance, shrinks, &mut roots, &mut named)
                .map_err(|e| e.renamed(|i| w.first + i))?;
        }
        let there = there
            && !(shrinks && fits(wire, distance) && {
                vanishes(wire, &roots[first..], distance, w.hole, options.tolerance)
                    .map_err(|e| e.renamed(|i| w.first + named[first + i as usize]))?
            });
        if !w.hole {
            alive = there;
            lumps += there as u32;
        }
        if !there {
            roots.truncate(first);
            named.truncate(first);
            continue;
        }
        path.resize(roots.len(), paths.len() as u32);
        named[first..].iter_mut().for_each(|i| *i += w.first);
        paths.push(Path { hole: w.hole, lump: lumps - 1 });
    }
    if roots.is_empty() {
        return Ok(None);
    }
    for (i, s) in roots.iter().enumerate() {
        let b = s.bounds();
        if !(b.max.max(-b.min).max_elem() <= REACH) {
            return Err(SketchError::Curve(named[i], Fault::TooFar));
        }
    }
    moved(p, &roots, &path, &paths, lumps, distance, options)
        .map_err(|e| e.renamed(|i| named[i as usize]))
}

/// The profile that the paths go around.
fn moved(
    p: &Profile,
    roots: &[Segment],
    path: &[u32],
    paths: &[Path],
    lumps: u32,
    distance: f64,
    options: &OffsetOptions,
) -> Result<Option<Profile>, SketchError> {
    let from = |i: usize| Source { curve: i as u32, forward: true };
    let map = Map::new(arrange(roots, from)?)?;
    closed(&map, |i| path[i as usize])?;
    let mut walk = Walk {
        turns: vec![0; paths.len()],
        outer: vec![false; lumps as usize],
        holes: vec![0; lumps as usize],
        inside: 0,
    };
    let cross = |w: &mut Walk, h: Half| {
        for s in &map.edges[h as usize / 2].from {
            let along = s.forward == (h & 1 == 0);
            w.step(path[s.curve as usize] as usize, paths, if along { -1 } else { 1 });
        }
    };
    let mut chosen = map.choose(&mut walk, cross, |w| w.inside > 0)?;
    if roots.iter().any(|s| s.is_spline()) {
        settle(&map, p, distance.abs() - 4.0 * (TOL + options.tolerance), &mut chosen);
    }
    let id = |h: Half| roots[map.edges[h as usize / 2].root.0 as usize].id;
    outline(&map, roots, p.frame, &chosen, id)
}

/// Looks again at faces that are no wider than the paths are exact.
///
/// The path of a spline or an ellipse is only right up to the tolerance. Where it
/// turns back it can cross itself in another way than the true one does, and that
/// leaves faces of about a millionth of a millimetre with a wrong count. The boundary
/// between inside and outside is never closer than `least` to the old one. So such a
/// face is given to its neighbour when a piece between the two is closer.
fn settle(map: &Map, p: &Profile, least: f64, chosen: &mut Vec<u32>) {
    let wide = 1000.0 * TOL;
    let mut is = vec![false; map.around.len()];
    chosen.iter().for_each(|&f| is[f as usize] = true);
    let mut changed = false;
    for f in 1..map.around.len() {
        let (start, area) = map.loops[map.around[f] as usize];
        let mut ring = vec![start];
        while map.next[*ring.last().expect("not empty") as usize] != start {
            ring.push(map.next[*ring.last().expect("not empty") as usize]);
        }
        let seg = |h: Half| &map.edges[h as usize / 2].seg;
        let length: f64 = ring.iter().map(|&h| seg(h).length()).sum();
        if area > wide * length {
            continue;
        }
        let wrong = ring.iter().any(|&h| {
            is[f] != is[map.face[h as usize ^ 1] as usize] && {
                let m = seg(h).point_at(0.5);
                p.segs.iter().any(|s| dist(closest(s, m).1, m) < least)
            }
        });
        if wrong {
            is[f] = !is[f];
            changed = true;
        }
    }
    if changed {
        *chosen = (0..is.len() as u32).filter(|&f| is[f as usize]).collect();
    }
}

/// A closed path: what became of one wire of the profile.
struct Path {
    hole: bool,
    /// The outer boundary that it belongs to.
    lump: u32,
}

/// Counts for the place where a walk over the map is.
struct Walk {
    /// Winding number of each path.
    turns: Vec<i32>,
    /// For each lump, whether the place is within its outer path, and within how many
    /// of its holes.
    outer: Vec<bool>,
    holes: Vec<u32>,
    /// The number of lumps that the place is in.
    inside: u32,
}

impl Walk {
    fn step(&mut self, k: usize, paths: &[Path], by: i32) {
        let Path { hole, lump } = paths[k];
        let l = lump as usize;
        // Holes run clockwise.
        let within = |t: i32| if hole { t <= -1 } else { t >= 1 };
        let is = |w: &Walk| w.outer[l] && w.holes[l] == 0;
        let was = is(self);
        let before = within(self.turns[k]);
        self.turns[k] += by;
        let now = within(self.turns[k]);
        if before != now {
            if hole {
                self.holes[l] = if now { self.holes[l] + 1 } else { self.holes[l] - 1 };
            } else {
                self.outer[l] = now;
            }
        }
        self.inside = self.inside + is(self) as u32 - was as u32;
    }
}

/// Whether the wire is thinner than a disc with the radius `distance` in some direction.
///
/// What is left of a region that shrinks are the middles of discs that lie in it. If the
/// region lies between two parallel lines that are no farther apart than such a disc is
/// wide, there is none, or all of them lie on one line. This also settles curves whose
/// bends are far too tight for the distance.
fn thinner(wire: &[Segment], distance: f64) -> bool {
    let wide = |d: Vec2| {
        let reach =
            |d: Vec2| wire.iter().map(|s| s.farthest(d).dot(d)).fold(f64::NEG_INFINITY, f64::max);
        reach(d) + reach(-d) <= 2.0 * distance.abs() + TOL
    };
    let b = wire.iter().fold(crate::math::Aabb::EMPTY, |b, s| b.union(s.bounds()));
    let size = b.size();
    if size.x.min(size.y) <= 2.0 * distance.abs() + TOL {
        return true;
    }
    // The axes of an ellipse and the normals of chords, for wires that lie at an angle. No
    // direction has more than the diagonal, and few sides are enough for the shapes that
    // people call thin.
    if wire.len() > 16 {
        return false;
    }
    wire.iter().any(|s| {
        let d = perp(s.b - s.a);
        let axis = |u: Vec2| wide(u) || wide(perp(u));
        matches!(s.shape, Shape::Ellipse { u, .. } if axis(u)) || !s.is_ring() && wide(d / d.norm())
    })
}

/// Whether the wire could lie within a circle of the radius `distance`.
fn fits(wire: &[Segment], distance: f64) -> bool {
    let b = wire.iter().fold(crate::math::Aabb::EMPTY, |b, s| b.union(s.bounds()));
    let size = b.size();
    size.x.max(size.y) <= 2.0 * distance.abs() + TOL
}

/// Whether nothing is left of a region that shrinks and may fit into the disc.
///
/// The winding number is wrong there in one way only: when the region fits into the
/// disc, and then all of what seems to be left is wrong. So one place decides. On the
/// boundary of what is left, the old boundary is at the full distance. If the region
/// fits into the disc it is closer everywhere.
fn vanishes(
    wire: &[Segment],
    path: &[Segment],
    distance: f64,
    hole: bool,
    tolerance: f64,
) -> Result<bool, SketchError> {
    let from = |i: usize| Source { curve: i as u32, forward: true };
    let map = Map::new(arrange(path, from)?)?;
    closed(&map, |_| 0)?;
    let cross = |w: &mut i32, h: Half| {
        for s in &map.edges[h as usize / 2].from {
            *w -= if s.forward == (h & 1 == 0) { 1 } else { -1 };
        }
    };
    let chosen = map.choose(&mut 0i32, cross, |w| if hole { *w <= -1 } else { *w >= 1 })?;
    // The place that is farthest from the old boundary, over the middles of all
    // pieces between inside and outside.
    let mut far = f64::NEG_INFINITY;
    for (e, x) in map.edges.iter().enumerate() {
        let (f, g) = (map.face[2 * e], map.face[2 * e + 1]);
        let is = |f: u32| chosen.binary_search(&f).is_ok();
        if f != NONE && is(f) != is(g) {
            let m = x.seg.point_at(0.5);
            let d = wire.iter().map(|s| dist(closest(s, m).1, m)).fold(f64::INFINITY, f64::min);
            far = far.max(d);
        }
    }
    Ok(far < distance.abs() - 4.0 * (TOL + tolerance))
}

/// Draws the path of a wire that has its region on the left.
fn draw(
    wire: &[Segment],
    d: f64,
    limit: f64,
    tolerance: f64,
    shrinks: bool,
    out: &mut Vec<Segment>,
    named: &mut Vec<u32>,
) -> Result<(), SketchError> {
    let n = wire.len();
    // Each segment moved sideways. Of an arc that shrinks to nearly a point a line is
    // left between its ends, since the path has to be closed.
    let mut sides: Vec<Vec<Segment>> = Vec::with_capacity(n);
    for (i, s) in wire.iter().enumerate() {
        sides.push(match s.shape {
            Shape::Line => {
                let u = (s.b - s.a) / dist(s.a, s.b);
                let by = perp(u) * -d;
                vec![Segment::line(s.a + by, s.b + by, s.id)]
            }
            Shape::Arc { c, r, sweep } => {
                // To the right of a turn to the left is outwards. A negative radius
                // puts the arc on the other side of its centre.
                let k = (r + d * sweep.signum()) / r;
                let r = (k * r).abs();
                let at = |p: Vec2| c + (p - c) * k;
                if r <= TOL {
                    let (a, b) = (at(s.a), at(s.b));
                    if a == b { Vec::new() } else { vec![Segment::line(a, b, s.id)] }
                } else {
                    let shape = Shape::Arc { c, r, sweep };
                    vec![Segment { a: at(s.a), b: at(s.b), shape, id: s.id }]
                }
            }
            _ => parallel(s, d, tolerance).ok_or(SketchError::Curve(i as u32, Fault::TooTight))?,
        });
    }
    if let [s] = wire
        && s.is_ring()
        && corner(wire, 0)?.abs() * d.abs() <= 0.5 * TOL
    {
        out.append(&mut sides[0]);
        named.resize(out.len(), 0);
        return Ok(());
    }
    // The corner after each segment.
    let mut corners: Vec<f64> = Vec::with_capacity(n);
    for i in 0..n {
        corners.push(corner(wire, i)?);
    }
    // At a corner that the boundary moves into, two lines cross before their ends.
    // What lies beyond is a small loop of its own, about places whose disc meets both
    // sides of the corner without the corner itself. The loop adds one to the count
    // there. In a region that grows, the disc then holds two parts of it, one for each
    // side, since a way from one to the other within the disc would go around a hole.
    // So the count stays right without the loop, and both lines may end where they
    // cross. The parts that are cut off a line must not overlap.
    //
    // When a region shrinks, the two parts of the outside can be joined around the
    // rest of the region, if that lies within the disc. Then the loop is needed. All
    // of the region lies within the disc and the corners in that case, so it is no
    // larger than twice the way from a corner to the crossing.
    let cut = |i: usize| -> f64 {
        let t = corners[i];
        if t * d < 0.0 && t.abs() < 0.9 * PI && wire[i].is_line() && wire[(i + 1) % n].is_line() {
            let (sn, cs) = sin_cos(0.5 * t.abs());
            d.abs() * sn / cs
        } else {
            0.0
        }
    };
    let cuts: Vec<f64> = (0..n).map(cut).collect();
    let room = |i: usize| {
        !wire[i].is_line()
            || cuts[(i + n - 1) % n] + cuts[i] <= dist(wire[i].a, wire[i].b) * (1.0 - 1e-9) - TOL
    };
    let rooms: Vec<bool> = (0..n).map(room).collect();
    let far = (0..n).filter(|&i| cuts[i] > 0.0).fold(0.0f64, |f, i| f.max(hypot(cuts[i], d)));
    let large = !shrinks || {
        let b = wire.iter().fold(crate::math::Aabb::EMPTY, |b, s| b.union(s.bounds()));
        b.size().max_elem() > 2.0 * far + TOL
    };
    let trimmed = |i: usize| large && cuts[i] > 0.0 && rooms[i] && rooms[(i + 1) % n];
    for i in 0..n {
        if !trimmed(i) {
            continue;
        }
        let j = (i + 1) % n;
        let (s, v) = (&wire[i], wire[i].b);
        let u = (s.a - s.b) / dist(s.a, s.b);
        let x = v + perp(u) * d + u * cuts[i];
        sides[i][0].b = x;
        sides[j][0].a = x;
    }
    // The place where two moved lines meet at a sharp corner. They end there, which is the
    // same path as the ends of both and two more lines between them.
    let tip = |i: usize| -> Option<Vec2> {
        let (s, t, turn) = (&wire[i], &wire[(i + 1) % n], corners[i]);
        let far = sin_cos(0.5 * turn).1;
        let sharp = turn * d > 0.0 && limit.min(FARTHEST) * far >= 1.0;
        (sharp && n > 1 && s.is_line() && t.is_line()).then(|| {
            let right = |s: &Segment| perp((s.b - s.a) / dist(s.a, s.b)) * -d;
            s.b + (right(s) + right(t)) * (0.5 / (far * far))
        })
    };
    let tips: Vec<Option<Vec2>> = (0..n).map(tip).collect();
    for (i, tip) in tips.iter().enumerate() {
        if let &Some(tip) = tip {
            sides[i][0].b = tip;
            sides[(i + 1) % n][0].a = tip;
        }
    }
    for i in 0..n {
        // The corner before this segment has the name of the one before it.
        named.resize(out.len(), i.saturating_sub(1) as u32);
        out.append(&mut sides[i]);
        named.resize(out.len(), i as u32);
        if trimmed(i) || tips[i].is_some() {
            continue;
        }
        let id = SegmentId { segment: wire[i].id.segment | CORNER, ..wire[i].id };
        let (s, t, turn) = (&wire[i], &wire[(i + 1) % n], corners[i]);
        let v = s.b;
        let right = |t: Vec2| perp(t) * -d;
        let (e, f) = (right(s.directions().1), right(t.directions().0));
        let (p, q) = (v + e, v + f);
        if dist(p, q) <= 0.5 * TOL && turn.abs() < 1.0 {
            continue;
        }
        let line = |a: Vec2, b: Vec2| Segment::line(a, b, id);
        if d.abs() * sq(turn) <= 8.0 * EXACT {
            out.push(line(p, q));
            continue;
        }
        let far = sin_cos(0.5 * turn).1;
        if turn * d > 0.0 && limit.min(FARTHEST) * far >= 1.0 {
            // The tip lies on the line that halves the corner.
            let tip = v + (e + f) * (0.5 / (far * far));
            if dist(p, tip) > TOL {
                out.push(line(p, tip));
                out.push(line(tip, q));
            } else {
                out.push(line(p, q));
            }
            continue;
        }
        let shape = Shape::Arc { c: v, r: d.abs(), sweep: turn };
        out.push(Segment { a: p, b: q, shape, id });
    }
    // What was added after the last segment.
    named.resize(out.len(), n as u32 - 1);
    Ok(())
}

/// The angle by which the boundary turns from segment `i` to the next, to the left when
/// it is positive.
fn corner(wire: &[Segment], i: usize) -> Result<f64, SketchError> {
    let j = (i + 1) % wire.len();
    let (s, t) = (&wire[i], &wire[j]);
    let (d, e) = (s.directions().1, t.directions().0);
    let turn = atan2(d.cross(e), d.dot(e));
    if turn.abs() < PI - 0.1 {
        return Ok(turn);
    }
    // A cusp. The numbers do not say whether it turned to the left or to the right,
    // but the sides do: the region is to the left of the second one. If the first
    // one lies there too, the region is a thin tip.
    let back = s.reversed();
    let left = beside(t, &back).ok_or(SketchError::Undecided(i as u32, j as u32, s.b))? > 0.0;
    Ok(if left == (turn > 0.0) { turn } else { turn - 2.0 * PI * turn.signum() })
}
