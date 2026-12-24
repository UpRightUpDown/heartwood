//! Which part of one section of a loft goes to which part of the next.
//!
//! All sections of a wire get as many corners as the one that has most. What a
//! section lacks is made up by splitting its segments where the corners fall by
//! length. Sections are compared by their shapes, seen from the middle of each
//! and brought to one size, so that a small square matches a large one.

use super::profile::{Segment, Shape, dist, perp};
use super::spline;
use crate::math::vec::vec2;
use crate::math::{Vec2, atan2, sin_cos};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Number of steps in which lengths along a curve are measured.
const STEPS: usize = 128;

/// A wire of one section with the directions in which it is looked at.
pub(super) struct Outline {
    pub segs: Vec<Segment>,
    /// Axes of a common view, in the coordinates of the section.
    pub axes: [Vec2; 2],
}

/// The middle of a wire and its size, seen in the common view.
#[derive(Clone, Copy)]
pub(super) struct View {
    axes: [Vec2; 2],
    mid: Vec2,
    size: f64,
}

impl View {
    pub fn at(&self, p: Vec2) -> Vec2 {
        self.dir(p - self.mid) / self.size
    }
    /// The middle in the directions of the common view.
    pub fn middle(&self) -> Vec2 {
        self.dir(self.mid)
    }
    fn dir(&self, d: Vec2) -> Vec2 {
        vec2(d.dot(self.axes[0]), d.dot(self.axes[1]))
    }
}

impl Outline {
    fn corners(&self) -> usize {
        if self.segs[0].is_ring() { 0 } else { self.segs.len() }
    }

    pub fn view(&self) -> View {
        let (mut mid, mut total) = (Vec2::default(), 0.0);
        let steps = || self.segs.iter().flat_map(|s| Ruler::new(s).marks());
        for (p, l) in steps() {
            (mid, total) = (mid + p * l, total + l);
        }
        mid = mid / total;
        let spread: f64 = steps().map(|(p, l)| (p - mid).dot(p - mid) * l).sum();
        View { axes: self.axes, mid, size: (spread / total).sqrt() }
    }
}

/// Makes the sections of one wire match: afterwards segment `k` of each goes to
/// segment `k` of the next.
pub(super) fn match_up(sections: &mut [Outline]) {
    let most = |i: &usize| (sections[*i].corners(), std::cmp::Reverse(*i));
    let from = (0..sections.len()).max_by_key(most).expect("a loft has sections");
    for i in (0..from).rev() {
        let (l, r) = sections.split_at_mut(i + 1);
        follow(&r[0], &mut l[i]);
    }
    for i in from + 1..sections.len() {
        let (l, r) = sections.split_at_mut(i);
        follow(&l[i - 1], &mut r[0]);
    }
}

/// Splits and turns the wire `b` so that it goes with `a`.
fn follow(a: &Outline, b: &mut Outline) {
    let (va, vb) = (a.view(), b.view());
    let n = a.corners();
    if b.corners() == 0 {
        // Marks on the first section, and how far along each is.
        let (marks, shares): (Vec<Vec2>, Vec<f64>) = if n == 0 {
            let ruler = Ruler::new(&a.segs[0]);
            let share = |i: usize| i as f64 / 32.0;
            (0..32).map(|i| (va.at(a.segs[0].point_at(ruler.at(share(i)))), share(i))).unzip()
        } else {
            let shares = shares(&a.segs);
            a.segs.iter().zip(shares).map(|(s, x)| (va.at(s.a), x)).unzip()
        };
        let ring = &b.segs[0];
        let ruler = Ruler::new(ring);
        let from = best_start(&marks, &shares, ring, &ruler, &vb);
        let at = |k: usize| {
            let x = from + shares.get(k).copied().unwrap_or(1.0);
            let whole = x.floor();
            whole + ruler.at(x - whole)
        };
        b.segs = if n == 0 {
            vec![started_at(ring, at(0))]
        } else {
            pieces(ring, &(0..=n).map(at).collect::<Vec<_>>())
        };
        return;
    }
    let p: Vec<Vec2> = a.segs.iter().map(|s| va.at(s.a)).collect();
    let q: Vec<Vec2> = b.segs.iter().map(|s| vb.at(s.a)).collect();
    let places = assign(&p, &q);
    let lengths: Vec<f64> = a.segs.iter().map(|s| Ruler::new(s).total).collect();
    let mut out: Vec<Segment> = Vec::with_capacity(n);
    for (j, s) in b.segs.iter().enumerate() {
        let (from, to) = (places[j], places.get(j + 1).copied().unwrap_or(places[0] + n));
        let total: f64 = (from..to).map(|k| lengths[k % n]).sum();
        let ruler = (to > from + 1).then(|| Ruler::new(s));
        let mut cuts = vec![0.0];
        let mut sum = 0.0;
        for k in from..to - 1 {
            sum += lengths[k % n];
            cuts.push(ruler.as_ref().expect("there is more than one part").at(sum / total));
        }
        cuts.push(1.0);
        out.extend(pieces(s, &cuts));
    }
    // The segment that goes with the first one of the other section comes first.
    out.rotate_right(places[0]);
    b.segs = out;
}

