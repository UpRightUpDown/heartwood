//! From the loose curves of a sketch to closed profiles.
//!
//! A person who draws makes lines, arcs and splines that cross, overlap, nearly
//! touch and share ends. A [`Sketch`] takes them as they are.
//! [`regions`](Sketch::regions) cuts them wherever they meet and finds all bounded
//! regions of the plane. The program picks some of them by number or by a point and
//! gets a [`Profile`](crate::sweep::Profile) for any sweep.
//!
//! ```
//! use heartwood::math::{Frame, Vec3, vec::vec2};
//! use heartwood::sketch::{Place, Sketch};
//! use heartwood::sweep::extrude;
//!
//! let mut sketch = Sketch::on(Frame::WORLD);
//! // Four lines that run over at the corners, and a circle that bites into a side.
//! sketch.line((-1.0, 0.0), (11.0, 0.0));
//! sketch.line((10.0, -1.0), (10.0, 6.0));
//! sketch.line((11.0, 5.0), (-1.0, 5.0));
//! sketch.line((0.0, 6.0), (0.0, -1.0));
//! sketch.circle((10.0, 2.5), 1.0);
//! let regions = sketch.regions()?;
//! assert_eq!(regions.len(), 3);
//! let Place::Region(plate) = regions.at(vec2(1.0, 1.0)) else { panic!() };
//! let body = extrude(&regions.profile(plate)?, Vec3::Z)?;
//! assert_eq!(body.face_count(), 8);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [`offset`] moves the boundary of a profile outwards or inwards, and [`combine`]
//! joins, subtracts and intersects profiles. Both draw a sketch of their own and
//! choose regions of it by how often its curves go around them.
//!
//! The rules for tangent curves, three curves through one point, overlaps, near
//! misses and tiny loops, and the reasons for them, are in
//! `docs/research/20-sketches.md`.

mod arrange;
mod boolean;
mod closed;
mod curve;
mod free;
mod gaps;
mod map;
mod meet;
mod nodes;
mod offset;
mod outline;
mod parallel;
mod place;
mod regions;
#[cfg(test)]
mod tests;
mod tree;
mod wind;

use crate::geom::nurbs::{NurbsCurve, NurbsError};
use crate::math::vec::vec2;
use crate::math::{Frame, Vec2, sin_cos};
use crate::sweep::draw::Draw;
use crate::sweep::profile::{ProfileError, Segment, SegmentId, perp};
use crate::sweep::{Profile, Turn};
use crate::{REACH, TOL};
use std::fmt;

pub use arrange::Source;
pub use boolean::{Combine, combine, names};
pub use gaps::{Gap, Options};
pub use offset::{CORNER, Corners, OffsetOptions, offset, offset_with};
pub use regions::{Piece, Place, Regions};

/// Rounding moves a point by no more than this share of its coordinates, after the
/// few steps that lead to a crossing.
const NOISE: f64 = 16.0 * f64::EPSILON;

/// Why a curve cannot be part of a sketch.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fault {
    /// A number is infinite or not a number.
    NotFinite,
    /// It lies farther from the origin than the kernel reaches.
    TooFar,
    /// It is not longer than [`TOL`].
    TooShort,
    /// No arc fits: a radius is not positive, the ends do not lie on it, or three
    /// points are on a line.
    BadArc,
    /// No free-form curve follows from the points, knots and weights.
    BadCurve(NurbsError),
    /// The curve stops or turns back on the spot.
    Cusp,
    /// The curve does not lie in the plane of the sketch.
    NotInPlane,
    /// It bends so tightly for the distance that the curve beside it cannot be given
    /// within the tolerance.
    TooTight,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Fault::NotFinite => write!(f, "has a number that is not finite"),
            Fault::TooFar => write!(f, "lies more than 10 km from the origin"),
            Fault::TooShort => write!(f, "has no length"),
            Fault::BadArc => write!(f, "has a radius, ends or points that no arc fits"),
            Fault::BadCurve(e) => write!(f, "is not a curve: {e}"),
            Fault::Cusp => write!(f, "stops or turns back on the spot"),
            Fault::TooTight => write!(f, "bends too tightly to be moved by this distance"),
            Fault::NotInPlane => write!(f, "does not lie in the plane of the sketch"),
        }
    }
}

