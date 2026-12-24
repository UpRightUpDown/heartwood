//! The map that pieces of curves draw in the plane: which piece follows which
//! around a node, the loops around each face, and which face lies in which.
//!
//! Places are used for two questions only, and each is asked once: in which order
//! pieces leave a node, and what lies to the left of a group of pieces. All else is
//! counting, and the counts are checked. For every connected group with V nodes, E
//! pieces and L loops, V - E + L = 2 has to hold, with one loop on the outside. A
//! map with a wrong order around some node has a hole through it and fails that.

use super::SketchError;
use super::arrange::{Edge, Pieces, rect};
use super::curve::{backing, beside, closest, heading, part};
use super::nodes::{find, unite};
use super::tree::{Rect, Tree};
use crate::TOL;
use crate::math::{Vec2, sin_cos};
use crate::sweep::contact::cross;
use crate::sweep::profile::{Segment, Shape, dist};
use crate::sweep::spline;
use std::sync::OnceLock;

pub(super) const NONE: u32 = u32::MAX;

/// Pieces that leave a node at angles that differ by less than this are ordered by
/// where they are farther out. A touch is known to about sqrt(8 r TOL) along a curve
/// of radius r, and there it has a slope of sqrt(8 TOL / r). That is below this for
/// every radius above a ten thousandth.
const CLOSE: f64 = 0.1;

/// A piece as seen in one direction: twice its number, plus one for the direction
/// from its second end to its first.
pub(super) type Half = u32;

pub(super) struct Map {
    pub at: Vec<Vec2>,
    pub edges: Vec<Edge>,
    /// Pieces with the same face on both sides. They have no loops.
    pub loose: Vec<bool>,
    /// For each node, where its halves start in `out`.
    first: Vec<u32>,
    /// The halves that leave each node, counter-clockwise.
    out: Vec<Half>,
    /// The place of each half in `out`.
    place: Vec<u32>,
    /// The half that follows along the face to the left.
    pub next: Vec<Half>,
    /// The face to the left of each half. Face 0 is the one without a bound.
    pub face: Vec<u32>,
    /// One half of each loop, with the area to its left.
    pub loops: Vec<(Half, f64)>,
    /// The loop around each face, and the loops around what lies in it.
    pub around: Vec<u32>,
    pub within: Vec<Vec<u32>>,
    tree: OnceLock<Tree>,
}

/// Where a point of the plane is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Spot {
    Face(u32),
    Edge(u32),
}

/// The area between a segment and its chord.
fn bulge(s: &Segment) -> f64 {
    match s.shape {
        Shape::Line => 0.0,
        Shape::Arc { c, r, sweep } => 0.5 * (r * r * sweep - (s.a - c).cross(s.b - c)),
        Shape::Ellipse { a, b, sweep, .. } => 0.5 * a * b * (sweep - sin_cos(sweep).0),
        Shape::Spline(ref c) => spline::area(c),
    }
}

/// Grows with the angle of a direction, from 0 to 4 for a whole turn. The slope is
/// between a half and one, up to a factor.
fn turn(d: Vec2) -> f64 {
    let k = d.y / (d.x.abs() + d.y.abs());
    if d.x < 0.0 {
        2.0 - k
    } else if d.y < 0.0 {
        4.0 + k
    } else {
        k
    }
}

