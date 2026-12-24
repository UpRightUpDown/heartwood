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
//! in `arrange` do.

use super::arrange::{AEdge, AFace, Arrangement, Event, Node};
use crate::geom::Surface;
use crate::intersect::SurfacePair;
use crate::math::{Aabb, Point};
use crate::topo::{EdgeGeom, VertId};
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

/// How many gaps wide an edge is.
pub const WIDE: f64 = 3.0;

impl Arrangement<'_> {
    /// How far from its curve an edge still touches something.
    pub fn width(&self, ed: &AEdge) -> f64 {
        self.tol + WIDE * ed.gap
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
    pub fn find_loose(&mut self, pairs: &[(u32, u32)], met: &[SurfacePair]) {
        if !self.loose {
            return;
        }
        // Edges of flush faces get the width in which those count as one.
        for (&(x, y), _) in pairs.iter().zip(met).filter(|m| matches!(m.1, SurfacePair::Coincident(_))) {
            let region = self.overlap(x, y);
            let gap = flush_gap(&self.faces[x as usize], &self.faces[y as usize], &region);
            for f in [x, y] {
                let f = &mut self.faces[f as usize];
                f.flush = f.flush.max(gap);
                for fin in f.face.fins() {
                    if let Some(&e) = self.edge_ix[f.side as usize].get(&fin.edge.0) {
                        let ed = &mut self.edges[e as usize];
                        if ed.edge.geom.bbox.overlaps(&region) {
                            ed.gap = ed.gap.max(gap);
                        }
                    }
                }
            }
        }
        // The largest gap of an edge at each vertex.
        let mut gaps: [super::arrange::IdMap<u32, f64>; 2] = Default::default();
        for ed in &self.edges {
            let gap = ed.gap;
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
                gaps.into_iter().map(|(v, g)| (v, self.tol + radius(v) + WIDE * g)).collect();
        }
        for ed in &mut self.edges {
            let balls = &self.balls[ed.side as usize];
            ed.loose =
                ed.gap > 0.0 || ed.edge.v.iter().any(|v| balls.contains_key(&v.0));
            for u in ed.edge.uses.iter().filter(|_| ed.loose) {
                if let Some(&f) = self.face_ix[ed.side as usize].get(&u.face.0) {
                    self.faces[f as usize].loose = true;
                }
            }
        }
    }

    /// Whether an edge runs so close to `s` between its end `k` and `t` that the
    /// vertex at that end stands for all of it.
    pub fn held_by_end(&self, e: u32, k: usize, t: f64, s: &Surface) -> bool {
        let ed = &self.edges[e as usize];
        let (side, g) = (ed.side as usize, &ed.edge.geom);
        let r = self.ball(side, ed.edge.v[k]);
        let end = if k == 0 { g.t0 } else { g.t1 };
        s.dist(self.bodies[side].vertex(ed.edge.v[k]).p).abs() <= r
            && [0.25, 0.5, 0.75].iter().all(|w| s.dist(g.curve.eval(end + w * (t - end))).abs() <= r)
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
            ev.joins.push((side as u8, v));
            ev.room = r;
            let near = |w: &VertId| {
                w.is_some() && self.bodies[other].vertex(*w).p.dist(p) <= r + self.ball(other, *w)
            };
            if let Some(&w) = ed.edge.v.iter().find(|w| near(w)) {
                ev.joins.push((other as u8, w));
            } else {
                let (u, d) = ed.edge.geom.nearest(p);
                if d > r + WIDE * ed.gap {
                    continue;
                }
                ev.edges.push((k, u));
            }
            out.push(ev);
            found = true;
        }
        if !found && face.chart.contains(p) {
            let mut ev = Event::new(p, self.tol);
            ev.joins.push((side as u8, v));
            ev.room = r;
            ev.faces.push(g);
            out.push(ev);
        }
    }

    /// Events where edge `e` touches the boundary of face `g`, near the place `t`
    /// at which it goes through the surface with the sine `sin`. Returns whether
    /// there are any.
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
    pub fn edge_edge(&self, e: u32, t: f64, k: u32, sin: f64) -> Option<Event> {
        let (ed, eg) = (&self.edges[e as usize], &self.edges[k as usize]);
        let (a, b) = (&ed.edge.geom, &eg.edge.geom);
        let (s, o) = (ed.side as usize, eg.side as usize);
        let p = a.curve.eval(t);
        let ends = |side: usize, v: [VertId; 2]| {
            let v = v.into_iter().filter(|v| v.is_some());
            v.map(move |v| (v, self.bodies[side].vertex(v).p, self.ball(side, v)))
        };
        let mut ev = Event::new(p, self.tol);
        // A vertex of the second edge at the first.
        let reach = |r: f64| (r + WIDE * ed.gap) * 1.5 / sin;
        let there = ends(o, eg.edge.v)
            .find(|&(_, q, r)| p.dist(q) <= reach(r) && a.nearest(q).1 <= r + WIDE * ed.gap);
        let (at, room) = match there {
            Some((w, q, r)) => {
                ev.joins.push((o as u8, w));
                (q, r)
            }
            None => {
                let room = self.width(eg);
                let far = 1.5 * (room + WIDE * ed.gap + eg.gap) / sin;
                if b.nearest(p).1 > far {
                    return None;
                }
                let (x, u, d) = approach(a, b, t, far, ed.edge.is_ring());
                if d > room + WIDE * ed.gap {
                    return None;
                }
                // The same point, whichever edge comes first.
                let q = (a.curve.eval(x) + b.curve.eval(u)) * 0.5;
                match ends(s, ed.edge.v).find(|&(_, v, r)| b.nearest(v).1 <= r + WIDE * eg.gap && v.dist(q) <= 2.0 * far) {
                    Some((v, q, r)) => {
                        ev.p = q;
                        ev.joins.push((s as u8, v));
                        ev.room = r;
                    }
                    None => {
                        ev.p = q;
                        ev.edges.push((e, x));
                        ev.room = room + WIDE * ed.gap;
                    }
                }
                ev.edges.push((k, u));
                return Some(ev);
            }
        };
        ev.p = at;
        ev.room = room;
        match ends(s, ed.edge.v).find(|&(_, v, r)| v.dist(at) <= r + room) {
            Some((v, ..)) => ev.joins.push((s as u8, v)),
            None => ev.edges.push((e, a.nearest(at).0)),
        }
        Some(ev)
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
    pub fn stray(&self, s: &Surface, o: &Surface, p: Point, q: Point) -> f64 {
        let slope = |p: Point| s.normal(p).cross(o.normal(p)).norm();
        let off = s.dist(p).abs() + o.dist(p).abs();
        1.5 * off * 2.0 / (slope(p) + slope(q)).max(1e-6)
    }

    /// Whether a curve in which two surfaces meet, and which starts and ends at
    /// one node, never gets away from it: a circle of a hundredth of a millimetre
    /// where a plane goes a hair's breadth into a ball instead of touching it.
    pub fn one_touch(
        &self,
        s: &Surface,
        o: &Surface,
        node: &Node,
        curve: impl Fn(f64) -> Point,
    ) -> bool {
        [0.25, 0.5, 0.75].into_iter().map(curve).all(|q| {
            let d = node.p.dist(q);
            d <= node.tol || d <= self.stray(s, o, node.p, q)
        })
    }
}

