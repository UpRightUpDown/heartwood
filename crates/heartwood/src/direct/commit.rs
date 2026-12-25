//! Writes a solved web back into a new version of its body.

use super::solve::FIT;
use super::verify::{Moved, Touched};
use super::web::{Knot, NONE, Web};
use crate::TOL;
use crate::bvh::Index;
use crate::math::Aabb;
use crate::topo::{Body, EdgeUse, Face, FaceId, Fin, Loop, VertId};
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

/// With more loops than this a face is spared a look at all of them.
const MANY: u32 = 12;

impl Web<'_> {
    /// The new body, and what is new about it. Everything the edit did not
    /// change keeps its handle and is shared with the old body.
    pub fn commit(&mut self) -> (Body, Vec<Touched>) {
        let mut out = self.body.clone();
        let shared = self.put_vertices(&mut out);
        let new = self.put_edges(&mut out, &shared);
        let touched = self.put_faces(&mut out, &new);
        // With many changes a new tree is cheaper than a list of exceptions.
        if touched.len() > 48 + out.face_count() / 16 {
            out.index = Index::default();
        } else {
            for t in &touched {
                out.index.note_grown(t.id);
            }
        }
        Index::refresh(&mut out);
        (out, touched)
    }

    /// A face beside an edge or a corner that has no place at the end of the edit. Then
    /// the edit did not go well, although nothing noticed it on the way.
    pub fn unplaced(&self) -> Option<FaceId> {
        let edge = (0..self.edges.len() as u32)
            .find(|&e| self.edges[e as usize].live && !self.is_placed(e))
            .map(|e| 2 * e);
        let corner = || self.verts.iter().find(|k| k.live && k.moved && k.p.is_none());
        let h = edge.or_else(|| corner().map(|k| k.leave))?;
        let sides = [h, h ^ 1].into_iter().filter(|&h| h != NONE && h != NONE ^ 1);
        let mut known = sides.filter(|&h| self.half[h as usize].face != NONE);
        Some(self.faces[known.next().map_or(0, |h| self.left(h)) as usize].id)
    }

    /// How far from each corner the edges end that meet there.
    fn gaps(&self) -> Vec<f64> {
        let mut off = vec![0.0f64; self.verts.len()];
        for link in self.edges.iter().filter(|l| l.live && l.v[0] != NONE) {
            if let Some(g) = &link.geom {
                for (v, q) in link.v.into_iter().zip([g.start(), g.end()]) {
                    let d = self.verts[v as usize].p.map_or(0.0, |p| p.dist(q));
                    off[v as usize] = off[v as usize].max(d);
                }
            }
        }
        off
    }

    /// A face at a corner whose edges do not end in one place any more. Two parts of a
    /// boundary that touch in a point share one corner, and an edit can move them apart.
    pub fn torn_corner(&self) -> Option<FaceId> {
        /// Edges that end further than this from their corner do not meet there. It is far
        /// above the error of a place, and corners of imported parts may add their own gap.
        const APART: f64 = 100.0 * TOL;
        let is_torn = |(k, off): &(&Knot, f64)| {
            let own = if k.id.is_some() { self.body.vertex(k.id).tol } else { 0.0 };
            k.live && k.moved && *off > APART + 2.0 * own
        };
        let (k, _) = self.verts.iter().zip(self.gaps()).find(is_torn)?;
        Some(self.faces[self.left(k.leave) as usize].id)
    }

    /// Returns corners that stay where they are for other edges, and get a new
    /// handle in the web.
    fn put_vertices(&mut self, out: &mut Body) -> Vec<(u32, VertId)> {
        let off = self.gaps();
        let used = self.corners_in_use();
        let mut shared = Vec::new();
        for (i, off) in off.into_iter().enumerate() {
            let k = &mut self.verts[i];
            if k.id.is_some() && used.contains(&k.id) {
                shared.push((i as u32, k.id));
                k.id = VertId::NONE;
            }
            if !k.live {
                if k.id.is_some() {
                    out.verts.remove(k.id.0);
                }
                continue;
            }
            if !k.moved {
                continue;
            }
            let p = k.p.expect("a solved web");
            let tol = if off > FIT { off } else { 0.0 };
            if k.id.is_none() {
                k.id = out.add_vertex_tol(p, tol);
            } else if let Some(v) = out.verts.get(k.id.0)
                && (v.p != p || v.tol < tol)
            {
                let v = out.verts.get_mut(k.id.0).unwrap();
                (v.p, v.tol) = (p, tol);
            }
        }
        shared
    }

    /// Whether a half edge leaves a corner of the old body that nobody went
    /// around from there. It stays as it is, also when another part of the body
    /// that touches this one in the same point moves away.
    fn is_untouched(&self, h: u32) -> bool {
        let link = &self.edges[(h / 2) as usize];
        link.live && link.id.is_some() && !self.half[h as usize].seen
    }

    /// Corners that the edit moves or removes, and that other edges end in as
    /// well. That happens where two parts of a body touch in a point.
    fn corners_in_use(&self) -> SmallVec<[VertId; 4]> {
        let mut out = SmallVec::new();
        let mut region = Aabb::EMPTY;
        let mut ids: SmallVec<[VertId; 16]> = SmallVec::new();
        for k in self.verts.iter().filter(|k| k.id.is_some() && (!k.live || k.moved)) {
            let v = self.body.vertex(k.id);
            if !k.live || k.p != Some(v.p) {
                ids.push(k.id);
                region.add(v.p);
            }
        }
        if ids.is_empty() {
            return out;
        }
        ids.sort_unstable();
        for h in (0..self.half.len() as u32).filter(|&h| self.is_untouched(h)) {
            let v = self.start(h);
            if v != NONE && ids.binary_search(&self.verts[v as usize].id).is_ok() {
                out.push(self.verts[v as usize].id);
            }
        }
        let region = region.grow(TOL);
        self.body.index.overlapping(self.body, &region, |f| {
            let patch = self.find_face(f);
            if patch.is_some_and(|i| self.faces[i as usize].full) {
                return;
            }
            for (i, l) in self.body.face(f).loops.iter().enumerate() {
                if patch.is_some_and(|p| self.has_loaded(p, i as u32))
                    || l.layout().is_some_and(|c| !c.bbox.overlaps(&region))
                {
                    continue;
                }
                let ends = l.iter().flat_map(|x| self.body.edge(x.edge).v);
                out.extend(ends.filter(|v| v.is_some() && ids.binary_search(v).is_ok()));
            }
        });
        out
    }

    /// Returns for every edge whether anything about it is new.
    fn put_edges(&mut self, out: &mut Body, shared: &[(u32, VertId)]) -> Vec<bool> {
        let mut new = vec![false; self.edges.len()];
        for (e, fresh) in new.iter_mut().enumerate() {
            let link = &self.edges[e];
            if !link.live {
                *fresh = true;
                if link.id.is_some() {
                    out.remove_edge(link.id);
                }
                continue;
            }
            let h = 2 * e as u32;
            let old = self.body.get_edge(link.id);
            let v = [0, 1].map(|d| match link.v[d] {
                NONE => VertId::NONE,
                v => match shared.binary_search_by_key(&v, |x| x.0) {
                    Ok(i) if self.is_untouched(h + 1 - d as u32) => shared[i].1,
                    _ => self.verts[v as usize].id,
                },
            });
            let geom = link.geom.clone().unwrap_or_else(|| link.base.clone());
            let side = |h: u32, old: Option<FaceId>| match self.half[h as usize].face {
                NONE => old.expect("a new edge has two faces"),
                _ => self.faces[self.left(h) as usize].id,
            };
            let was = |fwd: bool| old.map(|o| o.mate(!fwd).face);
            let uses: SmallVec<[EdgeUse; 2]> = smallvec![
                EdgeUse { face: side(h + 1, was(true)), fwd: true },
                EdgeUse { face: side(h, was(false)), fwd: false },
            ];
            let Some(old) = old else {
                *fresh = true;
                let id = out.add_edge(geom, v);
                out.edges.get_mut(id.0).unwrap().uses = uses;
                self.edges[e].id = id;
                continue;
            };
            let same_uses = uses.iter().all(|u| old.uses.contains(u));
            *fresh = !Arc::ptr_eq(&geom, &old.geom);
            if *fresh || v != old.v || !same_uses {
                let edge = out.edges.get_mut(link.id.0).unwrap();
                (edge.geom, edge.uses) = (geom, uses);
                out.set_ends(link.id, v);
            }
        }
        new
    }

    fn put_faces(&mut self, out: &mut Body, new: &[bool]) -> Vec<Touched> {
        let n = self.faces.len();
        let mut moved: Vec<Moved> = vec![Moved::new(); n];
        // Faces that lost or gained an edge, and did not just have some moved.
        let mut remade = vec![false; n];
        let mut touched = vec![false; n];
        for (e, link) in self.edges.iter().enumerate().filter(|(e, _)| new[*e]) {
            // An edge that was joined with others has lost its first geometry.
            let mut b = self.body.get_edge(link.id).map_or(Aabb::EMPTY, |e| e.geom.bbox);
            if let Some(g) = link.geom.as_ref().filter(|_| link.live) {
                b = b.union(g.bbox);
            }
            for h in [2 * e as u32, 2 * e as u32 + 1] {
                let f = self.half[h as usize].face;
                if f == NONE {
                    continue;
                }
                let f = self.root(f) as usize;
                touched[f] = true;
                remade[f] |= link.fresh || !link.live;
                moved[f].push((link.id, b));
            }
        }
        // Loops that are the same as before stay shared.
        let mut kept: Vec<SmallVec<[Loop; 1]>> = vec![SmallVec::new(); n];
        let mut done = vec![false; self.half.len()];
        for f in 0..n {
            let p = &self.faces[f];
            let r = self.root(f as u32) as usize;
            let whole = !p.change.is_still() || p.turned();
            touched[r] |= whole || r != f;
            remade[r] |= r != f;
            if whole && p.full {
                continue;
            }
            kept[r].reserve(p.old.loops.len());
            for (i, l) in p.old.loops.iter().enumerate() {
                if !self.has_loaded(f as u32, i as u32) {
                    if r == f {
                        kept[r].push(l.clone());
                    } else {
                        // The layout belongs to the surface of the lost face.
                        kept[r].push(Loop::from(l.to_vec()));
                        for fin in l.iter() {
                            let e = out.edges.get_mut(fin.edge.0).unwrap();
                            for u in &mut e.uses {
                                if u.face == p.id && u.fwd == fin.fwd {
                                    u.face = self.faces[r].id;
                                }
                            }
                        }
                    }
                    continue;
                }
                let half = |x: &Fin| {
                    let e = self.find_edge(x.edge).expect("a loaded loop");
                    2 * e + x.fwd as u32
                };
                let same = !whole
                    && r == f
                    && (0..l.len()).all(|i| {
                        let h = half(&l[i]);
                        !new[(h / 2) as usize] && self.next(h) == half(&l[(i + 1) % l.len()])
                    });
                if same {
                    kept[r].push(l.clone());
                    l.iter().for_each(|x| done[half(x) as usize] = true);
                }
            }
        }
        let loops = self.loops(done);
        let mut list = Vec::with_capacity(n);
        for (f, chains) in loops.into_iter().enumerate() {
            let p = &self.faces[f];
            if !p.live {
                out.faces.remove(p.id.0);
                continue;
            }
            touched[f] |= !chains.is_empty();
            if !touched[f] {
                continue;
            }
            let surface = self.surf(f as u32, 1.0).expect("a live face has a surface").into_owned();
            let mut loops = std::mem::take(&mut kept[f]);
            let first = loops.len() as u32;
            loops.reserve(chains.len());
            for c in chains {
                let fin = |h: u32| Fin { edge: self.edges[(h / 2) as usize].id, fwd: h & 1 == 1 };
                loops.push(Loop::from(c.into_iter().map(fin).collect::<Vec<_>>()));
            }
            let fresh = first..loops.len() as u32;
            let whole = !p.change.is_still() || p.turned();
            let mut moved = std::mem::take(&mut moved[f]);
            let region = moved.iter().fold(Aabb::EMPTY, |b, m| b.union(m.1));
            if remade[f] {
                // Edges came or went, so all of the region may be different.
                moved.iter_mut().for_each(|m| m.1 = region);
            }
            moved.sort_unstable_by_key(|m| m.0);
            let mut face = Face::with_loops(surface, p.sense, loops).with_tag(p.old.tag);
            if !whole && first > MANY && p.old.surface.is_plane() {
                let old = self.body.face_bbox(p.id);
                if is_clear(&old, &region) {
                    face = face.with_bbox(old.union(region));
                }
            }
            out.swap_face(p.id, face.into());
            let remade = remade[f];
            // A flat face changes within the box of its edges. A curved one can
            // bulge out of it, or grow as far as the tip of its cone.
            let whole = whole || !p.old.surface.is_plane();
            let sound = false;
            list.push(Touched { id: p.id, sound, whole, remade, region, loops: fresh, moved });
        }
        list
    }
}

/// Whether changes within `region` leave the box of a flat face as it is,
/// because none of them is at its sides.
fn is_clear(b: &Aabb, region: &Aabb) -> bool {
    let side = |lo: f64, hi: f64, x: f64, y: f64| {
        if hi - lo < TOL { x > lo - TOL && y < hi + TOL } else { x > lo + TOL && y < hi - TOL }
    };
    side(b.min.x, b.max.x, region.min.x, region.max.x)
        && side(b.min.y, b.max.y, region.min.y, region.max.y)
        && side(b.min.z, b.max.z, region.min.z, region.max.z)
}
