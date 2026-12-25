//! Cuts curves at their contacts, so that what is left meets at nodes only.
//!
//! One round finds all contacts, numbers them, and cuts every curve at its nodes.
//! Pieces between the same two nodes that lie on each other become one. A piece can
//! move by up to a tolerance when it is put on its nodes, and near contacts at small
//! angles a third curve can pass by a node without a contact of its own. After such
//! a round the pieces go through another one, with their nodes as ends, until a
//! round finds nothing new. Ends are compared with every curve, so in the result no
//! node lies closer to a piece than the tolerance unless it is an end of it.
//!
//! Only pieces that moved, and those next to a near contact, are in doubt. A later
//! round looks at pairs with at least one of them.

use super::SketchError;
use super::curve::{backing, closest, heading, noise, part};
use super::free::{self, Pool};
use super::meet::{self, BOTH, FAR, Hit, NO_END};
use super::nodes;
use super::tree::{Rect, Tree};
use crate::TOL;
use crate::math::{Vec2, sq};
use crate::sweep::profile::{Segment, Shape, dist, norm2};
use smallvec::{SmallVec, smallvec};
use std::sync::Mutex;

/// Rounds that may be needed. Two are enough for nearly everything. But where one end
/// after another lies next to a curve that the ends before it have bent, each takes one.
const ROUNDS: usize = 64;

/// How far a curve may move in all rounds together. After a few rounds, those that are
/// still in doubt are compared with where they came from.
const FARTHEST: f64 = 16.0 * TOL;

/// How far a piece may move to its nodes in one round. A group of points that is one
/// node is no wider than four tolerances, and a contact is within one of its curves.
/// More than that is no rounding of the input but a fault, and it would bend a curve.
const MOST: f64 = 6.0 * TOL;

/// A curve that a piece came from, and whether the piece runs the same way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Source {
    /// The number of the curve.
    pub curve: u32,
    pub forward: bool,
}
pub(super) type Sources = SmallVec<[Source; 2]>;

/// A piece of a curve between two nodes, which it meets nowhere else.
#[derive(Clone, Debug)]
pub(super) struct Edge {
    pub ends: [u32; 2],
    pub seg: Segment,
    /// All curves that run along here.
    pub from: Sources,
    /// The segment that this was cut from, and the shares where it was cut.
    pub root: (u32, f64, f64),
}

pub(super) struct Pieces {
    pub at: Vec<Vec2>,
    pub edges: Vec<Edge>,
}

/// A place where a curve is cut.
#[derive(Clone, Copy)]
struct Stop {
    u: f64,
    node: u32,
    wide: f64,
    /// The node is not on the curve.
    off: bool,
}

/// Cuts the segments. The sources of a segment are given by `from`.
pub(super) fn arrange(
    roots: &[Segment],
    from: impl Fn(usize) -> Source,
) -> Result<Pieces, SketchError> {
    let sources: Vec<Sources> = (0..roots.len()).map(|i| smallvec![from(i)]).collect();
    let roots_of = |i: usize| (i as u32, 0.0, 1.0);
    let (mut pieces, mut doubt, _) = round(roots, &sources, &[], roots_of)?;
    for turn in 0..ROUNDS {
        if turn > 2 {
            stray(&pieces, &doubt, roots)?;
        }
        if !doubt.contains(&true) {
            merge(&mut pieces.edges);
            return Ok(pieces);
        }
        if near_doubt(&mut pieces, &mut doubt)? {
            continue;
        }
        let some: Vec<usize> = (0..doubt.len()).collect();
        let (new, unsure, _) = again(&pieces.edges, &doubt, &some)?;
        (pieces, doubt) = (new, unsure);
    }
    let first = doubt.iter().position(|&d| d).unwrap_or(0);
    Err(SketchError::Unsettled(pieces.edges[first].from[0].curve))
}

