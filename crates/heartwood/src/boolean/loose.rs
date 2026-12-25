//! Contacts at edges that are a little off their faces.
//!
//! An edge with a gap `g` is a curve that both of its faces miss by up to `g`.
//! So there are three places where the edge could be said to be: the curve, and
//! the end of the face on either side. No two of them are farther apart than
//! `2 g`. A decision that asks the curve can therefore only agree with one that
//! asks the faces if it leaves more than that. Here everything within
//! [`WIDE`] gaps of the curve touches the edge, and whatever does not touch it is
//! clearly on one side, whichever of the three is asked.
//!
//! Whether two edges touch is measured between their curves, where they come
//! closest, and not where one of them meets a face beside the other: that place
//! can be far away when they cross at a shallow angle, and it is another one for
//! each face. So all faces around a contact find the same contact.
//!
//! Exact bodies take none of this. Their edges have no gap, and the shorter ways
//! in `arrange` do. The functions here are marked as cold, so that they stay out
//! of the way of those.

use super::arrange::{AEdge, AFace, Arrangement, Event, Node};
use crate::geom::Surface;
use crate::intersect::SurfacePair;
use crate::math::{Aabb, Point};
use crate::query::Entity;
use crate::topo::{Body, EdgeGeom, EdgeId, Fin, VertId};
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

/// How many gaps wide an edge is.
pub const WIDE: f64 = 3.0;

