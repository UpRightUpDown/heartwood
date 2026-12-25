//! Intersections that can be written as two roots over a sweep parameter.
//!
//! A ruling of a cylinder or cone meets a quadric in the roots of a quadratic,
//! and a circle of latitude of a torus meets a plane or sphere in two angles.
//! In both cases the sign of one function of the sweep parameter says where the
//! roots exist, so its zeros give the exact topology of the intersection:
//! loops, crossings and all.

use super::proof::follows;
use crate::geom::Surface;
use crate::geom::curve::trig_turning_params;
use crate::geom::section::{noise, touch_zone};
use crate::math::poly::{Params, Zero, find_root, zeros};
use crate::math::{Aabb, Point, Vec3, acos, sin_cos, sq, wrap_angle};
use smallvec::{SmallVec, smallvec};
use std::cell::OnceCell;
use std::f64::consts::{PI, TAU};

/// A family of curves swept over an angle, each meeting the other surface in
/// at most two points.
pub trait Sweep {
    /// Positive where two roots exist, zero where they merge, measured as a
    /// distance between the swept curve and the other surface.
    fn reach(&self, u: f64) -> f64;
    /// Value whose turning points include those of `reach`: a trigonometric
    /// polynomial in `u` of the given degree.
    ///
    /// Where a cone takes part they include them only nearly, because `poly` is then
    /// `reach` times a factor that changes with `u`. This does no harm. Where `reach` is
    /// of the size of the tolerance, its value at the turning point of `poly` differs from
    /// that at its own by about the square of that size. The factor is zero only where a
    /// root runs off to infinity, which `poles` tells, and at an apex on the other
    /// surface, which has a [sweep of its own](super::apex).
    fn poly(&self, u: f64) -> f64;
    fn degree(&self) -> usize;
    /// The root on side `s` (0 is where both merge), if it exists.
    fn root(&self, u: f64, s: i8) -> Option<Point>;
    /// Parameters where a root runs off to infinity.
    fn poles(&self) -> Params {
        Params::new()
    }
    /// Parameters at which a root may enter or leave a zone that holds the
    /// region of interest. A sweep without any is followed everywhere.
    fn marks(&self) -> Params {
        Params::new()
    }
    /// Whether a root is in that zone.
    fn near(&self, _: Point) -> bool {
        true
    }
    /// The swept surface and the other one.
    fn sides(&self) -> (&Surface, &Surface);
}

/// The turn from one node to the next, and the square of its cosine.
const TURN: f64 = 0.3;
const TURN_COS2: f64 = 0.912_667_807_454_839_2;

/// Whether two directions stand at more than [`TURN`].
fn turns(a: Vec3, b: Vec3) -> bool {
    let c = a.dot(b);
    c <= 0.0 || c * c < TURN_COS2 * a.norm2() * b.norm2()
}

pub struct Traced {
    pub points: Vec<Point>,
    pub closed: bool,
    /// The directions at points that are to stay as they are. Empty when all are
    /// to be moved onto both surfaces.
    pub fixed: Vec<Option<Vec3>>,
}

impl Traced {
    pub fn new(points: Vec<Point>, closed: bool) -> Traced {
        Traced { points, closed, fixed: Vec::new() }
    }
}

#[derive(Default)]
pub struct Branches {
    pub curves: Vec<Traced>,
    /// Points where branches cross each other.
    pub crossings: SmallVec<[Point; 2]>,
    /// Some may be missing.
    pub lost: bool,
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
        && p.dist(q) < 0.1 * size
        && (p - before).angle(after - q) < 2.0 * TURN
        && crossings.iter().all(|c| c.dist(p) > 1e-6 * (1.0 + p.abs().max_elem()))
}

