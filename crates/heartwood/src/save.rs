//! Heartwood's own file format.
//!
//! A STEP file loses the numbers and tags of faces, and every curve between two
//! surfaces becomes a spline. A file of this format brings back the same bodies
//! to the last bit, so whatever is done to them afterwards gives the same bits
//! too.
//!
//! A file can hold many versions of a model, which is one body or several. What
//! versions have in common is written once, and they share it again when they are
//! read. A [`Writer`] remembers what its file holds. To save the next version it
//! returns only the bytes that are new, to be put at the end of the file. After a
//! small change these are few, however large the body is.
//!
//! ```
//! use heartwood::math::{Frame, vec::vec3};
//! use heartwood::{boolean, primitives, save};
//! let plate = primitives::block(&Frame::WORLD, vec3(40.0, 30.0, 5.0));
//! let hole = primitives::cylinder(&Frame::WORLD.at(vec3(10.0, 10.0, 0.0)), 3.0, 5.0);
//! let drilled = boolean::subtract(&plate, &hole).unwrap();
//!
//! let mut writer = save::Writer::new();
//! let mut file = writer.add(&plate, "plate");
//! file.extend(writer.add(&drilled, "drilled"));
//!
//! let saved = save::read(&file).unwrap();
//! assert_eq!(saved.name(1), "drilled");
//! assert_eq!(saved.body(1).unwrap().face_count(), 7);
//! ```
//!
//! # Layout
//!
//! All numbers are little endian. A file starts with [`MAGIC`] and the version of
//! the format in two bytes. After that come parts, one for each version of the
//! model: the length of the content in eight bytes, a check value of
//! eight bytes, and the content. A part that was cut off, because the power
//! failed while it was written, is noticed and left out.
//!
//! The content is a row of records. Each starts with a byte that says what it is.
//! A record gets the next free number of its kind, and later records refer to it
//! by that number. Whole numbers take seven bits per byte, the lowest first. A
//! floating point number is written in full once. Where it comes again, its
//! place in the list of all numbers so far stands for it. Within a record, a
//! reference is written as the difference from the last one of its kind, which is
//! small as a rule.
//!
//! # Files from strangers
//!
//! Two tests stand between a file and the kernel, and each has its own part.
//!
//! [`read`] and [`Saved::body`] refuse what no body of the kernel can hold. That is
//! every number that makes no sense by itself or next to those of the same shape:
//!
//! - Radii and other lengths are above nought, tolerances are not below it, and all
//!   numbers are finite and small enough to be squared twice.
//! - Directions have the length one. Frames are right-handed, with axes at right
//!   angles.
//! - The half angle of a cone lies between nought and a right angle.
//! - Knots are in order and weights above nought. A free-form surface is in the form
//!   that the kernel gives it, with its poles, its border and its frame in place.
//! - The nodes of the curve between two surfaces are in order, on both surfaces, and as
//!   far apart as their parameters say.
//! - The ends of an edge are in order and inside the domain of its curve. Where a curve
//!   closes, an edge runs around it once at most. An edge without vertices closes.
//! - All that a body refers to is there, and faces and edges name each other. How many
//!   edges end at a vertex is counted again, whatever the file says.
//!
//! [`check`](crate::topo::check) tells whether the parts fit together: edges end at
//! their vertices and lie on their faces, loops close, and the loops of a face bound
//! one region. It takes much longer. So the reader leaves it to the caller, who knows
//! where a file comes from.
//!
//! The memory for a body follows the size of the file, with at most about 200 bytes for
//! each byte of it. Numbers of faces, edges and vertices are never given out twice, so
//! a model with a long history has many that are free. They are kept, however many
//! there are, because the next operation would give other numbers without them. Sixteen
//! groups of 32 free numbers take one byte in the file and 128 bytes in memory.

use crate::geom::nurbs::{Hom, NurbsCurve, NurbsSurface};
use crate::geom::section::Node;
use crate::geom::{Curve, Free, SectionCurve, Surface};
use crate::math::{Frame, Vec3, vec::vec2, vec::vec3};
use crate::topo::store::{Chunk, Place, Store};
use crate::topo::{Body, Edge, EdgeGeom, EdgeId, EdgeUse, Face, FaceId, Fin, Loop, VertId, Vertex};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// The first bytes of a file. The line ends and the byte 26 show when a program
/// has treated the file as text.
pub const MAGIC: [u8; 8] = *b"HWOOD\r\n\x1a";
/// Version 1 had no edges and bodies with a gap. It is read as it is.
const VERSION: u16 = 2;

/// Why a file, or a body in it, cannot be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SaveError {
    /// The file does not start like one of this format.
    NotHeartwood,
    /// A newer version of the kernel wrote it.
    Newer(u16),
    /// The part that starts at this byte does not make sense, although its check
    /// value is right. Numbers that no shape can have count as well, such as an arc
    /// of more than a turn.
    Part(usize),
    /// The body refers to something that it does not have.
    Body(usize),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            SaveError::NotHeartwood => write!(f, "this is not a file of Heartwood"),
            SaveError::Newer(v) => {
                write!(f, "a newer version of Heartwood wrote this file (format {v})")
            }
            SaveError::Part(at) => {
                write!(f, "the part of the file that starts at byte {at} is damaged")
            }
            SaveError::Body(i) => write!(f, "body {i} of the file is damaged"),
        }
    }
}
impl std::error::Error for SaveError {}

/// What a record holds. The numbers are part of the format.
mod kind {
    pub const FREE: u8 = 1;
    pub const NURBS: u8 = 2;
    pub const SECTION: u8 = 3;
    pub const GEOM: u8 = 4;
    pub const LOOP: u8 = 5;
    pub const FACE: u8 = 6;
    pub const FACES: u8 = 7;
    pub const EDGES: u8 = 8;
    pub const VERTICES: u8 = 9;
    pub const BODY: u8 = 10;
    /// A `GEOM` that starts with the gap of the edge.
    pub const WIDE_GEOM: u8 = 11;
    /// A `BODY` that starts with how loose it is.
    pub const WIDE_BODY: u8 = 12;
}

/// How far numbers that belong together may be from each other, such as the sine and
/// cosine of an angle. Far more than rounding adds up to in a long history.
const SLACK: f64 = 1e-6;

/// No number is larger. The kernel works up to [`REACH`](crate::REACH), and products of
/// four numbers of this size are still finite.
const LARGEST: f64 = 1e70;

/// How many pieces of curves the edges of a file may go over, for each byte of it. The
/// box around an edge is made from all pieces of its curve, so many edges on one long
/// curve would take a time that grows with the square of the file. Files of real models
/// need a few for each byte.
const PIECES: u64 = 1000;

/// How much memory the patches of free-form surfaces may take: this much in any case,
/// and this much more for each byte of the file. A control point takes three bytes at
/// least and has a patch of its own at most, which holds 36 points for the degree 5. Only
/// large surfaces of a much higher degree would need more.
const PATCHES: (u64, u64) = (64 << 20, 400);

/// Numbers that are known from the start, because they are everywhere.
const KNOWN: [f64; 4] = [0.0, 1.0, -1.0, -0.0];

/// Saves bodies to one file, and writes what they share only once.
///
/// It keeps the bodies in memory. Versions of a body share theirs, so that is
/// about as much as an undo list needs.
#[derive(Clone, Debug)]
pub struct Writer {
    out: Vec<u8>,
    started: bool,
    nums: HashMap<u64, u64>,
    /// How many numbers the file holds in full.
    full: u64,
    /// For each kind, the number of the record that an address belongs to. An
    /// address stands for one thing as long as `kept` holds on to it.
    seen: [HashMap<usize, u64>; 11],
    last: Last,
    kept: Vec<Body>,
    tables: Option<Arc<Tables>>,
}

impl Default for Writer {
    fn default() -> Writer {
        Writer::new()
    }
}

