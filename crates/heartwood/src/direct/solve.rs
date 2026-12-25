//! Puts vertices and edges on the surfaces of the faces around them.
//!
//! A vertex is the common point of its surfaces, found by Newton steps from
//! where it was. Where two faces pass smoothly into each other their surfaces
//! touch, and two almost parallel conditions say little about the place. Such a
//! pair gives one distance condition and one condition on the normals instead:
//! they have to be equal, which holds along the line of contact only.

use super::web::{Length, Link, NONE, Trail, UNSEEN, Web, reversed};
use crate::TOL;
use crate::geom::{Curve, Surface};
use crate::intersect::{SectionPiece, SurfacePair, intersect_surfaces};
use crate::math::{Aabb, Frame, Point, Vec3, unwrap_near};
use crate::topo::EdgeGeom;
use smallvec::SmallVec;
use std::borrow::Cow;
use std::f64::consts::TAU;
use std::sync::Arc;

/// How far a vertex may be from its surfaces.
pub(super) const FIT: f64 = 0.1 * TOL;
/// Edges shorter than this count as nothing.
pub(super) const SHORT: f64 = 10.0 * TOL;
/// Things this close to each other just before an event come together in it.
pub(super) const NEAR: f64 = 1000.0 * TOL;
/// Faces that meet at a smaller sine than this pass smoothly into each other.
const SMOOTH: f64 = 1e-4;
/// A surface that meets the line of two others at a smaller sine than this does
/// not say where on the line a corner is.
pub(super) const SLANT: f64 = 0.1 * SMOOTH;
/// Mark of an edge along which a face folds back onto its neighbour.
pub(super) const CUSP: i8 = 2;
/// How much the length of an arc may change from one look to the next, as a part
/// of a whole turn, to count as the same arc a little later.
const STEP: f64 = 0.4;

/// When the second step of Newton's method is no longer than this part of the
/// first, the point it finds is taken for the one that the start moved to. This
/// is the usual test for following a solution. From a half on the method can end
/// up anywhere.
const NEARBY: f64 = 0.25;

/// The cosine of the largest angle by which the surfaces at a place on a ring may turn in one
/// step, 45 degrees. A longer way is cut into shorter steps. A step to the ring across turns
/// one of the surfaces by more, unless the two rings are about to meet.
const ALIKE: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// How often a region is made five times as large to get all of a closed curve.
const WIDER: usize = 6;

/// A corner that is not reached in this many steps is taken for gone.
const WALK: usize = 200;

/// Why an edge cannot be where it should.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Flaw {
    /// It has no length left, or runs backwards.
    Short,
    /// One of its faces has nothing left of its surface.
    Gone,
    /// The surfaces do not meet there, or not in one curve between the ends.
    Apart,
    /// It was a ring around a neck that pinched off, and is two rings now.
    Split,
    /// The faces met smoothly and no longer do.
    Tangency,
}

struct Row {
    n: Vec3,
    c: f64,
}

/// The shortest step that satisfies `n . x = c` for the rows, taking the
/// clearest ones first.
fn step(rows: &mut SmallVec<[Row; 8]>) -> Vec3 {
    let mut x = Vec3::ZERO;
    for _ in 0..3 {
        let Some(best) = rows.iter().max_by(|a, b| a.n.norm2().total_cmp(&b.n.norm2())) else {
            break;
        };
        let l = best.n.norm();
        if l < SLANT {
            break;
        }
        let (q, a) = (best.n / l, best.c / l);
        x += q * a;
        for r in rows.iter_mut() {
            let k = r.n.dot(q);
            r.n -= q * k;
            r.c -= k * a;
        }
    }
    x
}

/// Condition that the normals of two touching surfaces agree across `along`.
fn touch_row(a: &Surface, b: &Surface, p: Point, along: Vec3) -> Option<Row> {
    let (m, n) = (a.normal(p), b.normal(p));
    let sg = if m.dot(n) < 0.0 { -1.0 } else { 1.0 };
    let across = along.cross(m).try_unit()?;
    let bend = sg * b.normal_curvature(p, across) - a.normal_curvature(p, across);
    if bend.abs() < 1e-7 {
        return None;
    }
    Some(Row { n: across, c: (n * sg - m).dot(across) / bend })
}

/// The point where two surfaces touch, closest to `p`, for surfaces that touch
/// along a curve in direction `along`.
fn touch(a: &Surface, b: &Surface, mut p: Point, along: Vec3) -> Option<Point> {
    for _ in 0..40 {
        let (d, n) = a.near(p);
        let mut rows: SmallVec<[Row; 8]> = SmallVec::new();
        rows.push(Row { n, c: -d });
        rows.extend(touch_row(a, b, p, along));
        let x = step(&mut rows);
        p += x;
        if x.norm() < 1e-14 * (1.0 + p.norm()) {
            break;
        }
    }
    (a.dist(p).abs().max(b.dist(p).abs()) <= FIT).then_some(p)
}

/// The length of the whole closed curve that an edge is a part of.
fn whole_turn(g: &EdgeGeom) -> Option<f64> {
    let w = g.curve.period()?;
    Some(EdgeGeom::new(g.curve.clone(), g.t0, g.t0 + w).length_hint())
}

impl Length {
    fn of(g: &EdgeGeom, s: f64) -> Length {
        let round = matches!(g.curve, Curve::Circle { .. } | Curve::Ellipse { .. });
        let turn = if round { whole_turn(g) } else { None };
        Length { s, len: g.length_hint(), turn }
    }

