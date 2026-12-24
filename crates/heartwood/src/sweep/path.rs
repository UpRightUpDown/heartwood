//! Paths of lines and arcs in space.

use super::profile::EXACT;
use crate::TOL;
use crate::math::{Frame, Point, Transform, Vec3, atan2};
use std::f64::consts::TAU;
use std::fmt;

/// Why a path cannot be used. Pieces count from zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathError {
    /// The path has no pieces.
    Empty,
    /// The piece has no length, or a coordinate that is not finite.
    BadPiece(u32),
    /// No arc fits the piece: its points lie on a line, its ends are not at the
    /// same distance from the centre, or nothing comes before a tangent arc.
    BadArc(u32),
    /// The path was closed before.
    Closed,
    /// There is no room for a bend at this point of a rounded path.
    NoRoom(u32),
    /// The path does not start in the plane of the profile and square to it.
    NotSquare,
    /// The piece starts at an angle to the one before it, and one of them is an
    /// arc. Only lines can meet at an angle.
    Kink(u32),
    /// The piece turns straight back at its start.
    TurnsBack(u32),
    /// The profile reaches across the axis of this bend.
    TooTight(u32),
    /// The piece is so short that the mitred cuts at its ends cross.
    TooShort(u32),
    /// The sweep would run into itself at these two pieces.
    Contact(u32, u32),
    /// The profile comes back turned when it gets around a closed path.
    Twisted,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            PathError::Empty => write!(f, "the path is empty"),
            PathError::BadPiece(i) => write!(f, "piece {i} of the path has no length"),
            PathError::BadArc(i) => write!(f, "no arc fits piece {i} of the path"),
            PathError::Closed => write!(f, "the path goes on after it was closed"),
            PathError::NoRoom(i) => write!(f, "there is no room for the bend at point {i}"),
            PathError::NotSquare => {
                write!(f, "the path does not start in the profile's plane and square to it")
            }
            PathError::Kink(i) => {
                write!(
                    f,
                    "piece {i} of the path meets the one before at an angle, and one is an arc"
                )
            }
            PathError::TurnsBack(i) => write!(f, "the path turns back at the start of piece {i}"),
            PathError::TooTight(i) => write!(f, "piece {i} bends too tightly for the profile"),
            PathError::TooShort(i) => write!(f, "piece {i} is too short for the cuts at its ends"),
            PathError::Contact(i, j) => {
                write!(f, "the sweep runs into itself at pieces {i} and {j}")
            }
            PathError::Twisted => write!(f, "the profile comes back turned around a closed path"),
        }
    }
}
impl std::error::Error for PathError {}

/// A turn about the line through `c` along the unit vector `axis`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bend {
    pub c: Point,
    pub axis: Vec3,
    pub angle: f64,
}

/// A line, or an arc when there is a bend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Piece {
    pub a: Point,
    pub b: Point,
    pub bend: Option<Bend>,
}

impl Piece {
    fn line(a: Point, b: Point) -> Piece {
        Piece { a, b, bend: None }
    }

    /// The arc from `a` to `b` about a centre given up to `TOL`, right-handed
    /// about `axis`. Equal ends give a whole circle.
    fn arc(a: Point, b: Point, c: Point, axis: Vec3) -> Option<Piece> {
        let axis = axis.try_unit()?;
        let (ra, rb) = (a.dist(c), b.dist(c));
        if !((ra - rb).abs() <= TOL && ra.min(rb) > TOL && (a - c).dot(axis).abs() <= TOL) {
            return None;
        }
        let l = a.dist(b);
        if l <= TOL {
            let c = c + axis * (a - c).dot(axis);
            return Some(Piece { a, b: a, bend: Some(Bend { c, axis, angle: TAU }) });
        }
        // Make the ends exact: both square to the axis and equally far.
        let u = (b - a) / l;
        let axis = axis.reject(u).try_unit()?;
        let c = c - u * (c - a.lerp(b, 0.5)).dot(u) + axis * (a - c).dot(axis);
        let (p, q) = (a - c, b - c);
        let t = atan2(p.cross(q).dot(axis), p.dot(q));
        let angle = if t <= 0.0 { t + TAU } else { t };
        Some(Piece { a, b, bend: Some(Bend { c, axis, angle }) })
    }

    pub fn length(&self) -> f64 {
        match &self.bend {
            None => self.a.dist(self.b),
            Some(b) => self.a.dist(b.c) * b.angle,
        }
    }

