//! Flat profiles: closed wires of lines, arcs and free-form curves in the plane
//! of a frame.

use super::draw::Draw;
use super::run::Run;
use super::section::Cut;
use super::{contact, spline};
use crate::TOL;
use crate::geom::nurbs::{NurbsCurve, NurbsError};
use crate::math::vec::{vec2, vec3};
use crate::math::{Aabb, Frame, Vec2, Vec3, atan2, sin_cos, sq};
use std::f64::consts::{PI, TAU};
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

/// Geometry that differs by less than this differs by rounding only.
pub(super) const EXACT: f64 = 0.01 * TOL;

/// A segment as it was drawn: which wire, and which segment of that wire. Both
/// count from zero in the order of drawing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SegmentId {
    pub wire: u32,
    pub segment: u32,
}

impl fmt::Display for SegmentId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "segment {} of wire {}", self.segment, self.wire)
    }
}

/// Why a drawing is not a profile.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ProfileError {
    /// Nothing was drawn.
    Empty,
    /// A segment was drawn before `move_to` said where to start.
    NoStart(SegmentId),
    /// The wire was not closed.
    Open(u32),
    /// A coordinate or radius is infinite, not a number, or so large that an area
    /// made of it would be infinite.
    NotFinite(SegmentId),
    /// The segment is shorter than [`TOL`].
    ZeroLength(SegmentId),
    /// No arc fits: the ends are not at the same distance from the centre, the
    /// three points lie on a line, or a radius is not positive or too large.
    BadArc(SegmentId),
    /// No free-form curve follows from the points, knots and weights given.
    BadCurve(SegmentId, NurbsError),
    /// The curve comes to a stop or turns back on the spot, so that it has no
    /// direction there.
    Cusp(SegmentId),
    /// The curve does not lie in the plane of the drawing, or does not start at
    /// the end of the segment before it.
    Misplaced(SegmentId),
    /// A tangent arc has no segment before it.
    NoTangent(SegmentId),
    /// The wire surrounds no area.
    NoArea(u32),
    /// Two segments cross, overlap, or come closer than [`TOL`] away from a
    /// corner that they share. Both are the same one when it runs into itself.
    Contact(SegmentId, SegmentId),
    /// The search for places where two free-form segments meet took too long and was
    /// given up. It found none.
    NotProved(SegmentId, SegmentId),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ProfileError::Empty => write!(f, "the profile is empty"),
            ProfileError::NoStart(s) => write!(f, "{s} has no starting point"),
            ProfileError::Open(w) => write!(f, "wire {w} is not closed"),
            ProfileError::NotFinite(s) => {
                write!(f, "{s} has a coordinate that is not finite or far too large")
            }
            ProfileError::ZeroLength(s) => write!(f, "{s} has no length"),
            ProfileError::BadArc(s) => write!(f, "no arc fits {s}"),
            ProfileError::NoTangent(s) => write!(f, "{s} has nothing to be tangent to"),
            ProfileError::NoArea(w) => write!(f, "wire {w} surrounds no area"),
            ProfileError::BadCurve(s, e) => write!(f, "{s} is not a curve: {e}"),
            ProfileError::Cusp(s) => write!(f, "{s} stops or turns back on the spot"),
            ProfileError::Misplaced(s) => {
                write!(f, "{s} is not in the plane or does not start where the one before ends")
            }
            ProfileError::Contact(a, b) if a == b => write!(f, "{a} runs into itself"),
            ProfileError::Contact(a, b) if a.wire == b.wire => write!(
                f,
                "wire {} crosses itself: segment {} runs into segment {}",
                a.wire, a.segment, b.segment
            ),
            ProfileError::Contact(a, b) => write!(f, "{a} runs into {b}"),
            ProfileError::NotProved(a, b) => {
                write!(f, "could not prove that {a} stays clear of {b}")
            }
        }
    }
}
impl std::error::Error for ProfileError {}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line,
    /// Around `c` by the angle `sweep`, counter-clockwise when it is positive.
    Arc {
        c: Vec2,
        r: f64,
        sweep: f64,
    },
    /// `c + a cos t u + b sin t v` with `v` square to `u`, for `t` from `from`
    /// to `from + sweep`.
    Ellipse {
        c: Vec2,
        u: Vec2,
        a: f64,
        b: f64,
        from: f64,
        sweep: f64,
    },
    /// All of a smooth curve, with zero for `z`.
    Spline(Arc<NurbsCurve>),
}

