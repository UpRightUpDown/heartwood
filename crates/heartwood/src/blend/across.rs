//! Corners of three chamfers where one runs through to the face across and the
//! two others end on it.
//!
//! This is what comes out when the one that runs through is made first and the
//! others after it. Building it in one step needs no order between edges, and
//! a body can ask for a different order at each of its corners.

use super::corner::{Piece, after, between, pierce, turn};
use super::splice::Job;
use super::star::{Spoke, Star};
use crate::TOL;
use crate::math::Point;
use crate::topo::EdgeGeom;
use smallvec::smallvec;

/// Where a strip ends on one that runs through.
pub struct Foot {
    /// Parameter on the strip that runs through, on the wall they share.
    t: f64,
    /// Parameters on the strip that ends, on the wall and on the floor.
    wall: f64,
    floor: f64,
    /// The points on the wall and on the floor.
    p: Point,
    m: Point,
}

/// A corner where one strip runs through and two end on it.
pub struct Across {
    feet: [Foot; 2],
    /// Curves in which the two strips end, from the wall to the floor.
    cuts: [Piece; 2],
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
        // Where a neighbour ends: its parameters on the wall and on the floor,
        // the one of strip 0 on the wall, and the points.
        let side = |sp: Spoke, side: usize| {
            let s = self.strip_at(sp);
            let (t, w, p) = if side == after(sp.end) {
                self.cross(i, sp)?
            } else {
                let (w, t, p) = self.cross(sp, i)?;
                (t, w, p)
            };
            let line = s.sides[side].curve.as_ref()?;
            let room = (s.reach() + first.reach()) / s.speed();
            let q = pierce(line, w - room, w + room, &first.surface)
                .into_iter()
                .min_by(|x, y| (x - w).abs().total_cmp(&(y - w).abs()))?;
            let m = line.eval(q);
            let shows = |x: Point| s.shows(x, 1e-6);
            let cut = between(&s.surface, &first.surface, p, m, v, shows)?;
            Some((Foot { t, wall: w, floor: q, p, m }, cut))
        };
        let (fj, cj) = side(j, after(j.end))?;
        let (fk, ck) = side(k, 1 - after(k.end))?;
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
        Some(Across { feet: [fj, fk], cuts: [cj, ck], low })
    }

    pub fn end_across(&mut self, star: &Star, ends: Across) {
        let Across { feet: [a, b], cuts: [ca, cb], low } = ends;
        let [i, j, k] = star.spokes[..] else { unreachable!("three edges") };
        let [pa, ma, pb, mb] = [a.p, a.m, b.p, b.m].map(|x| self.add_vert(x));
        let ca = self.add_piece(ca, [pa, ma]);
        let cb = self.add_piece(cb, [pb, mb]);
        let low = self.add_piece(low, [ma, mb]);
        self.end_strip(i, [(a.t, pa), (b.t, pb)], smallvec![ca, low, turn(cb)]);
        self.end_strip(j, [(a.floor, ma), (a.wall, pa)], smallvec![turn(ca)]);
        self.end_strip(k, [(b.wall, pb), (b.floor, mb)], smallvec![cb]);
        self.insert(star.faces[1], k, low);
        self.gone.extend(star);
    }
}
