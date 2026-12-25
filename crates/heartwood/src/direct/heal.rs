//! Changes to the web when something disappears.
//!
//! An edge that shrinks to nothing brings its two corners together. A face
//! that shrinks to a line is taken out, and its two long sides become one
//! edge. A face that is taken away as a whole leaves a gap. The edges that end
//! at the gap are drawn together to one corner, in the order they have around
//! it, and that corner is then split into proper ones.

use super::change::Change;
use super::solve::{CUSP, NEAR, SHORT};
use super::web::{IdMap, IdSet, NONE, Sides, Star, Trial, UNSEEN, Web};
use super::{DirectError, Result};
use crate::TOL;
use crate::geom::{Curve, Surface};
use crate::math::{Aabb, Point, Vec3};
use crate::topo::EdgeGeom;
use smallvec::SmallVec;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// What has come loose and has to be put together again.
#[derive(Clone, Default)]
pub(super) struct Wound {
    /// Half edges that left a corner that is gone, and where it was.
    loose: Vec<(u32, Point)>,
    /// Faces that lost a part of their boundary.
    pub faces: Vec<u32>,
    /// The same, for all that were looked at already.
    pub all: Vec<u32>,
    /// Faces that stay although they had no width for a moment.
    pub kept: Vec<u32>,
    /// Edges that have to be placed again.
    pub stale: Vec<u32>,
    /// The faces next to edges that shrank to nothing, and their signs.
    gone: Vec<([u32; 2], i8)>,
    /// Edges between faces that became one, among others.
    pub inner: Vec<u32>,
    /// How many of `stale` were tried for having one face on both sides.
    tried: usize,
}

/// How long the lists of a wound were at some time.
#[derive(Clone, Copy)]
struct Length([usize; 7]);

impl Wound {
    fn length(&self) -> Length {
        Length([
            self.loose.len(),
            self.faces.len(),
            self.all.len(),
            self.kept.len(),
            self.stale.len(),
            self.gone.len(),
            self.inner.len(),
        ])
    }

    /// Takes away what came after that, and returns it.
    fn split_off(&mut self, Length(n): Length) -> Wound {
        Wound {
            loose: self.loose.split_off(n[0]),
            faces: self.faces.split_off(n[1]),
            all: self.all.split_off(n[2]),
            kept: self.kept.split_off(n[3]),
            stale: self.stale.split_off(n[4]),
            gone: self.gone.split_off(n[5]),
            inner: self.inner.split_off(n[6]),
            tried: 0,
        }
    }

    fn append(&mut self, w: Wound) {
        self.loose.extend(w.loose);
        self.faces.extend(w.faces);
        self.all.extend(w.all);
        self.kept.extend(w.kept);
        self.stale.extend(w.stale);
        self.gone.extend(w.gone);
        self.inner.extend(w.inner);
    }
}

/// A face with more sides than this, and more than a few for each edge of the
/// wound, is only judged when the whole edit is done.
const MANY_SIDES: usize = 64;

/// How to close the gap that faces leave.
#[derive(Clone, Copy, Debug)]
pub(super) enum Way {
    /// Every hole in the skin by itself.
    Holes,
    /// Draw the two sides of a band of faces together.
    Band,
}

/// The ways to close a gap, in the order they are tried.
pub(super) const ORDER: [Way; 2] = [Way::Holes, Way::Band];

