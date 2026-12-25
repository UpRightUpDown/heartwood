//! Follows an edit from the old surfaces to the new ones, past every point
//! where an edge or a face disappears.
//!
//! Most edits have no such point, and then the end is all that is looked at,
//! together with the edges that can be gone for a while before it. Otherwise the
//! edges that cannot be placed are followed back to where they stop being sound.
//! The first such place is dealt with, with everything that happens there at
//! once, and the rest is placed again.

use super::area::{Loop, share};
use super::heal::Wound;
use super::solve::{FIT, Flaw, NEAR, SHORT, SLANT};
use super::verify::{band, one_region};
use super::web::{IdSet, NONE, Patch, Sides, Web};
use super::{DirectError, Result};
use crate::geom::{Curve, Surface};
use crate::intersect::curve_surface;
use crate::math::poly::Zeros;
use crate::math::{Aabb, Point};
use crate::topo::EdgeGeom;
use smallvec::SmallVec;
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::Arc;

/// An edit with more separate events than this, and one more for each face, is
/// given up. Every hole of a plate can close at a time of its own.
const ROUNDS: usize = 200;
/// How far to go on after an event, as a part of what is left of the edit.
const AHEAD: f64 = 0.01;

/// A place between two others that are closer than this is known well.
const NARROW: f64 = 1e-12;

/// A loop of one edge, and whether the face is to the left of it.
type Ring = Vec<(Arc<EdgeGeom>, bool)>;

/// The outline of a face, all loops together.
struct Outline {
    /// Twice the area that it goes around, as far as that points outwards.
    side: f64,
    /// The same without regard to where it points.
    around: f64,
    len: f64,
    /// The diagonal of its box. One loop is at least twice as long.
    size: f64,
}

/// A face that shrank to nothing on the way, while surfaces turned.
///
/// The faces that were around it meet in new corners then, and these lie on one
/// side of its surface. When surfaces only shift, it stays that way. When they
/// turn, corners can come through to the other side before the end, where the face
/// ought to cut them off. That need not be where it went: the plane of a face of a
/// convex part can leave it at one corner and come back at another.
pub(super) struct Shrunk {
    face: u32,
    /// The faces around it, and all that hang on them by edges of the same kind.
    around: Sides,
    /// The sign of the distance of the new corners.
    side: f64,
    /// Corners of the same faces that lay on the other side all the time.
    other: Sides,
}

/// Faces with more sides than this are not searched for corners.
const MANY: usize = 64;
/// So many faces around one that shrank to nothing are watched at most. On a
/// larger part it could be missed that the face has a place again far away.
const PATCH: usize = 64;

/// Something that is not sound at the end of the edit.
#[derive(Clone, Copy)]
enum Trouble {
    Edge(u32, Flaw),
    /// A face between two rings, given by their half edges.
    Band(u32, [u32; 2]),
}

/// Where something was still sound, and where it was not any more.
#[derive(Clone, Copy)]
struct Entry {
    lo: f64,
    hi: f64,
    what: Trouble,
    /// The edge or the face has the same number until it changes, and then this
    /// entry is out of date.
    ticket: u32,
}

/// An entry that comes the sooner the smaller its number is.
struct By(f64, Entry);

impl Ord for By {
    fn cmp(&self, o: &By) -> Ordering {
        o.0.total_cmp(&self.0).then(o.1.ticket.cmp(&self.1.ticket))
    }
}
impl PartialOrd for By {
    fn partial_cmp(&self, o: &By) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl PartialEq for By {
    fn eq(&self, o: &By) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for By {}

/// Everything that fails somewhere on the way. An event only touches what is near
/// it, so the rest stays here from one event to the next.
#[derive(Default)]
struct Agenda {
    /// What fails at a place that is not known well, by the start of the range.
    rough: BinaryHeap<By>,
    /// What fails at a known place, by that place.
    sharp: BinaryHeap<By>,
    tickets: u32,
}

/// What fails first, and all that fails together with it.
struct Group {
    entries: Vec<Entry>,
    /// Everything is sound here.
    lo: f64,
    last: f64,
    /// Nothing else fails before this place.
    next: f64,
}

impl Agenda {
    fn add(&mut self, w: &mut Web, lo: f64, hi: f64, what: Trouble) {
        self.tickets += 1;
        let ticket = self.tickets;
        match what {
            Trouble::Edge(e, _) => w.edges[e as usize].ticket = ticket,
            Trouble::Band(f, _) => w.faces[f as usize].ticket = ticket,
        }
        self.put(Entry { lo, hi, what, ticket });
    }

    fn put(&mut self, x: Entry) {
        if x.hi - x.lo < NARROW {
            self.sharp.push(By(x.hi, x));
        } else {
            self.rough.push(By(x.lo, x));
        }
    }

    /// The entry on top of a heap, after those that are out of date are gone.
    fn top<'a>(heap: &'a mut BinaryHeap<By>, w: &Web) -> Option<&'a Entry> {
        while heap.peek().is_some_and(|x| !w.is_due(&x.1)) {
            heap.pop();
        }
        heap.peek().map(|x| &x.1)
    }

