//! Removes what a blend leaves without any size.
//!
//! Two rounds can meet exactly in the middle of a face, and a round can end
//! exactly on the far edge of a step. The face between them is then a line, and
//! the edges at its ends are points. This is common in practice, since a full
//! round is drawn as two rounds of half the width. Edges without length are
//! contracted, and where a face without width is left, the two edges on its
//! sides become one.

use super::corner::turn;
use super::splice::{Draft, Job, Part};
use super::{BlendError, IdMap};
use crate::TOL;
use crate::topo::{EdgeId, Fin, VertId};

/// Edges that shrink to a point.
#[derive(Default)]
pub struct Short {
    /// Contact curves, by strip and side.
    pub contacts: Vec<(usize, usize)>,
    /// Edges of the body that are cut back to nothing.
    pub edges: Vec<EdgeId>,
}

impl Draft {
    fn count(&self) -> usize {
        self.loops.iter().map(|l| l.fins().len()).sum()
    }

    /// Rewrites the loops, where `f` returns the new fin or drops it.
    fn map(&mut self, f: impl Fn(Fin) -> Option<Fin>) {
        for l in &mut self.loops {
            if l.fins().iter().any(|&x| f(x) != Some(x)) {
                *l = Part::New(l.fins().iter().filter_map(|&x| f(x)).collect());
            }
        }
        self.loops.retain(|l| !l.fins().is_empty());
        self.gone |= self.loops.is_empty();
    }
}

impl Job<'_> {
    pub fn collapse(&mut self, short: Short) -> Result<(), BlendError> {
        // The edge to name when something does not work out.
        let named = self.strips[short.contacts.first().map_or(0, |c| c.0)].edge;
        let mut drop: Vec<EdgeId> = short.edges;
        let contacts = self.body.edges.capacity() + self.edges.len();
        drop.extend(short.contacts.iter().map(|&(i, side)| self.contact_edge(contacts, i, side)));
        if !drop.is_empty() {
            self.contract(&drop).ok_or_else(|| self.narrow(named))?;
        }
        // Joining two edges can leave the next face without width.
        while let Some((k, keep, lose, gap)) = self.sliver() {
            // A cone that a plane touches along a line can be a little wider
            // than nothing, and then its sides are not one edge. With the same
            // face on both sides, that edge would lead nowhere.
            let around = |x: Fin| {
                let has = |d: &&Draft| d.loops.iter().any(|l| l.fins().contains(&turn(x)));
                self.drafts.iter().find(has).map(|d| d.face)
            };
            let is_slit = around(keep).is_some() && around(keep) == around(lose);
            if self.made(lose.edge).is_none() || gap > TOL || is_slit {
                return Err(self.narrow(named));
            }
            self.drafts[k].gone = true;
            for d in self.drafts.iter_mut().filter(|d| !d.gone) {
                // `keep` and `lose` bound the sliver, so they run against each
                // other: the other use of one is the same way as the other.
                d.map(|x| {
                    let same = x.fwd == lose.fwd;
                    let fwd = if same { !keep.fwd } else { keep.fwd };
                    Some(if x.edge == lose.edge { Fin { edge: keep.edge, fwd } } else { x })
                });
            }
            self.spare_edges.push(lose.edge);
        }
        Ok(())
    }

    /// Contact edges are made last, in the order of the strips. `end` is the
    /// handle after the last one.
    fn contact_edge(&self, end: usize, i: usize, side: usize) -> EdgeId {
        let has = |i: usize, k: usize| self.strips[i].sides[k].curve.is_some() as usize;
        let after: usize = (i + 1..self.strips.len()).map(|j| has(j, 0) + has(j, 1)).sum();
        let after = after + if side == 0 { has(i, 1) } else { 0 };
        EdgeId((end - 1 - after) as u32)
    }

    /// Takes edges without length out of all loops and joins their ends.
    fn contract(&mut self, drop: &[EdgeId]) -> Option<()> {
        let first = self.body.verts.capacity() as u32;
        let mut to: IdMap<VertId> = IdMap::default();
        let find = |to: &IdMap<VertId>, mut v: VertId| {
            while let Some(&w) = to.get(&v.0) {
                v = w;
            }
            v
        };
        for &e in drop {
            let [a, b] = self.ends_of(e).map(|v| find(&to, v));
            if a == b {
                continue;
            }
            // Vertices of the body have lower handles, and they stay.
            let (keep, lose) = if a < b { (a, b) } else { (b, a) };
            if lose.0 < first || keep.is_none() {
                return None;
            }
            to.insert(lose.0, keep);
            self.spare_verts.push(lose);
        }
        for e in &mut self.edges {
            e.v = e.v.map(|v| find(&to, v));
        }
        for t in self.trims.values_mut() {
            t.iter_mut().flatten().for_each(|x| x.1 = find(&to, x.1));
        }
        for &e in drop {
            if self.made(e).is_some() {
                self.spare_edges.push(e);
            } else {
                self.trims.remove(&e.0);
                self.gone.edges.insert(e.0, ());
            }
        }
        for d in self.drafts.iter_mut().filter(|d| !d.gone) {
            d.map(|x| (!drop.contains(&x.edge)).then_some(x));
        }
        Some(())
    }

    /// A face without width: two edges that lie on each other. The first of the
    /// two fins belongs to the edge that stays. Also says how far apart they are.
    fn sliver(&self) -> Option<(usize, Fin, Fin, f64)> {
        self.drafts.iter().enumerate().filter(|(_, d)| !d.gone && d.count() == 2).find_map(
            |(k, d)| {
                let mut fins = d.loops.iter().flat_map(|l| l.fins());
                let (x, y) = (*fins.next()?, *fins.next()?);
                let gap = self.gap(x, y).filter(|g| x.edge != y.edge && *g <= 100.0 * TOL)?;
                let old = self.made(y.edge).is_none();
                Some(if old { (k, y, x, gap) } else { (k, x, y, gap) })
            },
        )
    }

    /// How far apart two edges between the same vertices are.
    fn gap(&self, x: Fin, y: Fin) -> Option<f64> {
        let (vx, vy) = (self.ends_of(x.edge), self.ends_of(y.edge));
        if vx != vy && vx != [vy[1], vy[0]] {
            return None;
        }
        let (x, y) = (self.shape(x.edge), self.shape(y.edge));
        [0.17, 0.5, 0.71].into_iter().try_fold(0.0, |gap: f64, k| {
            let p = x.curve.eval(x.t0 + (x.t1 - x.t0) * k);
            let t = y.curve.project(p, y.t0);
            let within = t >= y.t0 - TOL && t <= y.t1 + TOL || y.curve.period().is_some();
            within.then(|| gap.max(y.curve.eval(t).dist(p)))
        })
    }
}