impl Web<'_> {
    /// Takes out the corner that a half edge leaves.
    pub fn cut(&mut self, w: &mut Wound, h: u32, lo: f64) {
        let v = self.start(h);
        if v == NONE || !self.verts[v as usize].live {
            return;
        }
        self.open_corner(h);
        let p = self.vertex_at(v, lo).unwrap_or(self.verts[v as usize].from);
        self.end_vert(v);
        for h in self.star_from(h) {
            w.loose.push((h, p));
            self.renew(w, h / 2);
        }
    }

    fn cut_ends(&mut self, w: &mut Wound, e: u32, lo: f64) {
        self.cut(w, 2 * e, lo);
        self.cut(w, 2 * e + 1, lo);
    }

    /// An edge that has to be worked out again.
    pub fn renew(&mut self, w: &mut Wound, e: u32) {
        let link = &mut self.edges[e as usize];
        link.dirty = true;
        link.geom = None;
        link.ticket = 0;
        link.known = Default::default();
        link.trail = Default::default();
        w.stale.push(e);
        self.open.push(e);
        link.v.into_iter().for_each(|v| self.follow_again(v));
        for h in [2 * e, 2 * e + 1] {
            let f = self.left(h);
            w.faces.push(f);
        }
    }

    fn unlink(&mut self, h: u32) {
        let (p, n) = (self.prev(h), self.next(h));
        if p != h {
            self.chain(p, n);
        }
    }

    /// Takes out an edge that has no length.
    pub fn contract(&mut self, w: &mut Wound, e: u32, lo: f64) {
        self.cut_ends(w, e, lo);
        let sides = [self.left(2 * e), self.left(2 * e + 1)];
        w.faces.extend(sides);
        w.gone.push((sides, self.edges[e as usize].sign));
        self.unlink(2 * e);
        self.unlink(2 * e + 1);
        self.end_edge(e);
    }

    /// Takes out an edge that has the same face on both sides.
    fn drop_scar(&mut self, w: &mut Wound, e: u32, lo: f64) {
        self.cut_ends(w, e, lo);
        let (h, t) = (2 * e, 2 * e + 1);
        w.faces.push(self.left(h));
        let (p, n) = (self.prev(h), self.next(h));
        let (q, m) = (self.prev(t), self.next(t));
        let alone = (n == h, m == t);
        if alone.0 || alone.1 {
            self.unlink(h);
            self.unlink(t);
        } else if n == t {
            if m != h {
                self.chain(p, m);
            }
        } else if m == h {
            self.chain(q, n);
        } else {
            self.chain(p, m);
            self.chain(q, n);
        }
        self.end_edge(e);
    }

    /// Takes out the face between two half edges and makes one edge of them.
    fn zip(&mut self, w: &mut Wound, h: u32, k: u32, lo: f64, s: f64) -> Result<()> {
        let f = self.left(h);
        self.open_face(f);
        self.cut_ends(w, h / 2, lo);
        self.cut_ends(w, k / 2, lo);
        if let Some(g) = self.seen(h / 2).cloned() {
            self.edges[(h / 2) as usize].base = g;
        }
        // The half edge on the far side of `k` runs the way of `h`.
        let t = k ^ 1;
        if t == h {
            // Both sides of one edge: nothing is left of it.
            self.end_edge(h / 2);
            self.end_face(f);
            return Ok(());
        }
        let g = self.half[t as usize];
        self.leave(h);
        self.enter(h, g.face);
        self.half[h as usize].seen = g.seen;
        if g.next == t {
            self.chain(h, h);
        } else {
            self.chain(g.prev, h);
            self.chain(h, g.next);
        }
        self.end_edge(k / 2);
        self.end_face(f);
        let e = h / 2;
        let link = &mut self.edges[e as usize];
        link.fresh = true;
        link.born = s;
        self.renew(w, e);
        self.resign(e, s);
        if self.edges[e as usize].sign == 0 && self.same_place(self.left(h), self.left(h ^ 1), e, s)
        {
            w.inner.extend(self.merge_faces(self.left(h), self.left(h ^ 1)));
        }
        Ok(())
    }

    /// Works out the sign of an edge from its direction and the faces next to
    /// it at `s`.
    pub fn resign(&mut self, e: u32, s: f64) {
        let sides = [2 * e, 2 * e + 1].map(|h| self.surf(self.left(h), s).is_some());
        if sides != [true, true] {
            return;
        }
        let base = self.edges[e as usize].base.clone();
        self.edges[e as usize].sign = self.sign_of(e, &base, |w, f, p| {
            let surf = w.surf(f, s).unwrap();
            w.normal(f, &surf, p)
        });
    }

    /// Whether two faces are on the same side of the same surface at `s`, near
    /// an edge.
    pub fn same_place(&self, f: u32, g: u32, e: u32, s: f64) -> bool {
        self.stacked(f, g, &self.edges[e as usize].base.bbox, s, TOL) == Some(true)
    }

    /// Whether two faces lie on one surface, and if they do, whether they have
    /// the same outside.
    pub fn stacked(&self, f: u32, g: u32, region: &Aabb, s: f64, tol: f64) -> Option<bool> {
        if self.root(f) == self.root(g) {
            return Some(true);
        }
        let same = self.surf(f, s)?.coincides(&*self.surf(g, s)?, region, tol)?;
        Some(same == (self.faces[f as usize].sense == self.faces[g as usize].sense))
    }

    /// The live half edges of some faces.
    pub fn sides(&self, faces: &[u32]) -> Vec<(u32, Sides)> {
        self.roots(faces).into_iter().map(|f| (f, self.sides_of(f))).collect()
    }

    /// The live faces that some faces are a part of now, each of them once.
    pub fn roots(&self, faces: &[u32]) -> Vec<u32> {
        let mut known = IdSet::default();
        let all = faces.iter().map(|&f| self.root(f));
        all.filter(|&f| self.faces[f as usize].live && known.insert(f)).collect()
    }

    /// Whether some loops of a face are not in the web.
    pub fn has_more(&self, f: u32) -> bool {
        let p = &self.faces[f as usize];
        p.has_more() || p.also.iter().any(|&f| self.faces[f as usize].has_more())
    }

    /// Takes out faces without width and edges between parts of one face.
    /// Faces in `forced` are closed up whatever their width is.
    fn close_faces(&mut self, w: &mut Wound, lo: f64, s: f64, forced: &[u32]) -> Result<()> {
        loop {
            let mut again = false;
            let faces = std::mem::take(&mut w.faces);
            w.all.extend(&faces);
            for f in self.roots(&faces) {
                // An earlier turn of this loop may have taken the face away. Only
                // those that are bounded by two edges at most can close.
                let Some(hs) = self.few_sides(f, 2).filter(|_| self.faces[f as usize].live) else {
                    continue;
                };
                let has_to = forced.contains(&f);
                let more = self.has_more(f);
                match hs[..] {
                    [] if !more && !self.faces[f as usize].whole => {
                        self.end_face(f);
                    }
                    [h] if has_to && !more => {
                        self.contract(w, h / 2, lo);
                        again = true;
                    }
                    [_, _] if w.kept.contains(&f) => {}
                    [h, k]
                        if !more
                            && h != k ^ 1
                            // Where nothing moves, no face loses its width.
                            && (has_to || lo < s && self.thin(w, h / 2, k / 2, lo)) =>
                    {
                        self.zip(w, h, k, lo, s)?;
                        again = true;
                    }
                    _ => {}
                }
            }
            // Only edges that were worked on can have got one face on both sides.
            let mut inner = std::mem::take(&mut w.inner);
            inner.extend(&w.stale[w.tried..]);
            w.tried = w.stale.len();
            inner.sort_unstable();
            inner.dedup();
            for e in inner {
                let [h, t] = [2 * e, 2 * e + 1];
                if self.is_live(h) && self.is_live(t) && self.left(h) == self.left(t) {
                    self.drop_scar(w, e, lo);
                    again = true;
                }
            }
            if !again {
                return Ok(());
            }
        }
    }

    /// Whether a face between two edges has no width.
    fn thin(&self, w: &Wound, a: u32, b: u32, lo: f64) -> bool {
        let look = |e: u32| self.look_back(w, e, lo);
        matches!((look(a), look(b)), (Some(g), Some(h)) if close_by(&g, &h))
    }

    /// An edge as it was at `lo`. Its corners may have been taken apart since.
    fn look_back(&self, w: &Wound, e: u32, lo: f64) -> Option<Arc<EdgeGeom>> {
        let open = |v: u32| v != NONE && !self.verts[v as usize].live;
        let link = &self.edges[e as usize];
        if let Some(g) = self.seen(e) {
            return Some(g.clone());
        }
        if !link.v.into_iter().any(open) {
            return self.geom_at(e, lo);
        }
        let ends = [0, 1].map(|i| {
            let h = 2 * e + 1 - i as u32;
            match link.v[i] {
                v if open(v) => w.loose.iter().rfind(|x| x.0 == h).map(|x| x.1),
                v => self.vertex_at(v, lo),
            }
        });
        self.edge_at(e, lo, ends).ok().map(Arc::new)
    }

    /// Whether two faces that lie on each other had the same outline.
    fn same_outline(&self, w: &Wound, f: u32, g: u32, lo: f64) -> bool {
        if self.has_more(f) || self.has_more(g) {
            return false;
        }
        let [a, b] = [f, g].map(|f| -> Option<Vec<Arc<EdgeGeom>>> {
            let sides = self.sides(&[f]);
            sides.iter().flat_map(|x| &x.1).map(|&h| self.look_back(w, h / 2, lo)).collect()
        });
        let (Some(a), Some(b)) = (a, b) else { return false };
        let within = |a: &[Arc<EdgeGeom>], b: &[Arc<EdgeGeom>]| {
            a.iter().all(|g| {
                [0.2, 0.4831, 0.9].iter().all(|x| {
                    let p = g.curve.eval(g.t0 + x * (g.t1 - g.t0));
                    b.iter().any(|h| h.nearest(p).1 < NEAR)
                })
            })
        };
        within(&a, &b) && within(&b, &a)
    }

    /// Gives every group of loose half edges a corner of its own. Their places are
    /// those at `lo`.
    fn regroup(&mut self, w: &mut Wound, lo: f64) -> Vec<u32> {
        let mut loose = std::mem::take(&mut w.loose);
        loose.retain(|x| self.is_live(x.0));
        loose.sort_by_key(|x| x.0);
        let place = |h: u32| loose.binary_search_by_key(&h, |x| x.0).ok().map(|i| loose[i].1);
        let mut done = IdSet::default();
        let mut out = Vec::new();
        for &(h, _) in &loose {
            if done.contains(&h) {
                continue;
            }
            let star = self.star_from(h);
            let at: SmallVec<[Point; 8]> = star.iter().filter_map(|&k| place(k)).collect();
            let p = at.iter().fold(Vec3::ZERO, |a, &p| a + p) / at.len() as f64;
            let v = self.add_vert(p, h, lo);
            for &k in &star {
                done.insert(k);
                self.set_end(k ^ 1, v);
                self.renew(w, k / 2);
            }
            out.push(v);
        }
        out
    }

    /// Puts a wound together again, so that everything around it can be placed
    /// at `s`. Positions before the change are taken at `lo`.
    pub fn tidy(&mut self, w: &mut Wound, lo: f64, s: f64, forced: &[u32]) -> Result<()> {
        for _ in 0..32 {
            self.close_faces(w, lo, s, forced)?;
            if w.loose.is_empty() {
                // The two ends of a round part can meet without any corners.
                let gone = self.gone;
                self.part_sheets(w, lo, s)?;
                if self.gone == gone {
                    return Ok(());
                }
                continue;
            }
            let verts = self.regroup(w, lo);
            self.part_sheets(w, lo, s)?;
            for v in verts {
                if self.verts[v as usize].live {
                    self.seal(w, v, s)?;
                }
            }
        }
        Err(self.unhealed(w.all[0]))
    }

    fn unhealed(&self, f: u32) -> DirectError {
        DirectError::Unhealed(self.faces[f as usize].id)
    }

    /// Two faces back to back have nothing left between them. Takes away one of
    /// them, or both when they cover each other, whichever the faces around them
    /// can close.
    fn part_sheets(&mut self, w: &mut Wound, lo: f64, s: f64) -> Result<()> {
        let mut i = 0;
        while i < w.stale.len() {
            let e = w.stale[i];
            i += 1;
            let link = &self.edges[e as usize];
            if !link.live || link.sign != CUSP {
                continue;
            }
            let (f, g) = (self.left(2 * e), self.left(2 * e + 1));
            if self.stacked(f, g, &link.base.bbox, lo, NEAR) != Some(false) {
                continue;
            }
            if self.is_alone(f, g) && self.is_alone(g, f) {
                // The whole part has no thickness left.
                for h in self.sides_of(f) {
                    for v in self.edges[(h / 2) as usize].v {
                        if v != NONE && self.verts[v as usize].live {
                            self.end_vert(v);
                        }
                    }
                    self.end_edge(h / 2);
                }
                self.end_face(f);
                self.end_face(g);
                continue;
            }
            let id = self.faces[f as usize].id;
            let mut one: Option<(Trial, Wound)> = None;
            for set in [&[f][..], &[g]] {
                self.begin();
                let healed = self.heal(set, lo, s, ORDER);
                let done = self.undo();
                if let Ok(more) = healed {
                    if one.is_some() {
                        return Err(DirectError::Ambiguous(id));
                    }
                    one = Some((done, more));
                }
            }
            let more = match one {
                Some((done, more)) => {
                    self.redo(done);
                    more
                }
                // The roof of a pocket is only a part of the face above it.
                None if !self.same_outline(w, f, g, lo) => return Err(self.unhealed(f)),
                None => self.heal(&[f, g], lo, s, ORDER)?,
            };
            w.append(more);
        }
        Ok(())
    }

    /// Whether a face has only `g` on the other side of all its edges.
    fn is_alone(&self, f: u32, g: u32) -> bool {
        let few = self.few_sides(f, MANY_SIDES).filter(|_| !self.has_more(f));
        few.is_some_and(|hs| {
            // The other side of an edge that nothing touched is not in the web.
            hs.iter().all(|&h| self.half[(h ^ 1) as usize].face != NONE && self.left(h ^ 1) == g)
        })
    }

    /// Takes faces away, when the ones around them close the gap. The web stays as
    /// it is otherwise.
    pub fn heal(&mut self, set: &[u32], lo: f64, s: f64, ways: [Way; 2]) -> Result<Wound> {
        let mut why = self.unhealed(set[0]);
        for way in ways {
            self.begin();
            match self.heal_by(way, set, lo, s) {
                Ok(w) => {
                    self.keep();
                    return Ok(w);
                }
                Err(e) => {
                    self.undo();
                    if let DirectError::Ambiguous(_) = e {
                        why = e;
                    }
                }
            }
        }
        Err(why)
    }

    fn heal_by(&mut self, way: Way, set: &[u32], lo: f64, s: f64) -> Result<Wound> {
        let mut w = Wound::default();
        let forced = self.dissolve(set, &mut w, lo, way)?;
        self.tidy(&mut w, lo, s, &forced)?;
        self.settle_at(&mut w, s)?;
        self.bounded(&w, s)?;
        // A band that is more than a strip stays open.
        match set.iter().find(|&&f| self.faces[f as usize].live) {
            Some(&f) => Err(self.unhealed(f)),
            None => Ok(w),
        }
    }

    /// Groups faces that share an edge or a corner.
    pub fn islands(&self, set: &[u32]) -> Vec<Vec<u32>> {
        let mut at = IdMap::default();
        let of: IdMap = set.iter().copied().zip(0..).collect();
        let mut up: Vec<usize> = (0..set.len()).collect();
        fn find(up: &mut [usize], mut i: usize) -> usize {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        }
        for (f, hs) in self.sides(set) {
            let i = of[&f] as usize;
            for h in hs {
                // Edges and corners are told apart by the lowest bit.
                let keys =
                    [Some(h / 2 * 2 + 1), Some(self.end(h)).filter(|&v| v != NONE).map(|v| 2 * v)];
                for key in keys.into_iter().flatten() {
                    let j = *at.entry(key).or_insert(i as u32) as usize;
                    let (a, b) = (find(&mut up, i), find(&mut up, j));
                    up[a.max(b)] = a.min(b);
                }
            }
        }
        let mut out: Vec<Vec<u32>> = vec![Vec::new(); set.len()];
        for (i, &f) in set.iter().enumerate() {
            out[find(&mut up, i)].push(f);
        }
        out.retain(|x| !x.is_empty());
        out
    }

    /// Takes away faces. Returns those that still have to be closed up.
    fn dissolve(&mut self, set: &[u32], w: &mut Wound, lo: f64, way: Way) -> Result<Vec<u32>> {
        for &f in set {
            self.open_face(f);
        }
        let sides = self.sides(set);
        let all: IdSet = set.iter().copied().collect();
        let gone = |x: &Self, h: u32| all.contains(&x.left(h));
        if let Way::Band = way {
            // Edges between the faces of the band go, across it or along it.
            for (_, hs) in &sides {
                for &h in hs {
                    if self.is_live(h) && gone(self, h ^ 1) {
                        if self.next(h) == h && self.next(h ^ 1) == h ^ 1 {
                            w.inner.extend(self.merge_faces(self.left(h), self.left(h ^ 1)));
                            self.end_edge(h / 2);
                        } else {
                            self.contract(w, h / 2, lo);
                        }
                    }
                }
            }
            let mut left: Vec<u32> = set.iter().map(|&f| self.root(f)).collect();
            left.sort_unstable();
            left.dedup();
            w.faces.extend(&left);
            return Ok(left);
        }
        // Walk around every hole with the gap on the left. The edges that end
        // there are met in the order they have around it.
        let mut seen = IdSet::default();
        let mut stars: Vec<Star> = Vec::new();
        for (_, hs) in &sides {
            for &first in hs {
                if gone(self, first ^ 1) || seen.contains(&first) {
                    continue;
                }
                let mut star = Star::new();
                let mut d = first;
                loop {
                    seen.insert(d);
                    if self.end(d) == NONE {
                        break;
                    }
                    let mut h = self.prev(d ^ 1) ^ 1;
                    while !gone(self, h) {
                        star.push(h);
                        h = self.prev(h) ^ 1;
                    }
                    d = h;
                    if d == first {
                        break;
                    }
                }
                stars.push(star);
            }
        }
        for (f, hs) in &sides {
            for &h in hs {
                self.cut_ends(w, h / 2, lo);
                w.faces.push(self.left(h ^ 1));
            }
            self.end_face(*f);
        }
        for (_, hs) in &sides {
            for &h in hs {
                let g = self.left(h ^ 1);
                if self.edges[(h / 2) as usize].live {
                    self.end_edge(h / 2);
                }
                // A ball or a ring closes by itself.
                if !all.contains(&g) && Self::closes(&self.faces[g as usize].old.surface) {
                    self.faces[g as usize].whole = true;
                }
            }
        }
        for star in stars {
            self.wire(&star);
        }
        // A neighbour that was held by the lost faces alone is not healed.
        for g in self.roots(&w.faces) {
            let p = &self.faces[g as usize];
            if self.few_sides(g, 0).is_some() && !self.has_more(g) && !p.whole {
                return Err(self.unhealed(g));
            }
        }
        Ok(Vec::new())
    }

    /// Makes one corner of loose half edges that leave it in this order.
    fn wire(&mut self, star: &[u32]) {
        for (i, &h) in star.iter().enumerate() {
            self.chain(star[(i + 1) % star.len()] ^ 1, h);
        }
    }

    /// Makes a corner from the edges that meet at `v`: joins them when there
    /// are two, and splits the corner when its faces have no common point.
    fn seal(&mut self, w: &mut Wound, v: u32, s: f64) -> Result<()> {
        let star = self.star(v);
        let from = self.verts[v as usize].from;
        let lost = DirectError::Unhealed(self.faces[self.left(star[0]) as usize].id);
        if let [h, k] = star[..] {
            let at_tip = star.iter().any(|&h| {
                let surf = self.surf(self.left(h), s);
                surf.and_then(|x| x.apex()).is_some_and(|x| x.dist(from) < NEAR)
            });
            if !at_tip {
                self.join(w, h, k, s);
                return Ok(());
            }
        }
        if star.len() == 1 {
            return Err(lost);
        }
        if let Some(p) = self.vertex_at(v, s) {
            self.verts[v as usize].from = p;
            self.verts[v as usize].born = s;
            self.follow_again(v);
            self.verts[v as usize].turn = self.turn_near(v, p, s);
            return Ok(());
        }
        self.knit(w, v, &star, s)
    }

    fn turn_near(&self, v: u32, p: Point, s: f64) -> i8 {
        self.turn_at(v, |w, f| w.surf(f, s).map_or(Vec3::ZERO, |surf| w.normal(f, &surf, p)))
    }

    /// Makes one edge of two that leave a corner where nothing else ends.
    fn join(&mut self, w: &mut Wound, h: u32, k: u32, s: f64) {
        let v = self.start(h);
        self.end_vert(v);
        let e = (h / 2) as usize;
        if h == k ^ 1 {
            self.edges[e].v = [NONE; 2];
            self.edges[e].fresh = true;
            self.edges[e].born = s;
            self.renew(w, h / 2);
            return;
        }
        self.agree(h, k, s);
        let far = self.end(k);
        let (p, n) = (self.prev(k ^ 1), self.next(k));
        if p == h {
            self.chain(h, h);
        } else {
            self.chain(p, h);
        }
        if n == h ^ 1 {
            self.chain(h ^ 1, h ^ 1);
        } else {
            self.chain(h ^ 1, n);
        }
        self.set_end(h ^ 1, far);
        // The far corner may be one that nobody went around yet.
        let seen = self.half[(k ^ 1) as usize].seen;
        self.half[h as usize].seen = seen;
        if seen {
            self.verts[far as usize].leave = h;
        }
        self.end_edge(k / 2);
        self.edges[e].fresh = true;
        self.edges[e].born = s;
        self.edges[e].seen = (0, None);
        self.renew(w, h / 2);
    }

    /// Gives the edge of `h` the sign and the line of the edge of `k` when it is about to go
    /// on along that one and is only a stub.
    ///
    /// The sign of an edge changes only where its faces touch. What is left of a strip that
    /// closed is a short edge at such a place, and its sign there is a matter of rounding.
    /// So the long edge knows the sign. Where the faces of the stub meet at a clear angle, its
    /// sign is right, and two signs that differ show that the edges do not go together.
    fn agree(&mut self, h: u32, k: u32, s: f64) {
        /// An edge shorter than this part of the other one is a stub.
        const STUB: f64 = 0.01;
        /// Faces touch when the sine of the angle between them is less than this. It was at
        /// most 0.002 where a strip had closed, and at least 0.4 at all other stubs.
        const TOUCH: f64 = 0.05;
        let (a, b) = (&self.edges[(h / 2) as usize], &self.edges[(k / 2) as usize]);
        if a.sign == b.sign || a.base.length_hint() >= STUB * b.base.length_hint() {
            return;
        }
        let p = a.base.mid();
        let normal = |h: u32| {
            let f = self.left(h);
            self.surf(f, s).map(|surf| self.normal(f, &surf, p))
        };
        let (Some(n), Some(m)) = (normal(h), normal(h ^ 1)) else { return };
        if n.cross(m).norm() > TOUCH {
            return;
        }
        let (sign, mut base) = (b.sign, b.base.clone());
        if h & 1 == k & 1 {
            // Both leave the same corner, so one of them runs against the other.
            let (c, t0, t1) = super::web::reversed(&base.curve, base.t0, base.t1);
            base = Arc::new(EdgeGeom::new(c, t0, t1));
        }
        let link = &mut self.edges[(h / 2) as usize];
        (link.sign, link.base) = (sign, base);
    }

    /// Whether the faces of a wound have a boundary that goes around them. Only
    /// for faces that can be judged here, the others are checked at the end.
    fn bounded(&self, w: &Wound, s: f64) -> Result<()> {
        for f in self.roots(&w.all) {
            let Some(hs) = self.few_sides(f, MANY_SIDES + 4 * w.stale.len()) else { continue };
            if self.has_more(f) || hs.is_empty() {
                continue;
            }
            let Some(surf) = self.surf(f, s) else { return Err(self.unhealed(f)) };
            let mut seen: SmallVec<[u32; 16]> = SmallVec::new();
            let mut loops = Vec::new();
            for &h in &hs {
                let mut chain = Vec::new();
                let mut k = h;
                while !seen.contains(&k) {
                    seen.push(k);
                    chain.push(self.geom_at(k / 2, s).map(|g| (g, k & 1 == 1)));
                    k = self.next(k);
                }
                if !chain.is_empty() {
                    loops.push(chain.into_iter().collect::<Option<Vec<_>>>());
                }
            }
            let Some(loops) = loops.into_iter().collect::<Option<Vec<_>>>() else { continue };
            if !super::verify::one_region(&surf, self.faces[f as usize].sense, &loops) {
                return Err(self.unhealed(f));
            }
        }
        Ok(())
    }

    /// Places the edges of a wound at `s`. Corners that are still open are left
    /// for later.
    pub fn settle_at(&mut self, w: &mut Wound, s: f64) -> Result<()> {
        w.stale.sort_unstable();
        w.stale.dedup();
        for &e in &w.stale {
            let link = &self.edges[e as usize];
            let open = |v: u32| {
                v != NONE && {
                    let k = &self.verts[v as usize];
                    k.moved && k.turn == UNSEEN
                }
            };
            if !link.live || link.v.into_iter().any(open) {
                continue;
            }
            match self.whole_edge_at(e, s) {
                Ok(g) => {
                    let link = &mut self.edges[e as usize];
                    if link.fresh {
                        link.base = Arc::new(g);
                        link.born = s;
                    }
                }
                Err(flaw) => return Err(self.refusal(e, flaw)),
            }
        }
        Ok(())
    }

    /// Splits a corner whose faces do not meet in one point at `s`.
    fn knit(&mut self, w: &mut Wound, v: u32, star: &Star, s: f64) -> Result<()> {
        let n = star.len();
        let from = self.verts[v as usize].from;
        let faces: SmallVec<[u32; 8]> = star.iter().map(|&h| self.left(h)).collect();
        let lost = DirectError::Unhealed(self.faces[faces[0] as usize].id);
        if n > 24 {
            return Err(lost);
        }
        let region = Aabb::from_points([from]).grow(1.0);
        // Parts of one surface on two sides of the corner become one face. Where two
        // surfaces touch, both have two parts there, and only one of them can.
        let twice = n == 4
            && [0, 1]
                .iter()
                .all(|&i| self.stacked(faces[i], faces[i + 2], &region, s, TOL) == Some(true));
        let first = if twice {
            let id = self.faces[faces[0] as usize].id;
            Some(self.goes_on(star, &faces, from, s).ok_or(DirectError::Ambiguous(id))?)
        } else {
            None
        };
        for i in 0..n {
            for j in i + 1..n {
                let (f, g) = (faces[i], faces[j]);
                if first.is_some_and(|k| (i, j) != (k, k + 2)) {
                    continue;
                }
                if self.stacked(f, g, &region, s, TOL) != Some(true) {
                    continue;
                }
                let next_to = j == i + 1 || (i == 0 && j == n - 1);
                if next_to && f == g {
                    continue;
                }
                w.inner.extend(self.merge_faces(f, g));
                w.faces.push(f);
                self.end_vert(v);
                w.loose.extend(star.iter().map(|&h| (h, from)));
                if !next_to {
                    for part in [i + 1..j + 1, j + 1..n + i + 1] {
                        let half: Star = part.map(|m| star[m % n]).collect();
                        self.wire(&half);
                    }
                }
                return Ok(());
            }
        }
        let surfs: Option<Vec<Surface>> =
            faces.iter().map(|&f| self.surf(f, s).map(|s| s.into_owned())).collect();
        let surfs = surfs.ok_or(lost)?;
        let mut knot = Knitting {
            web: self,
            star,
            faces: &faces,
            surfs: &surfs,
            from,
            s,
            known: HashMap::new(),
            too_many: false,
        };
        let found = knot.split(0, n - 1);
        if knot.too_many {
            return Err(DirectError::Ambiguous(self.faces[faces[0] as usize].id));
        }
        let mut found: Vec<&Split> = found.iter().collect();
        // Splits that differ only in edges without length are the same.
        let mut keys: Vec<Vec<(u8, u8)>> = Vec::new();
        found.retain(|x| {
            let mut key: Vec<_> =
                x.cuts.iter().filter(|c| c.from.dist(c.to) > SHORT).map(|c| c.pair).collect();
            key.sort_unstable();
            let new = !keys.contains(&key);
            if new {
                keys.push(key);
            }
            new
        });
        let signs: SmallVec<[i8; 8]> =
            star.iter().map(|&h| self.edges[(h / 2) as usize].sign).collect();
        let saddle = n == 4 && is_saddle([signs[0], signs[1], signs[2], signs[3]]);
        let next = self.next_edge(w, &faces, |i| knot.normal(i, from));
        let mut good: Vec<(Trial, Wound, i8)> = Vec::new();
        for split in found.iter().copied() {
            let before = w.length();
            self.begin();
            self.stitch(w, v, star, &faces, split, s);
            let more = w.split_off(before);
            let mut own = Wound { stale: more.stale.clone(), ..Default::default() };
            let fits = found.len() < 2 || self.settle_at(&mut own, s).is_ok();
            let done = self.undo();
            if fits {
                good.push((done, more, split.cuts.first().map_or(0, |c| c.sign)));
            }
        }
        if n == 4 && (good.len() > 1 || saddle) {
            match next {
                Next::Sign(sign) => good.retain(|x| x.2 == sign),
                Next::Back if good.len() < 2 => {}
                _ => return Err(DirectError::Ambiguous(self.faces[faces[0] as usize].id)),
            }
        }
        if good.len() > 1 {
            return Err(DirectError::Ambiguous(self.faces[faces[0] as usize].id));
        }
        let (done, more, _) = good.pop().ok_or(lost)?;
        self.redo(done);
        w.append(more);
        Ok(())
    }

    /// Where two surfaces touched, the one that goes on between the two parts of the
    /// other at `s`: 0 or 1, its place in `faces`. `None` when that is not clear.
    ///
    /// Next to a concave edge a face lies outside of the surface of its neighbour, and
    /// next to a convex edge inside of it. The face that goes on is on that side of the
    /// other one in the middle as well.
    fn goes_on(&self, star: &Star, faces: &[u32], from: Point, s: f64) -> Option<usize> {
        let sign = self.edges[(star[0] / 2) as usize].sign;
        let same = star.iter().all(|h| self.edges[(h / 2) as usize].sign == sign);
        if sign.abs() != 1 || !same {
            return None;
        }
        let depth = |i: usize| {
            let (a, b) = (self.surf(faces[i], s)?, self.surf(faces[i + 1], s)?);
            let on = from - a.normal(from) * a.dist(from);
            let side = if self.faces[faces[i + 1] as usize].sense { 1.0 } else { -1.0 };
            Some(-side * f64::from(sign) * b.dist(on))
        };
        match (depth(0)?, depth(1)?) {
            (a, b) if a > SHORT && b < -SHORT => Some(0),
            (a, b) if a < -SHORT && b > SHORT => Some(1),
            _ => None,
        }
    }

    /// What is known about the edge that divides a corner of four faces.
    ///
    /// The two ways to divide it differ by a small tetrahedron between the four
    /// surfaces, and the body before the edit does not say whether that is a
    /// part of it. When all faces are offset outwards it is not, because it lies
    /// farther from the old body than they moved. The same goes for the space
    /// around the body when all are offset inwards. In any other edit the
    /// surfaces keep their roles: where two parts overlap, they still do, and
    /// where two pockets overlap, they do as well. Then the new edge is convex
    /// or concave like the one that vanished, and lies between the other two
    /// faces. When those are the ends of two steps that slide past each other,
    /// they do not meet, and the old edge comes back turned over.
    ///
    /// That there are two answers at most, and that going all outwards or all
    /// inwards settles which, is shown by Aurenhammer and Walzl, "Straight
    /// skeletons and mitered offsets of nonconvex polytopes" (2016). When some
    /// faces go out and others in, both answers are valid and this is a choice.
    fn next_edge(&self, w: &Wound, faces: &[u32], normal: impl Fn(usize) -> Vec3) -> Next {
        let [a, b, c, d] = *faces else { return Next::Unclear };
        let grows = |f: u32, by: f64| match self.faces[f as usize].change {
            Change::Offset(d) => d * by > 0.0,
            _ => false,
        };
        for sign in [-1, 1] {
            if faces.iter().all(|&f| grows(f, -sign as f64)) {
                return Next::Sign(sign);
            }
        }
        for &(sides, sign) in w.gone.iter().rev().filter(|x| x.1.abs() == 1) {
            let [f, g] = sides.map(|f| self.root(f));
            let others = match [f, g] {
                x if x == [a, c] || x == [c, a] => [1, 3],
                x if x == [b, d] || x == [d, b] => [0, 2],
                _ => continue,
            };
            let [n, m] = others.map(&normal);
            return match n.dot(m) {
                _ if n.cross(m).norm() < 1e-6 => Next::Back,
                x if x < -0.9 => Next::Unclear,
                _ => Next::Sign(sign),
            };
        }
        Next::Unclear
    }

    /// Carries out a split of a corner.
    fn stitch(&mut self, w: &mut Wound, v: u32, star: &Star, faces: &[u32], split: &Split, s: f64) {
        let n = faces.len() as u8;
        self.end_vert(v);
        let first = self.edges.len() as u32;
        for c in &split.cuts {
            let d = c.to - c.from;
            let g = match d.try_unit() {
                Some(u) => EdgeGeom::new(Curve::Line { o: c.from, d: u }, 0.0, d.norm()),
                None => EdgeGeom::new(Curve::Line { o: c.from, d: Vec3::X }, 0.0, 0.0),
            };
            let e = self.add_edge(Arc::new(g), c.sign, s);
            self.enter(2 * e + 1, faces[c.pair.1 as usize]);
            self.enter(2 * e, faces[c.pair.0 as usize]);
        }
        // The half edge with face `a` on its right and `b` on its left.
        let side = |a: u8, b: u8| {
            if b == a + 1 || (a == n - 1 && b == 0) {
                return star[b as usize];
            }
            let i = split.cuts.iter().position(|c| c.pair == (a.min(b), a.max(b))).unwrap();
            2 * (first + i as u32) + (a < b) as u32
        };
        for (t, p) in &split.tris {
            let [i, k, j] = *t;
            let g = [side(j, i), side(i, k), side(k, j)];
            let v = self.add_vert(*p, g[0], s);
            self.wire(&g);
            for h in g {
                self.set_end(h ^ 1, v);
                self.renew(w, h / 2);
            }
        }
        for v in self.verts.len() - split.tris.len()..self.verts.len() {
            let p = self.verts[v].from;
            self.verts[v].turn = self.turn_near(v as u32, p, s);
        }
        for (i, c) in split.cuts.iter().enumerate() {
            if c.from.dist(c.to) <= SHORT {
                self.contract(w, first + i as u32, s);
            }
        }
    }
}

