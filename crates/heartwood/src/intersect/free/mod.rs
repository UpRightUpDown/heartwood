//! A NURBS surface against any other surface.
//!
//! [`trace`] finds every branch of the intersection. The steps are:
//!
//! 1. `side` prepares the patches that can matter and bounds how much they
//!    bend. One evaluation then says what a whole cell of a patch can do.
//! 2. `cells` splits pairs of cells until each is proved to be empty or to hold
//!    only branches that run one way, and joins the points on the sides of the
//!    cells. `gap` does the same for cells that are nearly parallel, and `roots`
//!    finds the points, without missing any.
//! 3. `contact` deals with places where the surfaces touch within tolerance.
//! 4. `curves` follows the joined points and spaces the result evenly.
//!
//! Whether there is a branch is decided by bounds and never by samples, so small
//! loops are found like any others. A branch counts when one surface gets to
//! both sides of the other by more than the tolerance. All work is counted, and
//! when it goes beyond a limit the answer is an error and not an incomplete
//! result.

mod cells;
mod contact;
mod curves;
mod gap;
mod other;
mod roots;
mod side;
#[cfg(test)]
mod tests;

use crate::geom::Surface;
use crate::geom::nurbs::NurbsSurface;
use crate::math::{Aabb, Point, Vec2, Vec3};
use cells::{Fail, Tracer};
use contact::STRAIGHT;
use other::{Against, Smooth};
use side::Side;
use smallvec::SmallVec;
use std::fmt;

/// The surface that a NURBS surface is intersected with.
#[derive(Clone, Copy, Debug)]
pub enum Other<'a> {
    Analytic(&'a Surface),
    Nurbs(&'a NurbsSurface),
}

/// One branch of the intersection. It runs along the cross product of the
/// normals of the first and the second surface.
///
/// A branch ends at the border of a surface, at a crossing, where it leaves the
/// region, or at a kink, where a crease of one of the surfaces turns it by more
/// than 0.1 radian. A branch that crosses the seam of a closed surface goes on.
#[derive(Clone, Debug, Default)]
pub struct FreeLine {
    /// Points on both surfaces, close enough together that the tangent turns by
    /// about 0.2 radian from one to the next. A closed line repeats its first
    /// point.
    pub points: Vec<Point>,
    /// Parameters of the points on the first surface, and on the second if that
    /// is a NURBS surface. In closed directions they go on past the seam, so
    /// they may leave the domain by whole periods. At a pole, where one of the
    /// parameters has no effect, that one jumps.
    pub uv: [Vec<Vec2>; 2],
    pub closed: bool,
    /// The ways from one point to the next that lead through a place where the
    /// surfaces touch, by the number of the point before. The cubic between the
    /// points is within tolerance of both surfaces there, and it is no use to
    /// look for something closer.
    pub held: Vec<u32>,
    /// The unit direction of the line at the ends of those ways, and zero at the
    /// other points. Empty when there are no such ways.
    pub toward: Vec<Vec3>,
}

/// A point where the surfaces touch and branches meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreeCrossing {
    pub p: Point,
    /// Parameters on both surfaces, zero for an analytic one.
    pub uv: [Vec2; 2],
}

#[derive(Clone, Debug, Default)]
pub struct FreeTrace {
    pub lines: Vec<FreeLine>,
    pub crossings: SmallVec<[FreeCrossing; 2]>,
    /// A point where the surfaces run side by side within tolerance, and where
    /// neither has come to its end. They may touch along a curve there, or be
    /// the same over an area.
    pub beside: Option<Point>,
}

/// Why there is no result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FreeError {
    /// The surfaces coincide over an area, within tolerance, near this point.
    Overlap(Point),
    /// The branches could not be told apart within a fixed amount of work.
    Unresolved,
}

impl fmt::Display for FreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = |p: &Point| format!("({}, {}, {})", p.x, p.y, p.z);
        match self {
            Self::Overlap(p) => write!(f, "the surfaces coincide around {}", at(p)),
            Self::Unresolved => write!(f, "the intersection is too intricate to resolve"),
        }
    }
}

impl std::error::Error for FreeError {}

