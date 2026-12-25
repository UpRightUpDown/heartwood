//! The part of a body that an edit touches, in a form that is easy to change.
//!
//! The web holds the changed faces and everything around their corners as half
//! edges. Half edge `2 e + 1` runs along edge `e` and `2 e` runs against it. The
//! face of a half edge lies to its left, so going from a half edge that leaves a
//! vertex to the other side of the one before it leads to the next edge around
//! the vertex, counter-clockwise seen from outside.

use super::change::Change;
use super::events::Shrunk;
use super::kept::{Changes, Kept};
use crate::geom::{Curve, Surface};
use crate::math::{Aabb, Point, Vec3};
use crate::topo::{Body, EdgeGeom, EdgeId, Face, FaceId, Fin, VertId};
use smallvec::SmallVec;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

pub(super) const NONE: u32 = u32::MAX;
/// Sign of an edge that nobody has looked at.
pub(super) const UNSEEN: i8 = i8::MIN;

#[derive(Default)]
pub(super) struct IdHasher(u64);
impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u32(b as u32);
        }
    }
    fn write_u32(&mut self, n: u32) {
        self.0 = (self.0.rotate_left(5) ^ n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 32;
    }
}
pub(super) type IdMap = HashMap<u32, u32, BuildHasherDefault<IdHasher>>;
pub(super) type IdSet = HashSet<u32, BuildHasherDefault<IdHasher>>;

/// With more loops than this, a face gets a table of where its edges are.
const FEW_LOOPS: usize = 8;

/// A face in the web.
#[derive(Clone)]
pub(super) struct Patch<'a> {
    pub id: FaceId,
    pub old: &'a Face,
    pub change: Change,
    pub sense: bool,
    pub live: bool,
    /// The face this one was merged into.
    pub into: u32,
    /// Whether all loops of the old face are in the web.
    pub full: bool,
    /// How many loops of the old face are in the web, when not all are.
    loaded: u32,
    /// One of the half edges that have the face to their left. The others follow
    /// in [`Half::beside`].
    side: u32,
    /// Its entry among what fails later on, 0 for none.
    pub ticket: u32,
    /// The surface closes by itself and lost all its loops.
    pub whole: bool,
    /// Faces merged into this one.
    pub also: SmallVec<[u32; 1]>,
    /// The surface at `s = 1`, `None` when nothing is left of it.
    surf: Option<Surface>,
}

impl Patch<'_> {
    /// Whether some loops of the old face are not in the web.
    pub fn has_more(&self) -> bool {
        !self.full && (self.loaded as usize) < self.old.loops.len()
    }

    /// Whether the outside of the face became its inside.
    pub fn turned(&self) -> bool {
        self.sense != self.old.sense
    }
}

/// An edge in the web.
#[derive(Clone)]
pub(super) struct Link {
    /// `NONE` for a new edge.
    pub id: EdgeId,
    pub v: [u32; 2],
    pub live: bool,
    /// Whether its geometry has to be worked out again.
    pub dirty: bool,
    /// `1` when the faces meet in a convex edge, `-1` in a concave one, and `0`
    /// when they pass smoothly into each other. `UNSEEN` until looked at.
    pub sign: i8,
    /// Where the edge starts from. For an edge that is not `fresh` this is its
    /// exact geometry in the old body.
    pub base: Arc<EdgeGeom>,
    pub fresh: bool,
    /// Since when it is there.
    pub born: f64,
    /// The end result, once it is known.
    pub geom: Option<Arc<EdgeGeom>>,
    /// Where it was just before an event, and which event that was.
    pub seen: (u32, Option<Arc<EdgeGeom>>),
    /// Its entry among what fails later on, 0 for none.
    pub ticket: u32,
    /// How long it was where it was looked at.
    pub known: Cell<Known>,
    /// Where a point of it went, for a ring.
    pub trail: Trail,
}

/// Where a point went after it was made.
#[derive(Clone)]
pub(super) struct Trail {
    /// Places it was followed to, in order.
    pub places: RefCell<Vec<(f64, Point)>>,
    /// The first place that is known where it is gone.
    pub lost: Cell<f64>,
}

impl Default for Trail {
    fn default() -> Trail {
        Trail { places: RefCell::default(), lost: Cell::new(f64::INFINITY) }
    }
}

