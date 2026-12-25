//! Knot vectors, and the operations that change them.
//!
//! All of them are written for [`Lines`], a set of rows of control points that
//! share one knot vector. A curve is one row. A surface is one row per control
//! point of the other direction.
//!
//! They use the polar form of a spline: `f(a, b, c)` is the symmetric function,
//! linear in each argument, with `f(t, t, t)` equal to the curve at `t`. The
//! control point `i` is `f` of the knots `i + 1` to `i + degree`.

use super::basis::Place;
use super::{Hom, MAX_DEGREE, NurbsError, project};
use crate::math::unwrap_near;

const CAP: usize = MAX_DEGREE + 1;

pub(super) const START: Place = Place { from_start: 0.0, from_end: 1.0 };
pub(super) const END: Place = Place { from_start: 1.0, from_end: 0.0 };

/// `(1 - t) a + t b`, exact at `t` = 0 and 1.
#[inline(always)]
pub(super) fn mix(a: &Hom, b: &Hom, t: f64) -> Hom {
    blend(a, b, t.into())
}

/// The point at a place between two others.
#[inline(always)]
pub(super) fn blend(a: &Hom, b: &Hom, at: Place) -> Hom {
    let (t, s) = (at.from_start, at.from_end);
    [
        a[0] * s + b[0] * t,
        a[1] * s + b[1] * t,
        a[2] * s + b[2] * t,
        a[3] * s + b[3] * t,
    ]
}

/// Parameters closer together than this cannot be told apart reliably.
fn resolution(knots: &[f64]) -> f64 {
    let end = |k: Option<&f64>| k.map_or(0.0, |k| k.abs());
    8.0 * f64::EPSILON * end(knots.first()).max(end(knots.last()))
}

/// A knot of the domain `from` after the domain was mapped linearly onto `to`.
/// The ends are exact.
fn moved(x: f64, from: (f64, f64), to: (f64, f64)) -> f64 {
    if from == to {
        x
    } else if x == from.0 {
        to.0
    } else if x == from.1 {
        to.1
    } else {
        let k = (to.1 - to.0) / (from.1 - from.0);
        (to.0 + (x - from.0) * k).clamp(to.0, to.1)
    }
}

/// Swaps rows and columns of a net with `n` points per row.
pub(super) fn transposed(pts: &[Hom], n: usize) -> Vec<Hom> {
    let m = pts.len() / n;
    let mut out = Vec::with_capacity(pts.len());
    for i in 0..n {
        out.extend((0..m).map(|j| pts[j * n + i]));
    }
    out
}

/// Rows of `n` control points that share a clamped knot vector.
#[derive(Clone, Debug)]
pub(super) struct Lines {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub n: usize,
    pub pts: Vec<Hom>,
}

