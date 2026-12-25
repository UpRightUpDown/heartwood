//! Profiles moved along a path.

use super::elbow;
use super::motion::{Law, Progress, Stretch, Stuck, Turning, leads, stand, support};
use super::overlap::{self, Leg};
use super::path::{Path, PathError, Piece, Way};
use super::profile::{EXACT, Profile, Segment, Wire, reverse};
use super::section::Cut;
use super::tube::{Axle, Course, Stop, Tube};
use super::{Shape, SweepError, limits};
use crate::TOL;
use crate::math::vec::vec2;
use crate::math::{Frame, Transform, Vec2, Vec3, atan2};
use crate::topo::Body;
use std::f64::consts::{PI, TAU};

/// How a profile goes along a path, for [`pipe_with`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PipeOptions {
    pub turning: Turning,
    /// Angle by which the profile turns about the path on its way, right-handed
    /// and evenly by length. It goes together with [`Turning::Least`] only. Around
    /// a closed path it must be a whole number of turns.
    pub twist: f64,
    /// Size of the profile at the end of the path. It starts with size one and
    /// changes evenly by length, about the point where the path comes through.
    pub scale: f64,
    /// How far the walls may be from the exact sweep. Lines, bends and shifts are
    /// exact, unless the profile turns or grows on them. The other walls are made of
    /// pieces. For each piece this bounds how far any point of it is from the exact
    /// sweep of the section that it starts with.
    ///
    /// How far a section has turned about the path adds up from piece to piece, and
    /// so do the errors of it. Nothing bounds their sum but the number of pieces. It
    /// is far smaller in fact: on random curves on spheres, where the last section is
    /// known, its corners were off by less than 1e-12. What rounding costs comes on
    /// top.
    pub tolerance: f64,
}

impl Default for PipeOptions {
    fn default() -> PipeOptions {
        PipeOptions { turning: Turning::Least, twist: 0.0, scale: 1.0, tolerance: PIPE_TOLERANCE }
    }
}

/// A hundredth of [`TOL`]. The walls are of degree seven, so ten times more would
/// only save a quarter of them.
pub(super) const PIPE_TOLERANCE: f64 = EXACT;

/// Moves a profile along a path that starts in its plane and square to it. The
/// profile stays where it was drawn and moves with the path like a rigid body,
/// without turning about it.
///
/// Lines sweep like extrusions and arcs like turns. Where two lines meet at an
/// angle, both are cut on the plane halfway between them. An arc can have such a corner
/// with a line or an arc in its own plane. There the walls over one point of the profile
/// go on straight until they meet, or end where they cross. Along a free-form curve
/// the walls are free-form surfaces with a [`tolerance`](PipeOptions::tolerance) of
/// a hundredth of [`TOL`]. A closed path gives a ring without ends.
///
/// The sweep is refused when the profile reaches across the axis of a bend, or
/// when the sweep would run into itself further along. Between lines and arcs, coming
/// closer than about a five thousandth of the size of the profile is refused as well,
/// with [`PathError::NotProved`].
pub fn pipe(p: &Profile, path: &Path) -> Result<Body, SweepError> {
    pipe_with(p, path, &PipeOptions::default())
}

