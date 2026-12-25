//! Curves and surfaces through or near given points.

use super::knots::transposed;
use super::{Hom, MAX_DEGREE, NurbsCurve, NurbsError, NurbsSurface, homogeneous, xyz};
use crate::math::{Point, Vec3};

const CAP: usize = MAX_DEGREE + 1;

/// How to space parameters along a row of points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spacing {
    /// By the distance between points. Gives close to unit speed.
    #[default]
    Chord,
    /// By the square root of the distance. Swings out less at sharp turns.
    Centripetal,
}

/// How well a fitted shape matches its data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitReport {
    /// Largest distance between the shape and a data point. Where a function was
    /// approximated, these are the places at which the two were compared, and the
    /// distance can be larger between them.
    pub max_error: f64,
    /// Root of the mean squared distance.
    pub rms_error: f64,
    /// Number of data points the errors were measured at.
    pub samples: usize,
}

impl FitReport {
    fn new(errors: impl Iterator<Item = f64>) -> Self {
        let (mut max, mut sum, mut n) = (0.0f64, 0.0, 0);
        for e in errors {
            max = max.max(e);
            sum += e * e;
            n += 1;
        }
        FitReport {
            max_error: max,
            rms_error: (sum / f64::max(n as f64, 1.0)).sqrt(),
            samples: n,
        }
    }
}

/// Running total of the gaps, scaled to end at `end`.
pub(super) fn parameters(gaps: &[f64], end: f64) -> Result<Vec<f64>, NurbsError> {
    let total: f64 = gaps.iter().sum();
    if !(total > 0.0 && total.is_finite() && gaps.iter().all(|&g| g > 1e-14 * total)) {
        return Err(NurbsError::Singular);
    }
    let mut sum = 0.0;
    let mut out = vec![0.0];
    out.extend(gaps.iter().map(|g| {
        sum += g;
        sum / total * end
    }));
    Ok(out)
}

/// Parameters for a row of points, from zero to the length of their polygon.
fn spaced(points: &[Point], spacing: Spacing) -> Result<Vec<f64>, NurbsError> {
    let chords: Vec<f64> = points.windows(2).map(|w| w[0].dist(w[1])).collect();
    let length = chords.iter().sum();
    match spacing {
        Spacing::Chord => parameters(&chords, length),
        Spacing::Centripetal => {
            parameters(&chords.iter().map(|c| c.sqrt()).collect::<Vec<_>>(), length)
        }
    }
}

/// The points without repeats of the point before. A repeat adds nothing to an
/// interpolation but would make it singular.
fn distinct(points: &[Point]) -> Result<Vec<Point>, NurbsError> {
    if points.iter().any(|p| !p.is_finite()) {
        return Err(NurbsError::Geometry);
    }
    let length: f64 = points.windows(2).map(|w| w[0].dist(w[1])).sum();
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last().is_none_or(|l| l.dist(p) > 1e-13 * length) {
            out.push(p);
        }
    }
    if out.len() < 2 {
        return Err(NurbsError::Singular);
    }
    // Keep the exact end point.
    if let (Some(l), Some(&p)) = (out.last_mut(), points.last()) {
        *l = p;
    }
    Ok(out)
}

fn increasing(params: &[f64]) -> bool {
    params.iter().all(|t| t.is_finite()) && params.windows(2).all(|w| w[1] > w[0])
}

/// The clamped knots that suit interpolation at `params`: each interior knot is
/// the mean of `degree` neighbouring parameters.
fn averaged(params: &[f64], degree: usize) -> Vec<f64> {
    let (n, p) = (params.len(), degree);
    let (a, b) = (params[0], params[n - 1]);
    let mut knots = vec![a; p + 1];
    for j in 1..n - p {
        let mean = params[j..j + p].iter().sum::<f64>() / p as f64;
        knots.push(mean.clamp(a, b));
    }
    knots.extend(std::iter::repeat_n(b, p + 1));
    knots
}