impl Lines {
    /// Checks the knots, merges knots that differ only by rounding, and clamps
    /// both ends.
    pub fn new(
        degree: usize,
        mut knots: Vec<f64>,
        n: usize,
        pts: Vec<Hom>,
    ) -> Result<Self, NurbsError> {
        if degree == 0 || degree > MAX_DEGREE {
            return Err(NurbsError::Degree(degree));
        }
        if n <= degree || pts.is_empty() || !pts.len().is_multiple_of(n) {
            return Err(NurbsError::PointCount {
                needed: degree + 1,
                got: n.min(pts.len()),
            });
        }
        if knots.len() != n + degree + 1 {
            return Err(NurbsError::KnotCount {
                needed: n + degree + 1,
                got: knots.len(),
            });
        }
        if knots.iter().any(|k| !k.is_finite()) || knots.windows(2).any(|w| w[1] < w[0]) {
            return Err(NurbsError::Knots);
        }
        let tiny = resolution(&knots);
        let mut run = 1;
        for i in 1..knots.len() {
            let gap = knots[i] - knots[i - 1];
            if gap == 0.0 || (gap <= tiny && run < degree) {
                knots[i] = knots[i - 1];
                run += 1;
            } else {
                run = 1;
            }
        }
        let (a, b) = (knots[degree], knots[n]);
        if !(b - a > tiny && (b - a).is_finite()) {
            return Err(NurbsError::EmptyDomain);
        }
        // Parameters are rounded to about 2^-53 of their size. A move across fewer
        // than 2^9 such steps cannot be told from a jump.
        const FEW: f64 = 1.0 / (1u64 << 44) as f64;
        // At an end such a piece has no length. It is cut off, as it is when the
        // knots are equal, but only if nothing goes with it: the control points
        // that are dropped have to be at the new end.
        let (near_a, near_b) = (a + FEW * (b - a), b - FEW * (b - a));
        for k in &mut knots[degree + 1..n] {
            if *k <= near_a {
                *k = a;
            } else if *k >= near_b {
                *k = b;
            }
        }
        let count = |at: f64| {
            let first = knots.partition_point(|&k| k < at);
            (first, knots.partition_point(|&k| k <= at) - first)
        };
        let ((i, c), (j, d)) = (count(a), count(b));
        // Between `degree + 1` equal knots a shape goes from the control point
        // before them to the next one. More of them drop those in between.
        let (more_a, more_b) = (c.saturating_sub(degree + 1), d.saturating_sub(degree + 1));
        for row in pts.chunks_exact(n) {
            let far = |k: usize, end: usize| {
                let (p, q) = (project(&row[k]), project(&row[end]));
                p.dist(q) > 16.0 * f64::EPSILON * p.abs().max(q.abs()).max_elem()
            };
            if (i..i + more_a).any(|k| far(k, i + more_a)) {
                return Err(NurbsError::Discontinuous { knot: a });
            }
            if (j..j + more_b).any(|k| far(k, j - 1)) {
                return Err(NurbsError::Discontinuous { knot: b });
            }
        }
        // Between `degree + 1` knots the shape goes from one control point to the
        // next, however close together they are.
        let jump = FEW * a.abs().max(b.abs());
        if let Some(w) = knots
            .windows(degree + 1)
            .find(|w| w[degree] - w[0] <= jump && w[degree] > a && w[0] < b)
        {
            return Err(NurbsError::Discontinuous { knot: w[0] });
        }
        let mut lines = Lines {
            degree,
            knots,
            n,
            pts,
        };
        lines.start_at(a);
        lines.end_at(b);
        Ok(lines)
    }

    pub fn domain(&self) -> (f64, f64) {
        (self.knots[self.degree], self.knots[self.n])
    }

    /// Replaces every row by what `f` makes of it. `f` appends to its second
    /// argument.
    fn map_rows(&mut self, mut f: impl FnMut(&[Hom], &mut Vec<Hom>)) {
        let mut out = Vec::with_capacity(self.pts.len() + 8 * self.pts.len() / self.n);
        for row in self.pts.chunks_exact(self.n) {
            f(row, &mut out);
        }
        let rows = self.pts.len() / self.n;
        self.n = out.len() / rows;
        self.pts = out;
    }

    /// Cuts off everything before `a`, which must lie in the domain and before
    /// its end, and clamps the start.
    fn start_at(&mut self, a: f64) {
        let (p, u) = (self.degree, std::mem::take(&mut self.knots));
        let k = u.partition_point(|&x| x <= a) - 1;
        if k == p && u[0] == a {
            self.knots = u;
            return;
        }
        self.map_rows(|row, out| {
            let mut d = [[0.0; 4]; CAP];
            d[..=p].copy_from_slice(&row[k - p..=k]);
            let first = out.len();
            out.resize(first + p, [0.0; 4]);
            for r in 1..=p {
                for j in (r..=p).rev() {
                    let i = k - p + j;
                    d[j] = blend(&d[j - 1], &d[j], Place::between(a, u[i], u[i + p - r + 1]));
                }
                out[first + p - r] = d[p];
            }
            out.extend_from_slice(&row[k..]);
        });
        self.knots = vec![a; p + 1];
        self.knots.extend_from_slice(&u[k + 1..]);
    }