/// Lengths of an arc that were measured already. Finding out whether an arc grew
/// past a whole turn takes many of them, and the search for the place where that
/// happens asks again and again.
#[derive(Clone, Copy, Default)]
pub(super) struct Known {
    /// The furthest place where the arc is known to be sound.
    pub good: Option<Length>,
    /// The first place where it is known to have gone around once too often.
    pub bad: Option<Length>,
}

#[derive(Clone, Copy)]
pub(super) struct Length {
    pub s: f64,
    pub len: f64,
    /// Length of the whole circle or ellipse, `None` for other curves.
    pub turn: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Half {
    pub face: u32,
    pub next: u32,
    pub prev: u32,
    /// Whether the edges around the vertex it leaves were gone through.
    pub seen: bool,
    /// The next and the last one of all that have the same face to their left, in
    /// no order. They go round in a ring.
    beside: [u32; 2],
}

const LOOSE: Half = Half { face: NONE, next: NONE, prev: NONE, seen: false, beside: [NONE; 2] };

/// A vertex in the web.
#[derive(Clone)]
pub(super) struct Knot {
    pub id: VertId,
    pub live: bool,
    pub moved: bool,
    /// Where it was at `born`, and where the search for its place starts.
    pub from: Point,
    pub born: f64,
    pub trail: Trail,
    /// A half edge that leaves it.
    pub leave: u32,
    /// Sign of the triple product of the three outward normals, going round
    /// counter-clockwise. Zero when it says nothing, `UNSEEN` at first.
    pub turn: i8,
    pub p: Option<Point>,
}

pub(super) struct Web<'a> {
    pub body: &'a Body,
    pub faces: Kept<Patch<'a>>,
    pub edges: Kept<Link>,
    pub half: Kept<Half>,
    pub verts: Kept<Knot>,
    face_ix: IdMap,
    edge_ix: IdMap,
    vert_ix: IdMap,
    /// For old faces with many loops, the loop of each of their half edges.
    loop_ix: HashMap<FaceId, IdMap, BuildHasherDefault<IdHasher>>,
    /// Edges and corners that `survey` has not seen yet.
    pub unseen: [Vec<u32>; 2],
    /// Edges to place at the end of the edit. Some may be placed already, or gone.
    pub open: Vec<u32>,
    /// Faces whose outline is not the one that `folded` saw, among others.
    pub changed: Vec<u32>,
    /// The number of the event at hand.
    pub event: u32,
    /// How many faces, edges and corners have gone.
    pub gone: u32,
    /// Whether some surface turns or opens on the way.
    pub turns: bool,
    /// Faces that shrank to nothing in an edit where surfaces turn.
    pub shrunk: Vec<Shrunk>,
    /// `gone` at the beginning of each open trial.
    trials: Vec<u32>,
}

/// What a trial changed in the web.
pub(super) struct Trial<'a> {
    faces: Changes<Patch<'a>>,
    edges: Changes<Link>,
    half: Changes<Half>,
    verts: Changes<Knot>,
    gone: u32,
}

pub(super) type Star = SmallVec<[u32; 6]>;
pub(super) type Sides = SmallVec<[u32; 4]>;