    /// Direction of travel at the start and at the end.
    pub fn directions(&self) -> (Vec3, Vec3) {
        match &self.bend {
            None => {
                let d = (self.b - self.a).unit();
                (d, d)
            }
            Some(b) => {
                let at = |p: Point| b.axis.cross(p - b.c).unit();
                (at(self.a), at(self.b))
            }
        }
    }

    /// The frame that gets to `f` when it is taken along the piece from its start
    /// to the point `p` on it.
    pub fn back_to_start(&self, p: Point, f: &Frame) -> Frame {
        let back = match &self.bend {
            _ if p == self.a => return *f,
            None => Transform::translate(self.a - p),
            Some(b) => {
                let (x, y) = (p - b.c, self.a - b.c);
                let t = atan2(x.cross(y).dot(b.axis), x.dot(y));
                Transform::rotate(b.c, b.axis, t)
            }
        };
        Frame { o: back.point(f.o), x: back.dir(f.x), y: back.dir(f.y), z: back.dir(f.z) }
    }

    /// The piece from one fraction of its length to another.
    pub fn part(&self, from: f64, to: f64) -> Piece {
        let Some(b) = &self.bend else {
            return Piece::line(self.a.lerp(self.b, from), self.a.lerp(self.b, to));
        };
        let x = self.a - b.c;
        let y = b.axis.cross(x);
        let at = |k: f64| {
            let (s, c) = crate::math::sin_cos(b.angle * k);
            b.c + x * c + y * s
        };
        let bend = Bend { angle: b.angle * (to - from), ..*b };
        Piece { a: at(from), b: at(to), bend: Some(bend) }
    }
}

/// A path of lines and circular arcs.
///
/// ```
/// use heartwood::math::Vec3;
/// use heartwood::math::vec::vec3;
/// use heartwood::sweep::{Path, Profile, pipe};
///
/// let mut path = Path::start(Vec3::ZERO);
/// path.line_to(vec3(50.0, 0.0, 0.0)).tangent_arc_to(vec3(70.0, 20.0, 0.0));
/// let tube = Profile::on(path.start_frame())
///     .circle((0.0, 0.0), 5.0)
///     .circle((0.0, 0.0), 4.0)
///     .build()?;
/// let body = pipe(&tube, &path)?;
/// assert_eq!(body.face_count(), 6);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct Path {
    start: Point,
    pieces: Vec<Piece>,
    closed: bool,
    error: Option<PathError>,
}

impl Path {
    pub fn start(p: Point) -> Path {
        Path { start: p, pieces: Vec::new(), closed: false, error: None }
    }

    /// Lines between the points, with an arc of the given radius at every point
    /// between the first and the last. A radius of zero leaves the corners sharp.
    pub fn rounded(points: &[Point], radius: f64) -> Path {
        let mut path = Path::start(points.first().copied().unwrap_or_default());
        for (i, w) in points.windows(3).enumerate() {
            let (d, e) = ((w[1] - w[0]).unit(), (w[2] - w[1]).unit());
            let turn = d.cross(e);
            if radius == 0.0 || turn.norm() <= 1e-9 && d.dot(e) > 0.0 {
                path.line_to(w[1]);
                continue;
            }
            // The bend takes this much of both lines.
            let cut = radius * libm::tan(0.5 * d.angle(e));
            let from = w[1] - d * cut;
            let room = (from - path.end()).dot(d);
            if !(radius > 0.0 && room >= -EXACT && cut <= w[1].dist(w[2]) + EXACT) {
                path.error.get_or_insert(PathError::NoRoom(i as u32 + 1));
                return path;
            }
            if room > TOL {
                path.line_to(from);
            }
            let c = path.end() + turn.unit().cross(d) * radius;
            path.push(|_, a| Piece::arc(a, w[1] + e * cut, c, turn));
        }
        if points.len() > 1 && path.end().dist(points[points.len() - 1]) > TOL {
            path.line_to(points[points.len() - 1]);
        }
        path
    }

    pub(super) fn start_point(&self) -> Point {
        self.start
    }

    /// Where the path has got to.
    pub fn end(&self) -> Point {
        self.pieces.last().map_or(self.start, |p| p.b)
    }

    /// A frame at the start of the path with `z` along it, for drawing the
    /// profile on. Without any pieces it is the world frame moved there.
    pub fn start_frame(&self) -> Frame {
        match self.pieces.first() {
            Some(p) => Frame::from_z(self.start, p.directions().0),
            None => Frame::WORLD.at(self.start),
        }
    }

    pub fn length(&self) -> f64 {
        self.pieces.iter().map(|p| p.length()).sum()
    }