/// One more round with some of the pieces.
fn again(
    edges: &[Edge],
    doubt: &[bool],
    some: &[usize],
) -> Result<(Pieces, Vec<bool>, Vec<u32>), SketchError> {
    let segs: Vec<Segment> = some.iter().map(|&i| edges[i].seg.clone()).collect();
    let sources: Vec<Sources> = some.iter().map(|&i| edges[i].from.clone()).collect();
    let doubt: Vec<bool> = some.iter().map(|&i| doubt[i]).collect();
    round(&segs, &sources, &doubt, |i| edges[some[i]].root)
}

/// One more round with only the pieces in doubt and all that come close to them. Says
/// whether that was enough. If not, nothing has changed, and all have to be looked at.
///
/// A round looks for contacts of pieces in doubt only. What it changes are these pieces
/// and those that they meet, so all others would come out as they are. Two nodes that were
/// there before can become one. Both are then next to a contact, and so next to a piece in
/// doubt, and all pieces that end at one of them are among those that are looked at.
fn near_doubt(pieces: &mut Pieces, doubt: &mut Vec<bool>) -> Result<bool, SketchError> {
    let edges = &pieces.edges;
    let unsure: Vec<usize> = (0..edges.len()).filter(|&i| doubt[i]).collect();
    if unsure.len() * 8 > edges.len() || edges.len() < 200 {
        return Ok(false);
    }
    let boxes: Vec<Rect> = unsure.iter().map(|&i| rect(&edges[i].seg).grow(8.0 * TOL)).collect();
    let tree = Tree::new(&boxes);
    let close = |i: usize| {
        let r = around(&edges[i].seg);
        let is = std::cell::Cell::new(false);
        tree.visit(|b| !is.get() && b.overlaps(&r), |_| is.set(true));
        is.get()
    };
    let some: Vec<usize> = (0..edges.len()).filter(|&i| doubt[i] || close(i)).collect();
    if some.len() * 2 > edges.len() {
        return Ok(false);
    }
    let (new, unsure, ends) = again(edges, doubt, &some)?;
    // The old number of each new node, or one more than all old ones.
    let mut old = vec![u32::MAX; new.at.len()];
    for (k, &i) in some.iter().enumerate() {
        for side in 0..2 {
            // A node is where the first of its points is, so that one gives the number.
            let n = &mut old[ends[2 * k + side] as usize];
            if *n == u32::MAX {
                *n = edges[i].ends[side];
            }
        }
    }
    for (n, &p) in old.iter_mut().zip(&new.at) {
        if *n == u32::MAX {
            *n = pieces.at.len() as u32;
            pieces.at.push(p);
        }
    }
    let mut gone = some.iter().copied().peekable();
    let mut k = 0;
    pieces.edges.retain(|_| {
        k += 1;
        gone.next_if_eq(&(k - 1)).is_none()
    });
    *doubt = vec![false; pieces.edges.len()];
    let named = |e: Edge| Edge { ends: e.ends.map(|v| old[v as usize]), ..e };
    pieces.edges.extend(new.edges.into_iter().map(named));
    doubt.extend(unsure);
    Ok(true)
}

/// Refuses pieces in doubt that are far from the segment that they were cut from.
fn stray(pieces: &Pieces, doubt: &[bool], roots: &[Segment]) -> Result<(), SketchError> {
    for (e, _) in pieces.edges.iter().zip(doubt).filter(|x| *x.1) {
        for p in [e.seg.a, e.seg.b] {
            if !(dist(closest(&roots[e.root.0 as usize], p).1, p) <= FARTHEST) {
                return Err(SketchError::Unsettled(e.from[0].curve));
            }
        }
    }
    Ok(())
}

/// A box around a segment that takes less time than the best one.
fn around(s: &Segment) -> Rect {
    match s.shape {
        // Up to half a turn an arc is nowhere farther from its chord than half of that.
        Shape::Arc { sweep, .. } if sweep.abs() <= 3.0 => {
            let mut r = Rect { lo: s.a, hi: s.a };
            r.add(s.b);
            r.grow(0.5 * dist(s.a, s.b))
        }
        _ => rect(s),
    }
}

pub(super) fn rect(s: &Segment) -> Rect {
    match s.shape {
        Shape::Line => {
            let mut r = Rect { lo: s.a, hi: s.a };
            r.add(s.b);
            r
        }
        _ => {
            let b = s.bounds();
            Rect { lo: Vec2::new(b.min.x, b.min.y), hi: Vec2::new(b.max.x, b.max.y) }
        }
    }
}

