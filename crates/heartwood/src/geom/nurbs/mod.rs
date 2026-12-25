//! NURBS curves and surfaces.
//!
//! Every curve and surface keeps two forms of the same shape: the control
//! points with their knots, for editing, and the Bezier pieces between the
//! knots, for evaluation. Evaluating is then a span lookup and one small dense
//! sum. Both forms are built once, in the constructor.
//!
//! Parameters outside the domain are allowed everywhere: closed directions wrap
//! round, open ones stop at the end of the domain.
//!
//! Only plain additions, multiplications, divisions and square roots are used,
//! never fused multiply-add, so results are the same bits on every platform.

pub(crate) mod basis;
mod build;
mod cone;
mod curve;
mod fit;
mod joint;
mod knots;
mod project;
mod surface;
#[cfg(test)]
mod tests;

pub use cone::NormalCone;
pub use curve::{BezierSpan, NurbsCurve};
pub use fit::{FitReport, Spacing};
pub use surface::{BezierPatch, NurbsSurface, SurfaceD2};

use crate::math::{Aabb, Point, Vec3};
use std::fmt;

/// Highest degree a curve or a surface direction can have.
pub const MAX_DEGREE: usize = 15;

/// Weights must lie between this and its reciprocal, so that products of
/// weights stay far from overflow.
const MIN_WEIGHT: f64 = 1e-75;

/// A control point in homogeneous form, `(w x, w y, w z, w)`.
pub type Hom = [f64; 4];

/// Why a curve or surface could not be made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NurbsError {
    /// The degree is zero or above [`MAX_DEGREE`].
    Degree(usize),
    /// The number of control points or data points does not fit the degree.
    PointCount { needed: usize, got: usize },
    /// The number of knots is not points + degree + 1.
    KnotCount { needed: usize, got: usize },
    /// The number of weights differs from the number of points.
    WeightCount { needed: usize, got: usize },
    /// A knot is not finite or is smaller than the one before it.
    Knots,
    /// The parameter range has no length.
    EmptyDomain,
    /// An interior knot is repeated more than `degree` times, so the shape can
    /// jump there. At an end of the domain, more than `degree + 1` times.
    Discontinuous { knot: f64 },
    /// A weight is zero, negative, not finite or absurdly large or small.
    Weight,
    /// A coordinate, radius or angle is not finite or out of range.
    Geometry,
    /// A parameter lies outside the domain.
    Parameter,
    /// The data points do not determine a shape, for example because they all
    /// coincide or their parameters do not increase.
    Singular,
    /// The tolerance was not met with the largest number of points allowed.
    /// Holds the error that was reached.
    Tolerance { error: f64 },
}

impl fmt::Display for NurbsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Degree(d) => write!(f, "degree {d} is not between 1 and {MAX_DEGREE}"),
            Self::PointCount { needed, got } => write!(f, "{needed} points needed, {got} given"),
            Self::KnotCount { needed, got } => write!(f, "{needed} knots needed, {got} given"),
            Self::WeightCount { needed, got } => write!(f, "{needed} weights needed, {got} given"),
            Self::Knots => write!(f, "knots must be finite and must not decrease"),
            Self::EmptyDomain => write!(f, "the parameter range has no length"),
            Self::Discontinuous { knot } => {
                write!(
                    f,
                    "the knot {knot} is repeated so often that the shape can jump there"
                )
            }
            Self::Weight => write!(f, "weights must be positive and of sensible size"),
            Self::Geometry => write!(f, "a coordinate, radius or angle is out of range"),
            Self::Parameter => write!(f, "a parameter lies outside the domain"),
            Self::Singular => write!(f, "the data points do not determine a shape"),
            Self::Tolerance { error } => {
                write!(f, "the tolerance was not met, the error is still {error}")
            }
        }
    }
}

impl std::error::Error for NurbsError {}

/// Joins points and weights into homogeneous form and checks them. The flag
/// is true when the weights differ, so that evaluation has to divide.
fn homogeneous(points: &[Point], weights: Option<&[f64]>) -> Result<(Vec<Hom>, bool), NurbsError> {
    if points.iter().any(|p| !p.is_finite()) {
        return Err(NurbsError::Geometry);
    }
    let plain = || (points.iter().map(|p| [p.x, p.y, p.z, 1.0]).collect(), false);
    let Some(w) = weights else { return Ok(plain()) };
    if w.len() != points.len() {
        return Err(NurbsError::WeightCount {
            needed: points.len(),
            got: w.len(),
        });
    }
    if !w
        .iter()
        .all(|&w| (MIN_WEIGHT..=1.0 / MIN_WEIGHT).contains(&w))
    {
        return Err(NurbsError::Weight);
    }
    if w.iter().all(|&x| x == w[0]) {
        return Ok(plain());
    }
    let pts: Vec<Hom> = points
        .iter()
        .zip(w)
        .map(|(p, &w)| [p.x * w, p.y * w, p.z * w, w])
        .collect();
    if pts.iter().flatten().any(|v| !v.is_finite()) {
        return Err(NurbsError::Geometry);
    }
    Ok((pts, true))
}

/// Checks homogeneous points and sets all weights to one when they agree to
/// rounding error. Returns true when they do not.
fn settle_weights(pts: &mut [Hom]) -> Result<bool, NurbsError> {
    let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
    for p in pts.iter() {
        if !p.iter().all(|v| v.is_finite()) {
            return Err(NurbsError::Geometry);
        }
        lo = lo.min(p[3]);
        hi = hi.max(p[3]);
    }
    if !(lo >= MIN_WEIGHT && hi <= 1.0 / MIN_WEIGHT) {
        return Err(NurbsError::Weight);
    }
    if hi - lo > 8.0 * f64::EPSILON * hi {
        return Ok(true);
    }
    for p in pts.iter_mut().filter(|p| p[3] != 1.0) {
        *p = [p[0] / p[3], p[1] / p[3], p[2] / p[3], 1.0];
    }
    Ok(false)
}

/// Whether two lists of control points stand for the same pieces, up to what rounding
/// adds up to. Points closer than the tolerance count as the same.
fn alike(a: &[Hom], b: &[Hom], size: f64) -> bool {
    let near = |(a, b): (&Hom, &Hom)| {
        (a[3] - b[3]).abs() <= 1e-9 * a[3] && project(a).dist(project(b)) <= crate::TOL + 1e-9 * size
    };
    a.len() == b.len() && a.iter().zip(b).all(near)
}

#[inline(always)]
fn xyz(h: &Hom) -> Vec3 {
    Vec3::new(h[0], h[1], h[2])
}

/// The point a homogeneous control point stands for. Always by the reciprocal,
/// so that every evaluation gives the same bits.
#[inline(always)]
fn project(h: &Hom) -> Point {
    xyz(h) * (1.0 / h[3])
}

/// The box around the points of a net. Holds the piece they control.
fn hull_box(pts: &[Hom]) -> Aabb {
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for h in pts {
        // Most nets have weights of one, and a division costs more than the
        // rest of this loop.
        let k = if h[3] == 1.0 { 1.0 } else { 1.0 / h[3] };
        for l in 0..3 {
            let x = h[l] * k;
            min[l] = if x < min[l] { x } else { min[l] };
            max[l] = if x > max[l] { x } else { max[l] };
        }
    }
    Aabb {
        min: Vec3::new(min[0], min[1], min[2]),
        max: Vec3::new(max[0], max[1], max[2]),
    }
}
