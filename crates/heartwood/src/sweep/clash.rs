//! Whether free-form segments come too close to each other or to themselves.
//!
//! Both are cut into ever smaller pieces until bounds decide for each pair of
//! pieces. A pair is clear when its hulls are apart. Next to a corner that two
//! segments share they are not, and there the directions decide: the segments
//! leave the corner to different sides of a line, or side by side with a gap that
//! keeps growing wherever it is small. So an answer "clear" is a proof. When there are
//! too many pairs, the search is given up and says so.

use super::profile::{EXACT, dist};
use super::spline::{Fan, Net, halves, place};
use crate::TOL;
use crate::math::Vec2;
use crate::math::vec::vec2;
use smallvec::SmallVec;
use std::f64::consts::PI;

/// Directions within a fan of this width all go forward along its middle, and
/// fast enough that a long way does not end near its start.
const NARROW: f64 = 2.0;

/// Pieces of this size are not cut any further.
const SMALL: f64 = 1e-2 * TOL;

/// Pairs that may be looked at for two segments. Clear ones take a few hundred.
const PAIRS: usize = 100_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Clash {
    /// The curve turns back on the spot.
    Cusp,
    Contact,
    /// There were too many pairs to look at.
    GaveUp,
}

/// An end of the first segment that is at the same place as an end of the second
/// one. An end is 0 for the start and 1 for the end.
#[derive(Clone, Copy, Debug)]
pub(super) struct Joint {
    pub at: Vec2,
    pub ends: [usize; 2],
    /// Within this distance from the corner rounding decides about crossings,
    /// and nothing there counts.
    pub room: f64,
}

struct Piece {
    /// Empty for a chain of pieces.
    net: Net,
    lo: Vec2,
    hi: Vec2,
    fan: Fan,
    /// How far the piece strays from its chord.
    off: f64,
    halves: Option<[u32; 2]>,
}

/// Pieces of all the segments looked at, kept for the next pair.
#[derive(Default)]
pub(super) struct Pieces(Vec<Piece>);

/// Two pieces, with the ends of the segments that they hold.
#[derive(Clone, Copy)]
struct Pair {
    p: [u32; 2],
    ends: [[bool; 2]; 2],
    /// The corner that both leave in directions of one narrow fan.
    beside: Option<u8>,
}

impl Pieces {
    /// Adds a chain of pieces. Gives its handle.
    pub fn add(&mut self, nets: &[Net]) -> u32 {
        if let [net] = nets {
            return self.leaf(net.clone());
        }
        let (l, r) = nets.split_at(nets.len() / 2);
        let two = [self.add(l), self.add(r)];
        let [a, b] = two.map(|i| &self.0[i as usize]);
        self.0.push(Piece {
            net: Net::new(),
            lo: vec2(a.lo.x.min(b.lo.x), a.lo.y.min(b.lo.y)),
            hi: vec2(a.hi.x.max(b.hi.x), a.hi.y.max(b.hi.y)),
            fan: a.fan.with(&b.fan),
            off: f64::INFINITY,
            halves: Some(two),
        });
        self.0.len() as u32 - 1
    }

    fn leaf(&mut self, net: Net) -> u32 {
        let (mut lo, mut hi) =
            (vec2(f64::INFINITY, f64::INFINITY), vec2(f64::NEG_INFINITY, f64::NEG_INFINITY));
        let chord = [place(&net[0]), place(&net[net.len() - 1])];
        let mut off = 0.0f64;
        for h in &net {
            let p = place(h);
            lo = vec2(lo.x.min(p.x), lo.y.min(p.y));
            hi = vec2(hi.x.max(p.x), hi.y.max(p.y));
            off = off.max(to_chord(p, chord));
        }
        let fan = Fan::of(&net);
        self.0.push(Piece { net, lo, hi, fan, off, halves: None });
        self.0.len() as u32 - 1
    }

    fn halves(&mut self, i: u32) -> [u32; 2] {
        if let Some(two) = self.0[i as usize].halves {
            return two;
        }
        let two = halves(&self.0[i as usize].net).map(|n| self.leaf(n));
        self.0[i as usize].halves = Some(two);
        two
    }

    fn size(&self, i: u32) -> f64 {
        let p = &self.0[i as usize];
        (p.hi - p.lo).norm()
    }

