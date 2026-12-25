//! Intersections that can be written as two roots over a sweep parameter.
//!
//! A ruling of a cylinder or cone meets a quadric in the roots of a quadratic,
//! and a circle of latitude of a torus meets a plane or sphere in two angles.
//! In both cases the sign of one function of the sweep parameter says where the
//! roots exist, so its zeros give the exact topology of the intersection:
//! loops, crossings and all.

use crate::geom::curve::trig_turning_params;
use crate::math::poly::{Params, zeros};
use crate::math::{Aabb, Point, sin_cos};
use smallvec::SmallVec;
use std::f64::consts::{PI, TAU};

/// A family of curves swept over an angle, each meeting the other surface in
/// at most two points.
pub trait Sweep {
    /// Positive where two roots exist, zero where they merge, measured as a
    /// distance between the swept curve and the other surface.
    fn reach(&self, u: f64) -> f64;
    /// Value whose turning points include those of `reach`: a trigonometric
    /// polynomial in `u` of the given degree.
    fn poly(&self, u: f64) -> f64;
    fn degree(&self) -> usize;
    /// The root on side `s` (0 is where both merge), if it exists.
    fn root(&self, u: f64, s: i8) -> Option<Point>;
    /// Parameters where a root runs off to infinity.
    fn poles(&self) -> Params;
}

/// The turn from one node to the next.
const TURN: f64 = 0.3;

pub struct Traced {
    pub points: Vec<Point>,
    pub closed: bool,
}

pub struct Branches {
    pub curves: Vec<Traced>,
    /// Points where branches cross each other.
    pub crossings: SmallVec<[Point; 2]>,
}

pub fn trace(sw: &impl Sweep, region: &Aabb, tol: f64) -> Branches {
    let mut out = stretches(sw, region, tol);
    join(&mut out);
    out
}

/// Joins stretches that continue each other. They are cut wherever one of the
/// two roots runs off to infinity, but the other one goes on there, and so does
/// the branch where both roots merge.
fn join(out: &mut Branches) {
    let mut i = 0;
    while i < out.curves.len() {
        let mut j = i + 1;
        while j < out.curves.len() {
            let (a, b) = (&out.curves[i], &out.curves[j]);
            let fits = [(true, false), (true, true), (false, false), (false, true)]
                .into_iter()
                .find(|&(x, y)| goes_on(a, x, b, y, &out.crossings));
            let Some((x, y)) = fits else {
                j += 1;
                continue;
            };
            let mut b = out.curves.remove(j).points;
            let a = &mut out.curves[i].points;
            if !x {
                a.reverse();
            }
            if y {
                b.reverse();
            }
            a.extend(b.drain(1..));
            // The longer curve may fit one that was passed over.
            j = i + 1;
        }
        let c = &out.curves[i];
        if c.points.len() > 3 && goes_on(c, true, c, false, &out.crossings) {
            let c = &mut out.curves[i];
            c.closed = true;
            let first = c.points[0];
            *c.points.last_mut().unwrap() = first;
        }
        i += 1;
    }
}

/// Whether an end of `a` (the last point when `x`) meets an end of `b` (the
/// last point when `y`) without a corner or a crossing there.
fn goes_on(a: &Traced, x: bool, b: &Traced, y: bool, crossings: &[Point]) -> bool {
    let end = |c: &Traced, last: bool| {
        let n = c.points.len();
        if last { (c.points[n - 1], c.points[n - 2]) } else { (c.points[0], c.points[1]) }
    };
    let ((p, before), (q, after)) = (end(a, x), end(b, y));
    let size = p.dist(before).min(q.dist(after));
    !a.closed
        && !b.closed
        && p.dist(q) < 1e-8 * (1.0 + p.abs().max_elem())
        && p.dist(q) < 1e-2 * size
        && (p - before).angle(after - q) < 2.0 * TURN
        && crossings.iter().all(|c| c.dist(p) > 1e-6 * (1.0 + p.abs().max_elem()))
}