/// The share of the length before each segment.
fn shares(segs: &[Segment]) -> Vec<f64> {
    let lengths: Vec<f64> = segs.iter().map(|s| Ruler::new(s).total).collect();
    let total: f64 = lengths.iter().sum();
    let before = |k: usize| lengths[..k].iter().sum::<f64>() / total;
    (0..segs.len()).map(before).collect()
}

/// For each corner in `q` the corner in `p` that it goes to, in order around the
/// wire, so that the squares of the distances add up to as little as possible.
/// The numbers go up from corner to corner, past the length of `p`.
fn assign(p: &[Vec2], q: &[Vec2]) -> Vec<usize> {
    let (n, m) = (p.len(), q.len());
    let cost = |k: usize, j: usize| {
        let d = p[k % n] - q[j];
        d.dot(d)
    };
    let mut starts: Vec<usize> = (0..n).collect();
    if n > 64 && m < n {
        // Trying them all would take too long.
        starts.sort_by(|&a, &b| cost(a, 0).total_cmp(&cost(b, 0)));
        starts.truncate(16);
        starts.sort_unstable();
    }
    let mut best = (f64::INFINITY, Vec::new());
    for s in starts {
        // Of several that are as good to rounding the first one is taken.
        let limit = best.0 * (1.0 - 1e-9);
        if m == n {
            let sum: f64 = (0..n).map(|j| cost(s + j, j)).sum();
            if sum < limit {
                best = (sum, (s..s + n).collect());
            }
            continue;
        }
        // The least cost with corner `j` at `s + k`, for all before it as well.
        let room = n - m;
        let mut from = vec![vec![0usize; room + 1]; m];
        let mut row = vec![f64::INFINITY; room + 1];
        row[0] = cost(s, 0);
        for j in 1..m {
            let mut least = (f64::INFINITY, 0);
            for k in 0..=room {
                if row[k] < least.0 {
                    least = (row[k], k);
                }
                from[j][k] = least.1;
                row[k] = least.0 + cost(s + j + k, j);
            }
        }
        let (mut k, sum) = (0..=room)
            .map(|k| (k, row[k]))
            .fold((0, f64::INFINITY), |b, x| if x.1 < b.1 { x } else { b });
        if sum < limit {
            let mut places = vec![0; m];
            for j in (0..m).rev() {
                places[j] = s + j + k;
                k = from[j][k];
            }
            best = (sum, places);
        }
    }
    best.1
}

/// The share of the ring at which to begin, so that the points at the `shares`
/// after it come as close to the marks as they can.
fn best_start(marks: &[Vec2], shares: &[f64], ring: &Segment, ruler: &Ruler, v: &View) -> f64 {
    if let Shape::Arc { c, sweep, .. } = ring.shape {
        // The best turn of a circle is known at once.
        let (mut dot, mut cross) = (0.0, 0.0);
        for (m, x) in marks.iter().zip(shares) {
            let (s, k) = sin_cos(sweep * x);
            let d = ring.a - c;
            let e = v.dir(d * k + perp(d) * s);
            let m = *m - v.at(c);
            (dot, cross) = (dot + e.dot(m), cross + e.cross(m));
        }
        let turn = atan2(cross, dot) / sweep;
        // Next to nothing is nothing.
        let turn = if turn.abs() < 1e-12 { 0.0 } else { turn };
        return turn - turn.floor();
    }
    let at = |x: f64| v.at(ring.point_at(ruler.at(x - x.floor())));
    let off = |from: f64| -> f64 {
        marks.iter().zip(shares).map(|(m, x)| dist(*m, at(from + x)).powi(2)).sum()
    };
    let n = 64;
    let step = 1.0 / n as f64;
    let mut best = (0.0, off(0.0));
    for i in 1..n {
        let x = i as f64 * step;
        let d = off(x);
        if d < best.1 * (1.0 - 1e-9) {
            best = (x, d);
        }
    }
    // Closing in on the lowest place. The start as it was drawn stays if it is
    // as good.
    let (mut lo, mut hi) = (best.0 - step, best.0 + step);
    for _ in 0..40 {
        let (a, b) = (lo + 0.382 * (hi - lo), hi - 0.382 * (hi - lo));
        if off(a) < off(b) { hi = b } else { lo = a }
    }
    let x = 0.5 * (lo + hi);
    let x = if off(x) < best.1 * (1.0 - 1e-9) { x } else { best.0 };
    x - x.floor()
}