/// Whether two faces that overlap in `region` are one as far as the edges there
/// can tell, and if so, whether their surfaces have the same normals. Along a
/// loose edge both faces are bounded by the same line although they are a little
/// apart, so what is between them has no thickness.
pub fn flush(f: &AFace, g: &AFace, region: &Aabb, tol: f64) -> Option<bool> {
    let gap = flush_gap(f, g, region);
    if gap == 0.0 {
        return None;
    }
    // Faces that only meet at a corner can be inclined and still be close to each
    // other all over the region. So it is taken larger.
    let near = tol + WIDE * gap;
    f.face.surface.coincides(&g.face.surface, &region.grow(20.0 * near), near)
}

fn flush_gap(f: &AFace, g: &AFace, region: &Aabb) -> f64 {
    f.chart.gap_in(region) + g.chart.gap_in(region)
}

/// How far an edge is from a surface that it should lie on.
pub fn miss(g: &EdgeGeom, s: &Surface) -> f64 {
    let at = |k: u32| g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / 16.0);
    (0..=16).map(|k| s.dist(at(k)).abs()).fold(0.0, f64::max)
}

/// The same edge with a gap that takes in `miss`. `None` if the edge has room for
/// that already, or is as good as exact.
pub fn widened(g: &EdgeGeom, miss: f64) -> Option<Arc<EdgeGeom>> {
    // A little more for what lies between the places that were looked at.
    let gap = 1.1 * miss;
    (miss > crate::TOL && gap > g.gap).then(|| Arc::new(g.clone().with_gap(gap)))
}

impl Event {
    /// An event at an edge that has no width.
    pub fn new(p: Point, tol: f64) -> Event {
        Event {
            p,
            tol,
            room: 0.0,
            vert: None,
            joins: smallvec![],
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