/// A piece of a wire from `a` to `b`. A curve that goes all the way round, like
/// a whole circle, has `a == b`.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub a: Vec2,
    pub b: Vec2,
    pub shape: Shape,
    pub id: SegmentId,
}

/// A closed chain of segments, as a range of the segments of its profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Wire {
    pub first: u32,
    pub len: u32,
    pub hole: bool,
}

impl Wire {
    pub fn range(&self) -> Range<usize> {
        self.first as usize..(self.first + self.len) as usize
    }
    /// The segment after `k`.
    #[inline]
    pub fn next(&self, k: usize) -> usize {
        if k + 1 == (self.first + self.len) as usize { self.first as usize } else { k + 1 }
    }
    /// The segment before `k`.
    #[inline]
    pub fn before(&self, k: usize) -> usize {
        if k == self.first as usize { self.range().end - 1 } else { k - 1 }
    }
}

/// A checked flat region: one or more outer boundaries, each with any number of
/// holes.
///
/// Wires may be drawn either way around. Outer boundaries are turned
/// counter-clockwise and holes clockwise, so the region is always to the left.
/// What is a hole follows from the nesting: a wire inside an odd number of
/// others is a hole. Several outer boundaries give several separate lumps, and
/// an outer boundary may lie within a hole.
///
/// Neighbouring segments on one line or circle become one segment. A free-form
/// curve with corners becomes one segment for each smooth part, and lines and
/// arcs that were drawn as free-form curves become what they are.
#[derive(Clone, Debug)]
pub struct Profile {
    pub(super) frame: Frame,
    pub(super) segs: Vec<Segment>,
    /// In the order of their segments. Every outer boundary is followed by its
    /// holes.
    pub(super) wires: Vec<Wire>,
}

impl Profile {
    /// Starts a drawing in the x-y plane of `frame`.
    #[allow(clippy::new_ret_no_self)]
    pub fn on(frame: Frame) -> Draw {
        Draw::new(frame)
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// The same drawing on another frame.
    pub fn placed(&self, frame: Frame) -> Profile {
        Profile { frame, ..self.clone() }
    }

    /// The segments of each wire, and whether it is a hole.
    pub fn wires(&self) -> impl Iterator<Item = (&[Segment], bool)> + '_ {
        self.wires.iter().map(|w| (&self.segs[w.range()], w.hole))
    }

    pub fn area(&self) -> f64 {
        self.wires().map(|w| signed_area(w.0)).sum()
    }

