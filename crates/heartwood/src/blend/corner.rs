//! How strips end at a vertex.
//!
//! A vertex is seen as the ring of edges and faces around it. Between two
//! neighbouring blended edges the contact curves of their strips meet on the
//! face they share; between a blended edge and one that stays, the contact
//! curve meets the edge that stays. These points come first, each from an exact
//! intersection, and the new edges are drawn between them.

use super::guard::{crosses, is_on};
use super::splice::{Job, Skin};
use super::star::{Spoke, Star, continues, is_convex, leaves};
use super::strip::{FLAT, Strip, offset};
use super::{BlendError, Few};
use crate::TOL;
use crate::geom::{Curve, SectionCurve, Surface};
use crate::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use crate::math::{Aabb, Frame, Point, Vec3, unwrap_near};
use crate::topo::{Edge, EdgeGeom, EdgeId, Face, FaceId, Fin, VertId};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::TAU;

/// What happens at a vertex. The numbers are positions in the star.
pub enum Plan {
    /// One strip that ends on the faces that are not beside it.
    Runout(usize),
    /// Two strips that continue each other.
    Joint(usize, usize),
    /// Two strips that cut each other, with one edge below them.
    Mitre(usize, usize),
    /// Two strips that cut each other from one of their faces to the other.
    Ridge,
    /// Strips of one radius that end on a common ball.
    Ball(Few<usize>),
    /// Chamfers that meet in one point.
    Point(Few<usize>),
    /// One of three edges is blended as if it were alone. The other blends go
    /// around it, along the edge that it leaves on the face between them.
    Bend(usize),
    /// One of three chamfers runs through to the face across, and the two others
    /// end on it.
    Across(usize),
    /// `first` has to be blended before `rest`.
    Later { first: EdgeId, rest: Few<EdgeId> },
}

/// Where a contact curve meets an edge that stays.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// Parameter on the contact curve.
    pub t: f64,
    /// Parameter on the edge.
    pub s: f64,
    pub p: Point,
}

/// A piece of a curve between two points, and whether it runs from the first
/// one to the second.
pub struct Piece {
    pub geom: EdgeGeom,
    pub fwd: bool,
}

/// The side of a strip that comes after its edge, counter-clockwise around the
/// vertex at this end of it.
pub fn after(end: usize) -> usize {
    end
}