    /// Moves the ends of the domain outwards by the given lengths. The first
    /// and the last piece go on as the polynomials they are.
    pub fn extend(&mut self, before: f64, after: f64) {
        for by in [before, after] {
            if by > 0.0 {
                let (p, u) = (self.degree, std::mem::take(&mut self.knots));
                let a = u[p] - by;
                self.map_rows(|row, out| {
                    let mut d = [[0.0; 4]; CAP];
                    d[..=p].copy_from_slice(&row[..=p]);
                    let first = out.len();
                    out.resize(first + p, [0.0; 4]);
                    for r in 1..=p {
                        for i in (r..=p).rev() {
                            let at = Place::between(a, u[i], u[i + p - r + 1]);
                            d[i] = blend(&d[i - 1], &d[i], at);
                        }
                        out[first + p - r] = d[p];
                    }
                    out.extend_from_slice(&row[p..]);
                });
                self.knots = vec![a; p + 1];
                self.knots.extend_from_slice(&u[p + 1..]);
            }
            self.mirror();
        }
    }

    /// Cuts off everything after `b` and clamps the end.
    fn end_at(&mut self, b: f64) {
        self.mirror();
        self.start_at(-b);
        self.mirror();
    }

    /// Runs the rows backwards, with the sign of the parameter changed.
    fn mirror(&mut self) {
        self.knots.reverse();
        self.knots.iter_mut().for_each(|k| *k = -*k);
        self.pts.chunks_exact_mut(self.n).for_each(|r| r.reverse());
    }

    /// Runs the rows backwards over the same domain.
    pub fn reverse(&mut self) {
        let (a, b) = self.domain();
        self.mirror();
        self.set_domain(a, b);
    }

    /// Maps the domain linearly onto `[a, b]`.
    pub fn set_domain(&mut self, a: f64, b: f64) {
        let from = self.domain();
        self.knots.iter_mut().for_each(|x| *x = moved(*x, from, (a, b)));
    }

    /// The knot that `t` stands for when it differs from one only by rounding.
    fn snap(&self, t: f64) -> f64 {
        let i = self
            .knots
            .partition_point(|&k| k < t)
            .min(self.knots.len() - 1);
        let near = |i: usize| (self.knots[i] - t).abs();
        let i = if i > 0 && near(i - 1) < near(i) {
            i - 1
        } else {
            i
        };
        if near(i) <= 2.0 * resolution(&self.knots) {
            self.knots[i]
        } else {
            t
        }
    }

    /// Keeps the part between `a` and `b`. When `closed`, the part may run
    /// over the seam.
    pub fn trim(&mut self, a: f64, b: f64, closed: bool) -> Result<(), NurbsError> {
        let (t0, t1) = self.domain();
        let tiny = 2.0 * resolution(&self.knots);
        if !(a.is_finite() && b.is_finite()) {
            return Err(NurbsError::Parameter);
        }
        if b - a <= tiny {
            return Err(NurbsError::EmptyDomain);
        }
        let (mut from, mut to) = (a, b);
        if closed {
            let period = t1 - t0;
            if b - a > period + tiny {
                return Err(NurbsError::Parameter);
            }
            let shift = ((a - t0 + tiny) / period).floor() * period;
            (from, to) = (a - shift, b - shift);
            if to > t1 + tiny {
                let mut tail = self.clone();
                let (from, to) = (self.snap(from), self.snap(to - period));
                if from < t1 {
                    self.start_at(from);
                    tail.end_at(to);
                    self.append(tail);
                } else {
                    *self = tail;
                    self.end_at(to);
                }
                self.set_domain(a, b);
                return Ok(());
            }
        }
        if from < t0 - tiny || to > t1 + tiny {
            return Err(NurbsError::Parameter);
        }
        let (from, to) = (self.snap(from.max(t0)), self.snap(to.min(t1)));
        if from >= to {
            return Err(NurbsError::EmptyDomain);
        }
        self.start_at(from);
        self.end_at(to);
        self.set_domain(a, b);
        Ok(())
    }

