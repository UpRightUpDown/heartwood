//! Where curves and surfaces meet.

mod apex;
mod branches;
pub mod free;
mod net;
mod pierce;
mod proof;
pub mod surfaces;

use crate::geom::{Curve, Surface};
use crate::math::poly::{Params, Zeros, zeros};

pub(crate) use branches::Place;
pub(crate) use proof::follows;
pub use surfaces::{SectionPiece, SurfacePair, intersect_surfaces};

/// Every place where a piece of a curve meets a surface, with the side of the
/// surface the curve is on before and after. Positive is the normal's side.
pub fn curve_surface(c: &Curve, t0: f64, t1: f64, s: &Surface, tol: f64) -> Zeros {
    if let Some(free) = s.free() {
        return pierce::curve_free(c, t0, t1, free, tol);
    }
    let noise = tol * 1e-6;
    let turns = |a: f64, b: f64| c.turning_params(|p| s.implicit(p), s.implicit_degree(), a, b, noise);
    let turning = match s {
        Surface::Torus { f, major, minor } if !matches!(c, Curve::Section(_) | Curve::Nurbs(_)) => {
            // The equation of a torus has degree four, and far away it is so
            // large that nothing is left of the small values next to the
            // surface. So look only where the curve is near.
            let ball = Surface::Sphere { f: *f, r: 1.01 * (major.abs() + minor) + tol };
            let turning = c.turning_params(|p| ball.implicit(p), 2, t0, t1, noise);
            let ends = zeros(|t| ball.dist(c.eval(t)), t0, t1, &turning, tol);
            let mut cuts: Params = ends.points().iter().map(|z| z.t).collect();
            cuts.insert(0, t0);
            cuts.push(t1);
            let mut all = Params::new();
            for w in cuts.windows(2).filter(|w| w[0] < w[1]) {
                all.push(w[0]);
                if ball.dist(c.eval(0.5 * (w[0] + w[1]))) <= 0.0 {
                    all.extend(turns(w[0], w[1]));
                }
            }
            all
        }
        _ => turns(t0, t1),
    };
    zeros(|t| s.dist(c.eval(t)), t0, t1, &turning, tol)
}