impl Arrangement<'_> {
    /// How far from its curve an edge still touches something.
    pub fn width(&self, ed: &AEdge) -> f64 {
        self.tol + WIDE * self.gap(ed)
    }

    /// How far an edge may be from its faces, or from a face that one of them is
    /// flush with.
    pub fn gap(&self, ed: &AEdge) -> f64 {
        let own = ed.edge.geom.gap;
        match self.loose {
            true => own.max(self.raised[ed.side as usize].get(&ed.id.0).copied().unwrap_or(0.0)),
            false => own,
        }
    }

    /// The box in which two faces may touch.
    pub fn overlap(&self, x: u32, y: u32) -> Aabb {
        let bb = |f: u32| self.faces[f as usize].bbox.grow(self.slack);
        bb(x).intersection(bb(y))
    }

    /// How far from a vertex something still touches it.
    pub fn ball(&self, side: usize, v: VertId) -> f64 {
        self.balls[side].get(&v.0).copied().unwrap_or(self.tol)
    }

    /// Finds the vertices that reach farther than an exact one, and the faces
    /// that have such a vertex or a loose edge.
    #[cold]
    pub fn find_loose(&mut self, pairs: &[(u32, u32)], met: &[SurfacePair]) {
        // Edges of flush faces get the width in which those count as one.
        for (&(x, y), _) in
            pairs.iter().zip(met).filter(|m| matches!(m.1, SurfacePair::Coincident(_)))
        {
            let region = self.overlap(x, y);
            let gap = self.shared_gap(x, y);
            for f in [x, y] {
                let face = &self.faces[f as usize];
                let side = face.side as usize;
                let most = self.flush.entry(f).or_default();
                *most = most.max(gap);
                for fin in face.face.fins() {
                    if self.bodies[side].edge(fin.edge).geom.bbox.overlaps(&region) {
                        let most = self.raised[side].entry(fin.edge.0).or_default();
                        *most = most.max(gap);
                    }
                }
            }
        }
        // The largest gap of an edge at each vertex.
        let mut gaps: [super::arrange::IdMap<u32, f64>; 2] = Default::default();
        for ed in &self.edges {
            let gap = self.gap(ed);
            for v in ed.edge.v.into_iter().filter(|v| v.is_some()) {
                if gap > 0.0 || self.bodies[ed.side as usize].vertex(v).tol > crate::TOL {
                    let most = gaps[ed.side as usize].entry(v.0).or_default();
                    *most = most.max(gap);
                }
            }
        }
        for (side, gaps) in gaps.into_iter().enumerate() {
            let radius = |v: u32| self.bodies[side].vertex(VertId(v)).tol;
            self.balls[side] =
                // The radius takes in one gap already.
                gaps.into_iter()
                    .map(|(v, g)| (v, self.tol + radius(v).max(g) + (WIDE - 1.0) * g))
                    .collect();
        }
        for i in 0..self.edges.len() {
            let gap = self.gap(&self.edges[i]);
            let ed = &mut self.edges[i];
            let balls = &self.balls[ed.side as usize];
            ed.loose = gap > 0.0 || ed.edge.v.iter().any(|v| balls.contains_key(&v.0));
            for u in ed.edge.uses.iter().filter(|_| ed.loose) {
                if let Some(&f) = self.face_ix[ed.side as usize].get(&u.face.0) {
                    self.faces[f as usize].loose = true;
                }
            }
        }
    }

    /// Whether an edge runs so close to `s` between its end `k` and `t` that the
    /// vertex at that end stands for all of it.
    #[cold]
    pub fn held_by_end(&self, e: u32, k: usize, t: f64, s: &Surface) -> bool {
        let ed = &self.edges[e as usize];
        let (side, g) = (ed.side as usize, &ed.edge.geom);
        let r = self.ball(side, ed.edge.v[k]);
        let end = if k == 0 { g.t0 } else { g.t1 };
        s.dist(self.bodies[side].vertex(ed.edge.v[k]).p).abs() <= r
            && [0.25, 0.5, 0.75]
                .iter()
                .all(|w| s.dist(g.curve.eval(end + w * (t - end))).abs() <= r)
    }

    /// Edges of face `g` near `p`: their index, and how far they are from `p`.
    fn rim_near(&self, g: u32, p: Point, reach: f64) -> SmallVec<[u32; 8]> {
        let face = &self.faces[g as usize];
        let mut out = SmallVec::new();
        face.chart.fins_near(&Aabb { min: p, max: p }.grow(reach), 1, |lp, fin, _| {
            let id = face.face.loops[lp as usize][fin as usize].edge;
            if let Some(&k) = self.edge_ix[face.side as usize].get(&id.0) {
                out.push(k);
            }
        });
        out
    }

    /// Events where a loose vertex touches a face or its boundary.
    #[cold]
    pub fn vertex_face(&self, side: usize, v: VertId, g: u32, out: &mut Vec<Event>) {
        let (p, r) = (self.bodies[side].vertex(v).p, self.ball(side, v));
        let face = &self.faces[g as usize];
        if face.face.surface.dist(p).abs() > r {
            return;
        }
        let other = 1 - side;
        let mut found = false;
        for k in self.rim_near(g, p, self.slack) {
            let ed = &self.edges[k as usize];
            let mut ev = Event::new(p, self.tol);
            ev.joins[side] = v;
            ev.room = r;
            let near = |w: &VertId| {
                w.is_some() && self.bodies[other].vertex(*w).p.dist(p) <= r + self.ball(other, *w)
            };
            if let Some(&w) = ed.edge.v.iter().find(|w| near(w)) {
                ev.joins[other] = w;
            } else {
                let (u, d) = ed.edge.geom.nearest(p);
                if d > r + WIDE * self.gap(ed) {
                    continue;
                }
                ev.edges.push((k, u));
            }
            out.push(ev);
            found = true;
        }
        if !found && face.chart.contains(p) {
            let mut ev = Event::new(p, self.tol);
            ev.joins[side] = v;
            ev.room = r;
            ev.faces.push(g);
            out.push(ev);
        }
    }

    /// Events where edge `e` touches the boundary of face `g`, near the place `t`
    /// at which it goes through the surface with the sine `sin`. Returns whether
    /// there are any.
    #[cold]
    pub fn edge_rim(&self, e: u32, t: f64, g: u32, sin: f64, out: &mut Vec<Event>) -> bool {
        let sin = sin.max(1e-3);
        let p = self.edges[e as usize].edge.geom.curve.eval(t);
        let mut found = false;
        for k in self.rim_near(g, p, self.slack / sin) {
            if let Some(ev) = self.edge_edge(e, t, k, sin) {
                out.push(ev);
                found = true;
            }
        }
        found
    }

    /// The event where two edges touch near the place `t` on the first, if they
    /// do. Vertices come first, so that every edge that ends there finds the same.
    #[cold]
    pub fn edge_edge(&self, e: u32, t: f64, k: u32, sin: f64) -> Option<Event> {
        let (ed, eg) = (&self.edges[e as usize], &self.edges[k as usize]);
        let (a, b) = (&ed.edge.geom, &eg.edge.geom);
        let (s, o) = (ed.side as usize, eg.side as usize);
        let (own, his) = (self.gap(ed), self.gap(eg));
        let p = a.curve.eval(t);
        let ends = |side: usize, v: [VertId; 2]| {
            let v = v.into_iter().filter(|v| v.is_some());
            v.map(move |v| (v, self.bodies[side].vertex(v).p, self.ball(side, v)))
        };
        let mut ev = Event::new(p, self.tol);
        // A vertex of the second edge at the first.
        let reach = |r: f64| (r + WIDE * own) * 1.5 / sin;
        let there = ends(o, eg.edge.v)
            .find(|&(_, q, r)| p.dist(q) <= reach(r) && a.nearest(q).1 <= r + WIDE * own);
        let (at, room) = match there {
            Some((w, q, r)) => {
                ev.joins[o] = w;
                (q, r)
            }
            None => {
                let room = self.width(eg);
                let far = 1.5 * (room + WIDE * own + his) / sin;
                if b.nearest(p).1 > far {
                    return None;
                }
                let (x, u, d) = approach(a, b, t, far, ed.edge.is_ring());
                if d > room + WIDE * own {
                    return None;
                }
                // The same point, whichever edge comes first.
                let q = (a.curve.eval(x) + b.curve.eval(u)) * 0.5;
                match ends(s, ed.edge.v)
                    .find(|&(_, v, r)| b.nearest(v).1 <= r + WIDE * his && v.dist(q) <= 2.0 * far)
                {
                    Some((v, q, r)) => {
                        ev.p = q;
                        ev.joins[s] = v;
                        ev.room = r;
                    }
                    None => {
                        ev.p = q;
                        ev.edges.push((e, x));
                        ev.room = room + WIDE * own;
                    }
                }
                ev.edges.push((k, u));
                return Some(ev);
            }
        };
        ev.p = at;
        ev.room = room;
        match ends(s, ed.edge.v).find(|&(_, v, r)| v.dist(at) <= r + room) {
            Some((v, ..)) => ev.joins[s] = v,
            None => ev.edges.push((e, a.nearest(at).0)),
        }
        Some(ev)
    }

    /// Whether two faces are one as far as the edges can tell that both of them
    /// have to do with, and if so, whether their surfaces have the same normals.
    /// Along a loose edge both faces are bounded by the same line although they are
    /// a little apart, so what is between them has no thickness.
    #[cold]
    pub fn flush(&self, x: u32, y: u32) -> Option<bool> {
        let (f, g) = (&self.faces[x as usize], &self.faces[y as usize]);
        let region = self.overlap(x, y);
        let same = |gap: f64| {
            // Faces that only meet at a corner can be inclined and still be close
            // to each other all over the region. So it is taken larger.
            let near = self.tol + WIDE * gap;
            let region = region.grow(20.0 * near);
            f.face.surface.coincides(&g.face.surface, &region, near).filter(|_| gap > 0.0)
        };
        // Most pairs are told apart by the boxes of their edges.
        same(f.chart.gap_in(&region) + g.chart.gap_in(&region))?;
        same(self.shared_gap(x, y))
    }

    /// The gaps of two faces along the loose edges of each that come up to the
    /// other one.
    #[cold]
    fn shared_gap(&self, x: u32, y: u32) -> f64 {
        let region = self.overlap(x, y);
        let edges = |f: &AFace| -> SmallVec<[&EdgeGeom; 8]> {
            let of = |fin: &Fin| &*self.bodies[f.side as usize].edge(fin.edge).geom;
            f.face.fins().map(|x| of(&x)).filter(|g| g.bbox.overlaps(&region)).collect()
        };
        let one = |f: &AFace, g: &AFace| {
            let rim = edges(g);
            let meets = |e: &&&EdgeGeom| {
                rim.iter().any(|k| within(e, k, self.tol + WIDE * (e.gap + k.gap)))
                    || g.chart.contains(g.face.surface.closest(e.start()))
            };
            let loose = edges(f);
            loose.iter().filter(|e| e.gap > 0.0).filter(meets).map(|e| e.gap).fold(0.0, f64::max)
        };
        let (f, g) = (&self.faces[x as usize], &self.faces[y as usize]);
        one(f, g) + one(g, f)
    }

    /// How far a curve in which two surfaces meet can be from a point that is a
    /// little off both of them, if it belongs to the same contact. `q` is the
    /// point of the curve closest to `p`.
    ///
    /// Between `p` and `q` the distance of one surface from the other falls from
    /// its value at `p` to zero. It falls as fast as the two are inclined, which
    /// for gently curved surfaces changes evenly on the way. So the way is that
    /// distance divided by the mean slope. At a shallow angle this is many times
    /// the gap, and where the surfaces touch at `p` it is twice what the slope at
    /// `q` alone would give.
    #[cold]
    pub fn drift(&self, s: &Surface, o: &Surface, p: Point, q: Point) -> f64 {
        let slope = |p: Point| s.normal(p).cross(o.normal(p)).norm();
        let off = s.dist(p).abs() + o.dist(p).abs();
        1.5 * off * 2.0 / (slope(p) + slope(q)).max(1e-6)
    }

    /// Whether a curve in which two surfaces meet, and which starts and ends at
    /// one node, never gets away from it: a circle of a hundredth of a millimetre
    /// where a plane goes a hair's breadth into a ball instead of touching it.
    #[cold]
    pub fn one_touch(
        &self,
        s: &Surface,
        o: &Surface,
        node: &Node,
        curve: impl Fn(f64) -> Point,
    ) -> bool {
        [0.25, 0.5, 0.75].into_iter().map(curve).all(|q| {
            let d = node.p.dist(q);
            d <= node.tol || d <= self.drift(s, o, node.p, q)
        })
    }
}

