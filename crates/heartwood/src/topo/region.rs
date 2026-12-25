//! Quick point location in a face.
//!
//! A [`Chart`](super::Chart) can locate a point in any face, but it works with
//! angles and goes through whole loops. Three kinds of face make up most of
//! most bodies and need neither:
//!
//! - Faces between circles about one axis, such as the wall of a hole. The
//!   height along the axis decides.
//! - Flat faces bounded by lines, circles and ellipses. An arc is its chord and
//!   the piece of the disc between the two. A point is inside when it is on the
//!   inner side of an odd number of chords and pieces, so every test is a sign
//!   and there are no angles. Faces with many edges get a grid whose squares
//!   know the few edges that run through them.
//! - Pieces of cylinders and cones between two rulings and two flat cuts, and
//!   pieces of a torus between two circles of each kind, which are what rounding
//!   an edge leaves. All four edges lie in planes, or in the case of a torus in
//!   surfaces that are as simple, and the piece is on one side of each.
//!
//! All other faces are left to the chart. The answers are the same: a point
//! within the tolerance of an edge is on it, and the rest is in or out.

use super::body::{Body, EdgeGeom, EdgeId, Face, VertId};
use crate::bvh::Tree;
use crate::geom::{Curve, Surface};
use crate::math::vec::vec2;
use crate::math::{Frame, Point, Vec2, Vec3};
use smallvec::SmallVec;
use std::cell::Cell;
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

/// Where a point of a surface lies relative to a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    In,
    Out,
    /// On an edge, or within the tolerance of one.
    On,
}

/// What a face keeps to answer questions about points.
#[derive(Debug)]
pub(crate) struct Places {
    region: Region,
    /// The largest gap of an edge, or radius of a vertex that counts as loose.
    pub gap: f64,
    fins: u32,
    /// Searches for edges without a tree.
    asked: AtomicU32,
    edges: OnceLock<Box<Tree>>,
}

impl Places {
    pub fn new(body: &Body, face: &Face) -> Places {
        Places {
            region: Region::new(body, face),
            gap: if body.loose > 0.0 { largest_gap(body, face) } else { 0.0 },
            fins: face.loops.iter().map(|l| l.len()).sum::<usize>() as u32,
            asked: AtomicU32::new(0),
            edges: OnceLock::new(),
        }
    }

    /// Locates a point of the surface, or gives `None` when the chart has to.
    #[inline]
    pub fn locate(&self, p: Point, tol: f64) -> Option<Spot> {
        self.region.locate(p, tol)
    }

    /// Calls `f` for the edges of the face whose box may be closer to `p` than
    /// the square root of `limit`, which `f` may lower.
    pub fn edges_near(
        &self,
        body: &Body,
        face: &Face,
        p: Point,
        limit: &Cell<f64>,
        mut f: impl FnMut(EdgeId),
    ) {
        if self.fins > 8 {
            let tree = self.edges.get().or_else(|| {
                let pays = self.asked.fetch_add(1, Ordering::Relaxed) >= 24;
                pays.then(|| self.edges.get_or_init(|| Box::new(edge_tree(body, face))))
            });
            if let Some(t) = tree {
                return t.near(p, limit, |e| f(EdgeId(e)));
            }
        }
        for fin in face.fins() {
            if body.edge(fin.edge).geom.bbox.dist2(p) <= limit.get() {
                f(fin.edge);
            }
        }
    }
}

fn largest_gap(body: &Body, face: &Face) -> f64 {
    let edges = face.fins().map(|x| body.edge(x.edge));
    let radius = |v: VertId| if v.is_some() { body.vertex(v).slack() } else { 0.0 };
    edges.map(|e| e.geom.gap.max(radius(e.v[0])).max(radius(e.v[1]))).fold(0.0, f64::max)
}

fn edge_tree(body: &Body, face: &Face) -> Tree {
    let boxes = face.fins().map(|x| (body.edge(x.edge).geom.bbox, x.edge.0));
    Tree::new(&boxes.collect::<Vec<_>>())
}

#[derive(Debug)]
enum Region {
    /// The face covers its surface.
    Whole,
    Band(Band),
    Flat(Flat),
    Patch(Patch),
    /// Too intricate for this module.
    Other,
}