impl Job<'_> {
    pub fn strip_at(&self, s: Spoke) -> &Strip {
        &self.strips[self.strip_of[&s.edge.0] as usize]
    }

    pub fn corner(&self, star: &Star, i: usize) -> BlendError {
        BlendError::Corner { edge: star.spokes[i].edge, vertex: star.vert }
    }

    /// Decides what to do at a vertex.
    pub fn plan(&self, star: &Star) -> Result<Plan, BlendError> {
        let n = star.len();
        let ks: Few<usize> =
            (0..n).filter(|&i| self.strip_of.contains_key(&star.spokes[i].edge.0)).collect();
        let edge = |i: usize| star.spokes[i].edge;
        let strip = |i: usize| self.strip_at(star.spokes[i]);
        let refuse = Err(self.corner(star, ks[0]));
        let alike = ks.iter().all(|&i| strip(i).convex == strip(ks[0]).convex);
        let same_size = ks.iter().all(|&i| strip(i).size.is_like(strip(ks[0]).size));
        let round = strip(ks[0]).radius().is_some();
        let steps = ks.iter().any(|&i| strip(i).has_step());
        let later = |first: usize| {
            // A strip that covers a narrow wall goes before the others. They would
            // give the wall more edges, and then it can no longer be left out.
            let covers = |&i: &usize| strip(i).has_step();
            let other = ks.iter().copied().find(covers).filter(|_| !covers(&first));
            let first = other.unwrap_or(first);
            let rest = ks.iter().filter(|&&i| i != first).map(|&i| edge(i)).collect();
            Ok(Plan::Later { first: edge(first), rest })
        };
        let by_size = self.by_size(star, &ks);
        let largest = || by_size[0];
        if let [i] = ks[..] {
            for j in (0..n).filter(|&j| j != i) {
                if continues(self.body, star.spokes[i], star.spokes[j]) {
                    return Err(BlendError::Continues { edge: edge(i), next: edge(j) });
                }
            }
            return Ok(Plan::Runout(i));
        }
        if let [i, j] = ks[..]
            && continues(self.body, star.spokes[i], star.spokes[j])
        {
            return if alike { Ok(Plan::Joint(i, j)) } else { refuse };
        }
        // Edges that touch leave no room for a corner between them.
        let way = |i: usize| leaves(self.body.edge(edge(i % n)), star.spokes[i % n].end);
        if (0..n).any(|i| way(i).dot(way(i + 1)) > 0.0 && way(i).cross(way(i + 1)).norm() <= FLAT) {
            return refuse;
        }
        if n == 2 && ks.len() == 2 {
            return if alike { Ok(Plan::Ridge) } else { refuse };
        }
        if let [i, j] = ks[..] {
            for (i, j) in [(i, j), (j, i)] {
                if (i + 1) % n != j {
                    continue;
                }
                if !alike && n == 3 && !steps {
                    // The one like the third edge goes first.
                    let l = (j + 1) % n;
                    let first =
                        if strip(i).convex == is_convex(self.body, star.spokes[l]) { i } else { j };
                    return Ok(self.through(star, &[first, i + j - first], round));
                }
                if !alike {
                    return refuse;
                }
                if n == 3 {
                    let l = (j + 1) % n;
                    let u = star.spokes[l];
                    let (si, sj) = (star.spokes[i], star.spokes[j]);
                    let a = self.hit(si, 1 - after(si.end), u, true);
                    let b = self.hit(sj, after(sj.end), u, true);
                    return match (a, b) {
                        (Some(_), Some(_)) => Ok(Plan::Mitre(i, j)),
                        // The one that runs past the end of the edge.
                        (None, Some(_)) => later(i),
                        (Some(_), None) => later(j),
                        (None, None) => later(largest()),
                    };
                }
                return later(largest());
            }
            return if alike { later(largest()) } else { refuse };
        }
        if steps {
            return refuse;
        }
        if ks.len() < n {
            return if alike && !round { later(largest()) } else { refuse };
        }
        if alike && round && same_size {
            return Ok(Plan::Ball(ks));
        }
        if alike && !round && self.flats_meet(star).is_some() {
            return Ok(Plan::Point(ks));
        }
        if n == 3 {
            for i in 0..3 {
                let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                let odd = strip(j).convex == strip(k).convex && strip(i).convex != strip(j).convex;
                let pair = self.bend_size(star, i);
                if odd && (pair.is_some() || !round) {
                    return Ok(self.through(star, &[i, j, k], round));
                }
                if alike && round && pair.is_some() {
                    // Two equal ones and a different one.
                    return if strip(i).radius() > strip(j).radius() {
                        Ok(Plan::Bend(i))
                    } else {
                        Err(BlendError::Unsupported(edge(i)))
                    };
                }
            }
        }
        if n == 3
            && !round
            && let Some(&i) = by_size.iter().find(|&&i| self.across(&star.turned(i)).is_some())
        {
            return Ok(Plan::Across(i));
        }
        if alike && !round { later(largest()) } else { refuse }
    }

    /// The one with the larger reach first, and the lower handle when they are
    /// equal.
    fn by_size(&self, star: &Star, ks: &[usize]) -> Few<usize> {
        let mut ks: Few<usize> = ks.into();
        let key = |i: usize| (self.strip_at(star.spokes[i]).reach(), star.spokes[i].edge);
        ks.sort_by(|&i, &j| key(j).0.total_cmp(&key(i).0).then(key(i).1.cmp(&key(j).1)));
        ks
    }

    /// The strip that goes first at a mixed corner, best `list[0]`. Chamfers
    /// that find no matching piece around it can still end on it, or on the
    /// largest of the others.
    fn through(&self, star: &Star, list: &[usize], round: bool) -> Plan {
        let i = list[0];
        if round || self.bend(&star.turned(i)).is_ok() {
            return Plan::Bend(i);
        }
        let others = self.by_size(star, &list[1..]);
        let through =
            [i].into_iter().chain(others).find(|&i| self.across(&star.turned(i)).is_some());
        through.map_or(Plan::Bend(i), Plan::Across)
    }

    /// Ends all strips at a vertex.
    pub fn solve(&mut self, star: &Star) -> Result<(), BlendError> {
        match self.plan(star)? {
            Plan::Runout(i) => self.runout(star.turned(i)),
            Plan::Joint(i, j) => self.joint(star, i, j).ok_or_else(|| self.corner(star, i)),
            Plan::Mitre(i, j) => self.mitre(star, i, j).ok_or_else(|| self.corner(star, i)),
            Plan::Ridge => self.ridge(star).ok_or_else(|| self.corner(star, 0)),
            Plan::Ball(_) => self.ball(star).ok_or_else(|| self.corner(star, 0)),
            Plan::Point(_) => self.point(star).ok_or_else(|| self.corner(star, 0)),
            Plan::Bend(i) => {
                let star = star.turned(i);
                let ends = self.bend(&star)?;
                self.end_bend(&star, ends);
                Ok(())
            }
            Plan::Across(i) => {
                let star = star.turned(i);
                let ends = self.across(&star).ok_or_else(|| self.corner(&star, 0))?;
                self.end_across(&star, ends);
                Ok(())
            }
            Plan::Later { first, .. } => Err(BlendError::Corner { edge: first, vertex: star.vert }),
        }
    }

    /// Where the contact curve of a strip meets the edge `u`, near the vertex
    /// they come from. `direct` when the edge ends at the vertex of the strip.
    /// `None` when it misses the edge, or meets it beyond its far end.
    pub fn hit(&self, sp: Spoke, side: usize, u: Spoke, direct: bool) -> Option<Hit> {
        let s = self.strip_at(sp);
        let curve = s.sides[side].curve.as_ref()?;
        let face = self.body.face(s.sides[side].face);
        let edge = self.body.edge(u.edge);
        let fin = edge.uses.iter().find(|x| x.face == s.sides[side].face)?;
        let other = self.body.face(edge.mate(fin.fwd).face);
        let away = if sp.end == 1 { 1.0 } else { -1.0 };
        let wide = direct && self.is_wide(sp, side, u);
        let sign = if wide { 1.0 } else { -1.0 };
        let (t0, t1) = (s.geom.t0, s.geom.t1);
        let v = if sp.end == 0 { t0 } else { t1 };
        let mut room = (20.0 * s.reach() + TOL) / s.speed();
        if curve.period().is_some() {
            room = room.min((TAU - (t1 - t0)).max(0.0));
        }
        let mut best: Option<Hit> = None;
        for t in pierce(curve, t0 - room, t1 + room, &other.surface) {
            if best.is_some_and(|b| (b.t - v).abs() <= (t - v).abs()) {
                continue;
            }
            let (p, d) = curve.d1(t);
            let Some(mut x) = param_on(edge, u.end, p) else { continue };
            // Drawn on beyond the vertex, a long arc comes around to itself.
            if let (true, Some(turn)) = (wide, edge.geom.curve.period()) {
                if u.end == 1 && x < edge.geom.t1 - FLAT {
                    x += turn;
                } else if u.end == 0 && x > edge.geom.t0 + FLAT {
                    x -= turn;
                }
            }
            let leaves = d.unit().dot(into(face, edge, fin.fwd, x)) * away * sign;
            // Where the two only touch, the curve has to come from inside of the
            // face. A curve that touches the outline from outside misses it.
            let comes_from_inside = || {
                let q = curve.eval(t - away * 0.05 * s.reach() / s.speed());
                let y = edge.geom.curve.project(q, x - 0.5 * TAU);
                (q - edge.geom.curve.eval(y)).dot(into(face, edge, fin.fwd, y)) >= -TOL
            };
            if leaves > FLAT || leaves > -FLAT && (wide || comes_from_inside()) {
                best = Some(Hit { t, s: x, p });
            }
        }
        // Where a wall was taken out, the face beyond can grow back under it.
        let back = if s.has_step_at(side) { 20.0 * s.past_step() } else { 0.0 };
        let g = &edge.geom;
        best.filter(|h| {
            let (gone, over) =
                if u.end == 0 { (g.t1 - h.s, g.t0 - h.s) } else { (h.s - g.t0, h.s - g.t1) };
            let l = g.curve.d1(h.s).1.norm();
            gone * l >= -TOL
                && if wide { self.is_free(face, u, h.s) } else { over * l <= back + TOL }
        })
    }

    /// Whether a strip ends inside its face, on the edge `u` drawn on beyond the
    /// vertex, because the corner of the face is wider than half a turn there.
    fn is_wide(&self, sp: Spoke, side: usize, u: Spoke) -> bool {
        let s = self.strip_at(sp);
        let id = s.sides[side].face;
        let edge = self.body.edge(u.edge);
        let Some(fin) = edge.uses.iter().find(|x| x.face == id) else { return false };
        let t = if sp.end == 0 { s.geom.t0 } else { s.geom.t1 };
        let far = s.step(t).filter(|_| s.has_step_at(side));
        let v = far.unwrap_or(s.geom.curve.eval(t));
        let x = if u.end == 0 { edge.geom.t0 } else { edge.geom.t1 };
        // This needs a corner to look at: next to a wall that was taken out, the
        // two edges can start at different places.
        let way = leaves(self.body.edge(sp.edge), sp.end);
        edge.geom.curve.eval(x).dist(v) <= TOL
            && way.dot(into(self.body.face(id), edge, fin.fwd, x)) < -FLAT
    }

    /// Whether an edge that is drawn on beyond its vertex, up to `to`, meets no
    /// other edge of its loop. The guard looks after the other loops.
    fn is_free(&self, face: &Face, u: Spoke, to: f64) -> bool {
        let g = &self.body.edge(u.edge).geom;
        let from = if u.end == 0 { g.t0 } else { g.t1 };
        let new = EdgeGeom::new(g.curve.clone(), from.min(to), from.max(to));
        let near = new.bbox.grow(TOL);
        let speed = g.curve.d1(from).1.norm();
        let on_way = |t: f64| {
            let far = (t - from) * (to - from).signum() * speed;
            far > 10.0 * TOL && far <= (to - from).abs() * speed + TOL
        };
        let Some(l) = face.loops.iter().find(|l| l.iter().any(|x| x.edge == u.edge)) else {
            return false;
        };
        l.iter().filter(|x| x.edge != u.edge).all(|x| {
            let e = self.body.edge(x.edge);
            if !e.geom.bbox.overlaps(&near) {
                return true;
            }
            let touches = |q: Point| {
                let t = g.curve.project(q, new.t0);
                on_way(t) && g.curve.eval(t).dist(q) <= TOL
            };
            let beyond = &self.body.face(e.mate(x.fwd).face).surface;
            let crosses = |&t: &f64| {
                on_way(t)
                    && param_on(e, 0, g.curve.eval(t))
                        .is_some_and(|x| x >= e.geom.t0 && x <= e.geom.t1)
            };
            !touches(e.geom.start())
                && !touches(e.geom.end())
                && !pierce(&g.curve, new.t0, new.t1, beyond).iter().any(crosses)
        })
    }

    /// Where the contact curves of two neighbouring strips cross on the face
    /// between them: the parameters on both and the point.
    pub fn cross(&self, a: Spoke, b: Spoke) -> Option<(f64, f64, Point)> {
        let (sa, sb) = (self.strip_at(a), self.strip_at(b));
        let (ia, ib) = (after(a.end), 1 - after(b.end));
        let (ca, cb) = (sa.sides[ia].curve.as_ref()?, sb.sides[ib].curve.as_ref()?);
        let face = self.body.face(sa.sides[ia].face);
        let cut = cutter(face, cb);
        let (t0, t1) = (sa.geom.t0, sa.geom.t1);
        let v = if a.end == 0 { t0 } else { t1 };
        let vb = if b.end == 0 { sb.geom.t0 } else { sb.geom.t1 };
        let mut room = 20.0 * (sa.reach() + sb.reach()) / sa.speed();
        if ca.period().is_some() {
            room = room.min((TAU - (t1 - t0)).max(0.0));
        }
        let mut best: Option<(f64, f64, Point)> = None;
        for t in pierce(ca, t0 - room, t1 + room, &cut) {
            let p = ca.eval(t);
            let x = sb.station(p, vb);
            if cb.eval(x).dist(p) <= TOL && best.is_none_or(|b| (t - v).abs() < (b.0 - v).abs()) {
                best = Some((t, x, p));
            }
        }
        best
    }

    /// The curve in which a strip meets the face `id`, from `p` to `q`, for a
    /// corner at `v`. The ends lie on edges of the face, at the given places on
    /// them, or are `None` where they do not.
    pub fn across_face(
        &self,
        s: &Strip,
        id: FaceId,
        [p, q]: [Point; 2],
        ends: [Option<(Spoke, f64)>; 2],
        v: Point,
    ) -> Option<Piece> {
        // A groove meets a strip in a loop, and both halves of it can be equally
        // far from the corner. Only one of them leaves the edges the right way.
        // This only decides between several curves, because a face can also have
        // grown where a wall was taken out. Where it does not help either, the
        // strip ends at the first one that it comes to.
        let ways = ends.map(|e| {
            let (u, t) = e?;
            Some((self.side_way(s, id, u, t), self.way_back(u, t)))
        });
        let fits = |way: &Option<(Option<Vec3>, Vec3)>, d: Vec3| {
            let Some((side, back)) = way else { return true };
            let x = side.map_or(0.0, |w| w.dot(d));
            // A round leaves its contact curve along the face beside it. So it
            // starts out along the edge, towards the corner.
            let y = back.dot(d);
            if x.abs() <= 1e-4 && y.abs() > 0.99 { y > 0.0 } else { x > -FLAT }
        };
        let mid = 0.5 * (s.geom.t0 + s.geom.t1);
        let away = if s.station(v, mid) < mid { -1.0 } else { 1.0 };
        choose(&s.surface, &self.body.face(id).surface, [p, q], v, |c, t0, t1, fwd| {
            let (d0, d1) = (c.tangent(t0), -c.tangent(t1));
            let out = if fwd { [d0, d1] } else { [d1, d0] };
            let good = ways.iter().zip(out).all(|(w, d)| fits(w, d));
            let m = c.eval(0.5 * (t0 + t1));
            s.shows(m, 1e-6).then(|| (good, away * s.station(m, mid) * s.speed()))
        })
    }

    /// The direction in which the end of a strip on the face `id` leaves the
    /// edge `u`. A strip at an outer edge takes away a part of the faces behind
    /// other outer edges, and makes the faces behind inner edges larger. At an
    /// inner edge it is the other way round. `None` where that is not clear.
    fn side_way(&self, s: &Strip, id: FaceId, u: Spoke, t: f64) -> Option<Vec3> {
        let edge = self.body.edge(u.edge);
        let g = &edge.geom;
        let mut uses = edge.uses.iter().filter(|x| x.face == id);
        let (Some(fin), None) = (uses.next(), uses.next()) else { return None };
        let slack = TOL / g.curve.d1(t).1.norm();
        if t < g.t0 - slack || t > g.t1 + slack {
            return None;
        }
        let inside = into(self.body.face(id), edge, fin.fwd, t);
        let rise = inside.dot(self.body.face(edge.mate(fin.fwd).face).normal(g.curve.eval(t)));
        if rise.abs() <= FLAT {
            return None;
        }
        Some(if (rise < 0.0) == s.convex { inside } else { -inside })
    }

    /// The direction along an edge from the parameter `t` back to the vertex of
    /// its spoke.
    fn way_back(&self, u: Spoke, t: f64) -> Vec3 {
        let g = &self.body.edge(u.edge).geom;
        let v = if u.end == 0 { g.t0 } else { g.t1 };
        let d = g.curve.tangent(t);
        if v < t { -d } else { d }
    }

    /// Ends one strip on the faces across its vertex. The strip is spoke 0.
    fn runout(&mut self, mut star: Star) -> Result<(), BlendError> {
        let sp = star.spokes[0];
        let s = self.strip_at(sp).clone();
        let refuse = BlendError::Corner { edge: sp.edge, vertex: star.vert };
        let narrow = BlendError::TooLarge { edge: sp.edge, limit: None };
        let (sa, sb) = (after(sp.end), 1 - after(sp.end));
        // An edge that the strip runs past is drawn into the vertex, and the
        // search goes on at its far end.
        let mut hits: SmallVec<[Hit; 6]> = SmallVec::new();
        'again: for tries in 0.. {
            let m = star.len() - 1;
            if m < 2 {
                return Err(refuse);
            }
            if tries > 12 {
                return Err(narrow);
            }
            hits.clear();
            let direct = tries == 0;
            for i in 1..=m {
                let u = star.spokes[i];
                if self.strip_of.contains_key(&u.edge.0) && i != 1 && i != m {
                    return Err(refuse);
                }
                let hit = if i == 1 {
                    self.hit(sp, sa, u, direct)
                } else if i == m {
                    self.hit(sp, sb, u, direct)
                } else {
                    self.leave(sp, &s, u)
                };
                match hit {
                    Some(h) => hits.push(h),
                    None => {
                        let side = if i == 1 { sa } else { sb };
                        let wide = direct && (i == 1 || i == m) && self.is_wide(sp, side, u);
                        if wide || self.strip_of.contains_key(&u.edge.0) {
                            return Err(narrow);
                        }
                        // A wall that rises beside the edge stays, and then the
                        // face behind it would fall apart.
                        if !self.is_swallowed(&s, u.edge) {
                            return Err(narrow);
                        }
                        star.draw_in(&self.walker, i).ok_or(narrow.clone())?;
                        if star.spokes[1..].iter().any(|x| x.edge == sp.edge) {
                            return Err(narrow);
                        }
                        continue 'again;
                    }
                }
            }
            break;
        }
        // On the other side of a notch the edge can go on, as another edge that
        // nobody asked to blend. The same goes for an edge a little further in
        // that the strip would take away over a long way.
        let mid = 0.5 * (s.geom.t0 + s.geom.t1);
        let goes_on = |&e: &EdgeId| {
            let g = &self.body.edge(e).geom;
            let c = &s.geom.curve;
            let on = |p: Point| c.eval(c.project(p, s.geom.t0)).dist(p) <= TOL;
            let along = s.station(g.end(), mid) - s.station(g.start(), mid);
            on(g.start()) && on(g.mid()) && on(g.end())
                || along.abs() * s.speed() > s.reach()
                    && is_convex(self.body, Spoke { edge: e, end: 0 }) == s.convex
        };
        // A place shortly before the end of the strip.
        let (t0, t1) = (s.geom.t0, s.geom.t1);
        let ends = hits.iter().map(|h| s.station(h.p, mid));
        let inner = if sp.end == 0 {
            ends.fold(t0, f64::max) + 0.01 * (t1 - t0)
        } else {
            ends.fold(t1, f64::min) - 0.01 * (t1 - t0)
        };
        let gone = &star.gone_edges;
        if gone.iter().any(goes_on)
            || gone
                .iter()
                .any(|&e| !self.is_swallowed(&s, e) || self.is_beyond(&s, &star, inner, e))
            || gone.iter().any(|&e| self.is_foot(&s, e))
            || self.pokes_out(&s, &star)
        {
            return Err(narrow);
        }
        let m = hits.len();
        let v = self.body.vertex(star.vert).p;
        let verts: SmallVec<[VertId; 6]> = hits.iter().map(|h| self.add_vert(h.p)).collect();
        let mut chain: Few<Fin> = SmallVec::new();
        for j in 0..m - 1 {
            // Between spokes j + 1 and j + 2.
            let id = star.faces[j + 1];
            let (p, q) = (hits[j].p, hits[j + 1].p);
            if p.dist(q) <= TOL {
                return Err(refuse);
            }
            let ends = [j, j + 1].map(|k| Some((star.spokes[k + 1], hits[k].s)));
            let piece = self.across_face(&s, id, [p, q], ends, v).ok_or(refuse.clone())?;
            let fin = self.add_piece(piece, [verts[j], verts[j + 1]]);
            chain.push(fin);
            self.insert(id, star.spokes[j + 2], fin);
        }
        for (i, h) in hits.iter().enumerate() {
            self.trim(star.spokes[i + 1], h.s, verts[i]);
        }
        self.end_strip(sp, [(hits[0].t, verts[0]), (hits[m - 1].t, verts[m - 1])], chain);
        self.gone.extend(&star);
        Ok(())
    }

    /// Whether an edge is the foot of a wall beside the strip, closer than the
    /// contact on that wall, over a long way. The ball comes to rest on such an
    /// edge, so a strip that goes on below it has the wrong shape. A wall with four
    /// edges is left out before, but others stay.
    ///
    /// A short foot belongs to something that stands over the end of the strip,
    /// which runs on into it. And the lower edge of a boss that hangs over the wall
    /// is no foot: the wall is below it, and there the ball touches it.
    fn is_foot(&self, s: &Strip, e: EdgeId) -> bool {
        let edge = self.body.edge(e);
        let g = &edge.geom;
        let p = g.start();
        let t = s.geom.curve.project(p, s.geom.t0);
        let out = p - s.geom.curve.eval(t);
        let long = (s.station(g.end(), t) - t).abs();
        let ends_wall = |i: usize| {
            let f = s.sides[i].face;
            let mut uses = edge.uses.iter().filter(|u| u.face == f);
            uses.any(|u| into(self.body.face(f), edge, u.fwd, g.t0).dot(out) < 0.0)
        };
        long > (s.reach() / s.speed()).min(0.5 * (s.geom.t1 - s.geom.t0))
            && (0..2).any(|i| s.passes(i, g).is_some() && ends_wall(i))
            && is_convex(self.body, Spoke { edge: e, end: 0 }) != s.convex
    }

    /// Whether an edge that was drawn into the vertex reaches out past all faces
    /// on which the strip ends. A boss beside the end of the edge can be narrower
    /// than the strip, and stands on such a face. The mouth of a slot is past the
    /// far wall of the slot, but not past the face around it. `inner` is a place
    /// shortly before the end. Farther away a strip around a groove can meet the
    /// same faces with its other end.
    fn is_beyond(&self, s: &Strip, star: &Star, inner: f64, e: EdgeId) -> bool {
        let g = &self.body.edge(e).geom;
        let slack = 10.0 * TOL / s.speed();
        let caps = &star.faces[1..star.len() - 1];
        places(&g.curve, g.t0, g.t1).any(|p| {
            let (c, t) = (s.along(p), s.station(p, inner));
            let (a, b) = if t < inner { (t + slack, inner) } else { (inner, t - slack) };
            let stops = |f: &FaceId| !pierce(&c, a, b, &self.body.face(*f).surface).is_empty();
            a < b && caps.iter().all(stops)
        })
    }

    /// Whether something that was drawn into the vertex reaches out through the
    /// strip. A notch beside the edge can have all its corners in the part that
    /// goes, and still be deeper than the strip.
    fn pokes_out(&self, s: &Strip, star: &Star) -> bool {
        let edge = |&e: &EdgeId| self.comes_through(s, e);
        let face = |&f: &FaceId| {
            let on = |p: Point| s.shows(p, TOL) && is_on(self.body, f, p);
            let region = self.body.face_bbox(f).grow(TOL);
            crosses(&s.surface, &self.body.face(f).surface, &region, on)
        };
        star.gone_edges.iter().any(edge) || star.gone_faces.iter().any(face)
    }

    /// Whether all of an edge is in the part that goes.
    fn is_swallowed(&self, s: &Strip, e: EdgeId) -> bool {
        let g = &self.body.edge(e).geom;
        places(&g.curve, g.t0, g.t1).all(|p| s.covers(p, 1e-6))
    }

    /// Whether an edge passes through the strip anywhere.
    fn comes_through(&self, s: &Strip, e: EdgeId) -> bool {
        let g = &self.body.edge(e).geom;
        let zeros = curve_surface(&g.curve, g.t0, g.t1, &s.surface, TOL);
        zeros.points().iter().any(|z| s.shows(g.curve.eval(z.t), 1e-6))
    }

    /// Where an edge that starts inside the blended part comes out through the
    /// strip. An edge of something that stands beside the blended edge, such as
    /// the rim under a boss, starts inside it and runs away from the strip. It
    /// grows back to the strip, at the other side of its start.
    fn leave(&self, sp: Spoke, s: &Strip, u: Spoke) -> Option<Hit> {
        let g = &self.body.edge(u.edge).geom;
        let c = &g.curve;
        let (from, sign) = if u.end == 0 { (g.t0, 1.0) } else { (g.t1, -1.0) };
        let long = g.t1 - g.t0;
        let back = match (c, c.period()) {
            (Curve::Section(_), _) => 0.0,
            (_, Some(turn)) => turn - long,
            _ => 20.0 * s.reach() / c.d1(from).1.norm(),
        };
        // The way from the vertex has to stay inside the part that goes, and
        // must not get to the other end of it.
        let mid = 0.5 * (s.geom.t0 + s.geom.t1);
        let is_short = |p: Point| {
            let t = s.station(p, mid);
            if sp.end == 0 { t <= s.geom.t1 } else { t >= s.geom.t0 }
        };
        let inside = |t: f64| places(c, from, t).all(|p| s.covers(p, 1e-6) && is_short(p));
        let first = |to: f64| {
            let (a, b) = (from.min(to), from.max(to));
            let zeros = curve_surface(c, a, b, &s.surface, TOL);
            let good = |&t: &f64| s.shows(c.eval(t), 1e-6);
            let near = |a: &f64, b: &f64| (a - from).abs().total_cmp(&(b - from).abs());
            zeros.points().iter().map(|z| z.t).filter(good).min_by(near).filter(|&t| inside(t))
        };
        // Where the edge comes from below the strip and goes on below it, the
        // shape alone does not tell which part of it stays.
        let t = match (first(from + sign * long), first(from - sign * back)) {
            (Some(t), None) | (None, Some(t)) => t,
            (Some(a), Some(b)) if (a - b).abs() * c.d1(from).1.norm() <= TOL => a,
            _ => return None,
        };
        Some(Hit { t: 0.0, s: t, p: c.eval(t) })
    }

    /// Joins two strips that continue each other.
    fn joint(&mut self, star: &Star, i: usize, j: usize) -> Option<()> {
        let n = star.len();
        let (a, b) = (star.spokes[i], star.spokes[j]);
        let (sa, sb) = (self.strip_at(a).clone(), self.strip_at(b).clone());
        let t = |s: &Strip, end: usize| if end == 0 { s.geom.t0 } else { s.geom.t1 };
        let (ta, tb) = (t(&sa, a.end), t(&sb, b.end));
        // The point after `a` is the one before `b`, and the other way round.
        let p = [after(a.end), 1 - after(a.end)].map(|k| sa.contact(k, ta));
        let q = [1 - after(b.end), after(b.end)].map(|k| sb.contact(k, tb));
        if p[0].dist(q[0]) > TOL || p[1].dist(q[1]) > TOL {
            return None;
        }
        let mut verts = [VertId::NONE; 2];
        for (k, (from, to)) in [(i, j), (j, i)].into_iter().enumerate() {
            let side = if k == 0 { after(a.end) } else { 1 - after(a.end) };
            let other = if k == 0 { 1 - after(b.end) } else { after(b.end) };
            verts[k] = self.contact_vert([(a.edge, side), (b.edge, other)], p[k]);
            match (to + n - from) % n {
                1 => {}
                2 => {
                    let u = star.spokes[(from + 1) % n];
                    let s = param_on(self.body.edge(u.edge), u.end, p[k])?;
                    self.trim(u, s, verts[k]);
                }
                _ => return None,
            }
        }
        let geom = sa.section(ta, after(a.end));
        let fin = self.add_piece(Piece { geom, fwd: true }, verts);
        self.end_strip(a, [(ta, verts[0]), (ta, verts[1])], smallvec![fin]);
        self.end_strip(b, [(tb, verts[1]), (tb, verts[0])], smallvec![turn(fin)]);
        self.gone.extend(star);
        Some(())
    }

    /// Ends two strips on the curve in which they cut each other. It starts on
    /// the face they share. Strips that reach the edge below them in one point
    /// end there. Otherwise the curve leaves one strip on its other face, and
    /// the strip that reaches further ends on that face.
    fn mitre(&mut self, star: &Star, i: usize, j: usize) -> Option<()> {
        let n = star.len();
        let (a, b) = (star.spokes[i], star.spokes[j]);
        let l = (j + 1) % n;
        let u = star.spokes[l];
        let (ta, tb, p) = self.cross(a, b)?;
        let ha = self.hit(a, 1 - after(a.end), u, true)?;
        let hb = self.hit(b, after(b.end), u, true)?;
        let (sa, sb) = (self.strip_at(a).clone(), self.strip_at(b).clone());
        let v = self.body.vertex(star.vert).p;
        let mitre = |q: Point| {
            let shows = |x: Point| sa.shows(x, 1e-6) && sb.shows(x, 1e-6);
            between(&sa.surface, &sb.surface, p, q, v, shows)
        };
        if ha.p.dist(hb.p) <= TOL {
            let piece = mitre(ha.p)?;
            let verts = [self.add_vert(p), self.add_vert(ha.p)];
            let fin = self.add_piece(piece, verts);
            self.trim(u, ha.s, verts[1]);
            self.end_strip(a, [(ta, verts[0]), (ha.t, verts[1])], smallvec![fin]);
            self.end_strip(b, [(hb.t, verts[1]), (tb, verts[0])], smallvec![turn(fin)]);
            self.gone.extend(star);
            return Some(());
        }
        let first = ha.p.dist2(v) > hb.p.dist2(v);
        let (long, short) = if first { (&sa, &sb) } else { (&sb, &sa) };
        let (far, near) = if first { (ha, hb) } else { (hb, ha) };
        let (side, end) = if first { (after(b.end), b.end) } else { (1 - after(a.end), a.end) };
        // Where the shorter strip leaves the longer one.
        let line = short.sides[side].curve.as_ref()?;
        let t0 = if end == 0 { short.geom.t0 } else { short.geom.t1 };
        // At a shallow angle that is far from the vertex.
        let mut room = (near.t - t0).abs() + 20.0 * long.reach() / short.speed();
        if line.period().is_some() {
            room = room.min(0.5 * TAU);
        }
        let (tm, m) = pierce(line, near.t - room, near.t + room, &long.surface)
            .into_iter()
            .map(|t| (t, line.eval(t)))
            .filter(|x| long.shows(x.1, 1e-6))
            .min_by(|x, y| (x.0 - near.t).abs().total_cmp(&(y.0 - near.t).abs()))?;
        let cut = mitre(m)?;
        let ends = [None, Some((u, far.s))];
        let out = self.across_face(long, short.sides[side].face, [m, far.p], ends, near.p)?;
        let verts = [p, m, far.p].map(|x| self.add_vert(x));
        let cut = self.add_piece(cut, [verts[0], verts[1]]);
        let out = self.add_piece(out, [verts[1], verts[2]]);
        self.trim(u, far.s, verts[2]);
        if first {
            self.end_strip(a, [(ta, verts[0]), (ha.t, verts[2])], smallvec![cut, out]);
            self.end_strip(b, [(tm, verts[1]), (tb, verts[0])], smallvec![turn(cut)]);
            self.insert(star.faces[j], u, out);
        } else {
            self.end_strip(a, [(ta, verts[0]), (tm, verts[1])], smallvec![cut]);
            let chain = smallvec![turn(out), turn(cut)];
            self.end_strip(b, [(hb.t, verts[2]), (tb, verts[0])], chain);
            self.insert(star.faces[l], a, turn(out));
        }
        self.gone.extend(star);
        Some(())
    }

    /// Ends two strips on the curve in which they cut each other, at a corner
    /// with no other edges.
    fn ridge(&mut self, star: &Star) -> Option<()> {
        let [a, b] = star.spokes[..] else { return None };
        let (ta, tb, p) = self.cross(a, b)?;
        let (sb, sa, q) = self.cross(b, a)?;
        let (s1, s2) = (self.strip_at(a), self.strip_at(b));
        let v = self.body.vertex(star.vert).p;
        let shows = |x: Point| s1.shows(x, 1e-6) && s2.shows(x, 1e-6);
        let piece = between(&s1.surface, &s2.surface, p, q, v, shows)?;
        let verts = [self.add_vert(p), self.add_vert(q)];
        let fin = self.add_piece(piece, verts);
        self.end_strip(a, [(ta, verts[0]), (sa, verts[1])], smallvec![fin]);
        self.end_strip(b, [(sb, verts[1]), (tb, verts[0])], smallvec![turn(fin)]);
        self.gone.extend(star);
        Some(())
    }

    /// Ends strips of one radius on the ball that touches all their faces.
    fn ball(&mut self, star: &Star) -> Option<()> {
        let n = star.len();
        let first = self.strip_at(star.spokes[0]);
        let r = first.radius()?;
        let convex = first.convex;
        let lift = if convex { -r } else { r };
        let v = self.body.vertex(star.vert).p;
        // Where the ball of the first strip, rolling on, touches the next face.
        let third = offset(self.body.face(star.faces[1]), lift);
        let spine = first.spine()?;
        let g = &first.geom;
        let room = 20.0 * first.reach() / first.speed();
        let room =
            if spine.period().is_some() { room.min((TAU - (g.t1 - g.t0)).max(0.0)) } else { room };
        let c = pierce(&spine, g.t0 - room, g.t1 + room, &third)
            .into_iter()
            .map(|t| spine.eval(t))
            .min_by(|a, b| a.dist2(v).total_cmp(&b.dist2(v)))?;
        let mut points: SmallVec<[Point; 4]> = SmallVec::new();
        for f in &star.faces {
            let face = self.body.face(*f);
            let (d, m) = face.surface.near(c);
            if (d.abs() - r).abs() > TOL {
                return None;
            }
            points.push(c - m * d);
        }
        let mut turns: SmallVec<[f64; 4]> = SmallVec::new();
        for sp in &star.spokes {
            let s = self.strip_at(*sp);
            let t = s.station(c, if sp.end == 0 { s.geom.t0 } else { s.geom.t1 });
            if s.centre(t)?.dist(c) > TOL {
                return None;
            }
            turns.push(t);
        }
        let verts: SmallVec<[VertId; 4]> = points.iter().map(|&p| self.add_vert(p)).collect();
        let mut rim = Vec::with_capacity(n);
        for (i, &sp) in star.spokes.iter().enumerate() {
            let k = (i + n - 1) % n;
            let geom = self.strip_at(sp).section(turns[i], after(sp.end));
            let fin = self.add_piece(Piece { geom, fwd: true }, [verts[i], verts[k]]);
            self.end_strip(sp, [(turns[i], verts[i]), (turns[i], verts[k])], smallvec![fin]);
            rim.push(turn(fin));
        }
        // Poles away from the patch.
        let mid = points.iter().fold(Vec3::ZERO, |a, &p| a + (p - c)).unit();
        let f = Frame::from_zx(c, mid.any_perp(), mid);
        self.add_patch(Skin::Ball { c, r, surface: Surface::Sphere { f, r }, convex }, rim);
        self.gone.extend(star);
        Some(())
    }

    /// The point where all chamfers around a vertex meet, if they do, together
    /// with the crossings of their contact curves.
    fn flats_meet(&self, star: &Star) -> Option<(Point, Crossings)> {
        let n = star.len();
        let v = self.body.vertex(star.vert).p;
        let mut cross = Crossings::new();
        for i in 0..n {
            cross.push(self.cross(star.spokes[i], star.spokes[(i + 1) % n])?);
        }
        let s: SmallVec<[&Strip; 4]> = star.spokes.iter().map(|&x| self.strip_at(x)).collect();
        let x = match (&s[0].surface, &s[1].surface, &s[2].surface) {
            (Surface::Plane(a), Surface::Plane(b), Surface::Plane(c)) => {
                let d = a.z.cross(b.z);
                let det = d.dot(c.z);
                if det.abs() < 1e-9 {
                    return None;
                }
                let h = [a, b, c].map(|f| (f.o - v).dot(f.z));
                v + (b.z.cross(c.z) * h[0] + c.z.cross(a.z) * h[1] + d * h[2]) / det
            }
            _ => {
                let near = Aabb::from_points(cross.iter().map(|c| c.2).chain([v]));
                let near = near.grow(near.diagonal());
                let SurfacePair::Meets { curves, .. } =
                    intersect_surfaces(&s[0].surface, &s[1].surface, &near, TOL)
                else {
                    return None;
                };
                let p = cross[0].2;
                let through = |c: &Curve, t0: f64| c.eval(c.project(p, t0)).dist(p) <= TOL;
                curves
                    .iter()
                    .filter(|c| through(&c.curve, c.t0))
                    .flat_map(|c| {
                        let z = curve_surface(&c.curve, c.t0, c.t1, &s[2].surface, TOL);
                        z.points().iter().map(|z| c.curve.eval(z.t)).collect::<Few<Point>>()
                    })
                    .min_by(|a, b| a.dist2(v).total_cmp(&b.dist2(v)))?
            }
        };
        // It has to lie on all of them, and on the proper side of every face.
        let side = if s[0].convex { -1.0 } else { 1.0 };
        let good = s.iter().all(|s| s.surface.dist(x).abs() <= TOL && s.shows(x, TOL))
            && star.faces.iter().all(|&f| {
                let f = self.body.face(f);
                f.surface.dist(x) * if f.sense { side } else { -side } >= -TOL
            });
        good.then_some((x, cross))
    }

    /// Ends chamfers in the point where they meet.
    fn point(&mut self, star: &Star) -> Option<()> {
        let n = star.len();
        let (x, cross) = self.flats_meet(star)?;
        let tip = self.add_vert(x);
        // The edges between neighbours, from the face they share to the tip.
        let mut verts: SmallVec<[VertId; 4]> = SmallVec::new();
        let mut fins: SmallVec<[Option<Fin>; 4]> = SmallVec::new();
        for i in 0..n {
            let p = cross[i].2;
            if p.dist(x) <= TOL {
                verts.push(tip);
                fins.push(None);
                continue;
            }
            let a = self.strip_at(star.spokes[i]);
            let b = self.strip_at(star.spokes[(i + 1) % n]);
            let shows = |x: Point| a.shows(x, 1e-6) && b.shows(x, 1e-6);
            let piece = between(&a.surface, &b.surface, p, x, x, shows)?;
            verts.push(self.add_vert(p));
            fins.push(Some(self.add_piece(piece, [verts[i], tip])));
        }
        for (i, &sp) in star.spokes.iter().enumerate() {
            let k = (i + n - 1) % n;
            let chain = fins[i].into_iter().chain(fins[k].map(turn)).collect();
            self.end_strip(sp, [(cross[i].0, verts[i]), (cross[k].1, verts[k])], chain);
        }
        self.gone.extend(star);
        Some(())
    }
}