/// Whether every edge of `f` lies on the surface of `g`, as far as it says how
/// close it is to its own faces. The edges of a curved face do not show how it
/// runs between them, so there the surfaces have to be as close as that all over it.
#[cold]
pub fn lies(b: &Body, f: &AFace, g: &AFace, tol: f64) -> bool {
    let (own, s) = (&f.face.surface, &g.face.surface);
    let edges = || f.face.fins().map(|fin| &b.edge(fin.edge).geom);
    let gap = edges().map(|e| e.gap).fold(0.0, f64::max);
    edges().all(|e| e.off(s) <= tol + e.gap)
        && (own.is_plane() || own.coincides(s, &f.bbox, tol + gap).is_some())
}

/// The same edge with a gap that takes in `miss`. `None` if the edge has room for
/// that already, or is as good as exact.
pub fn widened(g: &EdgeGeom, miss: f64) -> Option<Arc<EdgeGeom>> {
    let gap = 1.01 * miss;
    (miss > crate::TOL && gap > g.gap).then(|| Arc::new(g.clone().with_gap(gap)))
}

/// Whether an edge or a vertex of a body reaches another edge or vertex without
/// sharing a corner with it. Then it is not clear any more what meets what.
#[cold]
pub fn crowded(b: &Body, x: Entity) -> bool {
    let (bb, ends, own) = match x {
        Entity::Edge(e) => (b.edge(e).geom.bbox, b.edge(e).v, Some(b.edge(e))),
        Entity::Vertex(v) => (Aabb { min: b.vertex(v).p, max: b.vertex(v).p }, [v; 2], None),
        Entity::Face(_) => return false,
    };
    let radius = ends.iter().filter(|v| v.is_some()).map(|&v| b.vertex(v).tol).fold(0.0, f64::max);
    let mut near: Vec<EdgeId> = Vec::new();
    b.index.overlapping(b, &bb.grow(radius + b.loose), |f| {
        near.extend(b.face(f).fins().map(|x| x.edge));
    });
    near.sort_unstable();
    near.dedup();
    let meets = |v: VertId| v.is_none() || ends.contains(&v);
    // How far a point is from the edge or the vertex, beyond what that reaches.
    let clear = |p: Point| match own {
        Some(e) => e.geom.nearest(p).1 - e.geom.gap,
        None => b.vertex(ends[0]).p.dist(p) - radius,
    };
    near.into_iter().map(|e| b.edge(e)).any(|e| {
        if own.is_some_and(|own| Arc::ptr_eq(&own.geom, &e.geom)) {
            return false;
        }
        if e.v.iter().any(|&v| !meets(v) && clear(b.vertex(v).p) < b.vertex(v).slack()) {
            return true;
        }
        if e.v.iter().any(|&v| v.is_some() && ends.contains(&v)) {
            return false;
        }
        match own {
            Some(own) => within(&own.geom, &e.geom, own.geom.gap + e.geom.gap),
            None => e.geom.nearest(b.vertex(ends[0]).p).1 - radius < e.geom.gap,
        }
    })
}

