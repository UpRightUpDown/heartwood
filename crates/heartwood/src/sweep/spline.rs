//! Free-form curves in the plane of a profile.
//!
//! A free-form segment is the whole of one smooth curve with `z = 0`. What a
//! profile has to know about it follows from its control points: a piece lies
//! within the hull of its points, and its direction within the fan of the steps
//! between them. Halving a piece makes both bounds tighter, so every question
//! here is decided by bounds and not by samples.

use super::profile::{EXACT, Segment, SegmentId, Shape, dist, perp};
use super::section::Cut;
use crate::TOL;
use crate::geom::nurbs::{Hom, NurbsCurve, NurbsError};
use crate::mass::Rule;
use crate::math::vec::{vec2, vec3};
use crate::math::{Point, Vec2, atan2};
use smallvec::{SmallVec, smallvec};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// Control points `(w x, w y, w)` of one polynomial or rational piece.
pub(super) type Net = SmallVec<[[f64; 3]; 6]>;

/// Directions that differ by less than this are one direction. Faces take a
/// surface for smooth up to about the same angle.
pub(super) const SMOOTH: f64 = 5e-7;

#[inline]
pub(super) fn place(h: &[f64; 3]) -> Vec2 {
    vec2(h[0], h[1]) / h[2]
}

/// The pieces of a curve, in order.
pub(super) fn nets(c: &NurbsCurve) -> impl Iterator<Item = Net> + '_ {
    c.spans().map(|s| s.points.iter().map(|h| [h[0], h[1], h[3]]).collect())
}

/// The point at a fraction of a piece.
fn along(net: &Net, x: f64) -> Vec2 {
    let mut w = net.clone();
    for k in 1..net.len() {
        for i in 0..net.len() - k {
            let (a, b) = (w[i], w[i + 1]);
            w[i] = std::array::from_fn(|l| a[l] * (1.0 - x) + b[l] * x);
        }
    }
    place(&w[0])
}

/// Both halves of a piece.
pub(super) fn halves(net: &Net) -> [Net; 2] {
    let n = net.len();
    let mut right = net.clone();
    let mut left: Net = SmallVec::with_capacity(n);
    for k in 0..n {
        left.push(right[0]);
        for i in 0..n - 1 - k {
            let (a, b) = (right[i], right[i + 1]);
            right[i] = std::array::from_fn(|l| 0.5 * (a[l] + b[l]));
        }
    }
    [left, right]
}

/// The same curve with every point moved by `f`, which must be affine.
pub(super) fn mapped(c: &NurbsCurve, f: impl Fn(Vec2) -> Point) -> NurbsCurve {
    let mut points: Vec<Hom> = Vec::with_capacity(c.control_points().len());
    for h in c.control_points() {
        let p = f(vec2(h[0], h[1]) / h[3]) * h[3];
        points.push([p.x, p.y, p.z, h[3]]);
    }
    NurbsCurve::from_homogeneous(c.degree(), c.knots().to_vec(), points)
        .expect("a moved curve is as good as before")
}

/// The curve of any segment on a cut.
pub(super) fn lifted(s: &Segment, cut: &Cut) -> NurbsCurve {
    if let Shape::Spline(c) = &s.shape {
        return mapped(c, |p| cut.at(p));
    }
    let nets = nets_of(s);
    let p = nets[0].len() - 1;
    let mut points: Vec<Hom> = Vec::with_capacity(p * nets.len() + 1);
    let mut knots = vec![0.0; p + 1];
    for (k, net) in nets.iter().enumerate() {
        for h in &net[usize::from(k > 0)..] {
            let q = cut.at(vec2(h[0], h[1]) / h[2]) * h[2];
            points.push([q.x, q.y, q.z, h[2]]);
        }
        knots.extend(std::iter::repeat_n(k as f64 + 1.0, p));
    }
    knots.push(nets.len() as f64);
    NurbsCurve::from_homogeneous(p, knots, points).expect("conics are curves")
}

/// The same within the plane.
pub(super) fn mapped_flat(c: &NurbsCurve, f: impl Fn(Vec2) -> Vec2) -> NurbsCurve {
    mapped(c, |p| {
        let q = f(p);
        vec3(q.x, q.y, 0.0)
    })
}

