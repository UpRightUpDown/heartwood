//! Paths of lines, arcs and free-form curves in space.

use super::motion;
use super::profile::{EXACT, SegmentId, Shape};
use super::run::Run;
use super::spline::{self, SMOOTH};
use super::tangent;
use crate::TOL;
use crate::geom::nurbs::{Hom, NurbsCurve, NurbsError, Spacing};
use crate::math::{Aabb, Frame, Point, Transform, Vec3, atan2};
use std::f64::consts::TAU;
use std::fmt;
use std::sync::Arc;

/// Why a path cannot be used. Pieces count from zero.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PathError {
    /// The path has no pieces.
    Empty,
    /// The piece has no length, a coordinate that is not finite, or one that is
    /// far beyond [`REACH`](crate::REACH). A free-form piece may also have too few
    /// points, start somewhere else, or come to a stop at one of its ends.
    BadPiece(u32),
    /// No arc fits the piece: its points lie on a line, its ends are not at the
    /// same distance from the centre, or nothing comes before a tangent arc.
    BadArc(u32),
    /// The path was closed before.
    Closed,
    /// The path comes back to within [`TOL`] of its start, but
    /// [`close`](Path::close) was not called. Without it the path has two ends, and
    /// they would be in the same place.
    NotClosed,
    /// There is no room for a bend at this point of a rounded path.
    NoRoom(u32),
    /// The path does not start in the plane of the profile and square to it.
    NotSquare,
    /// The piece starts at this angle in radians to the one before it, and there can be
    /// no corner. Two lines can have one, and so can an arc with a line or an arc in its
    /// own plane, but only where the profile does not turn or grow on the way. An angle
    /// that comes from rounding a drawing is taken out if that moves the path by less
    /// than [`TOL`].
    Kink(u32, f64),
    /// The piece turns straight back at its start.
    TurnsBack(u32),
    /// The profile reaches across the axis of this bend, so that a part of it
    /// would move backwards.
    TooTight(u32),
    /// The piece is so short that the mitred cuts at its ends cross, or that some of
    /// the profile moves by no more than [`TOL`] on it.
    TooShort(u32),
    /// The sweep would run into itself at these two pieces, or come closer to itself
    /// than about [`TOL`].
    Contact(u32, u32),
    /// It could not be shown that the sweep stays clear of itself at these two pieces.
    /// The search found no contact, but it ended before it had looked at everything.
    /// Next to lines and arcs that happens when the walls come closer than about a five
    /// thousandth of the size of the profile.
    NotProved(u32, u32),
    /// The profile comes back turned when it gets around a closed path with
    /// corners.
    Twisted,
    /// The curve stops within this piece, or turns on the spot.
    Stops(u32),
    /// This piece runs along the direction that the profile should stay upright
    /// to.
    AlongGuide(u32),
    /// The twist is not finite, is not a whole number of turns on a closed path,
    /// or was asked for together with another way of turning.
    BadTwist,
    /// The scale at the end is not a positive number, or not one on a closed
    /// path.
    BadScale,
    /// The tolerance is not a positive number.
    BadTolerance,
    /// The numbers of the helix are not finite, it does not turn, or it goes
    /// around more than [`MOST_TURNS`](super::Helix::MOST_TURNS) times.
    BadHelix,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            PathError::Empty => write!(f, "the path is empty"),
            PathError::BadPiece(i) => write!(f, "piece {i} of the path cannot be used"),
            PathError::BadArc(i) => write!(f, "no arc fits piece {i} of the path"),
            PathError::Closed => write!(f, "the path goes on after it was closed"),
            PathError::NotClosed => {
                write!(f, "the path ends where it starts, call close() to make a ring of it")
            }
            PathError::NoRoom(i) => write!(f, "there is no room for the bend at point {i}"),
            PathError::NotSquare => {
                write!(f, "the path does not start in the profile's plane and square to it")
            }
            PathError::Kink(i, angle) => {
                write!(f, "piece {i} of the path meets the one before at an angle of ")?;
                let degrees = angle.to_degrees();
                if degrees < 0.01 {
                    write!(f, "{degrees:.1e} degrees")?;
                } else {
                    write!(f, "{degrees:.2} degrees")?;
                }
                write!(
                    f,
                    ", but only lines and arcs in one plane can have a corner, and only while the \
                     profile keeps its size and does not turn"
                )
            }
            PathError::TurnsBack(i) => write!(f, "the path turns back at the start of piece {i}"),
            PathError::TooTight(i) => write!(f, "piece {i} bends too tightly for the profile"),
            PathError::TooShort(i) => write!(f, "piece {i} is too short for the profile"),
            PathError::Contact(i, j) => {
                write!(f, "the sweep runs into itself at pieces {i} and {j}")
            }
            PathError::NotProved(i, j) => write!(
                f,
                "could not prove that the sweep stays clear of itself at pieces {i} and {j}"
            ),
            PathError::Twisted => write!(f, "the profile comes back turned around a closed path"),
            PathError::Stops(i) => write!(f, "the path stops or turns on the spot in piece {i}"),
            PathError::AlongGuide(i) => {
                write!(f, "piece {i} of the path runs along the upright direction")
            }
            PathError::BadTwist => write!(f, "the profile cannot be twisted by this angle"),
            PathError::BadScale => write!(f, "the profile cannot be scaled by this factor"),
            PathError::BadTolerance => write!(f, "the tolerance is not a positive number"),
            PathError::BadHelix => write!(f, "the numbers do not make a helix"),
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