    fn push(&mut self, make: impl FnOnce(&Path, Point) -> Option<Piece>) -> &mut Self {
        let i = self.pieces.len() as u32;
        let new = match make(self, self.end()) {
            _ if self.error.is_some() => return self,
            _ if self.closed => Err(PathError::Closed),
            None => Err(PathError::BadArc(i)),
            Some(p) if !(p.length() > TOL && p.length().is_finite()) => Err(PathError::BadPiece(i)),
            Some(p) => Ok(p),
        };
        match new {
            Ok(p) => self.pieces.push(p),
            Err(e) => self.error = Some(e),
        }
        self
    }

    pub fn line_to(&mut self, p: Point) -> &mut Self {
        self.push(|_, a| Some(Piece::line(a, p)))
    }

    /// Adds the arc to `end` that passes through `mid`.
    pub fn arc_through(&mut self, mid: Point, end: Point) -> &mut Self {
        self.push(|_, a| {
            let (d, e) = (mid - a, end - a);
            let n = d.cross(e);
            if n.norm() <= EXACT * e.norm() {
                return None;
            }
            let c = n.cross(d) * e.norm2() + e.cross(n) * d.norm2();
            Piece::arc(a, end, a + c / (2.0 * n.norm2()), n)
        })
    }

    /// Adds the arc to `end` that goes on in the direction of the piece before
    /// it. It is a line when `end` lies straight ahead.
    pub fn tangent_arc_to(&mut self, end: Point) -> &mut Self {
        self.push(|path, a| {
            let t = path.pieces.last()?.directions().1;
            let e = end - a;
            let side = e.reject(t);
            let off = side.norm();
            if off <= EXACT {
                return (e.dot(t) > 0.0).then(|| Piece::line(a, end));
            }
            let c = a + side * (e.norm2() / (2.0 * off * off));
            Piece::arc(a, end, c, t.cross(side))
        })
    }

    /// Joins the end of the path to its start, with a line unless they meet
    /// already.
    pub fn close(&mut self) -> &mut Self {
        if self.pieces.is_empty() {
            self.error.get_or_insert(PathError::Empty);
            return self;
        }
        if self.end().dist(self.start) > TOL {
            self.line_to(self.start);
        } else if self.end() != self.start {
            let start = self.start;
            let last = self.pieces.pop().unwrap();
            self.push(|_, a| match last.bend {
                None => Some(Piece::line(a, start)),
                Some(b) => Piece::arc(a, start, b.c, b.axis),
            });
        }
        self.closed = true;
        self
    }

    /// The pieces, with neighbours on one line or circle made into one, and
    /// whether the path is closed. Every piece comes with its number in the path
    /// as it was drawn.
    pub(super) fn pieces(&self) -> Result<(Vec<(Piece, u32)>, bool), PathError> {
        if let Some(e) = self.error {
            return Err(e);
        }
        let mut out: Vec<(Piece, u32)> = Vec::with_capacity(self.pieces.len());
        for (i, p) in self.pieces.iter().enumerate() {
            match out.last_mut().and_then(|last| Some((joined(&last.0, p)?, last))) {
                Some((both, last)) => last.0 = both,
                None => out.push((*p, i as u32)),
            }
        }
        while self.closed && out.len() > 1 {
            let Some(p) = joined(&out[out.len() - 1].0, &out[0].0) else { break };
            out[0].0 = p;
            out.pop();
        }
        if out.is_empty() {
            return Err(PathError::Empty);
        }
        Ok((out, self.closed))
    }
}

/// Two pieces that follow each other as one, if they are on one line or circle.
fn joined(p: &Piece, q: &Piece) -> Option<Piece> {
    match (&p.bend, &q.bend) {
        (None, None) => {
            let d = q.b - p.a;
            let (e, f) = (p.b - p.a, q.b - q.a);
            let on = e.dot(d) > 0.0 && f.dot(d) > 0.0 && e.cross(d).norm() <= EXACT * d.norm();
            on.then(|| Piece::line(p.a, q.b))
        }
        (Some(b), Some(d)) => {
            let r = p.a.dist(b.c);
            let same = b.c.dist(d.c) <= EXACT
                && (r - q.a.dist(d.c)).abs() <= EXACT
                && (b.axis - d.axis).norm() * r <= EXACT
                && b.angle + d.angle <= TAU + 1e-6;
            same.then(|| Piece::arc(p.a, q.b, b.c, b.axis)).flatten()
        }
        _ => None,
    }
}