/// Moves a profile along a path like [`pipe`], and lets it turn or grow on the
/// way.
///
/// ```
/// use heartwood::math::Vec3;
/// use heartwood::math::vec::vec3;
/// use heartwood::sweep::{Path, PipeOptions, Profile, pipe_with};
///
/// let mut path = Path::start(Vec3::ZERO);
/// path.spline_to(&[vec3(10.0, 2.0, 0.0), vec3(20.0, 0.0, 5.0)]);
/// let bar = Profile::on(path.start_frame()).rectangle((-1.0, -1.0), (1.0, 1.0)).build()?;
/// let options = PipeOptions { twist: 1.5, scale: 0.5, ..Default::default() };
/// let body = pipe_with(&bar, &path, &options)?;
/// assert_eq!(body.face_count(), 6);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn pipe_with(p: &Profile, path: &Path, o: &PipeOptions) -> Result<Body, SweepError> {
    limits::starts_within_reach(p)?;
    let (pieces, names, closed) = path.pieces()?;
    o.check(closed)?;
    let first = &pieces[0];
    let along = first.directions().0;
    let mut f = p.frame;
    if closed {
        // The path may start in the middle of its first piece, which then began
        // before the profile.
        f = first.back_to_start(path.start_point(), &f);
    }
    let at = f.to_local(first.a);
    let mut segs: Vec<Segment> = p.segs.clone();
    let mut at = vec2(at.x, at.y);
    if along.dot(f.z) < 0.0 {
        // The path leaves at the back, from where the drawing looks mirrored.
        segs.iter_mut().for_each(|s| *s = s.mirrored());
        p.wires.iter().for_each(|w| reverse(&mut segs[w.range()]));
        f = f.flipped();
        at.y = -at.y;
    }
    // From here on the path runs through the origin of the profile.
    segs.iter_mut().for_each(|s| *s = s.seen_from(at, vec2(1.0, 0.0), vec2(0.0, 1.0)));
    let reach = reach(&segs);
    let slanted = match o.turning {
        Turning::Fixed => along.dot(f.z) < 1e-9,
        _ => along.cross(f.z).norm() * reach.max(1.0) > EXACT,
    };
    if slanted || (first.a - f.o).dot(f.z).abs() > TOL {
        return Err(PathError::NotSquare.into());
    }
    if o.scale < 1.0 {
        // The size changes evenly, so the profile is smallest at the end.
        let last: Vec<Segment> = segs.iter().map(|s| s.scaled(o.scale)).collect();
        limits::still_a_profile(&last, &p.wires).map_err(SweepError::TooSmall)?;
    }
    let walk = Walk { segs: &segs, wires: &p.wires, pieces: &pieces, closed, f, reach, o };
    let name = |i: u32| names[i as usize];
    let corners = walk.corners();
    if !corners.is_empty() {
        return elbow::sweep(&walk, &corners).map_err(|e| match e {
            SweepError::Path(e) => rename(e, name).into(),
            e => e,
        });
    }
    let tube = walk.around().map_err(|e| rename(e, name))?;
    let b = tube.assemble(tube.walls()?, walk.size());
    walk.stays_clear(&tube).map_err(|e| rename(e, name))?;
    limits::within_reach(b)
}

impl PipeOptions {
    fn check(&self, closed: bool) -> Result<(), PathError> {
        let turns = self.twist / TAU;
        let least = self.turning == Turning::Least;
        if !self.twist.is_finite()
            || self.twist != 0.0 && !least
            || closed && (turns - turns.round()).abs() > 1e-9
        {
            return Err(PathError::BadTwist);
        }
        if !(self.scale > 0.0 && self.scale.is_finite()) || closed && self.scale != 1.0 {
            return Err(PathError::BadScale);
        }
        if !(self.tolerance > 0.0) {
            return Err(PathError::BadTolerance);
        }
        if let Turning::Upright(up) = self.turning
            && up.try_unit().is_none()
        {
            return Err(PathError::AlongGuide(0));
        }
        Ok(())
    }
}

/// Gives the pieces in an error other numbers.
pub(super) fn rename(e: PathError, name: impl Fn(u32) -> u32) -> PathError {
    match e {
        PathError::Kink(i, angle) => PathError::Kink(name(i), angle),
        PathError::TurnsBack(i) => PathError::TurnsBack(name(i)),
        PathError::TooTight(i) => PathError::TooTight(name(i)),
        PathError::TooShort(i) => PathError::TooShort(name(i)),
        PathError::Contact(i, j) => PathError::Contact(name(i), name(j)),
        PathError::NotProved(i, j) => PathError::NotProved(name(i), name(j)),
        PathError::Stops(i) => PathError::Stops(name(i)),
        PathError::AlongGuide(i) => PathError::AlongGuide(name(i)),
        e => e,
    }
}

