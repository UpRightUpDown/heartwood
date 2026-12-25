//! Many solids at once.

use super::decide::between;
use super::smooth::SAME;
use super::{Clash, Distance, RelateError, check};
use crate::TOL;
use crate::bvh::Tree;
use crate::math::{Aabb, Point, sq};
use crate::par::gather;
use crate::placed::Placed;
use crate::query::{Entity, Side, closest_point, contains};
use crate::topo::Body;
use std::borrow::Cow;
use std::cell::Cell;

/// Solids that are asked about together, like the parts of a machine.
///
/// Their boxes are put into a tree once. After that a question looks only at the few
/// solids that can matter to it.
pub struct Group<'a> {
    solids: Solids<'a>,
    boxes: Vec<Aabb>,
    tree: Tree,
}

enum Solids<'a> {
    Bodies(Cow<'a, [Body]>),
    Copies(Cow<'a, [Placed]>),
}

/// Two solids of a [`Group`] that clash or come close, `a` before `b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Close {
    pub a: usize,
    pub b: usize,
    pub distance: Distance,
}

/// What [`Group::clashes`] finds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clashes {
    /// In the order of `a` and then `b`.
    pub pairs: Vec<Close>,
    /// Pairs for which there is no answer. These are very rare, and one of them does
    /// not keep the others from being found.
    pub unclear: Vec<(usize, usize, RelateError)>,
}

/// The solid of a [`Group`] that is closest to a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nearest {
    pub body: usize,
    /// Zero for a point in the solid.
    pub dist: f64,
    /// The closest point of the solid.
    pub p: Point,
    /// What that point is on, or `None` when it is inside.
    pub on: Option<Entity>,
}