/// The B-splines that are not zero at `t`: the index of the first one, their
/// values, and their first derivatives.
fn bsplines(knots: &[f64], p: usize, t: f64) -> (usize, [f64; CAP], [f64; CAP]) {
    let n = knots.len() - p - 1;
    let k = knots.partition_point(|&x| x <= t).clamp(p + 1, n) - 1;
    let (mut b, mut d) = ([0.0; CAP], [0.0; CAP]);
    b[0] = 1.0;
    for r in 1..=p {
        let low = b;
        let mut carry = 0.0;
        for j in 0..r {
            let (right, left) = (knots[k + j + 1], knots[k + 1 + j - r]);
            let share = low[j] / (right - left);
            b[j] = carry + (right - t) * share;
            carry = (t - left) * share;
            if r == p {
                d[j] -= p as f64 * share;
                d[j + 1] += p as f64 * share;
            }
        }
        b[r] = carry;
    }
    (k - p, b, d)
}

/// A square matrix with entries only near the diagonal, factored without
/// swapping rows. That is stable for the matrices of B-spline interpolation,
/// whose minors are never negative, and for positive definite ones.
struct Banded {
    n: usize,
    /// Entries on each side of the diagonal.
    side: usize,
    a: Vec<f64>,
}

impl Banded {
    fn new(n: usize, side: usize) -> Self {
        Banded {
            n,
            side,
            a: vec![0.0; n * (2 * side + 1)],
        }
    }
    fn index(&self, i: usize, j: usize) -> usize {
        i * (2 * self.side + 1) + j + self.side - i
    }
    fn add(&mut self, i: usize, j: usize, v: f64) -> Result<(), NurbsError> {
        if v == 0.0 {
            return Ok(());
        }
        if i.abs_diff(j) > self.side {
            return Err(NurbsError::Singular);
        }
        let k = self.index(i, j);
        self.a[k] += v;
        Ok(())
    }
    fn factor(&mut self) -> Result<(), NurbsError> {
        for k in 0..self.n {
            let last = (k + self.side).min(self.n - 1);
            let pivot = self.a[self.index(k, k)];
            let size = (k..=last)
                .map(|j| self.a[self.index(k, j)].abs())
                .fold(0.0, f64::max);
            if pivot.abs() <= 1e-13 * size || !pivot.is_finite() {
                return Err(NurbsError::Singular);
            }
            for i in k + 1..=last {
                let ik = self.index(i, k);
                let f = self.a[ik] / pivot;
                self.a[ik] = f;
                if f != 0.0 {
                    for j in k + 1..=last {
                        let (ij, kj) = (self.index(i, j), self.index(k, j));
                        self.a[ij] -= f * self.a[kj];
                    }
                }
            }
        }
        Ok(())
    }
    /// Solves for `width` right hand sides at once, one per column of `b`.
    fn solve(&self, b: &mut [Hom], width: usize) {
        let eliminate = |b: &mut [Hom], i: usize, j: usize, f: f64| {
            for c in 0..width {
                let from = b[j * width + c];
                let to = &mut b[i * width + c];
                (0..4).for_each(|l| to[l] -= f * from[l]);
            }
        };
        for i in 0..self.n {
            for j in i.saturating_sub(self.side)..i {
                eliminate(b, i, j, self.a[self.index(i, j)]);
            }
        }
        for i in (0..self.n).rev() {
            for j in i + 1..=(i + self.side).min(self.n - 1) {
                eliminate(b, i, j, self.a[self.index(i, j)]);
            }
            let d = 1.0 / self.a[self.index(i, i)];
            for c in 0..width {
                b[i * width + c] = b[i * width + c].map(|v| v * d);
            }
        }
    }
}

/// Interpolates `width` columns of points at the same parameters. Turns the
/// points in `rows` into control points, and returns the degree used and the
/// knots.
pub(super) fn interpolate_rows(
    params: &[f64],
    degree: usize,
    rows: &mut [Hom],
    width: usize,
) -> Result<(usize, Vec<f64>), NurbsError> {
    let n = params.len();
    if degree == 0 || degree > MAX_DEGREE {
        return Err(NurbsError::Degree(degree));
    }
    if n < 2 {
        return Err(NurbsError::PointCount { needed: 2, got: n });
    }
    if !increasing(params) {
        return Err(NurbsError::Singular);
    }
    let p = degree.min(n - 1);
    let knots = averaged(params, p);
    let row = |i: usize| {
        let (first, b, _) = bsplines(&knots, p, params[i]);
        (first, b)
    };
    solve(p, row, rows, width)?;
    Ok((p, knots))
}