    /// Closes in on the first place where something fails and takes out all that
    /// fails up to `slack` later. Of the rest it is enough to know that it comes
    /// clearly later.
    fn first(&mut self, w: &Web, slack: f64) -> Option<Group> {
        let mut first: f64 = 1.0;
        loop {
            first = Self::top(&mut self.sharp, w).map_or(first, |x| first.min(x.hi));
            let Some(&(mut x)) = Self::top(&mut self.rough, w) else { break };
            first = first.min(x.hi);
            let last = first + slack;
            if x.lo > last + 2.0 * AHEAD * (1.0 - last).max(0.0) {
                break;
            }
            self.rough.pop();
            let m = 0.5 * (x.lo + x.hi);
            if w.is_sound(&x, m) {
                x.lo = m;
            } else {
                x.hi = m;
            }
            self.put(x);
        }
        let first = Self::top(&mut self.sharp, w)?.hi;
        let mut out = Group { entries: Vec::new(), lo: 1.0, last: first, next: 1.0 };
        while let Some(&x) = Self::top(&mut self.sharp, w) {
            if x.hi > first + slack {
                out.next = x.hi;
                break;
            }
            self.sharp.pop();
            (out.lo, out.last) = (out.lo.min(x.lo), x.hi);
            out.entries.push(x);
        }
        if let Some(x) = Self::top(&mut self.rough, w) {
            out.next = out.next.min(x.lo);
        }
        Some(out)
    }
}

