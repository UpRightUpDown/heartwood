//! Profiles moved along a helix: threads, springs and twisted bars.

use super::carrier::Wall;
use super::motion::{Screw, Stand, pieces_of_turn, stand};
use super::path::PathError;
use super::pipe::PIPE_TOLERANCE;
use super::profile::{EXACT, Profile, Segment, Shape, reverse};
use super::section::Cut;
use super::tube::{Course, Stop, Tube};
use super::{SweepError, limits, pipe};
use crate::TOL;
use crate::geom::Surface;
use crate::geom::nurbs::{Hom, NurbsCurve};
use crate::math::vec::vec2;
use crate::math::{Aabb, Frame, Point, Vec3, hypot};
use crate::topo::Body;
use std::f64::consts::TAU;

/// A curve that turns evenly about an axis while it goes along it.
///
/// ```
/// use heartwood::math::Frame;
/// use heartwood::sweep::{Helix, Profile, coil};
///
/// // A spring of five turns.
/// let helix = Helix::new(Frame::WORLD, 10.0, 4.0, 5.0);
/// let wire = Profile::on(helix.start_frame()).circle((0.0, 0.0), 1.0).build()?;
/// let spring = coil(&wire, &helix)?;
/// assert_eq!(spring.face_count(), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Helix {
    /// The helix turns about `z` and starts on the side of `x`.
    pub frame: Frame,
    /// Distance from the axis at the start.
    pub radius: f64,
    /// How far it goes along the axis with each turn.
    pub pitch: f64,
    /// Number of turns, whole or not.
    pub turns: f64,
    /// By how much the radius grows with each turn.
    pub widening: f64,
    /// Whether it goes round the other way than the thread of a common screw.
    pub left_handed: bool,
}

impl Helix {
    /// More turns than this are refused. A rod of three metres with a thread of one
    /// millimetre has as many. It takes about two seconds and 900 MB to make, and both
    /// grow with the number of turns.
    pub const MOST_TURNS: f64 = 3000.0;

    /// A helix with one radius, right-handed like the thread of a common screw.
    pub fn new(frame: Frame, radius: f64, pitch: f64, turns: f64) -> Helix {
        Helix { frame, radius, pitch, turns, widening: 0.0, left_handed: false }
    }

    /// The same helix on a cone whose side has this angle to the axis, as for a
    /// pipe thread. The radius grows with a positive angle.
    pub fn tapered(self, angle: f64) -> Helix {
        Helix { widening: self.pitch * libm::tan(angle), ..self }
    }

    pub fn left_handed(self) -> Helix {
        Helix { left_handed: true, ..self }
    }

    fn check(&self) -> Result<(), PathError> {
        let f = &self.frame;
        let all = [self.radius, self.pitch, self.turns, self.widening];
        let fine = all.iter().all(|x| x.is_finite() && x.abs() <= 2.0 * crate::REACH)
            && [f.o, f.x, f.y, f.z].iter().all(|v| v.abs().max_elem() <= 2.0 * crate::REACH)
            && self.turns > 0.0
            && self.turns <= Helix::MOST_TURNS;
        if fine { Ok(()) } else { Err(PathError::BadHelix) }
    }

    fn screw(&self) -> Screw {
        let way = if self.left_handed { -1.0 } else { 1.0 };
        Screw {
            o: self.frame.o,
            z: self.frame.z,
            angle: way * TAU * self.turns,
            rise: self.pitch * self.turns,
            out: self.frame.x,
            grow: self.widening * self.turns,
        }
    }

    fn start(&self) -> Point {
        self.frame.o + self.frame.x * self.radius
    }

    /// A frame at the start of the helix with `z` along it and `x` away from the
    /// axis, for drawing the profile of a spring on.
    pub fn start_frame(&self) -> Frame {
        let s = self.screw();
        let along = s.speed(self.start());
        Frame::from_zx(self.start(), along, self.frame.x)
    }

    /// The point after a number of turns.
    pub fn point_at(&self, turns: f64) -> Point {
        let s = Stand { o: self.start(), a: self.frame.x, b: self.frame.y };
        self.screw().at(&s, turns / self.turns).o
    }

    /// The helix as a free-form curve that is nowhere farther from it than
    /// `tolerance`, for a [`Path`](super::Path) that goes on at its ends.
    pub fn curve(&self, tolerance: f64) -> Result<NurbsCurve, PathError> {
        self.check()?;
        if !(tolerance > 0.0) {
            return Err(PathError::BadTolerance);
        }
        let (s, r) = (self.screw(), self.radius.abs().max((self.radius + self.grown()).abs()));
        if !(r > crate::TOL) {
            return Err(PathError::BadHelix);
        }
        let at = Stand { o: self.start(), a: Vec3::ZERO, b: Vec3::ZERO };
        let all = s.stretches(&at, pieces_of_turn(s.angle, r, tolerance.max(1e-14 * r)));
        let (degree, knots, rows) = super::tube::rows(&all, &[[0.0, 0.0, 1.0]]);
        let points: Vec<Hom> = rows.concat();
        NurbsCurve::from_homogeneous(degree, knots, points).map_err(|_| PathError::BadHelix)
    }

    fn grown(&self) -> f64 {
        self.widening * self.turns
    }
}

/// Moves a profile along a helix, like a cutter that makes a thread: it turns
/// about the axis of the helix, goes along it, and moves away from it if the helix
/// widens. The profile can lie in any plane that this motion leaves:
///
/// * A plane through the axis gives a thread with exactly this section.
/// * The [`start_frame`](Helix::start_frame) of the helix gives a spring.
/// * A plane square to the axis gives a twisted bar or a helical gear.
///
/// The profile starts where it was drawn. The radius of the helix has no say in
/// it, and moves the start frame only.
///
/// Lines along the axis sweep out a cylinder or a cone, and so do arcs about it.
/// All other walls are free-form surfaces that come closer to the exact sweep
/// than a hundredth of [`TOL`](crate::TOL). The sweep is refused if it runs into
/// itself, as when two turns touch.
pub fn coil(p: &Profile, h: &Helix) -> Result<Body, SweepError> {
    coil_with(p, h, PIPE_TOLERANCE)
}

