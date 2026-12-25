//! Hollow bodies: an outer skin, an inner one, and rims where the two meet.
//!
//! Both skins come from the same body, by moving its closed faces and leaving
//! the open ones where they are. So a face, edge or corner of one skin has a
//! partner with the same handle in the other. The result is the outer skin with
//! the inner one turned inside out. An open face keeps the strip between its
//! outlines in the two skins.

use super::change::Change;
use super::verify::{Touched, verify};
use super::{DirectError, Result, apply};
use crate::TOL;
use crate::boolean::{point_in_body, subtract};
use crate::bvh::Index;
use crate::math::Aabb;
use crate::topo::{Body, Edge, EdgeGeom, EdgeId, Face, FaceId, Fin, Loop, VertId, check};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Hollows out a body and leaves a wall of `thickness` along its faces. The
/// faces in `open` get no wall, so the hollow is open there. Without open faces
/// it is a closed void.
///
/// A positive thickness goes inwards from the faces of the body. A negative one
/// goes outwards, and the body itself becomes the hollow.
///
/// Both skins keep their edges sharp. The wall is never thinner than
/// `thickness`, and it is thicker behind an inner edge of the body: there the
/// two moved faces meet at `thickness / sin(a / 2)` from the edge, where `a` is
/// the angle of the empty space at it.
pub fn shell(body: &Body, thickness: f64, open: &[FaceId]) -> Result<Body> {
    shell_with(body, thickness, &[], open)
}

/// The same as [`shell`], with walls of another thickness along some faces.
pub fn shell_with(
    body: &Body,
    thickness: f64,
    own: &[(FaceId, f64)],
    open: &[FaceId],
) -> Result<Body> {
    super::known(body, own.iter().map(|x| x.0).chain(open.iter().copied()))?;
    let is_open: HashSet<FaceId> = open.iter().copied().collect();
    let own: HashMap<FaceId, f64> = own.iter().copied().collect();
    let (mut out, mut inn) = (Vec::new(), Vec::new());
    for (f, _) in body.faces().filter(|f| !is_open.contains(&f.0)) {
        let t = own.get(&f).copied().unwrap_or(thickness);
        if !t.is_finite() || t.abs() < 10.0 * TOL {
            return Err(DirectError::BadInput);
        }
        if t > 0.0 { inn.push((f, Change::Offset(-t))) } else { out.push((f, Change::Offset(-t))) }
    }
    if out.is_empty() && inn.is_empty() {
        return Err(DirectError::Vanishes);
    }
    let make = |list: Vec<(FaceId, Change)>| {
        if list.is_empty() { Ok(body.clone()) } else { apply(body, list, &[]) }
    };
    let (outer, inner) = (make(out)?, make(inn)?);
    for &f in open {
        if outer.get_face(f).is_none() || inner.get_face(f).is_none() {
            return Err(DirectError::Opening(f));
        }
    }
    let plain = opens_plainly(body, open, &is_open);
    let join = || Join { inner: &inner, open: &is_open, out: outer.clone() }.run();
    let (shell, touched) = match plain.then(join) {
        Some(Ok(x)) => x,
        Some(Err(e)) if !matches!(e, DirectError::Opening(_)) => return Err(e),
        _ => {
            // When two lumps of the result touch along an edge, it has four
            // uses, which a body cannot hold.
            let cut = subtract(&outer, &inner).ok().filter(|b| check(b, 1e-6).is_ok());
            return cut.ok_or(DirectError::Opening(open[0]));
        }
    };
    // Both skins are sound by themselves, so what is left are the rims and
    // places where one skin runs into the other.
    let first = outer.faces.capacity() as u32;
    let rims: HashSet<FaceId> = touched.iter().filter(|t| !t.sound).map(|t| t.id).collect();
    let own = |f: FaceId| f.0 >= first && !rims.contains(&f);
    verify(None, &shell, &touched, |f, g| own(f) && own(g))?;
    voids_inside(&outer, &inner, &is_open)?;
    Ok(shell)
}

/// Whether the walls next to every open face stand on it at an outer edge. Then
/// the hollow is within the outline of the open face.
fn opens_plainly(body: &Body, open: &[FaceId], is_open: &HashSet<FaceId>) -> bool {
    open.iter().all(|&f| {
        let face = body.face(f);
        face.fins().all(|x| {
            let e = body.edge(x.edge);
            let g = e.mate(x.fwd).face;
            if is_open.contains(&g) {
                return true;
            }
            let (p, d) = e.geom.curve.d1(e.geom.mid_param());
            let along = if x.fwd { d } else { -d };
            face.normal(p).cross(body.face(g).normal(p)).dot(along) > 1e-4 * d.norm()
        })
    })
}