/// Why no regions, offset or combination were found. Curves are named by their
/// numbers in the sketch. For [`offset`] and [`combine`] the number is that of a
/// segment of the profile, counted over all wires. The segments of the second profile
/// of [`combine`] are counted on from those of the first. What went wrong at an arc
/// around a corner has the number of the segment before the corner.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SketchError {
    /// A curve cannot be used.
    Curve(u32, Fault),
    /// Ends and crossings follow each other at less than the tolerance, so that no
    /// answer to which of them are one point is right.
    Crowded(u32, u32, Vec2),
    /// Two curves of different kinds run side by side within the tolerance, or
    /// nearly so, over a long way.
    SideBySide(u32, u32),
    /// Which of two curves lies to the left of the other where both leave a point
    /// is not decided by the numbers.
    Undecided(u32, u32, Vec2),
    /// A curve would have to be bent by several times the tolerance to pass through
    /// this contact with another one.
    Moved(u32, Vec2),
    /// The pieces around this place do not fit together.
    Tangled(u32, Vec2),
    /// Moving pieces onto common points led to new contacts again and again.
    Unsettled(u32),
    /// There is no region with this number.
    NoRegion(usize),
    /// A distance or tolerance is not a number, or a tolerance is not positive.
    BadNumber,
    /// The profiles do not lie in one plane.
    Planes,
}

impl fmt::Display for SketchError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            SketchError::Curve(c, why) => write!(f, "curve {c} {why}"),
            SketchError::Crowded(a, b, p) => write!(
                f,
                "near ({}, {}) the ends and crossings of curves {a} and {b} are too close to tell apart",
                p.x, p.y
            ),
            SketchError::SideBySide(a, b) if a == b => {
                write!(f, "curve {a} runs along itself at about the tolerance")
            }
            SketchError::SideBySide(a, b) => {
                write!(f, "curves {a} and {b} run side by side at about the tolerance")
            }
            SketchError::Undecided(a, b, p) => write!(
                f,
                "curves {a} and {b} leave ({}, {}) so close together that their order is not clear",
                p.x, p.y
            ),
            SketchError::Moved(c, p) => write!(
                f,
                "curve {c} would have to move by more than the tolerance to pass ({}, {})",
                p.x, p.y
            ),
            SketchError::Tangled(c, p) => write!(
                f,
                "the pieces of curve {c} and others do not fit together near ({}, {})",
                p.x, p.y
            ),
            SketchError::Unsettled(c) => {
                write!(f, "curve {c} and others meet anew each time they are put on common points")
            }
            SketchError::NoRegion(i) => write!(f, "there is no region {i}"),
            SketchError::BadNumber => write!(f, "a distance or tolerance is not usable"),
            SketchError::Planes => write!(f, "the profiles do not lie in one plane"),
        }
    }
}
impl std::error::Error for SketchError {}

impl SketchError {
    /// The same error with other numbers for the curves.
    fn renamed(self, f: impl Fn(u32) -> u32) -> SketchError {
        match self {
            SketchError::Curve(c, why) => SketchError::Curve(f(c), why),
            SketchError::Crowded(a, b, p) => SketchError::Crowded(f(a), f(b), p),
            SketchError::SideBySide(a, b) => SketchError::SideBySide(f(a), f(b)),
            SketchError::Undecided(a, b, p) => SketchError::Undecided(f(a), f(b), p),
            SketchError::Moved(c, p) => SketchError::Moved(f(c), p),
            SketchError::Tangled(c, p) => SketchError::Tangled(f(c), p),
            SketchError::Unsettled(c) => SketchError::Unsettled(f(c)),
            SketchError::NoRegion(_) | SketchError::BadNumber | SketchError::Planes => self,
        }
    }
}