/// Where a surface ends: ranges of `u` and `v`.
type Border = ((f64, f64), (f64, f64));

/// How far past the borders the search goes, as a multiple of the tolerance, so
/// that lines that cross a border do reach it.
const BEYOND: f64 = 100.0;

/// Directions of the small shift that takes the model out of any special
/// position, its size compared to the first one, and how straight an arm has to
/// run into a place of contact, by the cosine of the angle.
///
/// The surfaces are within tolerance everywhere on the way of an arm, whatever
/// its angle. So a bend there is no fault, only a shape that is a little less
/// good, and it is allowed when nothing better was found.
const SHIFTS: [(Vec3, f64, f64); 6] = [
    (Vec3::new(0.5377, 0.6121, 0.5798), 1.0, STRAIGHT),
    (Vec3::new(-0.3301, 0.4517, 0.8288), 1.7, STRAIGHT),
    (Vec3::new(0.7713, -0.5179, 0.3699), 0.6, 0.9),
    (Vec3::new(0.2917, 0.8063, -0.5146), 3.1, 0.8),
    (Vec3::new(-0.6673, -0.1411, 0.7313), 5.3, 0.65),
    (Vec3::new(0.4409, -0.7927, -0.4211), 0.3, 0.5),
];

/// Intersects a NURBS surface with another surface.
///
/// Everything inside `region` is found. Lines may run on a little outside it.
/// Points and curves where the surfaces only touch are left out.
pub fn trace(a: &NurbsSurface, b: Other, region: &Aabb, tol: f64) -> Result<FreeTrace, FreeError> {
    // A free-form surface in the shared surface type is treated as what it is.
    let (b, end) = match b {
        Other::Analytic(s) => match s.free() {
            Some(f) => (Other::Nurbs(f.surface()), f.border()),
            None => (b, Default::default()),
        },
        Other::Nurbs(s) => (b, s.domain()),
    };
    trace_within(a, b, [a.domain(), end], region, tol, true)
}

