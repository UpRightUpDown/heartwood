//! The order around nodes that are joined by very short pieces.
//!
//! A node may be a tolerance away from where its curves meet. The direction of a piece
//! that is only some tolerances long then means nothing. But the pieces that go on from
//! there are long, and their order around the whole group of close nodes can be seen.
//! If the short pieces form a tree, that order settles all others: a short piece parts
//! the long ones into those on its far side and the rest, and in a flat drawing the ones
//! on the far side follow each other. So the short piece leaves where they do.

use super::curve::{backing, heading};
use super::map::{Half, Map, Order, turn};
use super::nodes::{find, unite};
use crate::TOL;
use crate::sweep::profile::dist;
use std::collections::BTreeMap;

/// Pieces up to this length have no direction that can be relied on.
const SHORT: f64 = 8.0 * TOL;

/// Long pieces whose directions differ by less are ordered by where they are. They are
/// at least eight tolerances long and their ends are off by one, so more is certain.
const CLOSE: f64 = 0.4;

impl Map {
    /// Sorts the halves again around nodes with short pieces.
    pub(super) fn sort_short(&mut self) {
        let short = |e: usize| {
            let x = &self.edges[e];
            let [a, b] = x.ends.map(|v| self.at[v as usize]);
            x.ends[0] != x.ends[1] && dist(a, b) <= SHORT && x.seg.length() <= 2.0 * SHORT
        };
        let some: Vec<u32> =
            (0..self.edges.len()).filter(|&e| short(e)).map(|e| e as u32).collect();
        // Two pieces around a node are in order whichever comes first.
        let busy = |v: u32| self.around_node(v).len() > 2;
        if !some.iter().any(|&e| self.edges[e as usize].ends.iter().any(|&v| busy(v))) {
            return;
        }
        let mut up: Vec<u32> = (0..self.at.len() as u32).collect();
        for &e in &some {
            let [a, b] = self.edges[e as usize].ends;
            unite(&mut up, a, b);
        }
        // The nodes of each group and the number of its pieces.
        let mut groups: BTreeMap<u32, (Vec<u32>, usize)> = BTreeMap::new();
        for &e in &some {
            let ends = self.edges[e as usize].ends;
            let g = groups.entry(find(&mut up, ends[0])).or_default();
            g.0.extend(ends);
            g.1 += 1;
        }
        let is_short = |h: Half| some.binary_search(&(h / 2)).is_ok();
        let mut new: Vec<(u32, Vec<Half>)> = Vec::new();
        for (mut nodes, count) in groups.into_values() {
            nodes.sort_unstable();
            nodes.dedup();
            // With a loop of short pieces their own places have to do.
            if nodes.len() != count + 1 || !nodes.iter().any(|&v| busy(v)) {
                continue;
            }
            if let Some(found) = self.legs(&nodes).and_then(|legs| {
                let order = |&v: &u32| Some((v, self.order_of(v, &legs, &is_short)?));
                nodes.iter().map(order).collect::<Option<Vec<_>>>()
            }) {
                new.extend(found);
            }
        }
        for (v, order) in new {
            self.put_around(v, &order);
        }
    }

    /// The long halves that leave a group of nodes, counter-clockwise.
    fn legs(&self, nodes: &[u32]) -> Option<Vec<Half>> {
        let mut fan: Vec<(f64, Half)> = Vec::new();
        for &v in nodes {
            for &h in self.around_node(v) {
                let x = &self.edges[h as usize / 2];
                let inner = x.ends.iter().all(|e| nodes.binary_search(e).is_ok());
                if inner && x.ends[0] != x.ends[1] && x.seg.length() <= 2.0 * SHORT {
                    continue;
                }
                let d = if h & 1 == 0 { heading(&x.seg) } else { backing(&x.seg) };
                fan.push((turn(d), h));
            }
        }
        self.sort_fan(&mut fan, CLOSE, Order::Places).ok()?;
        Some(fan.into_iter().map(|f| f.1).collect())
    }

    /// The order around one node of a group, given that of the long halves around all.
    fn order_of(&self, v: u32, legs: &[Half], short: &dyn Fn(Half) -> bool) -> Option<Vec<Half>> {
        let own = self.around_node(v);
        // The half around `v` that leads to each node of the group.
        let mut way: BTreeMap<u32, Half> = BTreeMap::new();
        for &h in own.iter().filter(|&&h| short(h)) {
            let mut todo = vec![(self.origin(h ^ 1), h)];
            while let Some((w, from)) = todo.pop() {
                way.insert(w, h);
                for &k in self.around_node(w).iter().filter(|&&k| short(k) && k != from ^ 1) {
                    todo.push((self.origin(k ^ 1), k));
                }
            }
        }
        let mut out: Vec<Half> = Vec::with_capacity(own.len());
        for &h in legs {
            let w = self.origin(h);
            let k = if w == v { h } else { *way.get(&w)? };
            if out.last() != Some(&k) {
                out.push(k);
            }
        }
        if out.len() > 1 && out[0] == out[out.len() - 1] {
            out.pop();
        }
        // Those with nothing long behind them bound nothing.
        out.extend(
            own.iter()
                .filter(|&&h| !legs.contains(&h) && !out.contains(&h))
                .copied()
                .collect::<Vec<_>>(),
        );
        (out.len() == own.len()).then_some(out)
    }
}
