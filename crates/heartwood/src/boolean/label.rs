//! Labels every fragment as inside, outside or on the other body.
//!
//! Around a shared piece the faces of the other body cut space into sectors,
//! and each fragment that ends at the piece starts out in one of them. That
//! labels every fragment at the cut, usually several times over, and the
//! answers have to agree. Labels spread over edges that the other body does not
//! touch. Only a part that never meets the other body needs a ray.

use super::arrange::{Arrangement, IdMap, NONE, PFin, Piece, find, pair_key};
use super::inside::point_in_body;
use super::split::{Frag, Frags};
use super::{BooleanError, Input, Op};
use crate::math::{Aabb, Vec3};
use crate::par::{gather, map};
use crate::topo::{Chart, EdgeGeom, Face, FaceId, Loc};
use smallvec::SmallVec;
use std::cell::Cell;
use std::f64::consts::TAU;

/// Where a fragment lies relative to the other body.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    In,
    Out,
    /// On a face of the other body with the same outward normal.
    Same,
    /// On a face of the other body with the opposite outward normal.
    Opposite,
}

/// What one piece says about the fragments at it.
enum Clue {
    Is(u32, State),
    /// The other body does not come between these two.
    Alike(u32, u32),
    /// The other body cuts this face of the arrangement here, but the cut has been lost.
    Lost(u32),
}

/// What happens to each fragment: `None` drops it, `Some(true)` turns it
/// around.
pub type Keep = Vec<Option<bool>>;

/// What an operation does with fragments in these states.
pub fn keeps(fr: &Frags, states: &[State], op: Op) -> Keep {
    fr.frags.iter().zip(states).map(|(f, &s)| decide(op, f.side, s)).collect()
}

