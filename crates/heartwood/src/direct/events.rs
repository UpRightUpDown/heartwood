//! Follows an edit from the old surfaces to the new ones, past every point
//! where an edge or a face disappears.
//!
//! Most edits have no such point, and then the end is all that is looked at.
//! Otherwise the edges that cannot be placed at the end are followed back to
//! where they stop being sound. The first such place is dealt with, with
//! everything that happens there at once, and the rest is placed again.

use super::heal::Wound;
use super::solve::{Flaw, NEAR, SHORT};
use super::web::{NONE, Web};
use super::{DirectError, Result};
use crate::geom::{Curve, Surface};
use crate::topo::EdgeGeom;
use smallvec::SmallVec;
use std::sync::Arc;

/// An edit with more separate events than this is given up.
const ROUNDS: usize = 200;

impl Web<'_> {
    /// Places everything at the end of the edit.
    pub fn settle(&mut self) -> Result<()> {
        // A ball or a ring without edges is the one kind of face that can shrink
        // away without anyone noticing.
        for f in 0..self.faces.len() {
            if self.faces[f].old.loops.is_empty() && self.surf(f as u32, 1.0).is_none() {
                self.faces[f].live = false;
            }
        }
        let mut now = 0.0;
        for _ in 0..ROUNDS {
            let bad = self.solve();
            let folded = if bad.is_empty() { self.folded() } else { Vec::new() };
            if bad.is_empty() && folded.is_empty() {
                return Ok(());
            }
            let mut times = Vec::with_capacity(bad.len() + folded.len());
            for &(e, _) in &bad {
                let old = self.edges[e as usize].fail;
                let t = old.unwrap_or_else(|| self.last_good(now, |w, s| {
                    w.whole_edge_at(e, s).is_ok()
                }));
                self.edges[e as usize].fail = Some(t);
                times.push(t);
            }
            for &(f, h, k) in &folded {
                times.push(self.last_good(now, |w, s| !w.is_folded(f, h, k, s)));
            }
            let first = times.iter().fold(1.0, |a: f64, t| a.min(t.1));
            // Edges that vanish together stop being sound at slightly different
            // places, because they are given up a little before the end.
            let reach = self.faces.iter().map(|f| f.change.reach(1.0)).fold(0.0, f64::max);
            let slack = (4.0 * SHORT / reach.max(1e-3)).max(1e-9);
            let last = times.iter().map(|t| t.1).filter(|&t| t <= first + slack).fold(first, f64::max);
            let next = times.iter().map(|t| t.1).filter(|&t| t > last).fold(1.0, f64::min);
            let lo = times.iter().map(|t| t.0).fold(1.0, f64::min).max(now);
            let s = if last >= 1.0 - slack { 1.0 } else { last + (0.01 * (1.0 - last)).min(0.5 * (next - last)) };
            let mut now_edges = Vec::new();
            let mut now_faces = Vec::new();
            for (i, t) in times.iter().enumerate() {
                if t.1 > last {
                    continue;
                }
                match bad.get(i) {
                    Some(b) => now_edges.push(*b),
                    None => now_faces.push(folded[i - bad.len()].0),
                }
            }
            self.event(&now_edges, &now_faces, lo, s)?;
            now = s;
        }
        Err(DirectError::BadInput)
    }

    /// The last place from `now` where something is sound and the first where
    /// it is not, given that it is not at the end.
    fn last_good(&self, now: f64, good: impl Fn(&Self, f64) -> bool) -> (f64, f64) {
        let (mut a, mut b) = (now, 1.0);
        for _ in 0..44 {
            let m = 0.5 * (a + b);
            if good(self, m) {
                a = m;
            } else {
                b = m;
            }
            if b - a < 1e-12 {
                break;
            }
        }
        (a, b)
    }

    /// Faces between two rings that have passed each other at the end.
    fn folded(&mut self) -> Vec<(u32, u32, u32)> {
        for f in 0..self.faces.len() as u32 {
            let p = &self.faces[f as usize];
            if p.live && p.old.loops.len() == 2 && p.old.loops.iter().all(|l| l.len() == 1) {
                self.load_loops(f);
            }
        }
        let mut rings = vec![(0, [NONE; 2]); self.faces.len()];
        for h in 0..self.half.len() as u32 {
            if self.is_live(h) {
                let (n, r) = &mut rings[self.left(h) as usize];
                if *n < 2 && self.next(h) == h {
                    r[*n] = h;
                }
                *n += 1;
            }
        }
        let mut out = Vec::new();
        for (f, (n, [h, k])) in rings.into_iter().enumerate() {
            let f = f as u32;
            if n == 2
                && h != NONE
                && k != NONE
                && (self.edges[(h / 2) as usize].dirty || self.edges[(k / 2) as usize].dirty)
                && !self.has_more(f)
                && self.is_folded(f, h, k, 1.0)
            {
                out.push((f, h, k));
            }
        }
        out
    }

    /// Whether the two rings around a band are the wrong way round.
    fn is_folded(&self, f: u32, h: u32, k: u32, s: f64) -> bool {
        let Some(surf) = self.surf(f, s) else { return true };
        let [Some(g), Some(q)] = [h, k].map(|h| self.geom_at(h / 2, s)) else { return true };
        let sense = self.faces[f as usize].sense;
        let fr = surf.frame();
        // Height of the ring on the axis, and whether the face is above it.
        let level = |g: &EdgeGeom, h: u32| match &g.curve {
            Curve::Circle { f, .. }
                if f.z.cross(fr.z).norm2() < 1e-20
                    && (f.o - fr.o).reject(fr.z).norm2() < 1e-14 =>
            {
                let up = (f.z.dot(fr.z) > 0.0) == (h & 1 == 1);
                Some(((f.o - fr.o).dot(fr.z), up == sense))
            }
            _ => None,
        };
        match &*surf {
            Surface::Cylinder { .. } | Surface::Cone { .. } => {
                if let (Some(a), Some(b)) = (level(&g, h), level(&q, k)) {
                    let gap = if a.1 { b.0 - a.0 } else { a.0 - b.0 };
                    return a.1 == b.1 || gap < SHORT;
                }
            }
            Surface::Plane(p) => {
                if let (Curve::Circle { f: a, r }, Curve::Circle { f: b, r: q }) =
                    (&g.curve, &q.curve)
                {
                    let ccw = |f: &crate::math::Frame, h: u32| {
                        ((f.z.dot(p.z) > 0.0) == (h & 1 == 1)) == sense
                    };
                    let (x, y) = (ccw(a, h), ccw(b, k));
                    let gap = if x { r - q } else { q - r };
                    return x == y || a.o.dist(b.o) > gap - SHORT;
                }
            }
            Surface::Torus { .. } => return false,
            _ => {}
        }
        !super::verify::one_region(&surf, sense, &[vec![(g, h & 1 == 1)], vec![(q, k & 1 == 1)]])
    }

    /// Deals with everything that disappears between `lo` and `s`.
    fn event(
        &mut self,
        bad: &[(u32, Flaw)],
        folded: &[u32],
        lo: f64,
        s: f64,
    ) -> Result<()> {
        let before = self.count();
        let mut w = Wound::default();
        w.faces.extend(folded);
        let mut faces: Vec<u32> = folded.to_vec();
        for &(e, _) in bad {
            faces.extend([self.left(2 * e), self.left(2 * e + 1)]);
        }
        let sides = self.sides(&faces);
        for (_, hs) in &sides {
            for &h in hs {
                self.edges[(h / 2) as usize].seen = self.geom_at(h / 2, lo);
            }
        }
        // Edges that have no length left.
        let mut zero: Vec<u32> = Vec::new();
        for &(e, _) in bad {
            let link = &self.edges[e as usize];
            let Some(g) = &link.seen else { continue };
            let len = g.length_hint();
            if len < NEAR && len < 0.1 * link.base.length_hint() {
                zero.push(e);
            }
        }
        let is_zero = |h: u32| zero.contains(&(h / 2));
        // Bands and strips that have no width left.
        let mut risers: Vec<u32> = Vec::new();
        for (f, hs) in &sides {
            let long: SmallVec<[u32; 4]> = hs.iter().copied().filter(|&h| !is_zero(h)).collect();
            if self.has_more(*f) {
                continue;
            }
            let ends_at_point = long.is_empty() && !hs.is_empty();
            if ends_at_point && Self::closes(&self.faces[*f as usize].old.surface) {
                self.faces[*f as usize].whole = !self.is_small(*f, hs, lo);
            }
            if let [h, k] = long[..]
                && h != k ^ 1
                && let [Some(a), Some(b)] = [h, k].map(|h| self.edges[(h / 2) as usize].seen.clone())
                && super::heal::close_by(&a, &b)
            {
                self.open_face(*f);
                let (g, q) = (self.left(h ^ 1), self.left(k ^ 1));
                let same = |s: f64, tol: f64| self.stacked(g, q, &a.bbox, s, tol) == Some(true);
                if g != q && self.surf(*f, s).is_some() && same(lo, NEAR) && !same(s, crate::TOL) {
                    risers.push(*f);
                }
            } else if folded.contains(f) {
                return Err(DirectError::Torn(self.faces[*f as usize].id));
            }
        }
        let kept = self.turn_over(&mut w, &risers, &zero, lo, s);
        for &e in zero.iter().filter(|e| !kept.contains(e)) {
            if self.edges[e as usize].live {
                self.contract(&mut w, e, lo);
            }
        }
        for &(e, _) in bad {
            if !self.edges[e as usize].live || zero.contains(&e) {
                continue;
            }
            let [f, g] = [2 * e, 2 * e + 1].map(|h| self.left(h));
            w.faces.extend([f, g]);
            if s == 1.0 && f != g && self.same_place(f, g, e, s) {
                self.merge_faces(f, g);
            }
            // Corners whose faces no longer meet in a point are split.
            for h in [2 * e, 2 * e + 1] {
                let v = self.start(h);
                if v != NONE
                    && self.verts[v as usize].live
                    && self.star(v).len() > 3
                    && self.vertex_at(v, s).is_none()
                {
                    self.cut(&mut w, h, lo);
                }
            }
        }
        self.tidy(&mut w, lo, s, &[])?;
        if w.stale.is_empty() && self.count() == before {
            // Nothing came loose, so nothing will be better the next time.
            return Err(match bad.first() {
                Some(&(e, flaw)) => self.refusal(e, flaw),
                None => DirectError::Torn(self.faces[folded[0] as usize].id),
            });
        }
        // Corners that nobody took apart are where they were.
        self.settle_at(&mut w, s)
    }

    /// The number of faces, edges and corners.
    fn count(&self) -> [usize; 3] {
        [
            self.faces.iter().filter(|f| f.live).count(),
            self.edges.iter().filter(|e| e.live).count(),
            self.verts.iter().filter(|v| v.live).count(),
        ]
    }

    /// Whether a face whose boundary shrinks to a point is the inside of it,
    /// and not all the rest of a closed surface.
    fn is_small(&self, f: u32, hs: &[u32], lo: f64) -> bool {
        let Some(surf) = self.surf(f, lo) else { return true };
        let mut around = crate::math::Vec3::ZERO;
        let mut at = None;
        for &h in hs {
            let Some(g) = &self.edges[(h / 2) as usize].seen else { continue };
            let o = *at.get_or_insert(g.start());
            let mut p = g.start();
            for i in 1..=8 {
                let q = g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / 8.0);
                let c = (p - o).cross(q - o);
                around += if h & 1 == 1 { c } else { -c };
                p = q;
            }
        }
        at.is_none_or(|p| around.dot(self.normal(f, &surf, p)) > 0.0)
    }

    /// The side of a step that has gone from up to down has its outside on the
    /// other side. Returns the edges without length that stay because of this.
    fn turn_over(
        &mut self,
        w: &mut Wound,
        risers: &[u32],
        zero: &[u32],
        lo: f64,
        s: f64,
    ) -> Vec<u32> {
        let mut kept = Vec::new();
        if risers.is_empty() || s == 1.0 {
            return kept;
        }
        for (f, hs) in self.sides(risers) {
            self.faces[f as usize].sense ^= true;
            w.kept.push(f);
            for h in hs {
                let e = h / 2;
                let link = &mut self.edges[e as usize];
                if link.sign.abs() == 1 {
                    link.sign = -link.sign;
                }
                if zero.contains(&e) && !kept.contains(&e) {
                    kept.push(e);
                    if link.sign.abs() == 1 {
                        link.sign = -link.sign;
                    }
                }
                link.fresh = true;
                link.born = s;
                self.renew(w, e);
            }
        }
        for &e in &w.stale {
            for v in self.edges[e as usize].v {
                if v != NONE {
                    self.verts[v as usize].turn = 0;
                    self.verts[v as usize].p = None;
                    if let Some(p) = self.vertex_at(v, lo) {
                        self.verts[v as usize].from = p;
                    }
                }
            }
        }
        for &e in &kept {
            let ends = self.edges[e as usize].v;
            let [Some(p), Some(q)] = ends.map(|v| self.vertex_at(v, s)) else { continue };
            if p.dist(q) > SHORT {
                self.edges[e as usize].base = Arc::new(EdgeGeom::new(
                    Curve::line(p, q),
                    0.0,
                    p.dist(q),
                ));
            }
        }
        kept
    }
}