    /// Checks closed wires and brings them into standard form.
    pub(super) fn from_wires(
        frame: Frame,
        drawn: &[Segment],
        starts: &[u32],
    ) -> Result<Profile, ProfileError> {
        if starts.is_empty() {
            return Err(ProfileError::Empty);
        }
        let mut segs: Vec<Segment> = Vec::with_capacity(drawn.len());
        let mut wires: Vec<Wire> = Vec::with_capacity(starts.len());
        for (i, &from) in starts.iter().enumerate() {
            let to = starts.get(i + 1).map_or(drawn.len(), |&t| t as usize);
            let wire = &drawn[from as usize..to];
            for s in wire {
                s.check()?;
            }
            let first = segs.len();
            join_up(wire, &mut segs);
            open_corner(&mut segs, first);
            let new = &mut segs[first..];
            let area = signed_area(new);
            if area.abs() <= TOL * new.iter().map(|s| s.length()).sum::<f64>() {
                // The halves of a bow tie can cancel out. Neighbours meet in any
                // wire without an area.
                let one = Wire { first: 0, len: new.len() as u32, hole: false };
                return Err(match contact::check(new, &[one]) {
                    Err(ProfileError::Contact(a, b))
                        if a == b || new.len() > 3 && b.segment.abs_diff(a.segment) > 1 =>
                    {
                        ProfileError::Contact(a, b)
                    }
                    _ => ProfileError::NoArea(i as u32),
                });
            }
            if area < 0.0 {
                reverse(new);
            }
            wires.push(Wire { first: first as u32, len: new.len() as u32, hole: false });
        }
        let parents = contact::check(&segs, &wires)?;
        if wires.len() > 1 {
            for (w, p) in wires.iter_mut().zip(&parents) {
                w.hole = p.is_some();
                if w.hole {
                    reverse(&mut segs[w.range()]);
                }
            }
            // Stable, so holes keep the order in which they were drawn.
            let key = |i: usize| (parents[i].unwrap_or(i as u32), parents[i].is_some());
            let mut order: Vec<usize> = (0..wires.len()).collect();
            order.sort_by_key(|&i| key(i));
            if !order.is_sorted() {
                let old = std::mem::replace(&mut segs, Vec::with_capacity(drawn.len()));
                wires = order
                    .iter()
                    .map(|&i| {
                        let first = segs.len() as u32;
                        segs.extend_from_slice(&old[wires[i].range()]);
                        Wire { first, ..wires[i] }
                    })
                    .collect();
            }
        }
        Ok(Profile { frame, segs, wires })
    }
}

#[inline]
pub(super) fn perp(d: Vec2) -> Vec2 {
    vec2(-d.y, d.x)
}
#[inline]
pub(super) fn norm2(d: Vec2) -> f64 {
    d.dot(d)
}
#[inline]
pub(super) fn dist(a: Vec2, b: Vec2) -> f64 {
    (a - b).norm()
}

impl Segment {
    pub(super) fn line(a: Vec2, b: Vec2, id: SegmentId) -> Segment {
        Segment { a, b, shape: Shape::Line, id }
    }

    /// The arc from `a` to `b` about a centre that is given up to `TOL`. The
    /// centre moves to where both ends are on the arc to rounding. Equal ends
    /// give the whole circle, and an arc that is straight to rounding a line.
    pub(super) fn arc(a: Vec2, b: Vec2, c: Vec2, ccw: bool, id: SegmentId) -> Option<Segment> {
        let (ra, rb) = (dist(a, c), dist(b, c));
        if !((ra - rb).abs() <= TOL && ra.min(rb) > TOL) {
            return None;
        }
        let way = if ccw { 1.0 } else { -1.0 };
        let l = dist(a, b);
        if l <= TOL {
            return Some(Segment { a, b: a, shape: Shape::Arc { c, r: ra, sweep: TAU * way }, id });
        }
        let (m, u) = (a.lerp(b, 0.5), (b - a) / l);
        let c = c - u * (c - m).dot(u);
        let r = dist(a, c);
        let (p, q) = (a - c, b - c);
        let turn = atan2(p.cross(q) * way, p.dot(q));
        let turn = if turn < 0.0 { turn + TAU } else { turn };
        if turn < 1.0 && l * l <= 8.0 * EXACT * r {
            return Some(Segment::line(a, b, id));
        }
        Some(Segment { a, b, shape: Shape::Arc { c, r, sweep: turn * way }, id })
    }

    /// True for a whole circle or ellipse, which has no ends.
    #[inline]
    pub fn is_ring(&self) -> bool {
        self.a == self.b
    }
    pub fn is_line(&self) -> bool {
        matches!(self.shape, Shape::Line)
    }
    #[inline]
    pub(super) fn is_spline(&self) -> bool {
        matches!(self.shape, Shape::Spline(_))
    }