pub(super) fn flat(p: Point) -> Vec2 {
    vec2(p.x, p.y)
}

/// The curve with its ends put at `a` and `b`, which are where they are already
/// up to rounding or a tolerance.
pub(super) fn with_ends(c: &NurbsCurve, a: Vec2, b: Vec2) -> NurbsCurve {
    let mut points = c.control_points().to_vec();
    let n = points.len();
    for (i, p) in [(0, a), (n - 1, b)] {
        let w = points[i][3];
        points[i] = [p.x * w, p.y * w, 0.0, w];
    }
    NurbsCurve::from_homogeneous(c.degree(), c.knots().to_vec(), points)
        .expect("only the ends have moved")
}

/// Farthest point of a curve in the direction `d`.
pub(super) fn farthest(c: &NurbsCurve, d: Vec2) -> Vec2 {
    let mut best = (f64::NEG_INFINITY, Vec2::default());
    let mut look = |h: &[f64; 3]| {
        let p = place(h);
        if p.dot(d) > best.0 {
            best = (p.dot(d), p);
        }
        best.0
    };
    let mut todo: SmallVec<[Net; 8]> = nets(c).collect();
    let mut size = 0.0f64;
    for net in &todo {
        look(&net[0]);
        look(&net[net.len() - 1]);
        let far = |p: Vec2| (p.x * d.x).abs() + (p.y * d.y).abs();
        size = net.iter().map(|h| far(place(h))).fold(size, f64::max);
    }
    while let Some(net) = todo.pop() {
        let top = net.iter().map(|h| place(h).dot(d)).fold(f64::NEG_INFINITY, f64::max);
        // Around the top the curve is flat. What rounding adds there must not
        // keep the search going.
        if top <= look(&net[0]) + 64.0 * f64::EPSILON * size {
            continue;
        }
        let [l, r] = halves(&net);
        look(&r[0]);
        todo.push(l);
        todo.push(r);
    }
    best.1
}

/// Where the half line from `p` to the left meets a curve from `a` to `b`: the
/// distance, and whether the curve runs upwards there. The height of `p` itself
/// counts as below, as it does for all segments. Where the line only grazes the
/// curve, the two places come as a pair or not at all.
///
/// Without `exact` only the number of places is right, and that up to pairs.
pub(super) fn cross(
    c: &NurbsCurve,
    [a, b]: [Vec2; 2],
    p: Vec2,
    exact: bool,
    mut emit: impl FnMut(f64, bool),
) {
    let above = |h: &[f64; 3]| h[1] > p.y * h[2];
    // Pieces with the sides on which their ends are. Neighbours must agree on
    // that, whatever rounding does.
    let mut todo: SmallVec<[(Net, bool, bool, u32); 8]> = SmallVec::new();
    let mut from = a.y > p.y;
    for net in nets(c) {
        let to = above(&net[net.len() - 1]);
        todo.push((net, from, to, 0));
        from = to;
    }
    if let Some(last) = todo.last_mut() {
        last.2 = b.y > p.y;
    }
    while let Some((net, from, to, depth)) = todo.pop() {
        let up = net.iter().filter(|h| above(h)).count();
        if from == to && (up == 0 || up == net.len()) || net.iter().all(|h| h[0] >= p.x * h[2]) {
            continue;
        }
        let xs = net.iter().map(|h| place(h).x);
        let (lo, hi) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| (r.0.min(x), r.1.max(x)));
        if hi - lo <= 1e-3 * TOL || depth > 60 || !exact && hi < p.x {
            let x = 0.5 * (lo + hi);
            if from != to && x < p.x {
                emit(p.x - x, to);
            }
            continue;
        }
        let [l, r] = halves(&net);
        let mid = above(&r[0]);
        todo.push((l, from, mid, depth + 1));
        todo.push((r, mid, to, depth + 1));
    }
}

