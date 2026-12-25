use super::knots::{Axis, Lines};
use super::project::{Foot, Search, rounding};
use super::{Hom, NurbsError, basis, homogeneous, hull_box, project, settle_weights, xyz};
use crate::math::{Aabb, Point, Transform, Vec3};
use smallvec::SmallVec;

/// A curve made of polynomial or rational pieces.
///
/// The knots are always clamped: the curve starts at its first control point
/// and ends at its last one.
#[derive(Clone, Debug)]
pub struct NurbsCurve {
    pub(super) axis: Axis,
    points: Vec<Hom>,
    /// `degree + 1` control points for each piece between knots.
    pub(super) beziers: Vec<Hom>,
    boxes: Vec<Aabb>,
    pub(super) bounds: Aabb,
    rational: bool,
}

impl PartialEq for NurbsCurve {
    fn eq(&self, o: &NurbsCurve) -> bool {
        self.axis.knots == o.axis.knots && self.points == o.points
    }
}

/// One polynomial or rational piece of a curve, between two knots.
#[derive(Clone, Copy, Debug)]
pub struct BezierSpan<'a> {
    pub t0: f64,
    pub t1: f64,
    /// Bernstein control points `(w x, w y, w z, w)`.
    pub points: &'a [Hom],
    pub bbox: Aabb,
}

impl NurbsCurve {
    /// Makes a curve from its full knot vector (`points + degree + 1` knots).
    ///
    /// Knots that are not clamped, as in periodic curves, are accepted; the
    /// curve is then the part between the knots `degree` and `points`.
    pub fn new(
        degree: usize,
        knots: Vec<f64>,
        points: Vec<Point>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, NurbsError> {
        let (pts, rational) = homogeneous(&points, weights.as_deref())?;
        Ok(Self::build(
            Lines::new(degree, knots, pts.len(), pts)?,
            rational,
        ))
    }

    /// Makes a curve from control points `(w x, w y, w z, w)`.
    pub fn from_homogeneous(
        degree: usize,
        knots: Vec<f64>,
        mut points: Vec<Hom>,
    ) -> Result<Self, NurbsError> {
        let rational = settle_weights(&mut points)?;
        Ok(Self::build(
            Lines::new(degree, knots, points.len(), points)?,
            rational,
        ))
    }

    /// `lines` must be one checked row with positive weights.
    pub(super) fn build(mut lines: Lines, rational: bool) -> Self {
        let (breaks, mut beziers) = lines.beziers();
        if !rational {
            lines
                .pts
                .iter_mut()
                .chain(&mut beziers)
                .for_each(|p| p[3] = 1.0);
        }
        let axis = Axis::new(lines.degree, lines.knots, breaks);
        Self::assemble(axis, lines.pts, beziers, rational)
    }

    fn assemble(axis: Axis, points: Vec<Hom>, beziers: Vec<Hom>, rational: bool) -> Self {
        let boxes: Vec<Aabb> = beziers
            .chunks_exact(axis.degree + 1)
            .map(hull_box)
            .collect();
        let bounds = boxes.iter().fold(Aabb::EMPTY, |a, b| a.union(*b));
        let mut curve = NurbsCurve {
            axis,
            points,
            beziers,
            boxes,
            bounds,
            rational,
        };
        curve.axis.closed = curve.ends_meet();
        curve
    }

    /// The control points of all Bezier pieces.
    pub(crate) fn beziers(&self) -> &[Hom] {
        &self.beziers
    }
    /// The same curve with other control points for its Bezier pieces, as many
    /// as before.
    pub(crate) fn with_beziers(self, beziers: Vec<Hom>) -> Self {
        Self::assemble(self.axis, self.points, beziers, self.rational)
    }

    fn ends_meet(&self) -> bool {
        let (a, b) = self.domain();
        let ((p, dp), (q, dq)) = (self.d1(a), self.d1(b));
        let size = self.bounds.diagonal();
        p.dist(q) <= 1e-9 * size + 8.0 * f64::EPSILON * reach(&self.bounds)
            && match (dp.try_unit(), dq.try_unit()) {
                (Some(x), Some(y)) => x.dist(y) <= 1e-6,
                _ => false,
            }
    }

    pub(super) fn lines(&self) -> Lines {
        Lines {
            degree: self.axis.degree,
            knots: self.axis.knots.clone(),
            n: self.points.len(),
            pts: self.points.clone(),
        }
    }

    pub fn degree(&self) -> usize {
        self.axis.degree
    }
    /// The clamped knot vector.
    pub fn knots(&self) -> &[f64] {
        &self.axis.knots
    }
    /// The control points as `(w x, w y, w z, w)`.
    pub fn control_points(&self) -> &[Hom] {
        &self.points
    }
    /// False when all weights are the same, so that the curve is polynomial.
    pub fn is_rational(&self) -> bool {
        self.rational
    }
    /// First and last parameter.
    pub fn domain(&self) -> (f64, f64) {
        self.axis.domain()
    }
    /// True when the ends coincide and the tangents there have the same
    /// direction. Parameters of a closed curve wrap round.
    pub fn is_closed(&self) -> bool {
        self.axis.closed
    }

    /// The parameters where pieces meet, with the ends of the domain.
    pub fn breaks(&self) -> &[f64] {
        &self.axis.breaks
    }

    /// The parameters strictly between `t0` and `t1` where pieces meet. On a
    /// closed curve the range may run over the seam.
    pub fn breaks_in(&self, t0: f64, t1: f64) -> impl Iterator<Item = f64> + '_ {
        let (a, b) = self.domain();
        let period = self.axis.period();
        let turns = if period > 0.0 { 2 } else { 1 };
        let n = self.axis.breaks.len();
        let from = usize::from(period == 0.0 || t0 <= a);
        let base = if period > 0.0 { ((t0 - a) / period).floor() * period } else { 0.0 };
        debug_assert!(period > 0.0 || (t0 >= a - 1e-9 && t1 <= b + 1e-9));
        let pad = 1e-12 * (b - a);
        (0..turns)
            .flat_map(move |k| {
                self.axis.breaks[..n - 1].iter().map(move |x| x + base + k as f64 * period)
            })
            .skip(from.min(1) * usize::from(period == 0.0))
            .filter(move |t| *t > t0 + pad && *t < t1 - pad)
    }