/// Between two stretches with roots there can be one where the swept curve misses the
/// other surface by less than the tolerance. When it is short, the branches cross in it.
/// When it is long, both would run along one line there, so each stretch gets an end of
/// its own.
fn part_long_gaps(sw: &impl Sweep, tol: f64, start: f64, turning: &Params, zs: &mut Vec<Zero>) {
    let (a, b) = sw.sides();
    let mut i = 0;
    while i < zs.len() {
        let z = zs[i];
        i += 1;
        if z.before <= 0 || z.after <= 0 || sw.reach(z.t) >= 0.0 {
            continue;
        }
        let there = || turning.iter().copied().chain([start, start + TAU]).filter(|&t| sw.reach(t) > tol);
        let before = there().filter(|&t| t < z.t).fold(f64::NEG_INFINITY, f64::max);
        let after = there().filter(|&t| t > z.t).fold(f64::INFINITY, f64::min);
        if !before.is_finite() || !after.is_finite() {
            continue;
        }
        let end = |t: f64| find_root(|u| sw.reach(u), t, sw.reach(t), z.t, sw.reach(z.t));
        let (from, to) = (end(before), end(after));
        // A gap that runs off to infinity on the way to one of its ends is long as well.
        let long = match (sw.root(from, 0), sw.root(z.t, 0), sw.root(to, 0)) {
            (Some(p), Some(m), Some(q)) => p.dist(m).max(q.dist(m)) > 16.0 * touch_zone(a, b, m, tol),
            (None, _, None) => false,
            _ => true,
        };
        if long {
            zs.splice(i - 1..i, [Zero { t: from, before: 1, after: -1 }, Zero { t: to, before: -1, after: 1 }]);
            i += 1;
        }
    }
}

fn stretches(sw: &impl Sweep, region: &Aabb, tol: f64) -> Branches {
    let mut out = Branches::default();
    // Start where there are no roots, if there is such a place.
    let n = 4 * sw.degree() + 3;
    let tries = (0..n).map(|i| TAU * (i as f64 + 0.137) / n as f64).map(|u| (sw.reach(u), u));
    let mut start = tries.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1;
    let turns = |start: f64| {
        let mut out = Params::new();
        trig_turning_params(|u| sw.poly(u), sw.degree(), start, start + TAU, 0.0, &mut out);
        out
    };
    let mut turning = turns(start);
    // Where the first place is within tolerance, a stretch that is so as well would be
    // cut in two there. It is better to start at the farthest place.
    if sw.reach(start).abs() <= tol
        && let Some(&u) = turning.iter().max_by(|a, b| sw.reach(**a).abs().total_cmp(&sw.reach(**b).abs()))
        && sw.reach(u).abs() > tol
    {
        start = u;
        turning = turns(start);
    }
    let zs = zeros(|u| sw.reach(u), start, start + TAU, &turning, tol);
    if zs == crate::math::poly::Zeros::Everywhere {
        // The surfaces touch along a closed curve. Unless a root runs off to
        // infinity somewhere: then the swept curve itself is in both there.
        out.lost = !sw.poles().is_empty();
        return out;
    }
    let mut zs: Vec<_> = zs.points().iter().filter(|z| z.t > start && z.t < start + TAU).copied().collect();
    part_long_gaps(sw, tol, start, &turning, &mut zs);
    // Touches from the empty side are contacts without crossing; drop them.
    // A ruling can also lie within tolerance of the other surface while that
    // passes through at a clear angle. Branches cross only where the surfaces
    // touch, or a gap of the tolerance would make them.
    let (a, b) = sw.sides();
    let touches = |z: &Zero| {
        sw.root(z.t, 0).is_none_or(|p| {
            let sine = a.normal(p).cross(b.normal(p)).norm();
            sine < 0.01 || sq(sine) < 32.0 * tol * a.max_curvature(p).max(b.max_curvature(p))
        })
    };
    let wanted = |z: &&Zero| (z.before > 0) != (z.after > 0) || z.before > 0 && touches(z);
    let ends: Vec<_> = zs.iter().filter(wanted).copied().collect();
    let crossings = ends.iter().filter(|z| !z.crosses());
    out.crossings.extend(crossings.filter_map(|z| sw.root(z.t, 0)));
    let mut tr = Tracer { sw, region, still: SmallVec::new(), marks: OnceCell::new(), out };
    tr.still.extend(tr.out.crossings.iter().map(|&p| (p, touch_zone(a, b, p, tol))));

    if ends.is_empty() {
        if sw.reach(start) > 0.0 {
            tr.whole_turn(start);
        }
        return tr.out;
    }
    let k = ends.len();
    for i in 0..k {
        let (a, b) = (ends[i], ends[(i + 1) % k]);
        if a.after <= 0 {
            continue;
        }
        let (ua, mut ub) = (a.t, b.t);
        if i + 1 == k {
            ub += TAU;
        }
        tr.stretch(ua, ub, !a.crosses(), !b.crosses());
    }
    tr.out
}

