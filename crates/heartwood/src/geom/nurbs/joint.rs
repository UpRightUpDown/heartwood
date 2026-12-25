//! Whether pieces pass smoothly into each other.
//!
//! Both sides are compared at the joint itself, and at all places along it at
//! once. Take two patches with the row `C` of control points in common, and the
//! next rows `L` and `R` on both sides of it. The steps from `C` to `L` and to
//! `R` are polynomials along the joint, and so is the tangent `C'`. So the
//! normals `(L - C) x C'` and `C' x (R - C)` are polynomials too, apart from
//! positive factors. They have the same direction where their cross product is
//! zero and their dot product is positive. That cross product is `C'` times the
//! determinant of `C`, `C'`, `L` and `R`, which is zero where the four points
//! have a common plane.

use super::basis::BINOMIAL;
use super::curve::reach;
use super::knots::Axis;
use super::{Hom, NurbsCurve, NurbsSurface, project};
use crate::TOL;
use crate::math::{Aabb, Vec3, powi};
use smallvec::{SmallVec, smallvec};

/// The largest angle between two pieces that pass smoothly into each other, in
/// radian. The cosine is then 1e-12 below one.
const SMOOTH: f64 = 1.414e-6;

/// The same where the directions are not those at the joint itself: with pieces
/// shorter than `TOL` between the two, or behind steps that are passed over. A
/// bend with a radius of 0.01 mm turns by this much over that length. What turns
/// more has a kink there that nobody could tell from a corner.
const ACROSS: f64 = 1e-5;

/// A vector that is a polynomial along a joint: its Bernstein coefficients times
/// their binomial numbers. In this form a product is a plain convolution, and a
/// first coefficient of zero is a factor that can be left out.
type Field = SmallVec<[Term; 8]>;

#[derive(Clone, Copy, Default)]
struct Term {
    v: Vec3,
    /// The length of `v`, and a bound on the error in it.
    len: f64,
    off: f64,
}

impl Term {
    fn new(v: Vec3, off: f64) -> Term {
        Term { v, len: v.norm(), off }
    }
}

/// Coefficients from vectors and the bounds on their errors.
fn measured(c: &[(Vec3, f64)]) -> Field {
    c.iter().map(|&(v, off)| Term::new(v, off)).collect()
}

/// A row of control points: places and weights.
struct Row {
    at: SmallVec<[Vec3; 6]>,
    w: SmallVec<[f64; 6]>,
}

impl Row {
    fn new(net: &[Hom], from: usize, step: usize, count: usize) -> Row {
        let points = || net[from..].iter().step_by(step).take(count);
        Row { at: points().map(project).collect(), w: points().map(|h| h[3]).collect() }
    }

    /// The direction from this row to another one, from places that are off by
    /// `noise` at most.
    fn to(&self, o: &Row, noise: f64) -> Field {
        let n = self.at.len() - 1;
        let (v, w) = (&self.w, &o.w);
        let same = (1..=n).all(|j| (v[j] * w[0] - w[j] * v[0]).abs() <= 1e-12 * v[j] * w[0]);
        if same {
            // The denominators are the same up to a factor.
            let step = |j: usize| {
                let f = v[j] / v[0] * BINOMIAL[n][j];
                Term::new((o.at[j] - self.at[j]) * f, noise * f)
            };
            return (0..=n).map(step).collect();
        }
        // X / v - Y / w has the direction of X w - Y v, in which each pair of
        // control points has the factor of both weights.
        let mut out: SmallVec<[_; 8]> = smallvec![(Vec3::ZERO, 0.0); 2 * n + 1];
        for i in 0..=n {
            for j in 0..=n {
                let f = (v[i] / v[0]) * (w[j] / w[0]) * BINOMIAL[n][i] * BINOMIAL[n][j];
                out[i + j].0 += (o.at[j] - self.at[i]) * f;
                out[i + j].1 += noise * f;
            }
        }
        measured(&out)
    }