/// Where each fragment lies.
pub fn states(ar: &Arrangement, fr: &mut Frags) -> Result<Vec<State>, BooleanError> {
    add_far_faces(ar, fr);
    let whole = &fr.whole;
    let n = fr.frags.len();
    let mut up: Vec<u32> = (0..n as u32).collect();
    let mut found: Vec<Option<State>> = vec![None; n];
    let mut note = |k: u32, s: State, frags: &[Frag]| {
        let f = &mut found[k as usize];
        match *f {
            Some(old) if old != s => Err(frags[k as usize].fails(BooleanError::Labels)),
            _ => {
                *f = Some(s);
                Ok(())
            }
        }
    };

    // A fragment that reaches out of the box of the other body is outside.
    let boxes = [1, 0].map(|s: usize| ar.bodies[s].bbox().grow(ar.slack));
    let far = map(&fr.frags, 50, |f| reaches_out(ar, f, &boxes[f.side as usize]));
    for k in (0..n).filter(|&k| far[k]) {
        note(k as u32, State::Out, &fr.frags)?;
    }

    let numbers: Vec<u32> = (0..ar.pieces.len() as u32).collect();
    let clues = gather(&numbers, 300, |&p, clues| {
        let (piece, of) = (&ar.pieces[p as usize], &fr.of_fin[p as usize]);
        let sides: [SmallVec<[usize; 4]>; 2] = [0u8, 1].map(|s| {
            (0..piece.fins.len())
                .filter(|&i| ar.faces[piece.fins[i].face as usize].side == s)
                .collect()
        });
        if sides[0].is_empty() || sides[1].is_empty() {
            // Not touched by the other body: both sides are alike.
            let s = sides[0].is_empty() as usize;
            let mut one = NONE;
            let mut link = |k: u32| {
                if k == NONE {
                    return;
                }
                if one != NONE {
                    clues.push(Clue::Alike(one, k));
                }
                one = k;
            };
            sides[s].iter().for_each(|&i| link(of[i]));
            if sides[s].len() == 1 {
                for u in &ar.bodies[s].edge(piece.src[s]).uses {
                    if let Some(&k) = whole[s].get(&u.face.0) {
                        link(k);
                    }
                }
            }
            return;
        }
        let around = Around::new(ar, piece);
        for s in 0..2 {
            for (at, &i) in sides[s].iter().enumerate() {
                let state = around.state(ar, i, &sides[1 - s]);
                if of[i] != NONE {
                    clues.extend(state.map(|state| Clue::Is(of[i], state)));
                    continue;
                }
                // A piece that ends inside the face. It has the same on both of
                // its sides, or a part of the cut is missing.
                let face = piece.fins[i].face;
                let twin = sides[s][at + 1..].iter().find(|&&j| piece.fins[j].face == face);
                let other = twin.and_then(|&j| around.state(ar, j, &sides[1 - s]));
                if state.zip(other).is_some_and(|(a, b)| a != b) {
                    clues.push(Clue::Lost(face));
                }
            }
        }
    });
    // An edge that pierces a face is inside on one side of it only.
    for (e, ed) in ar.edges.iter().enumerate() {
        if !ed.changed && !ed.edge.is_ring() {
            continue;
        }
        for &(p, dir) in &ed.pieces {
            let (piece, of) = (&ar.pieces[p as usize], &fr.of_fin[p as usize]);
            for (k, n) in piece.n.into_iter().enumerate() {
                if n == NONE || ar.nodes[n as usize].pierce != e as u32 {
                    continue;
                }
                let own = |f: &PFin| ar.faces[f.face as usize].side == ed.side;
                if !piece.fins.iter().all(own) {
                    continue;
                }
                // The piece comes after its first node in its own direction.
                let inside = ar.nodes[n as usize].sides[((k == 0) == dir) as usize];
                let state = if inside { State::In } else { State::Out };
                // The fragments around such a piece are alike, so one is enough.
                if let Some(&k) = of.iter().find(|&&k| k != NONE) {
                    note(k, state, &fr.frags)?;
                }
            }
        }
    }
    for clue in clues {
        match clue {
            Clue::Is(k, state) => note(k, state, &fr.frags)?,
            Clue::Lost(face) => {
                let f = &ar.faces[face as usize];
                return Err(BooleanError::Labels(Input::of(f.side), f.id));
            }
            Clue::Alike(j, k) => {
                let (x, y) = (find(&mut up, j), find(&mut up, k));
                up[x.max(y) as usize] = x.min(y);
            }
        }
    }

    // Spread over edges that have no piece. Fragments that reach far out are
    // labelled already and can have very many edges, so start from the others.
    for k in 0..n {
        let f = &fr.frags[k];
        if !f.whole || far[k] {
            continue;
        }
        let s = f.side as usize;
        for fin in ar.bodies[s].face(f.id).fins() {
            if ar.edge_ix[s].contains_key(&fin.edge.0) {
                continue;
            }
            let mate = ar.bodies[s].edge(fin.edge).mate(fin.fwd).face;
            let other = match whole[s].get(&mate.0) {
                Some(&o) => Some(o),
                None => ar.face_ix[s].get(&mate.0).and_then(|&x| {
                    let range = fr.first[x as usize]..fr.first[x as usize + 1];
                    if range.len() == 1 {
                        return Some(range.start);
                    }
                    let l = ar.faces[x as usize].loop_of(fin.edge)?;
                    range.into_iter().find(|&o| fr.frags[o as usize].old.binary_search(&l).is_ok())
                }),
            };
            if let Some(o) = other {
                let (x, y) = (find(&mut up, k as u32), find(&mut up, o));
                up[x.max(y) as usize] = x.min(y);
            }
        }
    }

    let mut group: Vec<Option<State>> = vec![None; n];
    for k in 0..n {
        if let Some(s) = found[k] {
            let r = find(&mut up, k as u32) as usize;
            match group[r] {
                Some(old) if old != s => return Err(fr.frags[k].fails(BooleanError::Labels)),
                _ => group[r] = Some(s),
            }
        }
    }
    // A part that never meets the other body is labelled by its points. No contact
    // speaks against a wrong answer there, so points of two faces have to agree.
    let mut asked: IdMap<u32, u8> = Default::default();
    for (k, f) in fr.frags.iter().enumerate() {
        let r = find(&mut up, k as u32);
        let (count, state) = (asked.get(&r).copied().unwrap_or(0), &mut group[r as usize]);
        if count == 2 || (count == 0 && state.is_some()) {
            continue;
        }
        if let Some(s) = by_point(ar, f) {
            if state.is_some_and(|old| old != s) {
                return Err(f.fails(BooleanError::Labels));
            }
            *state = Some(s);
            asked.insert(r, count + 1);
        }
    }
    let state = |k: u32| group[find(&mut up, k) as usize].ok_or(BooleanError::Undecided);
    (0..n as u32).map(state).collect()
}

