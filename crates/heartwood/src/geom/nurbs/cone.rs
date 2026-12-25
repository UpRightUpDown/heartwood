//! Cones that hold all normals of a patch.

use super::basis::{self, BINOMIAL};
use super::curve::reach;
use super::{BezierPatch, Hom, NurbsCurve, NurbsSurface, hull_box, project};
use crate::math::{Aabb, Vec2, Vec3, asin};
use smallvec::SmallVec;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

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

    /// Whether the part of every unit normal of the patch along the unit vector `d`
    /// is proved to be more than `room`.
    ///
    /// The part of `du x dv` along `d` is a positive combination of those of all
    /// pairs of vectors that make up `du` and `dv`. A surface that is a height
    /// field over a grid passes at once, however steep it is, where a cone of
    /// normals would leave no room.
    pub(crate) fn faces(&self, d: Vec3, room: f64) -> bool {
        let (du, dv, noise) = self.tangents();
        let least = room + noise * (du.fine + dv.fine) + 8.0 * f64::EPSILON;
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

    /// Whether the part of all unit normals of the same part along `d` is proved to be
    /// more than `room`.
    pub(crate) fn part_faces(
        &self,
        i: usize,
        j: usize,
        x: (f64, f64),
        y: (f64, f64),
        d: Vec3,
        room: f64,
    ) -> bool {
        let net = self.part(i, j, x, y);
        BezierPatch { points: &net, bbox: hull_box(&net), ..self.patch(i, j) }.faces(d, room)
    }

    /// Looks for folds. Gives a place where the surface has a normal, `middle` if
    /// that is one, or `None` if the surface has no area. An error is a place at
    /// which the surface turns back.
    ///
    /// A piece whose normals are proved to be in a cone of less than 90 degrees
    /// does not fold, and other pieces are halved. The surface can still turn back
    /// at the side of such a piece, when the points stand still there. So those
    /// are compared with what lies beside them.
    ///
    /// Next to a pole the normals do not turn less when a piece gets shorter, only
    /// when it gets narrower. So a piece at a pole is halved in both directions in
    /// turn. If its length decided, a thin tip would look like a fold.
    ///
    /// In a piece within `tol` all around, two normals farther apart than 90
    /// degrees show a fold. Far from the origin rounding hides the normals of so
    /// small a piece, and a larger one is asked. A place without a normal is no
    /// fold, as at the corner of a disc made of one patch. Along a whole line of
    /// such places the search would not end. It stops after `MOST` pieces, and what
    /// is left then is not known to be sound.
    pub(crate) fn find_fold(&self, middle: Vec2, tol: f64) -> Result<Option<Vec2>, Vec2> {
        const MOST: usize = 4096;
        let (p, q) = self.degrees();
        // This is some forty times what rounding can do to a derivative. The normals on
        // both sides of a fold still show then, when it runs near the side of a piece.
        let tol = tol.max(4e3 * f64::EPSILON * reach(&self.bounds()));
        let across = self.breaks().0.len() - 1;
        let mut found: Option<(f64, Vec2)> = None;
        let mut halved = 0;
        for (n, whole) in self.patches().enumerate() {
            let (i, j) = (n % across, n / across);
            let at = |x: f64, y: f64| Vec2::new(mix(whole.u, x), mix(whole.v, y));
            let mut todo: SmallVec<[[(f64, f64); 2]; 16]> = SmallVec::new();
            let mut see = |x: (f64, f64), y: (f64, f64), patch: &BezierPatch| {
                let cone = patch.normal_cone();
                if cone.half_angle == PI {
                    return Ok(false);
                }
                let (a, b) = (at(x.0, y.0), at(x.1, y.1));
                if stands_still(patch.points, p) {
                    if cone.half_angle > FRAC_PI_4 {
                        return Ok(false);
                    }
                    if let Some(place) = self.turns_beside(cone.axis, a, b, &whole) {
                        return Err(place);
                    }
                }
                let holds =
                    middle.x >= a.x && middle.x <= b.x && middle.y >= a.y && middle.y <= b.y;
                let place = if holds { middle } else { a.lerp(b, 0.5) };
                let off = (place - middle).norm();
                if found.is_none_or(|f| off < f.0) {
                    found = Some((off, place));
                }
                Ok(true)
            };
            if !see((0.0, 1.0), (0.0, 1.0), &whole)? {
                todo.push([(0.0, 1.0); 2]);
            }
            while let Some([x, y]) = todo.pop() {
                // Only pieces without a cone are in the list.
                let net = self.part(i, j, x, y);
                if hull_box(&net).diagonal() <= tol {
                    if turns_back(&net, (p, q)) {
                        return Err(at(0.5 * (x.0 + x.1), 0.5 * (y.0 + y.1)));
                    }
                    continue;
                }
                if halved == MOST {
                    return Ok(found.map(|f| f.1));
                }
                halved += 1;
                let step = |a: usize, b: usize| project(&net[a]).dist(project(&net[b]));
                let m = p + 1;
                let long_u: f64 =
                    (0..net.len()).filter(|k| k % m > 0).map(|k| step(k, k - 1)).sum();
                let long_v: f64 = (m..net.len()).map(|k| step(k, k - m)).sum();
                let half = |r: (f64, f64)| [(r.0, 0.5 * (r.0 + r.1)), (0.5 * (r.0 + r.1), r.1)];
                let along_u = if has_pole(&net, p) {
                    x.1 - x.0 >= y.1 - y.0
                } else {
                    long_u / (q + 1) as f64 >= long_v / m as f64
                };
                let parts = if along_u { half(x).map(|x| [x, y]) } else { half(y).map(|y| [x, y]) };
                for [x, y] in parts {
                    let net = self.part(i, j, x, y);
                    if !see(x, y, &BezierPatch { points: &net, bbox: hull_box(&net), ..whole })? {
                        todo.push([x, y]);
                    }
                }
            }
        }
        Ok(found.map(|f| f.1))
    }

    /// A place just beside the piece from `a` to `b` of a patch, at which the
    /// normal points away from `axis`. The normals of the piece are within 45
    /// degrees of it, so without a fold those right beside it are on its side.
    fn turns_beside(&self, axis: Vec3, a: Vec2, b: Vec2, whole: &BezierPatch) -> Option<Vec2> {
        let ((u0, u1), (v0, v1)) = self.domain();
        let size = b - a;
        let (wide, high) = (whole.u.1 - whole.u.0, whole.v.1 - whole.v.0);
        let noise = blur(whole.degree, &whole.bbox);
        for (side, k) in (0..4).flat_map(|side| [0.5, 0.1, 0.9].map(|k| (side, k))) {
            // Next to a place where the points stand still the normal is lost in
            // rounding, so go on until there is one.
            for step in [1e-6, 1e-5, 1e-4, 1e-3, 1e-2] {
                let to = match side {
                    0 => Vec2::new(a.x - step * size.x, a.y + k * size.y),
                    1 => Vec2::new(b.x + step * size.x, a.y + k * size.y),
                    2 => Vec2::new(a.x + k * size.x, a.y - step * size.y),
                    _ => Vec2::new(a.x + k * size.x, b.y + step * size.y),
                };
                if !(to.x > u0 && to.x < u1 && to.y > v0 && to.y < v1) {
                    break;
                }
                let (_, du, dv) = self.d1(to.x, to.y);
                if let Some(n) = clear_normal(du * wide, dv * high, noise) {
                    if n.dot(axis) < 0.0 {
                        return Some(to);
                    }
                    break;
                }
            }
        }
        None
    }
}

