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
    let (t0, t1) = match beside(c, s, tol) {
        // A piece of the line near the surface is enough, and on a piece that is much
        // longer than the surface the turning points would drown in rounding.
        Some((a, b)) if a < t1 && b > t0 => (t0.max(a), t1.min(b)),
        Some(_) => return Zeros::At(Default::default()),
        None => (t0, t1),
    };
    let noise = tol * 1e-6;
    let turning = c.turning_params(|p| s.implicit(p), s.implicit_degree(), t0, t1, noise);
    zeros(|t| s.dist(c.eval(t)), t0, t1, &turning, tol)
}

/// The part of a line outside of which it is clear of a ball or a ring.
fn beside(c: &Curve, s: &Surface, tol: f64) -> Option<(f64, f64)> {
    let Curve::Line { o, d } = c else { return None };
    let (f, r) = match s {
        Surface::Sphere { f, r } => (f, *r),
        Surface::Torus { f, major, minor } => (f, major + minor),
        _ => return None,
    };
    let k = d.norm();
    let t = (f.o - *o).dot(*d) / (k * k);
    let far = (1.01 * r + 10.0 * tol) / k + 1e-14 * t.abs();
    Some((t - far, t + far))
}
