//! Where curves and surfaces meet.

mod branches;
pub mod free;
mod net;
mod pierce;
pub mod surfaces;

use crate::geom::{Curve, Surface};
use crate::math::poly::{Zeros, zeros};

pub use surfaces::{SectionPiece, SurfacePair, intersect_surfaces};

/// Every place where a piece of a curve meets a surface, with the side of the
/// surface the curve is on before and after. Positive is the normal's side.
pub fn curve_surface(c: &Curve, t0: f64, t1: f64, s: &Surface, tol: f64) -> Zeros {
    if let Some(free) = s.free() {
        return pierce::curve_free(c, t0, t1, free, tol);
    }
    let noise = tol * 1e-6;
    let turning = c.turning_params(|p| s.implicit(p), s.implicit_degree(), t0, t1, noise);
    zeros(|t| s.dist(c.eval(t)), t0, t1, &turning, tol)
}