impl<'a> Web<'a> {
    pub fn new(body: &'a Body, changes: Vec<(FaceId, Change)>) -> Web<'a> {
        let mut w = Web {
            body,
            faces: Kept::with_capacity(changes.len() * 2 + 4),
            edges: Kept::with_capacity(0),
            half: Kept::with_capacity(0),
            verts: Kept::with_capacity(0),
            face_ix: IdMap::default(),
            edge_ix: IdMap::default(),
            vert_ix: IdMap::default(),
            loop_ix: HashMap::default(),
            unseen: Default::default(),
            open: Vec::new(),
            changed: Vec::new(),
            event: 1,
            gone: 0,
            turns: false,
            shrunk: Vec::new(),
            trials: Vec::new(),
        };
        for (id, c) in changes {
            let f = w.face(id);
            let p = &mut w.faces[f as usize];
            p.surf = c.surface(p.old, 1.0);
            p.change = c;
        }
        let n = w.faces.len() as u32;
        let fins: usize = w.faces.iter().flat_map(|f| &f.old.loops).map(|l| l.len()).sum();
        w.edges.reserve(fins);
        w.half.reserve(2 * fins);
        w.verts.reserve(fins);
        w.edge_ix.reserve(fins);
        w.vert_ix.reserve(fins);
        for f in 0..n {
            w.load_loops(f);
        }
        for e in 0..w.edges.len() as u32 {
            w.wake(e);
        }
        w
    }

    /// Begins a trial, which ends with `keep` or `undo`. Copies of the web would
    /// make every one of them cost as much as the web is large.
    pub fn begin(&mut self) {
        self.trials.push(self.gone);
        self.faces.begin();
        self.edges.begin();
        self.half.begin();
        self.verts.begin();
    }

    /// Ends a trial and leaves the web as it is.
    pub fn keep(&mut self) {
        self.trials.pop();
        self.faces.keep();
        self.edges.keep();
        self.half.keep();
        self.verts.keep();
    }

    /// Ends a trial and takes back what it did. The lists of things to do may keep
    /// some that are not there any more.
    pub fn undo(&mut self) -> Trial<'a> {
        let gone = std::mem::replace(&mut self.gone, self.trials.pop().expect("an open trial"));
        let (faces, edges) = (self.faces.undo(), self.edges.undo());
        let (half, verts) = (self.half.undo(), self.verts.undo());
        for p in &faces.more {
            self.face_ix.remove(&p.id.0);
        }
        for l in edges.more.iter().filter(|l| l.id.is_some()) {
            self.edge_ix.remove(&l.id.0);
        }
        for k in verts.more.iter().filter(|k| k.id.is_some()) {
            self.vert_ix.remove(&k.id.0);
        }
        Trial { faces, edges, half, verts, gone }
    }

    /// Does what a trial did that was taken back just before.
    pub fn redo(&mut self, t: Trial<'a>) {
        let n = self.faces.len() as u32;
        self.face_ix.extend(t.faces.more.iter().zip(n..).map(|(p, i)| (p.id.0, i)));
        let n = self.edges.len() as u32;
        let old = t.edges.more.iter().zip(n..).filter(|x| x.0.id.is_some());
        self.edge_ix.extend(old.map(|(l, i)| (l.id.0, i)));
        let n = self.verts.len() as u32;
        let old = t.verts.more.iter().zip(n..).filter(|x| x.0.id.is_some());
        self.vert_ix.extend(old.map(|(k, i)| (k.id.0, i)));
        self.faces.redo(t.faces);
        self.edges.redo(t.edges);
        self.half.redo(t.half);
        self.verts.redo(t.verts);
        self.gone = t.gone;
    }

    pub fn load_loops(&mut self, f: u32) {
        if self.faces[f as usize].full {
            return;
        }
        for l in 0..self.faces[f as usize].old.loops.len() as u32 {
            if !self.has_loaded(f, l) {
                self.read_loop(f, l);
            }
        }
        self.faces[f as usize].full = true;
    }

    /// Whether a loop of the old face is in the web.
    pub fn has_loaded(&self, f: u32, l: u32) -> bool {
        let p = &self.faces[f as usize];
        // Half edges keep their mark when their edge goes.
        p.full
            || p.old.loops[l as usize].first().is_some_and(|x| {
                let e = self.find_edge(x.edge);
                e.is_some_and(|e| self.half[(2 * e + x.fwd as u32) as usize].face != NONE)
            })
    }

    /// Brings a face into the web as if it had changed.
    pub fn open_face(&mut self, f: u32) {
        self.load_loops(f);
        for h in self.sides_of(f) {
            // An edge that was reached from its other end is known already, but
            // its corner on this side may not be.
            let known = self.edges[(h / 2) as usize].dirty
                && (self.start(h) == NONE || self.half[h as usize].seen);
            if !known {
                self.wake(h / 2);
            }
        }
        self.survey();
    }

    /// Brings everything around a vertex into the web. The half edge leaves it.
    pub fn open_corner(&mut self, h: u32) {
        if self.start(h) != NONE && !self.half[h as usize].seen {
            self.wake(h / 2);
            self.survey();
        }
    }

    pub fn is_live(&self, h: u32) -> bool {
        self.edges[(h / 2) as usize].live && self.half[h as usize].face != NONE
    }