fn decide(op: Op, side: u8, state: State) -> Option<bool> {
    let at = |own: bool, other: bool| {
        if side == 0 { op.keeps(own, other) } else { op.keeps(other, own) }
    };
    // Whether the result is behind and in front of the fragment.
    let (behind, front) = match state {
        State::In => (at(true, true), at(false, true)),
        State::Out => (at(true, false), at(false, false)),
        // The copy of the first body stands for both.
        _ if side == 1 => return None,
        State::Same => (at(true, true), at(false, false)),
        State::Opposite => (at(true, false), at(false, true)),
    };
    (behind != front).then_some(front)
}

/// Adds faces within the box of the other body that were too far from its
/// faces to take part so far, and notes the fragments of all whole faces.
fn add_far_faces(ar: &Arrangement, fr: &mut Frags) {
    for (k, f) in fr.frags.iter().enumerate() {
        if f.whole {
            fr.whole[f.side as usize].insert(f.id.0, k as u32);
        }
    }
    for s in 0..2 {
        let body = ar.bodies[s];
        let bb = ar.bodies[1 - s].bbox().grow(ar.slack);
        let mut list: Vec<FaceId> = Vec::new();
        body.index.overlapping(body, &bb, |f| {
            if !ar.face_ix[s].contains_key(&f.0) {
                list.push(f);
            }
        });
        list.sort_unstable();
        list.dedup();
        for id in list {
            fr.whole[s].insert(id.0, fr.frags.len() as u32);
            fr.frags.push(Frag { side: s as u8, id, whole: true, ..Default::default() });
        }
    }
}

fn frag_box(ar: &Arrangement, f: &Frag) -> Aabb {
    let body = ar.bodies[f.side as usize];
    if f.whole {
        return body.face_bbox(f.id);
    }
    let chart = body.chart(f.id);
    let new = f.charts.iter().fold(Aabb::EMPTY, |b, c| b.union(c.bbox));
    f.old.iter().fold(new, |b, &i| b.union(chart.loops[i as usize].bbox))
}

/// Whether some boundary point of the fragment is outside a box.
fn reaches_out(ar: &Arrangement, f: &Frag, o: &Aabb) -> bool {
    let bb = frag_box(ar, f);
    if o.contains(bb.min) && o.contains(bb.max) {
        return false;
    }
    // Boxes of curves are not tight, so make sure with real points.
    let out = |g: &EdgeGeom, o: &Aabb| {
        [0.0, 0.31, 0.64].iter().any(|k| !o.contains(g.curve.eval(g.t0 + k * (g.t1 - g.t0))))
    };
    let body = ar.bodies[f.side as usize];
    let face = body.face(f.id);
    let old = |i: usize| face.loops[i].iter().any(|x| out(&body.edge(x.edge).geom, o));
    if f.whole {
        return (0..face.loops.len()).any(old);
    }
    // A piece can end a little beside its nodes.
    let near = |p: &Piece| {
        p.n.iter().filter(|&&n| n != NONE).map(|&n| ar.nodes[n as usize].tol).fold(0.0, f64::max)
    };
    let new = |p: &Piece| out(&p.geom, &o.grow(near(p)));
    f.loops.iter().flatten().any(|h| new(&ar.pieces[h.0 as usize]))
        || f.old.iter().any(|&i| old(i as usize))
}