    /// The place and the length. Arcs of circles and ellipses are measured as if
    /// a whole turn were `turn` long, so that they do not count as longer when
    /// only the radius grows.
    fn scaled(&self, turn: f64) -> (f64, f64) {
        (self.s, self.turn.map_or(self.len, |t| self.len * turn / t))
    }
}

/// Where two surfaces meet. `None` when that is not to be had: the tip of a cone
/// that only just comes through another round surface makes a curve around it
/// that is too small to follow.
pub(super) fn crossing(a: &Surface, b: &Surface, region: &Aabb) -> Option<SurfacePair> {
    let lost = |a: &Surface, b: &Surface| {
        let (Surface::Cone { sin, .. }, Some(tip)) = (a, a.apex()) else { return false };
        !b.is_plane() && region.contains(tip) && b.dist(tip).abs() * sin < 1e-5
    };
    (!lost(a, b) && !lost(b, a)).then(|| intersect_surfaces(a, b, region, TOL))
}

/// Whether the piece of length `len` around `m` of a line along `d` lies on a
/// plane, a cylinder or a cone. A short chord of a curve is close to these
/// surfaces too, so its direction has to be right and not only its place. Charts
/// take such a line for one that runs exactly along the surface, so a long one
/// must not drift to the side either.
fn is_ruling(s: &Surface, m: Point, d: Vec3, len: f64) -> bool {
    let along = match s {
        Surface::Plane(f) => return d.dot(f.z).abs() < 1e-6 && s.dist(m).abs() < FIT,
        Surface::Cylinder { f, .. } => f.z,
        Surface::Cone { .. } => match s.apex().and_then(|t| (t - m).try_unit()) {
            Some(u) => u,
            None => return false,
        },
        _ => return false,
    };
    d.cross(along).norm() < (TOL / len).min(1e-6) && s.dist(m).abs() < FIT
}

/// The point on both surfaces closest to `p`, roughly.
fn on_both(a: &Surface, b: &Surface, p: Point) -> Option<Point> {
    on_both_within(a, b, p, f64::INFINITY)
}

/// The same, or `None` when the second step of the search is longer than `most`
/// times the first.
fn on_both_within(a: &Surface, b: &Surface, mut p: Point, most: f64) -> Option<Point> {
    let mut first = 0.0;
    for i in 0..40 {
        let mut rows: SmallVec<[Row; 8]> = SmallVec::new();
        for s in [a, b] {
            let (d, n) = s.near(p);
            rows.push(Row { n, c: -d });
        }
        let x = step(&mut rows);
        p += x;
        match i {
            0 => first = x.norm(),
            1 if x.norm() > FIT && x.norm() > most * first => return None,
            _ => {}
        }
        if x.norm() < 1e-14 * (1.0 + p.norm()) {
            break;
        }
    }
    (a.dist(p).abs().max(b.dist(p).abs()) <= FIT && ahead(a, p) && ahead(b, p)).then_some(p)
}

/// False for a point on the mirror image of a cone.
fn ahead(s: &Surface, p: Point) -> bool {
    match (s, s.apex()) {
        (Surface::Cone { f, .. }, Some(x)) => (p - x).dot(f.z) > -FIT,
        _ => true,
    }
}

/// The common point of three planes, measured from `o`.
pub(super) fn three_planes(f: [&Frame; 3], o: Point) -> Option<Point> {
    let [a, b, c] = f.map(|f| f.z);
    let (bc, ca, ab) = (b.cross(c), c.cross(a), a.cross(b));
    let det = a.dot(bc);
    if det.abs() < 1e-9 {
        return None;
    }
    let h = f.map(|f| (f.o - o).dot(f.z));
    Some(o + (bc * h[0] + ca * h[1] + ab * h[2]) / det)
}

/// The common point of surfaces that is reached from `p`. `touch[i]` is set
/// when surface `i` touches the one before it along a curve in this direction.
pub(super) fn common_point(around: &[&Surface], touch: &[Option<Vec3>], p: Point) -> Option<Point> {
    common_point_within(around, touch, p, FIT, f64::INFINITY)
}

/// The common point, `room` from the surfaces at most. `None` as well when the
/// second step of the search is longer than `most` times the first.
fn common_point_within(
    around: &[&Surface],
    touch: &[Option<Vec3>],
    mut p: Point,
    room: f64,
    most: f64,
) -> Option<Point> {
    let n = around.len();
    let mut first = 0.0;
    for i in 0..60 {
        let mut rows: SmallVec<[Row; 8]> = SmallVec::new();
        for i in 0..n {
            // Of surfaces that touch only one says where the point is.
            if touch[i].is_none() || i == 0 {
                let (d, m) = around[i].near(p);
                rows.push(Row { n: m, c: -d });
            }
            if let Some(along) = touch[i] {
                rows.extend(touch_row(around[(i + n - 1) % n], around[i], p, along));
            }
        }
        let x = step(&mut rows);
        p += x;
        if !p.is_finite() {
            return None;
        }
        match i {
            0 => first = x.norm(),
            1 if x.norm() > FIT && x.norm() > most * first => return None,
            _ => {}
        }
        if x.norm() < 1e-14 * (1.0 + p.norm()) {
            break;
        }
    }
    let ok = around.iter().all(|s| s.dist(p).abs() <= room && ahead(s, p));
    ok.then_some(p)
}