    /// Marks an edge and everything that hangs on its ends.
    ///
    /// Two parts of a body can touch in one corner. Then the edges around it
    /// make two separate rounds, and each gets a corner of its own, because the
    /// edit can take them apart.
    fn wake(&mut self, e: u32) {
        self.touch(e);
        self.load_half(2 * e);
        self.load_half(2 * e + 1);
        for d in [1, 0] {
            // Half `2 e + d` ends in `v[d]`, so its twin leaves it.
            let v = self.edges[e as usize].v[d as usize];
            let first = 2 * e + 1 - d;
            if v == NONE || self.half[first as usize].seen {
                continue;
            }
            let knot = &self.verts[v as usize];
            let v = if knot.moved {
                let from = knot.from;
                self.add_vert(from, first, 0.0)
            } else {
                let knot = &mut self.verts[v as usize];
                knot.moved = true;
                knot.p = None;
                knot.leave = first;
                v
            };
            self.unseen[1].push(v);
            let mut h = first;
            loop {
                self.touch(h / 2);
                self.half[h as usize].seen = true;
                self.set_end(h ^ 1, v);
                h = self.half[h as usize].prev ^ 1;
                self.load_half(h);
                if h == first {
                    break;
                }
            }
        }
    }

    /// Marks an edge as one to look at and to place anew.
    fn touch(&mut self, e: u32) {
        if !std::mem::replace(&mut self.edges[e as usize].dirty, true) {
            self.unseen[0].push(e);
            self.open.push(e);
        }
    }

    pub fn face(&mut self, id: FaceId) -> u32 {
        if let Some(&f) = self.face_ix.get(&id.0) {
            return f;
        }
        let f = self.faces.len() as u32;
        let old = self.body.face(id);
        self.faces.push(Patch {
            id,
            old,
            change: Change::Still,
            sense: old.sense,
            live: true,
            into: f,
            full: false,
            loaded: 0,
            side: NONE,
            ticket: 0,
            whole: false,
            also: SmallVec::new(),
            surf: Some(old.surface.clone()),
        });
        self.face_ix.insert(id.0, f);
        f
    }

    pub fn find_face(&self, id: FaceId) -> Option<u32> {
        self.face_ix.get(&id.0).copied()
    }

    pub fn find_edge(&self, id: EdgeId) -> Option<u32> {
        self.edge_ix.get(&id.0).copied()
    }

    fn edge(&mut self, id: EdgeId) -> u32 {
        if let Some(&e) = self.edge_ix.get(&id.0) {
            return e;
        }
        let e = self.edges.len() as u32;
        let old = self.body.edge(id);
        let v = old.v.map(|v| if v.is_none() { NONE } else { self.vert(v) });
        self.edges.push(Link {
            id,
            v,
            live: true,
            dirty: false,
            sign: UNSEEN,
            base: old.geom.clone(),
            fresh: false,
            born: 0.0,
            geom: None,
            seen: (0, None),
            ticket: 0,
            known: Cell::default(),
            trail: Trail::default(),
        });
        self.half.push(LOOSE);
        self.half.push(LOOSE);
        self.edge_ix.insert(id.0, e);
        e
    }

    fn vert(&mut self, id: VertId) -> u32 {
        if let Some(&v) = self.vert_ix.get(&id.0) {
            return v;
        }
        let v = self.verts.len() as u32;
        let from = self.body.vertex(id).p;
        self.verts.push(Knot {
            id,
            live: true,
            moved: false,
            from,
            born: 0.0,
            trail: Trail::default(),
            leave: NONE,
            turn: UNSEEN,
            p: Some(from),
        });
        self.vert_ix.insert(id.0, v);
        v
    }

    fn read_loop(&mut self, f: u32, l: u32) {
        let fins = self.faces[f as usize].old.loops[l as usize].clone();
        let mut first = NONE;
        let mut last = NONE;
        for fin in fins.iter() {
            let h = 2 * self.edge(fin.edge) + fin.fwd as u32;
            self.enter(h, f);
            if last == NONE {
                first = h;
            } else {
                self.chain(last, h);
            }
            last = h;
        }
        if last != NONE {
            self.chain(last, first);
        }
    }

    /// Makes sure the loop with this half edge is in the web.
    pub fn load_half(&mut self, h: u32) {
        if self.half[h as usize].face != NONE {
            return;
        }
        let id = self.edges[(h / 2) as usize].id;
        let fwd = h & 1 == 1;
        let edge = self.body.edge(id);
        let u = edge.uses.iter().find(|u| u.fwd == fwd).expect("an edge has two uses");
        let f = self.face(u.face);
        let l = self.loop_of(u.face, Fin { edge: id, fwd });
        self.faces[f as usize].loaded += 1;
        self.read_loop(f, l);
    }