    /// The direction of the row itself, as in the numerators of
    /// [`normal_cone`](super::BezierPatch::normal_cone).
    fn along(&self, noise: f64) -> Field {
        let n = self.at.len() - 1;
        let w = &self.w;
        if w.iter().all(|x| (x - w[0]).abs() <= 1e-12 * w[0]) {
            let step = |j: usize| {
                let f = BINOMIAL[n - 1][j];
                Term::new((self.at[j + 1] - self.at[j]) * f, noise * f)
            };
            return (0..n).map(step).collect();
        }
        let mut out: SmallVec<[_; 8]> = smallvec![(Vec3::ZERO, 0.0); 2 * n - 1];
        for i in 0..n {
            for j in i + 1..=n {
                let f = (w[i] / w[0]) * (w[j] / w[0]) * BINOMIAL[n][i] * BINOMIAL[n][j];
                let f = f * (j - i) as f64;
                out[i + j - 1].0 += (self.at[j] - self.at[i]) * f;
                out[i + j - 1].1 += noise * f;
            }
        }
        measured(&out)
    }
}

/// The part of a field that has a direction: without the coefficients at both
/// ends that stand for a length up to `TOL`, as next to a pole. `None` when
/// nothing is left. `noise` is what the field was made with.
fn clear(f: Field, noise: f64) -> Option<Field> {
    let long = |x: &Term| x.len * noise > TOL * x.off;
    let (first, last) = (f.iter().position(long)?, f.iter().rposition(long)?);
    Some(f[first..=last].into())
}

/// The greatest length that a coefficient of a field stands for.
fn longest(f: &Field, noise: f64) -> f64 {
    f.iter().fold(0.0, |l: f64, x| l.max(x.len / x.off * noise))
}

/// Whether the step to the control point number `k` from an end, of the length
/// `a`, has no say in the direction, because the next one of the length `b` takes
/// over before the shape has moved by `TOL`.
///
/// Next to the end the shape is about `a x^k + b x^(k + 1)`. The second term is
/// the larger one from `x = a / b` on, and there the shape is `a (a / b)^k` away.
/// That needs a small `x`. On a piece that is run through evenly `a / b` is one
/// half or more, and its first step is the tangent, however short the piece is.
fn gives_way(a: f64, b: f64, k: usize) -> bool {
    4.0 * a < b && a * powi(a / b, k as u32) <= TOL
}

fn cross(a: &Field, b: &Field) -> Field {
    let mut out: SmallVec<[_; 8]> = smallvec![(Vec3::ZERO, 0.0); a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j].0 += x.v.cross(y.v);
            out[i + j].1 += doubt(x, y);
        }
    }
    measured(&out)
}

/// A bound on the error in a product of two vectors.
fn doubt(a: &Term, b: &Term) -> f64 {
    a.len * b.off + b.len * a.off + a.off * b.off
}

/// Whether two fields have the same direction everywhere, up to an angle.
///
/// Where the angle is at most `limit`, the length of their cross product is at
/// most `limit` times their dot product. The pairs of products for which that
/// holds form a cone, so it holds everywhere when it holds for all coefficients.
/// At the ends the first and the last coefficient are the products themselves.
/// If those fail, the directions differ. Otherwise the halves are looked at.
fn agree(a: &Field, b: &Field, limit: f64) -> bool {
    // Dot product, cross product and a bound on the error of both.
    let mut c: SmallVec<[[f64; 5]; 32]> = smallvec![[0.0; 5]; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            let (dot, cross) = (x.v.dot(y.v), x.v.cross(y.v));
            let more = [dot, cross.x, cross.y, cross.z, doubt(x, y)];
            c[i + j].iter_mut().zip(more).for_each(|(c, d)| *c += d);
        }
    }
    let fine = |c: &[f64; 5]| {
        c[0] >= -c[4] && Vec3::new(c[1], c[2], c[3]).norm() <= limit * c[0] + c[4]
    };
    let n = c.len();
    // Fields that are zero have no direction to agree on.
    if !fine(&c[0]) || !fine(&c[n - 1]) || c.iter().all(|c| c[0] <= c[4]) {
        return false;
    }
    if c.iter().all(fine) {
        return true;
    }
    let mut binomial = 1.0;
    for (k, c) in c.iter_mut().enumerate() {
        c.iter_mut().for_each(|x| *x /= binomial);
        binomial = binomial * (n - 1 - k) as f64 / (k + 1) as f64;
    }
    // Each halving brings the coefficients four times closer to the values. What
    // is left after so many differs from the limit only by rounding, and there
    // it is safer to say no.
    let mut todo = vec![c];
    for _ in 0..200 {
        let Some(mut high) = todo.pop() else {
            return true;
        };
        if high.iter().all(fine) {
            continue;
        }
        let mut low = high.clone();
        for k in 0..n {
            low[k] = high[0];
            for i in 0..n - 1 - k {
                high[i] = std::array::from_fn(|l| 0.5 * (high[i][l] + high[i + 1][l]));
            }
        }
        if !fine(&high[0]) {
            return false;
        }
        todo.extend([low, high]);
    }
    false
}