impl Map {
    pub fn new(p: Pieces) -> Result<Map, SketchError> {
        let (n, m) = (p.at.len(), p.edges.len());
        let mut map = Map {
            at: p.at,
            edges: p.edges,
            loose: vec![false; m],
            first: vec![0; n + 1],
            out: vec![0; 2 * m],
            place: vec![NONE; 2 * m],
            next: vec![NONE; 2 * m],
            face: vec![NONE; 2 * m],
            loops: Vec::new(),
            around: Vec::new(),
            within: Vec::new(),
            tree: OnceLock::new(),
        };
        map.turn_around()?;
        #[cfg(any())]
        if std::env::var("SKETCH_TRACE").is_ok() {
            for v in 0..n {
                println!(
                    "node {v} {:?}: {:?}",
                    map.at[v],
                    &map.out[map.first[v] as usize..map.first[v + 1] as usize]
                );
            }
            for (e, x) in map.edges.iter().enumerate() {
                println!(
                    "edge {e} {:?} curve {} {:?} {:?}",
                    x.ends,
                    x.from[0].curve,
                    heading(&x.seg),
                    backing(&x.seg)
                );
            }
        }
        let mut of = map.trace();
        // Before anything is taken away: with a wrong order around a node, a piece
        // that is part of a ring can have one loop on both sides.
        map.count()?;
        // Both sides of a piece are in one loop exactly when taking it away parts
        // the pieces around it, so it bounds nothing. Taking all of these away at
        // once leaves the loops of the others.
        let mut any = false;
        for e in 0..m {
            if of[2 * e] == of[2 * e + 1] {
                map.loose[e] = true;
                any = true;
            }
        }
        if any {
            map.take_out();
            of = map.trace();
        }
        map.nest(&of)?;
        Ok(map)
    }

    /// The node where a half starts.
    #[inline]
    pub fn origin(&self, h: Half) -> u32 {
        self.edges[h as usize / 2].ends[h as usize & 1]
    }

    /// Sorts the halves around every node.
    fn turn_around(&mut self) -> Result<(), SketchError> {
        for e in &self.edges {
            self.first[e.ends[0] as usize + 1] += 1;
            self.first[e.ends[1] as usize + 1] += 1;
        }
        for i in 1..self.first.len() {
            self.first[i] += self.first[i - 1];
        }
        let mut fill = self.first.clone();
        for (e, x) in self.edges.iter().enumerate() {
            for side in 0..2 {
                let k = &mut fill[x.ends[side] as usize];
                self.out[*k as usize] = (2 * e + side) as Half;
                *k += 1;
            }
        }
        let mut fan: Vec<(f64, Half)> = Vec::new();
        for v in 0..self.at.len() {
            let (from, to) = (self.first[v] as usize, self.first[v + 1] as usize);
            // Two are in order whichever comes first.
            if to - from < 3 {
                continue;
            }
            fan.clear();
            for &h in &self.out[from..to] {
                let s = &self.edges[h as usize / 2].seg;
                let d = if h & 1 == 0 { heading(s) } else { backing(s) };
                fan.push((turn(d), h));
            }
            fan.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let n = fan.len();
            let close = |i: usize| {
                let gap = fan[(i + 1) % n].0 - fan[i].0;
                (if i + 1 == n { gap + 4.0 } else { gap }) < CLOSE
            };
            if (0..n).any(close) {
                // Start after a wide gap, so that no close group is cut in two.
                let start = (0..n).find(|&i| !close(i)).map_or(0, |i| i + 1);
                fan.rotate_left(start % n);
                self.sort_close(v, &mut fan)?;
            }
            for (k, f) in fan.iter().enumerate() {
                self.out[from + k] = f.1;
            }
        }
        for (k, &h) in self.out.iter().enumerate() {
            self.place[h as usize] = k as u32;
        }
        Ok(())
    }

    fn sort_close(&self, v: usize, fan: &mut [(f64, Half)]) -> Result<(), SketchError> {
        let mut failed = None;
        for g in fan.chunk_by_mut(|a, b| (b.0 - a.0).rem_euclid(4.0) < CLOSE) {
            // Few pieces leave a node in one direction, so the plain way will do.
            for i in 1..g.len() {
                let mut k = i;
                while k > 0 {
                    match self.left_of(g[k - 1].1, g[k].1) {
                        Some(true) => break,
                        Some(false) => {}
                        None => {
                            failed = Some((g[k - 1].1, g[k].1));
                            break;
                        }
                    }
                    g.swap(k - 1, k);
                    k -= 1;
                }
            }
        }
        match failed {
            None => Ok(()),
            Some((a, b)) => {
                let curve = |h: Half| self.edges[h as usize / 2].from[0].curve;
                Err(SketchError::Undecided(curve(a), curve(b), self.at[v]))
            }
        }
    }