    /// The polynomial or rational pieces between knots, in order.
    pub fn spans(&self) -> impl ExactSizeIterator<Item = BezierSpan<'_>> {
        let m = self.axis.degree + 1;
        (0..self.axis.spans()).map(move |k| BezierSpan {
            t0: self.axis.breaks[k],
            t1: self.axis.breaks[k + 1],
            points: &self.beziers[k * m..(k + 1) * m],
            bbox: self.boxes[k],
        })
    }

    /// Homogeneous point and derivatives by the parameter.
    #[inline]
    fn jet<const O: usize>(&self, t: f64) -> [Hom; O] {
        let (k, x, scale) = self.axis.place(t, self.rational);
        let m = self.axis.degree + 1;
        let mut h = basis::curve::<O>(m - 1, &self.beziers[k * m..(k + 1) * m], x);
        let mut s = 1.0;
        for d in &mut h[1..] {
            s *= scale;
            *d = d.map(|v| v * s);
        }
        h
    }

    /// The point at `t`.
    #[inline]
    pub fn eval(&self, t: f64) -> Point {
        let [h] = self.jet::<1>(t);
        if self.rational { project(&h) } else { xyz(&h) }
    }

    /// The point and the first derivative at `t`. At a kink, the derivative of
    /// the piece that starts there.
    #[inline]
    pub fn d1(&self, t: f64) -> (Point, Vec3) {
        let [h, h1] = self.jet::<2>(t);
        if !self.rational {
            return (xyz(&h), xyz(&h1));
        }
        let iw = 1.0 / h[3];
        let p = xyz(&h) * iw;
        (p, (xyz(&h1) - p * h1[3]) * iw)
    }

    /// The point and the first two derivatives at `t`.
    #[inline]
    pub fn d2(&self, t: f64) -> (Point, Vec3, Vec3) {
        let [h, h1, h2] = self.jet::<3>(t);
        if !self.rational {
            return (xyz(&h), xyz(&h1), xyz(&h2));
        }
        let iw = 1.0 / h[3];
        let p = xyz(&h) * iw;
        let d = (xyz(&h1) - p * h1[3]) * iw;
        (p, d, (xyz(&h2) - d * (2.0 * h1[3]) - p * h2[3]) * iw)
    }

    /// Parameter in `range` of the closest point to `p`.
    ///
    /// Without a hint the search is global. Every piece of the curve is either
    /// searched or proved to be no closer than the answer. The proofs allow for
    /// rounding, which is about 1e-14 of the distance to the farthest point of
    /// the piece. Where a piece has very many points at almost the same distance,
    /// the search ends with a larger margin. With a hint only the nearest minimum
    /// downhill from the hint is found.
    ///
    /// On a closed curve the range may run past the end of the domain, by up to
    /// one period in all, and the answer lies in the range as given.
    pub fn project(&self, p: Point, hint: Option<f64>, range: (f64, f64)) -> f64 {
        let (a, b) = self.domain();
        let period = self.axis.period();
        let (mut r0, mut r1) = (range.0.min(range.1), range.0.max(range.1));
        if period > 0.0 && r0.is_finite() && r1.is_finite() {
            r1 = r1.min(r0 + period);
        } else {
            (r0, r1) = (r0.clamp(a, b), r1.clamp(a, b));
        }
        if r0.is_nan() || r1.is_nan() {
            return a;
        }
        if r1 <= r0 || !p.is_finite() {
            return r0;
        }
        if let Some(t) = hint {
            return self.descend(p, t, (r0, r1), 40).u;
        }
        // Pieces in the range, each with the periods to add to its parameters.
        let first = if period > 0.0 {
            ((r0 - a) / period).floor()
        } else {
            0.0
        };
        let turns = if period > 0.0 && r1 > b + first * period {
            2
        } else {
            1
        };
        let pieces = || {
            (0..turns).flat_map(move |turn| {
                let shift = (first + turn as f64) * period;
                (0..self.axis.spans()).filter_map(move |k| {
                    let part = self.axis.overlap(k, r0 - shift, r1 - shift)?;
                    Some((k, shift, part))
                })
            })
        };
        // Start from the piece whose box is nearest.
        let param = |k: usize, shift: f64, x: f64| {
            (self.axis.breaks[k] * (1.0 - x) + self.axis.breaks[k + 1] * x + shift).clamp(r0, r1)
        };
        let start = pieces()
            .map(|(k, s, (x0, x1))| (self.boxes[k].dist2(p), param(k, s, 0.5 * (x0 + x1))))
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map_or(r0, |x| x.1);
        let refine = |t: f64, _: f64| self.descend(p, t, (r0, r1), 40);
        let noise = self.noise(p);
        let mut best = refine(start, 0.0);
        for t in [r0, r1] {
            let d2 = self.eval(t).dist2(p);
            if d2 < best.d2 {
                best = Foot { u: t, v: 0.0, d2 };
            }
        }
        let degree = self.axis.degree;
        let mut search = Search::new((degree, 0), p, noise, (period, 0.0), best, &refine);
        for (k, shift, (x0, x1)) in pieces() {
            if self.boxes[k].dist2(p) >= search.best.d2 {
                continue;
            }
            let mut net = [[0.0; 4]; super::MAX_DEGREE + 1];
            let net = &mut net[..=degree];
            net.copy_from_slice(&self.beziers[k * (degree + 1)..(k + 1) * (degree + 1)]);
            basis::clip(net, 0, 1, degree, x0, x1);
            search.visit((param(k, shift, x0), param(k, shift, x1)), (0.0, 0.0), net);
        }
        search.best.u
    }

    /// Rounding error in the distance to `p`.
    fn noise(&self, p: Point) -> f64 {
        4.0 * f64::EPSILON * (reach(&self.bounds) + p.abs().max_elem())
    }

    /// Newton's method for the closest point, starting at `t`. Only accepts
    /// steps that come closer, or that make no difference beyond rounding.
    fn descend(&self, p: Point, t: f64, range: (f64, f64), steps: usize) -> Foot {
        let (a, b) = range;
        let period = self.axis.period();
        let whole = period > 0.0 && b - a >= period * (1.0 - 1e-12);
        let confine = |t: f64| {
            let t = if whole && (t < a || t > b) {
                t - ((t - a) / period).floor() * period
            } else {
                t
            };
            t.clamp(a, b)
        };
        let mut t = confine(if t.is_finite() { t } else { a });
        let (mut c, mut d1, mut d2) = self.d2(t);
        let mut dist = c.dist2(p);
        let noise = self.noise(p);
        let is_small = |t: f64, step: f64| step.abs() <= 1e-9 * self.axis.wide(t);
        for _ in 0..steps {
            let r = c - p;
            let slope = r.dot(d1);
            let speed = d1.norm2();
            let bend = speed + r.dot(d2);
            let h = if bend > 1e-3 * speed { bend } else { speed };
            if h <= 0.0 || !h.is_finite() {
                break;
            }
            let mut step = (-slope / h).clamp(a - b, b - a);
            let mut moved = false;
            for _ in 0..12 {
                let next = confine(t + step);
                if next == t {
                    break;
                }
                let (c1, e1, e2) = self.d2(next);
                let nd = c1.dist2(p);
                if nd <= dist + rounding(dist, noise) {
                    (t, c, d1, d2, dist) = (next, c1, e1, e2, nd);
                    moved = true;
                    break;
                }
                if is_small(t, step) {
                    break;
                }
                step *= 0.25;
            }
            // Newton doubles the number of correct digits, so after a step
            // this small the next one would be below rounding error.
            if !moved || (h == bend && is_small(t, step)) {
                break;
            }
        }
        Foot {
            u: t,
            v: 0.0,
            d2: dist,
        }
    }

    /// A box around the part of the curve between `t0` and `t1`, from the
    /// control points of that part.
    pub fn bbox(&self, t0: f64, t1: f64) -> Aabb {
        let (t0, t1) = (t0.min(t1), t0.max(t1));
        let (a, b) = self.domain();
        if t1 - t0 >= b - a {
            return self.bounds;
        }
        let (s0, s1) = (self.axis.confine(t0), self.axis.confine(t1));
        if self.axis.closed && (s1 < s0 || (s1 == s0 && t1 > t0)) {
            return self.part_box(s0, b).union(self.part_box(a, s1));
        }
        self.part_box(s0, s1)
    }

    fn part_box(&self, t0: f64, t1: f64) -> Aabb {
        let mut out = Aabb::EMPTY;
        self.nets_in(t0, t1, |k, net| {
            out = out.union(net.map_or(self.boxes[k], hull_box));
        });
        out
    }

    /// An axis and an angle such that no tangent between `t0` and `t1` is
    /// farther from the axis than the angle.
    ///
    /// With positive weights every tangent is a sum of steps from one control
    /// point to the next, each with a factor that is not negative.
    pub(crate) fn tangent_cone(&self, t0: f64, t1: f64) -> Option<(Vec3, f64)> {
        let m = self.axis.degree + 1;
        let point = |h: &Hom| Vec3::new(h[0], h[1], h[2]) / h[3];
        // Steps shorter than rounding error have no direction.
        let least = 8.0 * f64::EPSILON * reach(&self.bounds);
        let mut steps: SmallVec<[Vec3; 8]> = SmallVec::new();
        let mut add = |t0: f64, t1: f64| {
            self.nets_in(t0, t1, |k, net| {
                let net = net.unwrap_or(&self.beziers[k * m..(k + 1) * m]);
                let long = |d: &Vec3| d.norm() > least;
                steps.extend(net.windows(2).map(|w| point(&w[1]) - point(&w[0])).filter(long));
            });
        };
        let (a, b) = self.domain();
        let turns = if self.axis.closed { ((t0 - a) / (b - a)).floor() * (b - a) } else { 0.0 };
        let (t0, t1) = (t0 - turns, t1 - turns);
        add(t0, t1.min(b));
        if self.axis.closed && t1 > b {
            add(a, t1 - (b - a));
        }
        let axis = steps.iter().fold(Vec3::ZERO, |a, &d| a + d.unit()).try_unit()?;
        let spread = steps.iter().map(|d| d.angle(axis)).fold(0.0, f64::max);
        Some((axis, spread + 1e-9))
    }

    /// Calls `f` for every piece between `t0` and `t1` with its number and,
    /// where only a part of it is in the range, the control points of that part.
    /// The range must lie in the domain.
    fn nets_in(&self, t0: f64, t1: f64, mut f: impl FnMut(usize, Option<&[Hom]>)) {
        let m = self.axis.degree + 1;
        let (first, _, _) = self.axis.place(t0, false);
        for k in first..self.axis.spans() {
            let Some((x0, x1)) = self.axis.overlap(k, t0, t1) else {
                break;
            };
            if (x0, x1) == (0.0, 1.0) {
                f(k, None);
                continue;
            }
            let mut net = [[0.0; 4]; super::MAX_DEGREE + 1];
            net[..m].copy_from_slice(&self.beziers[k * m..(k + 1) * m]);
            basis::clip(&mut net[..m], 0, 1, m - 1, x0, x1);
            f(k, Some(&net[..m]));
        }
    }

    pub fn transformed(&self, t: &Transform) -> Self {
        let map = |pts: &[Hom]| pts.iter().map(|h| apply(t, h)).collect::<Vec<_>>();
        let (points, beziers) = (map(&self.points), map(&self.beziers));
        Self::assemble(self.axis.clone(), points, beziers, self.rational)
    }

    /// The same curve run backwards over the same domain.
    pub fn reversed(&self) -> Self {
        let mut l = self.lines();
        l.reverse();
        Self::build(l, self.rational)
    }

    /// The part between `t0` and `t1`, which keeps its parameters. On a closed
    /// curve the part may run over the seam.
    pub fn trimmed(&self, t0: f64, t1: f64) -> Result<Self, NurbsError> {
        let mut l = self.lines();
        l.trim(t0, t1, self.axis.closed)?;
        Ok(Self::build(l, self.rational))
    }

    /// The parts before and after `t`, which must lie inside the domain.
    pub fn split(&self, t: f64) -> Result<(Self, Self), NurbsError> {
        let (a, b) = self.domain();
        if !(t > a && t < b) {
            return Err(NurbsError::Parameter);
        }
        Ok((self.trimmed(a, t)?, self.trimmed(t, b)?))
    }

    /// Adds the knot `t` up to `times` times without changing the shape. A
    /// knot is never repeated more than `degree` times.
    pub fn insert_knot(&self, t: f64, times: usize) -> Result<Self, NurbsError> {
        let (a, b) = self.domain();
        if !(t > a && t < b) {
            return Err(NurbsError::Parameter);
        }
        let mut l = self.lines();
        for _ in 0..times {
            if !l.insert(t) {
                break;
            }
        }
        Ok(Self::build(l, self.rational))
    }

    /// Raises the degree by `by` without changing the shape.
    pub fn elevate_degree(&self, by: usize) -> Result<Self, NurbsError> {
        let mut l = self.lines();
        for _ in 0..by {
            l.elevate()?;
        }
        Ok(Self::build(l, self.rational))
    }

    /// The same shape with the parameters mapped linearly onto `[t0, t1]`.
    pub fn with_domain(&self, t0: f64, t1: f64) -> Result<Self, NurbsError> {
        if !(t0.is_finite() && t1.is_finite() && t1 > t0) {
            return Err(NurbsError::EmptyDomain);
        }
        let mut l = self.lines();
        l.set_domain(t0, t1);
        let l = Lines::new(l.degree, l.knots, l.n, l.pts)?;
        Ok(Self::build(l, self.rational))
    }
}

/// Largest absolute coordinate in a box.
pub(super) fn reach(b: &Aabb) -> f64 {
    b.min.abs().max(b.max.abs()).max_elem()
}

/// Moves a homogeneous control point.
pub(super) fn apply(t: &Transform, h: &Hom) -> Hom {
    let p = t.dir(xyz(h)) * t.scale + t.t * h[3];
    [p.x, p.y, p.z, h[3]]
}