impl Trail {
    /// Follows a point that goes far, in steps that are short enough to stay with
    /// it. `at` finds a place at some `s` from one at another that is not far away. Newton's
    /// method finds a common point of surfaces from anywhere, but that can be
    /// another one, even when the point is no longer there.
    ///
    /// Two corners that run together slow down for the walk, because their
    /// distance is the square root of what is left of the way. The search for that
    /// place asks for many places near it, so the way is kept.
    fn follow(
        &self,
        from: (f64, Point),
        s: f64,
        at: impl Fn(f64, (f64, Point)) -> Option<Point>,
    ) -> Option<Point> {
        if s >= self.lost.get() {
            return None;
        }
        let back = s < from.0;
        let mut places = self.places.borrow_mut();
        let mut i = if back { 0 } else { places.partition_point(|x| x.0 <= s) };
        let (mut done, mut p) = if i == 0 { from } else { places[i - 1] };
        if done == s {
            return Some(p);
        }
        let mut step = s - done;
        // Most points get there in one step, and that is as good as a kept place.
        let short = i == 0;
        for k in 0..WALK {
            let last = (s - done).abs() <= step.abs();
            // A step that is lost in the rounding of `done` leads nowhere, except
            // from a place that is only that far away.
            if step.abs() < 1e-14 && !last {
                break;
            }
            let next = if last { s } else { done + step };
            let Some(q) = at(next, (done, p)) else {
                step *= 0.5;
                continue;
            };
            (done, p, step) = (next, q, 2.0 * step);
            if !back && !(short && last && k == 0) {
                places.insert(i, (done, p));
                i += 1;
            }
            if last {
                return Some(p);
            }
        }
        // Before it was made it is not gone, it is not there yet.
        if !back {
            self.lost.set(s);
        }
        None
    }
}

type Around<'w> = SmallVec<[Cow<'w, Surface>; 4]>;