/// Finds the control points for `width` columns of conditions. Condition `i` is
/// that the sum of the control points from `row(i).0` on, with the factors
/// `row(i).1`, is the point `i` of `rows`, which are replaced by the answer.
///
/// With uneven parameters and a high degree the control points can be so far out
/// that their digits do not reach down to the shape. So the conditions are
/// checked, and a result that misses one is an error.
fn solve(
    p: usize,
    row: impl Fn(usize) -> (usize, [f64; CAP]),
    rows: &mut [Hom],
    width: usize,
) -> Result<(), NurbsError> {
    let n = rows.len() / width;
    let conditions: Vec<_> = (0..n).map(row).collect();
    let mut m = Banded::new(n, p);
    for (i, (first, b)) in conditions.iter().enumerate() {
        for j in 0..=p {
            m.add(i, first + j, b[j])?;
        }
    }
    m.factor()?;
    let want = rows.to_vec();
    m.solve(rows, width);
    let (mut error, mut lo, mut hi) = (0.0f64, [f64::INFINITY; 4], [f64::NEG_INFINITY; 4]);
    for (k, want) in want.iter().enumerate() {
        let (first, b) = &conditions[k / width];
        // The factors of a point add up to one, those of a slope to zero. A slope
        // has another unit, and nothing passes through it.
        if b.iter().sum::<f64>() < 0.5 {
            continue;
        }
        let mut have = [0.0; 4];
        for j in 0..=p {
            let c = &rows[(first + j) * width + k % width];
            (0..4).for_each(|l| have[l] += b[j] * c[l]);
        }
        for l in 0..4 {
            error = error.max((have[l] - want[l]).abs());
            (lo[l], hi[l]) = (lo[l].min(want[l]), hi[l].max(want[l]));
        }
    }
    // Relative to the size of the data, and no less than its rounding.
    let size = (0..4).fold(0.0f64, |s, l| s.max(hi[l] - lo[l]));
    let far = (0..4).fold(0.0f64, |s, l| s.max(hi[l].abs()).max(lo[l].abs()));
    if error <= 1e-9 * size + 64.0 * f64::EPSILON * far {
        Ok(())
    } else if error.is_finite() {
        Err(NurbsError::Tolerance { error })
    } else {
        Err(NurbsError::Singular)
    }
}

impl NurbsCurve {
    /// The curve through all `points` in order. Its domain runs from zero to
    /// the length of the polygon through the points.
    ///
    /// With a degree above seven and very uneven distances the numbers may not
    /// have the digits for such a curve. That is an error.
    ///
    /// `tangents` are optional directions at the two ends; their lengths do not
    /// matter. The degree is lowered when there are too few points for it.
    pub fn interpolate(
        points: &[Point],
        degree: usize,
        spacing: Spacing,
        tangents: (Option<Vec3>, Option<Vec3>),
    ) -> Result<Self, NurbsError> {
        let points = distinct(points)?;
        let params = spaced(&points, spacing)?;
        // With this domain a speed of one is natural.
        let unit = |d: Option<Vec3>| match d {
            Some(d) => d.try_unit().ok_or(NurbsError::Geometry).map(Some),
            None => Ok(None),
        };
        Self::interpolate_at(
            &params,
            &points,
            degree,
            (unit(tangents.0)?, unit(tangents.1)?),
        )
    }

