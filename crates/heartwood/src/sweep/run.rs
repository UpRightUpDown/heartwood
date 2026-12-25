//! Lines and arcs drawn piece by piece.
//!
//! A drawing may give one line as many short ones, and one arc as several. They
//! become one. Whether the next piece belongs to the same line is not a question
//! about the last corner alone: on a wide curve every single corner is straight to
//! rounding, and thousands of them are not. So a [`Run`] remembers what all of its
//! pieces have in common.

use super::profile::EXACT;
use crate::math::{Point, Vec3};

/// The curve that the pieces so far are on.
#[derive(Clone, Copy, Debug)]
pub(super) enum Run {
    Line(Band),
    /// The first arc, by its centre, its radius and its axis.
    Arc(Point, f64, Vec3),
    /// Nothing that could go on.
    Other,
}

/// The lines from the start of the first piece that pass every corner so far closer
/// than about [`EXACT`].
#[derive(Clone, Copy, Debug)]
pub(super) struct Band {
    /// The ends of the first piece.
    first: [Point; 2],
    /// The slopes against the first piece that are left, along two directions square
    /// to it.
    slopes: [[f64; 2]; 2],
}

impl Run {
    pub fn line(a: Point, b: Point) -> Run {
        Run::Line(Band { first: [a, b], slopes: [[f64::NEG_INFINITY, f64::INFINITY]; 2] })
    }

    /// Whether the line can go on from its end `b` to `c`. It does if so.
    pub fn goes_on(&mut self, b: Point, c: Point) -> bool {
        let Run::Line(band) = self else { return false };
        let [from, to] = band.first;
        // Most corners are real ones.
        let (d, e) = (c - from, b - from);
        if e.cross(d).norm2() > 4.0 * EXACT * EXACT * d.norm2() {
            return false;
        }
        let x = (to - from).unit();
        let y = x.any_perp();
        let z = x.cross(y);
        let [b, c] = [e, d].map(|v| [v.dot(x), v.dot(y), v.dot(z)]);
        if !(b[0] > 0.0 && c[0] > b[0]) {
            return false;
        }
        let mut slopes = band.slopes;
        for (i, [lo, hi]) in slopes.iter_mut().enumerate() {
            *lo = lo.max((b[i + 1] - EXACT) / b[0]);
            *hi = hi.min((b[i + 1] + EXACT) / b[0]);
            let slope = c[i + 1] / c[0];
            if !(*lo <= slope && slope <= *hi) {
                return false;
            }
        }
        band.slopes = slopes;
        true
    }

    /// Whether an arc is on the same circle as the first one.
    pub fn has_arc(&self, c: Point, r: f64, axis: Vec3) -> bool {
        let Run::Arc(d, s, up) = *self else { return false };
        c.dist(d) <= EXACT && (r - s).abs() <= EXACT && (axis - up).norm() * r <= EXACT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;

    /// How far a point is from the line through two others.
    fn off(p: Point, [a, b]: [Point; 2]) -> f64 {
        (p - a).reject((b - a).unit()).norm()
    }

    #[test]
    fn a_line_passes_all_corners_that_became_a_part_of_it() {
        let mut rng = Rng::new(23);
        let (mut long, mut worst) = (0, 0.0f64);
        for i in 0..400 {
            let mut any = || Vec3::new(rng.unit(), rng.unit(), rng.unit()) * 2.0 - Vec3::splat(1.0);
            let (from, x, y) = (any() * 10.0, any().unit(), any());
            // Corners on a wide curve, or scattered about a line.
            let bend = 1e-4 * any().x;
            let blur = if i % 2 == 0 { 0.0 } else { 6e-10 };
            let step = 10f64.powf(-5.0 + 4.0 * any().x.abs());
            let at = |k: i32, blur: Vec3| {
                let t = step * f64::from(k);
                from + x * t + y * (bend * t * t) + blur
            };
            let pts: Vec<Point> = (0..200).map(|k| at(k, any() * blur)).collect();
            let mut run = Run::line(pts[0], pts[1]);
            let mut n = 1;
            while n + 1 < pts.len() && run.goes_on(pts[n], pts[n + 1]) {
                n += 1;
            }
            long += usize::from(n > 20);
            for p in &pts[..=n] {
                worst = worst.max(off(*p, [pts[0], pts[n]]));
            }
        }
        assert!(long > 60, "{long}");
        assert!(worst < 1.5 * EXACT, "{worst:e}");
    }
}