/// How the edge that divides a corner of four faces has to be.
#[derive(Clone, Copy, Debug)]
enum Next {
    Sign(i8),
    /// The edge that vanished is the only one there can be.
    Back,
    Unclear,
}

/// Whether convex and concave edges take turns around a corner of four faces.
/// Only then both ways to divide the corner go with the faces around it, which
/// is the smallest unclear case in the paper named at `next_edge`.
pub(super) fn is_saddle([a, b, c, d]: [i8; 4]) -> bool {
    a == c && b == d && a == -b && a.abs() == 1
}

/// Whether two edges cover the same line.
pub(super) fn close_by(g: &EdgeGeom, h: &EdgeGeom) -> bool {
    [0.2, 0.4831, 0.9].iter().all(|w| {
        g.nearest(h.curve.eval(h.t0 + w * (h.t1 - h.t0))).1 < NEAR
            && h.nearest(g.curve.eval(g.t0 + w * (g.t1 - g.t0))).1 < NEAR
    })
}

/// A new edge between two faces that were across from each other.
#[derive(Clone, Debug)]
struct Cut {
    /// Places of the faces around the corner, smaller one first.
    pair: (u8, u8),
    sign: i8,
    from: Point,
    to: Point,
}

/// A way to split a corner into corners of three faces each.
#[derive(Clone, Debug, Default)]
struct Split {
    /// The three faces of each corner in counter-clockwise order.
    tris: Vec<([u8; 3], Point)>,
    cuts: Vec<Cut>,
    /// Signs of the first corner's sides.
    signs: [i8; 2],
}