/// Classifies a fragment that has no contact with the other body by one of its
/// points.
fn by_point(ar: &Arrangement, f: &Frag) -> Option<State> {
    let s = f.side as usize;
    let chart = ar.bodies[s].chart(f.id);
    let p = if f.whole {
        chart.interior_point()?
    } else {
        let surface = ar.faces[ar.face_ix[s][&f.id.0] as usize].chart.surface().clone();
        let fits = f.charts.iter().all(|c| c.fits(&surface));
        let mut loops = f.charts.clone();
        loops.extend(f.old.iter().map(|&i| chart.loops[i as usize].clone()));
        if !fits {
            return None;
        }
        Chart::from_loops(surface, ar.bodies[s].face(f.id).sense, loops).interior_point()?
    };
    // On a face of the same surface?
    if let Some(&x) = ar.face_ix[s].get(&f.id.0) {
        for (&key, &same) in &ar.same {
            let (a, b) = ((key >> 32) as u32, key as u32);
            let (own, other) = if s == 0 { (a, b) } else { (b, a) };
            if own == x && ar.faces[other as usize].chart.locate(p, ar.tol) == Loc::In {
                return Some(if same { State::Same } else { State::Opposite });
            }
        }
    }
    // A point on the boundary of the other body has no side.
    let o = ar.bodies[1 - s];
    let on = Cell::new(false);
    o.index.overlapping(o, &Aabb { min: p, max: p }.grow(ar.slack), |id| {
        let g = &o.face(id).surface;
        if !on.get() && g.dist(p).abs() <= ar.tol {
            on.set(o.chart(id).locate(g.closest(p), ar.tol) != Loc::Out);
        }
    });
    if on.get() {
        return None;
    }
    point_in_body(o, p, ar.tol).map(|i| if i { State::In } else { State::Out })
}

/// The faces around a piece.
pub(super) struct Around<'a> {
    piece: &'a Piece,
    tangent: Vec3,
    /// Outward normal and direction into the face, for each fin.
    pub dirs: SmallVec<[(Vec3, Vec3); 4]>,
}