    /// Joins `next` on behind. Its rows must start where these rows end.
    fn append(&mut self, next: Lines) {
        let (_, t1) = self.domain();
        let (n0, _) = next.domain();
        self.knots.pop();
        self.knots
            .extend(next.knots[self.degree + 1..].iter().map(|k| k - n0 + t1));
        // Weights at a seam agree up to one common factor.
        let k = self.pts[self.n - 1][3] / next.pts[0][3];
        let mut rest = next.pts.chunks_exact(next.n);
        self.map_rows(|row, out| {
            out.extend_from_slice(row);
            let more = rest.next().map_or(&[][..], |r| &r[1..]);
            out.extend(more.iter().map(|c| c.map(|v| v * k)));
        });
    }

    /// Inserts the knot `t` once more, unless it is already repeated `degree`
    /// times. Returns false in that case.
    pub fn insert(&mut self, t: f64) -> bool {
        let p = self.degree;
        let t = self.snap(t);
        let (a, b) = self.domain();
        let repeated = self.knots.iter().filter(|&&k| k == t).count();
        if !(t > a && t < b) || repeated >= p {
            return false;
        }
        let u = std::mem::take(&mut self.knots);
        let k = u.partition_point(|&x| x <= t) - 1;
        self.map_rows(|row, out| {
            out.extend_from_slice(&row[..=k - p]);
            for i in k - p + 1..=k - repeated {
                out.push(blend(&row[i - 1], &row[i], Place::between(t, u[i], u[i + p])));
            }
            out.extend_from_slice(&row[k - repeated..]);
        });
        self.knots = u;
        self.knots.insert(k + 1, t);
        true
    }

    /// Brings the rows to other knots, which must hold the present ones, without
    /// changing the shape.
    fn refine(&mut self, knots: &[f64]) {
        if self.knots.len() == knots.len() {
            return;
        }
        let (p, u) = (self.degree, std::mem::take(&mut self.knots));
        self.map_rows(|row, out| {
            let windows = knots[1..].windows(p).take(knots.len() - p - 1);
            out.extend(windows.map(|w| polar(p, &u, row, w)));
        });
        self.knots = knots.to_vec();
    }

    /// Raises the degree by one without changing the shape.
    pub fn elevate(&mut self) -> Result<(), NurbsError> {
        let (p, u) = (self.degree, std::mem::take(&mut self.knots));
        if p == MAX_DEGREE {
            self.knots = u;
            return Err(NurbsError::Degree(p + 1));
        }
        let mut raised = Vec::with_capacity(2 * u.len());
        for (i, &k) in u.iter().enumerate() {
            raised.push(k);
            if i + 1 == u.len() || u[i + 1] != k {
                raised.push(k);
            }
        }
        let n = raised.len() - p - 2;
        self.map_rows(|row, out| {
            for j in 0..n {
                // The new polar form is the mean of the old one over all ways
                // to leave out one argument.
                let window = &raised[j + 1..j + p + 2];
                let mut sum = [0.0; 4];
                let mut i = 0;
                while i <= p {
                    let same = window[i..].iter().take_while(|&&k| k == window[i]).count();
                    let mut args = [0.0; CAP];
                    args[..i].copy_from_slice(&window[..i]);
                    args[i..p].copy_from_slice(&window[i + 1..]);
                    let f = polar(p, &u, row, &args[..p]);
                    let share = same as f64 / (p + 1) as f64;
                    for l in 0..4 {
                        sum[l] += f[l] * share;
                    }
                    i += same;
                }
                out.push(sum);
            }
        });
        self.degree = p + 1;
        self.knots = raised;
        Ok(())
    }

