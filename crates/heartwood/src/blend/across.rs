//! Corners of three edges where one chamfer runs through to the face across and
//! the chamfers beside it end on it.
//!
//! This is what comes out when the one that runs through is made first and the
//! others after it. Building it in one step needs no order between edges, and
//! a body can ask for a different order at each of its corners. The new edges
//! are plain cuts between two surfaces, so this works at any angle.

use super::corner::{Hit, Piece, after, between, pierce, turn};
use super::splice::Job;
use super::star::{Spoke, Star};
use crate::TOL;
use crate::math::Point;
use crate::topo::EdgeGeom;
use smallvec::smallvec;
use std::f64::consts::TAU;

/// Where the strip that runs through meets a neighbour, or an edge that stays.
struct Foot {
    /// Parameter on the strip that runs through, on the wall they share.
    t: f64,
    /// Parameters on the neighbour, on the wall and on the floor. They are the
    /// same for an edge that stays.
    wall: f64,
    floor: f64,
    /// The points on the wall and on the floor.
    p: Point,
    m: Point,
    /// The curve in which the neighbour ends, from the wall to the floor.
    cut: Option<Piece>,
}

/// A corner where one strip runs through.
pub struct Across {
    feet: [Foot; 2],
    /// Where the strip that runs through meets the floor.
    low: Piece,
}

impl Job<'_> {
    /// Works out the corner where strip 0 runs through to the face between the
    /// two others. `None` when these do not both reach that face on it.
    pub fn across(&self, star: &Star) -> Option<Across> {
        let [i, j, k] = star.spokes[..] else { return None };
        let v = self.body.vertex(star.vert).p;
        let floor = self.body.face(star.faces[1]);
        let first = self.strip_at(i);
        let (a, b) = (self.hit(i, after(i.end), j, true)?, self.hit(i, 1 - after(i.end), k, true)?);
        let base = between(&first.surface, &floor.surface, a.p, b.p, v, |x| first.shows(x, 1e-6))?;
        let side = |sp: Spoke, side: usize, h: Hit| {
            if !self.is_blended(sp) {
                return Some(Foot { t: h.t, wall: h.s, floor: h.s, p: h.p, m: h.p, cut: None });
            }
            let s = self.strip_at(sp);
            let (t, w, p) = if side == after(sp.end) {
                self.cross(i, sp)?
            } else {
                let (w, t, p) = self.cross(sp, i)?;
                (t, w, p)
            };
            let line = s.sides[side].curve.as_ref()?;
            // At a shallow angle that is far from the vertex.
            let mut room = 20.0 * (s.reach() + first.reach()) / s.speed();
            if line.period().is_some() {
                room = room.min(0.5 * TAU);
            }
            let q = pierce(line, w - room, w + room, &first.surface)
                .into_iter()
                .min_by(|x, y| (x - w).abs().total_cmp(&(y - w).abs()))?;
            let m = line.eval(q);
            let cut = between(&s.surface, &first.surface, p, m, v, |x| s.shows(x, 1e-6))?;
            Some(Foot { t, wall: w, floor: q, p, m, cut: Some(cut) })
        };
        let fj = side(j, after(j.end), a)?;
        let fk = side(k, 1 - after(k.end), b)?;
        let g = &base.geom;
        let on = |m: Point| {
            let t = g.curve.project(m, 0.5 * (g.t0 + g.t1));
            (g.curve.eval(t).dist(m) <= TOL).then_some(t)
        };
        let (t0, t1) = (on(fj.m)?, on(fk.m)?);
        let (t0, t1) = if base.fwd { (t0, t1) } else { (t1, t0) };
        if t1 <= t0 || g.curve.eval(t0).dist(g.curve.eval(t1)) <= TOL {
            return None;
        }
        let low = Piece { geom: EdgeGeom::new(g.curve.clone(), t0, t1), fwd: base.fwd };
        Some(Across { feet: [fj, fk], low })
    }

    pub fn end_across(&mut self, star: &Star, ends: Across) {
        let Across { feet: [a, b], low } = ends;
        let [i, j, k] = star.spokes[..] else { unreachable!("three edges") };
        // The points on the wall and on the floor, and the cut between them.
        let mut place = |sp: Spoke, f: &mut Foot| {
            let m = self.add_vert(f.m);
            let Some(cut) = f.cut.take() else {
                self.trim(sp, f.wall, m);
                return (m, m, None);
            };
            let p = self.add_vert(f.p);
            (p, m, Some(self.add_piece(cut, [p, m])))
        };
        let (mut a, mut b) = (a, b);
        let ((pa, ma, ca), (pb, mb, cb)) = (place(j, &mut a), place(k, &mut b));
        let low = self.add_piece(low, [ma, mb]);
        let chain = ca.into_iter().chain([low]).chain(cb.map(turn)).collect();
        self.end_strip(i, [(a.t, pa), (b.t, pb)], chain);
        if let Some(ca) = ca {
            self.end_strip(j, [(a.floor, ma), (a.wall, pa)], smallvec![turn(ca)]);
        }
        if let Some(cb) = cb {
            self.end_strip(k, [(b.wall, pb), (b.floor, mb)], smallvec![cb]);
        }
        self.insert(star.faces[1], k, low);
        self.gone.extend(star);
    }
}