/// Whether a side of a net with `p + 1` columns is one point.
fn has_pole(net: &[Hom], p: usize) -> bool {
    let bbox = hull_box(net);
    let tiny = 1e-14 * (bbox.diagonal() + reach(&bbox));
    let (m, n) = (p + 1, net.len());
    let point = |side: &mut dyn Iterator<Item = usize>| {
        let mut at = side.map(|k| project(&net[k]));
        let first = at.next();
        at.all(|x| first.is_some_and(|f| f.dist(x) <= tiny))
    };
    point(&mut (0..m))
        || point(&mut (n - m..n))
        || point(&mut (0..n).step_by(m))
        || point(&mut (p..n).step_by(m))
}

/// Whether the points stand still at some place on a row or a column of a net with
/// `p + 1` columns, and move elsewhere on it. At a pole all of a row is one point.
fn stands_still(net: &[Hom], p: usize) -> bool {
    let at: SmallVec<[Vec3; 16]> = net.iter().map(project).collect();
    let bbox = hull_box(net);
    // Shorter steps do not count in the cone either.
    let tiny = 1e-14 * (bbox.diagonal() + reach(&bbox));
    let m = p + 1;
    let some = |line: &mut dyn Iterator<Item = (usize, usize)>| {
        let (mut still, mut moves) = (false, false);
        for (i, k) in line {
            let short = at[i].dist(at[k]) <= tiny;
            (still, moves) = (still | short, moves | !short);
        }
        still && moves
    };
    (0..net.len() / m).any(|j| some(&mut (j * m + 1..(j + 1) * m).map(|k| (k - 1, k))))
        || (0..m).any(|i| some(&mut (i + m..net.len()).step_by(m).map(|k| (k - m, k))))
}