impl Writer {
    /// For a new file.
    pub fn new() -> Writer {
        Writer {
            out: Vec::new(),
            started: false,
            nums: (0..).zip(KNOWN).map(|(i, x)| (x.to_bits(), i)).collect(),
            full: KNOWN.len() as u64,
            seen: Default::default(),
            last: Last::default(),
            kept: Vec::new(),
            tables: None,
        }
    }

    /// The bytes that add a version with one body to the file. They belong at its
    /// end.
    pub fn add(&mut self, body: &Body, name: &str) -> Vec<u8> {
        self.add_all([(body, name)])
    }

    /// The same for a version with any number of bodies.
    pub fn add_all<'a>(
        &mut self,
        bodies: impl IntoIterator<Item = (&'a Body, &'a str)>,
    ) -> Vec<u8> {
        let mut file = Vec::new();
        if !std::mem::replace(&mut self.started, true) {
            file.extend(MAGIC);
            file.extend(VERSION.to_le_bytes());
        }
        for (body, name) in bodies {
            self.body(body, name);
            self.kept.push(body.clone());
        }
        file.extend((self.out.len() as u64).to_le_bytes());
        file.extend(check_value(&self.out).to_le_bytes());
        file.append(&mut self.out);
        file
    }

    fn whole(&mut self, mut n: u64) {
        while n >= 0x80 {
            self.out.push(n as u8 | 0x80);
            n >>= 7;
        }
        self.out.push(n as u8);
    }
    /// A reference to something of this kind, with a bit beside it.
    fn refer(&mut self, kind: u8, n: u64, bit: bool) {
        let last = std::mem::replace(&mut self.last[kind as usize], n);
        let d = n.wrapping_sub(last) as i64;
        self.whole(((d << 1 ^ d >> 63) as u64) << 1 | bit as u64);
    }
    fn num(&mut self, x: f64) {
        let i = *self.nums.entry(x.to_bits()).or_insert(self.full);
        if i == self.full {
            self.full += 1;
            self.whole(0);
            self.out.extend(x.to_le_bytes());
        } else {
            self.whole(i + 1);
        }
    }
    fn nums(&mut self, list: impl IntoIterator<Item = f64>) {
        list.into_iter().for_each(|x| self.num(x));
    }
    fn vec(&mut self, v: Vec3) {
        self.nums([v.x, v.y, v.z]);
    }
    fn frame(&mut self, f: &Frame) {
        [f.o, f.x, f.y, f.z].into_iter().for_each(|v| self.vec(v));
    }
    fn homs(&mut self, list: &[Hom], rational: bool) {
        let n = if rational { 4 } else { 3 };
        list.iter().for_each(|h| self.nums(h[..n].iter().copied()));
    }

    /// The number of the record for a shared thing. `write` fills the record if
    /// there is none yet. It has to begin with [`Writer::record`], after
    /// everything that the record refers to.
    fn shared<T>(&mut self, kind: u8, at: *const T, write: impl FnOnce(&mut Writer)) -> u64 {
        if let Some(&i) = self.seen[kind as usize].get(&(at as usize)) {
            return i;
        }
        write(self);
        let seen = &mut self.seen[kind as usize];
        let i = seen.len() as u64;
        seen.insert(at as usize, i);
        i
    }
    fn record(&mut self, kind: u8) {
        self.out.push(kind);
        self.last = Last::default();
    }
    /// A record for something exact, or one that starts with its gap.
    fn maybe_wide(&mut self, gap: f64, exact: u8, wide: u8) {
        if gap == 0.0 {
            return self.record(exact);
        }
        self.record(wide);
        self.num(gap);
    }

    /// Writes the records that a surface needs and returns the number of one.
    fn free_of(&mut self, s: &Surface) -> u64 {
        let Surface::Nurbs(s) = s else { return 0 };
        self.shared(kind::FREE, Arc::as_ptr(s), |w| {
            w.record(kind::FREE);
            let n = s.surface();
            let ((p, q), (ku, kv)) = (n.degrees(), n.knots());
            let points = n.control_points();
            let again =
                NurbsSurface::from_homogeneous(p, q, ku.to_vec(), kv.to_vec(), points.to_vec());
            let exact = again
                .is_ok_and(|a| same(a.control_points(), points) && same(a.beziers(), n.beziers()));
            w.out.push(n.is_rational() as u8 | (!exact as u8) << 1);
            [p, q, ku.len(), kv.len()].into_iter().for_each(|n| w.whole(n as u64));
            w.nums(ku.iter().chain(kv).copied());
            w.homs(points, n.is_rational());
            if !exact {
                w.homs(n.beziers(), n.is_rational());
            }
            w.frame(s.frame());
            let ((u0, u1), (v0, v1)) = s.border();
            w.nums([u0, u1, v0, v1]);
            w.whole(s.poles().len() as u64);
            for p in s.poles() {
                w.vec(p.p);
                w.num(p.at);
                w.out.push(p.sideways as u8);
            }
        })
    }
    /// `free` is the number that `free_of` gave.
    fn surface(&mut self, s: &Surface, free: u64) {
        let (code, f) = match s {
            Surface::Plane(f) => (0, f),
            Surface::Cylinder { f, .. } => (1, f),
            Surface::Cone { f, .. } => (2, f),
            Surface::Sphere { f, .. } => (3, f),
            Surface::Torus { f, .. } => (4, f),
            Surface::Nurbs(_) => {
                self.out.push(5);
                return self.whole(free);
            }
        };
        self.out.push(code);
        self.frame(f);
        match *s {
            Surface::Cylinder { r, .. } | Surface::Sphere { r, .. } => self.num(r),
            Surface::Cone { r, sin, cos, .. } => self.nums([r, sin, cos]),
            Surface::Torus { major, minor, .. } => self.nums([major, minor]),
            Surface::Plane(_) | Surface::Nurbs(_) => {}
        }
    }
    fn geom(&mut self, g: &Arc<EdgeGeom>) -> u64 {
        self.shared(kind::GEOM, Arc::as_ptr(g), |w| {
            let curve = match &g.curve {
                Curve::Nurbs(c) => w.nurbs(c),
                Curve::Section(c) => w.section(c),
                _ => 0,
            };
            w.maybe_wide(g.gap, kind::GEOM, kind::WIDE_GEOM);
            w.nums([g.t0, g.t1]);
            match &g.curve {
                Curve::Line { o, d } => {
                    w.out.push(0);
                    w.vec(*o);
                    w.vec(*d);
                }
                Curve::Circle { f, r } => {
                    w.out.push(1);
                    w.frame(f);
                    w.num(*r);
                }
                Curve::Ellipse { f, a, b } => {
                    w.out.push(2);
                    w.frame(f);
                    w.nums([*a, *b]);
                }
                Curve::Parabola { f, focal } => {
                    w.out.push(3);
                    w.frame(f);
                    w.num(*focal);
                }
                Curve::Hyperbola { f, a, b } => {
                    w.out.push(4);
                    w.frame(f);
                    w.nums([*a, *b]);
                }
                Curve::Section(_) => {
                    w.out.push(5);
                    w.whole(curve);
                }
                Curve::Nurbs(_) => {
                    w.out.push(6);
                    w.whole(curve);
                }
            }
        })
    }
    fn nurbs(&mut self, c: &Arc<NurbsCurve>) -> u64 {
        self.shared(kind::NURBS, Arc::as_ptr(c), |w| {
            w.record(kind::NURBS);
            let (points, knots) = (c.control_points(), c.knots());
            let again = NurbsCurve::from_homogeneous(c.degree(), knots.to_vec(), points.to_vec());
            let exact = again
                .is_ok_and(|a| same(a.control_points(), points) && same(a.beziers(), c.beziers()));
            w.out.push(c.is_rational() as u8 | (!exact as u8) << 1);
            w.whole(c.degree() as u64);
            w.whole(knots.len() as u64);
            w.nums(knots.iter().copied());
            w.homs(points, c.is_rational());
            if !exact {
                w.homs(c.beziers(), c.is_rational());
            }
        })
    }
    fn section(&mut self, c: &Arc<SectionCurve>) -> u64 {
        self.shared(kind::SECTION, Arc::as_ptr(c), |w| {
            let (a, b) = (w.free_of(&c.a), w.free_of(&c.b));
            w.record(kind::SECTION);
            w.surface(&c.a, a);
            w.surface(&c.b, b);
            // Pieces that stand as they are are mostly the first and the last one.
            let last = c.nodes.len() as u32 - 2;
            let held = |k: u32| c.held.contains(&k) as u8;
            let more = c.held.iter().any(|k| ![0, last].contains(k));
            w.out.push(c.closed as u8 | held(0) << 1 | held(last) << 2 | (more as u8) << 3);
            w.whole(c.nodes.len() as u64);
            if more {
                w.whole(c.held.len() as u64);
                c.held.iter().for_each(|&k| w.whole(k as u64));
            }
            for n in &c.nodes {
                w.num(n.t);
                w.vec(n.p);
                w.vec(n.d);
            }
            w.nums(c.feet.iter().flatten().flat_map(|f| [f.x, f.y]));
        })
    }

    fn fin(&mut self, f: Fin) {
        self.refer(kind::EDGES, f.edge.0 as u64, f.fwd);
    }
    fn face(&mut self, f: &Arc<Face>) -> u64 {
        self.shared(kind::FACE, Arc::as_ptr(f), |w| {
            let free = w.free_of(&f.surface);
            let loops: Vec<Option<u64>> = f
                .loops
                .iter()
                .map(|l| {
                    Some(w.shared(kind::LOOP, l.address()?, |w| {
                        w.record(kind::LOOP);
                        w.whole(l.len() as u64);
                        l.iter().for_each(|x| w.fin(*x));
                    }))
                })
                .collect();
            w.record(kind::FACE);
            w.surface(&f.surface, free);
            w.out.push(f.sense as u8);
            w.whole(f.tag);
            w.whole(loops.len() as u64);
            for (l, i) in f.loops.iter().zip(loops) {
                // A loop without an address has one fin.
                w.out.push(i.is_some() as u8);
                match i {
                    Some(i) => w.refer(kind::LOOP, i, false),
                    None => w.fin(l[0]),
                }
            }
        })
    }

    /// The numbers of the chunks of a table. `write` puts one entry down, and
    /// `before` makes sure that everything it refers to is there.
    fn table<T: Clone, W: Default, C: Clone + Default>(
        &mut self,
        kind: u8,
        table: &Store<T, W, C>,
        before: impl Fn(&mut Writer, &T) -> u64,
        write: impl Fn(&mut Writer, &T, u64),
    ) -> Vec<Option<u64>> {
        let mut number = |c: &Arc<Chunk<T, C>>| {
            self.shared(kind, Arc::as_ptr(c), |w| {
                let refs: Vec<u64> = c.iter().map(|(_, t)| before(w, t)).collect();
                w.record(kind);
                let slots = c.iter().fold(0u32, |m, (i, _)| m | 1 << i);
                w.out.extend(slots.to_le_bytes());
                c.iter().zip(refs).for_each(|((_, t), r)| write(w, t, r));
            })
        };
        table.places().iter().map(|c| c.as_ref().map(&mut number)).collect()
    }
    /// Sixteen neighbours that follow each other take one byte.
    fn places(&mut self, next: usize, list: &[Option<u64>]) {
        self.whole(next as u64);
        let (mut i, mut last) = (0, 0);
        while i < list.len() {
            let run = |at: Option<u64>| {
                let fits = |(k, x): (u64, &&Option<u64>)| **x == at.map(|a| a + k);
                (0..16).zip(&list[i..]).take_while(|(k, x)| fits((*k, x))).count()
            };
            let n = run(list[i]);
            let how = match list[i] {
                None => 0,
                Some(at) if at == last => 1,
                Some(_) => 2,
            };
            self.out.push(how << 4 | (n - 1) as u8);
            if let Some(at) = list[i] {
                if how == 2 {
                    self.whole(at);
                }
                last = at + n as u64;
            }
            i += n;
        }
    }
    fn body(&mut self, b: &Body, name: &str) {
        let id = |v: VertId| if v.is_none() { 0 } else { v.0 as u64 + 1 };
        let uses = |u: &EdgeUse| (u.face.0 as u64, u.fwd);
        let verts = self.table(
            kind::VERTICES,
            &b.verts,
            |_, _| 0,
            |w, v, _| {
                w.vec(v.p);
                w.num(v.tol);
                w.whole(v.ends as u64);
            },
        );
        let edges = self.table(
            kind::EDGES,
            &b.edges,
            |w, e| w.geom(&e.geom),
            |w, e, geom| {
                w.refer(kind::GEOM, geom, false);
                e.v.into_iter().for_each(|v| w.refer(kind::VERTICES, id(v), false));
                w.whole(e.uses.len() as u64);
                e.uses.iter().map(uses).for_each(|(f, fwd)| w.refer(kind::FACES, f, fwd));
            },
        );
        let faces = self.table(
            kind::FACES,
            &b.faces,
            |w, f| w.face(f),
            |w, _, i| w.refer(kind::FACE, i, false),
        );
        self.maybe_wide(b.loose, kind::BODY, kind::WIDE_BODY);
        self.whole(name.len() as u64);
        self.out.extend(name.as_bytes());
        self.places(b.verts.capacity(), &verts);
        self.places(b.edges.capacity(), &edges);
        self.places(b.faces.capacity(), &faces);
    }
}

