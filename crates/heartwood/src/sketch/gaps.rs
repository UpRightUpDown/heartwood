//! Ends that nearly meet something, and closing them.

use super::arrange::{Pieces, Source, arrange, rect};
use super::curve::{closest, part};
use super::regions::Regions;
use super::tree::{Rect, Tree};
use super::{Sketch, SketchError};
use crate::TOL;
use crate::math::Vec2;
use crate::sweep::profile::{Segment, dist, norm2};

/// How gaps are handled.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Options {
    /// Gaps up to this size are reported.
    pub report: f64,
    /// Gaps up to this size are closed by moving the ends. Zero moves nothing.
    pub close: f64,
}

impl Default for Options {
    fn default() -> Options {
        Options { report: 0.01, close: 0.0 }
    }
}

/// An end of a curve that lies on no other curve but near one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gap {
    /// The curve with the end, and whether it is its first end.
    pub curve: u32,
    pub at_start: bool,
    /// The curve that it misses.
    pub other: u32,
    /// Which end of the other curve is near, if it is one that is loose as well.
    pub other_end: Option<bool>,
    /// The end, and the place on the other curve that is closest.
    pub from: Vec2,
    pub to: Vec2,
    /// The distance between them.
    pub size: f64,
    /// Whether the gap was closed.
    pub closed: bool,
}

/// Closing one gap can move another curve a little, so that an end that was put on
/// it misses it again. After this many rounds what is open stays open.
const ROUNDS: usize = 4;

/// A loose end: the piece, which of its ends, and the segment that it ends.
#[derive(Clone, Copy)]
struct End {
    piece: u32,
    side: u8,
    root: u32,
    at: Vec2,
}

pub(super) fn solve(sketch: &Sketch, options: &Options) -> Result<Regions, SketchError> {
    let fine = |x: f64| x.is_finite() && x >= 0.0;
    if !(fine(options.report) && fine(options.close)) {
        return Err(SketchError::BadNumber);
    }
    let mut roots = sketch.segs.clone();
    let mut gaps: Vec<Gap> = Vec::new();
    for turn in 0.. {
        let pieces = arrange(&roots, |i| Source { curve: roots[i].id.wire, forward: true })?;
        let limit = options.report.max(options.close);
        let found = if limit > TOL { find(&pieces, &roots, limit) } else { Vec::new() };
        let close = turn < ROUNDS && found.iter().any(|x| x.0.size <= options.close);
        if !close {
            let open = found.into_iter().map(|x| x.0).filter(|g| g.size <= options.report);
            gaps.extend(open);
            return Regions::new(sketch.frame, roots, pieces, gaps);
        }
        // Where the ends of each segment go.
        let mut to: Vec<[Vec2; 2]> = roots.iter().map(|s| [s.a, s.b]).collect();
        for (g, a, b) in found.into_iter().filter(|x| x.0.size <= options.close) {
            let goal = if b.is_some() { g.from.lerp(g.to, 0.5) } else { g.to };
            for e in std::iter::once(a).chain(b) {
                to[e.root as usize][e.side as usize] = goal;
            }
            gaps.push(Gap { closed: true, ..g });
        }
        let mut moved = Vec::with_capacity(roots.len());
        for (s, t) in roots.iter().zip(&to) {
            if *t == [s.a, s.b] {
                moved.push(s.clone());
                continue;
            }
            let name = s.id.wire;
            // A curve that is hardly longer than the gap cannot follow.
            let chain = part(s, (0.0, 1.0), t[0], t[1])
                .filter(|c| c.iter().all(|s| s.check().is_ok()))
                .ok_or(SketchError::Undecided(name, name, s.a))?;
            moved.extend(chain);
        }
        roots = moved;
    }
    unreachable!("the last round returns")
}

/// Loose ends with something no farther than `limit`, the closest pairs of ends
/// first. Each end is named once.
fn find(pieces: &Pieces, roots: &[Segment], limit: f64) -> Vec<(Gap, End, Option<End>)> {
    let edges = &pieces.edges;
    let mut uses = vec![0u32; pieces.at.len()];
    for e in edges {
        uses[e.ends[0] as usize] += 1;
        uses[e.ends[1] as usize] += 1;
    }
    let mut ends: Vec<End> = Vec::new();
    for (k, e) in edges.iter().enumerate() {
        for side in 0..2 {
            let v = e.ends[side] as usize;
            let share = if side == 0 { e.root.1 } else { e.root.2 };
            if uses[v] == 1 && share == side as f64 {
                let at = pieces.at[v];
                ends.push(End { piece: k as u32, side: side as u8, root: e.root.0, at });
            }
        }
    }
    if ends.is_empty() {
        return Vec::new();
    }
    let curve = |e: &End| roots[e.root as usize].id.wire;
    let gap = |a: &End, other: u32, other_end: Option<bool>, to: Vec2| Gap {
        curve: curve(a),
        at_start: a.side == 0,
        other,
        other_end,
        from: a.at,
        to,
        size: dist(a.at, to),
        closed: false,
    };
    // Pairs of loose ends, the closest first.
    let half = 0.5 * limit;
    let boxes: Vec<Rect> = ends.iter().map(|e| Rect { lo: e.at, hi: e.at }.grow(half)).collect();
    let mut pairs = Tree::new(&boxes).pairs(20, &[], |i, j, out| {
        let (a, b) = (&ends[i as usize], &ends[j as usize]);
        let d = norm2(a.at - b.at);
        // The two ends of a short piece are no gap.
        let own = a.piece == b.piece && roots[a.root as usize].length() <= 4.0 * limit;
        if d <= limit * limit && !own {
            out.push((d, i, j));
        }
    });
    pairs.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut done = vec![false; ends.len()];
    let mut out = Vec::new();
    for (_, i, j) in pairs {
        let (i, j) = (i as usize, j as usize);
        if !(done[i] || done[j]) {
            (done[i], done[j]) = (true, true);
            let (a, b) = (ends[i], ends[j]);
            out.push((gap(&a, curve(&b), Some(b.side == 0), b.at), a, Some(b)));
        }
    }
    if done.iter().all(|&d| d) {
        return out;
    }
    // The others, with the closest curve.
    let boxes: Vec<Rect> = edges.iter().map(|e| rect(&e.seg)).collect();
    let tree = Tree::new(&boxes);
    for (i, a) in ends.iter().enumerate().filter(|x| !done[x.0]) {
        let own = &edges[a.piece as usize];
        let far = own.ends[1 - a.side as usize];
        let near = Rect { lo: a.at, hi: a.at }.grow(limit);
        let mut best: Option<(f64, u32, Vec2)> = None;
        tree.visit(
            |r| r.overlaps(&near),
            |k| {
                // An end that ran over the curve it was meant for is no gap.
                if k == a.piece as usize || edges[k].ends.contains(&far) {
                    return;
                }
                let q = closest(&edges[k].seg, a.at).1;
                let d = dist(q, a.at);
                if d <= limit && best.is_none_or(|b| (d, k as u32) < (b.0, b.1)) {
                    best = Some((d, k as u32, q));
                }
            },
        );
        if let Some((_, k, q)) = best {
            let other = roots[edges[k as usize].root.0 as usize].id.wire;
            out.push((gap(&ends[i], other, None, q), ends[i], None));
        }
    }
    out
}