    /// The loop of an old face that a half edge is in.
    fn loop_of(&mut self, id: FaceId, fin: Fin) -> u32 {
        let loops = &self.body.face(id).loops;
        if loops.len() <= FEW_LOOPS {
            return loops.iter().position(|l| l.contains(&fin)).expect("a face has its fins")
                as u32;
        }
        let key = |x: &Fin| 2 * x.edge.0 + x.fwd as u32;
        let ix = self.loop_ix.entry(id).or_insert_with(|| {
            let all = loops.iter().zip(0..).flat_map(|(l, i)| l.iter().map(move |x| (x, i)));
            all.map(|(x, i)| (key(x), i)).collect()
        });
        ix[&key(&fin)]
    }

    /// Puts a face to the left of a half edge.
    pub fn enter(&mut self, h: u32, f: u32) {
        let f = self.root(f);
        self.half[h as usize].face = f;
        let first = self.faces[f as usize].side;
        if first == NONE {
            self.half[h as usize].beside = [h; 2];
            self.faces[f as usize].side = h;
            return;
        }
        let last = self.half[first as usize].beside[1];
        self.half[h as usize].beside = [first, last];
        self.half[last as usize].beside[0] = h;
        self.half[first as usize].beside[1] = h;
    }

    /// Takes a half edge out of the list of its face. It keeps its mark.
    pub fn leave(&mut self, h: u32) {
        let Half { face, beside: [next, last], .. } = self.half[h as usize];
        if face == NONE || next == NONE {
            return;
        }
        let f = self.root(face) as usize;
        if next != h {
            self.half[last as usize].beside[0] = next;
            self.half[next as usize].beside[1] = last;
        }
        if self.faces[f].side == h {
            self.faces[f].side = if next == h { NONE } else { next };
        }
        self.half[h as usize].beside = [NONE; 2];
    }

    /// The live half edges with a face to their left, in order, or `None` when
    /// there are more than `most`.
    pub fn few_sides(&self, f: u32, most: usize) -> Option<Sides> {
        let mut out = Sides::new();
        let first = self.faces[self.root(f) as usize].side;
        let mut h = first;
        while h != NONE {
            if out.len() == most {
                return None;
            }
            out.push(h);
            h = self.half[h as usize].beside[0];
            if h == first {
                break;
            }
        }
        out.sort_unstable();
        Some(out)
    }

    pub fn sides_of(&self, f: u32) -> Sides {
        self.few_sides(f, usize::MAX).expect("no limit")
    }

    /// Takes an edge out of the web.
    pub fn end_edge(&mut self, e: u32) {
        self.leave(2 * e);
        self.leave(2 * e + 1);
        self.edges[e as usize].live = false;
        self.gone += 1;
    }

    pub fn end_face(&mut self, f: u32) {
        self.faces[f as usize].live = false;
        self.gone += 1;
    }

    pub fn end_vert(&mut self, v: u32) {
        self.verts[v as usize].live = false;
        self.gone += 1;
    }

    /// Whether it is known where an edge is at the end of the edit.
    pub fn is_placed(&self, e: u32) -> bool {
        let link = &self.edges[e as usize];
        !link.dirty || link.geom.is_some()
    }

    /// Where an edge was just before the event at hand, if that was looked up.
    pub fn seen(&self, e: u32) -> Option<&Arc<EdgeGeom>> {
        let (event, g) = &self.edges[e as usize].seen;
        g.as_ref().filter(|_| *event == self.event)
    }

    /// Makes `b` follow `a`.
    #[inline]
    pub fn chain(&mut self, a: u32, b: u32) {
        self.half[a as usize].next = b;
        self.half[b as usize].prev = a;
    }