impl Web<'_> {
    /// Works out how the faces of every changed edge and corner meet in the old
    /// body.
    pub fn survey(&mut self) {
        let [edges, verts] = std::mem::take(&mut self.unseen);
        for e in edges {
            let Some(link) = self.edges.get(e as usize) else { continue };
            if link.dirty && link.sign == UNSEEN {
                self.edges[e as usize].sign =
                    self.sign_of(e, &link.base, |w, f, p| w.faces[f as usize].old.normal(p));
            }
        }
        for v in verts {
            let Some(k) = self.verts.get(v as usize) else { continue };
            if k.moved && k.live && k.turn == UNSEEN {
                let p = k.from;
                self.verts[v as usize].turn =
                    self.turn_at(v, |w, f| w.faces[f as usize].old.normal(p));
            }
        }
    }

    /// How the two faces of an edge meet, given its geometry and their normals.
    pub fn sign_of(&self, e: u32, g: &EdgeGeom, normal: impl Fn(&Self, u32, Point) -> Vec3) -> i8 {
        let (l, r) = (self.left(2 * e + 1), self.left(2 * e));
        let mut sign = 0;
        for w in [0.4831, 0.2113] {
            let (p, d) = g.curve.d1(g.t0 + w * (g.t1 - g.t0));
            let (a, b) = (normal(self, l, p), normal(self, r, p));
            let x = a.cross(b);
            if x.norm2() > SMOOTH * SMOOTH {
                return if x.dot(d) > 0.0 { 1 } else { -1 };
            }
            if a.dot(b) < 0.0 {
                sign = CUSP;
            }
        }
        sign
    }

    pub fn turn_at(&self, v: u32, normal: impl Fn(&Self, u32) -> Vec3) -> i8 {
        match self.star(v)[..] {
            [a, b, c] => turn([a, b, c].map(|h| normal(self, self.left(h)))),
            _ => 0,
        }
    }

    /// The place of a vertex at `s`, `None` when it was taken apart.
    pub fn vertex_at(&self, v: u32, s: f64) -> Option<Point> {
        let k = &self.verts[v as usize];
        if !k.live {
            return None;
        }
        if !k.moved {
            return Some(k.from);
        }
        let star = self.star(v);
        let first = &self.faces[self.left(star[0]) as usize].change;
        if let Some(m) = first.same_motion(first)
            && k.id.is_some()
            // After that `from` is a place on the way, and the motion would count twice.
            && k.born == 0.0
            && star
                .iter()
                .all(|&h| self.faces[self.left(h) as usize].change.same_motion(first).is_some())
        {
            return Some(m.at(s).point(k.from));
        }
        let mut around = Around::new();
        for &h in &star {
            around.push(self.surf(self.left(h), s)?);
        }
        let p = if let [a, b, c] = &around[..]
            && let (Surface::Plane(a), Surface::Plane(b), Surface::Plane(c)) = (&**a, &**b, &**c)
        {
            three_planes([a, b, c], k.from)?
        } else {
            self.newton(v, &star, &around, s)?
        };
        if k.turn != 0 && k.turn != UNSEEN && around.len() == 3 {
            let n = [0, 1, 2].map(|i| self.normal(self.left(star[i]), &around[i], p));
            let now = turn(n);
            if now != k.turn && now != 0 {
                return None;
            }
        }
        p.is_finite().then_some(p)
    }

    fn newton(&self, v: u32, star: &[u32], around: &Around, s: f64) -> Option<Point> {
        let k = &self.verts[v as usize];
        let n = star.len();
        // A corner at the tip of a cone goes where the tip goes.
        let tip = (0..n).find_map(|i| {
            let old = &self.faces[self.left(star[i]) as usize].old.surface;
            let x = around[i].apex()?;
            let at_tip = if k.id.is_some() {
                old.apex().is_some_and(|x| x.dist(k.from) < 1e-6)
            } else {
                x.dist(k.from) < NEAR && around.iter().all(|s| s.dist(x).abs() <= FIT)
            };
            at_tip.then_some(x)
        });
        if let Some(x) = tip {
            return around.iter().all(|s| s.dist(x).abs() <= FIT).then_some(x);
        }
        let touch: SmallVec<[Option<Vec3>; 6]> = star
            .iter()
            .map(|&h| (self.edges[(h / 2) as usize].sign == 0).then(|| self.leaving(h)))
            .collect();
        let surfs: SmallVec<[&Surface; 6]> = around.iter().map(|s| &**s).collect();
        let mut room = FIT;
        if k.id.is_some() {
            // Imported corners and those of booleans can be a little off.
            let old = star
                .iter()
                .map(|&h| self.faces[self.left(h) as usize].old.surface.dist(k.from).abs());
            room = old.fold(room, |a, d| a.max(4.0 * d)).min(10.0 * TOL);
        }
        // A corner that an event has just made was never there before, so there is
        // no way to follow it on.
        if n != 3 || k.turn == UNSEEN || touch.iter().any(|t| t.is_some()) {
            return common_point_within(&surfs, &touch, k.from, room, f64::INFINITY);
        }
        k.trail.follow((k.born, k.from), s, |s, (_, p)| {
            let mut around = Around::new();
            for &h in star {
                around.push(self.surf(self.left(h), s)?);
            }
            let surfs: SmallVec<[&Surface; 6]> = around.iter().map(|s| &**s).collect();
            common_point_within(&surfs, &[None; 3], p, room, NEARBY)
        })
    }

    /// A point of a ring at `s`. Two surfaces can meet in several rings, and when
    /// one of them goes, the point closest to it is on another one.
    fn ring_at(&self, e: u32, s: f64) -> Option<Point> {
        let link = &self.edges[e as usize];
        let sides = [2 * e, 2 * e + 1].map(|h| self.left(h));
        // Only the middle of an old edge is exact. A new one gets a place at first.
        let from = match link.fresh {
            true => {
                let [a, b] = sides.map(|f| self.surf(f, link.born));
                on_both(&*a?, &*b?, link.base.mid())?
            }
            false => link.base.mid(),
        };
        // Where one of the surfaces moves along the other the ring goes with it, and the
        // place where it was can be closer to the ring across. So the search starts where
        // the way to both surfaces is the shortest.
        let changes = sides.map(|f| &self.faces[f as usize].change);
        link.trail.follow((link.born, from), s, |s, (was, p)| {
            let now = [self.surf(sides[0], s)?, self.surf(sides[1], s)?];
            let ways = changes.map(|c| c.way(was, s));
            let mut start = p;
            if ways.iter().any(|w| w.is_some()) {
                let far = |q: Point| on_both(&now[0], &now[1], q).map_or(f64::MAX, |x| x.dist(q));
                let mut least = far(p);
                for q in ways.iter().flatten().map(|w| w.point(p)) {
                    if far(q) < least {
                        (start, least) = (q, far(q));
                    }
                }
            }
            let q = on_both_within(&now[0], &now[1], start, NEARBY)?;
            // On the ring across one of the surfaces faces another way.
            (0..2)
                .all(|i| {
                    let old = self.surf(sides[i], was).map(|x| x.normal(p));
                    let old = old.map(|n| ways[i].as_ref().map_or(n, |w| w.dir(n)));
                    old.is_some_and(|n| n.dot(now[i].normal(q)) > ALIKE)
                })
                .then_some(q)
        })
    }

    /// Direction in which a half edge left its vertex, from its old geometry.
    pub fn leaving(&self, h: u32) -> Vec3 {
        let g = &self.edges[(h / 2) as usize].base;
        if h & 1 == 1 { g.curve.d1(g.t0).1.unit() } else { -g.curve.d1(g.t1).1.unit() }
    }

    /// Direction of an edge at `p`, from the normals of its faces.
    fn way(&self, e: u32, a: &Surface, b: &Surface, p: Point) -> Vec3 {
        let link = &self.edges[e as usize];
        let l = self.normal(self.left(2 * e + 1), a, p);
        let r = self.normal(self.left(2 * e), b, p);
        l.cross(r) * link.sign as f64
    }

    /// The geometry of an edge at `s` between the given ends.
    pub fn edge_at(&self, e: u32, s: f64, ends: [Option<Point>; 2]) -> Result<EdgeGeom, Flaw> {
        let link = &self.edges[e as usize];
        let (l, r) = (self.left(2 * e + 1), self.left(2 * e));
        let (Some(a), Some(b)) = (self.surf(l, s), self.surf(r, s)) else {
            return Err(Flaw::Gone);
        };
        let ring = link.v[0] == NONE;
        let ends = match ends {
            [Some(p), Some(q)] => [p, q],
            _ if ring => [Point::ZERO; 2],
            _ => return Err(Flaw::Apart),
        };
        if link.sign == CUSP {
            return Err(Flaw::Tangency);
        }
        let (ca, cb) = (&self.faces[l as usize].change, &self.faces[r as usize].change);
        if !link.fresh {
            if ca.is_still() && cb.is_still() {
                let g = &link.base;
                if ring {
                    return Ok((**g).clone());
                }
                if let Some(g) = trim(&g.curve, g.t0, g.t1, ends, link.v[0] == link.v[1])? {
                    return Ok(g);
                }
            } else if let Some(m) = ca.same_motion(cb) {
                let g = &link.base;
                let c = g.curve.transformed(&m.at(s));
                if ring {
                    return Ok(EdgeGeom::new(c, g.t0, g.t1));
                }
                if let Some(g) = trim(&c, g.t0, g.t1, ends, link.v[0] == link.v[1])? {
                    return Ok(g);
                }
            }
        }
        if link.sign == 0 {
            return self.smooth_edge(e, &a, &b, ends);
        }
        if let (Surface::Plane(_), Surface::Plane(_)) = (&*a, &*b) {
            let d = ends[1] - ends[0];
            let len = d.norm();
            if ring || self.way(e, &a, &b, ends[0]).norm() < 1e-9 {
                return Err(Flaw::Apart);
            }
            if len < SHORT || d.dot(self.way(e, &a, &b, ends[0])) <= 0.0 {
                return Err(Flaw::Short);
            }
            let c = Curve::Line { o: ends[0], d: d / len };
            return Ok(EdgeGeom::new(c, 0.0, len));
        }
        let g = match self.plain(e, &a, &b, ends) {
            Some(g) => g?,
            None => self.meeting(e, &a, &b, ends, s)?,
        };
        // An arc that shrinks past nothing comes out as almost a whole turn, and
        // one that grows past a whole turn as almost nothing.
        if !ring && let Some(turn) = whole_turn(&g) {
            let len = g.length_hint();
            let was = &link.base;
            let was_long = was.curve.period().is_none_or(|w| was.t1 - was.t0 > 0.4 * w);
            if len > 0.5 * turn || was_long {
                self.no_jump(e, s, &g, turn)?;
            }
        }
        Ok(g)
    }

    /// Checks that an arc came to its length at `s` without a jump by a whole
    /// turn.
    fn no_jump(&self, e: u32, s: f64, g: &EdgeGeom, turn: f64) -> Result<(), Flaw> {
        let link = &self.edges[e as usize];
        let mut known = link.known.get();
        let here = Length::of(g, s);
        let Some(from) = known.good.or_else(|| self.length_at(e, self.since(e))) else {
            return Ok(());
        };
        let (a, b) = (from.scaled(turn), here.scaled(turn));
        let close = |a: (f64, f64)| (b.1 - a.1).abs() <= STEP * turn;
        let jumped = known.bad.is_some_and(|x| s > a.0 && close(x.scaled(turn)));
        let ok = close(a) || !jumped && self.is_steady(e, a, b, turn, 0);
        if ok && known.good.is_none_or(|x| s > x.s) {
            known.good = Some(here);
        }
        if !ok && known.bad.is_none_or(|x| s < x.s) {
            known.bad = Some(here);
        }
        link.known.set(known);
        match ok {
            true => Ok(()),
            false if b.1 > a.1 => Err(Flaw::Short),
            false => Err(Flaw::Apart),
        }
    }

    /// Whether the length of an arc goes from one value to another in steps well
    /// below a whole `turn`. Both ends are given as a time and a length.
    fn is_steady(&self, e: u32, a: (f64, f64), b: (f64, f64), turn: f64, depth: u32) -> bool {
        if (b.1 - a.1).abs() <= STEP * turn {
            return true;
        }
        if depth > 6 {
            return false;
        }
        let m = 0.5 * (a.0 + b.0);
        let Some(z) = self.length_at(e, m).map(|x| x.scaled(turn)) else { return false };
        self.is_steady(e, a, z, turn, depth + 1) && self.is_steady(e, z, b, turn, depth + 1)
    }

    /// Since when an edge has had the corners that it has now.
    pub fn since(&self, e: u32) -> f64 {
        let link = &self.edges[e as usize];
        let ends = link.v.iter().filter(|&&v| v != NONE);
        ends.fold(link.born, |s, &v| s.max(self.verts[v as usize].born))
    }

    /// The length of an edge at `s`, as the surfaces and corners give it.
    fn length_at(&self, e: u32, s: f64) -> Option<Length> {
        let (a, b) = (self.surf(self.left(2 * e + 1), s)?, self.surf(self.left(2 * e), s)?);
        let [Some(p), Some(q)] = self.edges[e as usize].v.map(|v| self.vertex_at(v, s)) else {
            return None;
        };
        let g = match self.plain(e, &a, &b, [p, q]) {
            Some(g) => g,
            None => self.meeting(e, &a, &b, [p, q], s),
        };
        Some(Length::of(&g.ok()?, s))
    }

    /// Lines and circles that stay lines and circles, which most edges are.
    /// `None` when this is not such an edge.
    fn plain(
        &self,
        e: u32,
        a: &Surface,
        b: &Surface,
        ends: [Point; 2],
    ) -> Option<Result<EdgeGeom, Flaw>> {
        let link = &self.edges[e as usize];
        let base = &link.base;
        let ring = link.v[0] == NONE;
        match &base.curve {
            Curve::Line { .. } if !ring => {
                let d = ends[1] - ends[0];
                let len = d.norm();
                if len < SHORT {
                    return None;
                }
                let c = Curve::Line { o: ends[0], d: d / len };
                let m = c.eval(0.5 * len);
                if !is_ruling(a, m, d / len, len) || !is_ruling(b, m, d / len, len) {
                    return None;
                }
                let ok = d.dot(self.way(e, a, b, m)) > 0.0;
                Some(if ok { Ok(EdgeGeom::new(c, 0.0, len)) } else { Err(Flaw::Short) })
            }
            Curve::Circle { f, .. } => {
                let (flat, round) = match (a, b) {
                    (Surface::Plane(p), s) | (s, Surface::Plane(p)) => (p, s),
                    _ => return None,
                };
                let axis = round.frame();
                let square = |z: Vec3| z.cross(flat.z).norm2() < 1e-28;
                if !square(f.z) {
                    return None;
                }
                // Where the plane cuts the axis, as a height on it.
                let h = |z: Vec3| (flat.o - axis.o).dot(flat.z) / z.dot(flat.z);
                let (o, r) = match round {
                    Surface::Cylinder { r, .. } if square(axis.z) => {
                        (axis.o + axis.z * h(axis.z), *r)
                    }
                    Surface::Cone { r, sin, cos, .. } if square(axis.z) => {
                        let h = h(axis.z);
                        (axis.o + axis.z * h, r + h * sin / cos)
                    }
                    Surface::Sphere { r, .. } => {
                        let h = h(flat.z);
                        (axis.o + flat.z * h, (r * r - h * h).max(0.0).sqrt())
                    }
                    _ => return None,
                };
                if r < SHORT {
                    return None;
                }
                let c = Curve::Circle { f: f.at(o), r };
                let g = if ring {
                    EdgeGeom::new(c, base.t0, base.t0 + TAU)
                } else {
                    // From the first end on to the second, however far that is.
                    let near = |p: Point, t: f64| c.eval(t).dist(p) < 10.0 * TOL;
                    let t0 = unwrap_near(c.project(ends[0], 0.0), base.t0, TAU);
                    let closed = link.v[0] == link.v[1];
                    let t1 = if closed { t0 + TAU } else { c.project(ends[1], t0) };
                    if !near(ends[0], t0)
                        || !near(ends[1], t1)
                        || !closed && ends[0].dist(ends[1]) < SHORT
                    {
                        return None;
                    }
                    EdgeGeom::new(c, t0, t1)
                };
                let (m, d) = g.curve.d1(g.mid_param());
                (d.dot(self.way(e, a, b, m)) > 0.0).then_some(Ok(g))
            }
            _ => None,
        }
    }

    /// The piece of the intersection of two surfaces that an edge runs along.
    fn meeting(
        &self,
        e: u32,
        a: &Surface,
        b: &Surface,
        ends: [Point; 2],
        s: f64,
    ) -> Result<EdgeGeom, Flaw> {
        let link = &self.edges[e as usize];
        let ring = link.v[0] == NONE;
        let base = &link.base;
        let mid = if ring { self.ring_at(e, s) } else { on_both(a, b, base.mid()) };
        if ring && mid.is_none() {
            return Err(Flaw::Short);
        }
        let mut region = base.bbox;
        let mut far = 0.0;
        if let Some(m) = mid {
            region.add(m);
            far += m.dist(base.mid());
        }
        if !ring {
            region = region.union(Aabb::from_points(ends));
            far += ends[0].dist(base.start()) + ends[1].dist(base.end());
        }
        let size = region.diagonal();
        let mut region = region.grow(2.0 * far + if ring { size } else { 0.1 * size } + 1e-3);
        let off = |c: &Curve, p: Point, lo: f64| c.eval(c.project(p, lo)).dist(p);
        let mut curves = SmallVec::new();
        for _ in 0..WIDER {
            let Some(SurfacePair::Meets { curves: found, .. }) = crossing(a, b, &region) else {
                return Err(Flaw::Apart);
            };
            curves = found;
            // A ring that an event made of a short piece can be much larger than
            // that, and the region cuts it.
            let cut =
                |c: &SectionPiece| !c.closed && mid.is_some_and(|m| off(&c.curve, m, c.t0) < TOL);
            if !ring || !link.fresh || !curves.iter().any(cut) {
                break;
            }
            region = region.grow(2.0 * region.diagonal());
        }
        // The best piece so far, with its distance from the middle.
        let mut best: Option<(f64, EdgeGeom)> = None;
        let mut short = false;
        for piece in &curves {
            let c = &piece.curve;
            let gap = mid.map_or(0.0, |m| off(c, m, piece.t0));
            if best.as_ref().is_some_and(|b| b.0 <= gap && ring) {
                continue;
            }
            if ring {
                let m = mid.unwrap();
                if gap > 10.0 * TOL || !piece.closed {
                    continue;
                }
                let d = c.d1(c.project(m, piece.t0)).1;
                let ok = d.dot(self.way(e, a, b, m)) > 0.0;
                let (c, t0, t1) = if ok {
                    (c.clone(), piece.t0, piece.t1)
                } else {
                    reversed(c, piece.t0, piece.t1)
                };
                best = Some((gap, like(c, t0, t1, base)));
                continue;
            }
            if off(c, ends[0], piece.t0).max(off(c, ends[1], piece.t0)) > 10.0 * TOL {
                continue;
            }
            // Both ways round from one end to the other.
            for back in [false, true] {
                let (c, lo, _) =
                    if back { reversed(c, piece.t0, piece.t1) } else { (c.clone(), piece.t0, 0.0) };
                let t0 = c.project(ends[0], lo);
                let mut t1 = c.project(ends[1], if c.period().is_some() { t0 } else { lo });
                if link.v[0] == link.v[1] {
                    let Some(w) = c.period() else { continue };
                    t1 = t0 + w;
                } else if let Some(w) = c.period()
                    && ends[0].dist(ends[1]) < SHORT
                    && !(0.01..0.99).contains(&((t1 - t0) / w))
                {
                    short = true;
                    continue;
                }
                if t1 <= t0 {
                    short = true;
                    continue;
                }
                let g = EdgeGeom::new(c, t0, t1);
                let (m, d) = g.curve.d1(g.mid_param());
                if d.dot(self.way(e, a, b, m)) <= 0.0 {
                    continue;
                }
                if g.curve.period().is_none() && ends[0].dist(ends[1]) < SHORT {
                    short = true;
                    continue;
                }
                let gap = mid.map_or(0.0, |x| g.nearest(x).1);
                if best.as_ref().is_none_or(|b| gap < b.0) {
                    best = Some((gap, like(g.curve, t0, t1, base)));
                }
            }
        }
        // A neck that pinches off makes two rings of one. The place that is followed lies on
        // one of them, and the other would be lost without a word about it.
        if ring
            && curves.iter().filter(|c| c.closed).count() > 1
            && let Some((_, g)) = &best
        {
            let parts = (0..16).any(|i| {
                let t = base.t0 + (base.t1 - base.t0) * (f64::from(i) + 0.5) / 16.0;
                on_both(a, b, base.curve.eval(t)).is_some_and(|p| {
                    off(&g.curve, p, g.t0) > 10.0 * TOL
                        && curves.iter().any(|c| c.closed && off(&c.curve, p, c.t0) < 10.0 * TOL)
                })
            });
            // Surfaces that had both rings in common before do not split this one. After a
            // move sideways some of its places can be closer to the other ring.
            let before = |h: u32| self.surf(self.left(h), link.born);
            let had = match (before(2 * e), before(2 * e + 1)) {
                (Some(a), Some(b)) => match crossing(&a, &b, &region) {
                    Some(SurfacePair::Meets { curves, .. }) => {
                        curves.iter().filter(|c| c.closed).count()
                    }
                    _ => 0,
                },
                _ => 0,
            };
            if parts && curves.iter().filter(|c| c.closed).count() > had {
                return Err(Flaw::Split);
            }
        }
        match best {
            Some((_, g)) => Ok(g),
            None if short || ring => Err(Flaw::Short),
            None => Err(Flaw::Apart),
        }
    }

    /// An edge along which two surfaces touch.
    fn smooth_edge(
        &self,
        e: u32,
        a: &Surface,
        b: &Surface,
        ends: [Point; 2],
    ) -> Result<EdgeGeom, Flaw> {
        let link = &self.edges[e as usize];
        let base = &link.base;
        let ring = link.v[0] == NONE;
        let carry = |t: f64| {
            let (p, d) = base.curve.d1(t);
            Some((p, touch(a, b, p, d)?))
        };
        let lies = |c: &Curve, t: f64| {
            let p = c.eval(t);
            a.dist(p).abs().max(b.dist(p).abs()) <= FIT
        };
        let done = |c: Curve| -> Result<EdgeGeom, Flaw> {
            let g = if ring {
                let turn = c.period().unwrap_or(base.t1 - base.t0);
                EdgeGeom::new(c, base.t0, base.t0 + turn)
            } else {
                trim(&c, base.t0, base.t1, ends, link.v[0] == link.v[1])?.ok_or(Flaw::Tangency)?
            };
            let ok = [0.0, 0.31, 0.72, 1.0]
                .into_iter()
                .all(|w| lies(&g.curve, g.t0 + w * (g.t1 - g.t0)));
            if ok { Ok(g) } else { Err(Flaw::Tangency) }
        };
        match &base.curve {
            Curve::Line { d, .. } => {
                let w = ends[1] - ends[0];
                let len = w.norm();
                if len < SHORT || w.dot(*d) <= 0.0 {
                    return Err(Flaw::Short);
                }
                let c = Curve::Line { o: ends[0], d: w / len };
                if !lies(&c, 0.0) || !lies(&c, 0.5 * len) || !lies(&c, len) {
                    return Err(Flaw::Tangency);
                }
                Ok(EdgeGeom::new(c, 0.0, len))
            }
            Curve::Circle { f, r } => {
                let (p, q) = carry(base.mid_param()).ok_or(Flaw::Tangency)?;
                let out = (p - f.o) / *r;
                let w = q - p;
                let r = r + w.dot(out);
                if r < SHORT {
                    return Err(Flaw::Short);
                }
                done(Curve::Circle { f: f.at(f.o + f.z * w.dot(f.z)), r })
            }
            c => {
                // Two faces on one plane, divided by any curve.
                let (p, q) = carry(base.mid_param()).ok_or(Flaw::Tangency)?;
                done(c.transformed(&crate::math::Transform::translate(q - p)))
            }
        }
    }

    /// Places the edges, and the corners at their ends, that are to be placed at
    /// the end of the edit. Returns those that cannot be, there or somewhere on
    /// the way from `from`, with the first place where that is known.
    pub fn solve(&mut self, from: f64) -> Vec<(u32, Flaw, f64)> {
        let mut open = std::mem::take(&mut self.open);
        open.sort_unstable();
        open.dedup();
        let is_open = |l: &Link| l.live && l.dirty && l.geom.is_none();
        open.retain(|&e| self.edges.get(e as usize).is_some_and(is_open));
        for &e in &open {
            for v in self.edges[e as usize].v {
                if v != NONE && self.verts[v as usize].p.is_none() {
                    self.verts[v as usize].p = self.vertex_at(v, 1.0);
                }
            }
        }
        let mut bad = Vec::new();
        for e in open {
            let link = &self.edges[e as usize];
            let ends = link.v.map(|v| if v == NONE { None } else { self.verts[v as usize].p });
            let g = if self.unchanged(e) {
                Ok(link.base.clone())
            } else {
                match self.edge_at(e, 1.0, ends) {
                    Err(f) => Err((f, 1.0)),
                    Ok(g) => match self.gone_between(e, from) {
                        None => Ok(Arc::new(g)),
                        Some((s, f)) => Err((f, s)),
                    },
                }
            };
            match g {
                Ok(g) => {
                    self.edges[e as usize].geom = Some(g);
                    self.changed.extend([self.left(2 * e), self.left(2 * e + 1)]);
                }
                Err((f, s)) => bad.push((e, f, s)),
            }
        }
        bad
    }

    /// Whether an edge is still where it was in the old body.
    fn unchanged(&self, e: u32) -> bool {
        let link = &self.edges[e as usize];
        let still = |h: u32| self.faces[self.left(h) as usize].change.is_still();
        !link.fresh
            && still(2 * e)
            && still(2 * e + 1)
            && (link.v[0] == NONE
                || self.body.edge(link.id).v.iter().zip(link.v).all(|(old, v)| {
                    let k = &self.verts[v as usize];
                    k.id == *old && k.p == Some(k.from)
                }))
    }

    /// The geometry of any edge in the web at `s`, if it is sound.
    pub fn geom_at(&self, e: u32, s: f64) -> Option<Arc<EdgeGeom>> {
        let link = &self.edges[e as usize];
        match &link.geom {
            _ if !link.dirty => Some(link.base.clone()),
            Some(g) if s == 1.0 => Some(g.clone()),
            _ => self.whole_edge_at(e, s).ok().map(Arc::new),
        }
    }

    /// The geometry of an edge at `s`, with its ends worked out for it.
    pub fn whole_edge_at(&self, e: u32, s: f64) -> Result<EdgeGeom, Flaw> {
        let ends =
            self.edges[e as usize].v.map(|v| if v == NONE { None } else { self.vertex_at(v, s) });
        self.edge_at(e, s, ends)
    }
}

