//! Drawing profiles.

use super::profile::{EXACT, Profile, ProfileError, Segment, SegmentId, Shape, dist, perp};
use super::spline;
use crate::TOL;
use crate::geom::nurbs::{NurbsCurve, NurbsError, Spacing};
use crate::math::vec::{vec2, vec3};
use crate::math::{Frame, Point, Vec2, atan2, sin_cos};
use std::f64::consts::TAU;

/// Which way around an arc goes, seen against the z axis of the frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    /// Counter-clockwise.
    Left,
    /// Clockwise.
    Right,
}

/// A drawing in the plane of a frame. It becomes a [`Profile`] with
/// [`build`](Draw::build).
///
/// `move_to` starts a wire, the `..._to` calls and `arc_through` add to it and
/// `close` ends it. Calls like `circle` and `rectangle` add a whole wire. Points
/// are given as `(x, y)`. Mistakes are kept until `build`, which reports the
/// first one, so calls can be chained:
///
/// ```
/// use heartwood::math::Frame;
/// use heartwood::sweep::{Profile, extrude};
/// use heartwood::math::Vec3;
///
/// let profile = Profile::on(Frame::WORLD)
///     .move_to((0.0, 0.0))
///     .line_to((40.0, 0.0))
///     .tangent_arc_to((40.0, 20.0))
///     .line_to((0.0, 20.0))
///     .close()
///     .circle((40.0, 10.0), 5.0)
///     .build()?;
/// let plate = extrude(&profile, Vec3::Z * 3.0)?;
/// assert_eq!(plate.face_count(), 7);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct Draw {
    frame: Frame,
    segs: Vec<Segment>,
    /// First segment of each wire.
    starts: Vec<u32>,
    /// Segments of the last wire as they were drawn. A free-form curve with
    /// corners is one of them.
    drawn: u32,
    /// First and current point of the wire that is being drawn.
    pen: Option<(Vec2, Vec2)>,
    error: Option<ProfileError>,
}

impl Draw {
    pub(crate) fn new(frame: Frame) -> Draw {
        Draw { frame, segs: Vec::new(), starts: Vec::new(), drawn: 0, pen: None, error: None }
    }

    /// Checks the drawing and makes a profile of it.
    pub fn build(&self) -> Result<Profile, ProfileError> {
        if let Some(e) = self.error {
            return Err(e);
        }
        if self.pen.is_some() {
            return Err(ProfileError::Open(self.starts.len() as u32 - 1));
        }
        Profile::from_wires(self.frame, &self.segs, &self.starts)
    }

    /// All segments so far, whether the last wire is closed or not.
    pub(crate) fn drawn_so_far(&self) -> Result<&[Segment], ProfileError> {
        self.error.map_or(Ok(&self.segs), Err)
    }

    #[cfg(test)]
    pub(super) fn segments(&self) -> &[Segment] {
        &self.segs
    }

    /// The number of the segment that is drawn next.
    fn id(&self) -> SegmentId {
        SegmentId { wire: (self.starts.len() as u32).saturating_sub(1), segment: self.drawn }
    }

    fn fail(&mut self, e: ProfileError) -> &mut Self {
        self.error.get_or_insert(e);
        self
    }

    /// Starts a new wire at `p`.
    pub fn move_to(&mut self, p: impl Into<Vec2>) -> &mut Self {
        if self.pen.is_some() {
            return self.fail(ProfileError::Open(self.starts.len() as u32 - 1));
        }
        let p = p.into();
        self.start_wire();
        self.pen = Some((p, p));
        self
    }

    fn start_wire(&mut self) {
        self.starts.push(self.segs.len() as u32);
        self.drawn = 0;
    }

    /// Adds what `make` returns for the current point and segment number.
    fn add(
        &mut self,
        make: impl FnOnce(&Draw, Vec2, SegmentId) -> Result<Segment, ProfileError>,
    ) -> &mut Self {
        self.add_all(|draw, at, id| Ok([make(draw, at, id)?]))
    }