#[derive(Clone, Debug)]
pub(super) enum Way {
    Line,
    Bend(Bend),
    Curve(Arc<NurbsCurve>),
}

/// A smooth part of a path.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub a: Point,
    pub b: Point,
    pub way: Way,
}

impl Piece {
    pub fn line(a: Point, b: Point) -> Piece {
        Piece { a, b, way: Way::Line }
    }

    /// All of a curve, whose ends are put at `a` and `b`.
    pub fn curve(c: &NurbsCurve, a: Point, b: Point) -> Option<Piece> {
        let mut points = c.control_points().to_vec();
        let last = points.len() - 1;
        for (i, p) in [(0, a), (last, b)] {
            let w = points[i][3];
            points[i] = [p.x * w, p.y * w, p.z * w, w];
        }
        let c = NurbsCurve::from_homogeneous(c.degree(), c.knots().to_vec(), points).ok()?;
        Some(Piece { a, b, way: Way::Curve(Arc::new(c)) })
    }

    /// Whether the piece has a length, and all of it is within reach.
    fn is_fine(&self) -> bool {
        let far = |p: Point| p.abs().max_elem() <= 2.0 * crate::REACH;
        let l = self.length();
        l > TOL && l <= 1e3 * crate::REACH && far(self.a) && far(self.b)
    }

    pub fn bend(&self) -> Option<&Bend> {
        match &self.way {
            Way::Bend(b) => Some(b),
            _ => None,
        }
    }
    pub fn is_line(&self) -> bool {
        matches!(self.way, Way::Line)
    }

    /// The polynomial or rational pieces, each with the length of its range.
    pub fn nets(&self) -> Vec<(Vec<Hom>, f64)> {
        let plain = |p: Point| [p.x, p.y, p.z, 1.0];
        match &self.way {
            Way::Line => vec![(vec![plain(self.a), plain(self.b)], self.length())],
            Way::Bend(b) => {
                let n = (b.angle / (0.5 * std::f64::consts::PI) * (1.0 - 1e-12)).ceil().max(1.0);
                let part = |i: usize| {
                    let p = self.part(i as f64 / n, (i + 1) as f64 / n);
                    // The point in the middle is where the tangents meet.
                    let w = crate::math::sin_cos(0.5 * b.angle / n).1;
                    let (o, mid) = (b.c + b.axis * (p.a - b.c).dot(b.axis), p.a.lerp(p.b, 0.5));
                    let mid = (mid - o) / w + o * w;
                    let net = vec![plain(p.a), [mid.x, mid.y, mid.z, w], plain(p.b)];
                    (net, self.length() / n)
                };
                (0..n as usize).map(part).collect()
            }
            Way::Curve(c) => c.spans().map(|s| (s.points.to_vec(), s.t1 - s.t0)).collect(),
        }
    }