/// One round. `doubt` tells which segments may have contacts that are not at their
/// ends, and is empty for all. Says which pieces are in doubt after it, and the nodes at
/// both ends of each segment.
fn round(
    segs: &[Segment],
    from: &[Sources],
    doubt: &[bool],
    root: impl Fn(usize) -> (u32, f64, f64),
) -> Result<(Pieces, Vec<bool>, Vec<u32>), SketchError> {
    let curve = |i: u32| from[i as usize][0].curve;
    let mut hits = contacts(segs, doubt)?;
    // How far curves stay together from contacts at their ends.
    let wide: Vec<Hit> = hits.iter().filter(|h| h.end != NO_END && h.wide > FAR).copied().collect();
    hits.retain(|h| h.end != BOTH);
    // The ends come first, two for each segment, and then the contacts.
    let mut points: Vec<Vec2> = Vec::with_capacity(2 * segs.len() + hits.len());
    points.extend(segs.iter().flat_map(|s| [s.a, s.b]));
    points.extend(hits.iter().filter(|h| h.end == NO_END).map(|h| h.at));
    let ends = 2 * segs.len() as u32;
    // Every end that lies on a curve is that end, whatever its number.
    let inner: Vec<u32> = hits.iter().filter(|h| h.end == NO_END).map(|h| h.i).collect();
    let name = |p: u32| curve(if p < ends { p / 2 } else { inner[(p - ends) as usize] });
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    for h in hits.iter().filter(|h| h.end != NO_END) {
        // Next to an end of the other curve it is that end. Otherwise three points
        // that are a little farther apart than the tolerance could send each piece
        // between two of them around the third, again and again.
        let s = &segs[h.j as usize];
        let side = (dist(h.at, s.b) < dist(h.at, s.a)) as u32;
        let d = dist(h.at, if side == 0 { s.a } else { s.b });
        if d <= 1.5 * TOL || d <= 4.0 * TOL && s.length() <= 4.0 * TOL {
            pairs.push((2 * h.i + h.end as u32, 2 * h.j + side));
        }
    }
    let nodes = nodes::group(&points, &pairs, name)?;

    // Where each segment is cut, sorted by segment.
    let mut first = vec![0u32; segs.len() + 1];
    let mut count = |i: u32| first[i as usize + 1] += 1;
    for h in &hits {
        count(h.j);
        if h.end == NO_END {
            count(h.i);
        }
    }
    for i in 0..segs.len() {
        first[i + 1] += first[i];
    }
    // That matters only for segments that are cut.
    let is_cut = |i: u32| first[i as usize] < first[i as usize + 1];
    let mut reach: Vec<(u32, f64, f64)> = wide
        .iter()
        .flat_map(|h| [(h.i, h.u, h.wide), (h.j, h.v, h.wide)])
        .filter(|r| is_cut(r.0))
        .collect();
    reach.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut fill = first.clone();
    let none = Stop { u: 0.0, node: 0, wide: 0.0, off: false };
    let mut stops = vec![none; first[segs.len()] as usize];
    let mut put = |i: u32, s: Stop| {
        let k = &mut fill[i as usize];
        stops[*k as usize] = s;
        *k += 1;
    };
    let mut contact = ends;
    for h in &hits {
        let p = if h.end == NO_END {
            contact += 1;
            contact - 1
        } else {
            2 * h.i + h.end as u32
        };
        let node = nodes.of[p as usize];
        let far = h.off + dist(nodes.at[node as usize], h.at);
        let off = far > noise(h.at);
        put(h.j, Stop { u: h.v, node, wide: h.wide, off });
        if h.end == NO_END {
            put(h.i, Stop { u: h.u, node, wide: h.wide, off });
        }
    }

    let mut edges: Vec<Edge> = Vec::with_capacity(segs.len() + stops.len());
    let mut doubt: Vec<bool> = Vec::with_capacity(segs.len() + stops.len());
    for (i, s) in segs.iter().enumerate() {
        let (n0, n1) = (nodes.of[2 * i], nodes.of[2 * i + 1]);
        let (a, b) = (nodes.at[n0 as usize], nodes.at[n1 as usize]);
        let off = |p: Vec2, q: Vec2| p != q && dist(p, q) > noise(p);
        let own = &mut stops[first[i] as usize..first[i + 1] as usize];
        own.sort_unstable_by(|x, y| x.u.total_cmp(&y.u).then(x.node.cmp(&y.node)));
        let (r, r0, r1) = root(i);
        let mut last = Stop { u: 0.0, node: n0, wide: 0.0, off: off(a, s.a) };
        let end = Stop { u: 1.0, node: n1, wide: 0.0, off: off(b, s.b) };
        let long = if own.is_empty() { 0.0 } else { s.length() };
        let from_ends = {
            let k = reach.partition_point(|r| r.0 < i as u32);
            let n = reach[k..].partition_point(|r| r.0 == i as u32);
            &reach[k..k + n]
        };
        for &stop in own.iter().chain([&end]) {
            let (a, b) = (nodes.at[last.node as usize], nodes.at[stop.node as usize]);
            if stop.off && !(dist(s.point_at(stop.u), b) <= MOST) {
                return Err(SketchError::Moved(from[i][0].curve, b));
            }
            let ends = [last.node, stop.node];
            let near = 2.0 * (last.wide + stop.wide) + 100.0 * TOL;
            let close = last.wide + stop.wide > 0.0 && (stop.u - last.u) * long <= near;
            // A contact beyond another cut whose stretch goes on into this piece.
            let into = from_ends.iter().any(|&(_, u, wide)| {
                u < last.u && (last.u - u) * long <= 2.0 * wide
                    || u > stop.u && (u - stop.u) * long <= 2.0 * wide
            });
            let unsure = close || into || last.off || stop.off;
            // A line does not come back, and an arc only after a whole turn.
            let back = match s.shape {
                Shape::Line => false,
                Shape::Arc { sweep, .. } | Shape::Ellipse { sweep, .. } => {
                    (stop.u - last.u) * sweep.abs() > 1.0
                }
                Shape::Spline(_) => true,
            };
            if ends[0] == ends[1] && !back {
                last = stop;
                continue;
            }
            let shares = (last.u, stop.u);
            let whole = shares == (0.0, 1.0);
            if !whole && ends[0] == ends[1] && (stop.u - last.u) * long <= 2.0 * TOL {
                last = stop;
                continue;
            }
            let name = from[i][0].curve;
            let chain = part(s, shares, a, b).ok_or(SketchError::Undecided(name, name, a))?;
            if ends[0] == ends[1] && small(&chain[0]) {
                last = stop;
                continue;
            }
            let at = |u: f64| if u == 1.0 { r1 } else { r0 + (r1 - r0) * u };
            if let [seg] = &chain[..] {
                let root = (r, at(last.u), at(stop.u));
                edges.push(Edge { ends, seg: seg.clone(), from: from[i].clone(), root });
                doubt.push(unsure);
            } else {
                // Two halves of an arc. The next round gives a node to the place
                // where they meet.
                let mid = at(0.5 * (last.u + stop.u));
                for (k, seg) in chain.into_iter().enumerate() {
                    let root = [(r, at(last.u), mid), (r, mid, at(stop.u))][k];
                    edges.push(Edge { ends, seg, from: from[i].clone(), root });
                    doubt.push(true);
                }
            }
            last = stop;
        }
    }
    let mut of = nodes.of;
    of.truncate(ends as usize);
    Ok((Pieces { at: nodes.at, edges }, doubt, of))
}