/// The way of a curve through the sweep: which angle and which root belong to
/// its own parameter.
#[derive(Clone, Copy)]
enum Route {
    /// One root, with the angle as the parameter.
    Turn { s: i8 },
    /// One root between two angles, over 0 to π. The cosine makes a square root
    /// at an end smooth. `merge` says at which ends the roots merge.
    Side { a: f64, b: f64, s: i8, merge: [bool; 2] },
    /// Out along one root and back along the other, over a whole turn.
    Loop { a: f64, b: f64 },
    /// Along one root from a crossing to where the roots join, and back along
    /// the other one, over -1 to 1.
    Bow { crossing: f64, join: f64 },
}

impl Route {
    fn at(&self, t: f64) -> (f64, i8) {
        let sign = |x: f64| if x > 0.0 { 1 } else { -1 };
        match *self {
            Route::Turn { s } => (t, s),
            Route::Side { a, b, s, merge } => {
                let u = 0.5 * (a + b) - 0.5 * (b - a) * sin_cos(t).1;
                (u, if (t <= 0.0 && merge[0]) || (t >= PI && merge[1]) { 0 } else { s })
            }
            Route::Loop { a, b } => {
                let (sn, cs) = sin_cos(t);
                let s = if t <= 0.0 || t == PI || t >= TAU { 0 } else { sign(sn) };
                (0.5 * (a + b) - 0.5 * (b - a) * cs, s)
            }
            Route::Bow { crossing, join } => {
                let s = if t == 0.0 || t.abs() == 1.0 { 0 } else { sign(t) };
                (crossing + (join - crossing) * (1.0 - t * t), s)
            }
        }
    }
    /// The parameters, one or two, that belong to an angle.
    fn back(&self, u: f64) -> SmallVec<[f64; 2]> {
        let turn = |a: f64, b: f64| acos((a + b - 2.0 * u) / (b - a));
        match *self {
            Route::Turn { .. } => smallvec![u],
            Route::Side { a, b, .. } => smallvec![turn(a, b)],
            Route::Loop { a, b } => smallvec![turn(a, b), TAU - turn(a, b)],
            Route::Bow { crossing, join } => {
                let x = ((u - join) / (crossing - join)).max(0.0).sqrt();
                smallvec![x, -x]
            }
        }
    }
}

struct Tracer<'a, S> {
    sw: &'a S,
    region: &'a Aabb,
    /// The crossings, and how far around each the surfaces are hard to tell
    /// apart.
    still: SmallVec<[(Point, f64); 2]>,
    /// The marks of the sweep, found when they are needed first.
    marks: OnceCell<Params>,
    out: Branches,
}

impl<S: Sweep> Tracer<'_, S> {
    /// Both roots all the way round.
    fn whole_turn(&mut self, start: f64) {
        let mut stops = self.poles(start);
        for s in [-1i8, 1] {
            let Some(&first) = stops.first() else {
                self.sample(Route::Turn { s }, start, start + TAU, true, start);
                continue;
            };
            stops.push(first + TAU);
            for w in stops.windows(2) {
                let route = Route::Side { a: w[0], b: w[1], s, merge: [false; 2] };
                self.sample(route, 0.0, PI, false, w[0]);
            }
            stops.pop();
        }
    }

    /// Where a root runs off to infinity, in the turn from `from` on.
    fn poles(&self, from: f64) -> SmallVec<[f64; 6]> {
        let mut out: SmallVec<[f64; 6]> =
            self.sw.poles().iter().map(|&p| wrap_angle(p, from)).collect();
        out.sort_unstable_by(f64::total_cmp);
        out
    }

    /// The angles between two neighbouring zeros of the reach, where there are
    /// two roots. `cross` says which ends are crossings of branches.
    fn stretch(&mut self, a: f64, b: f64, cross_a: bool, cross_b: bool) {
        let mut stops = self.poles(a);
        stops.retain(|p| *p > a + 1e-12 && *p < b - 1e-12);
        if stops.is_empty() && !cross_a && !cross_b {
            return self.sample(Route::Loop { a, b }, 0.0, TAU, true, a);
        }
        if stops.is_empty() && cross_a != cross_b {
            let (crossing, join) = if cross_a { (a, b) } else { (b, a) };
            return self.sample(Route::Bow { crossing, join }, -1.0, 1.0, false, a);
        }
        stops.insert(0, a);
        stops.push(b);
        for s in [-1i8, 1] {
            for w in stops.windows(2) {
                let merge = [w[0] == a, w[1] == b];
                self.sample(Route::Side { a: w[0], b: w[1], s, merge }, 0.0, PI, false, a);
            }
        }
    }

    /// Samples a curve whose parameter runs from `t0` to `t1`. Its angles are in
    /// the turn from `from` on.
    fn sample(&mut self, route: Route, t0: f64, t1: f64, closed: bool, from: f64) {
        let (sw, marks) = (self.sw, &self.marks);
        let at = |t: f64| {
            let (u, s) = route.at(t);
            sw.root(u, s)
        };
        let marks = || {
            let all = marks.get_or_init(|| sw.marks()).iter();
            all.flat_map(|&u| route.back(wrap_angle(u, from))).collect()
        };
        let near = |p| sw.near(p);
        let path = Path { at: &at, marks: &marks, near: &near, sides: sw.sides(), loose: None };
        sample(&path, [t0, t1], closed, self.region, &self.still, &mut self.out.curves);
    }
}