/// Where the contact curves of neighbours around a vertex cross: the parameter
/// on the one, the parameter on the next, and the point.
type Crossings = SmallVec<[(f64, f64, Point); 4]>;

/// The other use of an edge.
pub fn turn(f: Fin) -> Fin {
    Fin { edge: f.edge, fwd: !f.fwd }
}

/// Parameter of a point on an edge or on the curve of the edge beyond one of
/// its ends, near end `end`. `None` when the point is off the curve.
pub fn param_on(edge: &Edge, end: usize, p: Point) -> Option<f64> {
    let g = &edge.geom;
    let from = if end == 0 { g.t0 } else { g.t1 };
    let mut t = g.curve.project(p, g.t0);
    if let Some(period) = g.curve.period() {
        t = unwrap_near(t, 0.5 * (g.t0 + g.t1), period);
        // Beyond the ends, take the turn that is closer to this one.
        if (t < g.t0 || t > g.t1) && (t - from).abs() > 0.5 * period {
            t = unwrap_near(t, from, period);
        }
    }
    (g.curve.eval(t).dist(p) <= TOL).then_some(t)
}

/// Direction from an edge into one of its faces, square to the edge.
fn into(face: &Face, edge: &Edge, fwd: bool, t: f64) -> Vec3 {
    let (p, d) = edge.geom.curve.d1(t);
    face.normal(p).cross(if fwd { d } else { -d }).unit()
}

