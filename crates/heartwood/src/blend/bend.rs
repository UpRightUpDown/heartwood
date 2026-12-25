//! Corners of three edges where one strip runs through and the others go around
//! it.
//!
//! The first strip runs out on the face between the two other edges, as if it
//! were the only one, and leaves a new edge there. The blends beside it go on
//! along that edge. For rounds between square walls the new strip is a piece of
//! a torus, which fits box corners with a larger radius on one edge, the inner
//! corners of a bracket, and the feet and pockets of bosses.
//!
//! It also gives a clear end to two blends of different convexity when the third
//! edge stays: the one that is like the third edge goes first, and the other one
//! turns around it until it leaves the body.

use super::corner::{Piece, between, cutter, param_on, pierce, turn};
use super::splice::{Job, Skin};
use super::star::{Spoke, Star};
use super::strip::{FLAT, Strip};
use super::{BlendError, Size};
use crate::TOL;
use crate::geom::Curve;
use crate::math::Point;
use crate::topo::{EdgeGeom, Face, FaceId, VertId};
use smallvec::{SmallVec, smallvec};
use std::sync::Arc;

/// One end of the new strip.
struct Foot {
    /// Where it leaves the shared face and the first strip.
    low: Point,
    high: Point,
    /// Parameters of the two points on the new strip.
    own: [f64; 2],
    /// Parameter of the high point on the first strip.
    first: f64,
    /// Parameters of the two points on the neighbour. Only the low one counts
    /// for an edge that stays.
    next: [f64; 2],
}

/// The new strip and the edge it follows.
struct Arch {
    strip: Strip,
    edge: Arc<EdgeGeom>,
    /// Whether the edge runs from the second spoke to the third.
    fwd: bool,
    /// Sides of the strip on the first strip and on the shared face.
    top: usize,
    bottom: usize,
}

/// A corner where one strip runs through and the others go around it.
pub struct Bend {
    arch: Arch,
    feet: [Foot; 2],
    /// The edges around the new strip: on the shared face, on the first strip,
    /// and the two ends.
    rim: [Piece; 4],
}

impl Arch {
    fn curve(&self, side: usize) -> Option<&Curve> {
        self.strip.sides[side].curve.as_ref()
    }

    /// Parameter of a point on one side.
    fn on(&self, side: usize, p: Point) -> Option<f64> {
        let t = self.strip.station(p, 0.5 * (self.edge.t0 + self.edge.t1));
        (self.strip.contact(side, t).dist(p) <= TOL).then_some(t)
    }

    /// Where one side crosses a surface, for a little more than its length.
    fn cuts(&self, side: usize, s: &crate::geom::Surface) -> SmallVec<[f64; 4]> {
        let (t0, t1) = (self.edge.t0, self.edge.t1);
        let Some(c) = self.curve(side) else { return SmallVec::new() };
        let room = c.period().map_or(2.0 * (t1 - t0), |p| 0.5 * (p - (t1 - t0)).max(0.0));
        pierce(c, t0 - room, t1 + room, s)
    }

    /// One side between two parameters, from the second spoke to the third.
    fn piece(&self, side: usize, a: f64, b: f64) -> Option<Piece> {
        let (t0, t1) = if self.fwd { (a, b) } else { (b, a) };
        let geom = EdgeGeom::new(self.curve(side)?.clone(), t0, t1);
        ((t1 - t0) * self.strip.speed() > TOL).then_some(Piece { geom, fwd: self.fwd })
    }
}

/// The size of a chamfer or round, seen from the face `first`.
fn seen_from(size: Size, first: bool) -> Option<Size> {
    match size {
        Size::Flat(c) if !first => c.swapped().map(Size::Flat),
        s => Some(s),
    }
}

/// The side of a strip that comes after its edge, counter-clockwise around the
/// vertex.
fn after(s: Spoke) -> usize {
    super::corner::after(s.end)
}