    /// Splits the rows into Bezier pieces. Returns the parameters where they
    /// meet and `degree + 1` control points per piece, row by row.
    pub fn beziers(&self) -> (Vec<f64>, Vec<Hom>) {
        // Small arrays for the common degrees are much cheaper to set up.
        if self.degree <= 3 {
            self.beziers_in::<4>()
        } else {
            self.beziers_in::<CAP>()
        }
    }

    fn beziers_in<const C: usize>(&self) -> (Vec<f64>, Vec<Hom>) {
        let (p, u) = (self.degree, &self.knots);
        let spans: Vec<usize> = (p..self.n).filter(|&k| u[k] < u[k + 1]).collect();
        let mut breaks: Vec<f64> = spans.iter().map(|&k| u[k]).collect();
        breaks.push(u[self.n]);
        // The mixing ratios are the same for every row.
        let mut ratios = Vec::with_capacity(spans.len() * p * p);
        for &k in &spans {
            let (a, b) = (u[k], u[k + 1]);
            for r in 1..=p {
                for i in (k - p + r..=k).rev() {
                    ratios.push(Place::between(a, u[i], u[i + p - r + 1]));
                }
            }
            for s in 1..p {
                for i in (s + 1..=p).rev() {
                    ratios.push(Place::between(b, a, u[k + i - s + 1]));
                }
            }
        }
        let mut out = Vec::with_capacity(self.pts.len() / self.n * spans.len() * (p + 1));
        for row in self.pts.chunks_exact(self.n) {
            let mut ratio = ratios.iter();
            for (n, &k) in spans.iter().enumerate() {
                let (mut d, mut q) = ([[0.0; 4]; C], [[0.0; 4]; C]);
                d[..=p].copy_from_slice(&row[k - p..=k]);
                q[p] = d[p];
                // Clamp the start at a: q[i] = f(a.., b, u[k+2], .., u[k+i]).
                for r in 1..=p {
                    for j in (r..=p).rev() {
                        d[j] = blend(&d[j - 1], &d[j], ratio.next().copied().unwrap_or(START));
                    }
                    q[p - r] = d[p];
                }
                // Then replace the later knots by b, one at a time.
                for s in 1..p {
                    for i in (s + 1..=p).rev() {
                        q[i] = blend(&q[i - 1], &q[i], ratio.next().copied().unwrap_or(START));
                    }
                }
                if n > 0 {
                    // Neighbours share the same bits at the joint.
                    let last = out.len() - 1;
                    out[last] = q[0];
                }
                out.extend_from_slice(&q[..=p]);
            }
        }
        (breaks, out)
    }

    /// The rows at the parameter `t`, one point per row.
    pub fn at(&self, t: f64) -> Vec<Hom> {
        let args = [t; CAP];
        self.pts
            .chunks_exact(self.n)
            .map(|row| polar(self.degree, &self.knots, row, &args[..self.degree]))
            .collect()
    }
}

/// The polar form of a row at `args`, which must be sorted. They must be knots
/// in a row of some refinement of `u`, or all the same.
fn polar(p: usize, u: &[f64], row: &[Hom], args: &[f64]) -> Hom {
    let (lo, hi) = (args[0], args[p - 1]);
    // Every span between the arguments gives the same answer. The longest one
    // gives it with the least rounding error.
    let first = u.partition_point(|&k| k <= lo).clamp(p + 1, row.len()) - 1;
    let mut k = first;
    for i in first..row.len() {
        if u[i] >= hi {
            break;
        }
        if u[i + 1] - u[i] > u[k + 1] - u[k] {
            k = i;
        }
    }
    let mut d = [[0.0; 4]; CAP];
    d[..=p].copy_from_slice(&row[k - p..=k]);
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = k - p + j;
            d[j] = blend(&d[j - 1], &d[j], Place::between(args[r - 1], u[i], u[i + p - r + 1]));
        }
    }
    d[p]
}