    /// The curve that passes through `points[i]` at `params[i]`, which must
    /// increase. `slopes` are optional derivatives by the parameter at the two
    /// ends. The degree is lowered when there are too few points for it.
    pub fn interpolate_at(
        params: &[f64],
        points: &[Point],
        degree: usize,
        slopes: (Option<Vec3>, Option<Vec3>),
    ) -> Result<Self, NurbsError> {
        if params.len() != points.len() {
            return Err(NurbsError::PointCount {
                needed: params.len(),
                got: points.len(),
            });
        }
        let (mut rhs, _) = homogeneous(points, None)?;
        if slopes.0.is_none() && slopes.1.is_none() {
            let (p, knots) = interpolate_rows(params, degree, &mut rhs, 1)?;
            return Self::from_polynomial(p, knots, rhs);
        }
        if degree == 0 || degree > MAX_DEGREE {
            return Err(NurbsError::Degree(degree));
        }
        if params.len() < 2 || !increasing(params) {
            return Err(NurbsError::Singular);
        }
        // An end with a slope counts as two conditions at the same parameter.
        let mut at = params.to_vec();
        let last = params[params.len() - 1];
        if let Some(d) = slopes.0 {
            at.insert(0, params[0]);
            rhs.insert(1, [d.x, d.y, d.z, 0.0]);
        }
        if let Some(d) = slopes.1 {
            at.push(last);
            rhs.insert(rhs.len() - 1, [d.x, d.y, d.z, 0.0]);
        }
        let n = at.len();
        let p = degree.min(n - 1);
        if p < 2 {
            return Err(NurbsError::Degree(p));
        }
        let knots = averaged(&at, p);
        let row = |i: usize| {
            let (first, b, d) = bsplines(&knots, p, at[i]);
            let slope = (i == 1 && slopes.0.is_some()) || (i == n - 2 && slopes.1.is_some());
            (first, if slope { d } else { b })
        };
        solve(p, row, &mut rhs, 1)?;
        Self::from_polynomial(p, knots, rhs)
    }

    fn from_polynomial(degree: usize, knots: Vec<f64>, pts: Vec<Hom>) -> Result<Self, NurbsError> {
        Self::new(degree, knots, pts.iter().map(xyz).collect(), None)
    }

    /// A curve with few control points that stays within `tolerance` of all
    /// `points`, by least squares. It starts at the first point and ends at the
    /// last one.
    ///
    /// Knots are added where the error is too large. When that does not help
    /// any more, the curve passes through all points.
    pub fn fit(
        points: &[Point],
        degree: usize,
        tolerance: f64,
    ) -> Result<(Self, FitReport), NurbsError> {
        if degree == 0 || degree > MAX_DEGREE {
            return Err(NurbsError::Degree(degree));
        }
        let points = distinct(points)?;
        let mut params = spaced(&points, Spacing::Chord)?;
        let n = points.len();
        let domain = (0.0, params[n - 1]);
        let mut inner: Vec<f64> = Vec::new();
        while inner.len() + degree + 1 < n {
            let Some(mut curve) = least_squares(&params, &points, degree, &inner) else {
                break;
            };
            // Moving each parameter to the closest point and solving again
            // lowers the error without more control points.
            for round in 0..3 {
                let report = FitReport::new(
                    params
                        .iter()
                        .zip(&points)
                        .map(|(&t, p)| curve.eval(t).dist(*p)),
                );
                if report.max_error <= tolerance {
                    return Ok((curve, report));
                }
                // Not worth it while the curve is still far too stiff.
                if round == 2 || report.max_error > 30.0 * tolerance {
                    break;
                }
                let moved: Vec<f64> = (0..n)
                    .map(|i| match i {
                        0 => domain.0,
                        i if i == n - 1 => domain.1,
                        i => curve.project(points[i], Some(params[i]), domain),
                    })
                    .collect();
                if !increasing(&moved) {
                    break;
                }
                let Some(next) = least_squares(&moved, &points, degree, &inner) else {
                    break;
                };
                let worst = |c: &NurbsCurve, at: &[f64]| {
                    at.iter()
                        .zip(&points)
                        .map(|(&t, p)| c.eval(t).dist(*p))
                        .fold(0.0, f64::max)
                };
                if worst(&next, &moved) >= report.max_error {
                    break;
                }
                (params, curve) = (moved, next);
            }
            // Split every span whose error is too large, into parts with the
            // same number of points. The error falls with the power degree + 1
            // of the length, which tells how many parts are needed.
            let ends: Vec<f64> = [domain.0]
                .into_iter()
                .chain(inner.iter().copied())
                .chain([domain.1])
                .collect();
            let mut more = inner.clone();
            for w in ends.windows(2) {
                let from = params.partition_point(|&t| t < w[0]);
                let to = params.partition_point(|&t| t < w[1]).max(from);
                let error = (from..to)
                    .map(|i| curve.eval(params[i]).dist(points[i]))
                    .fold(0.0, f64::max);
                let count = to - from;
                if error > tolerance && count >= 3 {
                    let parts = libm::pow(error / tolerance, 1.0 / (degree + 1) as f64).ceil();
                    let parts = (parts as usize).clamp(2, (count / 2).max(2));
                    for k in 1..parts {
                        let m = from + count * k / parts;
                        more.push(0.5 * (params[m - 1] + params[m]));
                    }
                }
            }
            if more.len() == inner.len() {
                break;
            }
            more.sort_unstable_by(f64::total_cmp);
            inner = more;
        }
        let curve = Self::interpolate_at(&params, &points, degree, (None, None))?;
        let report = FitReport::new(
            params
                .iter()
                .zip(&points)
                .map(|(&t, p)| curve.eval(t).dist(*p)),
        );
        Ok((curve, report))
    }