impl Axis {
    /// Whether the knots from the start of piece `i` to that of piece `j` allow a
    /// kink there.
    fn loose(&self, i: usize, j: usize) -> bool {
        let first = self.knots.partition_point(|&k| k < self.breaks[i]);
        self.knots.partition_point(|&k| k <= self.breaks[j]) - first >= self.degree
    }
}

/// How two pieces meet.
#[derive(Clone, Copy, PartialEq)]
enum Meeting {
    Smooth,
    Bent,
    /// The joint is shorter than `TOL`, so it has no direction.
    Point,
}

/// Compares the ways in which two pieces arrive at a joint and leave it. `ways`
/// returns them with the numbers of the control points that they come from, and
/// `still` says without much work that one of them may not be the first.
fn meeting(
    loose: bool,
    apart: bool,
    still: impl FnOnce() -> bool,
    ways: impl FnOnce() -> Option<([Field; 2], [usize; 2])>,
) -> Meeting {
    // Where the knots allow no kink, the first derivative is the same on both
    // sides. Only where it is zero, or as good as zero, the direction can jump.
    if !(loose || apart || still()) {
        return Meeting::Smooth;
    }
    let Some(([a, b], steps)) = ways() else {
        return Meeting::Point;
    };
    let first = steps == [1, 1];
    let limit = if first && !apart { SMOOTH } else { ACROSS };
    if first && !(loose || apart) || agree(&a, &b, limit) {
        Meeting::Smooth
    } else {
        Meeting::Bent
    }
}

impl NurbsCurve {
    /// Rounding in the difference of two control points.
    fn grain(&self) -> f64 {
        16.0 * f64::EPSILON * reach(&self.bounds)
    }

    /// The direction in which the curve leaves an end of piece `k`, with the
    /// number of the control point that it leads to, counted from there.
    fn way(&self, k: usize, end: bool) -> Option<(Term, usize)> {
        let m = self.degree() + 1;
        let net = &self.beziers[k * m..][..m];
        let at = |i: usize| project(&net[if end { m - 1 - i } else { i }]);
        let noise = self.grain();
        let step = |i: usize| Term::new(at(i) - at(0), noise);
        let mut own = step(1);
        for i in 1..m {
            let next = (i + 1 < m).then(|| step(i + 1));
            if own.len > TOL && !next.is_some_and(|x| gives_way(own.len, x.len, i)) {
                return Some((own, i));
            }
            own = next?;
        }
        None
    }

    /// The inner parameters at which the curve turns a corner.
    ///
    /// Pieces that are shorter than [`TOL`](crate::TOL) are passed over, since
    /// all of such a piece is one point. A corner may also lie at a simple knot,
    /// where several control points are at the same place.
    pub fn corners(&self) -> Vec<f64> {
        let (axis, m) = (&self.axis, self.degree() + 1);
        let net = |k: usize| &self.beziers[k * m..][..m];
        let long = |k: &usize| {
            let first = project(&net(*k)[0]);
            net(*k)[1..].iter().rev().any(|h| project(h).dist(first) > TOL)
        };
        let size = self.bounds.diagonal();
        let bent = |&(i, j): &(usize, usize)| {
            let still = || {
                let short = |a: &Hom, b: &Hom| project(a).dist2(project(b)) <= TOL * size;
                short(&net(i)[m - 1], &net(i)[m - 2]) || short(&net(j)[0], &net(j)[1])
            };
            let ways = || {
                let ((mut a, k), (b, l)) = (self.way(i, true)?, self.way(j, false)?);
                a.v = -a.v;
                Some(([smallvec![a], smallvec![b]], [k, l]))
            };
            meeting(axis.loose(i + 1, j), j > i + 1, still, ways) == Meeting::Bent
        };
        let pieces: Vec<usize> = (0..axis.spans()).filter(long).collect();
        let pairs = pieces.windows(2).map(|w| (w[0], w[1]));
        pairs.filter(bent).map(|(i, _)| axis.breaks[i + 1]).collect()
    }

