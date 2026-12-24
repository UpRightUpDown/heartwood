//! A tree of boxes in the plane, which finds all pairs that overlap.
//!
//! The boxes are sorted along a curve that fills the plane, so that neighbours in
//! the list are neighbours in the plane, and every four in a row share a box. All
//! pairs come from one walk that goes down on both sides at once.

use crate::math::Vec2;
use crate::par;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rect {
    pub lo: Vec2,
    pub hi: Vec2,
}

impl Rect {
    pub const EMPTY: Rect = Rect {
        lo: Vec2 { x: f64::INFINITY, y: f64::INFINITY },
        hi: Vec2 { x: f64::NEG_INFINITY, y: f64::NEG_INFINITY },
    };

    #[inline]
    pub fn overlaps(&self, o: &Rect) -> bool {
        // Without branches, since the answer is hard to foresee.
        (self.lo.x <= o.hi.x)
            & (o.lo.x <= self.hi.x)
            & (self.lo.y <= o.hi.y)
            & (o.lo.y <= self.hi.y)
    }
    #[inline]
    pub fn with(&self, o: &Rect) -> Rect {
        Rect {
            lo: Vec2::new(self.lo.x.min(o.lo.x), self.lo.y.min(o.lo.y)),
            hi: Vec2::new(self.hi.x.max(o.hi.x), self.hi.y.max(o.hi.y)),
        }
    }
    #[inline]
    pub fn add(&mut self, p: Vec2) {
        *self = self.with(&Rect { lo: p, hi: p });
    }
    #[inline]
    pub fn grow(&self, d: f64) -> Rect {
        let d = Vec2::new(d, d);
        Rect { lo: self.lo - d, hi: self.hi + d }
    }
}

/// Children of a node.
const WIDE: usize = 4;

pub(super) struct Tree {
    /// The boxes in order, and then the boxes around every four of a level, up to
    /// one box around all.
    boxes: Vec<Rect>,
    /// Where each level starts. The last entry is the end.
    levels: Vec<usize>,
    items: Vec<u32>,
}

/// Spreads the lower 16 bits to every second place.
#[inline]
fn spread(x: u32) -> u32 {
    let x = (x | x << 8) & 0x00ff_00ff;
    let x = (x | x << 4) & 0x0f0f_0f0f;
    let x = (x | x << 2) & 0x3333_3333;
    (x | x << 1) & 0x5555_5555
}