    /// The segment with its ends moved to `a` and `b`, by no more than `TOL`.
    pub(super) fn with_ends(&self, a: Vec2, b: Vec2) -> Option<Segment> {
        let id = self.id;
        Some(match &self.shape {
            _ if (a, b) == (self.a, self.b) => self.clone(),
            Shape::Line => Segment::line(a, b, id),
            Shape::Arc { c, sweep, .. } => Segment::arc(a, b, *c, *sweep > 0.0, id)?,
            Shape::Ellipse { .. } if dist(a, self.a).max(dist(b, self.b)) <= EXACT => {
                Segment { a, b, ..self.clone() }
            }
            Shape::Ellipse { .. } => {
                let c = spline::lifted(self, &Cut::square(Frame::WORLD));
                spline::whole(Arc::new(spline::with_ends(&c, a, b)), id)
            }
            Shape::Spline(c) => {
                Segment { a, b, shape: Shape::Spline(Arc::new(spline::with_ends(c, a, b))), id }
            }
        })
    }

    /// Direction in which the segment leaves one of its ends, seen from there,
    /// and its curvature. The end is 0 for the start and 1 for the end.
    pub(super) fn leaving(&self, end: usize) -> (Vec2, f64) {
        let (d, e) = self.directions();
        let bend = match &self.shape {
            Shape::Line => 0.0,
            Shape::Arc { r, .. } => 1.0 / r,
            Shape::Ellipse { a, b, .. } => a.max(*b) / sq(a.min(*b)),
            Shape::Spline(c) => {
                let (_, d, dd) = c.d2(if end == 0 { c.domain().0 } else { c.domain().1 });
                d.cross(dd).norm() / (d.norm2() * d.norm())
            }
        };
        (if end == 0 { d } else { -e }, bend)
    }

    pub(super) fn check(&self) -> Result<(), ProfileError> {
        // The largest number has 308 digits. Below this limit the product of three
        // coordinates is still finite, so that areas, moments and distances are too.
        const MOST: f64 = 1e100;
        let fine = |x: f64| x.abs() < MOST;
        let ok = |p: Vec2| fine(p.x) && fine(p.y);
        let round = match self.shape {
            Shape::Line => true,
            Shape::Arc { c, r, .. } => ok(c) && fine(r),
            Shape::Ellipse { c, u, a, b, .. } => ok(c) && ok(u) && fine(a) && fine(b),
            Shape::Spline(ref c) => {
                c.control_points().iter().all(|h| fine(h[0] / h[3]) && fine(h[1] / h[3]))
            }
        };
        if !(ok(self.a) && ok(self.b) && round) {
            return Err(ProfileError::NotFinite(self.id));
        }
        if self.length() <= TOL {
            return Err(ProfileError::ZeroLength(self.id));
        }
        Ok(())
    }

    /// Length, rounded up for ellipses and free-form curves. The point at a share
    /// of the segment moves no faster than this.
    pub(super) fn length(&self) -> f64 {
        match self.shape {
            Shape::Spline(ref c) => spline::speed(c),
            Shape::Line => dist(self.a, self.b),
            Shape::Arc { r, sweep, .. } => r * sweep.abs(),
            Shape::Ellipse { a, b, sweep, .. } => a.max(b) * sweep.abs(),
        }
    }

    /// The point after a fraction `k` of the segment. The fraction is one of the
    /// angle for an ellipse, and of the parameter for a free-form curve.
    pub(super) fn point_at(&self, k: f64) -> Vec2 {
        match self.shape {
            Shape::Spline(ref c) => {
                let (t0, t1) = c.domain();
                spline::flat(c.eval(t0 + (t1 - t0) * k))
            }
            Shape::Line => self.a.lerp(self.b, k),
            Shape::Arc { c, sweep, .. } => {
                let (sn, cs) = sin_cos(sweep * k);
                let d = self.a - c;
                c + d * cs + perp(d) * sn
            }
            Shape::Ellipse { c, u, a, b, from, sweep } => {
                let (sn, cs) = sin_cos(from + sweep * k);
                c + u * (a * cs) + perp(u) * (b * sn)
            }
        }
    }

    pub(super) fn reversed(&self) -> Segment {
        let shape = match self.shape {
            Shape::Spline(ref c) => Shape::Spline(Arc::new(c.reversed())),
            Shape::Line => Shape::Line,
            Shape::Arc { c, r, sweep } => Shape::Arc { c, r, sweep: -sweep },
            Shape::Ellipse { c, u, a, b, from, sweep } => {
                Shape::Ellipse { c, u, a, b, from: from + sweep, sweep: -sweep }
            }
        };
        Segment { a: self.b, b: self.a, shape, id: self.id }
    }