impl Region {
    fn new(body: &Body, face: &Face) -> Region {
        let made = match &face.surface {
            Surface::Sphere { .. } | Surface::Torus { .. } if face.loops.is_empty() => {
                Some(Region::Whole)
            }
            Surface::Plane(f) => Flat::new(body, face, f).map(Region::Flat),
            Surface::Cylinder { f, .. } | Surface::Cone { f, .. } => Band::new(body, face, f)
                .map(Region::Band)
                .or_else(|| Patch::new(body, face).map(Region::Patch)),
            Surface::Torus { .. } => Patch::new(body, face).map(Region::Patch),
            _ => None,
        };
        made.unwrap_or(Region::Other)
    }

    #[inline]
    fn locate(&self, p: Point, tol: f64) -> Option<Spot> {
        match self {
            Region::Whole => Some(Spot::In),
            Region::Band(b) => Some(b.locate(p, tol)),
            Region::Flat(f) => f.locate(p, tol),
            Region::Patch(f) => f.locate(p, tol),
            Region::Other => None,
        }
    }
}

/// The part of a cylinder or cone between two circles about its axis, or
/// between a circle and the apex.
#[derive(Debug)]
struct Band {
    o: Point,
    z: Vec3,
    /// Height and radius of the two ends. An apex has radius zero.
    ends: [(f64, f64); 2],
}

impl Band {
    fn new(body: &Body, face: &Face, f: &Frame) -> Option<Band> {
        let mut ends: [(f64, f64); 2] = [(0.0, 0.0); 2];
        let n = face.loops.len();
        for (i, l) in face.loops.iter().enumerate() {
            let ([fin], true) = (&l[..], i < 2) else { return None };
            let e = body.edge(fin.edge);
            let Curve::Circle { f: g, r } = &e.geom.curve else { return None };
            let d = g.o - f.o;
            let z = d.dot(f.z);
            // Circles that are off by less than rounding.
            let slack = 1e-13 * (r + d.norm());
            if !is_whole(e.v, &e.geom)
                || g.z.cross(f.z).norm() * r > slack
                || (d - f.z * z).norm() > slack
            {
                return None;
            }
            ends[i] = (z, *r);
        }
        if n == 1 {
            let apex = face.surface.apex()?;
            ends[1] = ((apex - f.o).dot(f.z), 0.0);
        }
        if ends[0].0 > ends[1].0 {
            ends.swap(0, 1);
        }
        (n > 0 && ends[0].0 < ends[1].0).then_some(Band { o: f.o, z: f.z, ends })
    }

    #[inline]
    fn locate(&self, p: Point, tol: f64) -> Spot {
        let w = p - self.o;
        let z = w.dot(self.z);
        let [(z0, r0), (z1, r1)] = self.ends;
        if (z - z0).min(z1 - z) > tol {
            return Spot::In;
        }
        for (h, r) in [(z0, r0), (z1, r1)] {
            if (z - h).abs() <= tol {
                let d = (w - self.z * z).norm() - r;
                if d * d + (z - h) * (z - h) <= tol * tol {
                    // An apex is a point of the face like any other.
                    return if r > 0.0 { Spot::On } else { Spot::In };
                }
            }
        }
        if z > z0 && z < z1 { Spot::In } else { Spot::Out }
    }
}

/// A piece of a cylinder, cone or torus with four edges.
#[derive(Debug)]
enum Patch {
    /// The side of each plane where `n.p > c`: the plane through both rulings,
    /// and those of the two cuts.
    Cuts([(Vec3, f64); 3]),
    /// Part of a torus.
    Ring {
        o: Point,
        z: Vec3,
        /// Direction from the axis to the middle of the piece, and the cosine of
        /// the angle from there to its two ends.
        mid: Vec3,
        cos: f64,
        /// The line through both ends of the arc of the tube, in the plane of
        /// the distance from the axis and the height: `a rho + b z > c`.
        chord: (f64, f64, f64),
    },
}