/// Area between the chord and the curve, positive when the curve runs
/// counter-clockwise around it.
pub(super) fn area(c: &NurbsCurve) -> f64 {
    let from = place(&nets(c).next().expect("a curve has a piece")[0]);
    let mut sum = 0.0;
    for mut net in nets(c) {
        for h in &mut net {
            h[0] -= from.x * h[2];
            h[1] -= from.y * h[2];
        }
        sum += swept(&net);
    }
    0.5 * sum
}

/// The integral of `c x c'` over a piece.
fn swept(net: &Net) -> f64 {
    let p = net.len() - 1;
    let plain = net.iter().all(|h| h[2] == net[0][2]);
    let whole = |net: &Net| -> f64 {
        // Exact for polynomials.
        let n = if plain { p } else { p + 10 };
        Rule::with(n.max(4)).unit().map(|(x, w)| w * wedge(net, x)).sum()
    };
    if plain {
        return whole(net);
    }
    // The weights make the integrand a fraction, which the rule only comes
    // close to.
    fn go(net: &Net, all: f64, whole: &impl Fn(&Net) -> f64, depth: u32) -> f64 {
        let two = halves(net);
        let parts = two.each_ref().map(whole);
        let sum = parts[0] + parts[1];
        let size: f64 = net.iter().map(|h| place(h).dot(place(h))).fold(0.0, f64::max);
        if (sum - all).abs() <= 1e-15 * size || depth >= 8 {
            return sum;
        }
        go(&two[0], parts[0], whole, depth + 1) + go(&two[1], parts[1], whole, depth + 1)
    }
    go(net, whole(net), &whole, 0)
}

/// `c x c'` at a fraction of a piece, by the fraction.
fn wedge(net: &Net, x: f64) -> f64 {
    let p = net.len() - 1;
    let mut w: Net = net.clone();
    for k in 0..p.saturating_sub(1) {
        for i in 0..p - k {
            let (a, b) = (w[i], w[i + 1]);
            w[i] = std::array::from_fn(|l| a[l] * (1.0 - x) + b[l] * x);
        }
    }
    // The last two points of the scheme span the tangent.
    let (a, b) = (w[0], w[1]);
    let h: [f64; 3] = std::array::from_fn(|l| a[l] * (1.0 - x) + b[l] * x);
    let d: [f64; 3] = std::array::from_fn(|l| (b[l] - a[l]) * p as f64);
    (h[0] * d[1] - h[1] * d[0]) / (h[2] * h[2])
}

/// How far a point can move per share of the parameter range, at most. The
/// length of the curve is no more than this.
pub(super) fn speed(c: &NurbsCurve) -> f64 {
    let (t0, t1) = c.domain();
    let mut most = 0.0f64;
    for s in c.spans() {
        let (mut lo, mut hi, mut step) = (f64::INFINITY, 0.0f64, 0.0f64);
        for (i, h) in s.points.iter().enumerate() {
            (lo, hi) = (lo.min(h[3]), hi.max(h[3]));
            if i > 0 {
                let g = &s.points[i - 1];
                step = step.max(dist(vec2(h[0], h[1]) / h[3], vec2(g[0], g[1]) / g[3]));
            }
        }
        let k = hi / lo;
        most = most.max(c.degree() as f64 * k * k * step * (t1 - t0) / (s.t1 - s.t0));
    }
    most
}

// ------------------------------------------------------------------ directions

/// Directions between two angles, counter-clockwise from `lo` to `hi`. The
/// angles are not brought into any range.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fan {
    pub lo: f64,
    pub hi: f64,
}

impl Fan {
    pub const ALL: Fan = Fan { lo: -PI, hi: PI };