struct Knitting<'a, 'w> {
    web: &'a Web<'w>,
    star: &'a Star,
    faces: &'a [u32],
    surfs: &'a [Surface],
    from: Point,
    s: f64,
    /// Results of `split`, which asks for the same part again and again.
    known: HashMap<(usize, usize), Rc<Vec<Split>>>,
    /// Whether some ways were left out because there are so many.
    too_many: bool,
}

/// With more ways to split a part of a corner than this, no single one is right.
const WAYS: usize = 200;

impl Knitting<'_, '_> {
    fn normal(&self, i: usize, p: Point) -> Vec3 {
        self.web.normal(self.faces[i], &self.surfs[i], p)
    }

    /// All ways to split the part of the corner from face `i` to face `j`,
    /// starting with the corner at the line between these two.
    fn split(&mut self, i: usize, j: usize) -> Rc<Vec<Split>> {
        if let Some(x) = self.known.get(&(i, j)) {
            return x.clone();
        }
        let out = Rc::new(self.find_splits(i, j));
        self.known.insert((i, j), out.clone());
        out
    }

    fn find_splits(&mut self, i: usize, j: usize) -> Vec<Split> {
        let mut out = Vec::new();
        let whole = i == 0 && j == self.faces.len() - 1;
        let ways = (i + 1..j).flat_map(|k| self.meet([i, k, j]).into_iter().map(move |p| (k, p)));
        for (k, p) in ways.collect::<Vec<_>>() {
            let left = self.beyond(i, k, p);
            if left.is_empty() {
                continue;
            }
            let right = self.beyond(k, j, p);
            for (a, x) in &left {
                for (b, y) in &right {
                    if out.len() >= WAYS {
                        self.too_many = true;
                        return out;
                    }
                    if whole {
                        let last = self.star[0];
                        let sign = self.web.edges[(last / 2) as usize].sign;
                        if !self.reaches(last, p, 0, j) || !self.fits([i, k, j], p, [*a, *b, sign])
                        {
                            continue;
                        }
                    }
                    let mut s = Split { signs: [*a, *b], ..Default::default() };
                    s.tris.push(([i as u8, k as u8, j as u8], p));
                    for z in [x, y].into_iter().flatten() {
                        s.tris.extend(z.tris.iter().copied());
                        s.cuts.extend(z.cuts.iter().cloned());
                    }
                    out.push(s);
                }
            }
        }
        out
    }