    /// Whether the half `b` leaves the node to the left of `a`.
    ///
    /// Both start out in nearly the same direction.
    fn left_of(&self, a: Half, b: Half) -> Option<bool> {
        let (s, t) = (&self.edges[a as usize / 2].seg, &self.edges[b as usize / 2].seg);
        if s.is_line() && t.is_line() {
            let way = |s: &Segment, h: Half| if h & 1 == 0 { s.b - s.a } else { s.a - s.b };
            let (d, e) = (way(s, a), way(t, b));
            let gap = d.cross(e) / d.norm().max(e.norm());
            // The end of the shorter one is off the other one by this much.
            return (gap.abs() > 1e-3 * TOL).then_some(gap > 0.0);
        }
        if a / 2 == b / 2 {
            // Both ends of a loop. It comes back on the side where its inside is.
            return Some((bulge(s) > 0.0) == (a & 1 == 0));
        }
        // Of a loop only the half that starts here.
        let seg = |s: &Segment, h: Half| {
            let s = if h & 1 == 0 { s.clone() } else { s.reversed() };
            if s.is_ring() { part(&s, (0.0, 0.5), s.a, s.point_at(0.5))?.pop() } else { Some(s) }
        };
        let (p, q) = (seg(s, a)?, seg(t, b)?);
        beside(&p, &q).map(|gap| gap > 0.0)
    }

    /// Leaves out the loose pieces around every node.
    fn take_out(&mut self) {
        let old = std::mem::take(&mut self.out);
        let mut k = 0;
        for v in 0..self.at.len() {
            let range = self.first[v] as usize..self.first[v + 1] as usize;
            self.first[v] = k;
            for &h in &old[range] {
                if self.loose[h as usize / 2] {
                    self.place[h as usize] = NONE;
                } else {
                    self.place[h as usize] = k;
                    self.out.push(h);
                    k += 1;
                }
            }
        }
        *self.first.last_mut().expect("one more than nodes") = k;
    }

    /// The half before `h` around their node, clockwise.
    #[inline]
    pub fn clockwise(&self, h: Half) -> Half {
        let v = self.origin(h) as usize;
        let k = self.place[h as usize];
        self.out[if k == self.first[v] { self.first[v + 1] - 1 } else { k - 1 } as usize]
    }

    /// Follows all loops. Gives the loop of each half.
    fn trace(&mut self) -> Vec<u32> {
        let m = self.edges.len();
        for h in 0..2 * m as u32 {
            // Along the face to the left, the next piece is the first one clockwise
            // from the way back.
            self.next[h as usize] =
                if self.loose[h as usize / 2] { NONE } else { self.clockwise(h ^ 1) };
        }
        let mut of = vec![NONE; 2 * m];
        self.loops.clear();
        for h in 0..2 * m as u32 {
            if of[h as usize] != NONE || self.loose[h as usize / 2] {
                continue;
            }
            let o = self.at[self.origin(h) as usize];
            let mut area = 0.0;
            let mut k = h;
            loop {
                of[k as usize] = self.loops.len() as u32;
                let s = &self.edges[k as usize / 2].seg;
                let part =
                    0.5 * (s.a - o).cross(s.b - o) + if s.is_line() { 0.0 } else { bulge(s) };
                area += if k & 1 == 0 { part } else { -part };
                k = self.next[k as usize];
                if k == h {
                    break;
                }
            }
            self.loops.push((h, area));
        }
        of
    }