fn stretches(sw: &impl Sweep, region: &Aabb, tol: f64) -> Branches {
    let mut out = Branches { curves: Vec::new(), crossings: SmallVec::new() };
    let mut turning = Params::new();
    // Start where there are no roots, if there is such a place.
    let n = 4 * sw.degree() + 3;
    let start = (0..n)
        .map(|i| TAU * (i as f64 + 0.137) / n as f64)
        .min_by(|a, b| sw.reach(*a).total_cmp(&sw.reach(*b)))
        .unwrap();
    trig_turning_params(|u| sw.poly(u), sw.degree(), start, start + TAU, 0.0, &mut turning);
    let zs = zeros(|u| sw.reach(u), start, start + TAU, &turning, tol);
    if zs == crate::math::poly::Zeros::Everywhere {
        return out;
    }
    let zs: Vec<_> =
        zs.points().iter().filter(|z| z.t > start && z.t < start + TAU).copied().collect();
    // Touches from the empty side are contacts without crossing; drop them.
    let marks: Vec<_> = zs.iter().filter(|z| z.before > 0 || z.after > 0).copied().collect();

    if marks.is_empty() {
        if sw.reach(start) > 0.0 {
            for s in [-1i8, 1] {
                split_at_poles(sw, start, start + TAU, s, true, region, &mut out);
            }
        }
        return out;
    }
    let k = marks.len();
    for i in 0..k {
        let (a, b) = (marks[i], marks[(i + 1) % k]);
        if a.after <= 0 {
            continue;
        }
        let (ua, mut ub) = (a.t, b.t);
        if i + 1 == k {
            ub += TAU;
        }
        let (cross_a, cross_b) = (!a.crosses(), !b.crosses());
        if cross_a && let Some(p) = sw.root(a.t, 0) {
            out.crossings.push(p);
        }
        let poles: SmallVec<[f64; 4]> = sw
            .poles()
            .iter()
            .map(|&p| crate::math::wrap_angle(p, ua))
            .filter(|&p| p > ua + 1e-12 && p < ub - 1e-12)
            .collect();
        if cross_a || cross_b || !poles.is_empty() {
            let blur = [(cross_a, ua, 1.0), (cross_b, ub, -1.0)]
                .map(|(x, u, way)| if x { blur(sw, u, way, 0.1 * (ub - ua), tol) } else { 0.0 });
            let sw = &Bridged { sw, ends: [ua, ub], blur };
            half_loops(sw, ua, ub, cross_a, cross_b, &poles, region, &mut out);
        } else {
            // One loop: out along one root and back along the other. The
            // cosine makes the square root at each end smooth.
            let (m, h) = (0.5 * (ua + ub), 0.5 * (ub - ua));
            let f = |th: f64| {
                let (sn, cs) = sin_cos(th);
                let s = if th <= 0.0 || th == PI || th >= TAU {
                    0
                } else if sn > 0.0 {
                    1
                } else {
                    -1
                };
                sw.root(m - h * cs, s)
            };
            sample(&f, 0.0, TAU, true, region, &mut out);
        }
    }
    out
}

/// How far around the crossing at `u` the branches are not to be trusted. Within
/// the tolerance they may just miss each other there. Then they turn away from
/// the crossing next to it, or there is a gap between them.
fn blur(sw: &impl Sweep, u: f64, way: f64, most: f64, tol: f64) -> f64 {
    let miss = sw.reach(u).abs();
    if miss < 1e-3 * tol {
        return 0.0;
    }
    let mut w = 1e-6;
    while w < most && sw.reach(u + way * w) < 100.0 * miss {
        w *= 1.5;
    }
    w.min(most)
}

/// A sweep without the points in what is blurred at its two ends. There is
/// nothing between the crossing and the point where the branch is clear of it.
struct Bridged<'a, S: Sweep> {
    sw: &'a S,
    ends: [f64; 2],
    blur: [f64; 2],
}