fn same(a: &[Hom], b: &[Hom]) -> bool {
    a.len() == b.len()
        && a.iter().flatten().zip(b.iter().flatten()).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// What a record referred to last, for each kind. Zero at its start.
type Last = [u64; 11];

/// FNV-1a with 64 bits. Notices a part that was cut off or damaged by accident.
fn check_value(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}

type FaceChunk = Chunk<Arc<Face>, crate::topo::ChunkNotes>;

/// Where the entries of a table are: the first free number, and which chunks follow
/// each other.
type Places = (u32, Vec<Run>);

/// This many chunks from this one on, or as many places without one.
#[derive(Clone, Copy, Debug)]
struct Run {
    from: Option<u32>,
    n: u32,
}

/// Everything that the records of a file define.
#[derive(Debug, Default)]
struct Tables {
    nums: Vec<f64>,
    frees: Vec<Arc<Free>>,
    nurbs: Vec<Arc<NurbsCurve>>,
    sections: Vec<Arc<SectionCurve>>,
    geoms: Vec<Arc<EdgeGeom>>,
    loops: Vec<Loop>,
    faces: Vec<Arc<Face>>,
    face_chunks: Vec<Arc<FaceChunk>>,
    edge_chunks: Vec<Arc<Chunk<Edge, ()>>>,
    vert_chunks: Vec<Arc<Chunk<Vertex, ()>>>,
    bodies: Vec<Entry>,
    /// How many bodies there are after each part.
    versions: Vec<usize>,
    /// What counts towards [`PIECES`] and [`PATCHES`]. An address has only 32 bits in
    /// WebAssembly, where the limits of a file of 11 MB are larger than that.
    pieces: u64,
    patches: u64,
}

#[derive(Debug)]
struct Entry {
    name: String,
    loose: f64,
    verts: Places,
    edges: Places,
    faces: Places,
}

/// What was read from a file.
#[derive(Clone, Debug)]
pub struct Saved {
    tables: Arc<Tables>,
    end: usize,
}

/// Reads a file.
///
/// Where the file ends in a part that is not complete, the parts before it are
/// returned, and [`Saved::end`] says where they end.
pub fn read(bytes: &[u8]) -> Result<Saved, SaveError> {
    let head = MAGIC.len() + 2;
    if bytes.len() < head || bytes[..MAGIC.len()] != MAGIC {
        return Err(SaveError::NotHeartwood);
    }
    let version = u16::from_le_bytes([bytes[head - 2], bytes[head - 1]]);
    if version > VERSION {
        return Err(SaveError::Newer(version));
    }
    let mut t = Tables { nums: KNOWN.to_vec(), ..Tables::default() };
    let mut end = head;
    while let Some(part) = part(&bytes[end..]) {
        let size = end + 16 + part.len();
        let mut r = Reader { left: part, last: Last::default(), size, t: &mut t };
        r.records().ok_or(SaveError::Part(end))?;
        t.versions.push(t.bodies.len());
        end = size;
    }
    Ok(Saved { tables: Arc::new(t), end })
}

/// The content of the part at the start, if all of it is there.
fn part(bytes: &[u8]) -> Option<&[u8]> {
    let eight = |at: usize| Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?));
    let (len, check) = (usize::try_from(eight(0)?).ok()?, eight(8)?);
    let part = bytes.get(16..16usize.checked_add(len)?)?;
    (check_value(part) == check).then_some(part)
}