    /// Checks V - E + L = 2 for each connected group.
    fn count(&self) -> Result<(), SketchError> {
        let n = self.at.len();
        let mut up: Vec<u32> = (0..n as u32).collect();
        for x in &self.edges {
            unite(&mut up, x.ends[0], x.ends[1]);
        }
        let mut count = vec![0i64; n];
        for v in 0..n {
            count[find(&mut up, v as u32) as usize] += (self.first[v + 1] > self.first[v]) as i64;
        }
        for x in &self.edges {
            count[find(&mut up, x.ends[0]) as usize] -= 1;
        }
        for &(h, _) in &self.loops {
            count[find(&mut up, self.origin(h)) as usize] += 1;
        }
        for &(h, _) in &self.loops {
            let v = self.origin(h);
            if count[find(&mut up, v) as usize] != 2 {
                let curve = self.edges[h as usize / 2].from[0].curve;
                return Err(SketchError::Tangled(curve, self.at[v as usize]));
            }
        }
        Ok(())
    }

    /// Checks the loops of each connected group, and finds the face around it.
    fn nest(&mut self, of: &[u32]) -> Result<(), SketchError> {
        let n = self.at.len();
        let mut up: Vec<u32> = (0..n as u32).collect();
        for (e, x) in self.edges.iter().enumerate() {
            if !self.loose[e] {
                unite(&mut up, x.ends[0], x.ends[1]);
            }
        }
        // V - E + L of each group, and its outer loop.
        let mut count = vec![0i64; n];
        let mut outer = vec![NONE; n];
        for v in 0..n {
            let g = find(&mut up, v as u32);
            count[g as usize] += (self.first[v + 1] > self.first[v]) as i64;
        }
        for (e, x) in self.edges.iter().enumerate() {
            count[up[x.ends[0] as usize] as usize] -= !self.loose[e] as i64;
        }
        let broken = |h: Half| {
            SketchError::Tangled(
                self.edges[h as usize / 2].from[0].curve,
                self.at[self.origin(h) as usize],
            )
        };
        let mut groups: Vec<u32> = Vec::new();
        for (l, &(h, area)) in self.loops.iter().enumerate() {
            let g = up[self.origin(h) as usize] as usize;
            count[g] += 1;
            if area <= 0.0 {
                if outer[g] != NONE {
                    return Err(broken(h));
                }
                outer[g] = l as u32;
                groups.push(g as u32);
            }
        }
        for &(h, _) in &self.loops {
            let g = up[self.origin(h) as usize] as usize;
            if count[g] != 2 || outer[g] == NONE {
                return Err(broken(h));
            }
        }
        // A face for each loop around one, with a number in the order of the loops.
        let mut face_of = vec![NONE; self.loops.len()];
        self.around = vec![NONE];
        for (l, x) in self.loops.iter().enumerate() {
            if x.1 > 0.0 {
                face_of[l] = self.around.len() as u32;
                self.around.push(l as u32);
            }
        }
        self.within = vec![Vec::new(); self.around.len()];
        for (h, &l) in of.iter().enumerate() {
            self.face[h] = if l == NONE { NONE } else { face_of[l as usize] };
        }
        if let [g] = groups[..] {
            face_of[outer[g as usize] as usize] = 0;
        } else {
            self.place_groups(&mut up, &groups, &outer, of, &mut face_of)?;
        }
        for (h, &l) in of.iter().enumerate() {
            if l != NONE {
                self.face[h] = face_of[l as usize];
            }
        }
        for g in groups {
            let l = outer[g as usize];
            self.within[face_of[l as usize] as usize].push(l);
        }
        Ok(())
    }