/// Like [`coil`], with walls that are nowhere farther from the exact sweep than
/// `tolerance`. What rounding costs comes on top.
pub fn coil_with(p: &Profile, h: &Helix, tolerance: f64) -> Result<Body, SweepError> {
    limits::starts_within_reach(p)?;
    h.check()?;
    if !(tolerance > 0.0) {
        return Err(PathError::BadTolerance.into());
    }
    let screw = h.screw();
    let mut flat = Aabb::EMPTY;
    p.segs.iter().for_each(|s| flat = flat.union(s.bounds()));
    let mid = flat.center();
    let (mut f, mut segs) = (p.frame.at(p.frame.to_world(mid)), p.segs.clone());
    let from = vec2(mid.x, mid.y);
    segs.iter_mut().for_each(|s| *s = s.seen_from(from, vec2(1.0, 0.0), vec2(0.0, 1.0)));
    if screw.speed(f.o).dot(f.z) < 0.0 {
        // The profile leaves at the back, from where the drawing looks mirrored.
        segs.iter_mut().for_each(|s| *s = s.mirrored());
        p.wires.iter().for_each(|w| reverse(&mut segs[w.range()]));
        f = f.flipped();
    }
    let reach = pipe::reach(&segs);
    // The farthest point of a box from a line is one of its corners.
    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(x, y)| {
        let d = flat.max - flat.min;
        let p = p.frame.to_world(flat.min + Vec3::new(d.x * x, d.y * y, 0.0));
        (p - screw.o).reject(screw.z).norm()
    });
    let far = corners.iter().fold(0.0f64, |m, &x| m.max(x)) + screw.grow.abs();
    let at = stand(&f, 1.0);
    let count = pieces_of_turn(screw.angle, far, tolerance.max(1e-14 * far));
    let all = screw.stretches(&at, count);
    // Without a change of the radius, all pieces are the same.
    let some = if screw.grow == 0.0 { 1 } else { all.len() };
    if !all[..some].iter().all(|s| s.forwards(&segs, reach)) {
        return Err(PathError::TooTight(0).into());
    }
    if !all.iter().any(|s| limits::rise(&f, &s.end(), &segs) > TOL) {
        return Err(SweepError::Flat);
    }
    let end = screw.at(&at, 1.0);
    let end = Frame { o: end.o, x: end.a, y: end.b, z: end.a.cross(end.b) };
    let tube = Tube {
        segs: &segs,
        wires: &p.wires,
        stops: [f, end].map(|f| Stop::new(Cut::square(f), &segs, 1.0)).into(),
        layers: vec![(Course::Free(all), 0)],
        closed: false,
    };
    let mut walls = tube.walls()?;
    for (w, s) in walls.iter_mut().zip(&segs) {
        if let Some(round) = round(s, &f, &screw) {
            *w = round;
        }
    }
    tube.prove()?;
    limits::within_reach(tube.assemble(walls, 2.0 * (far + screw.rise.abs())))
}

impl Screw {
    /// The velocity of a point at the start, in lengths for the whole motion.
    fn speed(&self, p: Point) -> Vec3 {
        self.z.cross(p - self.o) * self.angle + self.z * self.rise + self.out * self.grow
    }

    /// A frame about the axis at some height.
    fn frame(&self, h: f64) -> Frame {
        Frame::from_zx(self.o + self.z * h, self.z, self.out)
    }
}

/// The cylinder or the cone about the axis that a segment stays on.
fn round(s: &Segment, f: &Frame, screw: &Screw) -> Option<Wall> {
    let at = |p: super::Vec2| f.o + f.x * p.x + f.y * p.y;
    let seen = |p: Point| {
        let h = (p - screw.o).dot(screw.z);
        (p - screw.o - screw.z * h, h)
    };
    match s.shape {
        Shape::Arc { c, r, sweep } if screw.grow == 0.0 => {
            let (off, h) = seen(at(c));
            let about = off.norm() <= EXACT && f.z.cross(screw.z).norm() * r <= EXACT;
            let g = screw.frame(h);
            about.then_some((Surface::Cylinder { f: g, r }, sweep > 0.0))
        }
        Shape::Line => {
            let ((p, h), (q, k)) = (seen(at(s.a)), seen(at(s.b)));
            let (r, t) = (p.norm(), q.norm());
            let (x, high) = (p.try_unit()?, k - h);
            let slope = if screw.grow == 0.0 { 0.0 } else { screw.grow / screw.rise };
            let stays = (q - x * t).norm() <= EXACT
                && high.abs() > crate::TOL
                && (t - r - high * slope).abs() <= EXACT
                && (slope == 0.0 || (screw.out - x).norm() * r <= EXACT);
            if !stays {
                return None;
            }
            // The solid is to the left of the segment.
            let out = (at(s.b) - at(s.a)).cross(screw.speed(at(s.a))).dot(x) > 0.0;
            let g = screw.frame(h);
            if slope == 0.0 {
                return Some((Surface::Cylinder { f: g, r }, out));
            }
            let l = hypot(1.0, slope);
            let g = if slope > 0.0 { g } else { g.flipped() };
            Some((Surface::Cone { f: g, r, sin: slope.abs() / l, cos: 1.0 / l }, out))
        }
        _ => None,
    }
}