    /// A curve through as many points of the function `f` on `[t0, t1]` as it
    /// takes to come within `tolerance` of it at equal parameters.
    ///
    /// The tolerance is an aim and not a promise: the error is measured at three
    /// places between neighbouring points, and can be larger elsewhere.
    pub fn approximate(
        f: impl Fn(f64) -> Point,
        (t0, t1): (f64, f64),
        degree: usize,
        tolerance: f64,
    ) -> Result<(Self, FitReport), NurbsError> {
        if !(t0.is_finite() && t1.is_finite() && t1 > t0) {
            return Err(NurbsError::EmptyDomain);
        }
        check_tolerance(tolerance)?;
        let mut ts = nodes((t0, t1), degree);
        let mut points: Vec<Point> = ts.iter().map(|&t| f(t)).collect();
        let mut reached = f64::INFINITY;
        loop {
            let curve = Self::interpolate_at(&ts, &points, degree, (None, None))
                .map_err(|e| crowded(e, reached))?;
            let mut errors = Vec::with_capacity(3 * ts.len());
            let (mut more_t, mut more_p) = (vec![ts[0]], vec![points[0]]);
            for i in 1..ts.len() {
                let (a, b) = (ts[i - 1], ts[i]);
                let at = |x: f64| {
                    let t = a + (b - a) * x;
                    let p = f(t);
                    (t, p, curve.eval(t).dist(p))
                };
                let (m, p, e) = at(0.5);
                let worst = e.max(at(0.2).2).max(at(0.8).2);
                errors.push(worst);
                let met = worst <= tolerance;
                if !met && m > a && m < b {
                    more_t.push(m);
                    more_p.push(p);
                }
                more_t.push(b);
                more_p.push(points[i]);
            }
            let report = FitReport::new(errors.into_iter());
            if report.max_error <= tolerance {
                return Ok((curve, report));
            }
            reached = report.max_error;
            if more_t.len() == ts.len() || more_t.len() > 8192 {
                return Err(NurbsError::Tolerance {
                    error: report.max_error,
                });
            }
            (ts, points) = (more_t, more_p);
        }
    }
}

/// A tolerance of zero can never be met, so refining would only waste time.
fn check_tolerance(tolerance: f64) -> Result<(), NurbsError> {
    if tolerance > 0.0 {
        Ok(())
    } else {
        Err(NurbsError::Tolerance {
            error: f64::INFINITY,
        })
    }
}

/// Next to a jump of the function the points come so close together that no curve
/// through them can be made. The error is then what was `reached` before.
fn crowded(e: NurbsError, reached: f64) -> NurbsError {
    match e {
        NurbsError::Discontinuous { .. } => NurbsError::Tolerance { error: reached },
        e => e,
    }
}

/// Evenly spaced first guess for interpolation nodes.
fn nodes((a, b): (f64, f64), degree: usize) -> Vec<f64> {
    let n = degree + 4;
    (0..=n)
        .map(|i| {
            if i == n {
                b
            } else {
                a + (b - a) * (i as f64 / n as f64)
            }
        })
        .collect()
}