    /// A box that holds the piece.
    pub fn hull(&self) -> Aabb {
        Aabb::from_points(self.nets().iter().flat_map(|n| &n.0).map(super::carrier::point))
    }

    /// The arc from `a` to `b` about a centre given up to `TOL`, right-handed
    /// about `axis`. Equal ends give a whole circle.
    pub fn arc(a: Point, b: Point, c: Point, axis: Vec3) -> Option<Piece> {
        let axis = axis.try_unit()?;
        let (ra, rb) = (a.dist(c), b.dist(c));
        if !((ra - rb).abs() <= TOL && ra.min(rb) > TOL && (a - c).dot(axis).abs() <= TOL) {
            return None;
        }
        let l = a.dist(b);
        if l <= TOL {
            let c = c + axis * (a - c).dot(axis);
            return Some(Piece { a, b: a, way: Way::Bend(Bend { c, axis, angle: TAU }) });
        }
        // Make the ends exact: both square to the axis and equally far.
        let u = (b - a) / l;
        let axis = axis.reject(u).try_unit()?;
        let c = c - u * (c - a.lerp(b, 0.5)).dot(u) + axis * (a - c).dot(axis);
        let (p, q) = (a - c, b - c);
        let t = atan2(p.cross(q).dot(axis), p.dot(q));
        let angle = if t <= 0.0 { t + TAU } else { t };
        Some(Piece { a, b, way: Way::Bend(Bend { c, axis, angle }) })
    }

    /// The piece on the same line or circle that starts and ends at these places. A
    /// curve stays as it is.
    pub fn between(&self, a: Point, b: Point) -> Option<Piece> {
        match &self.way {
            _ if a == self.a && b == self.b => Some(self.clone()),
            Way::Line => Some(Piece::line(a, b)),
            Way::Bend(d) => Piece::arc(a, b, d.c, d.axis),
            Way::Curve(_) => None,
        }
    }

    /// The largest coordinate on the way, or more.
    pub fn far(&self) -> f64 {
        let ends = self.a.abs().max_elem().max(self.b.abs().max_elem());
        match &self.way {
            Way::Line => ends,
            Way::Bend(b) => ends + 2.0 * self.a.dist(b.c),
            Way::Curve(c) => {
                let at = |h: &Hom| super::carrier::point(h).abs().max_elem();
                c.control_points().iter().map(at).fold(ends, f64::max)
            }
        }
    }

    pub fn length(&self) -> f64 {
        match &self.way {
            Way::Line => self.a.dist(self.b),
            Way::Bend(b) => self.a.dist(b.c) * b.angle,
            Way::Curve(c) => c.spans().map(|s| motion::length(s.points)).sum(),
        }
    }

    /// Direction of travel at the start and at the end.
    pub fn directions(&self) -> (Vec3, Vec3) {
        match &self.way {
            Way::Line => {
                let d = (self.b - self.a).unit();
                (d, d)
            }
            Way::Bend(b) => {
                let at = |p: Point| b.axis.cross(p - b.c).unit();
                (at(self.a), at(self.b))
            }
            Way::Curve(c) => {
                let (t0, t1) = c.domain();
                (c.d1(t0).1.unit(), c.d1(t1).1.unit())
            }
        }
    }

    /// Direction of travel at a point of a line or an arc, or at the start of a curve.
    fn direction_at(&self, p: Point) -> Vec3 {
        match &self.way {
            Way::Bend(b) => b.axis.cross(p - b.c).unit(),
            _ => self.directions().0,
        }
    }