fn fault(e: ProfileError) -> Fault {
    match e {
        ProfileError::NotFinite(_) => Fault::NotFinite,
        ProfileError::ZeroLength(_) => Fault::TooShort,
        ProfileError::BadCurve(_, e) => Fault::BadCurve(e),
        ProfileError::Cusp(_) => Fault::Cusp,
        ProfileError::Misplaced(_) => Fault::NotInPlane,
        _ => Fault::BadArc,
    }
}

/// Loose curves in the plane of a frame. Points are given as `(x, y)`.
///
/// Every call adds a curve and gives its number, counted from zero. Curves may
/// cross, overlap and touch in any way. A curve that cannot be used is reported by
/// [`regions`](Sketch::regions).
#[derive(Clone, Debug)]
pub struct Sketch {
    frame: Frame,
    /// In the order of the curves. A spline with corners is several segments. The
    /// number of the curve is in `id.wire`.
    segs: Vec<Segment>,
    curves: u32,
    error: Option<SketchError>,
}

impl Sketch {
    /// An empty sketch in the x-y plane of `frame`.
    pub fn on(frame: Frame) -> Sketch {
        Sketch { frame, segs: Vec::new(), curves: 0, error: None }
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// The number of curves.
    pub fn len(&self) -> usize {
        self.curves as usize
    }
    pub fn is_empty(&self) -> bool {
        self.curves == 0
    }

    /// Adds what `make` draws from the point `from`.
    fn add(&mut self, from: Vec2, make: impl FnOnce(&mut Draw)) -> u32 {
        let mut draw = Draw::new(self.frame);
        draw.move_to(from);
        make(&mut draw);
        match draw.drawn_so_far() {
            Ok(segs) => self.take(segs),
            Err(e) => self.fail(fault(e)),
        }
    }

    fn take(&mut self, segs: &[Segment]) -> u32 {
        let far = |p: Vec2| !(p.x.abs() <= REACH && p.y.abs() <= REACH);
        for s in segs {
            if let Err(e) = s.check() {
                return self.fail(fault(e));
            }
            let b = s.bounds();
            if far(vec2(b.min.x, b.min.y)) || far(vec2(b.max.x, b.max.y)) {
                return self.fail(Fault::TooFar);
            }
        }
        for (k, s) in segs.iter().enumerate() {
            let id = SegmentId { wire: self.curves, segment: k as u32 };
            self.segs.push(Segment { id, ..s.clone() });
        }
        self.curves += 1;
        self.curves - 1
    }

    fn fail(&mut self, why: Fault) -> u32 {
        self.error.get_or_insert(SketchError::Curve(self.curves, why));
        self.curves += 1;
        self.curves - 1
    }

    pub fn line(&mut self, a: impl Into<Vec2>, b: impl Into<Vec2>) -> u32 {
        let (a, b) = (a.into(), b.into());
        self.take(&[Segment::line(a, b, SegmentId { wire: 0, segment: 0 })])
    }

    /// The arc from `a` to `b` that passes through `mid`.
    pub fn arc_through(
        &mut self,
        a: impl Into<Vec2>,
        mid: impl Into<Vec2>,
        b: impl Into<Vec2>,
    ) -> u32 {
        self.add(a.into(), |d| {
            d.arc_through(mid, b);
        })
    }

    /// The arc around `centre` from `a` to `b`.
    pub fn arc_around(
        &mut self,
        centre: impl Into<Vec2>,
        a: impl Into<Vec2>,
        b: impl Into<Vec2>,
        turn: Turn,
    ) -> u32 {
        self.add(a.into(), |d| {
            d.arc_to(centre, b, turn);
        })
    }

    pub fn circle(&mut self, centre: impl Into<Vec2>, radius: f64) -> u32 {
        if !(radius > TOL) {
            return self.fail(Fault::BadArc);
        }
        let c = centre.into();
        let a = c + vec2(radius, 0.0);
        self.add(a, |d| {
            d.arc_to(c, a, Turn::Left);
        })
    }

    /// An ellipse with half axes `radii`, the first of them turned by `tilt`
    /// radians from the x axis.
    pub fn ellipse(&mut self, centre: impl Into<Vec2>, radii: (f64, f64), tilt: f64) -> u32 {
        self.ellipse_arc(centre, radii, tilt, (0.0, std::f64::consts::TAU))
    }

    /// The part of an ellipse between two angles. The point at the angle `t` is
    /// `centre + radii.0 cos(t) u + radii.1 sin(t) v`, where `u` is the x axis turned
    /// by `tilt` and `v` is square to it. The arc runs clockwise when the second
    /// angle is smaller. A whole turn or more gives the whole ellipse.
    pub fn ellipse_arc(
        &mut self,
        centre: impl Into<Vec2>,
        radii: (f64, f64),
        tilt: f64,
        angles: (f64, f64),
    ) -> u32 {
        let c = centre.into();
        if !(radii.0 > TOL && radii.1 > TOL) {
            return self.fail(Fault::BadArc);
        }
        if !(angles.0.is_finite() && angles.1.is_finite() && tilt.is_finite()) {
            return self.fail(Fault::NotFinite);
        }
        let (sn, cs) = sin_cos(tilt);
        let u = vec2(cs, sn);
        let at = |t: f64| {
            let (s, k) = sin_cos(t);
            c + u * (radii.0 * k) + perp(u) * (radii.1 * s)
        };
        let sweep = angles.1 - angles.0;
        let turn = if sweep < 0.0 { Turn::Right } else { Turn::Left };
        let a = at(angles.0);
        let b = if sweep.abs() >= std::f64::consts::TAU { a } else { at(angles.1) };
        self.add(a, |d| {
            d.ellipse_arc_to(c, radii, tilt, b, turn);
        })
    }

    /// A smooth curve through the points, a cubic spline that runs evenly by the
    /// distance between them.
    pub fn spline<P: Into<Vec2> + Copy>(&mut self, points: &[P]) -> u32 {
        let Some((&first, rest)) = points.split_first() else {
            return self.fail(Fault::TooShort);
        };
        self.add(first.into(), |d| {
            d.spline_to(rest);
        })
    }

    /// A smooth closed curve through the points.
    pub fn closed_spline<P: Into<Vec2> + Copy>(&mut self, points: &[P]) -> u32 {
        let mut draw = Draw::new(self.frame);
        draw.closed_spline(points);
        match draw.drawn_so_far() {
            Ok(segs) => self.take(segs),
            Err(e) => self.fail(fault(e)),
        }
    }

    /// The Bézier curve with these control points.
    pub fn bezier<P: Into<Vec2> + Copy>(&mut self, points: &[P]) -> u32 {
        let Some((&first, rest)) = points.split_first() else {
            return self.fail(Fault::TooShort);
        };
        self.add(first.into(), |d| {
            d.bezier_to(rest);
        })
    }

    /// A NURBS curve in the coordinates of the sketch, with `z = 0`.
    pub fn curve(&mut self, c: &NurbsCurve) -> u32 {
        let a = c.eval(c.domain().0);
        self.add(vec2(a.x, a.y), |d| {
            d.curve_to(c);
        })
    }

    /// Every segment of a profile, as curves of their own. Gives the number of the
    /// first one. The frame of the profile does not matter.
    pub fn profile(&mut self, p: &Profile) -> u32 {
        let first = self.curves;
        for s in &p.segs {
            self.take(std::slice::from_ref(s));
        }
        first
    }

    /// Cuts the curves wherever they meet and finds all bounded regions.
    ///
    /// Gaps of up to 0.01 mm are reported and left open. [`Options`] changes that.
    pub fn regions(&self) -> Result<Regions, SketchError> {
        self.regions_with(&Options::default())
    }

    pub fn regions_with(&self, options: &Options) -> Result<Regions, SketchError> {
        if let Some(e) = self.error {
            return Err(e);
        }
        gaps::solve(self, options)
    }
}