    /// Adds the parts of one drawn segment.
    fn add_all<S: IntoIterator<Item = Segment>>(
        &mut self,
        make: impl FnOnce(&Draw, Vec2, SegmentId) -> Result<S, ProfileError>,
    ) -> &mut Self {
        if self.error.is_some() {
            return self;
        }
        let id = self.id();
        let Some((start, at)) = self.pen else { return self.fail(ProfileError::NoStart(id)) };
        match make(self, at, id) {
            Ok(parts) => {
                self.segs.extend(parts);
                self.pen = Some((start, self.segs.last().map_or(at, |s| s.b)));
                self.drawn += 1;
                self
            }
            Err(e) => self.fail(e),
        }
    }

    pub fn line_to(&mut self, p: impl Into<Vec2>) -> &mut Self {
        let p = p.into();
        self.add(|_, at, id| Ok(Segment::line(at, p, id)))
    }

    /// Adds the arc to `end` that passes through `mid`.
    pub fn arc_through(&mut self, mid: impl Into<Vec2>, end: impl Into<Vec2>) -> &mut Self {
        let (mid, end) = (mid.into(), end.into());
        self.add(|_, at, id| {
            let (d, e) = (mid - at, end - at);
            let (l, area) = (e.norm(), d.cross(e));
            if area.abs() <= EXACT * l {
                // On the chord to rounding, or in line with it but outside.
                let k = d.dot(e);
                let between = k > 0.0 && k < l * l;
                return between.then(|| Segment::line(at, end, id)).ok_or(ProfileError::BadArc(id));
            }
            let c = perp(d * e.dot(e) - e * d.dot(d)) * (0.5 / area);
            Segment::arc(at, end, at + c, area > 0.0, id).ok_or(ProfileError::BadArc(id))
        })
    }

    /// Adds the arc around `centre` to `end`. When `end` is the current point,
    /// this is the whole circle.
    pub fn arc_to(
        &mut self,
        centre: impl Into<Vec2>,
        end: impl Into<Vec2>,
        turn: Turn,
    ) -> &mut Self {
        let (c, end) = (centre.into(), end.into());
        self.add(|_, at, id| {
            Segment::arc(at, end, c, turn == Turn::Left, id).ok_or(ProfileError::BadArc(id))
        })
    }

    /// Adds the arc to `end` that goes on in the direction of the segment before
    /// it. It is a line when `end` lies straight ahead.
    pub fn tangent_arc_to(&mut self, end: impl Into<Vec2>) -> &mut Self {
        let end = end.into();
        self.add(|draw, at, id| {
            if id.segment == 0 {
                return Err(ProfileError::NoTangent(id));
            }
            let t = draw.segs.last().unwrap().directions().1;
            let e = end - at;
            // Distance of the end from the tangent line.
            let off = t.cross(e);
            if off.abs() <= EXACT {
                return if t.dot(e) > 0.0 {
                    Ok(Segment::line(at, end, id))
                } else {
                    Err(ProfileError::BadArc(id))
                };
            }
            let c = at + perp(t) * (e.dot(e) / (2.0 * off));
            Segment::arc(at, end, c, off > 0.0, id).ok_or(ProfileError::BadArc(id))
        })
    }

    /// Adds an arc of the ellipse around `centre` with half axes `radii`, the
    /// first of them turned by `tilt` radians from the x axis. The current point
    /// and `end` must lie on it.
    pub fn ellipse_arc_to(
        &mut self,
        centre: impl Into<Vec2>,
        radii: (f64, f64),
        tilt: f64,
        end: impl Into<Vec2>,
        turn: Turn,
    ) -> &mut Self {
        let (c, end) = (centre.into(), end.into());
        self.add(|_, at, id| {
            ellipse(c, radii, tilt, at, end, turn, id).ok_or(ProfileError::BadArc(id))
        })
    }

    /// Adds a smooth curve through the points, starting at the current one. It is
    /// a cubic spline that runs evenly by the distance between the points.
    pub fn spline_to<P: Into<Vec2> + Copy>(&mut self, points: &[P]) -> &mut Self {
        self.spline_with_directions(points, None, None)
    }

    /// Adds a smooth curve through the points that leaves the current one in the
    /// direction `start` and arrives at the last one in the direction `end`. The
    /// lengths of the directions do not matter.
    pub fn spline_with_directions<P: Into<Vec2> + Copy>(
        &mut self,
        points: &[P],
        start: Option<Vec2>,
        end: Option<Vec2>,
    ) -> &mut Self {
        self.free_form(|at| {
            let mut all = vec![up(at)];
            all.extend(points.iter().map(|&p| up(p.into())));
            NurbsCurve::interpolate(&all, 3, Spacing::Chord, (start.map(up), end.map(up)))
        })
    }