/// A part of the inner skin that has no opening must lie within the outer skin.
fn voids_inside(outer: &Body, inner: &Body, open: &HashSet<FaceId>) -> Result<()> {
    for shell in inner.shells() {
        if shell.iter().any(|f| open.contains(f)) {
            continue;
        }
        let p = super::some_point(inner, shell[0]);
        if point_in_body(outer, p, TOL) != Some(true) {
            return Err(DirectError::Torn(shell[0]));
        }
    }
    Ok(())
}

struct Join<'a> {
    inner: &'a Body,
    open: &'a HashSet<FaceId>,
    out: Body,
}

/// What an edge of the inner skin becomes.
#[derive(Clone, Copy)]
enum Goes {
    /// A new edge.
    To(EdgeId),
    /// It lies between two open faces and is part of the opening.
    Open,
}

impl Join<'_> {
    fn run(mut self) -> Result<(Body, Vec<Touched>)> {
        let inner = self.inner;
        let is_open = |f: FaceId| self.open.contains(&f);
        let mut verts: HashMap<VertId, VertId> = HashMap::with_capacity(inner.vertex_count());
        for (id, v) in inner.vertices() {
            // A corner of three open faces is in the same place in both skins.
            let same = self.out.verts.get(id.0).is_some_and(|o| o.p.dist(v.p) < TOL);
            let to = if same { id } else { self.out.add_vertex_tol(v.p, v.tol) };
            verts.insert(id, to);
        }
        let at = |v: VertId| if v.is_none() { v } else { verts[&v] };
        // Edges between open faces are cut where the hollow begins and ends.
        let mut edges: HashMap<EdgeId, Goes> = HashMap::with_capacity(inner.edge_count());
        let mut cut: HashMap<EdgeId, Vec<EdgeId>> = HashMap::new();
        for (id, e) in inner.edges() {
            if !e.uses.iter().all(|u| is_open(u.face)) {
                let v = e.v.map(at);
                edges.insert(id, Goes::To(self.out.add_edge(e.geom.clone(), v)));
                continue;
            }
            edges.insert(id, Goes::Open);
            let f = e.uses[0].face;
            let whole = self.out.get_edge(id).ok_or(DirectError::Opening(f))?.clone();
            let parts = rest_of(&whole, e, e.v.map(at)).ok_or(DirectError::Opening(f))?;
            let parts = parts.into_iter().map(|(g, v)| self.out.add_edge(Arc::new(g), v));
            cut.insert(id, parts.collect());
        }
        let turned = |f: &Face| -> Vec<Vec<Fin>> {
            let flip = |l: &Loop| -> Option<Vec<Fin>> {
                let mut out = Vec::with_capacity(l.len());
                for x in l.iter().rev() {
                    if let Goes::To(e) = edges[&x.edge] {
                        out.push(Fin { edge: e, fwd: !x.fwd });
                    }
                }
                (!out.is_empty()).then_some(out)
            };
            f.loops.iter().filter_map(flip).collect()
        };
        let mut touched = Vec::with_capacity(inner.face_count());
        for (id, f) in inner.faces().filter(|f| !is_open(f.0)) {
            let face = Face::new(f.surface.clone(), !f.sense, turned(f)).with_tag(f.tag);
            let n = self.out.add_face(face);
            touched.push((n, inner.face_bbox(id)));
        }
        let mut open: Vec<FaceId> = self.open.iter().copied().collect();
        open.sort_unstable();
        let skin = touched.len();
        for id in open {
            self.rim(id, turned(inner.face(id)), &cut, &mut touched)?;
        }
        for id in cut.keys() {
            self.out.remove_edge(*id);
        }
        self.drop_loose_vertices(&cut, &verts);
        for (f, _) in touched.iter().filter(|t| self.open.contains(&t.0)) {
            self.out.index.note_grown(*f);
        }
        Index::refresh(&mut self.out);
        let touched = touched
            .into_iter()
            .enumerate()
            .filter_map(|(i, (id, region))| {
                let n = self.out.get_face(id)?.loops.len() as u32;
                Some(Touched {
                    id,
                    sound: i < skin,
                    whole: true,
                    remade: true,
                    region,
                    loops: 0..n,
                    moved: Default::default(),
                })
            })
            .collect();
        Ok((self.out, touched))
    }

    /// Gives an open face its rim: what is left of its outline, and the outline
    /// of the hollow.
    fn rim(
        &mut self,
        id: FaceId,
        inner: Vec<Vec<Fin>>,
        cut: &HashMap<EdgeId, Vec<EdgeId>>,
        touched: &mut Vec<(FaceId, Aabb)>,
    ) -> Result<()> {
        let old = self.out.faces.get(id.0).expect("an open face").clone();
        let mut loops: Vec<Loop> = Vec::new();
        // Fins that have to be put in order again, by the corner they leave.
        let mut parts: Vec<Fin> = Vec::new();
        for l in &old.loops {
            if !l.iter().any(|x| cut.contains_key(&x.edge)) {
                loops.push(l.clone());
                continue;
            }
            for x in l.iter() {
                match cut.get(&x.edge) {
                    None => parts.push(*x),
                    Some(p) => parts.extend(p.iter().map(|&edge| Fin { edge, fwd: x.fwd })),
                }
            }
        }
        for l in inner {
            let whole = {
                let (a, z) = (l[0], l[l.len() - 1]);
                let from = self.out.edge(a.edge).v[!a.fwd as usize];
                from == self.out.edge(z.edge).v[z.fwd as usize]
                    && l.windows(2).all(|x| {
                        self.out.edge(x[0].edge).v[x[0].fwd as usize]
                            == self.out.edge(x[1].edge).v[!x[1].fwd as usize]
                    })
            };
            if whole { loops.push(Loop::from(l)) } else { parts.extend(l) }
        }
        let mut leave: HashMap<VertId, Fin> = HashMap::with_capacity(parts.len());
        for x in &parts {
            let v = self.out.edge(x.edge).v[!x.fwd as usize];
            if leave.insert(v, *x).is_some() {
                // Two parts of the outline touch in this corner.
                return Err(DirectError::Opening(id));
            }
        }
        for x in parts {
            let start = self.out.edge(x.edge).v[!x.fwd as usize];
            let mut chain = Vec::new();
            let mut v = start;
            while let Some(y) = leave.remove(&v) {
                chain.push(y);
                v = self.out.edge(y.edge).v[y.fwd as usize];
            }
            if !chain.is_empty() {
                loops.push(Loop::from(chain));
            }
        }
        for x in old.fins() {
            self.out.drop_use(x, id);
        }
        if loops.is_empty() {
            self.out.faces.remove(id.0);
            return Ok(());
        }
        // The rim around a hole is a face of its own, and where neighbours are
        // open too, only separate strips may be left.
        let mut groups: Vec<Vec<Loop>> = vec![Vec::new()];
        if loops.len() > 1 && (old.loops.len() > 1 || !cut.is_empty()) {
            let face = Face::with_loops(old.surface.clone(), old.sense, loops.iter().cloned());
            self.out.swap_face(id, face.into());
            let of = self.out.chart(id).groups().0;
            let mut names: Vec<u32> = Vec::new();
            groups.clear();
            for (l, g) in loops.into_iter().zip(of) {
                let i = names.iter().position(|&n| n == g).unwrap_or_else(|| {
                    names.push(g);
                    groups.push(Vec::new());
                    names.len() - 1
                });
                groups[i].push(l);
            }
        } else {
            groups[0] = loops;
        }
        for (i, g) in groups.into_iter().enumerate() {
            let face = Face::with_loops(old.surface.clone(), old.sense, g).with_tag(old.tag);
            let to = if i == 0 {
                for x in face.fins() {
                    let there = self.out.add_use(x, id);
                    debug_assert!(there);
                }
                self.out.swap_face(id, face.into());
                id
            } else {
                self.out.add_face(face)
            };
            touched.push((to, self.out.face_bbox(to)));
        }
        Ok(())
    }

    /// Corners of edges that were cut may not be used any more.
    fn drop_loose_vertices(
        &mut self,
        cut: &HashMap<EdgeId, Vec<EdgeId>>,
        verts: &HashMap<VertId, VertId>,
    ) {
        if cut.is_empty() {
            return;
        }
        let used: HashSet<VertId> = self.out.edges().flat_map(|(_, e)| e.v).collect();
        let mut all: Vec<VertId> = verts.values().copied().collect();
        all.sort_unstable();
        for v in all {
            if !used.contains(&v) {
                self.out.remove_vertex(v);
            }
        }
    }
}

/// The pieces of `whole` before and after `part`, which runs along the same
/// curve between the corners `v`.
fn rest_of(whole: &Edge, part: &Edge, v: [VertId; 2]) -> Option<Vec<(EdgeGeom, [VertId; 2])>> {
    let g = &whole.geom;
    if whole.is_ring() || part.is_ring() {
        return (whole.is_ring() && part.is_ring()).then(Vec::new);
    }
    let (a, da) = g.nearest(part.geom.start());
    let (b, db) = g.nearest(part.geom.end());
    let m = g.nearest(part.geom.mid());
    if da.max(db).max(m.1) > 10.0 * TOL || a >= b || m.0 <= a || m.0 >= b {
        return None;
    }
    let mut out = Vec::new();
    if v[0] != whole.v[0] {
        out.push((EdgeGeom::new(g.curve.clone(), g.t0, a), [whole.v[0], v[0]]));
    }
    if v[1] != whole.v[1] {
        out.push((EdgeGeom::new(g.curve.clone(), b, g.t1), [v[1], whole.v[1]]));
    }
    Some(out)
}