/// Radius of a circle about the origin that holds the profile.
pub(super) fn reach(segs: &[Segment]) -> f64 {
    let far = |s: &Segment| match s.shape {
        Shape::Line => s.a.norm(),
        Shape::Arc { c, r, .. } if s.is_ring() || s.spans(c) => c.norm() + r,
        Shape::Arc { .. } => s.a.norm().max(s.b.norm()),
        Shape::Ellipse { c, a, b, .. } => c.norm() + a.max(b),
        Shape::Spline(ref c) => super::spline::nets(c)
            .flatten()
            .map(|h| super::spline::place(&h).norm())
            .fold(0.0, f64::max),
    };
    segs.iter().map(far).fold(0.0, f64::max)
}

/// A profile on its way.
#[derive(Clone, Copy)]
pub(super) struct Walk<'a> {
    pub segs: &'a [Segment],
    pub wires: &'a [Wire],
    pub pieces: &'a [Piece],
    pub closed: bool,
    /// The profile at the start, with `z` along the sweep.
    pub f: Frame,
    pub reach: f64,
    pub o: &'a PipeOptions,
}

impl<'a> Walk<'a> {
    /// A length that no wall exceeds.
    pub fn size(&self) -> f64 {
        let long: f64 = self.pieces.iter().map(|p| p.length()).sum();
        long + 2.0 * self.reach * self.o.scale.max(1.0)
    }

    /// Whether nothing turns or grows on the way.
    fn is_bare(&self) -> bool {
        self.o.twist == 0.0 && self.o.scale == 1.0 && self.o.turning != Turning::Fixed
    }

    /// The largest coordinate on the way, or more.
    fn far(&self) -> f64 {
        self.pieces.iter().map(|p| p.far()).fold(self.reach, f64::max)
    }

    /// How far walls may be from each other where one goes on in the other. Far out,
    /// rounding alone moves corners by more than [`EXACT`].
    pub fn step(&self) -> f64 {
        EXACT.max(4e-15 * self.far())
    }

    /// Whether the path goes on smoothly when it changes from `s` to `t`.
    fn goes_on(&self, s: Vec3, t: Vec3, step: f64) -> bool {
        s.dot(t) > 0.0 && s.cross(t).norm() * self.reach.max(1.0) <= step
    }

    /// The pieces that start at an angle to the one before them, if one of these
    /// angles is not between two lines. Between lines alone, the walls themselves can
    /// end in the plane halfway. With a twist and the like there is no way around a
    /// corner next to an arc.
    fn corners(&self) -> Vec<usize> {
        if !self.is_bare() {
            return Vec::new();
        }
        let (m, step) = (self.pieces.len(), self.step());
        let around = |k: usize| [&self.pieces[(k + m - 1) % m], &self.pieces[k]];
        let sharp = |k: usize| {
            let [p, q] = around(k);
            !self.goes_on(p.directions().1, q.directions().0, step)
        };
        let bent = |&k: &usize| !around(k).iter().all(|p| p.is_line());
        let from = usize::from(!self.closed || m == 1);
        let mut all: Vec<usize> = (from..m).filter(|&k| sharp(k)).collect();
        if !all.iter().any(bent) {
            all.clear();
        }
        all
    }

    /// The first axis of the profile after a corner in front of piece `k`, where the
    /// path turns from `s` to `t` by the smallest rotation.
    pub fn around_corner(&self, k: usize, s: Vec3, t: Vec3, x: Vec3) -> Result<Vec3, PathError> {
        if 1.0 + s.dot(t) < 1e-6 {
            return Err(PathError::TurnsBack(k as u32));
        }
        let turned = elbow::around(s, t, x);
        if let Turning::Upright(up) = self.o.turning {
            let level = |t: Vec3, x: Vec3| x.dot(up.cross(t).unit());
            let off = level(s, x) - level(t, turned);
            if off.abs() * self.reach > EXACT {
                return Err(PathError::Kink(k as u32, s.angle(t)));
            }
        }
        Ok(turned)
    }