impl<S: Sweep> Bridged<'_, S> {
    fn root(&self, u: f64, s: i8) -> Option<Point> {
        for (k, way) in [(0, 1.0), (1, -1.0)] {
            if self.blur[k] == 0.0 {
                continue;
            }
            let x = (u - self.ends[k]) * way;
            if x < 0.5 * self.blur[k] {
                return self.sw.root(self.ends[k], 0);
            } else if x < self.blur[k] {
                return self.sw.root(self.ends[k] + way * self.blur[k], s);
            }
        }
        self.sw.root(u, s)
    }
}

/// A stretch between two marks when at least one end is a crossing of
/// branches, or a root runs off to infinity in between.
fn half_loops(
    sw: &Bridged<impl Sweep>,
    ua: f64,
    ub: f64,
    cross_a: bool,
    cross_b: bool,
    poles: &[f64],
    region: &Aabb,
    out: &mut Branches,
) {
    let h = ub - ua;
    if poles.is_empty() && cross_a != cross_b {
        // One end joins both roots, the other is a crossing: one open curve.
        let f = |x: f64| {
            // x in [-1, 1]; 0 is the end where the roots join.
            let k = 1.0 - x * x;
            let u = if cross_a { ua + h * k } else { ub - h * k };
            let s = if x == 0.0 || x.abs() == 1.0 {
                0
            } else if x > 0.0 {
                1
            } else {
                -1
            };
            sw.root(u, s)
        };
        sample(&f, -1.0, 1.0, false, region, out);
        return;
    }
    let mut stops: SmallVec<[f64; 6]> = SmallVec::new();
    stops.push(ua);
    stops.extend(poles.iter().copied());
    stops.push(ub);
    stops.sort_unstable_by(f64::total_cmp);
    for s in [-1i8, 1] {
        for w in stops.windows(2) {
            let (a, b) = (w[0], w[1]);
            let f = |th: f64| {
                let (_, c) = sin_cos(th);
                let u = 0.5 * (a + b) - 0.5 * (b - a) * c;
                let end = (th <= 0.0 && a == ua) || (th >= PI && b == ub);
                sw.root(u, if end { 0 } else { s })
            };
            sample(&f, 0.0, PI, false, region, out);
        }
    }
}

fn split_at_poles(
    sw: &impl Sweep,
    ua: f64,
    ub: f64,
    s: i8,
    closed: bool,
    region: &Aabb,
    out: &mut Branches,
) {
    let mut poles: SmallVec<[f64; 4]> =
        sw.poles().iter().map(|&p| crate::math::wrap_angle(p, ua)).collect();
    poles.sort_unstable_by(f64::total_cmp);
    if poles.is_empty() {
        sample(&|u| sw.root(u, s), ua, ub, closed, region, out);
        return;
    }
    let n = poles.len();
    for i in 0..n {
        let a = poles[i];
        let b = if i + 1 < n { poles[i + 1] } else { poles[0] + TAU };
        sample(&|u| sw.root(u, s), a, b, false, region, out);
    }
}