/// Whether all of a piece that starts and ends at one node is next to it.
fn small(s: &Segment) -> bool {
    match &s.shape {
        Shape::Line => true,
        Shape::Arc { r, .. } => *r <= TOL,
        Shape::Ellipse { a, b, .. } => a.max(*b) <= TOL,
        Shape::Spline(c) => c
            .control_points()
            .iter()
            .all(|h| norm2(Vec2::new(h[0], h[1]) / h[3] - s.a) <= sq(2.0 * TOL)),
    }
}

fn contacts(segs: &[Segment], doubt: &[bool]) -> Result<Vec<Hit>, SketchError> {
    let pool = Pool::new(segs);
    let rects: Vec<Rect> = segs.iter().map(|s| rect(s).grow(0.5 * TOL)).collect();
    let tree = Tree::new(&rects);
    let free = |s: &Segment| matches!(s.shape, Shape::Spline(_) | Shape::Ellipse { .. });
    let ns = if segs.iter().any(free) { 3000 } else { 40 };
    // The failure of the first pair that has one, whatever thread found it.
    let failed: Mutex<Option<((u32, u32), SketchError)>> = Mutex::new(None);
    let mut hits = tree.pairs(ns, doubt, |i, j, out: &mut Vec<Hit>| {
        if let Err(e) = meet::meet(segs, &pool, i, j, out) {
            let mut first = failed.lock().expect("no thread panics here");
            if first.is_none_or(|f| (i, j) < f.0) {
                *first = Some(((i, j), e));
            }
        }
    });
    if let Some((_, e)) = failed.into_inner().expect("no thread panics here") {
        return Err(e);
    }
    for (i, s) in segs.iter().enumerate() {
        if s.is_spline() && doubt.get(i) != Some(&false) {
            free::alone(segs, &pool, i as u32, &mut hits)?;
        }
    }
    Ok(hits)
}