    /// Whether a segment that is smooth all along runs into itself. The two
    /// ends of a closed one meet smoothly.
    pub fn folds(&mut self, whole: u32, closed: Option<Vec2>) -> Option<Clash> {
        let mut todo: SmallVec<[(u32, bool); 32]> = smallvec::smallvec![(whole, true)];
        while let Some((i, all)) = todo.pop() {
            if self.0[i as usize].fan.width() <= NARROW && !(all && closed.is_some()) {
                continue;
            }
            if self.size(i) <= SMALL {
                return Some(Clash::Cusp);
            }
            let [l, r] = self.halves(i);
            if self.towards(l).dot(self.away(r)) <= 0.0 {
                // It has no direction there, or two.
                return Some(Clash::Cusp);
            }
            let at = self.end(l);
            let mut joints: SmallVec<[Joint; 2]> =
                smallvec::smallvec![Joint { at, ends: [1, 0], room: 2.0 * TOL }];
            if all && let Some(at) = closed {
                joints.push(Joint { at, ends: [0, 1], room: 2.0 * TOL });
            }
            if let Some(clash) = self.meet(l, r, &joints) {
                // Around a cusp no piece is small enough for its two halves to
                // go on in one direction.
                return Some(if self.turns_back(i) { Clash::Cusp } else { clash });
            }
            todo.push((l, false));
            todo.push((r, false));
        }
        None
    }

    /// Whether the curve has a cusp, found by following the piece in which the
    /// direction changes most.
    fn turns_back(&mut self, i: u32) -> bool {
        let mut i = i;
        while self.size(i) > SMALL {
            let [l, r] = self.halves(i);
            let wide = |i: u32| self.0[i as usize].fan.width();
            let across = self.0[l as usize].fan.with(&self.0[r as usize].fan).width();
            if across <= NARROW {
                return false;
            }
            if wide(l).max(wide(r)) <= NARROW {
                // The change is right at the joint, or spread over both.
                let (a, b) = (self.towards(l), self.away(r));
                return a.dot(b) < 0.0;
            }
            i = if wide(l) >= wide(r) { l } else { r };
        }
        true
    }

    fn end(&self, i: u32) -> Vec2 {
        let p = &self.0[i as usize];
        match p.halves {
            Some([_, r]) if p.net.is_empty() => self.end(r),
            _ => place(&p.net[p.net.len() - 1]),
        }
    }

    /// Direction in which a piece arrives at its end.
    fn towards(&self, i: u32) -> Vec2 {
        let p = &self.0[i as usize];
        match p.halves {
            Some([_, r]) if p.net.is_empty() => self.towards(r),
            _ => place(&p.net[p.net.len() - 1]) - place(&p.net[p.net.len() - 2]),
        }
    }

    /// Direction in which a piece leaves its start.
    fn away(&self, i: u32) -> Vec2 {
        let p = &self.0[i as usize];
        match p.halves {
            Some([l, _]) if p.net.is_empty() => self.away(l),
            _ => place(&p.net[1]) - place(&p.net[0]),
        }
    }

