//! Writes a solved web back into a new version of its body.

use super::solve::FIT;
use super::verify::Touched;
use super::web::{NONE, Web};
use crate::bvh::Index;
use crate::math::Aabb;
use crate::topo::{Body, Edge, EdgeUse, Face, FaceId, Fin, Loop, VertId, Vertex};
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

impl Web<'_> {
    /// The new body, and what is new about it. Everything the edit did not
    /// change keeps its handle and is shared with the old body.
    pub fn commit(&mut self) -> (Body, Vec<Touched>) {
        self.body.index.gather(self.body);
        let mut out = self.body.clone();
        self.put_vertices(&mut out);
        let new = self.put_edges(&mut out);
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

    fn put_vertices(&mut self, out: &mut Body) {
        let mut off = vec![0.0f64; self.verts.len()];
        for link in self.edges.iter().filter(|l| l.live && l.v[0] != NONE) {
            if let Some(g) = &link.geom {
                for (v, q) in link.v.into_iter().zip([g.start(), g.end()]) {
                    let d = self.verts[v as usize].p.map_or(0.0, |p| p.dist(q));
                    off[v as usize] = off[v as usize].max(d);
                }
            }
        }
        for (k, off) in self.verts.iter_mut().zip(off) {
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
                k.id = VertId(out.verts.push(Vertex { p, tol }));
            } else if let Some(v) = out.verts.get(k.id.0)
                && (v.p != p || v.tol < tol)
            {
                *out.verts.get_mut(k.id.0).unwrap() = Vertex { p, tol };
            }
        }
    }

    /// Returns for every edge whether anything about it is new.
    fn put_edges(&mut self, out: &mut Body) -> Vec<bool> {
        let mut new = vec![false; self.edges.len()];
        for (e, fresh) in new.iter_mut().enumerate() {
            let link = &self.edges[e];
            if !link.live {
                *fresh = true;
                if link.id.is_some() {
                    out.edges.remove(link.id.0);
                }
                continue;
            }
            let h = 2 * e as u32;
            let v = link.v.map(|v| if v == NONE { VertId::NONE } else { self.verts[v as usize].id });
            let geom = link.geom.clone().unwrap_or_else(|| link.base.clone());
            let side = |h: u32, old: Option<FaceId>| match self.half[h as usize].face {
                NONE => old.expect("a new edge has two faces"),
                _ => self.faces[self.left(h) as usize].id,
            };
            let old = self.body.get_edge(link.id);
            let was = |fwd: bool| old.map(|o| o.mate(!fwd).face);
            let uses: SmallVec<[EdgeUse; 2]> = smallvec![
                EdgeUse { face: side(h + 1, was(true)), fwd: true },
                EdgeUse { face: side(h, was(false)), fwd: false },
            ];
            let Some(old) = old else {
                *fresh = true;
                self.edges[e].id =
                    crate::topo::EdgeId(out.edges.push(Edge { geom, v, uses }));
                continue;
            };
            let same_uses = uses.iter().all(|u| old.uses.contains(u));
            *fresh = !Arc::ptr_eq(&geom, &old.geom);
            if *fresh || v != old.v || !same_uses {
                *out.edges.get_mut(link.id.0).unwrap() = Edge { geom, v, uses };
            }
        }
        new
    }

    fn put_faces(&mut self, out: &mut Body, new: &[bool]) -> Vec<Touched> {
        let n = self.faces.len();
        let mut region = vec![Aabb::EMPTY; n];
        let mut touched = vec![false; n];
        for (e, link) in self.edges.iter().enumerate().filter(|(e, _)| new[*e]) {
            for h in [2 * e as u32, 2 * e as u32 + 1] {
                let f = self.half[h as usize].face;
                if f == NONE {
                    continue;
                }
                let f = self.root(f) as usize;
                touched[f] = true;
                let mut b = region[f];
                if !link.fresh {
                    b = b.union(link.base.bbox);
                }
                if let Some(g) = link.geom.as_ref().filter(|_| link.live) {
                    b = b.union(g.bbox);
                }
                region[f] = b;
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
            for (i, l) in p.old.loops.iter().enumerate() {
                if !p.loaded.contains(&(i as u32)) {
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
        let mut list = Vec::new();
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
            for c in chains {
                let fin =
                    |h: u32| Fin { edge: self.edges[(h / 2) as usize].id, fwd: h & 1 == 1 };
                loops.push(Loop::from(c.into_iter().map(fin).collect::<Vec<_>>()));
            }
            let fresh = (first..loops.len() as u32).collect();
            let whole = !p.change.is_still() || p.turned();
            let face = Face::with_loops(surface, p.sense, loops).with_tag(p.old.tag);
            out.swap_face(p.id, face);
            list.push(Touched { id: p.id, whole, region: region[f], loops: fresh });
        }
        list
    }
}