/// The same for surfaces that were made to reach beyond their borders. There
/// they may touch in any way, as only what lies within the borders matters.
///
/// With `stop_at_area` it gives up as soon as the surfaces seem to be the same
/// over an area. That is a guess from samples, and without it the work may run
/// out where they are.
pub(super) fn trace_within(
    a: &NurbsSurface,
    b: Other,
    borders: [Border; 2],
    region: &Aabb,
    tol: f64,
    stop_at_area: bool,
) -> Result<FreeTrace, FreeError> {
    let mut near = region.grow(tol).intersection(a.bounds().grow(tol));
    if let Other::Nurbs(b) = b {
        near = near.intersection(b.bounds().grow(tol));
    }
    if near.is_empty() {
        return Ok(FreeTrace::default());
    }
    // Very uneven weights within a patch spoil all bounds on it.
    let even = [Some(a), if let Other::Nurbs(b) = b { Some(b) } else { None }]
        .map(|s| s.and_then(NurbsSurface::evened));
    let a = even[0].as_ref().unwrap_or(a);
    let b = even[1].as_ref().map_or(b, Other::Nurbs);
    let origin = near.center();
    let smooth = match b {
        Other::Analytic(s) => {
            let s = Smooth::new(s, origin);
            if s.s.dist(Vec3::ZERO).abs() > 0.5 * near.diagonal() + tol {
                return Ok(FreeTrace::default());
            }
            Some(s)
        }
        Other::Nurbs(_) => None,
    };

    // The patches that reach the common part, and how far out they go.
    let mut far = 0.0f64;
    let mut pick = |s: &NurbsSurface, near: &Aabb| {
        let mut list: Vec<(u32, Aabb)> = Vec::new();
        for (k, b) in s.boxes().iter().enumerate() {
            if b.overlaps(near) {
                far = far.max((b.min - origin).abs().max_elem());
                far = far.max((b.max - origin).abs().max_elem());
                list.push((k as u32, *b));
            }
        }
        list
    };
    let list = pick(a, &near);
    let others = match b {
        Other::Nurbs(b) => pick(b, &near),
        Other::Analytic(_) => Vec::new(),
    };
    if list.is_empty() || (smooth.is_none() && others.is_empty()) {
        return Ok(FreeTrace::default());
    }
    // Rounding in the evaluation of a point on both surfaces.
    let noise = rounding(a, far)
        + match (&smooth, b) {
            (Some(s), _) => 8.0 * f64::EPSILON * far.max(s.size()),
            (_, Other::Nurbs(b)) => rounding(b, far),
            _ => 0.0,
        };
    let step = (1e3 * noise).min((0.01 * tol).max(8.0 * noise));
    let tiny = 1e-15 * origin.abs().max_elem() + 4.0 * noise;
    let margin = 30.0 * step;

    // Pairs of patches whose boxes meet.
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    if smooth.is_some() {
        pairs.extend(list.iter().map(|x| (x.0, 0)));
    } else {
        meeting(&list, &others, tol + 2.0 * margin, &mut pairs);
        if pairs.is_empty() {
            return Ok(FreeTrace::default());
        }
    }

    let [own, theirs] = borders.map(|b| (b, BEYOND * tol));
    let mut side = Side::new(a, origin, own, margin, tiny);
    let spans = side.spans[0];
    let mut other = match (smooth, b) {
        (Some(s), _) => Against::Smooth(s),
        (_, Other::Nurbs(b)) => Against::Patches(Side::new(b, origin, theirs, margin, tiny)),
        _ => return Err(FreeError::Unresolved),
    };
    for p in &mut pairs {
        p.0 = side.patch(p.0 as usize % spans, p.0 as usize / spans);
        if let Against::Patches(o) = &mut other {
            let spans = o.spans[0];
            p.1 = o.patch(p.1 as usize % spans, p.1 as usize / spans);
        }
    }
    let local = Aabb { min: near.min - origin, max: near.max - origin };
    let mut t = Tracer::new(side, other, local, tol, noise);
    t.stop_at_area = stop_at_area;
    for (way, size, straight) in SHIFTS {
        t.straight = straight;
        let got =
            t.run(&pairs, way * (step * size)).and_then(|()| t.curves(100.0 * step + 1e-9 * far));
        match got {
            Ok(out) => return Ok(FreeTrace { beside: t.beside(), ..out }),
            Err(Fail::Area(p)) => return Err(FreeError::Overlap(p + origin)),
            Err(Fail::Hard) => return Err(FreeError::Unresolved),
            Err(Fail::Again) => t.thorough = true,
        }
    }
    Err(FreeError::Unresolved)
}

/// Bound on the rounding error of a point on a surface whose control points are
/// no farther than `far` from the origin along any axis.
///
/// Every step up to a Bernstein polynomial of degree `p` rounds a product, a sum
/// and a factor `1 - x`, and each control point adds one more in the sum over
/// them. All terms are positive, so the point is off by at most
/// `4 (p + q) + 4` roundings of a number of the size `far`. The division by the
/// weight doubles that. Three coordinates make up the length.
fn rounding(s: &NurbsSurface, far: f64) -> f64 {
    let (p, q) = s.degrees();
    let count = (4 * (p + q) + 4) as f64;
    let count = if s.is_rational() { 2.0 * count + 2.0 } else { count };
    3f64.sqrt() * count * 0.5 * f64::EPSILON * far
}

/// Pairs of boxes from both lists that are within `gap` of each other.
fn meeting(a: &[(u32, Aabb)], b: &[(u32, Aabb)], gap: f64, out: &mut Vec<(u32, u32)>) {
    let mut order: Vec<usize> = (0..b.len()).collect();
    order.sort_unstable_by(|&i, &j| b[i].1.min.x.total_cmp(&b[j].1.min.x).then(i.cmp(&j)));
    let widest = b.iter().map(|x| x.1.max.x - x.1.min.x).fold(0.0, f64::max);
    for (i, x) in a {
        let x = x.grow(gap);
        let from = order.partition_point(|&j| b[j].1.min.x < x.min.x - widest);
        for &j in &order[from..] {
            if b[j].1.min.x > x.max.x {
                break;
            }
            if b[j].1.overlaps(&x) {
                out.push((*i, b[j].0));
            }
        }
    }
}