    /// The face to the left of a half edge.
    #[inline]
    pub fn left(&self, h: u32) -> u32 {
        self.root(self.half[h as usize].face)
    }
    pub fn root(&self, mut f: u32) -> u32 {
        while self.faces[f as usize].into != f {
            f = self.faces[f as usize].into;
        }
        f
    }
    /// The vertex a half edge runs to.
    #[inline]
    pub fn end(&self, h: u32) -> u32 {
        self.edges[(h / 2) as usize].v[(h & 1) as usize]
    }
    #[inline]
    pub fn start(&self, h: u32) -> u32 {
        self.end(h ^ 1)
    }
    pub fn set_end(&mut self, h: u32, v: u32) {
        self.edges[(h / 2) as usize].v[(h & 1) as usize] = v;
    }
    #[inline]
    pub fn next(&self, h: u32) -> u32 {
        self.half[h as usize].next
    }
    #[inline]
    pub fn prev(&self, h: u32) -> u32 {
        self.half[h as usize].prev
    }

    /// The half edges that leave a vertex, counter-clockwise.
    pub fn star(&self, v: u32) -> Star {
        self.star_from(self.verts[v as usize].leave)
    }
    /// Around a corner of three edges, the other two that leave it. They come
    /// after `h` in counter-clockwise order, and the face between them is the
    /// one that ends the edge of `h`.
    pub fn others(&self, v: u32, h: u32) -> Option<[u32; 2]> {
        let star = self.star(v);
        let i = star.iter().position(|&x| x == h).filter(|_| star.len() == 3)?;
        Some([star[(i + 1) % 3], star[(i + 2) % 3]])
    }
    pub fn star_from(&self, first: u32) -> Star {
        let mut out = Star::new();
        if first == NONE {
            return out;
        }
        let mut h = first;
        loop {
            out.push(h);
            h = self.prev(h) ^ 1;
            if h == first || out.len() > 10_000 {
                return out;
            }
        }
    }