    /// The frame that gets to `f` when it is taken along the piece from its start
    /// to the point `p` on it.
    pub fn back_to_start(&self, p: Point, f: &Frame) -> Frame {
        let back = match &self.way {
            _ if p == self.a => return *f,
            Way::Line | Way::Curve(_) => Transform::translate(self.a - p),
            Way::Bend(b) => {
                let (x, y) = (p - b.c, self.a - b.c);
                let t = atan2(x.cross(y).dot(b.axis), x.dot(y));
                Transform::rotate(b.c, b.axis, t)
            }
        };
        Frame { o: back.point(f.o), x: back.dir(f.x), y: back.dir(f.y), z: back.dir(f.z) }
    }

    /// A line or a bend from one fraction of its length to another.
    pub fn part(&self, from: f64, to: f64) -> Piece {
        let Way::Bend(b) = &self.way else {
            return Piece::line(self.a.lerp(self.b, from), self.a.lerp(self.b, to));
        };
        let x = self.a - b.c;
        let y = b.axis.cross(x);
        let at = |k: f64| {
            let (s, c) = crate::math::sin_cos(b.angle * k);
            b.c + x * c + y * s
        };
        let bend = Bend { angle: b.angle * (to - from), ..*b };
        Piece { a: at(from), b: at(to), way: Way::Bend(bend) }
    }
}

