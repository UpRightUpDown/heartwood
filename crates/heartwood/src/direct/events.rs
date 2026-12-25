//! Follows an edit from the old surfaces to the new ones, past every point
//! where an edge or a face disappears.
//!
//! Most edits have no such point, and then the end is all that is looked at,
//! together with the edges that can be gone for a while before it. Otherwise the
//! edges that cannot be placed are followed back to where they stop being sound.
//! The first such place is dealt with, with everything that happens there at
//! once, and the rest is placed again.

use super::heal::Wound;
use super::solve::{FIT, Flaw, NEAR, SHORT, SLANT};
use super::verify::{band, one_region};
use super::web::{NONE, Patch, Web};
use super::{DirectError, Result};
use crate::geom::{Curve, Surface};
use crate::intersect::curve_surface;
use crate::math::poly::Zeros;
use crate::math::{Aabb, Point};
use crate::topo::EdgeGeom;
use smallvec::SmallVec;
use std::sync::Arc;

/// An edit with more separate events than this, and one more for each face, is
/// given up. Every hole of a plate can close at a time of its own.
const ROUNDS: usize = 200;
/// How far to go on after an event, as a part of what is left of the edit.
const AHEAD: f64 = 0.01;

/// Whether a place between two others is known as well as it has to be.
fn is_narrow(t: &(f64, f64)) -> bool {
    t.1 - t.0 < 1e-12
}