    pub fn width(&self) -> f64 {
        self.hi - self.lo
    }
    pub fn turned(&self, by: f64) -> Fan {
        Fan { lo: self.lo + by, hi: self.hi + by }
    }
    /// The same directions, with angles as close to those of `o` as can be.
    pub fn near(&self, o: &Fan) -> Fan {
        let off = 0.5 * (o.lo + o.hi - self.lo - self.hi);
        self.turned((off / TAU).round() * TAU)
    }
    /// A fan around both.
    pub fn with(&self, o: &Fan) -> Fan {
        let o = o.near(self);
        Fan { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) }
    }

    /// The fan that holds all directions of a piece: a tangent is a sum of the
    /// steps between the control points, with factors that are not negative.
    pub fn of(net: &Net) -> Fan {
        let far = net.iter().fold(0.0f64, |m, h| {
            let p = place(h);
            m.max(p.x.abs()).max(p.y.abs())
        });
        let noise = 8.0 * f64::EPSILON * far;
        let mut base: Option<(Vec2, f64)> = None;
        let (mut lo, mut hi) = (0.0f64, 0.0f64);
        for w in net.windows(2) {
            let d = place(&w[1]) - place(&w[0]);
            let l = d.norm();
            if l <= 4.0 * noise {
                continue;
            }
            let pad = noise / l;
            let at = match base {
                None => {
                    base = Some((d, atan2(d.y, d.x)));
                    0.0
                }
                Some((b, _)) => atan2(b.cross(d), b.dot(d)),
            };
            (lo, hi) = (lo.min(at - pad), hi.max(at + pad));
        }
        match base {
            Some((_, a)) => Fan { lo: a + lo, hi: a + hi },
            None => Fan::ALL,
        }
    }
}

// -------------------------------------------------------------- standard form

/// A curve that was drawn, as segments: split where it has a corner, and as
/// lines and arcs where it is one. `None` when the curve comes to a stop at one
/// of the ends of a part, so that it has no direction there.
pub(super) fn segments(c: &NurbsCurve, id: SegmentId) -> Option<SmallVec<[Segment; 1]>> {
    let all: Vec<Net> = nets(c).collect();
    let breaks = c.breaks();
    let (t0, t1) = c.domain();
    let mut out: SmallVec<[Segment; 1]> = SmallVec::new();
    let mut from = 0;
    for k in 1..=all.len() {
        let corner = k < all.len() && {
            let (d, e) = (last_step(&all[k - 1])?, first_step(&all[k])?);
            atan2(d.cross(e), d.dot(e)).abs() > SMOOTH
        };
        if k < all.len() && !corner {
            continue;
        }
        let part = &all[from..k];
        first_step(&part[0]).and(last_step(&part[part.len() - 1]))?;
        let shape = if let Some(s) = simple(part, id) {
            s
        } else if (from, k) == (0, all.len()) {
            whole(Arc::new(c.clone()), id)
        } else {
            let (a, b) = (
                if from == 0 { t0 } else { breaks[from] },
                if k == all.len() { t1 } else { breaks[k] },
            );
            // A corner is no place for a closed curve to go on, so the part
            // never runs over the seam.
            whole(Arc::new(c.trimmed(a, b).ok()?), id)
        };
        out.push(shape);
        from = k;
    }
    // Neighbours share the very same corner.
    for k in 1..out.len() {
        let at = out[k - 1].b;
        out[k] = out[k].with_ends(at, out[k].b)?;
    }
    Some(out)
}

/// A segment that is all of a curve.
pub(super) fn whole(c: Arc<NurbsCurve>, id: SegmentId) -> Segment {
    let h = c.control_points();
    let at = |h: &Hom| vec2(h[0], h[1]) / h[3];
    let (a, b) = (at(&h[0]), at(&h[h.len() - 1]));
    Segment { a, b, shape: Shape::Spline(c), id }
}

/// The step from the first control point to the next, unless it is so short
/// next to the piece that the curve starts from a standstill.
fn first_step(net: &Net) -> Option<Vec2> {
    let long: f64 = net.windows(2).map(|w| dist(place(&w[0]), place(&w[1]))).sum();
    let d = place(&net[1]) - place(&net[0]);
    (d.norm() > 1e-7 * long).then_some(d)
}

fn last_step(net: &Net) -> Option<Vec2> {
    let back: Net = net.iter().rev().copied().collect();
    first_step(&back).map(|d| -d)
}

