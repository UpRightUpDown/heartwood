//! Cones that hold all normals of a patch.

use super::basis::{self, BINOMIAL};
use super::curve::reach;
use super::{BezierPatch, NurbsCurve, NurbsSurface, hull_box, project};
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
        let (du, dv, noise) = self.tangents();
        let (du, dv) = (du.cone(noise), dv.cone(noise));
        let (Some((a, sa)), Some((b, sb))) = (du, dv) else {
            return UNKNOWN;
        };
        // A unit normal n has |n.a| <= sin(alpha) and |n.b| <= sin(beta). Its
        // part in the plane of a and b is longest in a corner of that region.
        let cross = a.cross(b);
        let sin = cross.norm();
        let longest = (sa * sa + sb * sb + 2.0 * sa * sb * a.dot(b).abs()).sqrt();
        if longest >= sin * (1.0 - 1e-12) {
            return UNKNOWN;
        }
        let half_angle = (asin(longest / sin) + 1e-12).min(FRAC_PI_2);
        NormalCone { axis: cross / sin, half_angle }
    }

    /// Whether all normals of the patch are proved to be on the side of `d`.
    ///
    /// The part of `du x dv` along `d` is a positive combination of those of all
    /// pairs of vectors that make up `du` and `dv`. A surface that is a height
    /// field over a grid passes at once, however steep it is, where a cone of
    /// normals would leave no room.
    pub(crate) fn faces(&self, d: Vec3) -> bool {
        let (du, dv, noise) = self.tangents();
        let least = noise * (du.fine + dv.fine) + 8.0 * f64::EPSILON;
        let clear = |a: &Vec3| {
            let side = d.cross(*a);
            dv.units.iter().all(|b| side.dot(*b) > least)
        };
        !du.units.is_empty() && !dv.units.is_empty() && du.units.iter().all(clear)
    }

    /// Vectors whose positive combinations give the direction of every derivative
    /// by `u` and by `v`, and how far off they may be from rounding.
    fn tangents(&self) -> (Spread, Spread, f64) {
        let (p, q) = self.degree;
        let at: SmallVec<[Vec3; 16]> = self.points.iter().map(project).collect();
        let far = reach(&self.bbox);
        let tiny = 1e-14 * (self.bbox.diagonal() + far);
        // Rounding in the difference of two control points, whose coordinates
        // are off by a few units of the last digit. No step is longer than 3.5
        // times `far`, so this also widens each cone by 4 units at least. That
        // covers the rounding of unit vectors, which counts for more where the
        // axes of the two cones are close together.
        let noise = 16.0 * f64::EPSILON * far;
        let w = |i: usize, j: usize| self.points[i + j * (p + 1)][3];
        // When the weights are a product of one factor per row and one per
        // column, steps within a row or column are enough.
        let product = (0..=q).all(|j| {
            (0..=p)
                .all(|i| (w(i, j) * w(0, 0) - w(i, 0) * w(0, j)).abs() <= 1e-12 * w(i, j) * w(0, 0))
        });
        let (mut du, mut dv) = (Spread::new(tiny), Spread::new(tiny));
        if product {
            for j in 0..=q {
                let row = &at[j * (p + 1)..][..=p];
                (0..p).for_each(|i| du.add(row[i + 1] - row[i]));
            }
            (p + 1..at.len()).for_each(|k| dv.add(at[k] - at[k - p - 1]));
        } else {
            let w: SmallVec<[f64; 16]> = (0..at.len())
                .map(|k| self.points[k][3] * BINOMIAL[p][k % (p + 1)] * BINOMIAL[q][k / (p + 1)])
                .collect();
            slopes((p, q), &at, &w, false, &mut du);
            slopes((p, q), &at, &w, true, &mut dv);
        }
        (du, dv, noise)
    }
}

impl NurbsCurve {
    /// The axis and the half angle of a cone that holds all tangents between `t0` and
    /// `t1`. `None` when they are not proved to stay within a right angle of an axis.
    ///
    /// The derivative of `X / w` has the direction of `X' w - X w'`, in which each pair
    /// of control points `i < k` has the step from `p_i` to `p_k` with a positive factor.
    /// So every tangent is a positive combination of the steps between neighbours.
    pub(crate) fn tangent_cone(&self, t0: f64, t1: f64) -> Option<(Vec3, f64)> {
        let far = reach(&self.bounds);
        let mut steps = Spread::new(1e-14 * (self.bounds.diagonal() + far));
        let (first, rest) = self.ranges(t0, t1);
        for (a, b) in [Some(first), rest].into_iter().flatten() {
            for k in self.axis.place(a, false).0..self.axis.spans() {
                let Some((x0, x1)) = self.axis.overlap(k, a, b) else { break };
                let net = self.clipped(k, x0, x1);
                let net = net[..=self.axis.degree].iter().map(project);
                net.clone().zip(net.skip(1)).for_each(|(p, q)| steps.add(q - p));
            }
        }
        let (axis, sin) = steps.cone(8.0 * f64::EPSILON * far)?;
        Some((axis, asin(sin) + 1e-12))
    }
}