    /// Whether the ends coincide and the curve passes smoothly from one to the
    /// other.
    pub(super) fn ends_meet(&self) -> bool {
        let (a, b) = self.domain();
        let ((p, dp), (q, dq)) = (self.d1(a), self.d1(b));
        p.dist(q) <= together(&self.bounds)
            && match (dp.try_unit(), dq.try_unit()) {
                (Some(x), Some(y)) => x.dist(y) <= SMOOTH,
                _ => false,
            }
    }
}

/// The distance up to which the ends of a shape in this box are the same place:
/// `TOL` and rounding. A shape that is itself not much larger than that has two
/// ends all the same.
fn together(b: &Aabb) -> f64 {
    TOL.min(1e-2 * b.diagonal()) + 8.0 * f64::EPSILON * reach(b)
}

/// The lines of control points at one end of a patch, counted from the end.
struct Fringe<'a> {
    net: &'a [Hom],
    /// From one line to the next, and from one point on a line to the next.
    step: usize,
    other: usize,
    count: usize,
    /// Number of the line at the end, and whether the others are before it.
    end: usize,
    back: bool,
}

impl Fringe<'_> {
    /// The control point `j` on the line `k` steps from the end.
    fn at(&self, k: usize, j: usize) -> Vec3 {
        let line = if self.back { self.end - k } else { self.end + k };
        project(&self.net[line * self.step + j * self.other])
    }
    /// The line `k` steps from the end.
    fn row(&self, k: usize) -> Row {
        let line = if self.back { self.end - k } else { self.end + k };
        Row::new(self.net, line * self.step, self.other, self.count)
    }
    /// The direction into the patch, with the number of the line that it leads to.
    /// `None` when the patch is a line there.
    fn inward(&self, border: &Row, degree: usize, noise: f64) -> Option<(Field, usize)> {
        let step = |k: usize| border.to(&self.row(k), noise);
        let mut own = step(1);
        for k in 1..=degree {
            let next = (k < degree).then(|| step(k + 1));
            let far = |f: &Field| longest(f, noise);
            if !next.as_ref().is_some_and(|x| gives_way(far(&own), far(x), k))
                && let Some(f) = clear(own, noise)
            {
                return Some((f, k));
            }
            own = next?;
        }
        None
    }
}