/// Lengths along a segment.
struct Ruler<'a> {
    s: &'a Segment,
    /// Length up to each step. Empty where the length grows evenly.
    sums: Vec<f64>,
    total: f64,
}

impl Ruler<'_> {
    fn new(s: &Segment) -> Ruler<'_> {
        if s.is_line() || matches!(s.shape, Shape::Arc { .. }) {
            return Ruler { s, sums: Vec::new(), total: s.length() };
        }
        let mut sums = Vec::with_capacity(STEPS + 1);
        let (mut sum, mut last) = (0.0, s.a);
        sums.push(0.0);
        for i in 1..=STEPS {
            let p = s.point_at(i as f64 / STEPS as f64);
            sum += dist(last, p);
            sums.push(sum);
            last = p;
        }
        Ruler { s, sums, total: sum }
    }

    /// The fraction of the parameter range at a share of the length.
    fn at(&self, share: f64) -> f64 {
        if self.sums.is_empty() || share <= 0.0 || share >= 1.0 {
            return share.clamp(0.0, 1.0);
        }
        let want = share * self.total;
        let i = self.sums.partition_point(|&x| x <= want).clamp(1, STEPS);
        let (a, b) = (self.sums[i - 1], self.sums[i]);
        let part = if b > a { (want - a) / (b - a) } else { 0.0 };
        (i as f64 - 1.0 + part) / STEPS as f64
    }

    /// Points along the segment, each with the length that it stands for.
    fn marks(&self) -> impl Iterator<Item = (Vec2, f64)> + use<> {
        let n = if self.s.is_line() { 4 } else { 32 };
        let s = self.s.clone();
        let l = self.total / n as f64;
        (0..n).map(move |i| (s.point_at((i as f64 + 0.5) / n as f64), l))
    }
}

/// The parts of a segment between fractions of its range, which may go past the
/// end of a ring.
fn pieces(s: &Segment, cuts: &[f64]) -> Vec<Segment> {
    if let [0.0, 1.0] = cuts {
        return vec![s.clone()];
    }
    let n = cuts.len() - 1;
    let mut corners: Vec<Vec2> = cuts.iter().map(|&k| s.point_at(k - k.floor())).collect();
    if s.is_ring() {
        corners[n] = corners[0];
    } else {
        (corners[0], corners[n]) = (s.a, s.b);
    }
    (0..n).map(|i| piece(s, (cuts[i], cuts[i + 1]), corners[i], corners[i + 1])).collect()
}

fn piece(s: &Segment, (k0, k1): (f64, f64), a: Vec2, b: Vec2) -> Segment {
    let shape = match &s.shape {
        Shape::Line => Shape::Line,
        &Shape::Arc { c, r, sweep } => Shape::Arc { c, r, sweep: sweep * (k1 - k0) },
        &Shape::Ellipse { c, u, a, b, from, sweep } => {
            Shape::Ellipse { c, u, a, b, from: from + sweep * k0, sweep: sweep * (k1 - k0) }
        }
        Shape::Spline(c) => {
            let (t0, t1) = c.domain();
            let at = |k: f64| t0 + (t1 - t0) * k;
            let part = c.trimmed(at(k0), at(k1)).expect("the range is within the curve");
            Shape::Spline(Arc::new(spline::with_ends(&part, a, b)))
        }
    };
    Segment { a, b, shape, id: s.id }
}

/// A ring that begins at a fraction of its range.
fn started_at(s: &Segment, k: f64) -> Segment {
    let k = k - k.floor();
    if k == 0.0 {
        return s.clone();
    }
    let a = s.point_at(k);
    let mut ring = piece(s, (k, k + 1.0), a, a);
    if let Shape::Arc { sweep, .. } | Shape::Ellipse { sweep, .. } = &mut ring.shape {
        *sweep = TAU.copysign(*sweep);
    }
    ring
}
