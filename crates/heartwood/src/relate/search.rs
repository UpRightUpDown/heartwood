//! The search for the least distance between the boundaries of two bodies.
//!
//! Pairs of faces are looked at in the order in which their boxes come close, and
//! left out when even their boxes are farther apart than the best pair of points so
//! far. In a pair of faces the least distance is between two places each of which is
//! inside a face, inside an edge or at a vertex. Each of these cases is a smooth
//! problem of its own, and every place where it can be least is tried.

use super::critical::{self, Params, foot, tips};
use super::free::{Part, plane_of};
use super::smooth::{self, Settled};
use crate::TOL;
use crate::geom::{Curve, Surface};
use crate::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use crate::math::poly::Zeros;
use crate::math::{Aabb, Point, sq, wrap_angle};
use crate::query::{Closest, Entity, closest_within, nearest_on, on_edge};
use crate::topo::{Body, Edge, EdgeGeom, EdgeId, FaceId, Spot};
use smallvec::SmallVec;
use std::borrow::Cow;
use std::cell::Cell;

/// Two points, one on each body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pair {
    pub dist: f64,
    pub p: [Point; 2],
    pub on: [Entity; 2],
}

pub(super) struct Search<'a> {
    bodies: [&'a Body; 2],
    /// The square of the distance beyond which nothing matters. Less than zero ends
    /// the search.
    limit: &'a Cell<f64>,
    /// A pair of points this close is enough.
    enough: f64,
    pub best: Option<Pair>,
    /// Something could not be worked out.
    pub failed: bool,
}

type Edges<'a> = SmallVec<[(EdgeId, &'a Edge); 8]>;

/// Finds the least distance between two boundaries, if it is less than the square
/// root of `limit`. The search ends early with a pair of points that are not farther
/// apart than `enough`.
pub(super) fn search<'a>(
    a: &'a Body,
    b: &'a Body,
    limit: &'a Cell<f64>,
    enough: f64,
) -> Search<'a> {
    let mut s = Search { bodies: [a, b], limit, enough, best: None, failed: false };
    s.guess();
    let mut again: SmallVec<[(FaceId, FaceId, f64); 2]> = SmallVec::new();
    for (gap, f) in near(a, &b.bbox(), limit) {
        if gap > limit.get() {
            break;
        }
        for (gap, g) in near(b, &a.face_bbox(f), limit) {
            if gap > limit.get() {
                break;
            }
            let before = limit.get();
            s.faces(f, g);
            if std::mem::take(&mut s.failed) {
                again.push((f, g, before));
            }
        }
    }
    // Two faces can have too many places with about the same distance to look at them all.
    // None of these matter when the other faces come closer, which is known by now.
    for (f, g, before) in again {
        if limit.get() < before {
            s.faces(f, g);
        } else {
            s.failed = true;
        }
    }
    s
}

/// The faces whose box may be within the limit of another box, the closest first.
/// The order depends on the body alone and not on what was asked before, so the
/// same holds for the place where a search stops.
fn near(body: &Body, bb: &Aabb, limit: &Cell<f64>) -> SmallVec<[(f64, FaceId); 16]> {
    let mut out: SmallVec<[(f64, FaceId); 16]> = SmallVec::new();
    body.index.near_box(body, bb, limit, |f| {
        let gap = body.face_bbox(f).gap2(bb);
        if gap <= limit.get() {
            out.push((gap, f));
        }
    });
    out.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    out
}

impl<'a> Search<'a> {
    fn take(&mut self, dist: f64, p: [Point; 2], on: [Entity; 2]) {
        if sq(dist) < self.limit.get() {
            self.best = Some(Pair { dist, p, on });
            self.limit.set(if dist <= self.enough { -1.0 } else { sq(dist) });
        }
    }

    /// [`Search::take`] for a point `p` of the body with the number `side` and a
    /// point of the other one.
    fn take_from(&mut self, side: usize, p: Point, on: Entity, q: Point, other: Entity) {
        let (p, on) = if side == 0 { ([p, q], [on, other]) } else { ([q, p], [other, on]) };
        self.take(p[0].dist(p[1]), p, on);
    }

    /// Goes from one body to the closest point of the other and back a few times.
    /// This is close to the answer more often than not, and rules out most pairs of
    /// faces.
    fn guess(&mut self) {
        let [a, b] = self.bodies;
        let mut q = b.bbox().center();
        let mut last = f64::INFINITY;
        for _ in 0..4 {
            let Some(x) = closest_within(a, q, last) else { return };
            let Some(y) = closest_within(b, x.p, f64::INFINITY) else { return };
            self.take(y.dist, [x.p, y.p], [x.on, y.on]);
            let closer = y.dist < 0.99 * last;
            if !closer {
                return;
            }
            (q, last) = (y.p, y.dist);
        }
    }