/// A path of lines, circular arcs and free-form curves.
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
    /// Each with its number as it was drawn. A curve with corners is several.
    pieces: Vec<(Piece, u32)>,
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

    /// All of a curve. The path is closed if the curve is.
    pub fn along(c: &NurbsCurve) -> Path {
        let mut path = Path::start(c.eval(c.domain().0));
        path.curve_to(c);
        if path.error.is_none() && path.end().dist(path.start) <= TOL {
            path.close();
        }
        path
    }

    /// The closed smooth curve through the points.
    pub fn closed_spline(points: &[Point]) -> Path {
        let mut all = points.to_vec();
        if all.len() > 1 && all[0] == all[all.len() - 1] {
            all.pop();
        }
        let mut path = Path::start(points.first().copied().unwrap_or_default());
        path.free_form(|_| spline::through_closed(&all)).close();
        path
    }

    /// The pieces as they were drawn.
    #[cfg(test)]
    pub(super) fn drawn(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().map(|p| &p.0)
    }

    pub(super) fn start_point(&self) -> Point {
        self.start
    }

    /// Where the path has got to.
    pub fn end(&self) -> Point {
        self.pieces.last().map_or(self.start, |p| p.0.b)
    }

    /// A frame at the start of the path with `z` along it, for drawing the
    /// profile on. Without any pieces it is the world frame moved there.
    pub fn start_frame(&self) -> Frame {
        // Short lines that become one start in the direction of that one.
        let whole = self.pieces().ok().and_then(|p| p.0.into_iter().next());
        match whole.as_ref().or(self.pieces.first().map(|p| &p.0)) {
            Some(p) => Frame::from_z(self.start, p.direction_at(self.start)),
            None => Frame::WORLD.at(self.start),
        }
    }

    pub fn length(&self) -> f64 {
        self.pieces.iter().map(|p| p.0.length()).sum()
    }

    /// Number of the piece to be drawn next.
    fn next(&self) -> u32 {
        self.pieces.last().map_or(0, |p| p.1 + 1)
    }

    fn push(&mut self, make: impl FnOnce(&Path, Point) -> Option<Piece>) -> &mut Self {
        let i = self.next();
        let new = match make(self, self.end()) {
            _ if self.error.is_some() => return self,
            _ if self.closed => Err(PathError::Closed),
            None => Err(PathError::BadArc(i)),
            Some(p) if !p.is_fine() => Err(PathError::BadPiece(i)),
            Some(p) => Ok(p),
        };
        match new {
            Ok(p) => self.pieces.push((p, i)),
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
            let t = path.pieces.last()?.0.directions().1;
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

    /// Adds the smooth curve through all of the points. It goes on in the direction
    /// of the piece before it.
    pub fn spline_to(&mut self, points: &[Point]) -> &mut Self {
        self.free_form(|path| {
            let mut all = vec![path.end()];
            all.extend_from_slice(points);
            let from = path.pieces.last().map(|p| p.0.directions().1);
            NurbsCurve::interpolate(&all, 3, Spacing::Chord, (from, None))
        })
    }

    /// Adds a curve that starts where the path has got to. The path may have
    /// corners where the curve has them.
    pub fn curve_to(&mut self, c: &NurbsCurve) -> &mut Self {
        self.free_form(|_| Ok(c.clone()))
    }

    fn free_form(
        &mut self,
        make: impl FnOnce(&Path) -> Result<NurbsCurve, NurbsError>,
    ) -> &mut Self {
        let i = self.next();
        if self.error.is_some() {
            return self;
        }
        if self.closed {
            self.error = Some(PathError::Closed);
            return self;
        }
        let fits = |c: &NurbsCurve| c.eval(c.domain().0).dist(self.end()) <= TOL;
        match make(self).ok().filter(fits).and_then(|c| smooth_parts(&c, self.end())) {
            Some(parts) => self.pieces.extend(parts.into_iter().map(|p| (p, i))),
            None => self.error = Some(PathError::BadPiece(i)),
        }
        self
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
            if let Some((last, i)) = self.pieces.pop() {
                let a = last.a;
                let moved = match &last.way {
                    Way::Line => Some(Piece::line(a, start)),
                    Way::Bend(b) => Piece::arc(a, start, b.c, b.axis),
                    Way::Curve(c) => Piece::curve(c, a, start),
                };
                if moved.is_none() {
                    self.error.get_or_insert(PathError::BadPiece(i));
                }
                self.pieces.push((moved.unwrap_or(last), i));
            }
        }
        self.closed = true;
        self
    }

    /// The pieces, with neighbours on one line or circle made into one and almost
    /// tangent ones made tangent, the number of each in the path as it was drawn, and
    /// whether the path is closed.
    pub(super) fn pieces(&self) -> Result<(Vec<Piece>, Vec<u32>, bool), PathError> {
        if let Some(e) = self.error {
            return Err(e);
        }
        let mut out: Vec<(Piece, u32)> = Vec::with_capacity(self.pieces.len());
        let mut run = Run::Other;
        // How many of the drawn pieces are in the first one.
        let mut head = 0;
        for (p, i) in &self.pieces {
            match out.last_mut().and_then(|last| Some((joined(&last.0, p, &mut run)?, last))) {
                Some((both, last)) => last.0 = both,
                None => {
                    run = run_of(p);
                    out.push((p.clone(), *i));
                }
            }
            head += usize::from(out.len() == 1);
        }
        // The last one of a closed path may go on around its start.
        if self.closed && out.len() > 1 {
            let mut last = out[out.len() - 1].0.clone();
            let mut on = |p: &Piece| joined(&last, p, &mut run).map(|both| last = both).is_some();
            if self.pieces[..head].iter().all(|p| on(&p.0)) {
                out[0].0 = last;
                out.pop();
            }
        }
        if out.is_empty() {
            return Err(PathError::Empty);
        }
        if !self.closed && self.end().dist(self.start) <= TOL {
            return Err(PathError::NotClosed);
        }
        let (mut out, names): (Vec<Piece>, Vec<u32>) = out.into_iter().unzip();
        tangent::smooth(&mut out, self.closed);
        Ok((out, names, self.closed))
    }
}

fn run_of(p: &Piece) -> Run {
    match &p.way {
        Way::Line => Run::line(p.a, p.b),
        Way::Bend(b) => Run::Arc(b.c, p.a.dist(b.c), b.axis),
        Way::Curve(_) => Run::Other,
    }
}