    /// The surface of a face at `s`, `None` when nothing is left of it.
    #[inline]
    pub fn surf(&self, f: u32, s: f64) -> Option<Cow<'_, Surface>> {
        let p = &self.faces[f as usize];
        if s == 1.0 {
            p.surf.as_ref().map(Cow::Borrowed)
        } else if p.change.is_still() {
            Some(Cow::Borrowed(&p.old.surface))
        } else {
            p.change.surface(p.old, s).map(Cow::Owned)
        }
    }
    /// Outward normal of the surface of a face at `s`.
    #[inline]
    pub fn normal(&self, f: u32, surf: &Surface, p: Point) -> Vec3 {
        let n = surf.normal(p);
        if self.faces[f as usize].sense { n } else { -n }
    }

    /// Forgets how far a corner was followed.
    pub fn follow_again(&mut self, v: u32) {
        if v != NONE {
            self.verts[v as usize].trail = Trail::default();
        }
    }

    pub fn add_vert(&mut self, from: Point, leave: u32, born: f64) -> u32 {
        self.verts.push(Knot {
            id: VertId::NONE,
            live: true,
            moved: true,
            from,
            born,
            trail: Trail::default(),
            leave,
            turn: UNSEEN,
            p: None,
        })
    }

    /// Adds an edge without neighbours. `base` says where it is, roughly.
    pub fn add_edge(&mut self, base: Arc<EdgeGeom>, sign: i8, born: f64) -> u32 {
        // New edges only grow at corners that were gone around.
        for _ in 0..2 {
            self.half.push(Half { seen: true, ..LOOSE });
        }
        self.open.push(self.edges.len() as u32);
        self.edges.push(Link {
            id: EdgeId::NONE,
            v: [NONE; 2],
            live: true,
            dirty: true,
            sign,
            base,
            fresh: true,
            born,
            geom: None,
            seen: (0, None),
            ticket: 0,
            known: Cell::default(),
            trail: Trail::default(),
        })
    }

    /// Merges face `b` into face `a`, which lies on the same surface. Returns
    /// edges, among which are all that have the new face on both sides.
    pub fn merge_faces(&mut self, a: u32, b: u32) -> Vec<u32> {
        let (a, b) = (self.root(a), self.root(b));
        if a == b {
            return Vec::new();
        }
        let (a, b) =
            if self.faces[a as usize].id <= self.faces[b as usize].id { (a, b) } else { (b, a) };
        let between = self.join_sides(a, b);
        self.faces[b as usize].into = a;
        self.end_face(b);
        let more = std::mem::take(&mut self.faces[b as usize].also);
        self.faces[a as usize].also.push(b);
        self.faces[a as usize].also.extend(more);
        between
    }

    /// Puts the half edges of face `b` with those of face `a`, and returns the
    /// edges of the one that has fewer.
    fn join_sides(&mut self, a: u32, b: u32) -> Vec<u32> {
        let [x, y] = [a, b].map(|f| self.faces[f as usize].side);
        if x == NONE || y == NONE {
            self.faces[a as usize].side = if x == NONE { y } else { x };
            self.faces[b as usize].side = NONE;
            return Vec::new();
        }
        // Going around both at the same pace ends after the smaller one.
        let mut around = [Vec::new(), Vec::new()];
        let (mut h, mut k) = (x, y);
        let fewer = loop {
            around[0].push(h / 2);
            around[1].push(k / 2);
            (h, k) = (self.half[h as usize].beside[0], self.half[k as usize].beside[0]);
            if h == x || k == y {
                break (h != x) as usize;
            }
        };
        let [p, q] = [x, y].map(|h| self.half[h as usize].beside[1]);
        self.half[p as usize].beside[0] = y;
        self.half[y as usize].beside[1] = p;
        self.half[q as usize].beside[0] = x;
        self.half[x as usize].beside[1] = q;
        self.faces[b as usize].side = NONE;
        std::mem::take(&mut around[fewer])
    }

    /// The loops in the web by face, as chains of half edges, without those
    /// that are marked in `seen`.
    pub fn loops(&self, mut seen: Vec<bool>) -> Vec<SmallVec<[Vec<u32>; 1]>> {
        let mut out = vec![SmallVec::new(); self.faces.len()];
        for h in 0..self.half.len() as u32 {
            if seen[h as usize] || !self.is_live(h) {
                continue;
            }
            let mut chain = Vec::with_capacity(4);
            let mut k = h;
            while !std::mem::replace(&mut seen[k as usize], true) {
                chain.push(k);
                k = self.next(k);
            }
            out[self.left(h) as usize].push(chain);
        }
        out
    }

    /// Boxes of the shells of the old body of which nothing is left.
    pub fn lost(&self) -> Vec<Aabb> {
        let gone = |f: u32| !self.faces[self.root(f) as usize].live;
        let mut seen = vec![false; self.faces.len()];
        let mut out = Vec::new();
        for first in 0..self.faces.len() as u32 {
            if seen[first as usize] || !gone(first) {
                continue;
            }
            seen[first as usize] = true;
            let mut open = vec![first];
            let mut bb = Aabb::EMPTY;
            let mut whole = true;
            while let Some(f) = open.pop() {
                let p = &self.faces[f as usize];
                bb = bb.union(self.body.face_bbox(p.id));
                for x in p.old.fins() {
                    let g = self.body.edge(x.edge).mate(x.fwd).face;
                    match self.find_face(g).filter(|&g| gone(g)) {
                        Some(g) if !seen[g as usize] => {
                            seen[g as usize] = true;
                            open.push(g);
                        }
                        Some(_) => {}
                        None => whole = false,
                    }
                }
            }
            if whole {
                out.push(bb);
            }
        }
        out
    }

    /// True for a surface that needs no boundary to be a closed face.
    pub fn closes(surf: &Surface) -> bool {
        matches!(surf, Surface::Sphere { .. } | Surface::Torus { .. })
    }
}

/// The same curve, run through the other way.
pub(super) fn reversed(c: &Curve, t0: f64, t1: f64) -> (Curve, f64, f64) {
    let c = match c {
        Curve::Line { o, d } => Curve::Line { o: *o, d: -*d },
        Curve::Circle { f, r } => Curve::Circle { f: f.flipped(), r: *r },
        Curve::Ellipse { f, a, b } => Curve::Ellipse { f: f.flipped(), a: *a, b: *b },
        Curve::Parabola { f, focal } => Curve::Parabola { f: f.flipped(), focal: *focal },
        Curve::Hyperbola { f, a, b } => Curve::Hyperbola { f: f.flipped(), a: *a, b: *b },
        Curve::Nurbs(c) => {
            let (lo, hi) = c.domain();
            return (Curve::Nurbs(Arc::new(c.reversed())), lo + hi - t1, lo + hi - t0);
        }
        Curve::Section(s) => {
            let mut s = (**s).clone();
            let len = s.domain().1;
            s.nodes.reverse();
            for n in &mut s.nodes {
                n.t = len - n.t;
                n.d = -n.d;
            }
            return (Curve::Section(Arc::new(s)), len - t1, len - t0);
        }
    };
    (c, -t1, -t0)
}