/// Brings curves to the same degree, domain and knots. The domain is that of
/// the first.
pub(super) fn unify(lines: &mut [Lines]) -> Result<(), NurbsError> {
    let Some(first) = lines.first() else {
        return Ok(());
    };
    let (a, b) = first.domain();
    let degree = lines.iter().map(|l| l.degree).max().unwrap_or(1);
    for l in lines.iter_mut() {
        while l.degree < degree {
            l.elevate()?;
        }
        l.set_domain(a, b);
    }
    // Inner knots of different curves that agree to this are taken as the same.
    // Not an inner knot and an end, however close they are: the end would have so
    // many knots that the first control point is dropped.
    let tiny = 1e-12 * (b - a) + resolution(&[a, b]);
    let inner = |l: &Lines| degree + 1..l.knots.len() - degree - 1;
    let mut all: Vec<f64> = Vec::new();
    for l in lines.iter() {
        let own = &l.knots[inner(l)];
        // Over the new domain a knot can round to an end.
        if let Some(&knot) = own.iter().find(|&&k| k <= a || k >= b) {
            return Err(NurbsError::Discontinuous { knot });
        }
        all.extend(own);
    }
    all.sort_unstable_by(f64::total_cmp);
    all.dedup_by(|x, y| *x - *y <= tiny);
    let mut counts = vec![0usize; all.len()];
    for l in lines.iter_mut() {
        let (range, mut i, mut run) = (inner(l), 0, 0);
        for k in &mut l.knots[range] {
            while i + 1 < all.len() && all[i + 1] - *k < *k - all[i] {
                (i, run) = (i + 1, 0);
            }
            (*k, run) = (all[i], run + 1);
            counts[i] = counts[i].max(run);
        }
    }
    if let Some(i) = counts.iter().position(|&c| c > degree) {
        return Err(NurbsError::Discontinuous { knot: all[i] });
    }
    let mut knots = vec![a; degree + 1];
    all.iter().zip(&counts).for_each(|(&k, &c)| knots.extend(std::iter::repeat_n(k, c)));
    knots.extend(std::iter::repeat_n(b, degree + 1));
    lines.iter_mut().for_each(|l| l.refine(&knots));
    Ok(())
}

/// One parameter direction prepared for evaluation.
#[derive(Clone, Debug)]
pub(super) struct Axis {
    pub degree: usize,
    pub knots: Vec<f64>,
    /// Ends of the Bezier pieces.
    pub breaks: Vec<f64>,
    /// One over the length of each piece.
    inv: Vec<f64>,
    /// The domain is also cut into equal cells, a few per piece. For each cell,
    /// a piece that starts before it, from where the search goes forward.
    first: Vec<u32>,
    /// Cells per unit of parameter.
    density: f64,
    pub closed: bool,
}