    /// What can lie beyond the side between faces `a` and `b` of a corner at
    /// `p`, with the sign of the edge between them.
    fn beyond(&mut self, a: usize, b: usize, p: Point) -> Vec<(i8, Option<Split>)> {
        if b == a + 1 {
            let h = self.star[b];
            let sign = self.web.edges[(h / 2) as usize].sign;
            return if self.reaches(h, p, b, a) { vec![(sign, None)] } else { Vec::new() };
        }
        let mut out = Vec::new();
        for z in self.split(a, b).iter() {
            let ([_, k, _], q) = z.tris[0];
            let d = q - p;
            let way = self.normal(b, p).cross(self.normal(a, p));
            let x = d.dot(way);
            let mut sign = 0;
            if d.norm() > SHORT {
                if x.abs() < 1e-3 * d.norm() * way.norm() || way.norm() < 1e-9 {
                    continue;
                }
                sign = if x > 0.0 { 1 } else { -1 };
            }
            if !self.fits([a, k as usize, b], q, [z.signs[0], z.signs[1], sign]) {
                continue;
            }
            let mut z = z.clone();
            z.cuts.push(Cut { pair: (a as u8, b as u8), sign, from: p, to: q });
            out.push((sign, Some(z)));
        }
        out
    }

    /// Whether the signs of the three edges of a corner go with its normals.
    /// The normals of three convex edges turn counter-clockwise, and so do
    /// those of three concave ones. With edges of both kinds they turn the
    /// other way, or two of the faces would go through each other.
    fn fits(&self, f: [usize; 3], p: Point, signs: [i8; 3]) -> bool {
        let t = super::solve::turn(f.map(|i| self.normal(i, p)));
        let same = signs[0] == signs[1] && signs[1] == signs[2];
        t == 0 || signs.contains(&0) || signs.contains(&CUSP) || (t > 0) == same
    }

