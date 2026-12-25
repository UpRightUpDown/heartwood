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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Frame, vec::vec3};

    /// The search for the crossing starts at a point of the ring, where the
    /// distance is zero but for rounding.
    #[test]
    fn a_line_that_starts_on_a_ring_leaves_it_farther_on() {
        let f = Frame::from_z(vec3(1.0, -1.0, 1.0), vec3(-1.0, 0.0, 0.0));
        let ring = Surface::Torus { f, major: 2.0, minor: 1.0 };
        let line = Curve::Line { o: vec3(1.0, -1.0, -2.0), d: vec3(0.0, 0.0, 1.0) };
        let z = curve_surface(&line, 0.0, 3.0, &ring, 1e-7);
        let at: Vec<f64> = z.points().iter().map(|z| z.t).collect();
        assert!(at.len() == 2 && at[0].abs() < 1e-7 && (at[1] - 2.0).abs() < 1e-7, "{at:?}");
    }
}
