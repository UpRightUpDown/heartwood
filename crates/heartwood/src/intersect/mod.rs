//! Where curves and surfaces meet.

mod branches;
pub mod free;
mod net;
mod pierce;
pub mod surfaces;

use crate::geom::{Curve, Surface, surface::torus_reach};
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
        Surface::Torus { f, major, minor } => (f, torus_reach(*major, *minor)),
        _ => return None,
    };
    let k = d.norm();
    let t = (f.o - *o).dot(*d) / (k * k);
    let far = (1.01 * r + 10.0 * tol) / k + 1e-14 * t.abs();
    Some((t - far, t + far))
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

    /// The inner part of a tube that is wider than its ring is longest along the axis.
    #[test]
    fn a_line_through_both_ends_of_a_barrel_meets_it() {
        let barrel = Surface::Torus { f: Frame::WORLD, major: -3.0, minor: 5.0 };
        for x in [0.1_f64, 0.5, 1.0, 1.9] {
            let end = (25.0 - (x + 3.0) * (x + 3.0)).sqrt();
            let line = Curve::Line { o: vec3(x, 0.0, -9.0), d: vec3(0.0, 0.0, 1.0) };
            let found = curve_surface(&line, 0.0, 20.0, &barrel, 1e-9);
            let at: Vec<f64> = found.points().iter().map(|z| z.t - 9.0).collect();
            assert!(
                at.len() == 2 && (at[0] + end).abs() < 1e-7 && (at[1] - end).abs() < 1e-7,
                "{x} {at:?}"
            );
        }
    }
}