    /// The edges of a face that belong to it and may matter. An edge belongs to the
    /// first of its faces, so that it is looked at once.
    fn edges(&self, side: usize, f: FaceId, other: &Aabb) -> Edges<'a> {
        let body = self.bodies[side];
        let mut out = Edges::new();
        for fin in body.face(f).fins() {
            let e = body.edge(fin.edge);
            let first = e.uses.first().is_none_or(|u| u.face == f);
            if first && e.geom.bbox.gap2(other) <= self.limit.get() {
                out.push((fin.edge, e));
            }
        }
        out
    }

    fn faces(&mut self, f: FaceId, g: FaceId) {
        let [a, b] = self.bodies;
        let boxes = [a.face_bbox(f), b.face_bbox(g)];
        if boxes[0].gap2(&boxes[1]) > self.limit.get() {
            return;
        }
        let ids = [f, g];
        let edges = [self.edges(0, f, &boxes[1]), self.edges(1, g, &boxes[0])];
        for side in 0..2 {
            for &(id, e) in &edges[side] {
                self.edge_face(side, id, e, ids[1 - side], &boxes[1 - side]);
            }
        }
        for &(i, x) in &edges[0] {
            for &(j, y) in &edges[1] {
                self.edge_edge((i, x), (j, y));
            }
        }
        for side in 0..2 {
            self.tips(side, ids, &edges[1 - side]);
        }
        self.insides(ids, &boxes);
    }

    /// A point of one body against the inside of a face of the other.
    fn point_face(&mut self, side: usize, p: Point, on: Entity, g: FaceId) {
        let body = self.bodies[1 - side];
        let bb = body.face_bbox(g);
        if bb.dist2(p) > self.limit.get() {
            return;
        }
        let q = foot(&surface(body, g), p);
        if p.dist2(q) >= self.limit.get() {
            return;
        }
        if holds(body, g, q) {
            return self.take_from(side, p, on, q, Entity::Face(g));
        }
        // On a free-form surface there can be another place that is closer than all
        // around it.
        if let Some(part) = part(body, g) {
            let limit = self.limit;
            let good = part.near_point(p, limit, &mut |uv| {
                let q = part.s.eval(uv);
                if p.dist2(q) < limit.get() && holds(body, g, q) {
                    self.take_from(side, p, on, q, Entity::Face(g));
                }
            });
            self.failed |= !good;
        }
    }

    /// A point of one body against an edge of the other, with its ends.
    fn point_edge(&mut self, side: usize, p: Point, on: Entity, id: EdgeId, e: &Edge) {
        if e.geom.bbox.dist2(p) <= self.limit.get() {
            let c = nearest_on(self.bodies[1 - side], id, p);
            self.take_from(side, p, on, c.p, c.on);
        }
    }

    /// The ends of an edge.
    fn ends(&self, side: usize, e: &Edge) -> SmallVec<[(Point, Entity); 2]> {
        let ends = e.v.iter().filter(|v| v.is_some());
        ends.map(|&v| (self.bodies[side].vertex(v).p, Entity::Vertex(v))).collect()
    }

    /// An edge with its ends against the inside of a face.
    fn edge_face(&mut self, side: usize, id: EdgeId, e: &Edge, g: FaceId, bb: &Aabb) {
        let gap = e.geom.bbox.gap2(bb);
        if gap > self.limit.get() {
            return;
        }
        for (p, on) in self.ends(side, e) {
            self.point_face(side, p, on, g);
        }
        let body = self.bodies[1 - side];
        let s = &*surface(body, g);
        if gap <= TOL * TOL && self.limit.get() >= 0.0 && self.edge_meets(side, id, e, g) {
            return;
        }
        let geom = &e.geom;
        let mut at = Params::new();
        if critical::on_curve(&geom.curve, s, &mut at) {
            for t in at {
                if let Some(t) = within(geom, t) {
                    self.point_face(side, geom.curve.eval(t), Entity::Edge(id), g);
                }
            }
        } else if let Some(part) = part(body, g) {
            let limit = self.limit;
            part.near_edge(geom, limit, &mut |t, uv| {
                let (p, q) = (geom.curve.eval(t), part.s.eval(uv));
                if p.dist2(q) < limit.get() && holds(body, g, q) {
                    self.take_from(side, p, Entity::Edge(id), q, Entity::Face(g));
                }
            });
        } else {
            let limit = self.limit;
            smooth::along(
                geom,
                |p| s.dist(p),
                limit,
                |t| self.point_face(side, geom.curve.eval(t), Entity::Edge(id), g),
            );
        }
    }

    /// Whether an edge meets the inside of a face. Such a place is taken.
    fn edge_meets(&mut self, side: usize, id: EdgeId, e: &Edge, g: FaceId) -> bool {
        let body = self.bodies[1 - side];
        let (geom, s) = (&e.geom, &*surface(body, g));
        if let (Curve::Line { .. }, Surface::Plane(_)) = (&geom.curve, s) {
            let (x, y) = (s.dist(geom.start()), s.dist(geom.end()));
            if x.abs().min(y.abs()) > TOL && x * y > 0.0 {
                return false;
            }
        }
        let mut on = |t: f64| {
            let p = geom.curve.eval(t);
            let meets = holds(body, g, p);
            if meets {
                self.take_from(side, p, Entity::Edge(id), foot(s, p), Entity::Face(g));
            }
            meets
        };
        match curve_surface(&geom.curve, geom.t0, geom.t1, s, TOL) {
            // Either all of it is in the face, or it crosses an edge of the face.
            Zeros::Everywhere => on(geom.t0),
            Zeros::At(z) => z.iter().any(|z| on(z.t)),
        }
    }

    fn edge_edge(&mut self, (i, x): (EdgeId, &Edge), (j, y): (EdgeId, &Edge)) {
        let (a, b) = (&*x.geom, &*y.geom);
        if a.bbox.gap2(&b.bbox) > self.limit.get() {
            return;
        }
        for (p, on) in self.ends(0, x) {
            self.point_edge(0, p, on, j, y);
        }
        for (p, on) in self.ends(1, y) {
            self.point_edge(1, p, on, i, x);
        }
        let mut at = Params::new();
        if critical::on_curves(&a.curve, &b.curve, &mut at) {
            for t in at {
                if let Some(t) = within(a, t) {
                    self.point_edge(0, a.curve.eval(t), Entity::Edge(i), j, y);
                }
            }
            return;
        }
        let limit = self.limit;
        let on = [Entity::Edge(i), Entity::Edge(j)];
        let good = smooth::between_curves(a, b, limit, |s, t| {
            let p = [a.curve.eval(s), b.curve.eval(t)];
            self.take(p[0].dist(p[1]), p, on);
        });
        self.failed |= !good;
    }

    /// The tip of a cone, or a pole, in the face of one body against the face of the
    /// other.
    fn tips(&mut self, side: usize, ids: [FaceId; 2], others: &Edges) {
        let (body, id) = (self.bodies[side], ids[side]);
        for p in tips(&body.face(id).surface) {
            let far = self.bodies[1 - side].face_bbox(ids[1 - side]).dist2(p) > self.limit.get();
            if far || !holds(body, id, p) {
                continue;
            }
            let on = Entity::Face(id);
            self.point_face(side, p, on, ids[1 - side]);
            for (j, y) in others {
                self.point_edge(side, p, on, *j, y);
            }
            for q in tips(&self.bodies[1 - side].face(ids[1 - side]).surface) {
                if holds(self.bodies[1 - side], ids[1 - side], q) {
                    self.take_from(side, p, on, q, Entity::Face(ids[1 - side]));
                }
            }
        }
    }

    /// The insides of two faces.
    fn insides(&mut self, ids: [FaceId; 2], boxes: &[Aabb; 2]) {
        let [a, b] = self.bodies;
        let (s, t) = (&*surface(a, ids[0]), &*surface(b, ids[1]));
        let flat = s.is_plane() && t.is_plane();
        if flat || boxes[0].gap2(&boxes[1]) > self.limit.get() {
            return;
        }
        let limit = self.limit;
        let mut both = |p: Point, q: Point| {
            let good = p.dist2(q) < limit.get() && holds(a, ids[0], p) && holds(b, ids[1], q);
            if good {
                self.take(p.dist(q), [p, q], ids.map(Entity::Face));
            }
            good
        };
        let end = match (part(a, ids[0]), part(b, ids[1])) {
            (None, None) => {
                critical::on_surfaces(s, t, &mut |x| {
                    let p = foot(s, x);
                    both(p, foot(t, p));
                });
                // Formulas do not tell whether the surfaces cross.
                Settled::Crosses
            }
            (Some(x), None) => x.near_surface(t, limit, &mut |uv| {
                let p = x.s.eval(uv);
                if both(p, foot(t, p)) {
                    let [p, q] = x.refine(uv, |p| foot(t, p));
                    both(p, q);
                }
            }),
            (None, Some(y)) => y.near_surface(s, limit, &mut |uv| {
                let q = y.s.eval(uv);
                if both(foot(s, q), q) {
                    let [q, p] = y.refine(uv, |q| foot(s, q));
                    both(p, q);
                }
            }),
            (Some(x), Some(y)) => x.near_free(&y, limit, &mut |u, mut v| {
                if both(x.s.eval(u), y.s.eval(v)) {
                    let [p, q] = x.refine(u, |p| {
                        v = y.near(p, v);
                        y.s.eval(v)
                    });
                    both(p, q);
                }
            }),
        };
        self.failed |= end == Settled::Not;
        if end != Settled::Clear && limit.get() >= 0.0 && boxes[0].gap2(&boxes[1]) <= TOL * TOL {
            self.faces_meet(ids, boxes);
        }
    }

    /// Looks for a closed curve in which the insides of two faces meet. Any other
    /// curve gets to an edge.
    fn faces_meet(&mut self, ids: [FaceId; 2], boxes: &[Aabb; 2]) {
        let [a, b] = self.bodies;
        let (f, g) = (a.face(ids[0]), b.face(ids[1]));
        let region = boxes[0].grow(TOL).intersection(boxes[1].grow(TOL));
        let reach = 0.5 * region.diagonal() + TOL;
        if [f, g].iter().any(|x| x.surface.dist(region.center()).abs() > reach) {
            return;
        }
        let mut on = |p: Point| {
            if self.limit.get() >= 0.0 && holds(a, ids[0], p) && holds(b, ids[1], p) {
                let p = [foot(&f.surface, p), foot(&g.surface, p)];
                self.take(p[0].dist(p[1]), p, ids.map(Entity::Face));
            }
        };
        match intersect_surfaces(&f.surface, &g.surface, &region, TOL) {
            SurfacePair::Meets { curves, singular } => {
                curves.iter().filter(|c| c.closed).for_each(|c| on(c.curve.eval(c.t0)));
                singular.into_iter().for_each(on);
            }
            // Faces without an edge have nothing else to show that they meet.
            SurfacePair::Coincident(_) => {
                for (body, id) in [(a, ids[0]), (b, ids[1])] {
                    if body.face(id).loops.is_empty() {
                        body.chart(id).interior_point().into_iter().for_each(&mut on);
                    }
                    for fin in body.face(id).fins() {
                        let e = body.edge(fin.edge);
                        if e.is_ring() {
                            on(e.geom.start());
                        }
                    }
                }
            }
            SurfacePair::Unknown => self.failed = true,
        }
    }

    /// The edge or vertex that a point is on, when it is one of a face.
    pub fn name(&self, side: usize, p: Point, on: Entity) -> Entity {
        let body = self.bodies[side];
        match on {
            Entity::Face(f) if body.locate(f, p, TOL) == Spot::On => {
                let near = body.face(f).fins().map(|x| (nearest_on(body, x.edge, p), x.edge));
                let least = |a: &(Closest, EdgeId), b: &(Closest, EdgeId)| {
                    a.0.dist.total_cmp(&b.0.dist).then(a.1.cmp(&b.1))
                };
                near.min_by(least).map_or(on, |x| on_edge(body, x.1, p))
            }
            Entity::Edge(e) => on_edge(body, e, p),
            on => on,
        }
    }
}

/// The parameter of an edge that stands for `t` on its curve, if there is one.
fn within(g: &EdgeGeom, t: f64) -> Option<f64> {
    let t = match g.curve {
        Curve::Circle { .. } => wrap_angle(t, g.t0),
        _ => t,
    };
    (t >= g.t0 && t <= g.t1).then_some(t)
}

/// Whether a point of the surface of a face is in the face or on its border.
fn holds(body: &Body, f: FaceId, p: Point) -> bool {
    body.face_bbox(f).grow(TOL).contains(p) && body.locate(f, p, TOL) != Spot::Out
}

/// The surface of a face, which is a plane for a flat free-form one.
fn surface(body: &Body, f: FaceId) -> Cow<'_, Surface> {
    let s = &body.face(f).surface;
    s.free().and_then(plane_of).map_or(Cow::Borrowed(s), Cow::Owned)
}

/// The part of a free-form surface that holds a face. None for a flat one.
pub(crate) fn part(body: &Body, f: FaceId) -> Option<Part<'_>> {
    let s = body.face(f).surface.free().filter(|s| plane_of(s).is_none())?;
    Some(Part { s, range: body.chart(f).ranges(s) })
}