    /// The segment with `y` turned over.
    pub(super) fn mirrored(&self) -> Segment {
        let flip = |p: Vec2| vec2(p.x, -p.y);
        let shape = match self.shape {
            Shape::Spline(ref c) => Shape::Spline(Arc::new(spline::mapped_flat(c, flip))),
            Shape::Line => Shape::Line,
            Shape::Arc { c, r, sweep } => Shape::Arc { c: flip(c), r, sweep: -sweep },
            Shape::Ellipse { c, u, a, b, from, sweep } => {
                Shape::Ellipse { c: flip(c), u: flip(u), a, b, from: -from, sweep: -sweep }
            }
        };
        Segment { a: flip(self.a), b: flip(self.b), shape, id: self.id }
    }

    /// The segment with all points `k` times as far from the origin.
    pub(super) fn scaled(&self, k: f64) -> Segment {
        let shape = match self.shape {
            Shape::Spline(ref c) => Shape::Spline(Arc::new(spline::mapped_flat(c, |p| p * k))),
            Shape::Line => Shape::Line,
            Shape::Arc { c, r, sweep } => Shape::Arc { c: c * k, r: r * k, sweep },
            Shape::Ellipse { c, u, a, b, from, sweep } => {
                Shape::Ellipse { c: c * k, u, a: a * k, b: b * k, from, sweep }
            }
        };
        Segment { a: self.a * k, b: self.b * k, shape, id: self.id }
    }

    /// The segment drawn together along the unit vector `d` to `k` times its width.
    pub(super) fn pressed(&self, d: Vec2, k: f64) -> Segment {
        let at = |p: Vec2| p - d * (p.dot(d) * (1.0 - k));
        let bent = |c: &NurbsCurve| Shape::Spline(Arc::new(spline::mapped_flat(c, at)));
        let shape = match self.shape {
            Shape::Line => Shape::Line,
            Shape::Arc { c, r, sweep } => {
                // The width across `d` stays.
                let (u, w) = (perp(d) * -1.0, self.a - c);
                let from = atan2(w.dot(d), w.dot(u));
                Shape::Ellipse { c: at(c), u, a: r, b: k * r, from, sweep }
            }
            Shape::Ellipse { .. } => bent(&spline::lifted(self, &Cut::square(Frame::WORLD))),
            Shape::Spline(ref c) => bent(c),
        };
        Segment { a: at(self.a), b: at(self.b), shape, id: self.id }
    }

    /// The segment in the coordinates `((p - o) . x, (p - o) . y)`, where `x`
    /// and `y` are unit vectors a quarter turn apart.
    pub(super) fn seen_from(&self, o: Vec2, x: Vec2, y: Vec2) -> Segment {
        let dir = |d: Vec2| vec2(d.dot(x), d.dot(y));
        let at = |p: Vec2| dir(p - o);
        let shape = match self.shape {
            Shape::Spline(ref c) => Shape::Spline(Arc::new(spline::mapped_flat(c, at))),
            Shape::Line => Shape::Line,
            Shape::Arc { c, r, sweep } => Shape::Arc { c: at(c), r, sweep },
            Shape::Ellipse { c, u, a, b, from, sweep } => {
                Shape::Ellipse { c: at(c), u: dir(u), a, b, from, sweep }
            }
        };
        Segment { a: at(self.a), b: at(self.b), shape, id: self.id }
    }

    /// Direction of travel at the start and at the end.
    pub(super) fn directions(&self) -> (Vec2, Vec2) {
        match self.shape {
            Shape::Spline(ref c) => {
                let at = |t: f64| spline::flat(c.d1(t).1.unit());
                (at(c.domain().0), at(c.domain().1))
            }
            Shape::Line => {
                let d = (self.b - self.a) / dist(self.a, self.b);
                (d, d)
            }
            Shape::Arc { c, r, sweep } => {
                let k = sweep.signum() / r;
                (perp(self.a - c) * k, perp(self.b - c) * k)
            }
            Shape::Ellipse { u, a, b, from, sweep, .. } => {
                let at = |t: f64| {
                    let (s, c) = sin_cos(t);
                    let d = (perp(u) * (b * c) - u * (a * s)) * sweep.signum();
                    d / d.norm()
                };
                (at(from), at(from + sweep))
            }
        }
    }