impl Patch {
    fn new(body: &Body, face: &Face) -> Option<Patch> {
        let [l] = &face.loops[..] else { return None };
        let frame = face.surface.frame();
        let [a, b, c, d] = l[..] else { return None };
        let g = |x: &super::body::Fin| &*body.edge(x.edge).geom;
        let torus = matches!(face.surface, Surface::Torus { .. });
        // Whether an edge goes along the surface and not around it.
        let along = |g: &EdgeGeom| match &g.curve {
            Curve::Line { .. } => !torus,
            Curve::Circle { f, .. } => torus && f.z.dot(frame.z).abs() < 0.5,
            _ => false,
        };
        let (sides, cuts) = match along(g(&a)) {
            true => ([a, c], [b, d]),
            false => ([b, d], [a, c]),
        };
        let (sides, cuts) = (sides.map(|x| (g(&x), x)), cuts.map(|x| (g(&x), x)));
        if !sides.iter().all(|s| along(s.0)) || cuts.iter().any(|s| along(s.0)) {
            return None;
        }
        let (s, t) = (sides[0].0, sides[1].0);
        let (m, n) = (cuts[0].0.mid(), cuts[1].0.mid());
        // The plane with the given normal through `o`, facing two points.
        let facing = |o: Point, z: Vec3, p: Point, q: Point| {
            let (x, y) = (z.dot(p - o), z.dot(q - o));
            let z = if x > 0.0 { z } else { -z };
            (x * y > 0.0).then_some((z, z.dot(o)))
        };
        let patch = if let Surface::Torus { f, .. } = &face.surface {
            let out = |g: &EdgeGeom| match &g.curve {
                Curve::Circle { f: h, .. } => (h.o - f.o).reject(f.z).try_unit(),
                _ => None,
            };
            let (x, y) = (out(s)?, out(t)?);
            // Square to the difference, on the side of the other two edges.
            let mid = f.z.cross((y - x).try_unit()?);
            let mid = if mid.dot(m - f.o) > 0.0 { mid } else { -mid };
            // The place of the other two circles in the plane of the tube.
            let place = |g: &EdgeGeom| match &g.curve {
                Curve::Circle { f: h, r } if h.z.cross(f.z).norm() < 1e-9 => {
                    Some(vec2(*r, (h.o - f.o).dot(f.z)))
                }
                _ => None,
            };
            let (p, q) = (place(cuts[0].0)?, place(cuts[1].0)?);
            let len = (q - p).norm();
            if len == 0.0 {
                return None;
            }
            let w = s.mid() - f.o;
            let h = w.dot(f.z);
            let w = vec2((w - f.z * h).norm(), h);
            let k = vec2(p.y - q.y, q.x - p.x) * (1.0 / len);
            let k = if k.dot(w - p) > 0.0 { k } else { k * -1.0 };
            Patch::Ring { o: f.o, z: f.z, mid, cos: mid.dot(x), chord: (k.x, k.y, k.dot(p)) }
        } else {
            // Rulings of a cone meet in the apex, those of a cylinder nowhere.
            let across = match face.surface.apex() {
                Some(apex) => (s.mid() - apex).cross(t.mid() - apex),
                None => (t.mid() - s.mid()).cross(frame.z),
            };
            let sides = facing(s.mid(), across.try_unit()?, m, n)?;
            let cut = |g: &EdgeGeom, other: Point| match &g.curve {
                Curve::Circle { f, .. } | Curve::Ellipse { f, .. }
                    if f.z.dot(frame.z).abs() > 1e-3 =>
                {
                    let c = facing(f.o, f.z, s.mid(), t.mid())?;
                    (c.0.dot(other) > c.1).then_some(c)
                }
                _ => None,
            };
            Patch::Cuts([sides, cut(cuts[0].0, n)?, cut(cuts[1].0, m)?])
        };
        // The face must be on the inner side of all edges, and not be what is
        // left around the piece.
        let size = s.bbox.union(t.bbox).diagonal();
        let good = sides.iter().chain(&cuts).all(|(g, fin)| {
            let (p, d) = g.curve.d1(g.mid_param());
            let d = if fin.fwd { d } else { -d };
            let step = body.into_face(face, d, p).unit() * (1e-3 * size);
            let q = face.surface.closest(p + step);
            patch.depth(p).abs() < 1e-9 * (1.0 + size) && patch.depth(q) > 1e-5 * size
        });
        good.then_some(patch)
    }

    /// Positive inside. The distance to any edge is not smaller than this, bar
    /// rounding.
    #[inline]
    fn depth(&self, p: Point) -> f64 {
        match self {
            Patch::Cuts([a, b, c]) => {
                let d = |x: &(Vec3, f64)| p.dot(x.0) - x.1;
                d(a).min(d(b)).min(d(c))
            }
            Patch::Ring { o, z, mid, cos, chord } => {
                let w = p - *o;
                let h = w.dot(*z);
                let rho = (w - *z * h).norm();
                (w.dot(*mid) - cos * rho).min(chord.0 * rho + chord.1 * h - chord.2)
            }
        }
    }