/// The outline of a face, all loops together.
struct Outline {
    /// Twice the area that it goes around, as far as that points outwards.
    side: f64,
    /// The same without regard to where it points.
    around: f64,
    len: f64,
    /// The diagonal of its box. One loop is at least twice as long.
    size: f64,
}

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
        for _ in 0..ROUNDS + self.faces.len() {
            let bad = self.solve(now);
            let mut folded = self.folded();
            folded.retain(|x| bad.iter().all(|b| b.0 != x.1 / 2 && b.0 != x.2 / 2));
            if bad.is_empty() && folded.is_empty() {
                let empty = |f: &u32| self.faces[*f as usize].live && self.surf(*f, 1.0).is_none();
                if let Some(f) = (0..self.faces.len() as u32).find(empty) {
                    return Err(DirectError::Torn(self.faces[f as usize].id));
                }
                return self.stays_on_side();
            }
            // Edges that vanish together stop being sound at slightly different
            // places, because they are given up a little before the end.
            let near = |f: &Patch| match f.old.fins().next() {
                Some(x) => self.body.edge(x.edge).geom.mid(),
                None => f.old.surface.frame().o,
            };
            let reach = self.faces.iter().map(|f| f.change.reach(near(f), 1.0));
            let reach = reach.fold(0.0, f64::max);
            let slack = (4.0 * SHORT / reach.max(1e-3)).max(1e-9);
            let mut times: Vec<(f64, f64)> =
                bad.iter().map(|b| self.edges[b.0 as usize].fail.unwrap_or((now, 1.0))).collect();
            times.resize(bad.len() + folded.len(), (now, 1.0));
            self.narrow(&mut times, slack, |w, i, s| match bad.get(i) {
                Some(b) => w.whole_edge_at(b.0, s).is_ok(),
                None => {
                    let (f, h, k) = folded[i - bad.len()];
                    !w.is_folded(f, h, k, s)
                }
            });
            for (b, t) in bad.iter().zip(&times) {
                self.edges[b.0 as usize].fail = Some(*t);
            }
            let first = times.iter().fold(1.0, |a: f64, t| a.min(t.1));
            let last =
                times.iter().map(|t| t.1).filter(|&t| t <= first + slack).fold(first, f64::max);
            let later = times.iter().filter(|t| t.1 > last);
            let next = later.map(|t| if is_narrow(t) { t.1 } else { t.0 }).fold(1.0, f64::min);
            let lo = times.iter().map(|t| t.0).fold(1.0, f64::min).max(now);
            let s = if last >= 1.0 - slack {
                1.0
            } else {
                last + (AHEAD * (1.0 - last)).min(0.5 * (next - last))
            };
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
            now = self.event_near(&now_edges, &now_faces, lo, last, s)?;
        }
        Err(DirectError::TooManySteps)
    }

    /// Deals with everything that disappears between `lo` and `last`, and goes
    /// on to `s`. Where two edges cross, the wrong way to go on can fit when the
    /// right one does not, because it needs one more event before `s`. Then a
    /// shorter step is tried. Returns the place that was reached.
    fn event_near(
        &mut self,
        bad: &[(u32, Flaw)],
        folded: &[u32],
        lo: f64,
        last: f64,
        s: f64,
    ) -> Result<f64> {
        if !bad.iter().any(|b| self.crosses_over(b.0)) {
            return self.event(bad, folded, lo, s).map(|_| s);
        }
        let old = self.clone();
        let first = self.event(bad, folded, lo, s);
        for part in [0.03, 0.001] {
            let s = last + part * (s - last);
            let mut c = old.clone();
            if first.is_ok() {
                break;
            }
            if c.event(bad, folded, lo, s).is_ok() {
                *self = c;
                return Ok(s);
            }
        }
        first.map(|_| s)
    }

    /// Whether an edge without length is the place where two edges cross.
    fn crosses_over(&mut self, e: u32) -> bool {
        let link = &self.edges[e as usize];
        if link.sign.abs() != 1 || link.v.contains(&NONE) {
            return false;
        }
        let [a, b] = [2 * e, 2 * e + 1].map(|h| {
            self.open_corner(h);
            let star = self.star_from(h);
            match star[..] {
                [_, k, m] => [k, m].map(|k| self.edges[(k / 2) as usize].sign),
                _ => [0, 0],
            }
        });
        super::heal::is_saddle([a[0], a[1], b[0], b[1]])
    }

    /// Closes in on the last place where each of several things is sound and the
    /// first where it is not. Only the earliest have to be known well. For the
    /// others it is enough that they come clearly later.
    fn narrow(
        &self,
        times: &mut [(f64, f64)],
        slack: f64,
        good: impl Fn(&Self, usize, f64) -> bool,
    ) {
        let mut first = times.iter().fold(1.0, |a: f64, t| a.min(t.1));
        loop {
            let mut again = false;
            for (i, t) in times.iter_mut().enumerate() {
                let last = first + slack;
                if is_narrow(t) || t.0 > last + 2.0 * AHEAD * (1.0 - last).max(0.0) {
                    continue;
                }
                let m = 0.5 * (t.0 + t.1);
                if good(self, i, m) {
                    t.0 = m;
                } else {
                    t.1 = m;
                    first = first.min(m);
                }
                again = true;
            }
            if !again {
                return;
            }
        }
    }

    /// Makes sure that no edge went through the third face of its corners. An
    /// edge that was on one side of that face, and now has parts on the other,
    /// met it in its middle on the way. This goes by unseen, because only corners
    /// are followed, and what the face should have cut off may still be there.
    fn stays_on_side(&self) -> Result<()> {
        // Whether an edge has parts on the inner and on the outer side.
        let sides = |g: &EdgeGeom, f: &Surface, sense: bool| {
            let Zeros::At(zeros) = curve_surface(&g.curve, g.t0, g.t1, f, SHORT) else {
                return [false; 2];
            };
            // Without a zero the start is as good as any other place.
            let start = f.dist(g.start());
            let start = if start.abs() > SHORT { start.signum() as i8 } else { 0 };
            let mut out = [false; 2];
            for side in zeros.iter().flat_map(|z| [z.before, z.after]).chain([start]) {
                if side != 0 {
                    out[((side > 0) == sense) as usize] = true;
                }
            }
            out
        };
        for (e, link) in self.edges.iter().enumerate() {
            let Some(g) = link.geom.as_ref().filter(|_| link.live && link.v[0] != NONE) else {
                continue;
            };
            if link.id.is_none() || link.sign.abs() != 1 {
                continue;
            }
            let old = self.body.edge(link.id);
            for (v, h) in link.v.into_iter().zip([2 * e as u32 + 1, 2 * e as u32]) {
                let Some([k, m]) = self.others(v, h) else { continue };
                let f = self.root(self.left(k));
                let p = &self.faces[f as usize];
                let Some(surf) = self.surf(f, 1.0) else { continue };
                if matches!((&g.curve, &*surf), (Curve::Line { .. }, Surface::Plane(_))) {
                    continue;
                }
                let is = sides(g, &surf, p.sense);
                let was = sides(&old.geom, &p.old.surface, p.old.sense);
                let both = is == [true, true];
                let passed = match [k, m].map(|k| self.edges[(k / 2) as usize].sign * link.sign) {
                    // Three convex edges meet inside of all three surfaces, and
                    // three concave ones outside.
                    [1, 1] => both && !was[(link.sign == 1) as usize],
                    // An edge that lost a corner on the way can have changed
                    // sides there.
                    [1, -1] | [-1, 1] => (both || !link.fresh) && (0..2).any(|i| is[i] && !was[i]),
                    // The edge comes out from under a part that ends there, and
                    // may well go around it.
                    _ => false,
                };
                if passed {
                    let side = self.root(self.left(h));
                    return Err(DirectError::Collision(p.id, self.faces[side as usize].id));
                }
            }
        }
        Ok(())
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
        if let Some(gap) = band(&surf, sense, (&g, h & 1 == 1), (&q, k & 1 == 1)) {
            return gap < SHORT;
        }
        // Two rings that met have become one, and both edges find that one.
        if super::heal::close_by(&g, &q) {
            return true;
        }
        if matches!(&*surf, Surface::Torus { .. }) {
            return false;
        }
        !one_region(&surf, sense, &[vec![(g, h & 1 == 1)], vec![(q, k & 1 == 1)]])
    }

    /// Deals with everything that disappears between `lo` and `s`.
    fn event(&mut self, bad: &[(u32, Flaw)], folded: &[u32], lo: f64, s: f64) -> Result<()> {
        let before = self.count();
        let mut w = Wound::default();
        // What was seen before an earlier event is out of date.
        self.edges.iter_mut().for_each(|e| e.seen = None);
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
        for &(e, flaw) in bad {
            let link = &self.edges[e as usize];
            let Some(g) = &link.seen else {
                // At `lo` it is about to become too short, and by rounding it can
                // be so already.
                if flaw == Flaw::Short
                    && let [Some(p), Some(q)] = link.v.map(|v| self.end_at(v, lo))
                    && p.dist(q) < NEAR
                {
                    zero.push(e);
                }
                continue;
            };
            let len = g.length_hint();
            let short = |len| len < NEAR || len < self.blur(e, g, lo);
            if len < 0.1 * link.base.length_hint() && short(len) {
                zero.push(e);
            }
        }
        let is_zero = |h: u32| zero.contains(&(h / 2));
        // Bands and strips that have no width left.
        let mut risers: Vec<u32> = Vec::new();
        // Balls and rings that lost their outline, and the faces beyond it.
        let mut closed: Vec<(u32, SmallVec<[u32; 4]>)> = Vec::new();
        for (f, hs) in &sides {
            let long: SmallVec<[u32; 4]> = hs.iter().copied().filter(|&h| !is_zero(h)).collect();
            if self.has_more(*f) {
                continue;
            }
            let ends_at_point = long.is_empty() && !hs.is_empty();
            if ends_at_point && Self::closes(&self.faces[*f as usize].old.surface) {
                let torn = DirectError::Torn(self.faces[*f as usize].id);
                if !self.is_small(*f, hs, lo).ok_or(torn)? {
                    self.faces[*f as usize].whole = true;
                    closed.push((*f, hs.iter().map(|&h| self.left(h ^ 1)).collect()));
                }
            }
            if let [h, k] = long[..]
                && h != k ^ 1
                && let [Some(a), Some(b)] =
                    [h, k].map(|h| self.edges[(h / 2) as usize].seen.clone())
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
        // A pocket in a ball can close, and then the whole ball is left. But when
        // the ball sat on faces that are still there, it now floats beside them, or
        // is a bubble within them. The surfaces do not meet any more, so there is
        // no answer in which they are extended until they do.
        for (f, beyond) in closed {
            if beyond.iter().any(|&g| self.faces[self.root(g) as usize].live) {
                return Err(DirectError::Torn(self.faces[f as usize].id));
            }
            // Nothing else would notice that it shrinks away later on.
            if self.surf(f, 1.0).is_none() {
                self.faces[f as usize].live = false;
            }
        }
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

    /// How far the ends of an edge can be off along the edge. Where a surface
    /// touches the line of two others, a small distance from it is a long way
    /// along that line, and longer the flatter the surface is. The corners on
    /// both sides of that place are lost once the surface meets the line at a
    /// smaller sine than [`SLANT`], which is half their distance times the bend.
    ///
    /// A ring around the
    /// place where two surfaces touch is as long as this when they still overlap by
    /// about the tolerance, and is lost to the search for it soon after.
    fn blur(&self, e: u32, g: &EdgeGeom, s: f64) -> f64 {
        let mut most: f64 = 0.0;
        if self.edges[e as usize].v[0] == NONE
            && let [Some(a), Some(b)] = [2 * e, 2 * e + 1].map(|h| self.surf(self.left(h), s))
        {
            let p = g.mid();
            let (n, m) = (a.normal(p), b.normal(p));
            let way = if n.dot(m) > 0.0 { 1.0 } else { -1.0 };
            let x = n.any_perp();
            let bend = [x, n.cross(x)]
                .map(|d| (a.normal_curvature(p, d) - way * b.normal_curvature(p, d)).abs());
            let bend = bend[0].min(bend[1]);
            if n.cross(m).norm() < 0.02 && bend > 0.0 {
                return std::f64::consts::TAU * (2.0 * crate::TOL / bend).sqrt();
            }
        }
        for (h, t) in [(2 * e + 1, g.t0), (2 * e, g.t1)] {
            let v = self.start(h);
            if v == NONE {
                continue;
            }
            let (p, d) = g.curve.d1(t);
            let Some(d) = d.try_unit() else { continue };
            let [a, b, c] = self.star(v)[..] else { continue };
            let [Some(a), Some(b), Some(c)] = [a, b, c].map(|h| self.surf(self.left(h), s)) else {
                continue;
            };
            let turn = a.normal(p).cross(b.normal(p)).dot(c.normal(p));
            let bend = [&a, &b, &c].map(|x| x.normal_curvature(p, d).abs());
            let bend = bend.into_iter().fold(0.0, f64::max);
            if turn.abs() < 1e-3 && bend > 0.0 {
                most = most.max((8.0 * FIT / bend).sqrt()).max(4.0 * SLANT / bend);
            }
        }
        most
    }

    /// Where an end of an edge is at `s`, `None` for the ends of a ring as well.
    fn end_at(&self, v: u32, s: f64) -> Option<Point> {
        if v == NONE { None } else { self.vertex_at(v, s) }
    }

    /// The number of faces, edges and corners.
    fn count(&self) -> [usize; 3] {
        [
            self.faces.iter().filter(|f| f.live).count(),
            self.edges.iter().filter(|e| e.live).count(),
            self.verts.iter().filter(|v| v.live).count(),
        ]
    }

    /// Whether a face whose boundary shrinks to a point is the inside of it, and
    /// not all the rest of a closed surface. `None` when nobody can tell.
    ///
    /// Just before the end the outline is no larger than the error of its corners,
    /// and the side it goes around is a matter of rounding. It does not turn over on
    /// the way there, so the last place where it was large enough to be sure of has
    /// the same answer.
    ///
    /// Several outlines that shrink to points of their own cannot have the face
    /// inside of all of them.
    fn is_small(&self, f: u32, hs: &[u32], lo: f64) -> Option<bool> {
        let born = hs.iter().map(|h| self.since(h / 2)).fold(0.0, f64::max);
        let long: f64 = hs.iter().map(|h| self.edges[(h / 2) as usize].base.length_hint()).sum();
        let mut back = 1e-9 * (lo - born);
        loop {
            let s = (lo - back).max(born);
            if let Some(Outline { side, around, len, size }) = self.outline(f, hs, s)
                && (len > 1e-2 * long || s == born)
            {
                if size > len {
                    return Some(false);
                }
                if around > 100.0 * FIT * len && side.abs() > 0.3 * around {
                    return Some(side > 0.0);
                }
            }
            if s == born {
                return None;
            }
            back *= 4.0;
        }
    }

    fn outline(&self, f: u32, hs: &[u32], s: f64) -> Option<Outline> {
        let surf = self.surf(f, s)?;
        let mut around = crate::math::Vec3::ZERO;
        let mut len = 0.0;
        let mut region = Aabb::EMPTY;
        let mut first = None;
        for &h in hs {
            let g = self.geom_at(h / 2, s)?;
            let o = *first.get_or_insert(g.start());
            let mut p = g.start();
            for i in 1..=8 {
                let q = g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / 8.0);
                let c = (p - o).cross(q - o);
                around += if h & 1 == 1 { c } else { -c };
                len += p.dist(q);
                region.add(q);
                p = q;
            }
        }
        let side = around.dot(self.normal(f, &surf, first?));
        Some(Outline { side, around: around.norm(), len, size: region.diagonal() })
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
                        self.verts[v as usize].born = lo;
                        self.follow_again(v);
                    }
                }
            }
        }
        for &e in &kept {
            let ends = self.edges[e as usize].v;
            let [Some(p), Some(q)] = ends.map(|v| self.vertex_at(v, s)) else { continue };
            if p.dist(q) > SHORT {
                self.edges[e as usize].base =
                    Arc::new(EdgeGeom::new(Curve::line(p, q), 0.0, p.dist(q)));
            }
        }
        kept
    }
}