    /// Whether the direction `d` from the centre lies within an arc.
    #[inline]
    pub(super) fn spans(&self, d: Vec2) -> bool {
        let Shape::Arc { c, sweep, .. } = self.shape else { return false };
        if self.is_ring() {
            return true;
        }
        let (p, q) = (self.a - c, self.b - c);
        let (p, q) = if sweep > 0.0 { (p, q) } else { (q, p) };
        if sweep.abs() <= PI {
            p.cross(d) >= 0.0 && d.cross(q) >= 0.0
        } else {
            !(q.cross(d) > 0.0 && d.cross(p) > 0.0)
        }
    }

    /// Whether the angle `t` lies within an ellipse arc.
    pub(super) fn spans_angle(&self, t: f64) -> bool {
        let Shape::Ellipse { from, sweep, .. } = self.shape else { return false };
        let k = (t - from) * sweep.signum();
        k - (k / TAU).floor() * TAU <= sweep.abs()
    }

    /// Farthest point in the direction `d`, which need not be a unit vector.
    pub(super) fn farthest(&self, d: Vec2) -> Vec2 {
        let end = if self.a.dot(d) >= self.b.dot(d) { self.a } else { self.b };
        match self.shape {
            Shape::Spline(ref c) => {
                let p = spline::farthest(c, d);
                if p.dot(d) > end.dot(d) { p } else { end }
            }
            Shape::Line => end,
            Shape::Arc { c, r, .. } => {
                if self.spans(d) {
                    c + d * (r / d.norm())
                } else {
                    end
                }
            }
            Shape::Ellipse { c, u, a, b, .. } => {
                let v = perp(u);
                let t = atan2(b * d.dot(v), a * d.dot(u));
                if self.spans_angle(t) {
                    let (s, k) = sin_cos(t);
                    c + u * (a * k) + v * (b * s)
                } else {
                    end
                }
            }
        }
    }

    /// Box in the plane, with zero for `z`.
    pub(super) fn bounds(&self) -> Aabb {
        let (a, b) = (self.a, self.b);
        if let Shape::Arc { c, r, .. } = self.shape
            && self.is_ring()
        {
            return Aabb { min: vec3(c.x - r, c.y - r, 0.0), max: vec3(c.x + r, c.y + r, 0.0) };
        }
        let mut bb = Aabb {
            min: vec3(a.x.min(b.x), a.y.min(b.y), 0.0),
            max: vec3(a.x.max(b.x), a.y.max(b.y), 0.0),
        };
        if !self.is_line() {
            for d in [vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(-1.0, 0.0), vec2(0.0, -1.0)] {
                let p = self.farthest(d);
                bb.add(vec3(p.x, p.y, 0.0));
            }
        }
        bb
    }
}

/// Area to the left of a closed chain of segments.
pub(super) fn signed_area(wire: &[Segment]) -> f64 {
    let o = wire[0].a;
    let part = |s: &Segment| {
        let flat = 0.5 * (s.a - o).cross(s.b - o);
        // Between the chord and the arc.
        flat + match s.shape {
            Shape::Spline(ref c) => spline::area(c),
            Shape::Line => 0.0,
            Shape::Arc { c, r, sweep } => 0.5 * (r * r * sweep - (s.a - c).cross(s.b - c)),
            Shape::Ellipse { a, b, sweep, .. } => 0.5 * a * b * (sweep - sin_cos(sweep).0),
        }
    };
    wire.iter().map(part).sum()
}

pub(super) fn reverse(wire: &mut [Segment]) {
    wire.reverse();
    wire.iter_mut().for_each(|s| *s = s.reversed());
}