    /// Adds the Bézier curve that starts at the current point and has the given
    /// control points after it. The last one is its end.
    pub fn bezier_to<P: Into<Vec2> + Copy>(&mut self, points: &[P]) -> &mut Self {
        self.free_form(|at| {
            let mut all = vec![up(at)];
            all.extend(points.iter().map(|&p| up(p.into())));
            let m = points.len();
            let knots = [vec![0.0; m + 1], vec![1.0; m + 1]].concat();
            NurbsCurve::new(m, knots, all, None)
        })
    }

    /// Adds a NURBS curve in the coordinates of the drawing, with `z = 0`. It
    /// must start at the current point.
    pub fn curve_to(&mut self, c: &NurbsCurve) -> &mut Self {
        self.add_all(|_, at, id| {
            let (a, b) = (c.eval(c.domain().0), c.eval(c.domain().1));
            let flat = |h: &[f64; 4]| (h[2] / h[3]).abs() <= EXACT;
            if !c.control_points().iter().all(flat) || dist(spline::flat(a), at) > TOL {
                return Err(ProfileError::Misplaced(id));
            }
            let c = spline::with_ends(&spline::mapped_flat(c, |p| p), at, spline::flat(b));
            spline::segments(&c, id).ok_or(ProfileError::Cusp(id))
        })
    }

    fn free_form(
        &mut self,
        make: impl FnOnce(Vec2) -> Result<NurbsCurve, NurbsError>,
    ) -> &mut Self {
        self.add_all(|_, at, id| {
            let c = make(at).map_err(|e| ProfileError::BadCurve(id, e))?;
            // Interpolation only comes to within rounding of the points.
            let c = spline::with_ends(&c, at, spline::flat(c.eval(c.domain().1)));
            spline::segments(&c, id).ok_or(ProfileError::Cusp(id))
        })
    }

    /// A smooth closed curve through the points.
    pub fn closed_spline<P: Into<Vec2> + Copy>(&mut self, points: &[P]) -> &mut Self {
        let Some(&first) = points.first() else {
            return self.fail(ProfileError::Empty);
        };
        let lift = |p: Vec2| vec3(p.x, p.y, 0.0);
        let mut all: Vec<Point> = points.iter().map(|&p| lift(p.into())).collect();
        if all.len() > 1 && all[0] == all[all.len() - 1] {
            all.pop();
        }
        self.move_to(first).free_form(|_| spline::through_closed(&all)).close()
    }

    /// Ends the wire, with a line back to where it started unless it is there
    /// already.
    pub fn close(&mut self) -> &mut Self {
        if self.error.is_some() {
            return self;
        }
        let Some((start, at)) = self.pen else {
            return self.fail(ProfileError::NoStart(self.id()));
        };
        if self.starts.last() == Some(&(self.segs.len() as u32)) {
            return self.fail(ProfileError::NoArea(self.starts.len() as u32 - 1));
        }
        if dist(at, start) > TOL {
            self.line_to(start);
        } else if at != start {
            // Make the last end the very same point as the first.
            let last = self.segs.last_mut().unwrap();
            let id = last.id;
            match last.with_ends(last.a, start) {
                Some(s) => *last = s,
                None => return self.fail(ProfileError::BadArc(id)),
            }
        }
        self.pen = None;
        self
    }

    /// Fails with a wire of its own that has a radius of the wrong size.
    fn bad_radius(&mut self) -> &mut Self {
        self.start_wire();
        self.fail(ProfileError::BadArc(self.id()))
    }

    pub fn circle(&mut self, centre: impl Into<Vec2>, radius: f64) -> &mut Self {
        if radius.is_nan() || radius <= TOL {
            return self.bad_radius();
        }
        let c = centre.into();
        let a = c + vec2(radius, 0.0);
        self.move_to(a).arc_to(c, a, Turn::Left).close()
    }

    /// An ellipse with half axes `radii`, the first of them turned by `tilt`
    /// radians from the x axis.
    pub fn ellipse(&mut self, centre: impl Into<Vec2>, radii: (f64, f64), tilt: f64) -> &mut Self {
        let c = centre.into();
        let (s, k) = sin_cos(tilt);
        let a = c + vec2(k, s) * radii.0;
        self.move_to(a).ellipse_arc_to(c, radii, tilt, a, Turn::Left).close()
    }