/// Two pieces that follow each other as one, if they are on one line or circle. All
/// that became `p` before is on `run`.
fn joined(p: &Piece, q: &Piece, run: &mut Run) -> Option<Piece> {
    match (&p.way, &q.way) {
        (Way::Line, Way::Line) => run.goes_on(p.b, q.b).then(|| Piece::line(p.a, q.b)),
        (Way::Bend(b), Way::Bend(d)) => {
            let sum = b.angle + d.angle;
            let same = run.has_arc(d.c, q.a.dist(d.c), d.axis) && sum <= TAU + 1e-6;
            // Past a full turn, the arc between the ends is only what is too much.
            let whole = |p: &Piece| matches!(&p.way, Way::Bend(w) if w.angle > 0.5 * sum);
            same.then(|| Piece::arc(p.a, q.b, b.c, b.axis)).flatten().filter(whole)
        }
        _ => None,
    }
}

/// A curve from `a` on, split where it has a corner, and as lines and arcs where
/// it is one. `None` when it comes to a stop at one of the ends of a part.
fn smooth_parts(c: &NurbsCurve, a: Point) -> Option<Vec<Piece>> {
    let ends = |s: &[Hom]| -> Option<[Vec3; 2]> {
        let v = motion::velocity(s);
        let slow = 1e-7 * v.size();
        let (d, e) = (v.0[0], v.0[v.0.len() - 1]);
        (d.norm() > slow && e.norm() > slow).then_some([d, e])
    };
    let ends: Vec<[Vec3; 2]> = c.spans().map(|s| ends(s.points)).collect::<Option<_>>()?;
    let breaks = c.breaks();
    let mut out: Vec<Piece> = Vec::new();
    let mut from = 0;
    for k in 1..=ends.len() {
        if k < ends.len() && ends[k - 1][1].angle(ends[k][0]) <= SMOOTH {
            continue;
        }
        let part = c.trimmed(breaks[from], breaks[k]).ok()?;
        let (t0, t1) = part.domain();
        let a = out.last().map_or(a, |p| p.b);
        let b = part.eval(t1);
        let b = if b.dist(part.eval(t0)) <= TOL { a } else { b };
        out.push(match simple(&part, a, b) {
            Some(p) => p,
            None => Piece::curve(&part, a, b)?,
        });
        from = k;
    }
    out.iter().all(|p| p.is_fine()).then_some(out)
}

/// A curve as a line or an arc, if it is that to rounding.
fn simple(c: &NurbsCurve, a: Point, b: Point) -> Option<Piece> {
    let points: Vec<Point> =
        c.control_points().iter().map(|h| Vec3::new(h[0], h[1], h[2]) / h[3]).collect();
    if let Some(d) = (b - a).try_unit()
        && points.iter().all(|p| (*p - a).reject(d).norm() <= EXACT)
        && points.windows(2).all(|w| (w[1] - w[0]).dot(d) >= 0.0)
    {
        return Some(Piece::line(a, b));
    }
    if !c.is_rational() {
        return None;
    }
    // An arc is flat, and its plane tells whether the curve is one.
    let turn = points.windows(2).fold(Vec3::ZERO, |s, w| s + (w[0] - a).cross(w[1] - a));
    let f = Frame::from_z(a, turn.try_unit()?);
    if points.iter().any(|p| (*p - a).dot(f.z).abs() > EXACT) {
        return None;
    }
    let flat: Vec<Hom> = c
        .control_points()
        .iter()
        .zip(&points)
        .map(|(h, p)| {
            let q = f.to_local(*p) * h[3];
            [q.x, q.y, 0.0, h[3]]
        })
        .collect();
    let flat = NurbsCurve::from_homogeneous(c.degree(), c.knots().to_vec(), flat).ok()?;
    let id = SegmentId { wire: 0, segment: 0 };
    match &spline::segments(&flat, id)?[..] {
        [s] => match s.shape {
            Shape::Arc { c, sweep, .. } => {
                let c = f.o + f.x * c.x + f.y * c.y;
                Piece::arc(a, b, c, f.z * sweep.signum())
            }
            _ => None,
        },
        _ => None,
    }
}