/// A curve that two surfaces have in common, by a parameter of its own.
pub struct Path<'a> {
    pub at: &'a dyn Fn(f64) -> Option<Point>,
    /// The parameters at which it enters or leaves some zone that holds the
    /// region, and whether a point is in that zone.
    pub marks: &'a dyn Fn() -> Params,
    pub near: &'a dyn Fn(Point) -> bool,
    pub sides: (&'a Surface, &'a Surface),
    /// For a path that is only about right.
    pub loose: Option<Loose<'a>>,
}

/// The points of a path that is only about right are used as they are where the
/// surfaces hardly tell the branches apart.
#[derive(Clone, Copy)]
pub struct Loose<'a> {
    /// The direction by the parameter.
    pub way: &'a dyn Fn(f64) -> Vec3,
    /// How far the points are off the surfaces, at most.
    pub gap: f64,
    /// How far a cubic between two of them may be.
    pub most: f64,
}

/// A place on a curve that two surfaces have in common, with what tells how fast
/// the curve can turn there.
#[derive(Clone, Copy)]
pub struct Place {
    pub p: Point,
    /// Direction of the curve either way, or zero where nothing tells it.
    pub d: Vec3,
    /// The sine of the angle between the surfaces.
    pub sine: f64,
    /// The curvatures of both surfaces together.
    pub bend: f64,
    /// Whether the place and the direction are better than any that the normals
    /// of the surfaces lead to.
    pub fixed: bool,
}

impl Place {
    /// `x` is the product of the two normals, which runs along the curve.
    pub fn new(p: Point, x: Vec3, bend: f64) -> Place {
        let sine = x.norm();
        Place { p, d: if sine > 1e-6 { x / sine } else { Vec3::ZERO }, sine, bend, fixed: false }
    }
    /// Whether the surfaces bend so little on the way to another place that they
    /// stand at a clear angle all along, and the curve cannot turn sharply.
    fn steady(&self, o: &Place) -> bool {
        self.sine.min(o.sine) > 1e-3
            && self.bend.max(o.bend) * self.p.dist(o.p) <= 0.5 * (self.sine + o.sine)
    }
    /// Whether the curve between this place and `o` may do something that the
    /// cubic between them does not show. It may be a smooth bend to both sides, which
    /// starts and ends along the chord, so the two have to be close as well. A chart
    /// takes its turning points from the cubic.
    pub fn hides(&self, o: &Place, sides: (&Surface, &Surface)) -> bool {
        const CLOSE: f64 = 3e-3;
        let e = (o.p - self.p).unit();
        let way = |d: Vec3| if d == Vec3::ZERO { e } else { d * 1f64.copysign(d.dot(e)) };
        // Along a chord in place of a direction the cubic says nothing about this.
        let known = self.d != Vec3::ZERO && o.d != Vec3::ZERO;
        let near = |off: f64| !known || off <= CLOSE * self.p.dist(o.p);
        !self.steady(o) && !follows(sides, (self.p, way(self.d)), (o.p, way(o.d))).is_some_and(near)
    }
    /// Where the cubic from here to `o` is at a fraction of the way.
    pub fn cubic(&self, o: &Place, s: f64) -> Point {
        let e = o.p - self.p;
        let l = e.norm();
        let dir = |d: Vec3| if d == Vec3::ZERO { e } else { d * l.copysign(d.dot(e)) };
        let w = 1.0 - s;
        self.p + e * (s * s * (1.0 + 2.0 * w)) + (dir(self.d) * w - dir(o.d) * s) * (s * w)
    }
}

#[derive(Clone, Copy)]
struct Stop {
    t: f64,
    at: Option<Place>,
    /// The curve is outside the zone from here to the next sample.
    away: bool,
    /// It is known to hide nothing on the way there.
    plain: bool,
}