/// The pieces as one line or arc, if they are that to rounding.
fn simple(part: &[Net], id: SegmentId) -> Option<Segment> {
    let (a, b) = (place(&part[0][0]), place(part[part.len() - 1].last()?));
    let steps = || part.iter().flat_map(|n| n.windows(2)).map(|w| place(&w[1]) - place(&w[0]));
    let chord = b - a;
    let l = chord.norm();
    let points = || part.iter().flatten().map(place);
    if l > TOL
        && points().all(|p| (p - a).cross(chord).abs() <= EXACT * l)
        && steps().all(|d| d.dot(chord) >= 0.0)
    {
        return Some(Segment::line(a, b, id));
    }
    // Only fractions of polynomials can run along a circle.
    if part.iter().flatten().all(|h| h[2] == part[0][0][2]) {
        return None;
    }
    // The circle through the start and two points along the way.
    let at = |k: f64| {
        let i = (k * part.len() as f64) as usize;
        along(&part[i], k * part.len() as f64 - i as f64)
    };
    let (d, e) = (at(0.37) - a, at(0.74) - a);
    let cross = d.cross(e);
    if cross.abs() <= EXACT * e.norm() {
        return None;
    }
    let c = a + perp(d * e.dot(e) - e * d.dot(d)) * (0.5 / cross);
    let r = dist(a, c);
    if !part.iter().all(|n| round(n, c, r)) {
        return None;
    }
    // Always turning the same way, and at most once around.
    let mut turn = 0.0;
    let mut last: Option<Vec2> = None;
    let mut way = 0.0f64;
    for d in steps() {
        if let Some(e) = last {
            let t = atan2(e.cross(d), e.dot(d));
            if t * way < 0.0 && t.abs() > SMOOTH {
                return None;
            }
            turn += t;
            way = if turn == 0.0 { way } else { turn.signum() };
        }
        last = Some(d);
    }
    if turn.abs() > TAU + 1e-6 || (l <= TOL) != (turn.abs() > TAU - 1e-6) {
        return None;
    }
    Segment::arc(a, if l <= TOL { a } else { b }, c, turn > 0.0, id)
}

/// Whether a piece lies on a circle to rounding. The square of the distance from
/// the centre, times that of the weight, is a polynomial, and the difference
/// from that of the circle is no larger than its largest coefficient.
fn round(net: &Net, c: Vec2, r: f64) -> bool {
    let p = net.len() - 1;
    let low = net.iter().map(|h| h[2]).fold(f64::INFINITY, f64::min);
    let shifted: Net = net.iter().map(|h| [h[0] - c.x * h[2], h[1] - c.y * h[2], h[2]]).collect();
    let choose = |n: usize, k: usize| (0..k).fold(1.0, |b, i| b * (n - i) as f64 / (i + 1) as f64);
    (0..=2 * p).all(|k| {
        let sum: f64 = (k.saturating_sub(p)..=k.min(p))
            .map(|i| {
                let (g, h) = (&shifted[i], &shifted[k - i]);
                choose(p, i) * choose(p, k - i) * (g[0] * h[0] + g[1] * h[1] - r * r * g[2] * h[2])
            })
            .sum();
        (sum / choose(2 * p, k)).abs() <= 2.0 * r * EXACT * low * low
    })
}

/// The smooth closed curve through the points, of degree three. It runs evenly
/// by the distance between them, and its second derivative does not jump.
pub(super) fn through_closed(points: &[Point]) -> Result<NurbsCurve, NurbsError> {
    let n = points.len();
    if n < 3 {
        return Err(NurbsError::PointCount { needed: 3, got: n });
    }
    let at = |i: usize| points[i % n];
    let h: Vec<f64> = (0..n).map(|i| at(i).dist(at(i + 1))).collect();
    let total: f64 = h.iter().sum();
    if !total.is_finite() {
        return Err(NurbsError::Geometry);
    }
    if h.iter().any(|&h| h <= 1e-13 * total) {
        return Err(NurbsError::Singular);
    }
    let part = |f: fn(&Point) -> f64| ring_slopes(&h, &points.iter().map(f).collect::<Vec<_>>());
    let (x, y, z) = (part(|p| p.x), part(|p| p.y), part(|p| p.z));
    let slope = |i: usize| vec3(x[i], y[i], z[i]);
    let mut pts = vec![points[0]];
    let mut knots = vec![0.0; 4];
    let mut t = 0.0;
    for i in 0..n {
        pts.push(at(i) + slope(i) * (h[i] / 3.0));
        pts.push(at(i + 1) - slope((i + 1) % n) * (h[i] / 3.0));
        t += h[i];
        knots.extend([t; 2]);
    }
    pts.push(points[0]);
    knots.extend([t; 2]);
    NurbsCurve::new(3, knots, pts, None)
}