    /// Whether two chains of pieces come within `TOL` of each other, other than
    /// where they part at a corner that they share.
    pub fn meet(&mut self, p: u32, q: u32, joints: &[Joint]) -> Option<Clash> {
        // On which side of the first segment the second one leaves a corner,
        // once a pair of pieces has shown it.
        let mut side = [0i8; 2];
        let all = [[true; 2]; 2];
        let mut todo: SmallVec<[Pair; 64]> =
            smallvec::smallvec![Pair { p: [p, q], ends: all, beside: None }];
        let mut looks = 0;
        while let Some(mut x) = todo.pop() {
            looks += 1;
            if looks > PAIRS {
                return Some(Clash::GaveUp);
            }
            let [a, b] = x.p.map(|i| &self.0[i as usize]);
            if gap(a, b) > TOL {
                continue;
            }
            let chords = (a.off + b.off < f64::INFINITY).then(|| {
                let ends = |p: &Piece| [place(&p.net[0]), place(&p.net[p.net.len() - 1])];
                between(ends(a), ends(b))
            });
            if chords.is_some_and(|d| d - a.off - b.off > TOL) {
                continue;
            }
            // Directions seen from a corner outwards.
            let leaving = |j: &Joint| {
                let turned = |f: &Fan, end: usize| if end == 1 { f.turned(PI) } else { *f };
                (turned(&a.fan, j.ends[0]), turned(&b.fan, j.ends[1]))
            };
            let mut parts = false;
            let holds = |j: &Joint| x.ends[0][j.ends[0]] && x.ends[1][j.ends[1]];
            let several = joints.iter().filter(|j| holds(j)).count() > 1;
            for (k, j) in joints.iter().enumerate().filter(|(_, j)| holds(j)) {
                let (f, g) = leaving(j);
                // Both go forward along one line, but in opposite directions.
                parts |= f.with(&g.turned(PI)).width() <= NARROW;
                if x.beside.is_none() && !several && f.with(&g).width() <= NARROW {
                    x.beside = Some(k as u8);
                }
            }
            if parts {
                continue;
            }
            let near = |j: &Joint| [a, b].iter().all(|p| reach(p, j.at) <= j.room);
            if joints.iter().any(near) {
                continue;
            }
            if let Some(k) = x.beside {
                let (f, g) = leaving(&joints[k as usize]);
                let g = g.near(&f);
                let now = if g.lo > f.hi {
                    1
                } else if g.hi < f.lo {
                    -1
                } else {
                    0
                };
                // The gap between them grows, as it does from the corner on.
                let known = &mut side[k as usize];
                if now != 0 && *known != -now {
                    *known = now;
                    continue;
                }
            } else if chords.is_some_and(|d| d + a.off + b.off <= TOL)
                && !joints.iter().any(|j| [a, b].iter().any(|p| reach(p, j.at) <= 4.0 * j.room))
            {
                return Some(Clash::Contact);
            }
            let (m, n) = (self.size(x.p[0]), self.size(x.p[1]));
            if m.max(n) <= SMALL {
                return Some(Clash::Contact);
            }
            let k = (n > m) as usize;
            let two = self.halves(x.p[k]);
            // What is at the corner comes first, since it shows which side the
            // segments leave to.
            let first = joints.iter().find(|j| x.ends[k][j.ends[k]]).map_or(0, |j| j.ends[k]);
            for i in [1 - first, first] {
                let mut y = x;
                y.p[k] = two[i];
                y.ends[k][1 - i] = false;
                todo.push(y);
            }
        }
        None
    }
}

/// Room around a corner that two segments leave at an angle of `turn`, with
/// these curvatures added up. Curves that leave it in one direction are closer
/// to each other than rounding for a while.
pub(super) fn room(turn: f64, bend: f64) -> f64 {
    let blur =
        if turn < 1e-3 { (8.0 * EXACT / bend.max(1e-300)).sqrt().min(1e3 * TOL) } else { 0.0 };
    blur.max(2.0 * TOL)
}

/// Distance between the boxes of two pieces.
fn gap(a: &Piece, b: &Piece) -> f64 {
    let x = (a.lo.x - b.hi.x).max(b.lo.x - a.hi.x).max(0.0);
    let y = (a.lo.y - b.hi.y).max(b.lo.y - a.hi.y).max(0.0);
    vec2(x, y).norm()
}

/// Largest distance of a point of the box from `v`.
fn reach(p: &Piece, v: Vec2) -> f64 {
    let far = |lo: f64, hi: f64, v: f64| (v - lo).abs().max((hi - v).abs());
    vec2(far(p.lo.x, p.hi.x, v.x), far(p.lo.y, p.hi.y, v.y)).norm()
}

fn to_chord(p: Vec2, [a, b]: [Vec2; 2]) -> f64 {
    let d = b - a;
    let l2 = d.dot(d);
    let k = if l2 > 0.0 { ((p - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, a + d * k)
}

/// Distance between two chords.
fn between(p: [Vec2; 2], q: [Vec2; 2]) -> f64 {
    let (d, e) = (p[1] - p[0], q[1] - q[0]);
    let (h0, h1) = (e.cross(p[0] - q[0]), e.cross(p[1] - q[0]));
    let (k0, k1) = (d.cross(q[0] - p[0]), d.cross(q[1] - p[0]));
    if h0 * h1 < 0.0 && k0 * k1 < 0.0 {
        return 0.0;
    }
    to_chord(p[0], q).min(to_chord(p[1], q)).min(to_chord(q[0], p)).min(to_chord(q[1], p))
}