/// Some points of a curve from one parameter to another, with both ends.
fn places(c: &Curve, from: f64, to: f64) -> impl Iterator<Item = Point> {
    let n = if matches!(c, Curve::Line { .. }) { 2 } else { 8 };
    (0..=n).map(move |k| c.eval(from + (to - from) * k as f64 / n as f64))
}

/// Parameters in a range where a curve passes through a surface.
pub fn pierce(c: &Curve, t0: f64, t1: f64, s: &Surface) -> SmallVec<[f64; 4]> {
    if let (Curve::Line { o, d }, Surface::Plane(f)) = (c, s) {
        let k = d.dot(f.z);
        let t = (f.o - *o).dot(f.z) / k;
        return if k.abs() > 1e-12 && t >= t0 && t <= t1 { smallvec![t] } else { smallvec![] };
    }
    curve_surface(c, t0, t1, s, 0.01 * TOL).points().iter().map(|z| z.t).collect()
}

/// A surface that meets a face at a right angle, or close to one, along a
/// contact curve on it.
pub fn cutter(face: &Face, c: &Curve) -> Surface {
    match c {
        Curve::Line { o, d } => Surface::plane(*o, d.cross(face.normal(*o))),
        Curve::Circle { f, r } if face.surface.is_plane() => Surface::Cylinder { f: *f, r: *r },
        Curve::Circle { f, .. } => Surface::Plane(*f),
        _ => unreachable!("contact curves are lines and circles"),
    }
}