impl Stop {
    fn p(&self) -> Option<Point> {
        self.at.map(|x| x.p)
    }
}

impl Path<'_> {
    fn stop(&self, t: f64) -> Stop {
        let (a, b) = self.sides;
        let at = (self.at)(t).filter(|p| p.is_finite()).map(|p| {
            let (k, l) = (a.max_curvature(p), b.max_curvature(p));
            let mut x = Place::new(p, a.normal(p).cross(b.normal(p)), k + l);
            if let Some(Loose { way, gap, .. }) = self.loose {
                x.d = way(t);
                // A gap between the surfaces moves the curve by the gap over the
                // sine, which has to be little compared with the way to another
                // branch. An apex has no normal at all.
                let tip = |s: &Surface| s.apex().is_some_and(|x| x == p);
                let least = (32.0 * gap * k.max(l)).sqrt();
                x.fixed = x.sine < least || tip(a) || tip(b);
            }
            x
        });
        Stop { t, at, away: false, plain: false }
    }

    /// Whether the curve does something between two samples that they do not
    /// show. Unless that is out of the question, two places in between tell.
    fn hides(&self, a: &Stop, b: &Stop) -> bool {
        let (Some(p), Some(q)) = (a.at, b.at) else { return false };
        let at = |k: f64| self.stop(a.t + k * (b.t - a.t)).at;
        if let (true, Some(l)) = (p.fixed || q.fixed, self.loose) {
            // The cubic is the curve here, so it has to be as good as the points.
            let least = (2.0 * l.gap + 1e-10).min(l.most);
            return [0.3, 0.65].into_iter().any(|k| {
                let x = p.cubic(&q, k);
                let off = self.sides.0.dist(x).abs().max(self.sides.1.dist(x).abs());
                off > least || at(k).is_none_or(|m| m.p.dist(x) > 0.02 * p.p.dist(q.p))
            });
        }
        p.hides(&q, self.sides)
    }
}