/// Sign of the triple product of three normals.
pub(super) fn turn(n: [Vec3; 3]) -> i8 {
    let d = n[0].dot(n[1].cross(n[2]));
    if d.abs() < 1e-6 { 0 } else { d.signum() as i8 }
}

/// Cuts a curve between two points that lie near `t0` and `t1`. `Ok(None)` when
/// the points are not on the curve, which happens where a curve ends.
fn trim(
    c: &Curve,
    t0: f64,
    t1: f64,
    ends: [Point; 2],
    round: bool,
) -> Result<Option<EdgeGeom>, Flaw> {
    let place = |p: Point, t: f64| {
        let q = c.eval(t);
        if q == p {
            return t;
        }
        match c.period() {
            Some(w) => unwrap_near(c.project(p, t - 0.5 * w), t, w),
            None => c.project(p, t),
        }
    };
    let a = place(ends[0], t0);
    let b = if round { a + c.period().unwrap_or(0.0) } else { place(ends[1], t1) };
    let (p, q) = (c.eval(a), c.eval(b));
    if p.dist(ends[0]).max(q.dist(ends[1])) > 10.0 * TOL {
        return Ok(None);
    }
    if b <= a || (p.dist(q) < SHORT && (b - a) < 0.5 * c.period().unwrap_or(f64::INFINITY)) {
        return Err(Flaw::Short);
    }
    if c.period().is_some_and(|w| b - a > w * (1.0 + 1e-9)) {
        return Err(Flaw::Short);
    }
    Ok(Some(EdgeGeom::new(c.clone(), a, b)))
}

/// Gives a new circle the frame of the one it comes from, so that parameters
/// stay where they were, and moves other closed curves into their first turn.
fn like(c: Curve, t0: f64, t1: f64, base: &EdgeGeom) -> EdgeGeom {
    if let (Curve::Circle { f, r }, Curve::Circle { f: g, .. }) = (&c, &base.curve)
        && f.z.dot(g.z) > 0.0
        && f.z.cross(g.z).norm2() < 1e-28
    {
        let d = Curve::Circle { f: g.at(f.o), r: *r };
        let whole = t1 - t0 > TAU - 1e-9;
        let a = if whole && base.t1 - base.t0 > TAU - 1e-9 {
            base.t0
        } else {
            unwrap_near(d.project(c.eval(t0), 0.0), base.t0, TAU)
        };
        return EdgeGeom::new(d, a, a + (t1 - t0));
    }
    let k = c.period().map_or(0.0, |w| (t0 / w).floor() * w);
    EdgeGeom::new(c, t0 - k, t1 - k)
}
