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
use crate::math::Vec3;
use smallvec::{SmallVec, smallvec};

/// The largest angle between two pieces that pass smoothly into each other, in
/// radian. The cosine is then 1e-12 below one.
const SMOOTH: f64 = 1.414e-6;

/// The largest angle between the directions in which a closed curve or surface
/// arrives and leaves at its seam.
const CLOSED: f64 = 1e-6;

/// Lines of control points up to this part of the size apart are drawn together
/// to one point, as in the poles of a face.
const POLE: f64 = 1e-10;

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
/// ends that stand for a length below `tiny`. `None` when nothing is left.
/// `noise` is what the field was made with.
fn clear(f: Field, noise: f64, tiny: f64) -> Option<Field> {
    let long = |x: &Term| x.len * noise > tiny * x.off;
    let (first, last) = (f.iter().position(long)?, f.iter().rposition(long)?);
    Some(f[first..=last].into())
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
    /// The joints at which the knots allow a kink, as the numbers of the pieces
    /// before and after.
    ///
    /// Pieces shorter than 1e-9 of the domain are passed over. All that happens
    /// within such a piece is a kink for the rest of the kernel, and its few
    /// digits say little about directions.
    fn kinks(&self) -> impl Iterator<Item = (usize, usize)> {
        let short = 1e-9 * self.length();
        let long = move |k: &usize| self.breaks[k + 1] - self.breaks[*k] > short;
        let after = (0..self.spans()).filter(long);
        let pairs = after.clone().zip(after.skip(1));
        pairs.filter(|&(i, j)| {
            let (a, b) = (self.breaks[i + 1], self.breaks[j]);
            let (from, to) = (self.knots.partition_point(|&k| k < a), self.knots.partition_point(|&k| k <= b));
            to - from >= self.degree
        })
    }
}

impl NurbsCurve {
    /// The inner parameters at which the curve turns a corner.
    pub fn corners(&self) -> Vec<f64> {
        let m = self.degree() + 1;
        let noise = 16.0 * f64::EPSILON * reach(&self.bounds);
        // The curve leaves the end of a piece towards the first control point
        // that is somewhere else.
        let way = |k: usize, back: bool| -> Option<Field> {
            let row = Row::new(&self.beziers[k * m..], 0, 1, m);
            let at = |i: usize| row.at[if back { m - 1 - i } else { i }];
            let step = (1..m).map(|i| at(i) - at(0)).find(|d| d.norm() > noise)?;
            Some(smallvec![Term::new(if back { -step } else { step }, noise)])
        };
        let turns = |&(i, j): &(usize, usize)| match (way(i, true), way(j, false)) {
            (Some(a), Some(b)) => !agree(&a, &b, CLOSED),
            _ => false,
        };
        self.axis.kinks().filter(turns).map(|(i, _)| self.axis.breaks[i + 1]).collect()
    }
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
    /// The line `k` steps from the end.
    fn row(&self, k: usize) -> Row {
        let line = if self.back { self.end - k } else { self.end + k };
        Row::new(self.net, line * self.step, self.other, self.count)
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

    /// Rounding in the difference of two control points, and the length below
    /// which it stands for none.
    fn grain(&self, pole: f64) -> (f64, f64) {
        let noise = 16.0 * f64::EPSILON * reach(&self.bounds());
        (noise, noise.max(pole * self.bounds().diagonal()))
    }

    /// The inner parameters in `v`, or in `u`, at which patches meet at an angle.
    pub fn creases(&self, along_v: bool) -> impl Iterator<Item = f64> {
        let (here, other) = if along_v { (&self.v, &self.u) } else { (&self.u, &self.v) };
        let (noise, tiny) = self.grain(POLE);
        let degree = here.degree;
        let smooth = move |i: usize, j: usize, l: usize| {
            // The direction into a patch. Where the next line is the border once
            // more, the patch leaves towards the line after that.
            let into = |f: &Fringe, border: &Row| {
                (1..=degree).find_map(|k| clear(border.to(&f.row(k), noise), noise, tiny))
            };
            let (a, b) = (self.fringe(along_v, i, l, true), self.fringe(along_v, j, l, false));
            let (c, d) = (a.row(0), b.row(0));
            let tangent = |r: &Row| clear(r.along(noise), noise, tiny);
            let (Some(l), Some(r), Some(t)) = (into(&a, &c), into(&b, &d), tangent(&c)) else {
                return false;
            };
            let other = if j == i + 1 { None } else { tangent(&d) };
            agree(&cross(&l, &t), &cross(other.as_ref().unwrap_or(&t), &r), SMOOTH)
        };
        let bent = move |&(i, j): &(usize, usize)| !(0..other.spans()).all(|l| smooth(i, j, l));
        here.kinks().filter(bent).map(|(i, _)| here.breaks[i + 1])
    }

    /// Whether the two ends of a direction are the same curve, smoothly joined
    /// or not, and more than a point.
    pub fn ends_touch(&self, along_v: bool) -> bool {
        let (nu, nv) = self.counts();
        let points = self.control_points();
        let tol = 1e-9 * self.bounds().diagonal() + 8.0 * f64::EPSILON * reach(&self.bounds());
        let (n, last, stride) =
            if along_v { (nu, (nv - 1) * nu, 1) } else { (nv, nu - 1, nu) };
        let ratio = points[last][3] / points[0][3];
        let start = project(&points[0]);
        (0..n).all(|k| {
            let (a, b) = (&points[k * stride], &points[k * stride + last]);
            project(a).dist(project(b)) <= tol && (b[3] / a[3] / ratio - 1.0).abs() <= 1e-9
        }) && (1..n).any(|k| project(&points[k * stride]).dist(start) > tol)
    }

    /// Whether the two ends of a direction are the same curve and the surface
    /// passes smoothly from one to the other.
    pub(super) fn ends_meet(&self, along_v: bool) -> bool {
        if !self.ends_touch(along_v) {
            return false;
        }
        let (here, other) = if along_v { (&self.v, &self.u) } else { (&self.u, &self.v) };
        let (noise, tiny) = self.grain(1e-9);
        // The seam may end in a pole, but it must have a direction somewhere.
        let mut seen = false;
        for l in 0..other.spans() {
            let side = |k: usize, end: bool| {
                let lines = self.fringe(along_v, k, l, end);
                clear(lines.row(0).to(&lines.row(1), noise), noise, tiny)
            };
            match (side(here.spans() - 1, true), side(0, false)) {
                (Some(mut a), Some(b)) => {
                    a.iter_mut().for_each(|x| x.v = -x.v);
                    if !agree(&a, &b, CLOSED) {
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