impl<'a> Group<'a> {
    /// Bodies without faces are left out of all answers. The group borrows a slice,
    /// or keeps a vector.
    pub fn new(bodies: impl Into<Cow<'a, [Body]>>) -> Result<Group<'a>, RelateError> {
        let bodies = bodies.into();
        let mut items = Vec::with_capacity(bodies.len());
        for (i, b) in bodies.iter().enumerate().filter(|b| !b.1.is_empty()) {
            check(b)?;
            items.push((b.bbox(), i as u32));
        }
        let boxes = bodies.iter().map(|b| b.bbox()).collect();
        Ok(Group { solids: Solids::Bodies(bodies), boxes, tree: Tree::new(&items) })
    }

    /// The same for copies. Only those that come close to something get a body of their
    /// own.
    pub fn of_copies(copies: impl Into<Cow<'a, [Placed]>>) -> Result<Group<'a>, RelateError> {
        let copies = copies.into();
        let boxes: Vec<Aabb> = copies.iter().map(|c| c.around()).collect();
        let mut items = Vec::with_capacity(copies.len());
        for (i, b) in boxes.iter().enumerate().filter(|b| !b.1.is_empty()) {
            // The box of the body itself can be smaller.
            if !(b.max_abs() <= crate::REACH) {
                check(copies[i].body())?;
            }
            items.push((*b, i as u32));
        }
        Ok(Group { solids: Solids::Copies(copies), boxes, tree: Tree::new(&items) })
    }

    /// The solid with this number, in the order in which they were given.
    pub fn body(&self, i: usize) -> &Body {
        match &self.solids {
            Solids::Bodies(b) => &b[i],
            Solids::Copies(c) => c[i].body(),
        }
    }

    /// All pairs of solids that touch, overlap, or are less than `clearance` apart,
    /// with their distances. The number of threads makes no difference.
    pub fn clashes(&self, clearance: f64) -> Result<Clashes, RelateError> {
        if !(clearance >= 0.0 && clearance.is_finite()) {
            return Err(RelateError::BadNumber);
        }
        let most = sq(clearance.max(1.0001 * TOL));
        let limit = Cell::new(most);
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        for (i, b) in self.boxes.iter().enumerate().filter(|b| !b.1.is_empty()) {
            self.tree.near_box(b, &limit, |j| {
                if j > i as u32 && b.gap2(&self.boxes[j as usize]) <= most {
                    pairs.push((i as u32, j));
                }
            });
        }
        pairs.sort_unstable();
        let found = gather(&pairs, 10_000, |&(i, j), out| {
            let (a, b) = (i as usize, j as usize);
            match between(self.body(a), self.body(b), &Cell::new(most)) {
                Ok(Some(d)) if d.clash == Clash::Apart && d.dist >= clearance => {}
                Ok(Some(distance)) => out.push(Ok(Close { a, b, distance })),
                Ok(None) => {}
                Err(e) => out.push(Err((a, b, e))),
            }
        });
        let mut out = Clashes::default();
        for x in found {
            match x {
                Ok(x) => out.pairs.push(x),
                Err(x) => out.unclear.push(x),
            }
        }
        Ok(out)
    }

    /// The solid closest to another one, which need not be in the group, and the
    /// distance to it: the first point is on the solid of the group. The first of
    /// several that are equally close, up to 1e-9. `None` for a group without solids.
    pub fn nearest(&self, b: &Body) -> Result<Option<(usize, Distance)>, RelateError> {
        check(b)?;
        let bb = b.bbox();
        let limit = Cell::new(f64::INFINITY);
        let mut order: Vec<(f64, usize)> = Vec::new();
        self.tree
            .near_box(&bb, &limit, |i| order.push((self.boxes[i as usize].gap2(&bb), i as usize)));
        order.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        let mut first = First::new();
        for (gap, i) in order {
            if gap > sq(first.least + SAME) {
                break;
            }
            let most = sq(first.most(i));
            if gap > most || most == 0.0 {
                continue;
            }
            if let Some(d) = between(self.body(i), b, &Cell::new(most))? {
                first.take(i, d.dist, d);
            }
        }
        Ok(first.best)
    }

    /// The solid closest to a point. The first of several that are equally close, up to
    /// 1e-9. `None` for a group without solids. A point more than about 1e19 away is
    /// refused.
    pub fn nearest_to_point(&self, p: Point) -> Result<Option<Nearest>, RelateError> {
        if !p.is_finite() {
            return Err(RelateError::BadNumber);
        }
        let limit = Cell::new(f64::INFINITY);
        let mut first = First::new();
        self.tree.near(p, &limit, |i| {
            if self.boxes[i as usize].dist2(p) > limit.get() {
                return;
            }
            let body = self.body(i as usize);
            let new = if contains(body, p, 0.0) == Side::In {
                Nearest { body: i as usize, dist: 0.0, p, on: None }
            } else {
                let Some(c) = closest_point(body, p) else { return };
                Nearest { body: i as usize, dist: c.dist, p: c.p, on: Some(c.on) }
            };
            first.take(new.body, new.dist, new);
            limit.set(sq(first.least + SAME));
        });
        // The tree has 32 bits for the square of a distance. Farther away than they reach
        // it finds nothing.
        if first.best.is_none() && self.tree.len() > 0 {
            return Err(RelateError::BadNumber);
        }
        Ok(first.best.map(|b| b.1))
    }
}

/// The first of the closest solids, whatever the order they are looked at. Distances that
/// differ by less than `SAME` are equal, since rounding can make as much of a difference.
struct First<T> {
    best: Option<(usize, T)>,
    least: f64,
}

impl<T> First<T> {
    fn new() -> First<T> {
        First { best: None, least: f64::INFINITY }
    }

    /// Whether a solid comes before the best one, so it only has to be as close.
    fn earlier(&self, i: usize) -> bool {
        self.best.as_ref().is_none_or(|b| i < b.0)
    }

    /// The distance up to which a solid matters.
    fn most(&self, i: usize) -> f64 {
        if self.earlier(i) { self.least + SAME } else { self.least }
    }

    fn take(&mut self, i: usize, dist: f64, x: T) {
        let slack = if self.earlier(i) { SAME } else { -SAME };
        if dist <= self.least + slack {
            self.best = Some((i, x));
        }
        self.least = self.least.min(dist);
    }
}
