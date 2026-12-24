//! Cones that hold all normals of a patch.

use super::basis::{self, BINOMIAL};
use super::curve::reach;
use super::{BezierPatch, project};
use crate::math::{Vec3, asin};
use smallvec::SmallVec;
use std::f64::consts::{FRAC_PI_2, PI};

/// All unit normals of a patch lie within `half_angle` of `axis`. A half angle
/// of pi means nothing is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormalCone {
    pub axis: Vec3,
    pub half_angle: f64,
}

impl BezierPatch<'_> {
    /// A cone that holds the normals of the whole patch, including the limits
    /// at poles.
    ///
    /// The derivatives in each direction are positive combinations of a few
    /// vectors, which gives a cone for each direction. A normal is perpendicular
    /// to one vector of each cone.
    pub fn normal_cone(&self) -> NormalCone {
        const UNKNOWN: NormalCone = NormalCone { axis: Vec3::Z, half_angle: PI };
        let (p, q) = self.degree;
        let at: SmallVec<[Vec3; 16]> = self.points.iter().map(project).collect();
        let far = reach(&self.bbox);
        let tiny = 1e-14 * (self.bbox.diagonal() + far);
        // Rounding in the difference of two control points, whose coordinates
        // are off by a few units of the last digit.
        let noise = 8.0 * f64::EPSILON * far;
        let w = |i: usize, j: usize| self.points[i + j * (p + 1)][3];
        // When the weights are a product of one factor per row and one per
        // column, steps within a row or column are enough.
        let product = (0..=q).all(|j| {
            (0..=p)
                .all(|i| (w(i, j) * w(0, 0) - w(i, 0) * w(0, j)).abs() <= 1e-12 * w(i, j) * w(0, 0))
        });
        let (du, dv) = if product {
            let row = |j: usize| at[j * (p + 1)..][..=p].windows(2).map(|w| w[1] - w[0]);
            let next = at[p + 1..].iter().zip(&at).map(|(b, a)| *b - *a);
            (around((0..=q).flat_map(row), tiny, noise), around(next, tiny, noise))
        } else {
            let w: SmallVec<[f64; 16]> = (0..at.len())
                .map(|k| self.points[k][3] * BINOMIAL[p][k % (p + 1)] * BINOMIAL[q][k / (p + 1)])
                .collect();
            let [du, dv] = [false, true].map(|along_v| slopes((p, q), &at, &w, along_v));
            (around(du.into_iter(), tiny, noise), around(dv.into_iter(), tiny, noise))
        };
        let (Some((a, sa)), Some((b, sb))) = (du, dv) else {
            return UNKNOWN;
        };
        // A unit normal n has |n.a| <= sin(alpha) and |n.b| <= sin(beta). Its
        // part in the plane of a and b is longest in a corner of that region.
        let cross = a.cross(b);
        let sin = cross.norm();
        let longest = (sa * sa + sb * sb + 2.0 * sa * sb * a.dot(b).abs()).sqrt();
        // The axes are unit vectors only up to rounding, which counts for more
        // when they are close together.
        let longest = longest + 4.0 * f64::EPSILON;
        if longest >= sin * (1.0 - 1e-12) {
            return UNKNOWN;
        }
        let half_angle = (asin(longest / sin) + 1e-12).min(FRAC_PI_2);
        NormalCone { axis: cross / sin, half_angle }
    }
}

/// Vectors whose positive combinations give the direction of every derivative by
/// `u` or by `v`, for any positive weights. `at` holds the control points and `w`
/// their weights times their binomial numbers.
///
/// With `X` the sum of `w_i B_i p_i` and `w` that of `w_i B_i`, the derivative of
/// `X / w` has the direction of `X' w - X w'`. In that polynomial the pair of
/// control points `i < k` has the factor `(k - i) w_i w_k (p_k - p_i)`, which
/// falls to the Bernstein polynomial `i + k - 1`. So its coefficients are means
/// of steps between control points. Steps alone would do as well, but they do
/// not get more parallel when a patch is halved, and the means do.
fn slopes((p, q): (usize, usize), at: &[Vec3], w: &[f64], along_v: bool) -> SmallVec<[Vec3; 35]> {
    // `n` is the degree in the direction of the derivative, `m` the other one.
    let (n, m, step, other) = if along_v { (q, p, p + 1, 1) } else { (p, q, 1, p + 1) };
    let width = 2 * n - 1;
    // Each sum with that of its factors in the fourth place.
    let mut sums: SmallVec<[[f64; 4]; 35]> = SmallVec::from_elem([0.0; 4], width * (2 * m + 1));
    basis::wide(
        #[inline(always)]
        || {
            for i in 0..n {
                for k in i + 1..=n {
                    for j in 0..=m {
                        let from = i * step + j * other;
                        let (a, wa) = (at[from], w[from] * (k - i) as f64);
                        for l in 0..=m {
                            let to = k * step + l * other;
                            let (b, f) = (at[to], wa * w[to]);
                            let sum = &mut sums[(j + l) * width + i + k - 1];
                            sum[0] += (b.x - a.x) * f;
                            sum[1] += (b.y - a.y) * f;
                            sum[2] += (b.z - a.z) * f;
                            sum[3] += f;
                        }
                    }
                }
            }
        },
    );
    sums.iter().map(|s| Vec3::new(s[0], s[1], s[2]) / s[3]).collect()
}

/// A cone around a set of directions, as its axis and the sine of its half
/// angle, when that is below 90 degrees. Vectors up to the length `tiny` have no
/// direction, and that of the others is uncertain by `noise` over their length.
fn around(steps: impl Iterator<Item = Vec3>, tiny: f64, noise: f64) -> Option<(Vec3, f64)> {
    let unit = |d: Vec3| {
        let l = d.norm();
        (l > tiny).then(|| (d * (1.0 / l), noise / l))
    };
    let units: SmallVec<[(Vec3, f64); 35]> = steps.filter_map(unit).collect();
    let axis = units.iter().fold(Vec3::ZERO, |a, d| a + d.0).try_unit()?;
    // The chord between unit vectors keeps its digits for small angles, where
    // the cosine is one.
    let chord = units.iter().fold(0.0, |c: f64, (d, off)| c.max(d.dist(axis) + off));
    // An angle has the chord 2 sin(angle / 2).
    (chord < 1.414).then(|| (axis, chord * (1.0 - 0.25 * chord * chord).sqrt()))
}