impl Job<'_> {
    pub fn is_blended(&self, s: Spoke) -> bool {
        self.strip_of.contains_key(&s.edge.0)
    }

    /// The size of the new strip when spoke `i` goes first, seen from the shared
    /// face. `None` when the two others do not fit together.
    pub fn bend_size(&self, star: &Star, i: usize) -> Option<Size> {
        let (j, k) = (star.spokes[(i + 1) % 3], star.spokes[(i + 2) % 3]);
        // The shared face comes after `j` and before `k`.
        let size = |s: Spoke, side: usize| {
            self.is_blended(s).then(|| seen_from(self.strip_at(s).size, side == 0))
        };
        match (size(j, after(j)), size(k, 1 - after(k))) {
            (Some(a), Some(b)) => a.filter(|a| b.is_some_and(|b| a.is_like(b))),
            (a, b) => a.or(b)?,
        }
    }

    /// Works out the corner where spoke 0 goes first.
    pub fn bend(&self, star: &Star) -> Result<Bend, BlendError> {
        let arch = self.arch(star)?;
        let parts = || {
            let (a, b) = (self.foot(star, &arch, 1)?, self.foot(star, &arch, 2)?);
            let low = arch.piece(arch.bottom, a.own[0], b.own[0])?;
            let high = arch.piece(arch.top, a.own[1], b.own[1])?;
            // Seen from the vertex, from the side after the edge.
            let ga = self.tip(star, &arch, 1, a.low, a.high)?;
            let gb = self.tip(star, &arch, 2, b.high, b.low)?;
            Some(([a, b], [low, high, ga, gb]))
        };
        let (feet, rim) = parts().ok_or_else(|| self.corner(star, 0))?;
        Ok(Bend { arch, feet, rim })
    }

    pub fn end_bend(&mut self, star: &Star, bend: Bend) {
        let Bend { arch, feet: [a, b], rim: [low, high, ga, gb] } = bend;
        let [_, j, k] = star.spokes[..] else { unreachable!("three edges") };
        let [la, ha, lb, hb] = [a.low, a.high, b.low, b.high].map(|p| self.add_vert(p));
        let low = self.add_piece(low, [la, lb]);
        let high = self.add_piece(high, [ha, hb]);
        let ga = self.add_piece(ga, [la, ha]);
        let gb = self.add_piece(gb, [hb, lb]);
        self.end_strip(star.spokes[0], [(a.first, ha), (b.first, hb)], smallvec![high]);
        if self.is_blended(j) {
            self.end_strip(j, [(a.next[0], la), (a.next[1], ha)], smallvec![ga]);
        } else {
            self.trim(j, a.next[0], la);
            self.insert(star.faces[0], j, turn(ga));
        }
        if self.is_blended(k) {
            self.end_strip(k, [(b.next[1], hb), (b.next[0], lb)], smallvec![gb]);
        } else {
            self.trim(k, b.next[0], lb);
            self.insert(star.faces[2], star.spokes[0], turn(gb));
        }
        self.insert(star.faces[1], k, low);
        let rim = vec![low, turn(gb), turn(high), turn(ga)];
        self.add_patch(Skin::Bend(Box::new(arch.strip)), rim);
        self.gone.extend(star);
    }

    /// Runs the first strip out on the shared face and blends the edge there.
    fn arch(&self, star: &Star) -> Result<Arch, BlendError> {
        let refuse = self.corner(star, 0);
        let [i, j, k] = star.spokes[..] else { return Err(refuse) };
        let next = if self.is_blended(j) { j } else { k };
        let size = self.bend_size(star, 0).ok_or(refuse.clone())?;
        let first = self.strip_at(i);
        let floor = self.body.face(star.faces[1]);
        let v = self.body.vertex(star.vert).p;
        let hits = self.hit(i, after(i), j, true).zip(self.hit(i, 1 - after(i), k, true));
        let (a, b) = hits.ok_or(refuse.clone())?;
        let ends = [Some((j, a.s)), Some((k, b.s))];
        let edge = self.across_face(first, star.faces[1], [a.p, b.p], ends, v);
        let edge = edge.ok_or(refuse.clone())?;
        let skin = Face::new(first.surface.clone(), first.sense, []);
        let (own, other) = ((FaceId::NONE, &skin), (star.faces[1], floor));
        let faces = if edge.fwd { [own, other] } else { [other, own] };
        let size = seen_from(size, !edge.fwd).ok_or(refuse.clone())?;
        let g = Arc::new(edge.geom);
        let strip = Strip::between(next.edge, &g, [VertId::NONE; 2], faces, size)?;
        if strip.convex != self.strip_at(next).convex {
            return Err(refuse);
        }
        let (top, bottom) = if edge.fwd { (0, 1) } else { (1, 0) };
        Ok(Arch { strip, edge: g, fwd: edge.fwd, top, bottom })
    }

    /// The end of the new strip at spoke `n`, which is 1 or 2.
    fn foot(&self, star: &Star, arch: &Arch, n: usize) -> Option<Foot> {
        let (i, sp) = (star.spokes[0], star.spokes[n]);
        let floor = self.body.face(star.faces[1]);
        let at_start = (n == 1) == arch.fwd;
        let u = if at_start { arch.edge.t0 } else { arch.edge.t1 };
        let first = self.strip_at(i);
        if !self.is_blended(sp) {
            // It goes on until it leaves the body on the face between the first
            // strip and this edge.
            let wall = self.body.face(star.faces[if n == 1 { 0 } else { 2 }]);
            let edge = self.body.edge(sp.edge);
            let from = arch.edge.t0 + arch.edge.t1 - u;
            let fin = edge.uses.iter().find(|x| x.face == star.faces[1])?;
            // It has to come from inside the shared face.
            let leaves = |t: f64, x: f64| {
                let (p, d) = arch.curve(arch.bottom)?.d1(t);
                let along = edge.geom.curve.d1(x).1 * if fin.fwd { 1.0 } else { -1.0 };
                Some(d.dot(floor.normal(p).cross(along)) * (u - from) < 0.0)
            };
            let (low, s) = arch
                .cuts(arch.bottom, &wall.surface)
                .into_iter()
                .filter(|t| (t - from) * (u - from) > 0.0)
                .filter_map(|t| {
                    let x = param_on(edge, sp.end, arch.strip.contact(arch.bottom, t))?;
                    leaves(t, x)?.then_some((t, x))
                })
                .min_by(|a, b| (a.0 - from).abs().total_cmp(&(b.0 - from).abs()))?;
            let side = if n == 1 { after(i) } else { 1 - after(i) };
            let skin = Face::new(first.surface.clone(), first.sense, []);
            let line = first.sides[side].curve.as_ref()?;
            let high = arch
                .cuts(arch.top, &cutter(&skin, line))
                .into_iter()
                .min_by(|a, b| (a - u).abs().total_cmp(&(b - u).abs()))?;
            let q = arch.strip.contact(arch.top, high);
            let t = first.station(q, if i.end == 0 { first.geom.t0 } else { first.geom.t1 });
            return (first.contact(side, t).dist(q) <= TOL).then_some(Foot {
                low: arch.strip.contact(arch.bottom, low),
                high: q,
                own: [low, high],
                first: t,
                next: [s, s],
            });
        }
        let next = self.strip_at(sp);
        let (t, s, q, side) = if n == 1 {
            let (t, s, q) = self.cross(i, sp)?;
            (t, s, q, after(sp))
        } else {
            let (s, t, q) = self.cross(sp, i)?;
            (t, s, q, 1 - after(sp))
        };
        let near = if sp.end == 0 { next.geom.t0 } else { next.geom.t1 };
        let p0 = arch.edge.curve.eval(u);
        let s0 = next.station(p0, near);
        // Rounds go over into each other smoothly, and chamfers with a kink.
        let smooth = next.geom.curve.tangent(s0).cross(arch.edge.curve.tangent(u)).norm() <= FLAT;
        let (own, low) = if smooth {
            (u, next.contact(side, s0))
        } else {
            let cut = cutter(floor, next.sides[side].curve.as_ref()?);
            let cuts = arch.cuts(arch.bottom, &cut);
            let t = cuts.into_iter().min_by(|a, b| (a - u).abs().total_cmp(&(b - u).abs()))?;
            (t, arch.strip.contact(arch.bottom, t))
        };
        let s_low = next.station(low, s0);
        let fits = arch.strip.contact(arch.bottom, own).dist(low) <= TOL
            && next.contact(side, s_low).dist(low) <= TOL;
        let own = [own, arch.on(arch.top, q)?];
        fits.then_some(Foot { low, high: q, own, first: t, next: [s_low, s] })
    }

    /// The edge across an end of the new strip.
    fn tip(&self, star: &Star, arch: &Arch, n: usize, p: Point, q: Point) -> Option<Piece> {
        let sp = star.spokes[n];
        let own = &arch.strip;
        if !self.is_blended(sp) {
            let wall = self.body.face(star.faces[if n == 1 { 0 } else { 2 }]);
            return between(&own.surface, &wall.surface, p, q, p, |x| own.shows(x, 1e-6));
        }
        let next = self.strip_at(sp);
        if next.radius().is_some() {
            let t = next.station(p, 0.5 * (next.geom.t0 + next.geom.t1));
            return Some(Piece { geom: next.section(t, after(sp)), fwd: true });
        }
        let ok = |x: Point| next.shows(x, 1e-6) && own.shows(x, 1e-6);
        between(&next.surface, &own.surface, p, q, p, ok)
    }
}