impl Saved {
    /// How many versions there are.
    pub fn versions(&self) -> usize {
        self.tables.versions.len()
    }
    /// The bodies of version `v`, as their places among all bodies of the file.
    pub fn version(&self, v: usize) -> std::ops::Range<usize> {
        let ends = &self.tables.versions;
        (if v == 0 { 0 } else { ends[v - 1] })..ends[v]
    }
    /// How many bodies there are in all versions together.
    pub fn len(&self) -> usize {
        self.tables.bodies.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// The name that body `i` was saved with.
    pub fn name(&self, i: usize) -> &str {
        &self.tables.bodies[i].name
    }
    /// Body `i`, in the order in which they were added.
    ///
    /// What it refers to is known to be there, and all numbers make sense by themselves.
    /// Whether it is a solid is not known: for a file from a stranger, call
    /// [`check`](crate::topo::check).
    pub fn body(&self, i: usize) -> Result<Body, SaveError> {
        let t = &*self.tables;
        let s = &t.bodies[i];
        let mut b = Body {
            faces: table(&s.faces, &t.face_chunks),
            edges: table(&s.edges, &t.edge_chunks),
            verts: table(&s.verts, &t.vert_chunks),
            index: Default::default(),
            loose: s.loose,
        };
        complete(&mut b).ok_or(SaveError::Body(i))?;
        Ok(b)
    }
    /// How many bytes of the file were read. When this is less than its length,
    /// the rest is damaged. Cut it off before you add anything.
    pub fn end(&self) -> usize {
        self.end
    }
    /// A writer that goes on with this file. Put what it returns after the first
    /// [`Saved::end`] bytes.
    pub fn writer(&self) -> Writer {
        fn of<T>(list: &[Arc<T>]) -> HashMap<usize, u64> {
            (0..).zip(list).map(|(i, x)| (Arc::as_ptr(x) as usize, i)).collect()
        }
        let t = &self.tables;
        let mut w = Writer::new();
        w.started = true;
        w.nums = (0..).zip(&t.nums).map(|(i, x)| (x.to_bits(), i)).collect();
        w.full = t.nums.len() as u64;
        w.seen[kind::FREE as usize] = of(&t.frees);
        w.seen[kind::NURBS as usize] = of(&t.nurbs);
        w.seen[kind::SECTION as usize] = of(&t.sections);
        w.seen[kind::GEOM as usize] = of(&t.geoms);
        let loops = (0..).zip(&t.loops).filter_map(|(i, l)| Some((l.address()? as usize, i)));
        w.seen[kind::LOOP as usize] = loops.collect();
        w.seen[kind::FACE as usize] = of(&t.faces);
        w.seen[kind::FACES as usize] = of(&t.face_chunks);
        w.seen[kind::EDGES as usize] = of(&t.edge_chunks);
        w.seen[kind::VERTICES as usize] = of(&t.vert_chunks);
        w.tables = Some(self.tables.clone());
        w
    }
}

fn table<T: Clone, W: Default, C: Clone + Default>(
    (next, runs): &Places,
    chunks: &[Arc<Chunk<T, C>>],
) -> Store<T, W, C> {
    let mut places: Vec<Place<T, C>> = Vec::with_capacity(next.div_ceil(32) as usize);
    for r in runs {
        places.extend((0..r.n).map(|k| Some(chunks[(r.from? + k) as usize].clone())));
    }
    Store::from_places(places, *next)
}

/// Makes sure that the parts of a body refer to each other.
fn complete(b: &mut Body) -> Option<()> {
    // A number that is still to be given out may not be in use.
    let free = b.vertices().any(|(v, _)| v.0 as usize >= b.verts.capacity())
        || b.edges().any(|(e, _)| e.0 as usize >= b.edges.capacity())
        || b.faces().any(|(f, _)| f.0 as usize >= b.faces.capacity());
    if free {
        return None;
    }
    // Files of version 1 do not say it, and a wrong number would hide the gaps.
    let gaps = b.edges().map(|(_, e)| e.geom.gap);
    let radii = b.vertices().map(|(_, v)| v.tol).filter(|&r| r > crate::TOL);
    b.loose = gaps.chain(radii).fold(b.loose, f64::max);
    let mut ends = b.verts.beside(0u32);
    let mut uses = 0;
    for (_, e) in b.edges() {
        uses += e.uses.len();
        match e.v {
            [VertId::NONE, VertId::NONE] => {}
            v => {
                for v in v {
                    b.get_vertex(v)?;
                    ends[v.0] += 1;
                }
            }
        }
        for u in &e.uses {
            b.get_face(u.face)?;
        }
        // Each use has to be a fin of the face, so none may come twice.
        let twice = |i: usize| e.uses[..i].contains(&e.uses[i]);
        if e.uses.len() > 16 || (1..e.uses.len()).any(twice) {
            return None;
        }
    }
    // Each fin is one of the uses, and another one each time. So when there are as many,
    // each use is a fin. A bit for each use of an edge says that it was found.
    let mut found = b.edges.beside(0u16);
    let mut fins = 0;
    for (id, f) in b.faces() {
        for x in f.fins() {
            let use_ = EdgeUse { face: id, fwd: x.fwd };
            let i = b.get_edge(x.edge)?.uses.iter().position(|u| *u == use_)?;
            let bits = &mut found[x.edge.0];
            if *bits >> i & 1 != 0 {
                return None;
            }
            *bits |= 1 << i;
            fins += 1;
        }
    }
    if fins != uses {
        return None;
    }
    let wrong: Vec<(VertId, u32)> = b
        .vertices()
        .filter(|(id, v)| v.ends != ends[id.0])
        .map(|(id, _)| (id, ends[id.0]))
        .collect();
    for (id, n) in wrong {
        b.verts.get_mut(id.0)?.ends = n;
    }
    crate::bvh::Index::refresh(b);
    Some(())
}

/// Reads records. Everything is `None` when the bytes make no sense.
///
/// The memory for a list is taken as its entries arrive, never by the length that
/// the file states. So a file cannot ask for much more than its own size.
struct Reader<'a> {
    left: &'a [u8],
    last: Last,
    /// Length of the file up to the end of this part.
    size: usize,
    t: &'a mut Tables,
}

impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> Option<&[u8]> {
        let (a, b) = self.left.split_at_checked(n)?;
        self.left = b;
        Some(a)
    }
    fn byte(&mut self) -> Option<u8> {
        self.bytes(1).map(|b| b[0])
    }
    fn whole(&mut self) -> Option<u64> {
        let mut n = 0;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            let part = (b & 0x7F) as u64;
            if part << shift >> shift != part {
                return None;
            }
            n |= part << shift;
            if b < 0x80 {
                return Some(n);
            }
        }
        None
    }
    /// The length of a list. Every entry takes a byte at least.
    fn count(&mut self) -> Option<usize> {
        let n = usize::try_from(self.whole()?).ok()?;
        (n <= self.left.len()).then_some(n)
    }
    fn index(&mut self) -> Option<u32> {
        u32::try_from(self.whole()?).ok().filter(|&i| i != u32::MAX)
    }
    fn refer(&mut self, kind: u8) -> Option<(u32, bool)> {
        let x = self.whole()?;
        let (d, bit) = (x >> 1, x & 1 != 0);
        let last = &mut self.last[kind as usize];
        *last = last.wrapping_add(d >> 1 ^ (d & 1).wrapping_neg());
        Some((u32::try_from(*last).ok().filter(|&i| i != u32::MAX)?, bit))
    }
    /// A reference without a bit.
    fn plain(&mut self, kind: u8) -> Option<u32> {
        self.refer(kind).filter(|r| !r.1).map(|r| r.0)
    }
    fn num(&mut self) -> Option<f64> {
        let i = self.whole()?;
        if i > 0 {
            return self.t.nums.get(usize::try_from(i - 1).ok()?).copied();
        }
        let x = f64::from_le_bytes(self.bytes(8)?.try_into().ok()?);
        self.t.nums.push(x);
        (x.abs() <= LARGEST).then_some(x)
    }
    fn nums<const N: usize>(&mut self) -> Option<[f64; N]> {
        let mut out = [0.0; N];
        for x in &mut out {
            *x = self.num()?;
        }
        Some(out)
    }
    fn vec(&mut self) -> Option<Vec3> {
        self.nums().map(|[x, y, z]| vec3(x, y, z))
    }
    fn frame(&mut self) -> Option<Frame> {
        let f = Frame { o: self.vec()?, x: self.vec()?, y: self.vec()?, z: self.vec()? };
        let square = |a: Vec3, b: Vec3, want: f64| (a.dot(b) - want).abs() < SLACK;
        let sound = [f.x, f.y, f.z].iter().all(|a| square(*a, *a, 1.0))
            && square(f.x, f.y, 0.0)
            && square(f.y, f.z, 0.0)
            && square(f.z, f.x, 0.0)
            && f.x.cross(f.y).dot(f.z) > 0.0;
        sound.then_some(f)
    }
    /// A direction, which has the length one.
    fn unit(&mut self) -> Option<Vec3> {
        self.vec().filter(|v| (v.norm2() - 1.0).abs() < SLACK)
    }
    /// A length that has to be larger than zero.
    fn size(&mut self) -> Option<f64> {
        self.num().filter(|&x| x > 0.0)
    }
    fn list<T>(&mut self, n: usize, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (n <= self.left.len()).then_some(())?;
        (0..n).map(|_| one(self)).collect()
    }
    fn homs(&mut self, n: usize, rational: bool) -> Option<Vec<Hom>> {
        self.list(n, |r| {
            let [x, y, z] = r.nums()?;
            let w = if rational { r.num()? } else { 1.0 };
            (w > 0.0).then_some([x, y, z, w])
        })
    }
    fn records(&mut self) -> Option<()> {
        while !self.left.is_empty() {
            self.last = Last::default();
            let kind = self.byte()?;
            let gap = match kind {
                kind::WIDE_GEOM | kind::WIDE_BODY => self.size()?,
                _ => 0.0,
            };
            match kind {
                kind::FREE => {
                    let s = Arc::new(self.free()?);
                    self.t.frees.push(s);
                }
                kind::NURBS => {
                    let c = Arc::new(self.nurbs()?);
                    self.t.nurbs.push(c);
                }
                kind::SECTION => {
                    let c = Arc::new(self.section()?);
                    self.t.sections.push(c);
                }
                kind::GEOM | kind::WIDE_GEOM => {
                    let g = Arc::new(self.geom()?.with_gap(gap));
                    self.t.geoms.push(g);
                }
                kind::LOOP => {
                    // A loop with one fin has no memory that could be shared.
                    let n = self.count().filter(|&n| n > 1)?;
                    let l = self.list(n, Self::fin)?;
                    self.t.loops.push(Loop::from(l));
                }
                kind::FACE => {
                    let f = Arc::new(self.face()?);
                    self.t.faces.push(f);
                }
                kind::FACES => {
                    let c = self.chunk(|r| {
                        let i = r.plain(kind::FACE)?;
                        r.t.faces.get(i as usize).cloned()
                    })?;
                    self.t.face_chunks.push(c);
                }
                kind::EDGES => {
                    let c = self.chunk(Self::edge)?;
                    self.t.edge_chunks.push(c);
                }
                kind::VERTICES => {
                    let c = self.chunk(|r| {
                        let (p, tol) = (r.vec()?, r.num().filter(|&t| t >= 0.0)?);
                        Some(Vertex { p, tol, ends: r.index()? })
                    })?;
                    self.t.vert_chunks.push(c);
                }
                kind::BODY | kind::WIDE_BODY => {
                    let n = self.count()?;
                    let name = String::from_utf8(self.bytes(n)?.to_vec()).ok()?;
                    let verts = self.places(self.t.vert_chunks.len())?;
                    let edges = self.places(self.t.edge_chunks.len())?;
                    let faces = self.places(self.t.face_chunks.len())?;
                    self.t.bodies.push(Entry { name, loose: gap, verts, edges, faces });
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn free(&mut self) -> Option<Free> {
        let flags = self.byte().filter(|f| f >> 2 == 0)?;
        let rational = flags & 1 != 0;
        let (p, q, nu, nv) = (self.count()?, self.count()?, self.count()?, self.count()?);
        let ku = self.list(nu, Self::num)?;
        let kv = self.list(nv, Self::num)?;
        let points = nu.checked_sub(p + 1)?.checked_mul(nv.checked_sub(q + 1)?)?;
        let points = self.homs(points, rational)?;
        let patches =
            [p + 1, q + 1, size_of::<Hom>()].into_iter().fold(points.len(), usize::saturating_mul);
        self.t.patches = self.t.patches.saturating_add(patches as u64);
        if self.t.patches > PATCHES.0 + PATCHES.1 * self.size as u64 {
            return None;
        }
        let mut s = NurbsSurface::from_homogeneous(p, q, ku, kv, points).ok()?;
        if flags & 2 != 0 {
            let b = self.homs(s.beziers().len(), rational)?;
            s = s.with_beziers(b)?;
        }
        // The kernel gives a surface parameters that are lengths, or a turn where it closes.
        // It walks along them, so a file could make it walk without end.
        let ((u0, u1), (v0, v1)) = s.domain();
        if [u0, u1, v0, v1].iter().any(|x| x.abs() > 1e3 * crate::REACH) {
            return None;
        }
        let frame = self.frame()?;
        let [u0, u1, v0, v1] = self.nums()?;
        let n = self.count().filter(|&n| n <= 4)?;
        let poles = self.list(n, |r| {
            Some(crate::geom::free::Pole { p: r.vec()?, at: r.num()?, sideways: r.byte()? != 0 })
        })?;
        Free::from_parts(s, frame, poles, ((u0, u1), (v0, v1)))
    }
    fn nurbs(&mut self) -> Option<NurbsCurve> {
        let flags = self.byte().filter(|f| f >> 2 == 0)?;
        let rational = flags & 1 != 0;
        let (p, n) = (self.count()?, self.count()?);
        let knots = self.list(n, Self::num)?;
        let points = self.homs(n.checked_sub(p + 1)?, rational)?;
        let c = NurbsCurve::from_homogeneous(p, knots, points).ok()?;
        if flags & 2 == 0 {
            return Some(c);
        }
        let b = self.homs(c.beziers().len(), rational)?;
        c.with_beziers(b)
    }
    fn surface(&mut self) -> Option<Surface> {
        let code = self.byte()?;
        if code == 5 {
            let i = self.whole()?;
            return self.t.frees.get(usize::try_from(i).ok()?).cloned().map(Surface::Nurbs);
        }
        let f = self.frame()?;
        Some(match code {
            0 => Surface::Plane(f),
            1 => Surface::Cylinder { f, r: self.size()? },
            2 => {
                let [r, sin, cos] = self.nums()?;
                let sound = (sin * sin + cos * cos - 1.0).abs() < SLACK && sin > 0.0 && cos > 0.0;
                sound.then_some(Surface::Cone { f, r, sin, cos })?
            }
            3 => Surface::Sphere { f, r: self.size()? },
            4 => {
                // The major radius is negative for the side of a barrel. The
                // tube has to reach past the axis then, or no point is left. With
                // none at all it is a ball, which has a code of its own.
                let (major, minor) = (self.num()?, self.size()?);
                (major > -minor && major != 0.0).then_some(())?;
                Surface::Torus { f, major, minor }
            }
            _ => return None,
        })
    }
    fn section(&mut self) -> Option<SectionCurve> {
        let (a, b) = (self.surface()?, self.surface()?);
        let flags = self.byte().filter(|f| f >> 4 == 0)?;
        let n = self.count().filter(|&n| n >= 2)?;
        let last = n as u32 - 2;
        let mut held = Vec::new();
        if flags & 8 != 0 {
            let m = self.count()?;
            held = self.list(m, |r| r.whole().and_then(|k| u32::try_from(k).ok()))?;
            if !held.windows(2).all(|w| w[0] < w[1]) || held.last().is_none_or(|&k| k > last) {
                return None;
            }
        } else {
            held.extend((flags & 2 != 0).then_some(0));
            held.extend((flags & 4 != 0 && (last > 0 || flags & 2 == 0)).then_some(last));
        }
        let nodes = self.list(n, |r| Some(Node { t: r.num()?, p: r.vec()?, d: r.unit()? }))?;
        let closed = flags & 1 != 0;
        let meets = !closed || n > 2 && nodes[0].p.dist(nodes[n - 1].p) <= crate::TOL;
        if nodes[0].t != 0.0 || !nodes.windows(2).all(|w| w[0].t < w[1].t) || !meets {
            return None;
        }
        // The guide of the curve. A mesh of a curve that jumps between its nodes takes
        // minutes, and `check` looks at too few places to see it. How far a node may be off
        // depends on how large its numbers are.
        let most = |n: &Node| SLACK * (1.0 + n.p.norm());
        let free = a.free().is_some() || b.free().is_some();
        let on = |n: &Node| free || a.dist(n.p).abs().max(b.dist(n.p).abs()) <= most(n);
        // The curve runs along both surfaces, so its direction does not lead away from
        // them on the way to the next node. Where they touch, the normals say nothing
        // about it.
        let along = |n: &Node, step: f64, most: f64| {
            let (na, nb) = (a.normal(n.p), b.normal(n.p));
            let off = n.d.dot(na).abs().max(n.d.dot(nb).abs());
            step * off <= 1e-4 * step + most || na.cross(nb).norm() < 1e-4
        };
        let next = |w: &[Node]| {
            let (chord, step) = (w[1].p - w[0].p, w[1].t - w[0].t);
            let most = most(&w[0]) + most(&w[1]);
            (chord.norm() - step).abs() <= 0.01 * step + most
                && w.iter().all(|n| n.d.dot(chord) > -most && (free || along(n, step, most)))
        };
        if !nodes.iter().all(on) || !nodes.windows(2).all(next) {
            return None;
        }
        let feet = self.list(if free { n } else { 0 }, |r| {
            let [au, av, bu, bv] = r.nums()?;
            Some([vec2(au, av), vec2(bu, bv)])
        })?;
        Some(SectionCurve { a, b, nodes, feet, closed, held })
    }
    fn geom(&mut self) -> Option<EdgeGeom> {
        let [t0, t1] = self.nums()?;
        let code = self.byte()?;
        let curve = match code {
            0 => Curve::Line { o: self.vec()?, d: self.unit()? },
            1 => Curve::Circle { f: self.frame()?, r: self.size()? },
            2 => Curve::Ellipse { f: self.frame()?, a: self.size()?, b: self.size()? },
            3 => Curve::Parabola { f: self.frame()?, focal: self.size()? },
            4 => Curve::Hyperbola { f: self.frame()?, a: self.size()?, b: self.size()? },
            5 | 6 => {
                let i = usize::try_from(self.whole()?).ok()?;
                if code == 5 {
                    Curve::Section(self.t.sections.get(i)?.clone())
                } else {
                    Curve::Nurbs(self.t.nurbs.get(i)?.clone())
                }
            }
            _ => return None,
        };
        self.t.pieces += match &curve {
            Curve::Section(c) => c.nodes.len() as u64,
            Curve::Nurbs(c) => c.breaks().len() as u64,
            _ => 0,
        };
        // The kernel cuts a curve into pieces of a certain size, so a wrong length could
        // make it ask for any amount of memory. A curve that is not closed has nothing
        // beyond its ends.
        let fits = match (curve.period(), &curve) {
            (Some(all), _) => t1 - t0 <= all * (1.0 + SLACK),
            (None, Curve::Section(_) | Curve::Nurbs(_)) => {
                let (a, b) = curve.domain();
                let slack = 1e-9_f64.min(SLACK * (b - a));
                t0 >= a - slack && t1 <= b + slack
            }
            // The arms of a hyperbola leave all bounds soon.
            _ => [t0, t1].iter().all(|&t| curve.eval(t).abs().max_elem() <= LARGEST),
        };
        (t0 < t1 && fits && self.t.pieces <= PIECES * self.size as u64)
            .then(|| EdgeGeom::new(curve, t0, t1))
    }
    fn fin(&mut self) -> Option<Fin> {
        let (edge, fwd) = self.refer(kind::EDGES)?;
        Some(Fin { edge: EdgeId(edge), fwd })
    }
    fn face(&mut self) -> Option<Face> {
        let surface = self.surface()?;
        let sense = self.byte()? != 0;
        let tag = self.whole()?;
        let n = self.count()?;
        let loops = self.list(n, |r| match r.byte()? {
            0 => r.fin().map(|f| Loop::from(vec![f])),
            1 => {
                let i = r.plain(kind::LOOP)?;
                r.t.loops.get(i as usize).cloned()
            }
            _ => None,
        })?;
        Some(Face::with_loops(surface, sense, loops).with_tag(tag))
    }
    fn edge(&mut self) -> Option<Edge> {
        let geom = self.plain(kind::GEOM)?;
        let geom = self.t.geoms.get(geom as usize)?.clone();
        let mut vert = || {
            Some(match self.plain(kind::VERTICES)? {
                0 => VertId::NONE,
                i => VertId(i - 1),
            })
        };
        let v = [vert()?, vert()?];
        if v == [VertId::NONE; 2] {
            // An edge without vertices is a ring, and `check` takes that for granted.
            let turn = geom.t1 - geom.t0 >= std::f64::consts::TAU * (1.0 - SLACK);
            let closed = match &geom.curve {
                Curve::Circle { .. } | Curve::Ellipse { .. } => turn,
                Curve::Section(c) => c.closed,
                Curve::Nurbs(c) => c.is_closed(),
                _ => false,
            };
            let (a, b) = (geom.start(), geom.end());
            (closed && a.dist(b) <= SLACK * (1.0 + a.norm())).then_some(())?;
        }
        let n = self.count()?;
        let uses = self.list(n, |r| {
            let (face, fwd) = r.refer(kind::FACES)?;
            Some(EdgeUse { face: FaceId(face), fwd })
        })?;
        Some(Edge { geom, v, uses: uses.into() })
    }
    fn chunk<T, C: Default>(
        &mut self,
        mut one: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Arc<Chunk<T, C>>> {
        let slots = u32::from_le_bytes(self.bytes(4)?.try_into().ok()?);
        if slots == 0 {
            return None;
        }
        let mut list = [const { None }; 32];
        for (i, slot) in list.iter_mut().enumerate() {
            if slots >> i & 1 != 0 {
                *slot = Some(one(self)?);
            }
        }
        Some(Arc::new(Chunk::from_slots(list)))
    }
    fn places(&mut self, chunks: usize) -> Option<Places> {
        let next = self.index()?;
        let want = next.div_ceil(32);
        let (mut out, mut last, mut got) = (Vec::<Run>::new(), 0, 0);
        while got < want {
            let b = self.byte()?;
            let n = (b & 15) as u32 + 1;
            got += n;
            let from = match b >> 4 {
                0 => None,
                how @ (1 | 2) => {
                    let from = if how == 1 { last } else { self.index()? };
                    last = from.checked_add(n).filter(|&e| e as usize <= chunks)?;
                    Some(from)
                }
                _ => return None,
            };
            match out.last_mut() {
                Some(r) if r.from.map(|f| f + r.n) == from => r.n += n,
                _ => out.push(Run { from, n }),
            }
        }
        // A chunk has one place in a table. Its entries would have two numbers otherwise.
        let mut used: Vec<(u32, u32)> = out.iter().filter_map(|r| Some((r.from?, r.n))).collect();
        used.sort_unstable();
        let twice = used.windows(2).any(|w| w[0].0 + w[0].1 > w[1].0);
        (got == want && !twice).then_some((next, out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::subtract;
    use crate::math::vec::vec3;
    use crate::primitives::{block, block_between, cylinder, sphere};
    use crate::sweep::extrude_surface;
    use std::time::{Duration, Instant};

    fn back(b: &Body) -> Result<Body, SaveError> {
        read(&Writer::new().add(b, "x")).and_then(|s| s.body(0))
    }

    /// A body with nothing but an edge.
    fn edge(curve: Curve, t0: f64, t1: f64) -> Body {
        let mut b = Body::new();
        let geom = EdgeGeom { curve, t0, t1, gap: 0.0, bbox: crate::math::Aabb::EMPTY };
        // Whether these are at its ends is for `check` to say.
        let v = [b.add_vertex(Vec3::ZERO), b.add_vertex(Vec3::ZERO)];
        b.add_edge(Arc::new(geom), v);
        b
    }

    fn face(s: Surface) -> Body {
        let mut b = Body::new();
        b.add_face(Face::new(s, true, Vec::<Vec<Fin>>::new()));
        b
    }

    /// A curve between two rods that cross, and one that is closed.
    fn crossing() -> [SectionCurve; 2] {
        let rod = |z: Vec3, r: f64| cylinder(&Frame::from_z(z * -5.0, z), r, 10.0);
        let one = |r: f64, closed: bool| {
            let cut = subtract(&rod(Vec3::Z, 2.0), &rod(Vec3::X, r)).unwrap();
            let curves = cut.edges().filter_map(|(_, e)| match &e.geom.curve {
                Curve::Section(c) if c.closed == closed => Some((**c).clone()),
                _ => None,
            });
            curves.last().unwrap()
        };
        // Rods of one size meet in ellipses, and nearly one size in two loops.
        let whole = one(1.0, true);
        let half = {
            let n = whole.nodes.len() / 2;
            let nodes = whole.nodes[..n].to_vec();
            SectionCurve { nodes, closed: false, ..whole.clone() }
        };
        [half, whole]
    }

    /// What the constructors of the kernel would refuse, or never make, one at a time.
    #[test]
    fn numbers_that_no_shape_can_have_are_refused() {
        let w = Frame::WORLD;
        let left = Frame { z: -w.z, ..w };
        let long = Frame { x: w.x * 1.1, ..w };
        let skew = Frame { x: (w.x + w.y * 0.01).unit(), ..w };
        let line = |d: Vec3| edge(Curve::Line { o: Vec3::ZERO, d }, 0.0, 1.0);
        let circle = |f: Frame, r: f64| edge(Curve::Circle { f, r }, 0.0, 1.0);
        let cone = |half: f64| {
            face(Surface::Cone { f: w, r: 1.0, sin: libm::sin(half), cos: libm::cos(half) })
        };
        let vertex = |p: Vec3, tol: f64| {
            let mut b = block(&w, vec3(1.0, 1.0, 1.0));
            b.add_vertex_tol(p, tol);
            b
        };
        let spline = || {
            let points = vec![Vec3::ZERO, Vec3::X, vec3(1.0, 1.0, 0.0)];
            let knots = vec![0.0, 0.0, 0.0, 2.0, 2.0, 2.0];
            Curve::Nurbs(Arc::new(NurbsCurve::new(2, knots, points, None).unwrap()))
        };
        let [open, closed] = crossing();
        let last = |c: &SectionCurve| c.nodes[c.nodes.len() - 1].t;
        let section = |c: &SectionCurve, change: &dyn Fn(&mut SectionCurve)| {
            let mut c = c.clone();
            change(&mut c);
            let t = last(&c);
            edge(Curve::Section(Arc::new(c)), 0.0, t)
        };
        let hyperbola = |t: f64| edge(Curve::Hyperbola { f: w, a: 1.0, b: 1.0 }, 0.0, t);

        let good: Vec<(&str, Body)> = vec![
            ("a line", line(Vec3::X)),
            ("a circle", circle(w, 1.0)),
            ("a cone", cone(0.4)),
            ("a tolerance", vertex(Vec3::ZERO, 1e-5)),
            ("a spline", edge(spline(), 0.0, 2.0)),
            ("an open curve", section(&open, &|_| {})),
            ("a closed curve", section(&closed, &|_| {})),
            ("a hyperbola", hyperbola(5.0)),
        ];
        for (name, b) in good {
            // Loose edges and vertices are no solid, and only `check` minds.
            assert!(back(&b).is_ok(), "{name} is refused");
        }
        let bad: Vec<(&str, Body)> = vec![
            ("a tolerance below nought", vertex(Vec3::ZERO, -5.0)),
            ("a place beyond all bounds", vertex(Vec3::X * 1e80, 0.0)),
            ("a line without a direction", line(Vec3::ZERO)),
            ("a line that runs twice as fast", line(Vec3::X * 2.0)),
            ("a circle of no size", circle(w, 0.0)),
            ("a circle of a size below nought", circle(w, -1.0)),
            ("a circle on a left-handed frame", circle(left, 1.0)),
            ("a circle on a stretched frame", circle(long, 1.0)),
            ("a circle on a skew frame", circle(skew, 1.0)),
            ("a ball on a left-handed frame", face(Surface::Sphere { f: left, r: 1.0 })),
            ("a ball of a size below nought", face(Surface::Sphere { f: w, r: -1.0 })),
            ("a cone that is a cylinder", cone(0.0)),
            ("a cone that opens the other way", cone(-0.4)),
            ("a cone that is a plane", cone(std::f64::consts::FRAC_PI_2 + 1e-9)),
            ("an edge that ends where it starts", edge(spline(), 1.0, 1.0)),
            ("an edge that runs backwards", edge(spline(), 2.0, 0.0)),
            ("an edge beyond the start of its curve", edge(spline(), -0.5, 1.0)),
            ("an edge beyond the end of its curve", edge(spline(), 1.0, 2.5)),
            ("an arc of two turns", edge(Curve::Circle { f: w, r: 1.0 }, 0.0, 12.0)),
            ("a hyperbola beyond all bounds", hyperbola(1e3)),
            ("nodes in the wrong order", section(&open, &|c| c.nodes.swap(1, 2))),
            (
                "nodes of another length",
                section(&open, &|c| c.nodes.iter_mut().for_each(|n| n.t *= 9.0)),
            ),
            ("a node without a direction", section(&open, &|c| c.nodes[1].d = Vec3::ZERO)),
            ("a curve said to be closed", section(&open, &|c| c.closed = true)),
        ];
        for (name, b) in bad {
            assert!(back(&b).is_err(), "{name} is read");
        }
    }

    /// A free-form surface comes with things that were worked out from it. They have to
    /// be those of this surface.
    #[test]
    fn free_form_surfaces_with_the_parts_of_others_are_refused() {
        let ball = crate::convert::to_nurbs(&sphere(&Frame::WORLD, 2.0)).unwrap();
        let (_, f) = ball.faces().next().unwrap();
        let s = f.surface.free().unwrap();
        let (n, (u, v)) = (s.surface(), s.border());
        let make = |change: &dyn Fn(&mut Vec<crate::geom::free::Pole>, &mut Frame)| {
            let (mut poles, mut f) = (s.poles().to_vec(), *s.frame());
            change(&mut poles, &mut f);
            Free::from_parts(n.clone(), f, poles, (u, v)).is_some()
        };
        assert!(make(&|_, _| {}));
        assert!(!make(&|p, _| p.clear()), "no poles");
        assert!(!make(&|p, _| p[0].p = Vec3::ZERO), "a pole elsewhere");
        assert!(!make(&|p, _| p[0].at += 0.1), "a pole inside");
        assert!(!make(&|p, _| p[0].sideways = true), "a pole on another side");
        assert!(!make(&|p, _| p.push(p[0])), "a pole twice");
        assert!(!make(&|_, f| *f = f.flipped()), "a frame upside down");
        assert!(!make(&|_, f| f.o = Vec3::ZERO), "a frame elsewhere");
        let border =
            |u, v| Free::from_parts(n.clone(), *s.frame(), s.poles().to_vec(), (u, v)).is_some();
        assert!(!border(u, (v.1, v.0)), "a border that runs backwards");
        assert!(!border((u.0 - 1.0, u.1), v), "a border beyond the surface");
        // The kernel always closes in the first direction, with the period 2π.
        let half = n.clone().with_domain((0.0, 1.0), v).unwrap();
        assert!(Free::from_parts(half, *s.frame(), s.poles().to_vec(), ((0.0, 1.0), v)).is_none());
        // The pieces of a surface are another form of its net.
        let mut pieces = n.beziers().to_vec();
        assert!(n.clone().with_beziers(pieces.clone()).is_some());
        pieces[7][0] += 1e-5;
        assert!(n.clone().with_beziers(pieces).is_none());
        let rod = crate::convert::to_nurbs(&cylinder(&Frame::WORLD, 1.0, 1.0)).unwrap();
        let e = &rod.edges().next().unwrap().1.geom;
        let Curve::Nurbs(c) = &e.curve else { panic!("{e:?}") };
        let mut pieces = c.beziers().to_vec();
        assert!((**c).clone().with_beziers(pieces.clone()).is_some());
        pieces[1][2] += 1e-5;
        assert!((**c).clone().with_beziers(pieces).is_none());
    }

    /// Bodies whose numbers are fine, and whose parts do not know each other.
    #[test]
    fn bodies_whose_parts_do_not_belong_together_are_refused() {
        let cube = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
        assert!(back(&cube).is_ok());
        // A face with one fin twice, and another one never.
        let mut b = cube.clone();
        let (id, f) = b.faces().next().map(|(id, f)| (id, f.clone())).unwrap();
        let mut fins: Vec<Fin> = f.fins().collect();
        fins[0] = fins[1];
        b.swap_face(id, Arc::new(Face::new(f.surface.clone(), f.sense, [fins])));
        assert_eq!(back(&b).err(), Some(SaveError::Body(0)));
        // Vertices with two numbers each.
        let mut b = cube.clone();
        let chunk = b.verts.places()[0].clone();
        b.verts = Store::from_places(vec![chunk.clone(), chunk], 64);
        assert_eq!(back(&b).err(), Some(SaveError::Part(10)));
        // An edge with a number that is still to be given out.
        let mut b = cube.clone();
        b.edges = Store::from_places(b.edges.places().to_vec(), 11);
        assert_eq!(back(&b).err(), Some(SaveError::Body(0)));
    }

    /// A small part of the file can stand for much work: here 300,000 edges on one curve
    /// with 20,000 pieces.
    #[test]
    fn many_edges_on_a_long_curve_do_not_take_for_ever() {
        let n = 20_000;
        let points = (0..n).map(|i| vec3(i as f64, (i % 2) as f64, 0.0)).collect();
        let knots = std::iter::once(0).chain(0..n).chain([n - 1]).map(|i| i as f64).collect();
        let c = Arc::new(NurbsCurve::new(1, knots, points, None).unwrap());
        let mut w = Writer::new();
        w.nurbs(&c);
        for _ in 0..300_000 {
            w.record(kind::GEOM);
            w.nums([0.0, (n - 1) as f64]);
            w.out.push(6);
            w.whole(0);
        }
        let file = w.add_all([]);
        let start = Instant::now();
        assert_eq!(read(&file).err(), Some(SaveError::Part(10)));
        assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
    }

    /// Each control point of a surface of degree 15 can stand for a patch with 256.
    #[test]
    fn a_net_that_would_take_gigabytes_is_refused() {
        let n = 400;
        let mut w = Writer::new();
        w.record(kind::FREE);
        w.out.push(0);
        [15, 15, n + 16, n + 16].into_iter().for_each(|x| w.whole(x));
        for _ in 0..2 {
            let inner = (1..n - 15).map(|i| i as f64);
            let ends = |x: f64| std::iter::repeat_n(x, 16);
            w.nums(ends(0.0).chain(inner).chain(ends((n - 15) as f64)));
        }
        w.nums((0..n * n).flat_map(|i| [(i % n) as f64, (i / n) as f64, 0.0]));
        assert_eq!(read(&w.add_all([])).err(), Some(SaveError::Part(10)));
    }

    /// Mirrored, turned, tiny, huge and far away: whatever the kernel makes is read.
    #[test]
    fn moved_bodies_are_not_refused() {
        use crate::math::Transform;
        let ball = sphere(&Frame::WORLD.at(vec3(4.0, 4.0, 5.0)), 3.0);
        let plate = block_between(Vec3::ZERO, vec3(10.0, 10.0, 5.0));
        let part = subtract(&plate, &ball).unwrap();
        let rod = cylinder(&Frame::from_z(vec3(-1.0, 5.0, 2.0), vec3(1.0, 0.1, 0.05)), 1.5, 20.0);
        let part = subtract(&part, &rod).unwrap();
        let mirror = Transform { cols: [Vec3::X, Vec3::Y, -Vec3::Z], ..Transform::IDENTITY };
        let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.5, 0.8), 1.0);
        let away = Transform::translate(vec3(9e6, -8e6, 7e6));
        let moves = [
            Transform::IDENTITY,
            mirror,
            turn.after(&mirror),
            // Four times, down to a thousandth of a millimetre. Far below `TOL` the
            // rims of splines are not closed any more, for the kernel neither.
            Transform::scale(Vec3::ZERO, 0.1),
            Transform::scale(Vec3::ZERO, 1e4).after(&turn),
            away.after(&turn),
            away.inverse().after(&turn).after(&away),
        ];
        for b in [part.clone(), crate::convert::to_nurbs(&part).unwrap()] {
            for (i, m) in moves.iter().enumerate() {
                let mut b = b.transformed(m);
                for _ in 0..3 {
                    b = b.transformed(&turn).transformed(m).transformed(&turn.inverse());
                }
                // Rounding far from the origin adds up, and more so after a scale.
                assert!(back(&b).is_ok(), "move {i}: {:?}", back(&b).err());
            }
        }
    }

    /// A sheet crosses a plane along a curve and touches it at one point of the
    /// curve. Around that point the curve is what it is, and no search on both
    /// surfaces brings it back.
    #[test]
    fn a_curve_through_a_place_of_contact_comes_back() {
        let high = |x: f64, y: f64| {
            let off = x - 0.2 * y * y;
            off * (off * off + y * y)
        };
        let at: Vec<f64> = (0..7).map(|i| i as f64 / 3.0 - 1.0).collect();
        let grid = (0..49).map(|k| (at[k % 7], at[k / 7])).map(|(x, y)| vec3(x, y, high(x, y)));
        let grid: Vec<_> = grid.collect();
        let sheet = NurbsSurface::interpolate_grid_at(&at, &at, &grid, 6, 6).unwrap();
        let body = extrude_surface(&sheet, vec3(0.0, 0.0, -3.0)).unwrap();
        let block = block_between(vec3(-2.0, -2.0, -9.0), vec3(2.0, 2.0, 0.0));
        let cut = subtract(&body, &block).unwrap();
        let held = cut.edges().filter(|(_, e)| match &e.geom.curve {
            Curve::Section(c) => {
                let last = c.nodes.len() as u32 - 2;
                c.held.iter().any(|k| *k > 0 && *k < last)
            }
            _ => false,
        });
        assert!(held.count() > 0);
        let bytes = Writer::new().add(&cut, "part");
        let back = read(&bytes).unwrap().body(0).unwrap();
        assert!(Writer::new().add(&back, "part") == bytes);
    }
}