    /// Finds the face around each group from what lies to the left of its leftmost
    /// point. That belongs to a group that reaches farther to the left, so its own
    /// face is known by then.
    fn place_groups(
        &self,
        up: &mut [u32],
        groups: &[u32],
        outer: &[u32],
        of: &[u32],
        face_of: &mut [u32],
    ) -> Result<(), SketchError> {
        let mut left: Vec<(f64, u32)> = vec![(f64::INFINITY, NONE); self.at.len()];
        for (e, x) in self.edges.iter().enumerate() {
            if self.loose[e] {
                continue;
            }
            let g = find(up, x.ends[0]) as usize;
            let lo = rect(&x.seg).lo.x;
            if lo < left[g].0 {
                left[g] = (lo, e as u32);
            }
        }
        let mut order: Vec<(f64, u32)> = groups.iter().map(|&g| (left[g as usize].0, g)).collect();
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, g) in order {
            let s = &self.edges[left[g as usize].1 as usize].seg;
            let p = s.farthest(Vec2::new(-1.0, 0.0));
            let own = |e: usize| up[self.edges[e].ends[0] as usize] == g;
            let face = match self.to_the_left(p, own) {
                None => 0,
                Some(h) => face_of[of[h as usize] as usize],
            };
            if face == NONE {
                let e = &self.edges[left[g as usize].1 as usize];
                return Err(SketchError::Tangled(e.from[0].curve, p));
            }
            face_of[outer[g as usize] as usize] = face;
        }
        Ok(())
    }

    fn tree(&self) -> &Tree {
        self.tree.get_or_init(|| {
            let rects: Vec<Rect> =
                self.edges.iter().map(|e| rect(&e.seg).grow(0.5 * TOL)).collect();
            Tree::new(&rects)
        })
    }

    /// The first piece to the left of a point, as the half that has the point on
    /// its left. A piece starts just above its lower end, so a line through a node
    /// is as good as any other.
    fn to_the_left(&self, p: Vec2, skip: impl Fn(usize) -> bool) -> Option<Half> {
        let mut hits: Vec<(f64, Half)> = Vec::new();
        let limit = std::cell::Cell::new(f64::INFINITY);
        self.tree().visit(
            |r| (r.lo.y <= p.y) & (r.hi.y >= p.y) & (r.lo.x <= p.x) & (p.x - r.hi.x <= limit.get()),
            |e| {
                if self.loose[e] || skip(e) {
                    return;
                }
                let s = &self.edges[e].seg;
                let old = hits.len();
                if s.is_line() {
                    // The same as below, for the usual case.
                    let (a, b) = (s.a.y > p.y, s.b.y > p.y);
                    if a != b {
                        let k = (p.y - s.a.y) / (s.b.y - s.a.y);
                        let x = s.a.x + (s.b.x - s.a.x) * k;
                        if x < p.x {
                            hits.push((p.x - x, (2 * e) as Half + b as Half));
                        }
                    }
                } else {
                    cross(s, p, true, |d, up| hits.push((d, (2 * e) as Half + up as Half)));
                }
                // The line may only graze a curve, and then the two hits next to
                // each other say nothing.
                let mut k = old;
                while k < hits.len() {
                    let (d, h) = hits[k];
                    match (k + 1..hits.len())
                        .find(|&i| (hits[i].0 - d).abs() <= TOL && hits[i].1 != h)
                    {
                        Some(i) => {
                            hits.swap_remove(i);
                            hits.swap_remove(k);
                        }
                        None => k += 1,
                    }
                }
                // With one crossing the ends say which way it goes. Where a curve ends
                // with a level tangent at the height of the point, its shape does not.
                let (a, b) = (s.a.y > p.y, s.b.y > p.y);
                if hits.len() == old + 1 && a != b {
                    hits[old].1 = (2 * e) as Half + b as Half;
                }
                for h in &hits[old..] {
                    limit.set(limit.get().min(h.0 + 4.0 * TOL));
                }
            },
        );
        let near = hits.iter().map(|h| h.0).fold(f64::INFINITY, f64::min);
        hits.retain(|h| h.0 <= near + 4.0 * TOL);
        if hits.len() < 2 {
            return hits.first().map(|h| h.1);
        }
        // All of them come out of one node, and the last one on the side of the
        // point counts: the one with the smallest angle from the x axis, whether they
        // leave the node upwards or downwards.
        let x = Vec2::new(p.x - near, p.y);
        let at = |h: Half| dist(self.at[self.origin(h) as usize], x) <= 8.0 * TOL;
        // A half with the point on its left runs downwards here.
        let up = hits.iter().all(|y| at(y.1 ^ 1));
        if up || hits.iter().all(|y| at(y.1)) {
            let from = |h: Half| if up { h ^ 1 } else { h };
            let angle = |h: Half| {
                let s = &self.edges[h as usize / 2].seg;
                let t = turn(if h & 1 == 0 { heading(s) } else { backing(s) });
                // Level ones may point a little to the other side.
                match up {
                    true if t > 3.0 => t - 4.0,
                    true => t,
                    false if t < 1.0 => -t,
                    false => 4.0 - t,
                }
            };
            return hits.iter().map(|y| y.1).reduce(|a, b| {
                let (f, g) = (from(a), from(b));
                let gap = angle(g) - angle(f);
                // Nearly in one direction, their order around the node decides.
                let (before, after) = if up { (f, g) } else { (g, f) };
                let first = if gap.abs() < CLOSE && self.clockwise(after) == before {
                    true
                } else if gap.abs() < CLOSE && self.clockwise(before) == after {
                    false
                } else {
                    gap > 0.0
                };
                if first { a } else { b }
            });
        }
        hits.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|h| h.1)
    }

    /// The face that a point lies in, or the piece that it lies on.
    pub fn locate(&self, p: Vec2) -> Spot {
        let mut on: Option<u32> = None;
        let near = Rect { lo: p, hi: p }.grow(TOL);
        self.tree().visit(
            |r| r.overlaps(&near),
            |e| {
                let q = closest(&self.edges[e].seg, p).1;
                if !self.loose[e] && dist(p, q) <= TOL && on.is_none_or(|o| e < o as usize) {
                    on = Some(e as u32);
                }
            },
        );
        if let Some(e) = on {
            return Spot::Edge(e);
        }
        Spot::Face(self.to_the_left(p, |_| false).map_or(0, |h| self.face[h as usize]))
    }

    /// Counts in every face how often each curve goes around it, and says which
    /// faces are chosen, in order.
    ///
    /// `cross` is told that the walk goes over an edge, from the left of a half to
    /// its right, or back. `is` then says whether the face that was reached is
    /// chosen. Every edge is crossed, so most faces are reached in several ways,
    /// and all have to agree.
    pub fn choose<S>(
        &self,
        state: &mut S,
        mut cross: impl FnMut(&mut S, Half),
        is: impl Fn(&S) -> bool,
    ) -> Result<Vec<u32>, SketchError> {
        let mut said: Vec<Option<bool>> = vec![None; self.around.len()];
        said[0] = Some(is(state));
        // The halves around each face, to be crossed one after another.
        let walk = |f: u32| -> Vec<Half> {
            let own = self.around[f as usize];
            let mut all = Vec::new();
            for &l in (own != NONE).then_some(&own).into_iter().chain(&self.within[f as usize]) {
                let start = self.loops[l as usize].0;
                let mut h = start;
                loop {
                    all.push(h);
                    h = self.next[h as usize];
                    if h == start {
                        break;
                    }
                }
            }
            all
        };
        let mut path: Vec<(Vec<Half>, usize, Half)> = vec![(walk(0), 0, NONE)];
        while let Some((all, k, back)) = path.last_mut() {
            let Some(&h) = all.get(*k) else {
                if *back != NONE {
                    let h = *back;
                    cross(state, h);
                }
                path.pop();
                continue;
            };
            *k += 1;
            let f = self.face[h as usize ^ 1];
            cross(state, h);
            let now = is(state);
            match said[f as usize] {
                Some(before) => {
                    cross(state, h ^ 1);
                    if before != now {
                        let e = &self.edges[h as usize / 2];
                        return Err(SketchError::Tangled(
                            e.from[0].curve,
                            self.at[e.ends[0] as usize],
                        ));
                    }
                }
                None => {
                    said[f as usize] = Some(now);
                    path.push((walk(f), 0, h ^ 1));
                }
            }
        }
        Ok((0..said.len() as u32).filter(|&f| said[f as usize] == Some(true)).collect())
    }
}