impl<'a> Around<'a> {
    pub fn new(ar: &Arrangement, piece: &'a Piece) -> Around<'a> {
        let (m, d) = piece.geom.curve.d1(piece.geom.mid_param());
        let t = d.unit();
        let dirs = piece
            .fins
            .iter()
            .map(|f| {
                let n = ar.faces[f.face as usize].face.normal(m);
                (n, n.cross(if f.fwd { t } else { -t }))
            })
            .collect();
        Around { piece, tangent: t, dirs }
    }

    /// Where fin `i` starts out relative to the body with the fins `others`.
    pub fn state(&self, ar: &Arrangement, i: usize, others: &[usize]) -> Option<State> {
        let fin = self.piece.fins[i];
        let into = self.dirs[i].1;
        for &o in others {
            let other = self.piece.fins[o];
            let (a, b) = if ar.faces[fin.face as usize].side == 0 {
                (fin.face, other.face)
            } else {
                (other.face, fin.face)
            };
            if let Some(&same) = ar.same.get(&pair_key(a, b))
                && into.dot(self.dirs[o].1) > 0.0
            {
                return Some(if same { State::Same } else { State::Opposite });
            }
        }
        // Angle from each other fin, counter-clockwise around the piece, and
        // whether the other body fills the sector that starts there.
        let mut first: Option<(f64, usize, bool)> = None;
        let mut last: Option<(f64, usize, bool)> = None;
        for &o in others {
            let (n, d) = self.dirs[o];
            let e = self.tangent.cross(d);
            let fills = e.dot(n) < 0.0;
            let (sin, cos) = (into.dot(e), into.dot(d));
            let mut a = crate::math::atan2(sin, cos);
            if a < 0.0 {
                a += TAU;
            }
            if sin.abs() < SAME && cos > 0.0 && sin.abs() < self.doubt(ar, fin, self.piece.fins[o]) {
                // Nearly the same direction: see which way the faces part.
                a = if self.ahead(ar, o, i)? { 0.0 } else { TAU };
            }
            // Two faces of the other body can leave in one direction too, where
            // that body touches itself.
            let nearer = |x: Option<(f64, usize, bool)>, y: (f64, usize)| match x {
                Some(x) if (x.0 - y.0).abs() < SAME => self.ahead(ar, x.1, y.1),
                Some(x) => Some(y.0 < x.0),
                None => Some(true),
            };
            if nearer(first, (a, o))? {
                first = Some((a, o, fills));
            }
            if last.is_none() || !nearer(last, (a, o))? {
                last = Some((a, o, fills));
            }
        }
        let (before, after) = (first?.2, !last?.2);
        (before == after).then_some(if before { State::In } else { State::Out })
    }

    /// The sine between two faces at the piece below which it may have the wrong
    /// sign. The piece can be off the surfaces by a gap. Then the faces meet the
    /// gap over the sine away from it, and turn by that times the curvature on the
    /// way. Planes do not turn, so there the sign always tells the order beyond that
    /// place. Between the piece and that place the order is the other one.
    fn doubt(&self, ar: &Arrangement, fin: PFin, other: PFin) -> f64 {
        let m = self.piece.geom.curve.eval(self.piece.geom.mid_param());
        let (mut gap, mut bend) = (0.0f64, 0.0f64);
        for f in [fin, other] {
            let s = &ar.faces[f.face as usize].face.surface;
            if s.free().is_some() {
                return 1.0;
            }
            gap = gap.max(s.dist(m).abs());
            bend = bend.max(s.max_curvature(m));
        }
        if bend == 0.0 { 1.0 } else { (32.0 * gap * bend).sqrt().max(1e-6) }
    }

    /// Whether fin `j` is counter-clockwise from fin `i`, for two faces that
    /// leave the piece in the same direction.
    fn ahead(&self, ar: &Arrangement, i: usize, j: usize) -> Option<bool> {
        let [f, g] = [i, j].map(|k| self.piece.fins[k].face);
        let at = |f: u32, k: usize| (ar.faces[f as usize].face, self.dirs[k].1);
        let reach = ar.meet_again(self.piece, self.dirs[i].1, f, g);
        ahead(self.piece, at(f, i), at(g, j), reach, ar.tol)
    }
}

/// Directions around a piece that differ by less count as the same.
pub const SAME: f64 = 1e-3;

/// Whether `y` is counter-clockwise from `x`, for two faces that leave a piece
/// in the same direction, each given with that direction. The faces curve
/// apart further out, but not farther than `reach`, where they cross.
pub fn ahead(
    piece: &Piece,
    x: (&Face, Vec3),
    y: (&Face, Vec3),
    reach: f64,
    tol: f64,
) -> Option<bool> {
    let (m, d) = piece.geom.curve.d1(piece.geom.mid_param());
    let (t, len) = (d.unit(), piece.geom.length_hint());
    let gap = |s: f64| {
        let at = |x: (&Face, Vec3)| x.0.surface.closest(m + x.1 * s) - m;
        t.dot(at(x).cross(at(y))) / s
    };
    let steps = [1e-3, 3e-3, 0.01, 0.03, 0.1, 0.3].iter().map(|k| k * len);
    let far = steps.take_while(|&s| s < reach).map(gap).find(|g| g.abs() > 5.0 * tol + piece.room);
    // In a strip between two places where the faces meet they may be closer than the
    // tolerance all over. Any answer will do there that is the same from both sides.
    let near = || Some(gap(0.5 * reach)).filter(|g| g.abs() > 1e-14 * (1.0 + m.norm()));
    far.or_else(|| if reach.is_finite() { near() } else { None }).map(|g| g > 0.0)
}