/// Slopes of the closed cubic spline through `y` with a smooth second derivative.
/// The step from the last value back to the first is the last of `h`.
///
/// The slopes `m` solve
/// `m[i-1] / h[i-1] + 2 m[i] (1 / h[i-1] + 1 / h[i]) + m[i+1] / h[i] = r[i]`, a
/// ring of equations with a strong diagonal. The first unknown is set apart, which
/// leaves a plain chain for the others.
pub(super) fn ring_slopes(h: &[f64], y: &[f64]) -> Vec<f64> {
    let n = h.len();
    let before = |i: usize| (i + n - 1) % n;
    let rise = |i: usize| (y[(i + 1) % n] - y[i]) / (h[i] * h[i]);
    let r = |i: usize| 3.0 * (rise(before(i)) + rise(i));
    let diag = |i: usize| 2.0 / h[before(i)] + 2.0 / h[i];
    // Others as `a[i] + b[i] m[0]`.
    let (mut up, mut a, mut b) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    for i in 1..n {
        let low = 1.0 / h[i - 1];
        let first = i == 1;
        let d = diag(i) - if first { 0.0 } else { low * up[i - 1] };
        up[i] = if i + 1 < n { 1.0 / h[i] / d } else { 0.0 };
        a[i] = (r(i) - if first { 0.0 } else { a[i - 1] * low }) / d;
        let mut own = if first { -low } else { -low * b[i - 1] };
        if i + 1 == n {
            own -= 1.0 / h[i];
        }
        b[i] = own / d;
    }
    for i in (1..n - 1).rev() {
        a[i] -= a[i + 1] * up[i];
        b[i] -= b[i + 1] * up[i];
    }
    let (p, q) = (1.0 / h[n - 1], 1.0 / h[0]);
    let m0 = (r(0) - a[n - 1] * p - a[1] * q) / (diag(0) + b[n - 1] * p + b[1] * q);
    let mut out: Vec<f64> = (0..n).map(|i| a[i] + m0 * b[i]).collect();
    out[0] = m0;
    out
}

/// The control points of a line, an arc of a circle or an arc of an ellipse, in
/// pieces of at most a quarter turn.
pub(super) fn nets_of(s: &Segment) -> SmallVec<[Net; 4]> {
    let conic = |c: Vec2, u: Vec2, v: Vec2, from: f64, sweep: f64| {
        let n = (sweep.abs() / (0.5 * PI) * (1.0 - 1e-12)).ceil().max(1.0) as usize;
        let half = 0.5 * sweep / n as f64;
        let w = crate::math::sin_cos(half).1;
        let at = |k: usize| {
            let (s, x) = crate::math::sin_cos(from + half * k as f64);
            // The middle point lies outside, at a distance that its weight
            // makes up for.
            let w = if k % 2 == 1 { w } else { 1.0 };
            let p = c * w + u * x + v * s;
            [p.x, p.y, w]
        };
        let mut out: SmallVec<[Net; 4]> =
            (0..n).map(|i| smallvec![at(2 * i), at(2 * i + 1), at(2 * i + 2)]).collect();
        let m = out.len();
        out[0][0] = [s.a.x, s.a.y, 1.0];
        out[m - 1][2] = [s.b.x, s.b.y, 1.0];
        out
    };
    match &s.shape {
        Shape::Line => smallvec![smallvec![[s.a.x, s.a.y, 1.0], [s.b.x, s.b.y, 1.0]]],
        Shape::Arc { c, sweep, .. } => conic(*c, s.a - *c, perp(s.a - *c), 0.0, *sweep),
        Shape::Ellipse { c, u, a, b, from, sweep } => {
            conic(*c, *u * *a, perp(*u) * *b, *from, *sweep)
        }
        Shape::Spline(c) => nets(c).collect(),
    }
}