    /// Whether a loose edge can start at `p`. Its face on the left is `l`, on
    /// the right `r`.
    fn reaches(&self, h: u32, p: Point, l: usize, r: usize) -> bool {
        let link = &self.web.edges[(h / 2) as usize];
        let v = self.web.end(h);
        let far = &self.web.verts[v as usize];
        if self.star.contains(&(h ^ 1))
            || !far.live
            || (far.moved && far.turn == UNSEEN)
            || !(self.surfs[l].is_plane() && self.surfs[r].is_plane())
        {
            return true;
        }
        let Some(q) = self.web.vertex_at(v, self.s) else { return true };
        let way = self.normal(l, p).cross(self.normal(r, p)) * link.sign as f64;
        let way = if link.sign == 0 { self.web.leaving(h) } else { way };
        (q - p).dot(way) > 0.0
    }

    /// The common points of three faces that are closest to the corner. Where a
    /// plane only just cuts into a round face there are two of them, one on each
    /// side.
    fn meet(&self, f: [usize; 3]) -> SmallVec<[Point; 2]> {
        let s = f.map(|i| &self.surfs[i]);
        if let [Surface::Plane(a), Surface::Plane(b), Surface::Plane(c)] = s {
            return super::solve::three_planes([a, b, c], self.from).into_iter().collect();
        }
        // Sides of the corner along which two surfaces touch.
        let n = self.faces.len();
        let mut touch = [None; 3];
        for (m, t) in touch.iter_mut().enumerate() {
            let (a, b) = (f[(m + 2) % 3], f[m]);
            if (a + 1) % n == b {
                let h = self.star[b];
                if self.web.edges[(h / 2) as usize].sign == 0 {
                    *t = Some(self.web.leaving(h));
                }
            }
        }
        let mut starts: SmallVec<[Point; 8]> = SmallVec::new();
        starts.push(self.from);
        for &h in self.star {
            let g = &self.web.edges[(h / 2) as usize].base;
            // Where a surface touches the line of two others, the search cannot
            // tell from the corner itself which way to go.
            for along in [0.0, 1e-3, 1e-2, 1e-1] {
                let along = if h & 1 == 1 { along } else { 1.0 - along };
                starts.push(g.curve.eval(g.t0 + along * (g.t1 - g.t0)));
            }
        }
        let mut found: SmallVec<[Point; 8]> =
            starts.into_iter().filter_map(|p| super::solve::common_point(&s, &touch, p)).collect();
        found.sort_by(|a, b| a.dist2(self.from).total_cmp(&b.dist2(self.from)));
        let mut out: SmallVec<[Point; 2]> = SmallVec::new();
        for p in found {
            let close = out
                .first()
                .is_none_or(|q| p.dist(self.from) <= 1.5 * q.dist(self.from) && q.dist(p) > SHORT);
            if close && out.len() < 2 {
                out.push(p);
            }
        }
        out
    }
}
