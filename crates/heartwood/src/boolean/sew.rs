//! Builds the result from the fragments that are kept.

use super::arrange::{Arrangement, IdMap, NONE, Piece, find, pair_key};
use super::label::{Keep, SAME, ahead};
use super::loose::{crowded, widened};
use super::split::{Chain, Frags, Halves, round_start, trace};
use super::{BooleanError, Input, Op};
use crate::bvh::Index;
use crate::geom::{Curve, Surface};
use crate::math::Vec3;
use crate::par::{join, map, map_into};
use crate::query::Entity;
use crate::topo::{Body, Edge, EdgeGeom, EdgeId, Face, FaceId, Fin, Loop, LoopChart, VertId};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::TAU;
use std::sync::Arc;

type Fins = SmallVec<[Fin; 8]>;

/// Use of a piece in the result.
#[derive(Clone, Copy)]
struct Use {
    /// The fragment, or `NONE` for a face far from the cut.
    frag: u32,
    fwd: bool,
    /// Index of the fin at the piece, or `NONE`.
    fin: u32,
    edge: EdgeId,
}

/// A loop taken over from an input face.
#[derive(Clone, Copy)]
struct Old {
    frag: u32,
    index: u32,
}

/// A face of the result.
struct Out {
    /// The fragment that gives tag and handle.
    rep: u32,
    /// The fragment that gives surface and orientation.
    like: u32,
    chains: SmallVec<[(Chain, Option<Arc<LoopChart>>); 1]>,
    old: SmallVec<[Old; 2]>,
    /// The fragments that became this face.
    parts: SmallVec<[u32; 2]>,
}

/// Fragments that become one face although their surfaces differ a little.
struct Group {
    /// One fragment of each face.
    faces: SmallVec<[u32; 4]>,
    /// The one whose surface they all get, and how far they are from it.
    like: u32,
    off: f64,
}

struct Sew<'a> {
    ar: Arrangement<'a>,
    fr: Frags,
    keep: Keep,
    op: Op,
    uses: Vec<SmallVec<[Use; 4]>>,
    gone: Vec<bool>,
    body: Body,
    /// The result started as a copy of the first body.
    based: bool,
    node_vert: Vec<VertId>,
    edge_map: [IdMap<u32, EdgeId>; 2],
    /// Vertices of the first body where an edge ended and no longer does.
    left: Vec<VertId>,
    vert_map: [IdMap<u32, VertId>; 2],
    /// Edges and vertices of the result that reach farther than they did before,
    /// each with the edge of an input that this comes from, and which input.
    grown: Vec<(Entity, Option<(u8, EdgeId)>)>,
}

pub fn sew(ar: Arrangement, fr: Frags, keep: Keep, op: Op) -> Result<Body, BooleanError> {
    let based = op != Op::Intersect;
    let mut s = Sew {
        uses: Vec::new(),
        gone: vec![false; ar.pieces.len()],
        body: if based { ar.bodies[0].clone() } else { Body::new() },
        based,
        node_vert: Vec::new(),
        edge_map: Default::default(),
        left: Vec::new(),
        vert_map: Default::default(),
        grown: Vec::new(),
        ar,
        fr,
        keep,
        op,
    };
    let numbers: Vec<u32> = (0..s.ar.pieces.len() as u32).collect();
    s.uses = map(&numbers, 40, |&p| s.uses_of(p as usize));
    if s.uses.iter().any(|u| u.iter().filter(|u| u.fwd).count() * 2 != u.len()) {
        return Err(BooleanError::Open);
    }
    let mut outs = s.merge_faces()?;
    s.merge_pieces(&mut outs);
    if s.ar.loose {
        s.widen_pieces(&mut outs);
    }
    s.make_edges()?;
    s.build(outs)?;
    // Freeing the working data takes about as long as the new index.
    let Sew { mut body, ar, fr, uses, grown, .. } = s;
    let ns = 300 * uses.len();
    join(ns, || Index::refresh(&mut body), || drop((ar, fr, uses)));
    match grown.into_iter().find(|&(x, _)| crowded(&body, x)) {
        Some((_, Some((of, e)))) => Err(BooleanError::TooWide(Input::of(of), e)),
        Some((_, None)) => Err(BooleanError::Crowded),
        None => Ok(body),
    }
}

