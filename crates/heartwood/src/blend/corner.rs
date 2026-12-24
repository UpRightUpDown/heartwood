//! How strips end at a vertex.
//!
//! A vertex is seen as the ring of edges and faces around it. Between two
//! neighbouring blended edges the contact curves of their strips meet on the
//! face they share; between a blended edge and one that stays, the contact
//! curve meets the edge that stays. These points come first, each from an exact
//! intersection, and the new edges are drawn between them.

use super::splice::Job;
use super::star::{Spoke, Star, continues, leaves};
use super::strip::{FLAT, Strip, offset};
use super::{BlendError, Chamfer, Few, Size};
use crate::TOL;
use crate::geom::{Curve, Surface};
use crate::intersect::{SurfacePair, curve_surface, intersect_surfaces};
use crate::math::{Aabb, Frame, Point, Vec3, unwrap_near};
use crate::topo::{Edge, EdgeGeom, EdgeId, Face, Fin, VertId};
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
    /// Strips of one radius that end on a common ball.
    Ball(Few<usize>),
    /// Chamfers that meet in one point.
    Point(Few<usize>),
    /// `first` has to be blended before `rest`. When `join` is set, the edge
    /// that `first` leaves at this vertex then joins the two others.
    Later { first: EdgeId, rest: Few<EdgeId>, join: bool },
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
    fn strip_at(&self, s: Spoke) -> &Strip {
        &self.strips[self.strip_of[&s.edge.0] as usize]
    }

    fn corner(&self, star: &Star, i: usize) -> BlendError {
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
        let same_size = ks.iter().all(|&i| strip(i).size == strip(ks[0]).size);
        let round = strip(ks[0]).radius().is_some();
        let later = |first: usize, join: bool| {
            let rest = ks.iter().filter(|&&i| i != first).map(|&i| edge(i)).collect();
            Ok(Plan::Later { first: edge(first), rest, join })
        };
        // The one with the larger reach comes first, and the lower handle when
        // they are equal.
        let largest = || {
            let better = |i: &usize, j: &usize| {
                strip(*i).reach().total_cmp(&strip(*j).reach()).then(edge(*j).cmp(&edge(*i)))
            };
            *ks.iter().max_by(|i, j| better(i, j)).unwrap()
        };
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
        if let [i, j] = ks[..] {
            for (i, j) in [(i, j), (j, i)] {
                if (i + 1) % n != j {
                    continue;
                }
                if !alike || n == 2 {
                    return refuse;
                }
                if n == 3 {
                    let u = star.spokes[(j + 1) % n];
                    let (si, sj) = (star.spokes[i], star.spokes[j]);
                    let a = self.hit(si, 1 - after(si.end), u, true);
                    let b = self.hit(sj, after(sj.end), u, true);
                    return match (a, b) {
                        (Some(a), Some(b)) if a.p.dist(b.p) <= TOL => Ok(Plan::Mitre(i, j)),
                        (Some(a), Some(b)) => {
                            let v = self.body.vertex(star.vert).p;
                            later(if a.p.dist2(v) > b.p.dist2(v) { i } else { j }, false)
                        }
                        // The one that runs past the end of the edge.
                        (None, Some(_)) => later(i, false),
                        (Some(_), None) => later(j, false),
                        (None, None) => later(largest(), false),
                    };
                }
                return later(largest(), false);
            }
            return if alike { later(largest(), false) } else { refuse };
        }
        if ks.len() < n {
            return if alike && !round { later(largest(), false) } else { refuse };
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
                let pair = self.pair(star, j, k);
                if odd && pair.is_some() {
                    return later(i, true);
                }
                if alike && round && pair.is_some() {
                    // Two equal ones and a different one.
                    return if strip(i).radius() > strip(j).radius() {
                        later(i, true)
                    } else {
                        Err(BlendError::Unsupported(edge(i)))
                    };
                }
            }
        }
        if alike && !round { later(largest(), false) } else { refuse }
    }

    /// The size for an edge that joins the strips at two neighbouring spokes
    /// along the face between them, with that face first. `None` when the two
    /// do not fit together.
    fn pair(&self, star: &Star, j: usize, k: usize) -> Option<Size> {
        let (a, b) = (self.strip_at(star.spokes[j]), self.strip_at(star.spokes[k]));
        // The shared face comes after spoke `j` and before spoke `k`.
        let first = |s: &Strip, side: usize| match s.size {
            Size::Flat(c) if side == 1 => c.swapped().map(Size::Flat),
            size => Some(size),
        };
        let (x, y) =
            (first(a, after(star.spokes[j].end))?, first(b, 1 - after(star.spokes[k].end))?);
        (x == y).then_some(x)
    }

    /// The size of the edge that `first` leaves behind on the face shared by
    /// the two other edges at a vertex, with that face first.
    pub fn joining_size(&self, star: &Star, first: EdgeId) -> Option<Size> {
        let i = star.spokes.iter().position(|s| s.edge == first)?;
        self.pair(star, (i + 1) % 3, (i + 2) % 3)
    }

    /// Ends all strips at a vertex.
    pub fn solve(&mut self, star: &Star) -> Result<(), BlendError> {
        match self.plan(star)? {
            Plan::Runout(i) => self.runout(star.turned(i)),
            Plan::Joint(i, j) => self.joint(star, i, j).ok_or_else(|| self.corner(star, i)),
            Plan::Mitre(i, j) => self.mitre(star, i, j).ok_or_else(|| self.corner(star, i)),
            Plan::Ball(_) => self.ball(star).ok_or_else(|| self.corner(star, 0)),
            Plan::Point(_) => self.point(star).ok_or_else(|| self.corner(star, 0)),
            Plan::Later { first, .. } => Err(BlendError::Corner { edge: first, vertex: star.vert }),
        }
    }

    /// Where the contact curve of a strip meets the edge `u`, near the vertex
    /// they come from. `direct` when the edge ends at the vertex of the strip.
    /// `None` when it misses the edge, or meets it beyond its far end.
    fn hit(&self, sp: Spoke, side: usize, u: Spoke, direct: bool) -> Option<Hit> {
        let s = self.strip_at(sp);
        let curve = s.sides[side].curve.as_ref()?;
        let face = self.body.face(s.sides[side].face);
        let edge = self.body.edge(u.edge);
        let fin = edge.uses.iter().find(|x| x.face == s.sides[side].face)?;
        let other = self.body.face(edge.mate(fin.fwd).face);
        let away = if sp.end == 1 { 1.0 } else { -1.0 };
        // Direction into the face, square to the edge.
        let into = |x: f64, p: Point| {
            let d = edge.geom.curve.d1(x).1;
            face.normal(p).cross(if fin.fwd { d } else { -d }).unit()
        };
        // Where the corner of the face is wider than half a turn, the strip
        // ends inside the face, on the edge drawn on beyond the vertex.
        let wide = direct && {
            let v = self.body.vertex(s.v[sp.end]).p;
            let x = if u.end == 0 { edge.geom.t0 } else { edge.geom.t1 };
            leaves(self.body.edge(sp.edge), sp.end).dot(into(x, v)) < 0.0
        };
        let sign = if wide { 1.0 } else { -1.0 };
        let (t0, t1) = (s.geom.t0, s.geom.t1);
        let v = if sp.end == 0 { t0 } else { t1 };
        let mut room = (20.0 * s.reach() + TOL) / s.speed();
        if curve.period().is_some() {
            room = room.min(0.5 * (TAU - (t1 - t0)).max(0.0));
        }
        let mut best: Option<Hit> = None;
        for t in pierce(curve, t0 - room, t1 + room, &other.surface) {
            if best.is_some_and(|b| (b.t - v).abs() <= (t - v).abs()) {
                continue;
            }
            let (p, d) = curve.d1(t);
            let Some(x) = param_on(edge, u.end, p) else { continue };
            if d.dot(into(x, p)) * away * sign > 0.0 {
                best = Some(Hit { t, s: x, p });
            }
        }
        let g = &edge.geom;
        best.filter(|h| {
            let (gone, over) =
                if u.end == 0 { (g.t1 - h.s, g.t0 - h.s) } else { (h.s - g.t0, h.s - g.t1) };
            let l = g.curve.d1(h.s).1.norm();
            gone * l >= -TOL && (wide || over * l <= TOL)
        })
    }

    /// Where the contact curves of two neighbouring strips cross on the face
    /// between them: the parameters on both and the point.
    fn cross(&self, a: Spoke, b: Spoke) -> Option<(f64, f64, Point)> {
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
            room = room.min(0.5 * (TAU - (t1 - t0)).max(0.0));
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
                    self.leave(&s, u)
                };
                match hit {
                    Some(h) => hits.push(h),
                    None => {
                        if self.strip_of.contains_key(&u.edge.0) {
                            return Err(narrow);
                        }
                        star.draw_in(self.body, i).ok_or(narrow.clone())?;
                        if star.spokes[1..].iter().any(|x| x.edge == sp.edge) {
                            return Err(narrow);
                        }
                        continue 'again;
                    }
                }
            }
            break;
        }
        let m = hits.len();
        let v = self.body.vertex(star.vert).p;
        let verts: SmallVec<[VertId; 6]> = hits.iter().map(|h| self.add_vert(h.p)).collect();
        let mut chain: Few<Fin> = SmallVec::new();
        for j in 0..m - 1 {
            // Between spokes j + 1 and j + 2.
            let id = star.faces[j + 1];
            let face = self.body.face(id);
            let (p, q) = (hits[j].p, hits[j + 1].p);
            if p.dist(q) <= TOL {
                return Err(refuse);
            }
            let piece = between(&s.surface, &face.surface, p, q, v, |x| s.shows(x, 1e-6))
                .ok_or(refuse.clone())?;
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

    /// Where an edge that starts inside the blended part comes out through the
    /// strip.
    fn leave(&self, s: &Strip, u: Spoke) -> Option<Hit> {
        let edge = self.body.edge(u.edge);
        let g = &edge.geom;
        let zeros = curve_surface(&g.curve, g.t0, g.t1, &s.surface, TOL);
        let from = if u.end == 0 { g.t0 } else { g.t1 };
        zeros
            .points()
            .iter()
            .map(|z| z.t)
            .filter(|&t| s.shows(g.curve.eval(t), 1e-6))
            .min_by(|a, b| (a - from).abs().total_cmp(&(b - from).abs()))
            .filter(|&t| {
                let gone = if u.end == 0 { g.t1 - t } else { t - g.t0 };
                gone * g.curve.d1(t).1.norm() >= -TOL
            })
            .map(|t| Hit { t: 0.0, s: t, p: g.curve.eval(t) })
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

    /// Ends two strips on the curve in which they cut each other. It runs from
    /// the face they share to the edge below them.
    fn mitre(&mut self, star: &Star, i: usize, j: usize) -> Option<()> {
        let (a, b) = (star.spokes[i], star.spokes[j]);
        let u = star.spokes[(j + 1) % star.len()];
        let (ta, tb, p) = self.cross(a, b)?;
        let ha = self.hit(a, 1 - after(a.end), u, true)?;
        let hb = self.hit(b, after(b.end), u, true)?;
        let (sa, sb) = (self.strip_at(a), self.strip_at(b));
        let v = self.body.vertex(star.vert).p;
        let shows = |x: Point| sa.shows(x, 1e-6) && sb.shows(x, 1e-6);
        let piece = between(&sa.surface, &sb.surface, p, ha.p, v, shows)?;
        let verts = [self.add_vert(p), self.add_vert(ha.p)];
        let fin = self.add_piece(piece, verts);
        self.trim(u, ha.s, verts[1]);
        self.end_strip(a, [(ta, verts[0]), (ha.t, verts[1])], smallvec![fin]);
        self.end_strip(b, [(hb.t, verts[1]), (tb, verts[0])], smallvec![turn(fin)]);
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
        let room = if spine.period().is_some() {
            room.min(0.5 * (TAU - (g.t1 - g.t0)).max(0.0))
        } else {
            room
        };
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
        self.add_face(Surface::Sphere { f, r }, convex, rim);
        self.gone.extend(star);
        Some(())
    }

    /// The point where all chamfers around a vertex meet, if they do, together
    /// with the crossings of their contact curves.
    fn flats_meet(&self, star: &Star) -> Option<(Point, SmallVec<[(f64, f64, Point); 4]>)> {
        let n = star.len();
        let v = self.body.vertex(star.vert).p;
        let mut cross: SmallVec<[(f64, f64, Point); 4]> = SmallVec::new();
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

/// The other use of an edge.
pub fn turn(f: Fin) -> Fin {
    Fin { edge: f.edge, fwd: !f.fwd }
}

/// Parameter of a point on an edge or on the curve of the edge beyond one of
/// its ends, near end `end`. `None` when the point is off the curve.
fn param_on(edge: &Edge, end: usize, p: Point) -> Option<f64> {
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

/// Parameters in a range where a contact curve passes through a surface.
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

/// The part from `p` to `q` of the curve in which two surfaces meet. `near` is
/// a point close to the wanted part, and `ok` tells good points from bad.
fn between(
    a: &Surface,
    b: &Surface,
    p: Point,
    q: Point,
    near: Point,
    ok: impl Fn(Point) -> bool,
) -> Option<Piece> {
    if a.is_plane() && b.is_plane() {
        return Some(Piece { geom: EdgeGeom::new(Curve::line(p, q), 0.0, p.dist(q)), fwd: true });
    }
    let region = Aabb::from_points([p, q, near]);
    let region = region.grow(0.5 * region.diagonal());
    let SurfacePair::Meets { curves, .. } = intersect_surfaces(a, b, &region, TOL) else {
        return None;
    };
    let mut best: Option<(f64, Piece)> = None;
    for c in curves {
        let (tp, tq) = (c.curve.project(p, c.t0), c.curve.project(q, c.t0));
        if c.curve.eval(tp).dist(p) > TOL || c.curve.eval(tq).dist(q) > TOL {
            continue;
        }
        let mut spans: Few<(f64, f64, bool)> = SmallVec::new();
        match c.curve.period().filter(|_| c.closed) {
            Some(l) if tp < tq => spans.extend([(tp, tq, true), (tq, tp + l, false)]),
            Some(l) => spans.extend([(tp, tq + l, true), (tq, tp, false)]),
            None => spans.push((tp.min(tq), tp.max(tq), tp < tq)),
        }
        for (t0, t1, fwd) in spans {
            let m = c.curve.eval(0.5 * (t0 + t1));
            if ok(m) && t1 > t0 && best.as_ref().is_none_or(|b| m.dist(near) < b.0) {
                let geom = EdgeGeom::new(c.curve.clone(), t0, t1);
                best = Some((m.dist(near), Piece { geom, fwd }));
            }
        }
    }
    best.map(|b| b.1)
}

/// The size of a chamfer or round, seen from the face `first`.
pub fn seen_from(size: Size, first: bool) -> Size {
    match size {
        Size::Flat(c) if !first => Size::Flat(c.swapped().unwrap_or(c)),
        Size::Flat(Chamfer::Setbacks(a, b)) if a == b => Size::Flat(Chamfer::Equal(a)),
        s => s,
    }
}