/// Makes one of all pieces between the same nodes that lie on each other.
///
/// Two such pieces have no contact between their ends, or there would be another
/// node. So they are apart somewhere or together all along. A piece may be so short that
/// all of it is next to an end of the other one, so the middles of both have to agree.
fn merge(edges: &mut Vec<Edge>) {
    let mut keys: Vec<(u64, u32)> = edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let (a, b) = (e.ends[0].min(e.ends[1]), e.ends[0].max(e.ends[1]));
            ((a as u64) << 32 | b as u64, i as u32)
        })
        .collect();
    keys.sort_unstable();
    let mut gone: Vec<bool> = Vec::new();
    for g in keys.chunk_by(|a, b| a.0 == b.0).filter(|g| g.len() > 1) {
        gone.resize(edges.len(), false);
        for (k, &(_, i)) in g.iter().enumerate() {
            if gone[i as usize] {
                continue;
            }
            let mut keep = i as usize;
            for &(_, j) in &g[k + 1..] {
                let j = j as usize;
                if gone[j] || !together(&edges[keep], &edges[j]) {
                    continue;
                }
                // The simpler one stays.
                let (stay, go) =
                    if kind(&edges[j]) < kind(&edges[keep]) { (j, keep) } else { (keep, j) };
                let same = one_way(&edges[stay], &edges[go]);
                let more = std::mem::take(&mut edges[go].from);
                edges[stay]
                    .from
                    .extend(more.iter().map(|s| Source { forward: s.forward == same, ..*s }));
                gone[go] = true;
                keep = stay;
            }
        }
    }
    if !gone.is_empty() {
        let mut k = 0;
        edges.retain(|_| {
            k += 1;
            !gone[k - 1]
        });
    }
}

fn kind(e: &Edge) -> u8 {
    match e.seg.shape {
        Shape::Line => 0,
        Shape::Arc { .. } => 1,
        Shape::Ellipse { .. } => 2,
        Shape::Spline(_) => 3,
    }
}

fn together(p: &Edge, q: &Edge) -> bool {
    if p.seg.is_line() && q.seg.is_line() {
        return true;
    }
    [(p, q), (q, p)].iter().all(|(p, q)| {
        let m = p.seg.point_at(0.5);
        dist(closest(&q.seg, m).1, m) <= TOL
    })
}

/// Whether two pieces that lie on each other run the same way.
fn one_way(p: &Edge, q: &Edge) -> bool {
    if p.ends[0] != p.ends[1] {
        return p.ends == q.ends;
    }
    let (d, e, f) = (heading(&p.seg), heading(&q.seg), backing(&q.seg));
    let (e, f) = (e / e.norm(), f / f.norm());
    d.dot(e) >= d.dot(f)
}