impl Sew<'_> {
    /// Orientation of a face that is far from the cut, if it is kept.
    fn far(&self, side: usize) -> Option<bool> {
        match (self.op, side) {
            (Op::Union, _) | (Op::Subtract, 0) => Some(false),
            _ => None,
        }
    }

    fn uses_of(&self, p: usize) -> SmallVec<[Use; 4]> {
        let piece = &self.ar.pieces[p];
        let mut out: SmallVec<[Use; 4]> = SmallVec::new();
        let edge = EdgeId::NONE;
        if let Some(of) = self.fr.of_fin.get(p) {
            for (i, f) in piece.fins.iter().enumerate() {
                if of[i] != NONE
                    && let Some(flip) = self.keep[of[i] as usize]
                {
                    out.push(Use { frag: of[i], fwd: f.fwd != flip, fin: i as u32, edge });
                }
            }
        }
        // Faces that took no part because they are away from the other body.
        for s in 0..2 {
            if piece.src[s].is_none() {
                continue;
            }
            for u in &self.ar.bodies[s].edge(piece.src[s]).uses {
                if self.ar.face_ix[s].contains_key(&u.face.0) {
                    continue;
                }
                let frag = self.fr.whole[s].get(&u.face.0).copied().unwrap_or(NONE);
                let flip = if frag == NONE { self.far(s) } else { self.keep[frag as usize] };
                if let Some(flip) = flip {
                    out.push(Use { frag, fwd: u.fwd != flip, fin: NONE, edge });
                }
            }
        }
        out
    }

    /// Decides which fragments become one face, and collects the loops of
    /// every face of the result that is not simply an untouched input face.
    fn merge_faces(&mut self) -> Result<Vec<Out>, BooleanError> {
        let n = self.fr.frags.len();
        let mut up: Vec<u32> = (0..n as u32).collect();
        // Old loops that contain a piece that disappears, by fragment.
        let mut open: IdMap<u32, SmallVec<[u32; 2]>> = Default::default();
        let note = |s: &Self, p: usize, u: Use, open: &mut IdMap<u32, SmallVec<[u32; 2]>>| {
            let fin = s.ar.pieces[p].fins[u.fin as usize];
            if fin.inner {
                return;
            }
            let l = s.ar.faces[fin.face as usize].loop_of(fin.edge);
            let l = l.expect("edge of a face is in one of its loops");
            let fr = &s.fr.frags[u.frag as usize];
            if fr.whole || fr.old.binary_search(&l).is_ok() {
                let list = open.entry(u.frag).or_default();
                if !list.contains(&l) {
                    list.push(l);
                }
            }
        };
        let mut groups: IdMap<u32, Group> = Default::default();
        // Fragments on both sides of a piece, and which of its uses they are.
        let mut pairs: Vec<(u32, u32, u32)> = Vec::new();
        for p in 0..self.uses.len() {
            // Where more than two faces meet, a face can go on past the piece
            // while others only touch it there.
            let here = match self.uses[p].len() {
                0 => continue,
                2 => smallvec![(0, 1)],
                _ => self.wedges(p),
            };
            for (i, j) in here {
                let (a, b) = (self.uses[p][i], self.uses[p][j]);
                if a.fin == NONE || b.fin == NONE {
                    continue;
                }
                pairs.push((p as u32, i as u32, j as u32));
                let face = |u: Use| self.ar.pieces[p].fins[u.fin as usize].face;
                if self.goes_on(face(a), face(b)) {
                    let (x, y) = (find(&mut up, a.frag), find(&mut up, b.frag));
                    if x != y && (self.ar.unlike.is_empty() || self.unite(&mut groups, x, y)) {
                        up[x.max(y) as usize] = x.min(y);
                    }
                }
            }
        }
        // Two faces of one body can become one through a third, so look at the
        // pieces only now.
        let mut pairs = pairs.into_iter().peekable();
        for p in 0..self.uses.len() {
            let mut healed: SmallVec<[usize; 4]> = SmallVec::new();
            while let Some((_, i, j)) = pairs.next_if(|x| x.0 == p as u32) {
                let (a, b) = (self.uses[p][i as usize], self.uses[p][j as usize]);
                if find(&mut up, a.frag) == find(&mut up, b.frag) {
                    healed.extend([i as usize, j as usize]);
                    [a, b].into_iter().for_each(|u| note(self, p, u, &mut open));
                }
            }
            if !healed.is_empty() {
                let mut i = 0;
                self.uses[p].retain(|_| {
                    i += 1;
                    !healed.contains(&(i - 1))
                });
                self.gone[p] = self.uses[p].is_empty();
            }
            if self.uses[p].len() > 2 && self.based {
                // Two pairs of faces get an edge each, so a face of the first
                // body can need another edge than it had.
                for u in self.uses[p].clone() {
                    if u.fin != NONE && self.fr.frags[u.frag as usize].side == 0 {
                        note(self, p, u, &mut open);
                    }
                }
            }
        }
        let mut members: IdMap<u32, SmallVec<[u32; 4]>> = Default::default();
        let mut roots: Vec<u32> = Vec::new();
        for k in 0..n as u32 {
            if self.keep[k as usize].is_some() {
                let r = find(&mut up, k);
                let list = members.entry(r).or_default();
                if list.is_empty() {
                    roots.push(r);
                }
                list.push(k);
            }
        }
        let mut outs = Vec::with_capacity(roots.len());
        for r in roots {
            let list = &members[&r];
            let merged = list.len() > 1 || open.contains_key(&r);
            let first = &self.fr.frags[r as usize];
            if !merged && first.whole && self.based && first.side == 0 {
                // Stays as it is.
                continue;
            }
            // A closed cut within one fragment can vanish as well.
            let flip = self.keep[r as usize].unwrap();
            let lost = |&(p, fwd): &(u32, bool)| !self.has_use(p, fwd != flip, r);
            let healed = !merged && first.loops.iter().flatten().any(lost);
            let like = groups.get(&r).map_or(r, |g| g.like);
            let mut out =
                Out { rep: r, like, chains: smallvec![], old: smallvec![], parts: smallvec![r] };
            if !merged && !healed {
                let first = &mut self.fr.frags[r as usize];
                let count = self.ar.bodies[first.side as usize].face(first.id).loops.len() as u32;
                let charts = std::mem::take(&mut first.charts);
                for (c, lc) in first.loops.iter().zip(charts) {
                    out.chains.push(if flip { (reversed(c), None) } else { (c.clone(), Some(lc)) });
                }
                if first.whole {
                    out.old = (0..count).map(|index| Old { frag: r, index }).collect();
                } else {
                    // The list stays, as faces that come later look their neighbours
                    // up in it.
                    out.old = first.old.iter().map(|&index| Old { frag: r, index }).collect();
                }
                outs.push(out);
                continue;
            }
            let list = list.clone();
            let mut halves = Halves::new();
            for &k in &list {
                let flip = self.keep[k as usize].unwrap();
                let (side, id, whole) = {
                    let f = &self.fr.frags[k as usize];
                    (f.side as usize, f.id, f.whole)
                };
                let from = halves.len();
                for &(p, fwd) in self.fr.frags[k as usize].loops.iter().flatten() {
                    halves.push((p, fwd != flip));
                }
                let face = self.ar.bodies[side].face(id);
                let opened = open.get(&k).cloned().unwrap_or_default();
                for &l in &opened {
                    for fin in face.loops[l as usize].iter() {
                        for (p, fwd) in self.pieces_of(side, *fin, k) {
                            halves.push((p, fwd != flip));
                        }
                    }
                }
                let mut i = 0;
                halves.retain(|h| {
                    i += 1;
                    i <= from || self.has_use(h.0, h.1, k)
                });
                let rest: Vec<u32> = if whole {
                    (0..face.loops.len() as u32).collect()
                } else {
                    self.fr.frags[k as usize].old.clone()
                };
                out.old.extend(
                    rest.into_iter()
                        .filter(|l| !opened.contains(l))
                        .map(|index| Old { frag: k, index }),
                );
            }
            let f = &self.fr.frags[r as usize];
            let face = self.ar.bodies[f.side as usize].face(f.id);
            let sense = face.sense != self.keep[r as usize].unwrap();
            let chains =
                trace(&self.ar, &face.surface, sense, &halves)
                    .ok_or_else(|| f.fails(BooleanError::Trace))?;
            out.chains = chains.into_iter().map(|c| (c, None)).collect();
            out.parts = list.iter().copied().collect();
            outs.push(out);
        }
        Ok(outs)
    }

    /// Whether two faces at a piece are one face of the result.
    fn goes_on(&self, a: u32, b: u32) -> bool {
        let (x, y) = (&self.ar.faces[a as usize], &self.ar.faces[b as usize]);
        let key = if x.side == 0 { pair_key(a, b) } else { pair_key(b, a) };
        a == b
            || (x.side != y.side
                && self.ar.same.contains_key(&key)
                && !self.ar.apart.contains_key(&key))
    }

    /// Joins two groups, named by their first fragments, if one surface can carry
    /// all their faces. It is the one that is nearest to them, so that nothing
    /// moves farther than it has to.
    fn unite(&self, groups: &mut IdMap<u32, Group>, x: u32, y: u32) -> bool {
        let face = |k: u32| {
            let f = &self.fr.frags[k as usize];
            self.ar.face_ix[f.side as usize][&f.id.0]
        };
        let mut take = |k: u32| {
            groups.remove(&k).unwrap_or_else(|| Group { faces: smallvec![k], like: k, off: 0.0 })
        };
        let (mut g, mut h) = (take(x.min(y)), take(x.max(y)));
        if self.ar.loose {
            // What is loose has room for more than one surface. The largest face keeps
            // its own, so that the least moves.
            let size = |g: &Group| self.ar.faces[face(g.like) as usize].bbox.diagonal();
            let fits = |g: &Group, h: &Group| {
                h.faces.iter().all(|&k| self.ar.fits(face(k), face(g.like)))
            };
            let second = size(&h) > size(&g);
            let [first, last] = if second { [&h, &g] } else { [&g, &h] };
            let like = match (fits(first, last), fits(last, first)) {
                (true, _) => first.like,
                (_, true) => last.like,
                _ => {
                    groups.extend([(x.min(y), g), (x.max(y), h)]);
                    return false;
                }
            };
            g.like = like;
            h.faces.retain(|k| g.faces.iter().all(|&j| face(j) != face(*k)));
            g.faces.extend(h.faces);
            groups.insert(x.min(y), g);
            return true;
        }
        // How far both are from the surface of the first, up to `most`.
        let off = |g: &Group, h: &Group, most: f64| {
            h.faces.iter().fold(g.off, |off, &k| {
                if off > most { off } else { off.max(self.ar.stray(face(k), face(g.like))) }
            })
        };
        let first = off(&g, &h, crate::TOL);
        let second = off(&h, &g, first.min(crate::TOL));
        if first.min(second) > crate::TOL {
            groups.extend([(x.min(y), g), (x.max(y), h)]);
            return false;
        }
        if second < first {
            g.like = h.like;
        }
        g.off = first.min(second);
        h.faces.retain(|k| g.faces.iter().all(|&j| face(j) != face(*k)));
        g.faces.extend(h.faces);
        groups.insert(x.min(y), g);
        true
    }

    /// Whether a fragment still has a piece in its boundary.
    fn has_use(&self, p: u32, fwd: bool, frag: u32) -> bool {
        self.uses[p as usize].iter().any(|u| u.frag == frag && u.fwd == fwd)
    }

    /// Pieces of a fin in its direction, made if the edge has none yet.
    fn pieces_of(&mut self, side: usize, fin: Fin, frag: u32) -> SmallVec<[(u32, bool); 4]> {
        let list = match self.ar.edge_ix[side].get(&fin.edge.0) {
            Some(&e) => self.ar.edges[e as usize].pieces.clone(),
            None => {
                let p = self.ar.keep_edge(side, fin.edge);
                // Both faces of a far edge are whole or keep the loop.
                let fins = &self.ar.pieces[p as usize].fins;
                let of =
                    fins.iter()
                        .map(|f| {
                            if f.fwd == fin.fwd { frag } else { self.owner(f.face, side, fin.edge) }
                        })
                        .collect();
                self.fr.of_fin.push(of);
                let u = self.uses_of(p as usize);
                self.uses.push(u);
                self.gone.push(false);
                smallvec![(p, true)]
            }
        };
        list.into_iter().map(|(p, dir)| (p, dir == fin.fwd)).collect()
    }

    /// Fragment of a face that has the loop with an uncut edge.
    fn owner(&self, x: u32, side: usize, e: EdgeId) -> u32 {
        let range = self.fr.first[x as usize]..self.fr.first[x as usize + 1];
        if range.len() == 1 {
            return range.start;
        }
        debug_assert_eq!(self.ar.faces[x as usize].side as usize, side);
        let l = self.ar.faces[x as usize].loop_of(e);
        range
            .into_iter()
            .find(|&k| l.is_some_and(|l| self.fr.frags[k as usize].old.binary_search(&l).is_ok()))
            .unwrap_or(NONE)
    }

    /// Joins pieces at nodes where nothing else ends any more.
    fn merge_pieces(&mut self, outs: &mut [Out]) {
        let mut passes: IdMap<u32, SmallVec<[(u32, u32); 4]>> = Default::default();
        for (c, _) in outs.iter().flat_map(|o| &o.chains) {
            for i in 0..c.len() {
                let ((p, fwd), (q, _)) = (c[i], c[(i + 1) % c.len()]);
                let k = self.ar.pieces[p as usize].n[fwd as usize];
                if k != NONE {
                    passes.entry(k).or_default().push((p, q));
                }
            }
        }
        let src: Vec<[EdgeId; 2]> = self.ar.pieces.iter().map(|p| p.src).collect();
        let mut up: Vec<u32> = (0..self.ar.pieces.len() as u32).collect();
        let mut nodes: Vec<u32> = passes
            .iter()
            .filter(|(_, v)| v.len() == 2 && (v[0] == v[1] || v[0] == (v[1].1, v[1].0)))
            .map(|(&k, _)| k)
            .collect();
        nodes.sort_unstable();
        let mut merged = false;
        let mut dirty: Vec<u32> = Vec::new();
        for k in nodes {
            let (p, q) = passes[&k][0];
            // An input vertex between two edges of one body stays.
            let known = (0..2).any(|s| {
                let (a, b) = (src[p as usize][s], src[q as usize][s]);
                a.is_some() && b.is_some() && a != b
            });
            if known || self.uses[p as usize].len() != 2 || self.uses[q as usize].len() != 2 {
                continue;
            }
            let (p, q) = (find(&mut up, p), find(&mut up, q));
            if p == q {
                if self.close_ring(p, k) {
                    dirty.push(p);
                }
            } else if let Some((keep, drop)) = self.join(p, q, k) {
                up[drop as usize] = keep;
                self.gone[drop as usize] = true;
                merged = true;
                dirty.push(keep);
            }
        }
        dirty.sort_unstable();
        dirty.dedup();
        for &p in &dirty {
            if !self.gone[p as usize] {
                self.restore(p);
            }
        }
        for (c, lc) in outs.iter_mut().flat_map(|o| &mut o.chains) {
            if c.iter().any(|h| dirty.binary_search(&h.0).is_ok()) {
                *lc = None;
            }
            if merged {
                let gone = &self.gone;
                c.retain(|h| !gone[h.0 as usize]);
            }
        }
    }

    /// Turns a closed piece with a single node into a ring.
    fn close_ring(&mut self, p: u32, k: u32) -> bool {
        let piece = &mut self.ar.pieces[p as usize];
        let g = &piece.geom;
        let whole = g.curve.period().is_some_and(|t| (g.t1 - g.t0 - t).abs() < 1e-6 * t);
        if !whole || piece.n != [k, k] {
            return false;
        }
        piece.n = [NONE; 2];
        true
    }

    /// Joins two pieces that continue each other at node `k`. Returns the
    /// piece that stays and the one that goes.
    fn join(&mut self, p: u32, q: u32, k: u32) -> Option<(u32, u32)> {
        let tol = self.ar.tol;
        let (a, b) = (&self.ar.pieces[p as usize], &self.ar.pieces[q as usize]);
        let same_src = (0..2).any(|s| a.src[s].is_some() && a.src[s] == b.src[s])
            && same_range(&a.geom.curve, &b.geom.curve);
        let size = |x: &Piece| x.geom.bbox.diagonal();
        // The longer piece gives the better curve.
        let (p, q, a, b) = if size(a) >= size(b) { (p, q, a, b) } else { (q, p, b, a) };
        let (ea, eb) = ((a.n[1] == k) as usize, (b.n[1] == k) as usize);
        let (ga, gb) = (&a.geom, &b.geom);
        let far = b.n[1 - eb];
        let far_p = if eb == 1 { gb.start() } else { gb.end() };
        let (t0, t1);
        if same_src {
            let d = gb.t1 - gb.t0;
            (t0, t1) = if ea == 1 { (ga.t0, ga.t1 + d) } else { (ga.t0 - d, ga.t1) };
        } else {
            let alike = matches!(
                (&ga.curve, &gb.curve),
                (Curve::Line { .. }, Curve::Line { .. })
                    | (Curve::Circle { .. }, Curve::Circle { .. })
                    | (Curve::Ellipse { .. }, Curve::Ellipse { .. })
            );
            if !alike {
                return None;
            }
            for w in [0.0, 0.27, 0.61, 1.0] {
                let x = gb.curve.eval(gb.t0 + w * (gb.t1 - gb.t0));
                if ga.curve.eval(ga.curve.project(x, ga.t0)).dist(x) > 2.0 * tol {
                    return None;
                }
            }
            // They have to continue, not fold back.
            let out = |g: &EdgeGeom, end: usize| {
                if end == 0 { g.curve.d1(g.t0).1 } else { -g.curve.d1(g.t1).1 }
            };
            if out(ga, ea).dot(out(gb, eb)) > 0.0 {
                return None;
            }
            let period = ga.curve.period().unwrap_or(0.0);
            let eps = 1e-9 * period;
            (t0, t1) = if ea == 1 {
                (ga.t0, ga.curve.project(far_p, ga.t1 + eps))
            } else {
                (ga.curve.project(far_p, ga.t0 - period - eps), ga.t1)
            };
        }
        if t1 <= t0 {
            return None;
        }
        let gap = ga.gap.max(gb.gap);
        let geom = Arc::new(EdgeGeom::new(ga.curve.clone(), t0, t1).with_gap(gap));
        let src = [0, 1].map(|s| if a.src[s] == b.src[s] { a.src[s] } else { EdgeId::NONE });
        let piece = &mut self.ar.pieces[p as usize];
        piece.geom = geom;
        piece.n[ea] = far;
        piece.src = src;
        piece.whole = [EdgeId::NONE; 2];
        Some((p, q))
    }

    /// Gives a piece that is an input edge again its old geometry and handle.
    fn restore(&mut self, p: u32) {
        let piece = &mut self.ar.pieces[p as usize];
        for s in 0..2 {
            let e = piece.src[s];
            if e.is_none() {
                continue;
            }
            let edge = self.ar.bodies[s].edge(e);
            let g = &edge.geom;
            let span = g.t1 - g.t0;
            // A closed edge that was cut elsewhere now starts at that cut.
            let moved = piece.n[0] != NONE && g.start().dist(piece.geom.start()) > self.ar.tol;
            if edge.is_ring() == (piece.n[0] == NONE)
                && !moved
                && same_range(&g.curve, &piece.geom.curve)
                && (piece.geom.t1 - piece.geom.t0 - span).abs() < 1e-9 * span
            {
                piece.geom = g.clone();
                piece.whole[s] = e;
                return;
            }
        }
    }

    /// Notes how far a piece is from faces that it did not belong to before: the
    /// face it was imprinted on, the faces of the other edge it stands for, and
    /// faces that have become one with a face on nearly the same surface.
    fn widen_pieces(&mut self, outs: &mut [Out]) {
        // The fragment whose surface each fragment gets.
        let mut like: Vec<u32> = (0..self.fr.frags.len() as u32).collect();
        for o in outs.iter() {
            o.parts.iter().for_each(|&k| like[k as usize] = o.like);
        }
        let mut wide: IdMap<u32, ()> = Default::default();
        for p in 0..self.uses.len() {
            if self.gone[p] {
                continue;
            }
            let piece = &self.ar.pieces[p];
            // The body that the curve comes from. A cut is on both of its faces.
            let from = (0..2).find(|&s| piece.src[s].is_some());
            let mut most = 0.0f64;
            for u in self.uses[p].iter().filter(|u| u.fin != NONE) {
                let fin = piece.fins[u.fin as usize];
                let f = &self.fr.frags[u.frag as usize];
                let l = &self.fr.frags[like[u.frag as usize] as usize];
                let new = from.is_some_and(|s| fin.inner || s != f.side as usize);
                if new || (f.side, f.id) != (l.side, l.id) {
                    let face = self.ar.bodies[l.side as usize].face(l.id);
                    most = most.max(piece.geom.off(&face.surface));
                }
            }
            if let Some(g) = widened(&piece.geom, most) {
                self.ar.pieces[p].geom = g;
                wide.insert(p as u32, ());
            }
        }
        for (c, lc) in outs.iter_mut().flat_map(|o| &mut o.chains) {
            if c.iter().any(|h| wide.contains_key(&h.0)) {
                *lc = None;
            }
        }
    }

    /// The same for the edges of a loop that nothing touched, when its face takes
    /// on the surface `s`. `names` are the edges of the loop in the body on this side.
    fn widen_loop(&mut self, l: &Loop, side: u8, names: &[EdgeId], s: &Surface) {
        for (fin, &name) in l.iter().zip(names) {
            let geom = &self.body.edge(fin.edge).geom;
            if let Some(g) = widened(geom, geom.off(s)) {
                self.body.widen_edge(fin.edge, g);
                self.grown.push((Entity::Edge(fin.edge), Some((side, name))));
            }
        }
    }

    /// Gives every used piece its edge, or two edges where four faces meet.
    fn make_edges(&mut self) -> Result<(), BooleanError> {
        self.node_vert = vec![VertId::NONE; self.ar.nodes.len()];
        for p in 0..self.uses.len() {
            if self.gone[p] || self.uses[p].is_empty() {
                continue;
            }
            // Without a fin in the result here, the edge is far from the cut
            // and stays as it is.
            let known = if self.based { self.ar.pieces[p].whole[0] } else { EdgeId::NONE };
            let count = self.uses[p].len();
            if count == 2 {
                let e = self.edge_for(p, known)?;
                self.uses[p].iter_mut().for_each(|u| u.edge = e);
                continue;
            }
            let wedges = self.wedges(p);
            if 2 * wedges.len() != count {
                return Err(BooleanError::Open);
            }
            for (k, (i, j)) in wedges.into_iter().enumerate() {
                let e = self.edge_for(p, if k == 0 { known } else { EdgeId::NONE })?;
                self.uses[p][i].edge = e;
                self.uses[p][j].edge = e;
            }
        }
        Ok(())
    }

    /// Pairs the uses of a piece that bound the same wedge of material.
    ///
    /// Where a solid touches itself along a line, four faces meet there, and
    /// they could be paired around the material or around the empty space. The
    /// kernel always pairs them around the material: two blocks that share only
    /// an edge stay two lumps with an edge each, and a wall that is cut to
    /// nothing along a line falls into two walls. That depends on the solid
    /// alone, so it comes out the same whatever the order of the operands and
    /// of the steps before. A point where a solid touches itself has a single
    /// vertex, for the same reason.
    ///
    /// There is one exception. An edge of a body that is cut away, at which no face
    /// changes, keeps its pairs, and these now go around the empty space. To find such
    /// edges, every edge would have to be visited. Both ways bound the same solid, and
    /// only the number of shells around holes can differ.
    fn wedges(&self, p: usize) -> SmallVec<[(usize, usize); 2]> {
        let piece = &self.ar.pieces[p];
        let (m, d) = piece.geom.curve.d1(piece.geom.mid_param());
        let t = d.unit();
        let mut base = Vec3::ZERO;
        // Angle, whether material lies ahead, the use, its face and the
        // direction into it.
        type Sheet<'a> = (f64, bool, usize, &'a Face, Vec3);
        let mut list: SmallVec<[Sheet; 4]> = SmallVec::new();
        for (i, u) in self.uses[p].iter().enumerate() {
            let (side, id) = if u.fin != NONE {
                let f = &self.ar.faces[piece.fins[u.fin as usize].face as usize];
                (f.side as usize, f.id)
            } else {
                let s = piece.src[0].is_none() as usize;
                let e = self.ar.bodies[s].edge(piece.src[s]);
                (s, e.uses[(e.uses[0].fwd != u.fwd) as usize].face)
            };
            let flip = u.frag != NONE && self.keep[u.frag as usize] == Some(true);
            let face = self.ar.bodies[side].face(id);
            let n = face.normal(m) * if flip { -1.0 } else { 1.0 };
            let into = n.cross(if u.fwd { t } else { -t });
            if i == 0 {
                base = into;
            }
            let mut a = crate::math::atan2(into.dot(t.cross(base)), into.dot(base));
            if a < -1e-9 {
                a += TAU;
            }
            list.push((a, t.cross(into).dot(n) < 0.0, i, face, into));
        }
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        let angles: SmallVec<[f64; 4]> = list.iter().map(|x| x.0).collect();
        list.rotate_left(round_start(&angles));
        let n = list.len();
        // Faces that leave the edge in the same direction are in the order in
        // which they curve apart.
        let at = |i: usize| (list[i].3, list[i].4);
        let reach = |i: usize, j: usize| {
            let fin = |i: usize| piece.fins.get(self.uses[p][list[i].2].fin as usize);
            match (fin(i), fin(j)) {
                (Some(f), Some(g)) => self.ar.meet_again(piece, list[i].4, f.face, g.face),
                _ => f64::INFINITY,
            }
        };
        let mut order: SmallVec<[usize; 4]> = (0..n).collect();
        for _ in 0..n {
            for j in 1..n {
                let (x, y) = (order[j - 1], order[j]);
                let close = crate::math::angle_diff(list[y].0, list[x].0).abs() < SAME;
                let turned = || ahead(piece, at(x), at(y), reach(x, y), self.ar.tol) == Some(false);
                if close && turned() {
                    order.swap(j - 1, j);
                }
            }
        }
        // A face can also run past the piece without a cut. It is not in the
        // list, so what starts a wedge and what ends it need not be neighbours,
        // but they still match like brackets. Without such a face they have to
        // alternate.
        let of = self.fr.of_fin.get(p);
        let goes_past = |of: &[u32]| (0..of.len()).any(|i| of[i] == NONE && piece.fins[i].inner);
        let past = of.is_some_and(|of| goes_past(of));
        let starts = |i: usize| list[order[i % n]].1;
        let mut out: SmallVec<[(usize, usize); 2]> = SmallVec::new();
        if !past && (0..n).any(|i| starts(i) == starts(i + 1)) {
            return out;
        }
        let (mut open, mut late) = (SmallVec::<[usize; 4]>::new(), SmallVec::<[usize; 4]>::new());
        for &i in &order {
            match list[i].1 {
                true => open.push(list[i].2),
                false => match open.pop() {
                    Some(j) => out.push((j, list[i].2)),
                    None => late.push(list[i].2),
                },
            }
        }
        // The rest closes across the start of the round.
        out.extend(late.into_iter().filter_map(|i| Some((open.pop()?, i))));
        // The pair with a face that took no part keeps the edge it had.
        out.sort_by_key(|&(i, j)| [i, j].iter().all(|&k| self.uses[p][k].fin != NONE));
        out
    }

    fn edge_for(&mut self, p: usize, known: EdgeId) -> Result<EdgeId, BooleanError> {
        let n = self.ar.pieces[p].n;
        let v = n.map(|k| if k == NONE { VertId::NONE } else { self.vert_at(k) });
        let geom = self.ar.pieces[p].geom.clone();
        // The input edge that the piece is part of, and what it said of itself.
        let src = self.ar.pieces[p].src;
        let from = || [0u8, 1].into_iter().zip(src).find(|e| e.1.is_some());
        let grows = geom.gap > 0.0 && {
            let gap = |s: usize| match src[s].is_some() {
                true => self.ar.bodies[s].edge(src[s]).geom.gap,
                false => 0.0,
            };
            geom.gap > gap(0).max(gap(1))
        };
        for (i, q) in [geom.start(), geom.end()].into_iter().enumerate() {
            let v = v[i];
            if v.is_some() {
                let old = *self.body.vertex(v);
                let d = old.p.dist(q);
                // The vertex and the end of the curve are both within the reach
                // of the node, and a curve that was joined to another may have
                // moved by a few tolerances.
                let node = &self.ar.nodes[n[i] as usize];
                let own = |s: usize| self.ar.bodies[s].get_vertex(node.vert[s]).map_or(0.0, |v| v.tol);
                if d > 2.0 * node.tol + 10.0 * self.ar.tol + own(0).max(own(1)) + geom.gap {
                    return Err(BooleanError::Open);
                }
                if d > old.tol.max(0.1 * crate::TOL) {
                    self.body.widen_vertex(v, d * (1.0 + 1e-9));
                    if d > crate::TOL {
                        self.grown.push((Entity::Vertex(v), from()));
                    }
                }
            }
        }
        if known.is_some() {
            let old = self.body.edge(known).v;
            if old != v {
                self.left.extend(old);
                self.body.set_ends(known, v);
            }
            if grows {
                self.grown.push((Entity::Edge(known), from()));
            }
            if geom.gap > 0.0 && geom.gap > self.body.edge(known).geom.gap {
                self.body.widen_edge(known, geom);
            }
            return Ok(known);
        }
        let e = self.body.add_edge(geom, v);
        if grows {
            self.grown.push((Entity::Edge(e), from()));
        }
        Ok(e)
    }

    fn vert_at(&mut self, k: u32) -> VertId {
        if self.node_vert[k as usize].is_none() {
            let node = &self.ar.nodes[k as usize];
            self.node_vert[k as usize] = if self.based && node.vert[0].is_some() {
                node.vert[0]
            } else {
                self.body.add_vertex(node.p)
            };
        }
        self.node_vert[k as usize]
    }

    /// Edge in the result for a fin of an untouched loop.
    fn map_fin(&mut self, side: usize, fin: Fin, frag: u32, flip: bool) -> Fin {
        if let Some(&e) = self.ar.edge_ix[side].get(&fin.edge.0)
            && let [(p, dir)] = self.ar.edges[e as usize].pieces[..]
        {
            let fwd = (fin.fwd == dir) != flip;
            let u = self.uses[p as usize].iter().find(|u| u.frag == frag && u.fwd == fwd);
            if let Some(u) = u {
                return Fin { edge: u.edge, fwd };
            }
        }
        let fwd = fin.fwd != flip;
        if side == 0 && self.based {
            return Fin { edge: fin.edge, fwd };
        }
        if let Some(&edge) = self.edge_map[side].get(&fin.edge.0) {
            return Fin { edge, fwd };
        }
        let e = self.ar.bodies[side].edge(fin.edge);
        let v = e.v.map(|v| if v.is_none() { v } else { self.map_vert(side, v) });
        let edge = self.body.add_edge(e.geom.clone(), v);
        self.edge_map[side].insert(fin.edge.0, edge);
        Fin { edge, fwd }
    }

    /// A loop of the second body with its old layout, unless an edge gave way to
    /// one of the first body: that one has parameters of its own.
    fn with_layout(&self, v: Fins, old: &Arc<LoopChart>) -> Loop {
        let geom = |x: &Fin| self.body.get_edge(x.edge).map(|e| &e.geom);
        let same = old.is_of(v.iter().map(geom));
        Loop::with_chart(v, same.then(|| old.clone()))
    }

    fn map_vert(&mut self, side: usize, v: VertId) -> VertId {
        if let Some(&k) = self.ar.vert_node[side].get(&v.0) {
            return self.vert_at(k);
        }
        let old = *self.ar.bodies[side].vertex(v);
        let body = &mut self.body;
        *self.vert_map[side].entry(v.0).or_insert_with(|| body.add_vertex_tol(old.p, old.tol))
    }

    fn build(&mut self, outs: Vec<Out>) -> Result<(), BooleanError> {
        self.node_vert.resize(self.ar.nodes.len(), VertId::NONE);
        // Faces of the first body that change or go.
        let mut lost: Vec<FaceId> = Vec::new();
        let mut keeper: IdMap<u32, u32> = Default::default();
        if self.based {
            for f in self.fr.frags.iter().filter(|f| f.side == 0) {
                if lost.last() != Some(&f.id) {
                    lost.push(f.id);
                }
            }
            lost.sort_unstable();
            lost.dedup();
            // The part with the most old loops keeps the handle.
            for (i, o) in outs.iter().enumerate() {
                let f = &self.fr.frags[o.rep as usize];
                if f.side == 0 {
                    let best = keeper.entry(f.id.0).or_insert(i as u32);
                    if outs[*best as usize].old.len() < o.old.len() {
                        *best = i as u32;
                    }
                }
            }
            // Untouched faces stay out of this.
            let mut used = vec![false; self.fr.frags.len()];
            outs.iter().flat_map(|o| &o.parts).for_each(|&k| used[k as usize] = true);
            let stay: IdMap<u32, ()> = (0..used.len())
                .filter(|&k| !used[k] && self.fr.frags[k].side == 0 && self.fr.frags[k].whole)
                .filter(|&k| self.keep[k].is_some())
                .map(|k| (self.fr.frags[k].id.0, ()))
                .collect();
            lost.retain(|f| !stay.contains_key(&f.0));
        }

        let mut olds: Vec<SmallVec<[Loop; 1]>> = Vec::with_capacity(outs.len());
        // Old loops of the first body that stay with their face.
        let mut held: IdMap<u32, Vec<u32>> = Default::default();
        for (i, o) in outs.iter().enumerate() {
            let [rep, like] = [o.rep, o.like].map(|k| &self.fr.frags[k as usize]);
            let (rep_side, rep_id) = (rep.side, rep.id);
            let like = (like.side, like.id);
            let holds = self.based && rep_side == 0 && keeper[&rep_id.0] == i as u32;
            let mut loops = SmallVec::with_capacity(o.old.len());
            for l in &o.old {
                let f = &self.fr.frags[l.frag as usize];
                let (side, id) = (f.side as usize, f.id);
                let flip = self.keep[l.frag as usize] == Some(true);
                let old = self.ar.bodies[side].face(id).loops[l.index as usize].clone();
                let mut names: SmallVec<[EdgeId; 8]> = smallvec![];
                if self.ar.loose && (f.side, id) != like {
                    names.extend(old.iter().map(|x| x.edge));
                }
                if side == 0 && self.based {
                    loops.push(old);
                    if holds && id == rep_id {
                        held.entry(id.0).or_default().push(l.index);
                    }
                } else {
                    let mut v: Fins =
                        old.iter().map(|&x| self.map_fin(side, x, l.frag, flip)).collect();
                    if flip {
                        v.reverse();
                        names.reverse();
                        loops.push(Loop::with_chart(v, None));
                    } else {
                        let layout = &self.ar.bodies[side].chart(id).loops[l.index as usize];
                        loops.push(self.with_layout(v, layout));
                    }
                }
                if !names.is_empty() {
                    let to = self.ar.bodies[like.0 as usize].face(like.1);
                    self.widen_loop(loops.last().unwrap(), side as u8, &names, &to.surface);
                }
            }
            olds.push(loops);
        }
        let jobs: Vec<(&Out, SmallVec<[Loop; 1]>)> = outs.iter().zip(olds).collect();
        let faces: Vec<Arc<Face>> = map_into(jobs, 400, |(o, old)| {
            let chains = o.chains.iter().map(|(c, lc)| {
                Loop::with_chart(c.iter().map(|&h| self.chain_fin(h, o)), lc.clone())
            });
            let src = |k: u32| {
                let f = &self.fr.frags[k as usize];
                self.ar.bodies[f.side as usize].face(f.id)
            };
            let like = src(o.like);
            let flip = self.keep[o.like as usize] == Some(true);
            let loops = old.into_iter().chain(chains);
            let face = Face::with_loops(like.surface.clone(), like.sense != flip, loops);
            Arc::new(face.with_tag(src(o.rep).tag))
        });

        // Take the changed faces off their edges.
        held.values_mut().for_each(|h| h.sort_unstable());
        let mut loose: Vec<EdgeId> = Vec::new();
        for &f in &lost {
            let face = self.ar.bodies[0].face(f);
            let held = held.get(&f.0);
            for (i, l) in face.loops.iter().enumerate() {
                if held.is_some_and(|h| h.binary_search(&(i as u32)).is_ok()) {
                    continue;
                }
                for &fin in l.iter() {
                    self.body.drop_use(fin, f);
                    loose.push(fin.edge);
                }
            }
        }
        for &f in &lost {
            if !keeper.contains_key(&f.0) {
                self.body.faces.remove(f.0);
            }
        }
        let mut new: Vec<EdgeId> = Vec::new();
        for (i, (o, face)) in outs.iter().zip(faces).enumerate() {
            let rep = &self.fr.frags[o.rep as usize];
            let holds = self.based && rep.side == 0 && keeper[&rep.id.0] == i as u32;
            let n_old = o.old.len();
            let id = if holds { rep.id } else { FaceId(self.body.faces.capacity() as u32) };
            for (j, l) in face.loops.iter().enumerate() {
                let stays = holds && j < n_old && {
                    let f = &self.fr.frags[o.old[j].frag as usize];
                    f.side == 0 && f.id == rep.id
                };
                if !stays {
                    for &fin in l.iter() {
                        if !self.body.add_use(fin, id) {
                            return Err(BooleanError::Open);
                        }
                        new.push(fin.edge);
                    }
                }
            }
            if holds {
                self.body.swap_face(id, face);
                if o.parts.len() > 1 {
                    self.body.index.note_grown(id);
                }
            } else {
                self.body.faces.push(face);
            }
        }
        if self.op == Op::Union {
            self.copy_far();
        }

        // The laws above should make this impossible.
        let whole = |e: &Edge| matches!(e.uses[..], [a, b] if a.fwd != b.fwd);
        if !new.iter().all(|&e| whole(self.body.edge(e))) {
            return Err(BooleanError::Open);
        }

        // Clear away edges and vertices that nothing uses any more.
        let mut left = std::mem::take(&mut self.left);
        for e in loose {
            if let Some(edge) = self.body.get_edge(e).filter(|e| e.uses.is_empty()) {
                left.extend(edge.v);
                self.body.remove_edge(e);
            }
        }
        left.into_iter().for_each(|v| self.body.remove_loose_vertex(v));
        let edge = |x: &(Entity, _)| if let Entity::Edge(e) = x.0 { Some(e) } else { None };
        self.body.forget_layout(&self.grown.iter().filter_map(edge).collect::<Vec<_>>());
        Ok(())
    }

    /// Fin of a piece in a face of the result.
    fn chain_fin(&self, (p, fwd): (u32, bool), o: &Out) -> Fin {
        let uses = &self.uses[p as usize];
        let own = uses.iter().filter(|u| u.fwd == fwd);
        let u = if uses.len() == 2 {
            own.clone().next()
        } else {
            own.clone().find(|u| o.parts.contains(&u.frag))
        };
        // An edge that does not exist is noticed when the face gets its handle.
        Fin { edge: u.map_or(EdgeId::NONE, |u| u.edge), fwd }
    }

    /// Copies the faces of the second body that are away from the first.
    fn copy_far(&mut self) {
        let b = self.ar.bodies[1];
        let near: IdMap<u32, ()> =
            self.fr.frags.iter().filter(|f| f.side == 1).map(|f| (f.id.0, ())).collect();
        for (id, face) in b.faces() {
            if near.contains_key(&id.0) {
                continue;
            }
            let chart = b.chart(id);
            let mut loops: SmallVec<[Loop; 1]> = SmallVec::with_capacity(face.loops.len());
            for (i, l) in face.loops.iter().enumerate() {
                let v = l.iter().map(|&x| self.map_fin(1, x, NONE, false)).collect();
                loops.push(self.with_layout(v, &chart.loops[i]));
            }
            let f = Face::with_loops(face.surface.clone(), face.sense, loops).with_tag(face.tag);
            self.body.add_face(f);
        }
    }
}

fn reversed(c: &Chain) -> Chain {
    c.iter().rev().map(|&(p, fwd)| (p, !fwd)).collect()
}

/// Whether two curves are the same with the same parameters.
fn same_range(a: &Curve, b: &Curve) -> bool {
    a.eval(0.1).dist(b.eval(0.1)) < 1e-12 && a.eval(0.7).dist(b.eval(0.7)) < 1e-12
}