/// How far off a derivative can be from rounding. Halving a piece again and again
/// leaves an error of a few digits in its control points, and a derivative is the
/// degree times a step between them.
fn blur((p, q): (usize, usize), bbox: &Aabb) -> f64 {
    16.0 * (p + q) as f64 * f64::EPSILON * reach(bbox)
}

/// The cross product of two derivatives that are off by up to `noise`, if that
/// leaves its direction right to within 45 degrees or so.
fn clear_normal(du: Vec3, dv: Vec3, noise: f64) -> Option<Vec3> {
    let n = du.cross(dv);
    (n.norm() > 1.5 * noise * (du.norm() + dv.norm() + noise)).then_some(n)
}

fn mix(r: (f64, f64), x: f64) -> f64 {
    r.0 + (r.1 - r.0) * x
}

/// Whether two normals of a small piece are more than 90 degrees apart.
fn turns_back(net: &[Hom], (p, q): (usize, usize)) -> bool {
    let noise = blur((p, q), &hull_box(net));
    let mut normals: SmallVec<[Vec3; 9]> = SmallVec::new();
    for k in 0..9 {
        let (x, y) = ((k % 3) as f64 * 0.5, (k / 3) as f64 * 0.5);
        let [h, hu, hv] = basis::surface::<2, 3>(p, q, net, x, y);
        let own = project(&h);
        let slope = |d: &Hom| (Vec3::new(d[0], d[1], d[2]) - own * d[3]) / h[3];
        let (du, dv) = (slope(&hu), slope(&hv));
        normals.extend(clear_normal(du, dv, noise));
    }
    normals.iter().any(|a| normals.iter().any(|b| a.dot(*b) < 0.0))
}

/// Adds vectors whose positive combinations give the direction of every
/// derivative by `u` or by `v`, for any positive weights. `at` and `w` are those
/// of [`numerator`].
///
/// The coefficients of the numerator are means of steps between control points.
/// Steps alone would do as well, but they do not get more parallel when a patch
/// is halved, and the means do.
fn slopes(degree: (usize, usize), at: &[Vec3], w: &[f64], along_v: bool, out: &mut Spread) {
    let sums = numerator(degree, at, w, along_v);
    sums.iter().for_each(|s| out.add(Vec3::new(s[0], s[1], s[2]) * (1.0 / s[3])));
}

/// The numerator of the derivative of a rational patch by `u` or by `v`. `at`
/// holds the control points and `w` their weights times their binomial numbers.
///
/// With `X` the sum of `w_i B_i p_i` and `w` that of `w_i B_i`, the derivative of
/// `X / w` is `(X' w - X w') / w^2`. In that numerator the pair of control points
/// `i < k` has the factor `(k - i) w_i w_k (p_k - p_i)`, which falls to the
/// Bernstein polynomial `i + k - 1`. So no control point is multiplied with a
/// weight and taken off again, which would lose digits.
///
/// The degree is `2 n - 2` in the direction of the derivative, where that of the
/// patch is `n`, and twice that of the patch in the other one. `u` runs fastest.
/// The coefficients come times their binomial numbers, and in the fourth place is
/// the sum of the factors.
#[inline(always)]
pub(crate) fn numerator(
    (p, q): (usize, usize),
    at: &[Vec3],
    w: &[f64],
    along_v: bool,
) -> SmallVec<[[f64; 4]; 35]> {
    // `n` is the degree in the direction of the derivative, `m` the other one.
    let (n, m, step, other) = if along_v { (q, p, p + 1, 1) } else { (p, q, 1, p + 1) };
    // One coefficient to the next in both directions.
    let width = 2 * n - 1;
    let (step_n, step_m) = if along_v { (2 * m + 1, 1) } else { (1, width) };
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
                            let sum = &mut all[(j + l) * step_m + (i + k - 1) * step_n];
                            for c in 0..4 {
                                sum[c] += (b[c] - a[c]) * f;
                            }
                        }
                    }
                }
            }
        },
    );
    sums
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