/// A closed curve with a corner where it closes gets a second corner on the way,
/// since a face cannot meet itself at an angle.
fn open_corner(wire: &mut Vec<Segment>, first: usize) {
    if let [s] = &wire[first..]
        && let Shape::Spline(c) = &s.shape
        && !c.is_closed()
    {
        let (t0, t1) = c.domain();
        let half = 0.5 * (t0 + t1);
        // Between two pieces if there are any, which adds no new place where
        // the curve is anything but smooth.
        let near = |t: &f64| (t - half).abs();
        let inner = c.breaks_in(t0, t1).min_by(|a, b| near(a).total_cmp(&near(b)));
        let Ok((l, r)) = c.split(inner.unwrap_or(half)) else { return };
        let (l, mut r) = (spline::whole(Arc::new(l), s.id), spline::whole(Arc::new(r), s.id));
        r.a = l.b;
        wire.splice(first.., [l, r]);
    }
}

/// Copies a closed wire, with neighbours on one line or circle made into one.
fn join_up(wire: &[Segment], out: &mut Vec<Segment>) {
    let first = out.len();
    let mut run = Run::Other;
    // How many of the drawn segments are in the first one.
    let mut head = 0;
    for s in wire {
        match out[first..].last_mut().and_then(|last| Some((joined(last, s, &mut run)?, last))) {
            Some((both, last)) => *last = both,
            None => {
                run = run_of(s);
                out.push(s.clone());
            }
        }
        head += usize::from(out.len() == first + 1);
    }
    // The last one may go on around the start of the wire.
    if out.len() - first > 1 {
        let mut last = out[out.len() - 1].clone();
        let mut on = |s: &Segment| joined(&last, s, &mut run).map(|both| last = both).is_some();
        if wire[..head].iter().all(&mut on) {
            out[first] = last;
            out.pop();
        }
    }
}

fn run_of(s: &Segment) -> Run {
    let up = |p: Vec2| vec3(p.x, p.y, 0.0);
    match s.shape {
        Shape::Line => Run::line(up(s.a), up(s.b)),
        Shape::Arc { c, r, sweep } => Run::Arc(up(c), r, Vec3::Z * sweep.signum()),
        _ => Run::Other,
    }
}

/// Two segments that follow each other as one, if they are on one curve. All that
/// became `p` before is on `run`.
fn joined(p: &Segment, q: &Segment, run: &mut Run) -> Option<Segment> {
    let up = |p: Vec2| vec3(p.x, p.y, 0.0);
    match (&p.shape, &q.shape) {
        (Shape::Line, Shape::Line) => {
            run.goes_on(up(p.b), up(q.b)).then(|| Segment::line(p.a, q.b, p.id))
        }
        (&Shape::Arc { c, r, sweep }, &Shape::Arc { c: c2, r: r2, sweep: s2 }) => {
            let turn = sweep + s2;
            if !run.has_arc(up(c2), r2, Vec3::Z * s2.signum()) || turn.abs() > TAU + 1e-6 {
                return None;
            }
            if p.a == q.b {
                let shape = Shape::Arc { c, r, sweep: TAU.copysign(sweep) };
                return Some(Segment { a: p.a, b: p.a, shape, id: p.id });
            }
            // Past a full turn, the arc between the ends is only what is too much.
            let whole = |s: &Segment| matches!(s.shape, Shape::Arc { sweep, .. } if sweep.abs() > 0.5 * turn.abs());
            Segment::arc(p.a, q.b, c, sweep > 0.0, p.id).filter(|s| !s.is_ring() && whole(s))
        }
        (
            &Shape::Ellipse { c, u, a, b, from, sweep },
            &Shape::Ellipse { c: c2, u: u2, a: a2, b: b2, sweep: s2, .. },
        ) => {
            let same = (c, u, a, b) == (c2, u2, a2, b2) && sweep * s2 > 0.0;
            let turn = if p.a == q.b { TAU.copysign(sweep) } else { sweep + s2 };
            let shape = Shape::Ellipse { c, u, a, b, from, sweep: turn };
            (same && turn.abs() <= TAU).then_some(Segment { a: p.a, b: q.b, shape, id: p.id })
        }
        _ => None,
    }
}