    /// Whether the profile comes back to `f` as it was there, up to its turn about the
    /// path. For a round one that makes no difference.
    pub fn comes_back(&self, f: &Frame, end: Vec3) -> bool {
        atan2(end.dot(f.y), end.dot(f.x)).abs() * self.reach <= EXACT || self.is_round()
    }

    /// Whether the profile is one circle about the path, or several.
    fn is_round(&self) -> bool {
        self.segs.iter().all(|s| match s.shape {
            Shape::Arc { c, .. } => s.is_ring() && c.norm() <= EXACT,
            _ => false,
        })
    }

    /// All of the path. A closed one ends as it began.
    fn around(&self) -> Result<Tube<'a>, PathError> {
        let (mut tube, end) = self.walk(self.o.twist)?;
        if !self.closed {
            return Ok(tube);
        }
        let f = tube.stops[0].cut.f;
        let off = atan2(end.x.dot(f.y), end.x.dot(f.x));
        if off.abs() * self.reach > EXACT {
            let sharp = tube.stops.iter().any(|s| !s.cut.is_square());
            let simple = tube.layers.iter().all(|l| !matches!(l.0, Course::Free(_)));
            if (sharp || simple) && self.is_round() {
                return Ok(tube);
            }
            if sharp || self.o.turning != Turning::Least {
                return Err(PathError::Twisted);
            }
            tube = self.walk(self.o.twist - off)?.0;
        }
        tube.join();
        Ok(tube)
    }

    /// Follows the path from its start to its end.
    pub fn walk(&self, twist: f64) -> Result<(Tube<'a>, Progress), PathError> {
        let (pieces, m) = (self.pieces, self.pieces.len());
        let turning = self.o.turning;
        let fixed = turning == Turning::Fixed;
        let steady = self.o.scale == 1.0;
        let bare = twist == 0.0 && steady && !fixed;
        let total = if bare { 1.0 } else { pieces.iter().map(|p| p.length()).sum() };
        let (far, step) = (self.far(), self.step());
        let law = Law {
            turning,
            twist: twist / total,
            grow: (self.o.scale - 1.0) / total,
            reach: self.reach,
            tol: self.o.tolerance.max(1e-14 * far),
            far,
        };
        let mut tube = Tube {
            segs: self.segs,
            wires: self.wires,
            stops: Vec::with_capacity(m + 1),
            layers: Vec::with_capacity(m),
            closed: self.closed,
        };
        let size = |at: &Progress| if steady { 1.0 } else { 1.0 + law.grow * at.length };
        let mut at = Progress { length: 0.0, t: self.f.z, x: self.f.x };
        for i in 0..=m {
            let last = i == m;
            if last && !self.closed {
                let f = Frame::from_zx(pieces[m - 1].b, at.t, at.x);
                tube.stops.push(Stop::new(Cut::square(f), self.segs, size(&at)));
                break;
            }
            let (p, name) = (&pieces[i % m], (i % m) as u32);
            let t = if fixed { at.t } else { p.directions().0 };
            let mut slope = Vec2::default();
            let before = if i > 0 { Some(i - 1) } else { (self.closed && m > 1).then(|| m - 1) };
            if let Some(j) = before.filter(|_| !fixed) {
                let s = pieces[j].directions().1;
                let k = s.dot(t);
                if !self.goes_on(s, t, step) {
                    if !(bare && p.is_line() && pieces[j].is_line()) {
                        return Err(PathError::Kink(name, s.angle(t)));
                    }
                    let n = s + t;
                    let slant =
                        |f: &Frame, t: Vec3| vec2(f.x.dot(n), f.y.dot(n)) * (-1.0 / t.dot(n));
                    if i > 0 {
                        let old = Frame::from_zx(p.a, s, at.x);
                        if let Some((Course::Line { slopes, .. }, _)) = tube.layers.last_mut() {
                            slopes[1] = slant(&old, s);
                        }
                        at.x = self.around_corner(name as usize, s, t, at.x)?;
                    } else if 1.0 + k < 1e-6 {
                        return Err(PathError::TurnsBack(name));
                    }
                    slope = slant(&Frame::from_zx(p.a, t, at.x), t);
                }
            }
            let f = Frame::from_zx(p.a, t, at.x);
            (at.t, at.x) = (f.z, f.x);
            if last {
                break;
            }
            tube.stops.push(Stop::new(Cut { f, g: slope }, self.segs, size(&at)));
            self.advance(p, name, &law, &f, slope, &mut at, &mut tube)?;
        }
        for (k, (course, i)) in tube.layers.iter().enumerate() {
            let thick = match course {
                Course::Line { long, slopes: [g, h], .. } => {
                    long - support(self.segs, *g - *h) > TOL
                }
                Course::Free(all) => {
                    let from = &tube.stops[k].cut.f;
                    all.iter().any(|s| limits::rise(from, &s.end(), self.segs) > TOL)
                }
                // Looked at when it was added.
                Course::Bend { .. } => true,
            };
            if !thick {
                return Err(PathError::TooShort(*i));
            }
        }
        Ok((tube, at))
    }

    /// Adds the layers for one piece of the path, which starts at `f`.
    #[allow(clippy::too_many_arguments)]
    fn advance(
        &self,
        p: &Piece,
        name: u32,
        law: &Law,
        f: &Frame,
        slope: Vec2,
        at: &mut Progress,
        tube: &mut Tube<'a>,
    ) -> Result<(), PathError> {
        let (steady, fixed) = (self.o.scale == 1.0, self.o.turning == Turning::Fixed);
        let bare = law.twist == 0.0 && steady && !fixed;
        let size = |l: f64| if steady { 1.0 } else { 1.0 + law.grow * l };
        if let Turning::Upright(up) = self.o.turning
            && up.unit().cross(f.z).norm() < 1e-3
        {
            return Err(PathError::AlongGuide(name));
        }
        let tight = PathError::TooTight(name);
        let forwards = |all: &[Stretch]| all.iter().all(|s| s.forwards(self.segs, self.reach));
        match &p.way {
            Way::Line if bare => {
                let long = p.length();
                at.length += long;
                let course = Course::Line { f: *f, long, slopes: [slope, Vec2::default()] };
                tube.layers.push((course, name));
            }
            Way::Line if law.twist == 0.0 => {
                let (long, g) = (p.length(), Frame { o: p.b, ..*f });
                let from = stand(f, size(at.length));
                at.length += long;
                let s = Stretch::straight(&from, &stand(&g, size(at.length)), long);
                if !((p.b - p.a).dot(f.z) > 0.0 && forwards(std::slice::from_ref(&s))) {
                    return Err(tight);
                }
                tube.layers.push((Course::Free(vec![s]), name));
            }
            Way::Bend(b)
                if bare
                    && match self.o.turning {
                        Turning::Upright(up) => up.unit().cross(b.axis).norm() <= 1e-12,
                        _ => true,
                    } =>
            {
                let toward = f.dir_to_local(b.c - p.a).unit();
                let near = p.a.dist(b.c) - support(self.segs, vec2(toward.x, toward.y));
                if near <= TOL {
                    return Err(tight);
                }
                let ring = self.closed && self.pieces.len() == 1;
                if !ring && !limits::turns(near, b.angle) {
                    // It is too short, or comes back to where it began.
                    let short = b.angle < PI;
                    return Err(if short {
                        PathError::TooShort(name)
                    } else {
                        PathError::Contact(name, name)
                    });
                }
                let course =
                    Course::Bend { axle: Axle::new(f, b.c), axis: (b.c, b.axis), angle: b.angle };
                tube.layers.push((course, name));
                let turn = Transform::rotate(crate::math::Point::ZERO, b.axis, b.angle);
                (at.t, at.x) = (turn.dir(f.z), turn.dir(f.x));
                at.length += p.length();
            }
            _ if fixed && steady => {
                let nets = p.nets();
                if !nets.iter().all(|(net, _)| leads(net, f.z)) {
                    return Err(tight);
                }
                let shift = |(net, long): &(Vec<_>, f64)| Stretch::shift(net, (f.x, f.y), *long);
                tube.layers.push((Course::Free(nets.iter().map(shift).collect()), name));
                at.length += p.length();
            }
            _ => {
                let nets = p.nets();
                let mut all: Vec<Stretch> = Vec::new();
                for (n, (net, long)) in nets.iter().enumerate() {
                    if n > 0 && law.crease(&nets[n - 1].0, net, at) > EXACT {
                        tube.layers.push((Course::Free(std::mem::take(&mut all)), name));
                        let h = &net[0];
                        let o = Vec3::new(h[0], h[1], h[2]) / h[3];
                        let cut = Cut::square(Frame::from_zx(o, at.t, at.x));
                        tube.stops.push(Stop::new(cut, self.segs, size(at.length)));
                    }
                    let from = all.len();
                    law.follow(net, *long, at, &mut all).map_err(|e| match e {
                        Stuck::Stops => PathError::Stops(name),
                        Stuck::AlongGuide => PathError::AlongGuide(name),
                    })?;
                    if !forwards(&all[from..]) {
                        return Err(tight);
                    }
                }
                // Around a closed curve the walls may bend where it closes.
                let (first, last) = (&nets[0].0, &nets[nets.len() - 1].0);
                let rest = if self.closed
                    && self.pieces.len() == 1
                    && tube.layers.is_empty()
                    && law.crease(last, first, at) > EXACT
                {
                    let rest = all.split_off(all.len() / 2);
                    let (o, a) = (rest[0].o.0[0], rest[0].a.0[0]);
                    let z = a.cross(rest[0].b.0[0]);
                    let cut = Cut::square(Frame::from_zx(o, z, a));
                    tube.stops.push(Stop::new(cut, self.segs, 1.0));
                    Some(rest)
                } else {
                    None
                };
                tube.layers.push((Course::Free(all), name));
                tube.layers.extend(rest.map(|r| (Course::Free(r), name)));
            }
        }
        Ok(())
    }

    /// The same profile on its way along some other pieces, from a place at their start.
    pub fn at<'b>(&'b self, pieces: &'b [Piece], f: Frame) -> Walk<'b> {
        Walk { pieces, closed: false, f, ..*self }
    }

    /// Refuses a smooth part of a sweep that may meet itself.
    pub fn stays_clear_of_itself(&self) -> Result<(), PathError> {
        let (tube, _) = self.walk(0.0)?;
        self.stays_clear(&tube)
    }

    /// Refuses a sweep whose walls meet, or may do so.
    pub fn stays_clear(&self, tube: &Tube) -> Result<(), PathError> {
        let m = tube.stops.len();
        let legs: Option<Vec<Leg>> = tube
            .layers
            .iter()
            .enumerate()
            .map(|(i, (course, name))| {
                let ends = [&tube.stops[i].cut, &tube.stops[(i + 1) % m].cut];
                let slopes = match course {
                    Course::Free(_) => return None,
                    Course::Line { slopes, .. } => slopes.map(|g| g.norm()),
                    Course::Bend { .. } => [0.0; 2],
                };
                let ends = ends.map(|c| c.plane().z);
                Some(Leg {
                    piece: &self.pieces[*name as usize],
                    f: tube.stops[i].cut.f,
                    ends,
                    slopes,
                })
            })
            .collect();
        match legs {
            Some(l) => overlap::find(&l, self.closed, self.segs, self.wires, self.reach),
            None => tube.prove(),
        }
    }
}