impl Tree {
    pub fn new(rects: &[Rect]) -> Tree {
        let n = rects.len();
        // Where the middles of the boxes are, twice over.
        let mut all = Rect::EMPTY;
        for r in rects {
            all.add(r.lo + r.hi);
        }
        let size = (all.hi.x - all.lo.x).max(all.hi.y - all.lo.y).max(1e-300);
        let scale = 65535.0 / size;
        let mut order: Vec<u64> = rects
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let p = (r.lo + r.hi - all.lo) * scale;
                ((spread(p.x as u32) | spread(p.y as u32) << 1) as u64) << 32 | i as u64
            })
            .collect();
        order.sort_unstable();
        let items: Vec<u32> = order.iter().map(|&k| k as u32).collect();
        let mut boxes: Vec<Rect> = Vec::with_capacity(n + n / 2 + 8);
        boxes.extend(items.iter().map(|&i| rects[i as usize]));
        let mut levels = vec![0, n];
        while levels[levels.len() - 1] - levels[levels.len() - 2] > 1 {
            let (from, to) = (levels[levels.len() - 2], levels[levels.len() - 1]);
            for k in (from..to).step_by(WIDE) {
                let some = &boxes[k..(k + WIDE).min(to)];
                let around = some[1..].iter().fold(some[0], |a, b| a.with(b));
                boxes.push(around);
            }
            levels.push(boxes.len());
        }
        Tree { boxes, levels, items }
    }

    #[inline]
    fn children(&self, level: usize, k: usize) -> std::ops::Range<usize> {
        let count = self.levels[level] - self.levels[level - 1];
        k * WIDE..(k * WIDE + WIDE).min(count)
    }
    #[inline]
    fn rect(&self, level: usize, k: usize) -> &Rect {
        &self.boxes[self.levels[level] + k]
    }

    /// Calls `f` with every pair of items whose boxes overlap, the smaller number
    /// first, and collects what it pushes. The order does not depend on threads.
    /// `ns` is the usual time for one pair in nanoseconds.
    pub fn pairs<R: Send>(&self, ns: usize, f: impl Fn(u32, u32, &mut Vec<R>) + Sync) -> Vec<R> {
        let top = self.levels.len() - 2;
        if top == 0 {
            return Vec::new();
        }
        // The work for one thread: a node with itself or with another one.
        let split = top.min(3).max(top.saturating_sub(3));
        let mut jobs: Vec<(u32, u32)> = Vec::new();
        self.within(top, 0, split, &mut |i, j| jobs.push((i as u32, j as u32)));
        let per = 4usize.pow(split as u32) * (ns + 10);
        par::gather(&jobs, per, |&(i, j), out| {
            let mut hit = |a: usize, b: usize| {
                let (a, b) = (self.items[a], self.items[b]);
                f(a.min(b), a.max(b), out)
            };
            if i == j {
                self.within(split, i as usize, 0, &mut hit);
            } else {
                self.between(split, i as usize, j as usize, 0, &mut hit);
            }
        })
    }

    /// Pairs of nodes on the level `to` within one node, each with itself as well
    /// unless they are items.
    fn within(&self, level: usize, k: usize, to: usize, f: &mut impl FnMut(usize, usize)) {
        if level == to {
            if to > 0 {
                f(k, k);
            }
            return;
        }
        let kids = self.children(level, k);
        for a in kids.clone() {
            self.within(level - 1, a, to, f);
            for b in a + 1..kids.end {
                if self.rect(level - 1, a).overlaps(self.rect(level - 1, b)) {
                    self.between(level - 1, a, b, to, f);
                }
            }
        }
    }

    fn between(
        &self,
        level: usize,
        i: usize,
        j: usize,
        to: usize,
        f: &mut impl FnMut(usize, usize),
    ) {
        if level == to {
            return f(i, j);
        }
        let (ri, rj) = (*self.rect(level, i), *self.rect(level, j));
        for a in self.children(level, i) {
            let ra = self.rect(level - 1, a);
            if !ra.overlaps(&rj) {
                continue;
            }
            for b in self.children(level, j) {
                let rb = self.rect(level - 1, b);
                if rb.overlaps(&ri) && ra.overlaps(rb) {
                    self.between(level - 1, a, b, to, f);
                }
            }
        }
    }

    /// Visits the items in boxes that pass the test.
    pub fn visit(&self, mut hit: impl FnMut(&Rect) -> bool, mut f: impl FnMut(usize)) {
        let top = self.levels.len() - 2;
        if self.items.is_empty() {
            return;
        }
        let mut todo = vec![(top, 0usize)];
        while let Some((level, k)) = todo.pop() {
            if !hit(self.rect(level, k)) {
                continue;
            }
            if level == 0 {
                f(self.items[k] as usize);
            } else {
                todo.extend(self.children(level, k).map(|c| (level - 1, c)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;

    #[test]
    fn finds_the_same_pairs_as_a_double_loop() {
        let mut rng = Rng::new(5);
        for n in [0, 1, 2, 3, 4, 5, 17, 64, 65, 700] {
            let rects: Vec<Rect> = (0..n)
                .map(|_| {
                    let lo = Vec2::new(rng.unit() * 10.0, rng.unit() * 10.0);
                    Rect { lo, hi: lo + Vec2::new(rng.unit(), rng.unit()) }
                })
                .collect();
            let tree = Tree::new(&rects);
            let mut found = tree.pairs(10, |i, j, out| out.push((i, j)));
            found.sort_unstable();
            let mut all = Vec::new();
            for i in 0..n {
                for j in i + 1..n {
                    if rects[i].overlaps(&rects[j]) {
                        all.push((i as u32, j as u32));
                    }
                }
            }
            assert_eq!(found, all);
            let probe = Rect { lo: Vec2::new(3.0, 3.0), hi: Vec2::new(5.0, 4.0) };
            let mut seen = Vec::new();
            tree.visit(|r| r.overlaps(&probe), |i| seen.push(i));
            seen.sort_unstable();
            let all: Vec<usize> = (0..n).filter(|&i| rects[i].overlaps(&probe)).collect();
            assert_eq!(seen, all);
        }
    }
}