/// An intersection curve has some dozens of nodes. One that ends where its
/// surfaces touch can have a few thousand, most of them at that end.
const MOST_NODES: usize = 20_000;

/// Whether a curve lies on its surfaces. The equation of a torus that crosses its
/// own axis also holds on a second sheet inside, and that of a cone on its mirror
/// image. A curve there evaluates to points on the real surface, but its
/// derivative does not fit them.
fn is_real(c: &SectionCurve) -> bool {
    let far = |s: &Surface, p: Point| s.dist(p).abs() > 10.0 * TOL;
    !c.nodes.iter().any(|n| far(&c.a, n.p) || far(&c.b, n.p))
}

/// The part from `p` to `q` of the curve in which two surfaces meet. `near` is
/// a point close to the wanted part, and `ok` tells good points from bad.
pub fn between(
    a: &Surface,
    b: &Surface,
    p: Point,
    q: Point,
    near: Point,
    ok: impl Fn(Point) -> bool,
) -> Option<Piece> {
    choose(a, b, [p, q], near, |c, t0, t1, _| ok(c.eval(0.5 * (t0 + t1))).then_some((true, 0.0)))
}

/// The same with a choice by the curve, its range, and whether it runs from `p`
/// to `q`. `rate` says `None` for a bad curve and `false` for a doubtful one,
/// which is only taken when there is no better one. The number decides between
/// curves that are equally close to `near`, and the smaller one wins.
fn choose(
    a: &Surface,
    b: &Surface,
    [p, q]: [Point; 2],
    near: Point,
    rate: impl Fn(&Curve, f64, f64, bool) -> Option<(bool, f64)>,
) -> Option<Piece> {
    if a.is_plane() && b.is_plane() {
        return Some(Piece { geom: EdgeGeom::new(Curve::line(p, q), 0.0, p.dist(q)), fwd: true });
    }
    let region = Aabb::from_points([p, q, near]);
    let region = region.grow(0.5 * region.diagonal());
    let SurfacePair::Meets { curves, .. } = intersect_surfaces(a, b, &region, TOL) else {
        return None;
    };
    let mut best: Option<(bool, f64, f64, Piece)> = None;
    for c in curves {
        // Some tori that cross their own axis give curves with 60,000 nodes and
        // more, and every later step on those takes seconds.
        if let Curve::Section(s) = &c.curve
            && (s.nodes.len() > MOST_NODES || !is_real(s))
        {
            continue;
        }
        // A curve can start and end at one point, where the surfaces touch.
        let at = |x: Point| -> Few<f64> {
            let t = c.curve.project(x, c.t0);
            let mut ts: Few<f64> = smallvec![t];
            if !c.closed {
                ts.extend([c.t0, c.t1].into_iter().filter(|e| (e - t).abs() > FLAT));
            }
            ts.retain(|t| c.curve.eval(*t).dist(x) <= TOL);
            ts
        };
        let mut spans: Few<(f64, f64, bool)> = SmallVec::new();
        for (tp, tq) in at(p).iter().flat_map(|&a| at(q).into_iter().map(move |b| (a, b))) {
            match c.curve.period().filter(|_| c.closed) {
                Some(l) if tp < tq => spans.extend([(tp, tq, true), (tq, tp + l, false)]),
                Some(l) => spans.extend([(tp, tq + l, true), (tq, tp, false)]),
                None => spans.push((tp.min(tq), tp.max(tq), tp < tq)),
            }
        }
        for (t0, t1, fwd) in spans {
            if t1 <= t0 {
                continue;
            }
            let Some((good, order)) = rate(&c.curve, t0, t1, fwd) else { continue };
            let far = c.curve.eval(0.5 * (t0 + t1)).dist(near);
            let is_better = |b: &(bool, f64, f64, Piece)| {
                if good != b.0 {
                    good
                    // The middle of the range is only roughly the middle of the
                    // curve, so mirror images are not equal to the last digit.
                } else if (far - b.1).abs() > 1e-3 * far {
                    far < b.1
                } else {
                    order < b.2
                }
            };
            if best.as_ref().is_none_or(is_better) {
                let geom = EdgeGeom::new(c.curve.clone(), t0, t1);
                best = Some((good, far, order, Piece { geom, fwd }));
            }
        }
    }
    // An end without a clear direction would make trouble for everything that
    // is done with the body later.
    let is_loose = |g: &EdgeGeom| match &g.curve {
        Curve::Section(s) => s.is_loose_at(g.t0) || s.is_loose_at(g.t1),
        _ => false,
    };
    best.map(|b| b.3).filter(|p| !is_loose(&p.geom))
}