    #[inline]
    fn locate(&self, p: Point, tol: f64) -> Option<Spot> {
        let d = self.depth(p);
        // The chart says whether a point close to one of the planes is close to
        // the edge too.
        match d.abs() > 1.01 * tol + 1e-14 * p.norm() {
            true => Some(if d > 0.0 { Spot::In } else { Spot::Out }),
            false => None,
        }
    }
}

/// Whether an edge closes on itself after one turn.
fn is_whole(v: [VertId; 2], g: &EdgeGeom) -> bool {
    v[0] == v[1] && (g.t1 - g.t0 - TAU).abs() < 1e-9
}

/// A flat face in the coordinates of its plane.
#[derive(Debug)]
struct Flat {
    o: Point,
    x: Vec3,
    y: Vec3,
    sides: Box<[Side]>,
    asked: AtomicU32,
    grid: OnceLock<Option<Box<Grid>>>,
}

/// An edge of a flat face.
#[derive(Debug)]
struct Side {
    /// Ends of the chord. Neighbours have the same numbers for the end they
    /// share. A whole circle or ellipse has none.
    a: Vec2,
    b: Vec2,
    round: Round,
}

#[derive(Debug)]
enum Round {
    /// The chord itself.
    Line {
        len: f64,
    },
    Circle {
        c: Vec2,
        r: f64,
        part: Part,
    },
    Ellipse(Box<Ellipse>),
}

#[derive(Debug)]
struct Ellipse {
    c: Vec2,
    /// Half axes.
    a: Vec2,
    b: Vec2,
    /// Turn the ellipse into the unit circle.
    u: Vec2,
    v: Vec2,
    /// The smaller radius.
    least: f64,
    part: Part,
    g: Arc<EdgeGeom>,
    /// Frame of the face, to go back to space.
    f: Frame,
}

/// The part of a disc that belongs to an edge.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Whole,
    /// Between the chord and the arc, on this side of the chord.
    Left,
    Right,
}

impl Side {
    /// Positive to the left of the chord.
    #[inline]
    fn left(&self, p: Vec2) -> f64 {
        (self.b - self.a).cross(p - self.a)
    }

    /// Whether `p` lies between the chord and the arc.
    #[inline]
    fn in_piece(&self, p: Vec2, left: bool) -> bool {
        let (inside, part) = match &self.round {
            Round::Line { .. } => return false,
            Round::Circle { c, r, part } => ((p - *c).dot(p - *c) < r * r, *part),
            Round::Ellipse(e) => (e.norm2(p) < 1.0, e.part),
        };
        inside && (part == Part::Whole || (part == Part::Left) == left)
    }

    fn whole(&self) -> bool {
        match &self.round {
            Round::Line { .. } => false,
            Round::Circle { part, .. } => *part == Part::Whole,
            Round::Ellipse(e) => e.part == Part::Whole,
        }
    }

    /// Whether `p` is within `tol` of the edge. `left` is that of `p`.
    #[inline]
    fn touches(&self, p: Vec2, left: f64, tol: f64) -> bool {
        let near_end = || {
            let (d, e) = (p - self.a, p - self.b);
            d.dot(d).min(e.dot(e)) <= tol * tol
        };
        match &self.round {
            Round::Line { len } => {
                if left.abs() > tol * len {
                    return false;
                }
                let k = (self.b - self.a).dot(p - self.a);
                (k >= 0.0 && k <= len * len) || near_end()
            }
            Round::Circle { c, r, part } => {
                let w = p - *c;
                let d2 = w.dot(w);
                if (d2 - r * r).abs() > 1.01 * tol * (2.0 * r + tol) {
                    return false;
                }
                let rho = d2.sqrt();
                if *part == Part::Whole {
                    return (rho - r).abs() <= tol;
                }
                // Next to an end `p` can be on another side of the chord than the
                // closest point of the circle.
                let on_arc = (*part == Part::Left) == (self.left(*c + w * (r / rho)) > 0.0);
                (on_arc && (rho - r).abs() <= tol) || near_end()
            }
            Round::Ellipse(e) => {
                (e.norm2(p).sqrt() - 1.0).abs() * e.least <= tol
                    && e.g.nearest(e.f.o + e.f.x * p.x + e.f.y * p.y).1 <= tol
            }
        }
    }