/// Whether two edges come closer to each other than `sum`.
#[cold]
fn within(a: &EdgeGeom, b: &EdgeGeom, sum: f64) -> bool {
    let mut left = vec![(a.t0, a.t1)];
    while let Some((lo, hi)) = left.pop() {
        let bb = a.curve.bbox(lo, hi);
        if !bb.grow(sum).overlaps(&b.bbox) {
            continue;
        }
        let mid = 0.5 * (lo + hi);
        let d = b.nearest(a.curve.eval(mid)).1;
        let size = bb.diagonal();
        if d < sum {
            return true;
        } else if d - size < sum {
            // Too close to call counts as touching.
            if size < 0.05 * sum {
                return true;
            }
            left.extend([(lo, mid), (mid, hi)]);
        }
    }
    false
}

impl Event {
    /// An event at an edge that has no width.
    pub fn new(p: Point, tol: f64) -> Event {
        Event {
            p,
            tol,
            room: 0.0,
            vert: None,
            joins: [VertId::NONE; 2],
            edges: smallvec![],
            faces: smallvec![],
            shared: true,
            inside: None,
        }
    }
}

/// Where two edges come closest, within `far` of the place `t` on the first: the
/// parameters and the distance.
fn approach(a: &EdgeGeom, b: &EdgeGeom, t: f64, far: f64, ring: bool) -> (f64, f64, f64) {
    let d = a.curve.d1(t).1.norm().max(1e-300);
    let (mut lo, mut hi) = (t - far / d, t + far / d);
    if !ring {
        (lo, hi) = (lo.max(a.t0), hi.min(a.t1));
    }
    let mut x = t;
    let mut best = (t, f64::NAN, f64::INFINITY);
    for _ in 0..30 {
        let (p, d) = a.curve.d1(x);
        let (u, dist) = b.nearest(p);
        if dist < best.2 {
            best = (x, u, dist);
        }
        // Where the tangents come closest.
        let (q, e) = b.curve.d1(u);
        let (w, dd, de, ee) = (p - q, d.norm2(), d.dot(e), e.norm2());
        let det = dd * ee - de * de;
        if det <= 1e-14 * dd * ee {
            break;
        }
        let next = (x + (de * e.dot(w) - ee * d.dot(w)) / det).clamp(lo, hi);
        if (next - x).abs() * d.norm() <= 1e-12 {
            break;
        }
        x = next;
    }
    best
}