impl NurbsSurface {
    /// The lines of the patch number `k` in one direction and `l` in the other
    /// one, from its end or its start.
    fn fringe(&self, along_v: bool, k: usize, l: usize, end: bool) -> Fringe<'_> {
        let (p, q) = self.degrees();
        let (net, n, step, other, count) = if along_v {
            (self.patch(l, k).points, q, p + 1, 1, p + 1)
        } else {
            (self.patch(k, l).points, p, 1, p + 1, q + 1)
        };
        Fringe { net, step, other, count, end: if end { n } else { 0 }, back: end }
    }

    /// Rounding in the difference of two control points.
    fn grain(&self) -> f64 {
        16.0 * f64::EPSILON * reach(&self.bounds())
    }

    /// The inner parameters in `v`, or in `u`, at which patches meet at an angle.
    ///
    /// Patches that are shorter than [`TOL`](crate::TOL) across the joint are
    /// passed over, since all of such a patch is one line. How short they are in
    /// the parameters does not matter. A crease may also lie at a simple knot,
    /// where several lines of control points are at the same place.
    pub fn creases(&self, along_v: bool) -> impl Iterator<Item = f64> {
        let (here, other) = if along_v { (&self.v, &self.u) } else { (&self.u, &self.v) };
        let (noise, degree, size) = (self.grain(), here.degree, self.bounds().diagonal());
        let bent = |i: usize, j: usize, l: usize| {
            let (a, b) = (self.fringe(along_v, i, l, true), self.fringe(along_v, j, l, false));
            let still = || {
                let short = |f: &Fringe| {
                    (0..f.count).all(|k| f.at(1, k).dist2(f.at(0, k)) <= TOL * size)
                };
                short(&a) || short(&b)
            };
            let ways = || {
                // With short patches between, the two borders are not the same line,
                // but at most `TOL` apart. So one tangent serves both sides.
                let (c, d) = (a.row(0), b.row(0));
                let t = clear(c.along(noise), noise)?;
                let ((l, m), (r, n)) = (a.inward(&c, degree, noise)?, b.inward(&d, degree, noise)?);
                Some(([cross(&l, &t), cross(&t, &r)], [m, n]))
            };
            meeting(here.loose(i + 1, j), j > i + 1, still, ways)
        };
        // For each joint: whether it is bent somewhere, and whether it has a
        // direction anywhere. One that is a point as a whole is no smooth joint.
        let mut found = vec![(false, None); here.spans()];
        for l in 0..other.spans() {
            let long = |k: &usize| {
                let f = self.fringe(along_v, *k, l, false);
                let far = |i: usize| (0..f.count).any(|j| f.at(i, j).dist(f.at(0, j)) > TOL);
                (1..=degree).rev().any(far)
            };
            let mut last = None;
            for j in (0..here.spans()).filter(long) {
                if let Some(i) = last.replace(j) {
                    let how = bent(i, j, l);
                    let joint = &mut found[i + 1];
                    joint.0 |= how == Meeting::Bent;
                    joint.1 = Some(joint.1.unwrap_or(false) || how != Meeting::Point);
                }
            }
        }
        let breaks = &here.breaks;
        let kink = |(_, x): &(usize, (bool, Option<bool>))| x.0 || x.1 == Some(false);
        found.into_iter().enumerate().filter(kink).map(|(k, _)| breaks[k])
    }

    /// Whether the two ends of a direction are the same curve, smoothly joined
    /// or not, and more than a point.
    pub fn ends_touch(&self, along_v: bool) -> bool {
        let (nu, nv) = self.counts();
        let points = self.control_points();
        let (tol, size) = (together(&self.bounds()), self.bounds().diagonal());
        let (n, last, stride) =
            if along_v { (nu, (nv - 1) * nu, 1) } else { (nv, nu - 1, nu) };
        let ratio = points[last][3] / points[0][3];
        let start = project(&points[0]);
        (0..n).all(|k| {
            let (a, b) = (&points[k * stride], &points[k * stride + last]);
            // Weights that differ by a factor of 1 + x move a point by up to x
            // times the size.
            project(a).dist(project(b)) <= tol && (b[3] / a[3] / ratio - 1.0).abs() * size <= tol
        }) && (1..n).any(|k| project(&points[k * stride]).dist(start) > tol)
    }

    /// Whether the two ends of a direction are the same curve and the surface
    /// passes smoothly from one to the other.
    pub(super) fn ends_meet(&self, along_v: bool) -> bool {
        if !self.ends_touch(along_v) {
            return false;
        }
        let (here, other) = if along_v { (&self.v, &self.u) } else { (&self.u, &self.v) };
        let noise = self.grain();
        // The seam may end in a pole, but it must have a direction somewhere.
        let mut seen = false;
        for l in 0..other.spans() {
            let side = |k: usize, end: bool| {
                let lines = self.fringe(along_v, k, l, end);
                clear(lines.row(0).to(&lines.row(1), noise), noise)
            };
            match (side(here.spans() - 1, true), side(0, false)) {
                (Some(mut a), Some(b)) => {
                    a.iter_mut().for_each(|x| x.v = -x.v);
                    if !agree(&a, &b, SMOOTH) {
                        return false;
                    }
                    seen = true;
                }
                (None, None) => {}
                _ => return false,
            }
        }
        seen
    }
}