    /// A box around the edge.
    fn bounds(&self) -> (Vec2, Vec2) {
        let (c, x, y, part) = match &self.round {
            Round::Line { .. } => return (least(self.a, self.b), most(self.a, self.b)),
            Round::Circle { c, r, part } => (*c, vec2(*r, 0.0), vec2(0.0, *r), *part),
            Round::Ellipse(e) => (e.c, e.a, e.b, e.part),
        };
        let mut all: SmallVec<[Vec2; 6]> = SmallVec::new();
        if part != Part::Whole {
            all.extend([self.a, self.b]);
        }
        // Where the whole curve reaches farthest along x and along y.
        for (i, j) in [(x.x, y.x), (x.y, y.y)] {
            let k = 1.0 / (i * i + j * j).sqrt();
            let d = x * (i * k) + y * (j * k);
            for q in [c + d, c - d] {
                if part == Part::Whole || (part == Part::Left) == (self.left(q) > 0.0) {
                    all.push(q);
                }
            }
        }
        all.iter().fold((all[0], all[0]), |b, &q| (least(b.0, q), most(b.1, q)))
    }

    /// False when the edge surely stays out of the square about `c` with sides
    /// of twice `reach`.
    fn may_enter(&self, c: Vec2, reach: f64) -> bool {
        let d = self.b - self.a;
        let (left, slack) = (self.left(c), reach * (d.x.abs() + d.y.abs()));
        match &self.round {
            Round::Line { .. } => left.abs() <= slack,
            Round::Circle { c: o, r, part } => {
                let (x, y) = ((c.x - o.x).abs(), (c.y - o.y).abs());
                let far = vec2(x + reach, y + reach);
                let near = vec2((x - reach).max(0.0), (y - reach).max(0.0));
                far.dot(far) >= r * r
                    && near.dot(near) <= r * r
                    && match part {
                        Part::Whole => true,
                        Part::Left => left >= -slack,
                        Part::Right => left <= slack,
                    }
            }
            Round::Ellipse(_) => true,
        }
    }
}

impl Ellipse {
    #[inline]
    fn norm2(&self, p: Vec2) -> f64 {
        let w = p - self.c;
        let (x, y) = (w.dot(self.u), w.dot(self.v));
        x * x + y * y
    }
}

fn least(a: Vec2, b: Vec2) -> Vec2 {
    vec2(a.x.min(b.x), a.y.min(b.y))
}
fn most(a: Vec2, b: Vec2) -> Vec2 {
    vec2(a.x.max(b.x), a.y.max(b.y))
}

/// Faces with more edges than this get a grid.
const FEW: usize = 10;

impl Flat {
    fn new(body: &Body, face: &Face, f: &Frame) -> Option<Flat> {
        let mut sides = Vec::with_capacity(face.loops.iter().map(|l| l.len()).sum());
        let flat = |p: Vec3| vec2(p.dot(f.x), p.dot(f.y));
        for fin in face.fins() {
            let e = body.edge(fin.edge);
            let g = &e.geom;
            let whole = is_whole(e.v, g);
            if !whole && (e.v[0].is_none() || e.v[0] == e.v[1]) {
                return None;
            }
            // The chords run from vertex to vertex. The edge itself may end a
            // little off, and that must not be enough to matter.
            let off = |v: VertId, p: Point| body.vertex(v).p.dist(p) > 5e-10;
            if !whole && (off(e.v[0], g.start()) || off(e.v[1], g.end())) {
                return None;
            }
            let end =
                |v: VertId| if whole { Vec2::default() } else { flat(body.vertex(v).p - f.o) };
            let (a, b) = (end(e.v[0]), end(e.v[1]));
            // The curve runs around its own z axis to the left.
            let part = |h: &Frame| match h.z.dot(f.z) > 0.0 {
                _ if whole => Part::Whole,
                true => Part::Right,
                false => Part::Left,
            };
            let round = match &g.curve {
                Curve::Line { .. } => Round::Line { len: (b - a).norm() },
                Curve::Circle { f: h, r } if h.z.cross(f.z).norm2() < 1e-20 => {
                    Round::Circle { c: flat(h.o - f.o), r: *r, part: part(h) }
                }
                Curve::Ellipse { f: h, a: ra, b: rb } if h.z.cross(f.z).norm2() < 1e-20 => {
                    Round::Ellipse(Box::new(Ellipse {
                        c: flat(h.o - f.o),
                        a: flat(h.x) * *ra,
                        b: flat(h.y) * *rb,
                        u: flat(h.x) * (1.0 / ra),
                        v: flat(h.y) * (1.0 / rb),
                        least: ra.min(*rb),
                        part: part(h),
                        g: g.clone(),
                        f: *f,
                    }))
                }
                _ => return None,
            };
            sides.push(Side { a, b, round });
        }
        if sides.is_empty() {
            return None;
        }
        Some(Flat {
            o: f.o,
            x: f.x,
            y: f.y,
            sides: sides.into(),
            asked: AtomicU32::new(0),
            grid: OnceLock::new(),
        })
    }