impl NurbsSurface {
    /// A cone that holds the normals of patch `(i, j)` between the positions `x`
    /// and `y`, which run from 0 to 1 over the patch.
    pub(crate) fn cone_of(&self, i: usize, j: usize, x: (f64, f64), y: (f64, f64)) -> NormalCone {
        let net = self.part(i, j, x, y);
        BezierPatch { points: &net, bbox: hull_box(&net), ..self.patch(i, j) }.normal_cone()
    }

    /// Whether all normals of the same part are proved to be on the side of `d`.
    pub(crate) fn part_faces(
        &self,
        i: usize,
        j: usize,
        x: (f64, f64),
        y: (f64, f64),
        d: Vec3,
    ) -> bool {
        let net = self.part(i, j, x, y);
        BezierPatch { points: &net, bbox: hull_box(&net), ..self.patch(i, j) }.faces(d)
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
fn slopes((p, q): (usize, usize), at: &[Vec3], w: &[f64], along_v: bool, out: &mut Spread) {
    // `n` is the degree in the direction of the derivative, `m` the other one.
    let (n, m, step, other) = if along_v { (q, p, p + 1, 1) } else { (p, q, 1, p + 1) };
    let width = 2 * n - 1;
    // The factors are summed in the fourth place.
    let at: SmallVec<[[f64; 4]; 16]> = at.iter().map(|p| [p.x, p.y, p.z, 0.0]).collect();
    let mut sums: SmallVec<[[f64; 4]; 35]> = SmallVec::from_elem([0.0; 4], width * (2 * m + 1));
    let (at, all) = (&at[..], &mut sums[..]);
    basis::wide(
        #[inline(always)]
        || {
            for i in 0..n {
                for k in i + 1..=n {
                    for j in 0..=m {
                        let from = i * step + j * other;
                        let (a, wa) = (at[from], w[from] * (k - i) as f64);
                        let a = [a[0], a[1], a[2], -1.0];
                        for l in 0..=m {
                            let to = k * step + l * other;
                            let (b, f) = (at[to], wa * w[to]);
                            let sum = &mut all[(j + l) * width + i + k - 1];
                            for c in 0..4 {
                                sum[c] += (b[c] - a[c]) * f;
                            }
                        }
                    }
                }
            }
        },
    );
    sums.iter().for_each(|s| out.add(Vec3::new(s[0], s[1], s[2]) * (1.0 / s[3])));
}

/// A set of directions with a cone around them.
struct Spread {
    units: SmallVec<[Vec3; 16]>,
    sum: Vec3,
    /// Vectors up to this length have no direction.
    tiny: f64,
    /// One over the length of the shortest vector.
    fine: f64,
}

impl Spread {
    fn new(tiny: f64) -> Spread {
        Spread { units: SmallVec::new(), sum: Vec3::ZERO, tiny, fine: 0.0 }
    }
    #[inline(always)]
    fn add(&mut self, d: Vec3) {
        let l = d.norm();
        if l > self.tiny {
            let k = 1.0 / l;
            self.fine = self.fine.max(k);
            self.sum += d * k;
            self.units.push(d * k);
        }
    }
    /// The axis and the sine of the half angle, when that is below 90 degrees,
    /// for vectors that are off by up to `noise`.
    fn cone(&self, noise: f64) -> Option<(Vec3, f64)> {
        let axis = self.sum.try_unit()?;
        // The chord between unit vectors keeps its digits for small angles, where
        // the cosine is one.
        let chord2 = self.units.iter().fold(0.0, |c: f64, d| c.max(d.dist2(axis)));
        let chord = chord2.sqrt() + noise * self.fine;
        // An angle has the chord 2 sin(angle / 2).
        (chord < 1.414).then(|| (axis, chord * (1.0 - 0.25 * chord * chord).sqrt()))
    }
}