impl Web<'_> {
    /// Places everything at the end of the edit.
    pub fn settle(&mut self) -> Result<()> {
        // A ball or a ring without edges is the one kind of face that can shrink
        // away without anyone noticing.
        for f in 0..self.faces.len() {
            if self.faces[f].old.loops.is_empty() && self.surf(f as u32, 1.0).is_none() {
                self.end_face(f as u32);
            }
        }
        // Edges that vanish together stop being sound at slightly different
        // places, because they are given up a little before the end.
        let near = |f: &Patch| match f.old.fins().next() {
            Some(x) => self.body.edge(x.edge).geom.mid(),
            None => f.old.surface.frame().o,
        };
        let reach = self.faces.iter().map(|f| f.change.reach(near(f), 1.0));
        let reach = reach.fold(0.0, f64::max);
        self.reach = reach;
        let slack = (4.0 * SHORT / reach.max(1e-3)).max(1e-9);
        self.turns = self.faces.iter().any(|f| f.change.turns() > 0.0);
        let mut agenda = Agenda::default();
        let mut now = 0.0;
        for _ in 0..ROUNDS + self.faces.len() {
            for (e, flaw, s) in self.solve(now) {
                agenda.add(self, now, s, Trouble::Edge(e, flaw));
            }
            for (f, rings) in self.folded() {
                agenda.add(self, now, 1.0, Trouble::Band(f, rings));
            }
            let Some(Group { entries, lo, last, next }) = agenda.first(self, slack) else {
                let empty = |f: &u32| self.faces[*f as usize].live && self.surf(*f, 1.0).is_none();
                if let Some(f) = (0..self.faces.len() as u32).find(empty) {
                    return Err(DirectError::Torn(self.faces[f as usize].id));
                }
                self.stays_gone()?;
                return self.stays_on_side();
            };
            let s = if last >= 1.0 - slack {
                1.0
            } else {
                last + (AHEAD * (1.0 - last)).min(0.5 * (next - last))
            };
            let mut edges = Vec::new();
            let mut faces = Vec::new();
            for x in &entries {
                match x.what {
                    Trouble::Edge(e, flaw) => edges.push((e, flaw)),
                    Trouble::Band(f, _) => faces.push(f),
                }
            }
            edges.sort_unstable_by_key(|x| x.0);
            faces.sort_unstable();
            now = self.event_near(&edges, &faces, lo.max(now), last, s)?;
            // What the event left as it was has to wait for the next one.
            entries.into_iter().filter(|x| self.is_due(x)).for_each(|x| agenda.put(x));
        }
        Err(DirectError::TooManySteps)
    }

    /// Whether an entry is about something that is still there as it was.
    fn is_due(&self, x: &Entry) -> bool {
        match x.what {
            Trouble::Edge(e, _) => {
                self.edges[e as usize].live && self.edges[e as usize].ticket == x.ticket
            }
            Trouble::Band(f, rings) => {
                let p = &self.faces[f as usize];
                p.live
                    && p.ticket == x.ticket
                    && rings.iter().all(|&h| self.is_live(h) && self.is_placed(h / 2))
            }
        }
    }

    fn is_sound(&self, x: &Entry, s: f64) -> bool {
        match x.what {
            Trouble::Edge(e, _) => self.whole_edge_at(e, s).is_ok(),
            Trouble::Band(f, [h, k]) => !self.is_folded(f, h, k, s),
        }
    }

    /// Deals with everything that disappears between `lo` and `last`, and goes
    /// on to `s`. Where two edges cross, the wrong way to go on can fit when the
    /// right one does not, because it needs one more event before `s`. Then a
    /// shorter step is tried. Returns the place that was reached.
    fn event_near(
        &mut self,
        bad: &[(u32, Flaw)],
        folded: &[u32],
        lo: f64,
        last: f64,
        s: f64,
    ) -> Result<f64> {
        if !bad.iter().any(|b| self.crosses_over(b.0)) {
            return self.event(bad, folded, lo, s).map(|_| s);
        }
        let mut why = None;
        for s in [s, last + 0.03 * (s - last), last + 0.001 * (s - last)] {
            self.begin();
            match self.event(bad, folded, lo, s) {
                Ok(()) => {
                    self.keep();
                    return Ok(s);
                }
                Err(e) => {
                    self.undo();
                    why = why.or(Some(e));
                }
            }
        }
        Err(why.expect("three tries"))
    }

    /// Whether an edge without length is the place where two edges cross.
    fn crosses_over(&mut self, e: u32) -> bool {
        let link = &self.edges[e as usize];
        if link.sign.abs() != 1 || link.v.contains(&NONE) {
            return false;
        }
        let [a, b] = [2 * e, 2 * e + 1].map(|h| {
            self.open_corner(h);
            let star = self.star_from(h);
            match star[..] {
                [_, k, m] => [k, m].map(|k| self.edges[(k / 2) as usize].sign),
                _ => [0, 0],
            }
        });
        super::heal::is_saddle([a[0], a[1], b[0], b[1]])
    }

    /// Makes sure that no edge went through the third face of its corners. An
    /// edge that was on one side of that face, and now has parts on the other,
    /// met it in its middle on the way. This goes by unseen, because only corners
    /// are followed, and what the face should have cut off may still be there.
    fn stays_on_side(&self) -> Result<()> {
        // Whether an edge has parts on the inner and on the outer side.
        let sides = |g: &EdgeGeom, f: &Surface, sense: bool| {
            let Zeros::At(zeros) = curve_surface(&g.curve, g.t0, g.t1, f, SHORT) else {
                return [false; 2];
            };
            // Without a zero the start is as good as any other place.
            let start = f.dist(g.start());
            let start = if start.abs() > SHORT { start.signum() as i8 } else { 0 };
            let mut out = [false; 2];
            for side in zeros.iter().flat_map(|z| [z.before, z.after]).chain([start]) {
                if side != 0 {
                    out[((side > 0) == sense) as usize] = true;
                }
            }
            out
        };
        for (e, link) in self.edges.iter().enumerate() {
            let Some(g) = link.geom.as_ref().filter(|_| link.live && link.v[0] != NONE) else {
                continue;
            };
            if link.id.is_none() || link.sign.abs() != 1 {
                continue;
            }
            let old = self.body.edge(link.id);
            for (v, h) in link.v.into_iter().zip([2 * e as u32 + 1, 2 * e as u32]) {
                let Some([k, m]) = self.others(v, h) else { continue };
                let f = self.root(self.left(k));
                let p = &self.faces[f as usize];
                let Some(surf) = self.surf(f, 1.0) else { continue };
                if matches!((&g.curve, &*surf), (Curve::Line { .. }, Surface::Plane(_))) {
                    continue;
                }
                let is = sides(g, &surf, p.sense);
                let was = sides(&old.geom, &p.old.surface, p.old.sense);
                let both = is == [true, true];
                let passed = match [k, m].map(|k| self.edges[(k / 2) as usize].sign * link.sign) {
                    // Three convex edges meet inside of all three surfaces, and
                    // three concave ones outside.
                    [1, 1] => both && !was[(link.sign == 1) as usize],
                    // An edge that lost a corner on the way can have changed
                    // sides there.
                    [1, -1] | [-1, 1] => (both || !link.fresh) && (0..2).any(|i| is[i] && !was[i]),
                    // The edge comes out from under a part that ends there, and
                    // may well go around it.
                    _ => false,
                };
                if passed {
                    let side = self.root(self.left(h));
                    return Err(DirectError::Collision(p.id, self.faces[side as usize].id));
                }
            }
        }
        Ok(())
    }

    /// Faces between two rings that have passed each other at the end, with these
    /// rings. Only looks at faces that changed since the last time.
    fn folded(&mut self) -> Vec<(u32, [u32; 2])> {
        let mut all = std::mem::take(&mut self.changed);
        all.retain(|&f| (f as usize) < self.faces.len());
        let mut out = Vec::new();
        for f in self.roots(&all) {
            let old = self.faces[f as usize].old;
            if old.loops.len() == 2 && old.loops.iter().all(|l| l.len() == 1) {
                self.load_loops(f);
            }
            self.faces[f as usize].ticket = 0;
            let sides = self.few_sides(f, 2);
            let Some(&[h, k]) = sides.as_deref() else { continue };
            let edges = [h / 2, k / 2];
            if self.next(h) == h
                && self.next(k) == k
                && !self.has_more(f)
                && edges.iter().any(|&e| self.edges[e as usize].dirty)
                && edges.iter().all(|&e| self.is_placed(e))
                && self.is_folded(f, h, k, 1.0)
            {
                out.push((f, [h, k]));
            }
        }
        out
    }

    /// Whether two half edges are one ring that was found twice. Two outlines that touch can
    /// become one, and when an event made two rings of them, both find that one. The band
    /// between them never had a width that it could lose. Rings where a band meets two
    /// different surfaces are two, however close they are. `beyond` holds the faces on the
    /// other sides of the rings.
    fn is_one_ring(&self, h: u32, k: u32, beyond: [u32; 2]) -> bool {
        let born = self.since(h / 2).max(self.since(k / 2));
        let (Some(a), Some(b)) = (self.geom_at(h / 2, born), self.geom_at(k / 2, born)) else {
            return false;
        };
        let [g, q] = beyond;
        super::heal::close_by(&a, &b) && self.stacked(g, q, &a.bbox, born, crate::TOL).is_some()
    }

    /// Whether the two rings around a band are the wrong way round.
    fn is_folded(&self, f: u32, h: u32, k: u32, s: f64) -> bool {
        let Some(surf) = self.surf(f, s) else { return true };
        let [Some(g), Some(q)] = [h, k].map(|h| self.geom_at(h / 2, s)) else { return true };
        let sense = self.faces[f as usize].sense;
        if let Some(gap) = band(&surf, sense, (&g, h & 1 == 1), (&q, k & 1 == 1)) {
            return gap < SHORT;
        }
        // Two rings that met have become one, and both edges find that one.
        if super::heal::close_by(&g, &q) {
            return true;
        }
        if matches!(&*surf, Surface::Torus { .. }) {
            return false;
        }
        !one_region(&surf, sense, &[vec![(g, h & 1 == 1)], vec![(q, k & 1 == 1)]])
    }

    /// A face beside the edges in `bad` whose rings are the wrong way round just before `lo`.
    ///
    /// [`Web::folded`] compares two rings at the end. When one of them has no place there, it
    /// can still have passed another one before it went. A floor that goes up through the
    /// rim of a round pocket does that when it goes on past the end of the wall.
    fn folded_before(&mut self, bad: &[(u32, Flaw)], folded: &[u32], lo: f64) -> Option<u32> {
        /// A face with more rings than this is not looked at, which keeps an edit of a wall
        /// with many holes fast.
        const MOST: usize = 8;
        let beside: Vec<u32> =
            bad.iter().flat_map(|b| [self.left(2 * b.0), self.left(2 * b.0 + 1)]).collect();
        self.roots(&beside).into_iter().find(|&f| {
            // The rings of a tube that gets infinitely thin come together with it.
            if folded.contains(&f) || self.shrinks_away(f, lo) {
                return false;
            }
            let old = self.faces[f as usize].old;
            if (2..=MOST).contains(&old.loops.len()) && old.loops.iter().all(|l| l.len() == 1) {
                self.load_loops(f);
            }
            let Some(hs) = self.few_sides(f, MOST) else { return false };
            if hs.len() < 2 || self.has_more(f) || hs.iter().any(|&h| self.next(h) != h) {
                return false;
            }
            let Some((s, rings)) = self.clear_rings(&hs, lo) else { return false };
            let Some(surf) = self.surf(f, s) else { return false };
            match hs[..] {
                // Rings that come together leave a band without width, and that can close.
                [_, _] if super::heal::close_by(&rings[0][0].0, &rings[1][0].0) => false,
                [h, k] if self.is_folded(f, h, k, s) => true,
                [_, _] if !matches!(&*surf, Surface::Torus { .. }) => false,
                _ => !one_region(&surf, self.faces[f as usize].sense, &rings),
            }
        })
    }

    /// The rings around a face at the last moment before `lo` when none of them is tiny, with
    /// that moment. Of a ring that is about to become a point, nobody can tell on which side
    /// of another ring it is.
    fn clear_rings(&self, hs: &[u32], lo: f64) -> Option<(f64, Vec<Ring>)> {
        /// A ring shorter than this part of the longest one is tiny. Lengths go like the root
        /// of what is left of the way, so this is about a ten thousandth of the way back.
        const TINY: f64 = 0.01;
        let born = hs.iter().map(|h| self.since(h / 2)).fold(0.0, f64::max);
        let mut back = 0.0;
        loop {
            let s = (lo - back).max(born);
            let ring = |h: &u32| Some(vec![(self.geom_at(h / 2, s)?, h & 1 == 1)]);
            if let Some(rings) = hs.iter().map(ring).collect::<Option<Vec<_>>>() {
                let sizes = rings.iter().map(|r| r[0].0.length_hint());
                let (least, most) =
                    sizes.fold((f64::MAX, 0.0), |(a, b), x| (f64::min(a, x), f64::max(b, x)));
                if least > TINY * most {
                    return Some((s, rings));
                }
            }
            if s == born {
                return None;
            }
            back = f64::max(4.0 * back, 1e-9 * (lo - born));
        }
    }

    /// Deals with everything that disappears between `lo` and `s`.
    fn event(&mut self, bad: &[(u32, Flaw)], folded: &[u32], lo: f64, s: f64) -> Result<()> {
        // No way to heal a wound makes two edges of one.
        if let Some(&(e, flaw)) = bad.iter().find(|x| x.1 == Flaw::Split) {
            return Err(self.refusal(e, flaw));
        }
        if let Some(f) = self.folded_before(bad, folded, lo) {
            return Err(DirectError::Torn(self.faces[f as usize].id));
        }
        let gone = self.gone;
        // What was seen before an earlier event is out of date.
        self.event += 1;
        let mut w = Wound::default();
        w.faces.extend(folded);
        let mut faces: Vec<u32> = folded.to_vec();
        for &(e, _) in bad {
            faces.extend([self.left(2 * e), self.left(2 * e + 1)]);
        }
        // A face with many more sides than there are edges in this event does not
        // close in it.
        let most = 8 + 4 * bad.len();
        let few = |f: u32| self.few_sides(f, most).map(|hs| (f, hs));
        let sides: Vec<(u32, Sides)> = self.roots(&faces).into_iter().filter_map(few).collect();
        let mut before: Vec<(u32, Sides, i8)> = Vec::new();
        for (f, hs) in sides.iter().take(if self.turns { sides.len() } else { 0 }) {
            hs.iter().for_each(|h| self.load_half(h ^ 1));
            let sign = hs.first().map_or(0, |h| self.edges[(h / 2) as usize].sign);
            let same = hs.iter().all(|h| self.edges[(h / 2) as usize].sign == sign);
            let around = hs.iter().map(|h| self.left(h ^ 1)).collect();
            before.push((*f, around, if same { sign } else { 0 }));
        }
        let corners = self.verts.len() as u32;
        let mut look: Vec<u32> = bad.iter().map(|b| b.0).collect();
        look.extend(sides.iter().flat_map(|x| &x.1).map(|h| h / 2));
        // On a face with many sides only those close by can come loose.
        for h in bad.iter().flat_map(|b| [2 * b.0, 2 * b.0 + 1]) {
            let (mut on, mut back) = (h, h);
            for _ in 0..4 {
                (on, back) = (self.next(on), self.prev(back));
                look.extend([on / 2, back / 2]);
            }
        }
        look.sort_unstable();
        look.dedup();
        for e in look {
            // Right after an edge was placed it is where it was. Two edges between the same
            // two corners that have come together there would both be found as one of them.
            let link = &self.edges[e as usize];
            let g = if (lo - link.born) * self.reach < crate::TOL {
                Some(link.base.clone())
            } else {
                self.geom_at(e, lo)
            };
            self.edges[e as usize].seen = (self.event, g);
        }
        // Edges that have no length left.
        let mut zero: Vec<u32> = Vec::new();
        for &(e, flaw) in bad {
            let link = &self.edges[e as usize];
            let Some(g) = self.seen(e) else {
                // At `lo` it is about to become too short, and by rounding it can
                // be so already.
                if flaw == Flaw::Short
                    && let [Some(p), Some(q)] = link.v.map(|v| self.end_at(v, lo))
                    && p.dist(q) < NEAR
                {
                    zero.push(e);
                }
                continue;
            };
            let len = g.length_hint();
            let short = |len| len < NEAR || len < self.blur(e, g, lo);
            if len < 0.1 * link.base.length_hint() && short(len) {
                zero.push(e);
            }
        }
        let is_zero = |h: u32| zero.binary_search(&(h / 2)).is_ok();
        let bands: IdSet = folded.iter().copied().collect();
        // Bands and strips that have no width left.
        let mut risers: Vec<u32> = Vec::new();
        // Balls and rings that lost their outline, and the faces beyond it.
        let mut closed: Vec<(u32, SmallVec<[u32; 4]>)> = Vec::new();
        for (f, hs) in &sides {
            let long: SmallVec<[u32; 4]> = hs.iter().copied().filter(|&h| !is_zero(h)).collect();
            if self.has_more(*f) {
                continue;
            }
            let ends_at_point = long.is_empty() && !hs.is_empty();
            if ends_at_point && Self::closes(&self.faces[*f as usize].old.surface) {
                let torn = DirectError::Torn(self.faces[*f as usize].id);
                let small = || self.runs_out(*f, hs, lo).or_else(|| self.is_small(*f, hs, lo));
                if !self.shrinks_away(*f, s) && !small().ok_or(torn)? {
                    self.faces[*f as usize].whole = true;
                    closed.push((*f, hs.iter().map(|&h| self.left(h ^ 1)).collect()));
                }
            }
            if let [h, k] = long[..]
                && h != k ^ 1
                && let [Some(a), Some(b)] = [h, k].map(|h| self.seen(h / 2).cloned())
                && super::heal::close_by(&a, &b)
            {
                // The faces beyond the rings are only there after this.
                self.open_face(*f);
                let (g, q) = (self.left(h ^ 1), self.left(k ^ 1));
                if bands.contains(f) && self.is_one_ring(h, k, [g, q]) {
                    return Err(DirectError::Torn(self.faces[*f as usize].id));
                }
                let same = |s: f64, tol: f64| self.stacked(g, q, &a.bbox, s, tol) == Some(true);
                if g != q && self.surf(*f, s).is_some() && same(lo, NEAR) && !same(s, crate::TOL) {
                    risers.push(*f);
                }
            } else if bands.contains(f) {
                return Err(DirectError::Torn(self.faces[*f as usize].id));
            }
        }
        // Balls and rings that still have an area. When their edges come together at one place,
        // or one of them is gone before the others, the rest can look like a strip without
        // any width.
        let whole: Vec<u32> = sides
            .iter()
            .filter(|(f, hs)| {
                Self::closes(&self.faces[*f as usize].old.surface)
                    && !self.shrinks_away(*f, s)
                    && (self.has_more(*f) || self.runs_out(*f, hs, lo) == Some(false))
            })
            .map(|x| x.0)
            .collect();
        let kept = self.turn_over(&mut w, &risers, &zero, lo, s);
        for &e in zero.iter().filter(|e| !kept.contains(e)) {
            if self.edges[e as usize].live {
                self.contract(&mut w, e, lo);
            }
        }
        for &(e, _) in bad {
            if !self.edges[e as usize].live || zero.binary_search(&e).is_ok() {
                continue;
            }
            let [f, g] = [2 * e, 2 * e + 1].map(|h| self.left(h));
            w.faces.extend([f, g]);
            if s == 1.0 && f != g && self.same_place(f, g, e, s) {
                w.inner.extend(self.merge_faces(f, g));
            }
            // Corners whose faces no longer meet in a point are split.
            for h in [2 * e, 2 * e + 1] {
                let v = self.start(h);
                if v != NONE
                    && self.verts[v as usize].live
                    && self.star(v).len() > 3
                    && self.vertex_at(v, s).is_none()
                {
                    self.cut(&mut w, h, lo);
                }
            }
        }
        self.tidy(&mut w, lo, s, &[])?;
        for f in whole {
            let p = &self.faces[f as usize];
            if !p.live && p.into == f {
                return Err(DirectError::Torn(p.id));
            }
        }
        // A pocket in a ball can close, and then the whole ball is left. But when
        // the ball sat on faces that are still there, it now floats beside them, or
        // is a bubble within them. The surfaces do not meet any more, so there is
        // no answer in which they are extended until they do.
        for (f, beyond) in closed {
            if beyond.iter().any(|&g| self.faces[self.root(g) as usize].live) {
                return Err(DirectError::Torn(self.faces[f as usize].id));
            }
            // Nothing else would notice that it shrinks away later on.
            if self.surf(f, 1.0).is_none() {
                self.end_face(f);
            }
        }
        self.changed.extend(&w.all);
        if w.stale.is_empty() && self.gone == gone {
            // Nothing came loose, so nothing will be better the next time.
            return Err(match bad.first() {
                Some(&(e, flaw)) => self.refusal(e, flaw),
                None => DirectError::Torn(self.faces[folded[0] as usize].id),
            });
        }
        // Corners that nobody took apart are where they were.
        self.settle_at(&mut w, s)?;
        let mut more = Vec::new();
        for (f, around, sign) in &before {
            let p = &self.faces[*f as usize];
            if !p.live && p.into == *f {
                more.push(self.shrunk(*f, around, *sign, corners, s)?);
            }
        }
        // Nothing can fail from here on, so an event that is tried again with a
        // shorter step leaves nothing behind.
        if !self.shrunk.is_empty() {
            self.pass_on(&before, corners, s);
        }
        self.shrunk.extend(more);
        Ok(())
    }

    /// The distance of all corners in which two of some faces meet from the
    /// surface of another one at `s`.
    fn corners_from(&self, f: u32, around: &[u32], s: f64) -> Vec<(u32, f64)> {
        let Some(surf) = self.surf(f, s) else { return Vec::new() };
        let around = self.roots(around);
        let mut seen = IdSet::default();
        let mut out = Vec::new();
        for &g in &around {
            for h in self.few_sides(g, MANY).unwrap_or_default() {
                let v = self.start(h);
                if v == NONE || !self.verts[v as usize].moved || !seen.insert(v) {
                    continue;
                }
                let star = self.star(v);
                let meet = around.iter().filter(|&&g| star.iter().any(|&h| self.left(h) == g));
                if meet.count() > 1
                    && let Some(p) = self.vertex_at(v, s)
                {
                    out.push((v, surf.dist(p)));
                }
            }
        }
        out
    }

    /// What to watch after a face shrank to nothing at `s`. Corners from number
    /// `new` on were made when it went. All of its edges were of the kind `sign`,
    /// or that is 0.
    fn shrunk(&mut self, f: u32, around: &[u32], sign: i8, new: u32, s: f64) -> Result<Shrunk> {
        let p = &self.faces[f as usize];
        let id = p.id;
        let side = if sign.abs() == 1 {
            // Behind convex edges the others meet inside of its surface.
            if (sign > 0) == p.sense { -1.0 } else { 1.0 }
        } else {
            self.side_of(f, around, new, s).ok_or(DirectError::Returns(id))?
        };
        let around = self.patch(around, sign);
        let all = self.corners_from(f, &around, s);
        let other = all.iter().filter(|x| x.0 < new && x.1 * side < 0.0).map(|x| x.0).collect();
        Ok(Shrunk { face: f, around, side, other })
    }

    /// The side of the surface of a face on which the corners from number `new` on
    /// lie. A face is given up a little before it is gone, so right at `s` they can
    /// still be on the wrong side by about [`SHORT`]. Further on they are clear of
    /// it, unless they stay on it.
    fn side_of(&self, f: u32, around: &[u32], new: u32, s: f64) -> Option<f64> {
        let far = |a: &f64, b: &f64| a.abs().total_cmp(&b.abs());
        [0.0, 0.001, 0.01, 0.1, 1.0].iter().find_map(|&x| {
            let near = self.corners_from(f, around, s + x * (1.0 - s));
            let most = near.iter().filter(|x| x.0 >= new).map(|x| x.1).max_by(far)?;
            (most.abs() > 10.0 * SHORT).then(|| most.signum())
        })
    }

    /// Some faces and those that can be reached from them across edges of the kind
    /// `sign`, with all of their corners in the web.
    fn patch(&mut self, around: &[u32], sign: i8) -> Sides {
        let mut out: Sides = self.roots(around).into_iter().collect();
        let mut seen: IdSet = out.iter().copied().collect();
        let mut i = 0;
        while i < out.len() && sign.abs() == 1 {
            let f = out[i];
            i += 1;
            if self.faces[f as usize].old.loops.iter().map(|l| l.len()).sum::<usize>() > MANY {
                continue;
            }
            self.look_into(f);
            for h in self.sides_of(f) {
                let g = self.left(h ^ 1);
                let link = &self.edges[(h / 2) as usize];
                if link.live && link.sign == sign && out.len() < PATCH && seen.insert(g) {
                    out.push(g);
                }
            }
        }
        out
    }

    /// Keeps what is known about faces that shrank to nothing right through an
    /// event at `s`. It dealt with the faces in `before`, which had these others
    /// around them, and made the corners from number `new` on.
    fn pass_on(&mut self, before: &[(u32, Sides, i8)], new: u32, s: f64) {
        let fresh = new..self.verts.len() as u32;
        let ends = fresh.filter(|&v| self.verts[v as usize].live).flat_map(|v| self.star(v));
        let touched: IdSet = ends.map(|h| self.left(h)).collect();
        let mut all = std::mem::take(&mut self.shrunk);
        for x in &mut all {
            // What was around a neighbour that is gone is close to it now.
            for (f, around, _) in before {
                if !self.faces[*f as usize].live && x.around.iter().any(|&g| self.root(g) == *f) {
                    x.around.extend(around.iter().copied().filter(|&g| g != x.face));
                }
            }
            x.around.sort_unstable();
            x.around.dedup();
            if !x.around.iter().any(|&g| touched.contains(&self.root(g))) {
                continue;
            }
            // A corner on the other side comes from one that was there before, or
            // the face has a place again.
            let was = x.other.iter().any(|&v| !self.verts[v as usize].live);
            if was {
                let late = self.corners_from(x.face, &x.around, s);
                let late = late.iter().filter(|c| c.0 >= new && c.1 * x.side < 0.0);
                x.other.extend(late.map(|c| c.0));
            }
        }
        self.shrunk = all;
    }

    /// Makes sure that no face that is gone has a place again at the end. It does
    /// not come back, and the body would lack a face without a word about it.
    fn stays_gone(&self) -> Result<()> {
        for x in &self.shrunk {
            let all = self.corners_from(x.face, &x.around, 1.0);
            if all.iter().any(|(v, d)| d * x.side < -SHORT && !x.other.contains(v)) {
                return Err(DirectError::Returns(self.faces[x.face as usize].id));
            }
        }
        Ok(())
    }

    /// How far the ends of an edge can be off along the edge. Where a surface
    /// touches the line of two others, a small distance from it is a long way
    /// along that line, and longer the flatter the surface is. The corners on
    /// both sides of that place are lost once the surface meets the line at a
    /// smaller sine than [`SLANT`], which is half their distance times the bend.
    ///
    /// A ring around the
    /// place where two surfaces touch is as long as this when they still overlap by
    /// about the tolerance, and is lost to the search for it soon after.
    fn blur(&self, e: u32, g: &EdgeGeom, s: f64) -> f64 {
        let mut most: f64 = 0.0;
        if self.edges[e as usize].v[0] == NONE
            && let [Some(a), Some(b)] = [2 * e, 2 * e + 1].map(|h| self.surf(self.left(h), s))
        {
            let p = g.mid();
            let (n, m) = (a.normal(p), b.normal(p));
            let way = if n.dot(m) > 0.0 { 1.0 } else { -1.0 };
            let x = n.any_perp();
            let bend = [x, n.cross(x)]
                .map(|d| (a.normal_curvature(p, d) - way * b.normal_curvature(p, d)).abs());
            let bend = bend[0].min(bend[1]);
            if n.cross(m).norm() < 0.02 && bend > 0.0 {
                return std::f64::consts::TAU * (2.0 * crate::TOL / bend).sqrt();
            }
        }
        for (h, t) in [(2 * e + 1, g.t0), (2 * e, g.t1)] {
            let v = self.start(h);
            if v == NONE {
                continue;
            }
            let (p, d) = g.curve.d1(t);
            let Some(d) = d.try_unit() else { continue };
            let [a, b, c] = self.star(v)[..] else { continue };
            let [Some(a), Some(b), Some(c)] = [a, b, c].map(|h| self.surf(self.left(h), s)) else {
                continue;
            };
            let turn = a.normal(p).cross(b.normal(p)).dot(c.normal(p));
            let bend = [&a, &b, &c].map(|x| x.normal_curvature(p, d).abs());
            let bend = bend.into_iter().fold(0.0, f64::max);
            if turn.abs() < 1e-3 && bend > 0.0 {
                most = most.max((8.0 * FIT / bend).sqrt()).max(4.0 * SLANT / bend);
            }
        }
        most
    }

    /// Where an end of an edge is at `s`, `None` for the ends of a ring as well.
    fn end_at(&self, v: u32, s: f64) -> Option<Point> {
        if v == NONE { None } else { self.vertex_at(v, s) }
    }

    /// Whether a face whose boundary shrinks to a point is the inside of it, and
    /// not all the rest of a closed surface. `None` when nobody can tell.
    ///
    /// Just before the end the outline is no larger than the error of its corners,
    /// and the side it goes around is a matter of rounding. It does not turn over on
    /// the way there, so the last place where it was large enough to be sure of has
    /// the same answer.
    ///
    /// Several outlines that shrink to points of their own cannot have the face
    /// inside of all of them.
    fn is_small(&self, f: u32, hs: &[u32], lo: f64) -> Option<bool> {
        let born = hs.iter().map(|h| self.since(h / 2)).fold(0.0, f64::max);
        let long: f64 = hs.iter().map(|h| self.edges[(h / 2) as usize].base.length_hint()).sum();
        let mut back = 1e-9 * (lo - born);
        loop {
            let s = (lo - back).max(born);
            if let Some(Outline { side, around, len, size }) = self.outline(f, hs, s)
                && (len > 1e-2 * long || s == born)
            {
                if size > len {
                    return Some(false);
                }
                if around > 100.0 * FIT * len && side.abs() > 0.3 * around {
                    return Some(side > 0.0);
                }
            }
            if s == born {
                return None;
            }
            back *= 4.0;
        }
    }

    /// Whether nothing is left of the whole ball, or of the tube of a ring, at `s`. A face is
    /// given up when its edges are shorter than [`NEAR`], and the radius is smaller still.
    fn shrinks_away(&self, f: u32, s: f64) -> bool {
        match self.surf(f, s).as_deref() {
            None => true,
            Some(Surface::Sphere { r, .. } | Surface::Torus { minor: r, .. }) => *r < NEAR,
            _ => false,
        }
    }

    /// Whether the area of a face on a ball or a ring goes to nothing at `lo`. `None` when
    /// nobody can tell.
    ///
    /// The boundary has the same area to its left when the face is nearly the whole surface,
    /// up to that surface. A little earlier the rest of it is large enough to see its sign.
    fn runs_out(&self, f: u32, hs: &[u32], lo: f64) -> Option<bool> {
        /// More than this is no rest. Areas go like the root of what is left of the way, and
        /// the first look is a billionth of the way back.
        const MUCH: f64 = 0.01;
        /// Less than this can be the error of the area.
        const LITTLE: f64 = 1e-4;
        let born = hs.iter().map(|h| self.since(h / 2)).fold(0.0, f64::max);
        let mut back = 1e-9 * (lo - born);
        loop {
            let s = (lo - back).max(born);
            if let Some(part) = self.share_at(f, hs, s) {
                if part.abs() > MUCH {
                    return (part < 0.0 || back < 1e-6 * (lo - born)).then_some(false);
                }
                if part.abs() > LITTLE {
                    return Some(part > 0.0);
                }
            }
            if s == born {
                return None;
            }
            back *= 4.0;
        }
    }

    /// The part of its ball or ring that a face covers at `s`, as in [`share`].
    fn share_at(&self, f: u32, hs: &[u32], s: f64) -> Option<f64> {
        let surf = self.surf(f, s)?;
        let mut left: Sides = hs.iter().copied().collect();
        let mut loops: Vec<Loop> = Vec::new();
        while let Some(&first) = left.first() {
            let mut l = Loop::new();
            let mut h = first;
            loop {
                let i = left.iter().position(|&x| x == h)?;
                left.remove(i);
                l.push((self.geom_at(h / 2, s)?, h & 1 == 1));
                h = self.next(h);
                if h == first {
                    break;
                }
            }
            loops.push(l);
        }
        share(&surf, self.faces[f as usize].sense, &loops)
    }

    fn outline(&self, f: u32, hs: &[u32], s: f64) -> Option<Outline> {
        let surf = self.surf(f, s)?;
        let mut around = crate::math::Vec3::ZERO;
        let mut len = 0.0;
        let mut region = Aabb::EMPTY;
        let mut first = None;
        for &h in hs {
            let g = self.geom_at(h / 2, s)?;
            let o = *first.get_or_insert(g.start());
            let mut p = g.start();
            for i in 1..=8 {
                let q = g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / 8.0);
                let c = (p - o).cross(q - o);
                around += if h & 1 == 1 { c } else { -c };
                len += p.dist(q);
                region.add(q);
                p = q;
            }
        }
        let side = around.dot(self.normal(f, &surf, first?));
        Some(Outline { side, around: around.norm(), len, size: region.diagonal() })
    }

    /// The side of a step that has gone from up to down has its outside on the
    /// other side. Returns the edges without length that stay because of this.
    fn turn_over(&mut self, w: &mut Wound, risers: &[u32], zero: &[u32], lo: f64, s: f64) -> IdSet {
        let mut kept = IdSet::default();
        if risers.is_empty() || s == 1.0 {
            return kept;
        }
        for (f, hs) in self.sides(risers) {
            self.faces[f as usize].sense ^= true;
            w.kept.push(f);
            for h in hs {
                let e = h / 2;
                let link = &mut self.edges[e as usize];
                if link.sign.abs() == 1 {
                    link.sign = -link.sign;
                }
                let stays = zero.binary_search(&e).is_ok() && kept.insert(e);
                if stays && link.sign.abs() == 1 {
                    link.sign = -link.sign;
                }
                link.fresh = true;
                link.born = s;
                self.renew(w, e);
            }
        }
        for &e in &w.stale {
            for v in self.edges[e as usize].v {
                if v != NONE {
                    self.verts[v as usize].turn = 0;
                    self.verts[v as usize].p = None;
                    if let Some(p) = self.vertex_at(v, lo) {
                        self.verts[v as usize].from = p;
                        self.verts[v as usize].born = lo;
                        self.follow_again(v);
                    }
                }
            }
        }
        for &e in &kept {
            let ends = self.edges[e as usize].v;
            let [Some(p), Some(q)] = ends.map(|v| self.vertex_at(v, s)) else { continue };
            if p.dist(q) > SHORT {
                self.edges[e as usize].base =
                    Arc::new(EdgeGeom::new(Curve::line(p, q), 0.0, p.dist(q)));
            }
        }
        kept
    }
}