    #[inline]
    fn locate(&self, p: Point, tol: f64) -> Option<Spot> {
        let w = p - self.o;
        let q = vec2(w.dot(self.x), w.dot(self.y));
        if self.sides.len() > FEW {
            if let Some(Some(g)) = self.grid.get() {
                return g.locate(&self.sides, q, tol);
            }
            if self.asked.fetch_add(1, Ordering::Relaxed) > 24
                && let Some(g) = self.grid.get_or_init(|| Grid::new(&self.sides).map(Box::new))
            {
                return g.locate(&self.sides, q, tol);
            }
        }
        let mut inside = false;
        for s in &self.sides {
            let left = s.left(q);
            if s.touches(q, left, tol) {
                return Some(Spot::On);
            }
            // The half line towards positive x crosses the chord.
            let up = s.b.y > q.y;
            inside ^= (s.a.y > q.y) != up && (left > 0.0) == up;
            inside ^= s.in_piece(q, left > 0.0);
        }
        Some(if inside { Spot::In } else { Spot::Out })
    }
}

/// Squares over a flat face. Each knows the edges that run through it and
/// whether one point of it is inside.
#[derive(Debug)]
struct Grid {
    lo: Vec2,
    hi: Vec2,
    /// Squares per unit of length, and their size.
    k: f64,
    h: f64,
    nx: u32,
    ny: u32,
    /// The lists are good up to this tolerance.
    room: f64,
    /// For each square, where its list ends, and [`INSIDE`] and [`UNSURE`].
    cells: Box<[u32]>,
    list: Box<[u32]>,
}

/// The test point of the square is inside the face.
const INSIDE: u32 = 1 << 31;
/// The test point is too close to an edge.
const UNSURE: u32 = 1 << 30;
const END: u32 = UNSURE - 1;