impl Axis {
    pub fn new(degree: usize, knots: Vec<f64>, breaks: Vec<f64>) -> Self {
        let inv: Vec<f64> = breaks.windows(2).map(|w| 1.0 / (w[1] - w[0])).collect();
        let cells = (4 * inv.len()).min(1 << 16);
        let density = cells as f64 / (breaks[inv.len()] - breaks[0]);
        let mut axis = Axis {
            degree,
            knots,
            breaks,
            inv,
            first: vec![0; cells],
            density,
            closed: false,
        };
        let mut k = 0;
        for c in 0..cells {
            // A joint in an earlier cell lies before every parameter of this
            // one, whatever the rounding, because `cell` never decreases.
            while k + 1 < axis.inv.len() && axis.cell(axis.breaks[k + 1]) < c {
                k += 1;
            }
            axis.first[c] = k as u32;
        }
        axis
    }
    /// The same pieces over another domain. `None` when some are so short that
    /// their ends would become the same number.
    pub fn over(&self, to: (f64, f64)) -> Option<Self> {
        let map = |x: &[f64]| x.iter().map(|&x| moved(x, self.domain(), to)).collect::<Vec<_>>();
        let (knots, breaks) = (map(&self.knots), map(&self.breaks));
        let apart = breaks.windows(2).all(|w| w[0] < w[1]);
        apart.then(|| Axis { closed: self.closed, ..Axis::new(self.degree, knots, breaks) })
    }
    #[inline(always)]
    fn cell(&self, t: f64) -> usize {
        (((t - self.breaks[0]) * self.density) as usize).min(self.first.len() - 1)
    }
    #[inline]
    pub fn spans(&self) -> usize {
        self.inv.len()
    }
    #[inline]
    pub fn domain(&self) -> (f64, f64) {
        (self.breaks[0], self.breaks[self.inv.len()])
    }
    #[inline]
    pub fn length(&self) -> f64 {
        let (a, b) = self.domain();
        b - a
    }
    /// The period of a closed direction, or zero.
    pub fn period(&self) -> f64 {
        if self.closed { self.length() } else { 0.0 }
    }
    /// Moves `t` into the domain: by whole periods when closed, to the nearest
    /// end when open.
    #[inline]
    pub fn confine(&self, t: f64) -> f64 {
        let (a, b) = self.domain();
        if t >= a && t <= b {
            t
        } else if self.closed && t.is_finite() {
            unwrap_near(t, 0.5 * (a + b), b - a).clamp(a, b)
        } else {
            t.clamp(a, b)
        }
    }
    /// The piece that holds `t`, the place in it, and the derivative of its
    /// distance from the start. A joint belongs to the piece after it.
    ///
    /// For a rational shape both distances are measured. They then add up to one
    /// only up to rounding, which cancels in the point. For a polynomial one the
    /// distance from the end is what is left of one.
    #[inline(always)]
    pub fn place(&self, t: f64, rational: bool) -> (usize, Place, f64) {
        if rational { self.locate::<true>(t) } else { self.locate::<false>(t) }
    }
    #[inline(always)]
    pub fn locate<const RATIONAL: bool>(&self, t: f64) -> (usize, Place, f64) {
        let (a, b) = self.domain();
        let t = if t >= a && t <= b { t } else { self.confine(t) };
        let last = self.inv.len() - 1;
        if t >= b {
            return (last, END, self.inv[last]);
        }
        let mut k = self.first[self.cell(t)] as usize;
        // One step without a branch covers evenly spaced joints.
        k += (t >= self.breaks[k + 1]) as usize;
        if t >= self.breaks[k + 1] {
            k += self.breaks[k + 1..].partition_point(|&x| x <= t);
        }
        let inv = self.inv[k];
        let from_start = (t - self.breaks[k]) * inv;
        let mut at = Place::from(from_start);
        // The start itself has to give the first control point.
        if RATIONAL && from_start > 0.0 {
            at.from_end = (self.breaks[k + 1] - t) * inv;
        }
        (k, at, inv)
    }
    /// The length of the piece that holds `t`. How fast a point on the shape moves
    /// changes within a piece, so this is the measure for a small step. The whole
    /// domain is none, because next to very uneven knots a billionth of it can be
    /// longer than a piece.
    pub fn wide(&self, t: f64) -> f64 {
        1.0 / self.locate::<false>(t).2
    }

    /// The part of piece `k` inside `[a, b]`.
    pub fn overlap(&self, k: usize, a: f64, b: f64) -> Option<(Place, Place)> {
        let (s, e) = (self.breaks[k], self.breaks[k + 1]);
        if a > e || b < s {
            return None;
        }
        let x0 = if a <= s { START } else { Place::between(a.min(e), s, e) };
        let x1 = if b >= e { END } else { Place::between(b.max(a).max(s), s, e) };
        Some((x0, x1))
    }
}