/// The curve with the given interior knots that is closest to the points at
/// their parameters. The end points are met exactly. `None` when the points do
/// not determine it.
fn least_squares(params: &[f64], points: &[Point], p: usize, inner: &[f64]) -> Option<NurbsCurve> {
    let last = points.len() - 1;
    let mut knots = vec![params[0]; p + 1];
    knots.extend_from_slice(inner);
    knots.extend(std::iter::repeat_n(params[last], p + 1));
    let n = inner.len() + p + 1;
    let hom = |p: Point| [p.x, p.y, p.z, 1.0];
    let (first_pt, last_pt) = (hom(points[0]), hom(points[last]));
    // The first and last control points are known. Solve the normal equations
    // for the others.
    let free = n - 2;
    let mut pts = vec![[0.0; 4]; free];
    if free > 0 {
        let mut m = Banded::new(free, p);
        for (&t, &pt) in params.iter().zip(points).take(last).skip(1) {
            let (first, b, _) = bsplines(&knots, p, t);
            let mut target = hom(pt);
            for j in 0..=p {
                let known = match first + j {
                    0 => first_pt,
                    i if i == n - 1 => last_pt,
                    _ => continue,
                };
                (0..4).for_each(|l| target[l] -= b[j] * known[l]);
            }
            for j in 0..=p {
                let row = first + j;
                if row == 0 || row == n - 1 {
                    continue;
                }
                (0..4).for_each(|l| pts[row - 1][l] += b[j] * target[l]);
                for k in 0..=p {
                    let col = first + k;
                    if col > 0 && col < n - 1 {
                        m.add(row - 1, col - 1, b[j] * b[k]).ok()?;
                    }
                }
            }
        }
        m.factor().ok()?;
        m.solve(&mut pts, 1);
    }
    pts.insert(0, first_pt);
    pts.push(last_pt);
    NurbsCurve::from_polynomial(p, knots, pts).ok()
}

impl NurbsSurface {
    /// The surface through a grid of points, `points[i + j * count_u]`. The
    /// parameters in each direction are chord lengths averaged over the grid,
    /// from zero to the mean length of the grid lines. Degrees are lowered when
    /// there are too few points for them.
    pub fn interpolate_grid(
        points: &[Point],
        count_u: usize,
        degree_u: usize,
        degree_v: usize,
    ) -> Result<Self, NurbsError> {
        if count_u < 2 || points.len() < 2 * count_u || !points.len().is_multiple_of(count_u) {
            return Err(NurbsError::PointCount {
                needed: 2 * count_u.max(2),
                got: points.len(),
            });
        }
        let count_v = points.len() / count_u;
        let mean = |n: usize, m: usize, at: &dyn Fn(usize, usize) -> Point| {
            let mut gaps = vec![0.0; n - 1];
            let mut length = 0.0;
            for j in 0..m {
                let chords: Vec<f64> = (1..n).map(|i| at(i - 1, j).dist(at(i, j))).collect();
                let total: f64 = chords.iter().sum();
                // A line drawn together to a point says nothing about spacing.
                if total > 0.0 {
                    (0..n - 1).for_each(|i| gaps[i] += chords[i] / total);
                    length += total / m as f64;
                }
            }
            parameters(&gaps, length)
        };
        if points.iter().any(|p| !p.is_finite()) {
            return Err(NurbsError::Geometry);
        }
        let us = mean(count_u, count_v, &|i, j| points[i + j * count_u])?;
        let vs = mean(count_v, count_u, &|i, j| points[j + i * count_u])?;
        Self::interpolate_grid_at(&us, &vs, points, degree_u, degree_v)
    }

    /// The surface that passes through `points[i + j * us.len()]` at
    /// `(us[i], vs[j])`. Both parameter lists must increase.
    pub fn interpolate_grid_at(
        us: &[f64],
        vs: &[f64],
        points: &[Point],
        degree_u: usize,
        degree_v: usize,
    ) -> Result<Self, NurbsError> {
        if points.len() != us.len() * vs.len() {
            return Err(NurbsError::PointCount {
                needed: us.len() * vs.len(),
                got: points.len(),
            });
        }
        let (mut net, _) = homogeneous(points, None)?;
        let (q, knots_v) = interpolate_rows(vs, degree_v, &mut net, us.len())?;
        let mut turned = transposed(&net, us.len());
        let (p, knots_u) = interpolate_rows(us, degree_u, &mut turned, vs.len())?;
        let pts = transposed(&turned, vs.len());
        Self::new(p, q, knots_u, knots_v, pts.iter().map(xyz).collect(), None)
    }