impl Grid {
    fn new(sides: &[Side]) -> Option<Grid> {
        let bounds: Vec<(Vec2, Vec2)> = sides.iter().map(Side::bounds).collect();
        let (mut lo, mut hi) = bounds[0];
        for b in &bounds {
            (lo, hi) = (least(lo, b.0), most(hi, b.1));
        }
        let size = hi - lo;
        let longest = size.x.max(size.y);
        // Two squares for each edge, but no more than 1024 in a row.
        let h = (size.x * size.y / (2.0 * sides.len() as f64)).sqrt().max(longest / 1024.0);
        if !(h > 0.0 && h.is_finite()) {
            return None;
        }
        let room = 1e-3 * h;
        let (lo, hi) = (lo - vec2(room, room), hi + vec2(room, room));
        let n = |s: f64| ((s + 2.0 * room) / h).ceil().max(1.0) as u32;
        let (nx, ny) = (n(size.x), n(size.y));
        let mut g = Grid {
            lo,
            hi,
            k: 1.0 / h,
            h,
            nx,
            ny,
            room,
            cells: Box::default(),
            list: Box::default(),
        };
        // Pairs of square and edge.
        let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(4 * sides.len());
        let reach = 0.5 * h + 2.0 * room;
        for (i, (s, b)) in sides.iter().zip(&bounds).enumerate() {
            let slack = vec2(2.0 * room, 2.0 * room);
            let ((x0, y0), (x1, y1)) = (g.square(b.0 - slack), g.square(b.1 + slack));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if s.may_enter(g.corner(x, y) + vec2(0.5 * h, 0.5 * h), reach) {
                        pairs.push((y * nx + x, i as u32));
                    }
                }
            }
        }
        if pairs.len() >= END as usize {
            return None;
        }
        pairs.sort_unstable();
        // Test points inside a chord or piece, as changes along each row.
        let mut odd = vec![false; (nx * ny) as usize];
        for (s, b) in sides.iter().zip(&bounds) {
            for y in g.square(b.0).1..=g.square(b.1).1 {
                let q = g.test_point(0, y);
                let row = (y * nx) as usize;
                if (s.a.y > q.y) != (s.b.y > q.y) {
                    let up = s.b.y > q.y;
                    let left = |x: &u32| (s.left(g.test_point(*x, y)) > 0.0) == up;
                    // Squares to the left of the chord come first in the row.
                    let (mut from, mut to) = (0, nx);
                    while from < to {
                        let m = (from + to) / 2;
                        if left(&m) { from = m + 1 } else { to = m }
                    }
                    if from > 0 {
                        // Spread to the start of the row below.
                        odd[row + from as usize - 1] ^= true;
                    }
                }
            }
        }
        for row in odd.chunks_mut(nx as usize) {
            let mut now = false;
            for x in row.iter_mut().rev() {
                now ^= *x;
                *x = now;
            }
        }
        for (s, b) in sides.iter().zip(&bounds) {
            if matches!(s.round, Round::Line { .. }) {
                continue;
            }
            let ((x0, y0), (x1, y1)) = (g.square(b.0), g.square(b.1));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let q = g.test_point(x, y);
                    odd[(y * nx + x) as usize] ^= s.in_piece(q, s.left(q) > 0.0);
                }
            }
        }
        let mut cells = Vec::with_capacity(odd.len());
        let mut at = 0;
        for (c, odd) in odd.iter().enumerate() {
            let q = g.test_point(c as u32 % nx, c as u32 / nx);
            let mut flags = if *odd { INSIDE } else { 0 };
            while at < pairs.len() && pairs[at].0 == c as u32 {
                let s = &sides[pairs[at].1 as usize];
                if s.touches(q, s.left(q), 1e-9 * h) {
                    flags |= UNSURE;
                }
                at += 1;
            }
            cells.push(at as u32 | flags);
        }
        g.cells = cells.into();
        g.list = pairs.iter().map(|p| p.1).collect();
        Some(g)
    }

    /// The square that holds a point, or the closest one.
    #[inline]
    fn square(&self, p: Vec2) -> (u32, u32) {
        let q = p - self.lo;
        // Negative numbers become zero.
        (((q.x * self.k) as u32).min(self.nx - 1), ((q.y * self.k) as u32).min(self.ny - 1))
    }
    fn corner(&self, x: u32, y: u32) -> Vec2 {
        self.lo + vec2(x as f64, y as f64) * self.h
    }
    /// A point off the middle, so that it misses the edges of parts that are
    /// lined up with the grid.
    #[inline]
    fn test_point(&self, x: u32, y: u32) -> Vec2 {
        self.lo + vec2(x as f64 + 0.4637, y as f64 + 0.5419) * self.h
    }

    #[inline]
    fn locate(&self, sides: &[Side], p: Vec2, tol: f64) -> Option<Spot> {
        if tol > self.room {
            return None;
        }
        if !(p.x >= self.lo.x && p.x <= self.hi.x && p.y >= self.lo.y && p.y <= self.hi.y) {
            return Some(Spot::Out);
        }
        let (x, y) = self.square(p);
        let c = (y * self.nx + x) as usize;
        let from = if c == 0 { 0 } else { self.cells[c - 1] & END };
        let cell = self.cells[c];
        let mut inside = cell & INSIDE != 0;
        let list = &self.list[from as usize..(cell & END) as usize];
        if list.is_empty() {
            return Some(if inside { Spot::In } else { Spot::Out });
        }
        if cell & UNSURE != 0 {
            return None;
        }
        // Go straight to the test point and count what is crossed on the way.
        let q = self.test_point(x, y);
        let way = q - p;
        for &i in list {
            let s = &sides[i as usize];
            let (l, m) = (s.left(p), s.left(q));
            if s.touches(p, l, tol) {
                return Some(Spot::On);
            }
            if !s.whole() {
                let crossed = (l > 0.0) != (m > 0.0)
                    && (way.cross(s.a - p) > 0.0) != (way.cross(s.b - p) > 0.0);
                inside ^= crossed;
            }
            inside ^= s.in_piece(p, l > 0.0) != s.in_piece(q, m > 0.0);
        }
        Some(if inside { Spot::In } else { Spot::Out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::vec::vec3;
    use crate::query::tests::{plate, random_bodies};
    use crate::topo::Loc;

    /// Rounded pieces as they come from rounding an edge.
    fn pieces() -> Vec<Body> {
        use crate::boolean::{intersect, subtract};
        use crate::primitives::*;
        let f = Frame::from_zx(vec3(0.3, 0.1, -0.2), vec3(0.2, -0.3, 1.0), vec3(1.0, 0.4, 0.0));
        let tilt = Frame::from_zx(f.o + f.z * 2.5, f.z + f.x * 0.4 - f.y * 0.2, f.x);
        let slab = |f: &Frame, a: f64, b: f64, size: f64| {
            block(&f.at(f.o + f.z * a - (f.x + f.y) * size), vec3(2.0 * size, 2.0 * size, b - a))
        };
        // The far side of a plane along the axis, turned about it.
        let half = |turn: f64, off: f64| {
            let (s, c) = crate::math::sin_cos(turn);
            let (x, y) = (f.x * c + f.y * s, f.y * c - f.x * s);
            let g = Frame { o: f.o + y * off - x * 20.0 - f.z * 20.0, x, y, z: f.z };
            block(&g, vec3(40.0, 40.0, 40.0))
        };
        let mut out = Vec::new();
        for round in [cylinder(&f, 1.5, 4.0), cone(&f, 2.5, 0.8, 4.0), torus(&f, 3.0, 0.9)] {
            for (a, b, big) in
                [(0.3, 1.2, false), (0.3, 1.2, true), (-0.6, -0.2, false), (1.1, 4.0, true)]
            {
                let (x, y) = (half(a, 0.0), half(b, 0.0));
                let part = if big { subtract(&round, &x) } else { intersect(&round, &x) };
                let Ok(part) = part.and_then(|p| subtract(&p, &y)) else { continue };
                out.extend(subtract(&part, &slab(&tilt, 0.0, 9.0, 20.0)));
                // Level cuts through a torus leave circles about its axis.
                out.extend(intersect(&part, &slab(&f, 0.2, 0.7, 20.0)));
                out.push(part);
            }
        }
        out.retain(|b| !b.is_empty());
        out
    }

    #[test]
    fn regions_and_charts_agree() {
        let mut r = Rng::new(41);
        let mut kinds = [0; 5];
        let mut spots = [0; 3];
        let bodies = random_bodies(6, 25);
        for b in bodies.iter().chain(&pieces()).chain([&plate(6)]) {
            for (id, f) in b.faces() {
                let kind = match &b.places(f).region {
                    Region::Whole => 0,
                    Region::Band(_) => 1,
                    Region::Flat(_) => 2,
                    Region::Patch(_) => 3,
                    Region::Other => 4,
                };
                kinds[kind] += 1;
                let bb = b.face_bbox(id).grow(0.05 * b.face_bbox(id).diagonal());
                let s = bb.size();
                let mut points: Vec<Point> = (0..60)
                    .map(|_| bb.min + vec3(s.x * r.unit(), s.y * r.unit(), s.z * r.unit()))
                    .collect();
                for fin in f.fins().take(60) {
                    let g = &b.edge(fin.edge).geom;
                    for k in 0..12 {
                        let t = if k < 3 { g.t0 } else { g.t0 + (g.t1 - g.t0) * r.unit() };
                        let v = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
                        let away = [0.0, 3e-9, 2e-7, 1e-6, 1e-4, 0.03][k % 6];
                        points.push(g.curve.eval(t) + v * away);
                    }
                }
                for p in points {
                    let p = f.surface.closest(p);
                    for tol in [1e-9, 1e-7, 1e-5] {
                        let want = match b.chart(id).locate(p, tol) {
                            Loc::In => Spot::In,
                            Loc::Out => Spot::Out,
                            Loc::On { .. } => Spot::On,
                        };
                        let got = b.locate(id, p, tol);
                        // The ends of edges are off their vertex by a little.
                        if got != want {
                            let edges = f.fins().map(|x| b.edge(x.edge).geom.nearest(p).1);
                            let d = edges.fold(f64::INFINITY, f64::min);
                            assert!((d - tol).abs() < 1e-9, "{p:?} {tol} {d} {got:?} {want:?}");
                        }
                        spots[want as usize] += 1;
                    }
                }
            }
        }
        assert!(kinds[0] > 0 && kinds[1..].iter().all(|&n| n >= 20), "{kinds:?}");
        assert!(spots.iter().all(|&n| n > 10_000), "{spots:?}");
    }
}