/// Turns a parametrised curve into nodes no more than about 17 degrees of
/// turning apart, keeping only the parts that can touch the region.
pub fn sample(
    f: &impl Fn(f64) -> Option<Point>,
    a: f64,
    b: f64,
    closed: bool,
    region: &Aabb,
    out: &mut Branches,
) {
    const START: usize = 12;
    let mut pts: Vec<(f64, Option<Point>)> = Vec::with_capacity(64);
    for i in 0..=START {
        let t = a + (b - a) * i as f64 / START as f64;
        // Unequal steps avoid sampling symmetric curves at matching places.
        let t = if i == 0 || i == START {
            t
        } else {
            t + (b - a) * 0.01 * ((i * 7 % 5) as f64 - 2.0) / 5.0
        };
        let t = if i == START { b } else { t };
        pts.push((t, f(t).filter(|p| p.is_finite())));
    }
    if closed {
        pts[START].1 = pts[0].1;
    }
    let far = |p: Point, l: f64| region.dist2(p) > l * l;
    // A curve that comes from far away is only wanted from about here on.
    let longest = 1e3 * (region.diagonal() + 1.0);
    for _ in 0..40 {
        let mut next = Vec::with_capacity(pts.len() * 2);
        let mut grew = false;
        let n = pts.len();
        for i in 0..n - 1 {
            next.push(pts[i]);
            let (t0, p0) = pts[i];
            let (t1, p1) = pts[i + 1];
            if (t1 - t0).abs() < 1e-13 * (1.0 + t0.abs()) {
                continue;
            }
            let split = match (p0, p1) {
                (None, None) => false,
                (Some(p), None) | (None, Some(p)) => !far(p, 0.0) || (t1 - t0).abs() > 1e-9,
                (Some(p), Some(q)) => {
                    let l = p.dist(q);
                    if far(p, l) && far(q, l) {
                        false
                    } else {
                        // Angle to the neighbouring chords.
                        let bend = |r: Option<Point>, x: Point, y: Point| {
                            r.is_none_or(|r| (x - r).angle(y - x) > TURN && x.dist(r) > 1e-9)
                        };
                        let before = if i > 0 {
                            pts[i - 1].1
                        } else if closed {
                            pts[n - 2].1
                        } else {
                            Some(p)
                        };
                        let after = if i + 2 < n {
                            pts[i + 2].1
                        } else if closed {
                            pts[1].1
                        } else {
                            Some(q)
                        };
                        l > longest
                            || l > 1e-7
                                && (bend(before, p, q)
                                    || bend(after.map(|_| p), q, after.unwrap_or(q)))
                    }
                }
            };
            if split {
                let t = 0.5 * (t0 + t1);
                next.push((t, f(t).filter(|p| p.is_finite())));
                grew = true;
            }
        }
        next.push(pts[n - 1]);
        pts = next;
        if !grew || pts.len() > 4000 {
            break;
        }
    }
    // Collect runs of segments that can reach the region.
    let n = pts.len();
    let keep: Vec<bool> = (0..n - 1)
        .map(|i| match (pts[i].1, pts[i + 1].1) {
            (Some(p), Some(q)) => {
                let l = p.dist(q);
                !(far(p, l) && far(q, l))
                    && Aabb::from_points([p, q]).grow(0.2 * l).overlaps(region)
            }
            _ => false,
        })
        .collect();
    if closed && keep.iter().all(|&k| k) {
        let points = dedup(pts.iter().map(|p| p.1.unwrap()));
        // A loop around a single point is no curve.
        if points.len() > 2 {
            out.curves.push(Traced { points, closed: true });
        }
        return;
    }
    let m = keep.len();
    let first = if closed { (0..m).find(|&i| !keep[i]).unwrap_or(0) } else { 0 };
    let mut run: Vec<Point> = Vec::new();
    for j in 0..m {
        let i = (first + j) % m;
        if keep[i] {
            if run.is_empty() {
                run.push(pts[i].1.unwrap());
            }
            run.push(pts[i + 1].1.unwrap());
        } else if run.len() >= 2 {
            out.curves.push(Traced { points: dedup(run.drain(..)), closed: false });
        }
    }
    if run.len() >= 2 {
        out.curves.push(Traced { points: dedup(run.into_iter()), closed: false });
    }
    out.curves.retain(|c| c.points.len() >= 2);
}

fn dedup(it: impl Iterator<Item = Point>) -> Vec<Point> {
    let mut v: Vec<Point> = Vec::new();
    let all: Vec<Point> = it.collect();
    let last = all.len() - 1;
    for (i, p) in all.into_iter().enumerate() {
        match v.last() {
            Some(q) if q.dist(p) < 1e-9 => {
                if i == last && v.len() > 1 {
                    v.pop();
                    v.push(p);
                }
            }
            _ => v.push(p),
        }
    }
    v
}