    /// A surface through a grid of points of the function `f`, which is refined
    /// until the surface is within `tolerance` of it at equal parameters.
    ///
    /// The tolerance is an aim and not a promise: the error is measured in the
    /// middle of the grid cells and of their edges, and can be larger elsewhere.
    pub fn approximate(
        f: impl Fn(f64, f64) -> Point,
        u: (f64, f64),
        v: (f64, f64),
        degree: usize,
        tolerance: f64,
    ) -> Result<(Self, FitReport), NurbsError> {
        if ![u, v]
            .iter()
            .all(|r| r.0.is_finite() && r.1.is_finite() && r.1 > r.0)
        {
            return Err(NurbsError::EmptyDomain);
        }
        check_tolerance(tolerance)?;
        let (mut us, mut vs) = (nodes(u, degree), nodes(v, degree));
        let mut reached = f64::INFINITY;
        let middles = |ts: &[f64]| {
            ts.windows(2)
                .map(|w| 0.5 * (w[0] + w[1]))
                .collect::<Vec<_>>()
        };
        loop {
            let sample = |us: &[f64], vs: &[f64]| -> Vec<Point> {
                vs.iter()
                    .flat_map(|&v| us.iter().map(move |&u| (u, v)))
                    .map(|(u, v)| f(u, v))
                    .collect()
            };
            let s = Self::interpolate_grid_at(&us, &vs, &sample(&us, &vs), degree, degree)
                .map_err(|e| crowded(e, reached))?;
            let (mid_u, mid_v) = (middles(&us), middles(&vs));
            // Largest error per column and per row, and all errors.
            let check = |us: &[f64], vs: &[f64]| {
                let want = sample(us, vs);
                let mut have = vec![Point::ZERO; want.len()];
                s.eval_grid(us, vs, &mut have);
                let (mut cols, mut rows) = (vec![0.0f64; us.len()], vec![0.0f64; vs.len()]);
                let mut all = Vec::with_capacity(want.len());
                for (k, (a, b)) in want.iter().zip(&have).enumerate() {
                    let e = a.dist(*b);
                    let e = if e.is_finite() { e } else { f64::INFINITY };
                    let (i, j) = (k % us.len(), k / us.len());
                    cols[i] = cols[i].max(e);
                    rows[j] = rows[j].max(e);
                    all.push(e);
                }
                (cols, rows, all)
            };
            let (mut bad_u, _, mut errors) = check(&mid_u, &vs);
            let (_, mut bad_v, more) = check(&us, &mid_v);
            errors.extend(more);
            let (cols, rows, centres) = check(&mid_u, &mid_v);
            errors.extend(centres);
            let report = FitReport::new(errors.into_iter());
            if report.max_error <= tolerance {
                return Ok((s, report));
            }
            reached = report.max_error;
            let over = |e: &[f64]| e.iter().any(|&e| e > tolerance);
            if !over(&bad_u) && !over(&bad_v) {
                (bad_u, bad_v) = (cols, rows);
            }
            let refine = |ts: &[f64], mids: &[f64], bad: &[f64]| {
                let mut out = vec![ts[0]];
                for i in 0..mids.len() {
                    if bad[i] > tolerance && mids[i] > ts[i] && mids[i] < ts[i + 1] {
                        out.push(mids[i]);
                    }
                    out.push(ts[i + 1]);
                }
                out
            };
            let (nu, nv) = (refine(&us, &mid_u, &bad_u), refine(&vs, &mid_v, &bad_v));
            let stuck = nu.len() == us.len() && nv.len() == vs.len();
            if stuck || nu.len() > 1025 || nv.len() > 1025 {
                return Err(NurbsError::Tolerance {
                    error: report.max_error,
                });
            }
            (us, vs) = (nu, nv);
        }
    }
}
