//! Quick point location in a face.
//!
//! A [`Chart`](super::Chart) can locate a point in any face, but it works with
//! angles and goes through whole loops. Two kinds of face make up most of most
//! bodies and need neither:
//!
//! - Faces between circles about one axis, such as the wall of a hole. The
//!   height along the axis decides.
//! - Flat faces bounded by lines, circles and ellipses. An arc is its chord and
//!   the piece of the disc between the two. A point is inside when it is on the
//!   inner side of an odd number of chords and pieces, so every test is a sign
//!   and there are no angles. Faces with many edges get a grid whose squares
//!   know the few edges that run through them.
//!
//! All other faces are left to the chart. The answers are the same: a point
//! within the tolerance of an edge is on it, and the rest is in or out.

use super::body::{Body, EdgeGeom, Face, VertId};
use crate::geom::{Curve, Surface};
use crate::math::vec::vec2;
use crate::math::{Frame, Point, Vec2, Vec3};
use smallvec::SmallVec;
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

#[derive(Debug)]
pub(crate) enum Region {
    /// The face covers its surface.
    Whole,
    Band(Band),
    Flat(Flat),
    /// Too intricate for this module.
    Other,
}

impl Region {
    pub fn new(body: &Body, face: &Face) -> Region {
        let made = match &face.surface {
            Surface::Sphere { .. } | Surface::Torus { .. } if face.loops.is_empty() => {
                Some(Region::Whole)
            }
            Surface::Plane(f) => Flat::new(body, face, f).map(Region::Flat),
            Surface::Cylinder { f, .. } | Surface::Cone { f, .. } => {
                Band::new(body, face, f).map(Region::Band)
            }
            _ => None,
        };
        made.unwrap_or(Region::Other)
    }

    /// Locates a point of the surface, or gives `None` when the chart has to.
    #[inline]
    pub fn locate(&self, p: Point, tol: f64) -> Option<Spot> {
        match self {
            Region::Whole => Some(Spot::In),
            Region::Band(b) => Some(b.locate(p, tol)),
            Region::Flat(f) => f.locate(p, tol),
            Region::Other => None,
        }
    }
}

/// The part of a cylinder or cone between two circles about its axis, or
/// between a circle and the apex.
#[derive(Debug)]
pub(crate) struct Band {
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

/// Whether an edge closes on itself after one turn.
fn is_whole(v: [VertId; 2], g: &EdgeGeom) -> bool {
    v[0] == v[1] && (g.t1 - g.t0 - TAU).abs() < 1e-9
}

/// A flat face in the coordinates of its plane.
#[derive(Debug)]
pub(crate) struct Flat {
    o: Point,
    x: Vec3,
    y: Vec3,
    sides: Box<[Side]>,
    asked: AtomicU32,
    grid: OnceLock<Option<Grid>>,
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
    Line { len: f64 },
    Circle { c: Vec2, r: f64, part: Part },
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
                let d2 = (p - *c).dot(p - *c);
                if (d2 - r * r).abs() > 1.01 * tol * (2.0 * r + tol) {
                    return false;
                }
                let on_arc = *part == Part::Whole || (*part == Part::Left) == (left > 0.0);
                (on_arc && (d2.sqrt() - r).abs() <= tol) || (*part != Part::Whole && near_end())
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
            let end = |v: VertId| if whole { Vec2::default() } else { flat(body.vertex(v).p - f.o) };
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
                && let Some(g) = self.grid.get_or_init(|| Grid::new(&self.sides))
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