/// Turns a curve into nodes no more than about 17 degrees of turning apart,
/// keeping only the parts that can touch the region. Next to a crossing, listed
/// in `still` with a radius, it stops short of telling the branches apart.
pub fn sample(
    path: &Path,
    [a, b]: [f64; 2],
    closed: bool,
    region: &Aabb,
    still: &[(Point, f64)],
    out: &mut Vec<Traced>,
) {
    const START: usize = 12;
    let mut pts: Vec<Stop> = Vec::with_capacity(64);
    for i in 0..=START {
        let t = a + (b - a) * i as f64 / START as f64;
        // Unequal steps avoid sampling symmetric curves at matching places.
        let t = if i == 0 || i == START { t } else { t + (b - a) * 0.01 * ((i * 7 % 5) as f64 - 2.0) / 5.0 };
        pts.push(path.stop(if i == START { b } else { t }));
    }
    if closed {
        pts[START] = Stop { t: b, ..pts[0] };
    }
    // Samples far from the region say nothing about the way between them, nor does one
    // that is very far. The equation tells where the curve comes near.
    let wide = sq(4.0 * region.diagonal());
    let far = |w: &[Stop]| match (w[0].p(), w[1].p()) {
        (Some(p), Some(q)) => {
            let (d, e) = (region.dist2(p), region.dist2(q));
            d.min(e) > p.dist2(q) || d.max(e) > wide
        }
        _ => true,
    };
    if pts.windows(2).any(far) {
        // A mark at an end tells nothing new.
        let least = 1e-9 * (b - a);
        let inside = |t: &f64| *t > a + least && *t < b - least;
        let mut ts: Params = (path.marks)().into_iter().filter(inside).collect();
        ts.sort_unstable_by(f64::total_cmp);
        ts.insert(0, a);
        ts.push(b);
        for w in ts.windows(2).filter(|w| w[0] < w[1]) {
            let mid = path.stop(0.5 * (w[0] + w[1]));
            let away = !mid.p().is_some_and(path.near);
            pts.push(mid);
            if w[1] < b {
                pts.push(path.stop(w[1]));
            }
            for p in pts.iter_mut().filter(|p| p.t >= w[0] && p.t < w[1]) {
                p.away = away;
            }
        }
        pts.sort_by(|x, y| x.t.total_cmp(&y.t));
        pts.dedup_by(|next, kept| next.t == kept.t);
    }
    let in_still = |p: Point, q: Point| {
        still.iter().any(|&(x, r)| p.dist2(x) < r * r && q.dist2(x) < r * r)
    };
    // Closer together than this, two points only show how far rounding moves them.
    let most = (1e-2 * region.diagonal()).max(1e-7);
    let same = |x: &Place, y: &Place| {
        let d = x.p.dist(y.p);
        d <= most && (d <= 1e-7 || d <= noise(x.p, x.sine).max(noise(y.p, y.sine)))
    };
    let mut next: Vec<Stop> = Vec::with_capacity(64);
    for _ in 0..40 {
        next.clear();
        let n = pts.len();
        // The point beside a segment, or its own end where the next one is of no
        // interest.
        let beside = |i: usize, away: bool, own: Point| if away { Some(own) } else { pts[i].p() };
        for i in 0..n - 1 {
            let (x, y) = (&pts[i], &pts[i + 1]);
            let mut plain = x.plain;
            if x.away || (y.t - x.t).abs() < 1e-13 * (1.0 + x.t.abs()) {
                next.push(*x);
                continue;
            }
            let split = match (&x.at, &y.at) {
                (None, None) => false,
                (Some(p), None) | (None, Some(p)) => region.dist2(p.p) == 0.0 || (y.t - x.t).abs() > 1e-9,
                (Some(a), Some(b)) => {
                    let (p, q) = (a.p, b.p);
                    // Angle to the neighbouring chords.
                    let bends = |r: Option<Point>, x: Point, y: Point| {
                        r.is_none_or(|r| turns(x - r, y - x) && x.dist(r) > 1e-9)
                    };
                    let before = match i {
                        0 if closed => beside(n - 2, pts[n - 2].away, p),
                        0 => Some(p),
                        _ => beside(i - 1, pts[i - 1].away, p),
                    };
                    let after = match i + 2 {
                        k if k < n => beside(k, y.away, q),
                        _ if closed => beside(1, pts[0].away, q),
                        _ => Some(q),
                    };
                    let turned = bends(before, p, q) || bends(after, q, p);
                    if !turned && plain || same(a, b) || in_still(p, q) {
                        false
                    } else if turned || path.hides(x, y) {
                        true
                    } else {
                        plain = true;
                        false
                    }
                }
            };
            next.push(Stop { plain, ..*x });
            if split {
                next.push(path.stop(0.5 * (x.t + y.t)));
            }
        }
        next.push(pts[n - 1]);
        let grew = next.len() > n;
        std::mem::swap(&mut pts, &mut next);
        if !grew || pts.len() > 4000 {
            break;
        }
    }
    // Collect runs of segments that can reach the region.
    let n = pts.len();
    let keep: Vec<bool> = pts
        .windows(2)
        .map(|w| match (w[0].p(), w[1].p()) {
            (Some(p), Some(q)) => {
                !w[0].away && Aabb::from_points([p, q]).grow(0.2 * p.dist(q)).overlaps(region)
            }
            _ => false,
        })
        .collect();
    let place = |i: usize| pts[i].at.as_ref().unwrap();
    if closed && keep.iter().all(|&k| k) {
        let c = line((0..n).map(place), true);
        // A loop can be so small that it is a point.
        if c.points.len() > 3 {
            out.push(c);
        }
        return;
    }
    let m = n - 1;
    let first = if closed { (0..m).find(|&i| !keep[i]).unwrap_or(0) } else { 0 };
    let mut run: Vec<&Place> = Vec::with_capacity(n);
    for j in 0..m {
        let i = (first + j) % m;
        if keep[i] {
            if run.is_empty() {
                run.push(place(i));
            }
            run.push(place(i + 1));
        } else if run.len() >= 2 {
            out.push(line(run.drain(..), false));
        }
    }
    if run.len() >= 2 {
        out.push(line(run.into_iter(), false));
    }
    out.retain(|c| c.points.len() >= 2);
}

/// A curve through some places, without any that are next to equal.
fn line<'a>(all: impl ExactSizeIterator<Item = &'a Place>, closed: bool) -> Traced {
    let n = all.len();
    let mut v: Vec<&Place> = Vec::with_capacity(n);
    for (i, p) in all.enumerate() {
        match v.last() {
            Some(q) if q.p.dist(p.p) < 1e-9 => {
                if i + 1 == n && v.len() > 1 {
                    v.pop();
                    v.push(p);
                }
            }
            _ => v.push(p),
        }
    }
    let mut out = Traced::new(v.iter().map(|p| p.p).collect(), closed);
    if v.iter().any(|p| p.fixed) {
        out.fixed = v.iter().map(|p| p.fixed.then_some(p.d)).collect();
    }
    out
}