    pub fn polygon<P: Into<Vec2> + Copy>(&mut self, corners: &[P]) -> &mut Self {
        let Some((first, rest)) = corners.split_first() else {
            return self.fail(ProfileError::Empty);
        };
        self.move_to(*first);
        for &p in rest {
            self.line_to(p);
        }
        self.close()
    }

    /// A rectangle between two opposite corners.
    pub fn rectangle(&mut self, a: impl Into<Vec2>, b: impl Into<Vec2>) -> &mut Self {
        let (a, b) = (a.into(), b.into());
        self.polygon(&[a, vec2(b.x, a.y), b, vec2(a.x, b.y)])
    }

    /// A rectangle between two opposite corners, with its corners rounded by
    /// `radius`.
    pub fn rounded_rectangle(
        &mut self,
        a: impl Into<Vec2>,
        b: impl Into<Vec2>,
        radius: f64,
    ) -> &mut Self {
        let (a, b, r) = (a.into(), b.into(), radius);
        let (lo, hi) = (vec2(a.x.min(b.x), a.y.min(b.y)), vec2(a.x.max(b.x), a.y.max(b.y)));
        let room = 0.5 * (hi.x - lo.x).min(hi.y - lo.y);
        if !(r > TOL && r <= room + EXACT) {
            return self.bad_radius();
        }
        let r = r.min(room);
        let (i, o) = (vec2(lo.x + r, lo.y + r), vec2(hi.x - r, hi.y - r));
        self.move_to((i.x, lo.y));
        // Sides that the corners use up have no length.
        for (p, c, q) in [
            ((o.x, lo.y), (o.x, i.y), (hi.x, i.y)),
            ((hi.x, o.y), (o.x, o.y), (o.x, hi.y)),
            ((i.x, hi.y), (i.x, o.y), (lo.x, o.y)),
            ((lo.x, i.y), (i.x, i.y), (i.x, lo.y)),
        ] {
            if self.pen.is_some_and(|x| dist(x.1, p.into()) > TOL) {
                self.line_to(p);
            }
            self.arc_to(c, q, Turn::Left);
        }
        self.close()
    }

    /// The outline of a disc of the given radius that moves from `a` to `b`.
    pub fn slot(&mut self, a: impl Into<Vec2>, b: impl Into<Vec2>, radius: f64) -> &mut Self {
        let (a, b) = (a.into(), b.into());
        let l = dist(a, b);
        if l <= TOL || radius.is_nan() || radius <= TOL {
            return self.circle(a, radius);
        }
        let w = perp(b - a) * (radius / l);
        self.move_to(a - w)
            .line_to(b - w)
            .arc_to(b, b + w, Turn::Left)
            .line_to(a + w)
            .arc_to(a, a - w, Turn::Left)
            .close()
    }
}

fn up(p: Vec2) -> Point {
    vec3(p.x, p.y, 0.0)
}

fn ellipse(
    c: Vec2,
    (a, b): (f64, f64),
    tilt: f64,
    start: Vec2,
    end: Vec2,
    turn: Turn,
    id: SegmentId,
) -> Option<Segment> {
    if !(a > TOL && b > TOL) {
        return None;
    }
    if (a - b).abs() <= EXACT {
        return Segment::arc(start, end, c, turn == Turn::Left, id);
    }
    let (s, k) = sin_cos(tilt);
    let u = vec2(k, s);
    let angle = |p: Vec2| -> Option<f64> {
        let d = p - c;
        let t = atan2(u.cross(d) / b, d.dot(u) / a);
        let (sn, cs) = sin_cos(t);
        (dist(p, c + u * (a * cs) + perp(u) * (b * sn)) <= EXACT).then_some(t)
    };
    let (from, to) = (angle(start)?, angle(end)?);
    let way = if turn == Turn::Left { 1.0 } else { -1.0 };
    let same = dist(start, end) <= TOL;
    let sweep = (to - from) * way;
    let sweep = if same { TAU } else { sweep - (sweep / TAU).floor() * TAU };
    let shape = Shape::Ellipse { c, u, a, b, from, sweep: sweep * way };
    Some(Segment { a: start, b: if same { start } else { end }, shape, id })
}
