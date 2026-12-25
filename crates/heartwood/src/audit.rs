//! An independent check of bodies and of boolean results.
//!
//! The kernel decides inside from outside with rays and face charts. The audit
//! decides it with solid angles, straight from the surfaces and edge curves, so
//! a mistake in one does not hide in the other.
//!
//! The solid angle of a face seen from `p` is the flux through it of the field
//! `r / |r|^3` around `p`. That field is the curl of a vector potential that is
//! smooth except on one half line from `p`, the string. As long as the string
//! misses the face, Stokes' theorem turns the solid angle into an integral
//! along the edges of the face. For every analytic surface there is a direction
//! in which the string misses it, or leaves through one known point.

use crate::TOL;
use crate::bvh::Bvh;
use crate::geom::{Curve, Surface};
use crate::intersect::curve_surface;
use crate::mass::{Integrand, face_mass, integrate_edge, links, rim};
use crate::math::{Aabb, Point, Vec2, Vec3, angle_diff, atan2, vec::vec2, vec::vec3};
use crate::par::map;
use crate::topo::{Body, EdgeGeom, EdgeId, Face, FaceId};
use std::f64::consts::{PI, TAU};
use std::fmt;

/// Splitmix64, a small random number generator with a fixed sequence.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// What an audit found wrong.
#[derive(Clone, Debug, PartialEq)]
pub enum AuditFailure {
    /// The result of a boolean is wrong at this point. The numbers are how
    /// often each body winds around it; `want` is 0 or 1.
    Wrong { p: Point, a: f64, b: f64, result: f64, want: f64 },
    /// A body does not wind a whole number of times around this point, so its
    /// boundary has a gap or a doubled or misplaced face. For a single body,
    /// anything other than 0 and 1 counts.
    Winding { p: Point, winding: f64 },
    /// The outward normal does not add up to zero over the boundary.
    Open(Vec3),
    /// A face covers the outside of its loops instead of the inside.
    InsideOutFace(FaceId, f64),
    /// The shell that starts with this face has a volume of the wrong sign:
    /// negative for an outer shell or positive for a void.
    InsideOutShell(FaceId, f64),
    /// The loops of a face go around its surface without closing it off, like
    /// a tube with only one rim.
    EndlessFace(FaceId),
    /// Two edges of a face cross each other away from their ends.
    CrossedEdges(FaceId, EdgeId, EdgeId),
    /// A body reaches farther from the origin than [`REACH`](crate::REACH).
    TooFar,
}

impl fmt::Display for AuditFailure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use AuditFailure::*;
        let at = |p: &Point| format!("({}, {}, {})", p.x, p.y, p.z);
        match self {
            Wrong { p, a, b, result, want } => write!(
                f,
                "the result winds {result} times around {} and should wind {want} times; \
                 the first body winds {a} times and the second {b} times",
                at(p)
            ),
            Winding { p, winding } => {
                write!(f, "a body winds {winding} times around {}, which should be 0 or 1", at(p))
            }
            Open(v) => {
                write!(f, "the boundary has a gap: its normals add up to {} and not to zero", at(v))
            }
            InsideOutFace(x, area) => {
                write!(
                    f,
                    "face {} covers the outside of its loops: its area comes out as {area}",
                    x.0
                )
            }
            InsideOutShell(x, volume) => write!(
                f,
                "the shell that starts with face {} is inside out: its volume comes out as {volume}",
                x.0
            ),
            EndlessFace(x) => {
                write!(f, "face {} is not closed off: its loops go around it on one side only", x.0)
            }
            CrossedEdges(x, a, b) => {
                write!(f, "edges {} and {} of face {} cross each other", a.0, b.0, x.0)
            }
            TooFar => write!(f, "a body reaches farther than {:e} from the origin", crate::REACH),
        }
    }
}
impl std::error::Error for AuditFailure {}

/// How often the boundary of the body wraps around `p`: 1 inside, 0 outside.
/// Where the boundary has a gap the value is in between, and exactly on a
/// smooth place of it the value is one half.
pub fn winding(body: &Body, p: Point) -> f64 {
    winding_to(body, body.faces().map(|f| f.1), p, 1e-11)
}

/// Whether a winding is the whole number `n`, up to its error. Not a number is
/// not.
fn whole(w: f64, n: f64, leak: f64) -> bool {
    (w - n).abs() <= 1e-3 + leak
}

/// How much of the winding around `p` can get lost through the slits along the
/// loose edges of a body.
fn leak(b: &Body, p: Point) -> f64 {
    if b.loose == 0.0 {
        return 0.0;
    }
    // A strip as wide as twice the gap, seen from its distance.
    let loose = b.edges().map(|(_, e)| &e.geom).filter(|g| g.gap > 0.0);
    loose.map(|g| g.gap / (PI * g.nearest(p).1)).sum()
}

/// Winding is off by less than this when it is only compared with integers.
const COARSE: f64 = 1e-6;

fn winding_to<'a>(b: &Body, faces: impl Iterator<Item = &'a Face>, p: Point, tol: f64) -> f64 {
    faces.map(|f| solid_angle(b, f, p, tol)).sum::<f64>() / (4.0 * PI)
}

/// The vector potential along an edge. The string points along `-a`.
struct Potential<'a> {
    c: &'a Curve,
    p: Point,
    a: Vec3,
}

impl Integrand<1> for Potential<'_> {
    fn at(&mut self, t: f64) -> [f64; 1] {
        let (q, d) = self.c.d1(t);
        let r = q - self.p;
        let (n, k) = (r.norm(), r.dot(self.a));
        // The string passes very close to the edge when the point is close to a
        // wall. The plain sum would lose all its digits there.
        let past = if k < 0.0 { r.cross(self.a).norm2() / (n - k) } else { n + k };
        [r.cross(d).dot(self.a) / (n * past)]
    }
}

/// Solid angle of the fan between the direction `a` and an edge.
fn fan(g: &EdgeGeom, fwd: bool, p: Point, a: Vec3, tol: f64) -> f64 {
    if let Curve::Line { .. } = g.curve {
        // A spherical triangle.
        let (r, s) = (g.start() - p, g.end() - p);
        let (m, n) = (r.norm(), s.norm());
        let den = m * n + r.dot(s) + a.dot(r) * n + a.dot(s) * m;
        let w = 2.0 * atan2(a.dot(r.cross(s)), den);
        return if fwd { w } else { -w };
    }
    let (mut out, mut err) = ([0.0], 0.0);
    // Narrow peaks sit where the edge passes the string, and where it comes closest to
    // the point. Those are about as wide as the point is away.
    let mut peaks: Vec<_> = around_string(g, p, a).into_iter().map(|t| (t, 0.0)).collect();
    let (t, gap) = g.nearest(p);
    peaks.push((t, gap / g.curve.d1(t).1.norm()));
    let mut f = Potential { c: &g.curve, p, a };
    integrate_edge(&mut f, g, fwd, peaks, &[1.0], (tol, f64::INFINITY), &mut out, &mut err);
    out[0]
}

/// Where to cut an edge that passes close to the string from `p` along `-a`: at
/// the closest place, and around it in steps that grow from the size of the gap.
/// Without the steps a very narrow peak falls between the points of the
/// integration. An edge can pass the string far from `p`, and more than once.
fn around_string(g: &EdgeGeom, p: Point, a: Vec3) -> Vec<f64> {
    let step = (g.t1 - g.t0) / SAMPLES as f64;
    let at = |k: usize| g.t0 + step * k as f64;
    let gap = |q: Point| {
        let r = q - p;
        (r - a * r.dot(a).min(0.0)).norm2()
    };
    let points: Vec<Point> = (0..=SAMPLES).map(|k| g.curve.eval(at(k))).collect();
    let gaps: Vec<f64> = points.iter().map(|&q| gap(q)).collect();
    let mut found = Vec::new();
    for k in 0..=SAMPLES {
        let (i, j) = (k.saturating_sub(1), (k + 1).min(SAMPLES));
        let is_low = gaps[k] <= gaps[i] && gaps[k] <= gaps[j];
        // A peak that is wider than the step between samples is no trouble.
        let wide = points[i].dist2(points[j]);
        if !is_low || gaps[k] > wide {
            continue;
        }
        let (mut lo, mut hi) = (at(i), at(j));
        for _ in 0..60 {
            let (m, n) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if gap(g.curve.eval(m)) <= gap(g.curve.eval(n)) { hi = n } else { lo = m }
        }
        let t = 0.5 * (lo + hi);
        found.push(t);
        let (mut h, least) = (step, step * (gap(g.curve.eval(t)) / wide).sqrt());
        while h > least.max(1e-12 * step) {
            found.extend([t - h, t + h]);
            h *= 0.125;
        }
    }
    found
}

/// The fans of all edges of a face, and of the links over its loose corners.
fn fans(b: &Body, f: &Face, p: Point, a: Vec3, tol: f64) -> f64 {
    let mut sum = 0.0;
    for l in &f.loops {
        rim(b, l, &links(b, l)).for_each(|(g, fwd)| sum += fan(g, fwd, p, a, tol));
    }
    sum
}

/// Solid angle of a face seen from `p`, positive when `p` sees its inner side.
fn solid_angle(b: &Body, f: &Face, p: Point, tol: f64) -> f64 {
    let s = &f.surface;
    let (d, n) = s.near(p);
    let fr = s.frame();
    if d == 0.0 && s.is_plane() {
        return 0.0;
    }
    let sense = if f.sense { 1.0 } else { -1.0 };
    if s.free().is_some() {
        // Away from the surface. The string may still go through it farther on,
        // where it bends back.
        let string = open_way(b, f, p, n * if d < 0.0 { -1.0 } else { 1.0 });
        let mut sum = fans(b, f, p, -string, tol);
        let far = 2.0 * b.bbox().union(Aabb::from_points([p])).diagonal();
        let line = Curve::Line { o: p, d: string };
        for z in curve_surface(&line, 0.0, far, s, TOL).points() {
            if z.crosses() && covers(b, f, p + string * z.t) {
                sum += 4.0 * PI * sense * z.after as f64;
            }
        }
        return sum;
    }
    if f.loops.is_empty() {
        // A whole sphere or torus.
        return if d < 0.0 { 4.0 * PI * sense } else { 0.0 };
    }
    // Direction of the string, and where it leaves through the surface.
    let (string, exit) = match s {
        // Straight away from a plane, or from the convex solid that a cylinder,
        // cone or sphere bounds.
        Surface::Plane(_) | Surface::Nurbs(_) => (n * d.signum(), None),
        Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. } if d > 0.0 => {
            (n, None)
        }
        // Out through the wall from just inside it. A string along the wall would
        // pass so close to the edges there that the quadrature misses them.
        // At its ends it could also run into the slit beside a loose edge.
        Surface::Cylinder { r, .. } if d > -1e-4 * r - 3.0 * b.loose => (n, Some(p - n * d)),
        Surface::Cone { .. } if b.loose > 0.0 && d > -3.0 * b.loose => (n, Some(p - n * d)),
        // Along the axis from inside a cylinder, towards the closer end so that
        // it passes few edges. A cone is open towards positive z only.
        Surface::Cylinder { .. } => {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for fin in f.fins() {
                let g = &b.edge(fin.edge).geom;
                for q in [g.start(), g.mid(), g.end()] {
                    let z = (q - p).dot(fr.z);
                    (lo, hi) = (lo.min(z), hi.max(z));
                }
            }
            (if hi < -lo { fr.z } else { -fr.z }, None)
        }
        Surface::Cone { .. } => (fr.z, None),
        Surface::Sphere { r, .. } => {
            let ways = Vec3::splat(1.0);
            let dirs = [fr.x, -fr.x, fr.y, -fr.y, fr.z, -fr.z, ways.unit(), -ways.unit()];
            let hit = |d: Vec3| {
                let q = p - fr.o;
                let k = q.dot(d);
                p + d * ((k * k + r * r - q.norm2()).max(0.0).sqrt() - k)
            };
            let (d, x) = clearest(b, f, dirs.iter().map(|&d| (d, hit(d))));
            (d, Some(x))
        }
        // Up from above the tube, down from below it.
        Surface::Torus { .. } if d > 0.0 => {
            (if (p - fr.o).dot(fr.z) >= 0.0 { fr.z } else { -fr.z }, None)
        }
        Surface::Torus { major, minor, .. } => {
            let w = p - fr.o;
            let z = w.dot(fr.z);
            let e = w.reject(fr.z).unit();
            let x = w.dot(e) - major;
            let up = (minor * minor - x * x).max(0.0).sqrt();
            let out = (minor * minor - z * z).max(0.0).sqrt();
            let ways = [(fr.z, up - z), (-fr.z, up + z), (e, out - x)];
            let (d, x) = clearest(b, f, ways.iter().map(|&(d, t)| (d, p + d * t)));
            (d, Some(x))
        }
    };
    let mut sum = fans(b, f, p, -string, tol);
    if exit.is_some_and(|x| covers(b, f, x)) {
        sum += 4.0 * PI * sense;
    }
    sum
}

const SAMPLES: usize = 24;

/// Points along the edges of a face, with fin number and edge parameter.
fn samples<'a>(b: &'a Body, f: &'a Face) -> impl Iterator<Item = (usize, f64, Point)> + 'a {
    f.fins().enumerate().flat_map(move |(i, fin)| {
        let g = &b.edge(fin.edge).geom;
        (0..=SAMPLES).map(move |k| {
            let t = g.t0 + (g.t1 - g.t0) * k as f64 / SAMPLES as f64;
            (i, t, g.curve.eval(t))
        })
    })
}

/// The direction `first`, or one at an angle to it if the string would pass close
/// to an edge that way. The quadrature misses the peak at such a place.
fn open_way(b: &Body, f: &Face, p: Point, first: Vec3) -> Vec3 {
    let x = first.any_perp();
    let y = first.cross(x);
    let ways = [first, first + x, first - x, first + y, first - y].map(|d| d.unit());
    // Cosine of the angle to the closest edge.
    let mut close = [-1.0f64; 5];
    for (_, _, q) in samples(b, f) {
        let Some(d) = (q - p).try_unit() else { continue };
        for (c, w) in close.iter_mut().zip(&ways) {
            *c = c.max(w.dot(d));
        }
    }
    let best = (0..ways.len()).min_by(|&i, &j| close[i].total_cmp(&close[j])).unwrap();
    if close[0] < 0.9 { first } else { ways[best] }
}

/// The choice whose point is farthest from the edges of the face.
fn clearest(b: &Body, f: &Face, ways: impl Iterator<Item = (Vec3, Point)>) -> (Vec3, Point) {
    let ways: Vec<_> = ways.collect();
    let mut room = vec![f64::INFINITY; ways.len()];
    for (_, _, q) in samples(b, f) {
        for (r, w) in room.iter_mut().zip(&ways) {
            *r = r.min(w.1.dist2(q));
        }
    }
    let best = (0..ways.len()).max_by(|&i, &j| room[i].total_cmp(&room[j])).unwrap();
    ways[best]
}

/// Whether a face on a cylinder, sphere or torus covers a point of its surface.
///
/// The shortest way over the surface from the point to the boundary crosses no
/// other boundary, so the side of the boundary on which it arrives decides.
/// "Shortest" is measured along great circles on a sphere, and in the unrolled
/// parameter plane on a cylinder or torus.
fn covers(b: &Body, f: &Face, x: Point) -> bool {
    if f.loops.is_empty() {
        return true;
    }
    let s = &f.surface;
    let at = s.invert(x);
    // Whether to measure in the parameter plane, in turns of the axis.
    let unrolls = !matches!(s, Surface::Sphere { .. });
    let high = if let Surface::Cylinder { r, .. } = s { 1.0 / r } else { 1.0 };
    let periods = s.periods();
    let way = |a: Vec2, b: Vec2| -> Vec2 {
        let go = |a: f64, b: f64, p: Option<f64>| p.map_or(a - b, |_| angle_diff(a, b));
        vec2(go(a.x, b.x, periods.0), go(a.y, b.y, periods.1) * high)
    };
    let flat = |q: Point| -> Vec2 { way(s.invert(q), at) };
    let gap = |q: Point| if unrolls { flat(q).norm() } else { q.dist(x) };
    let fins: Vec<_> = f.fins().collect();
    // Parameters past the end of a ring go on from its start.
    let put = |i: usize, t: f64| {
        let e = b.edge(fins[i].edge);
        let (t0, t1) = (e.geom.t0, e.geom.t1);
        match e.is_ring() {
            true if t < t0 => t + (t1 - t0),
            true if t > t1 => t - (t1 - t0),
            _ => t.clamp(t0, t1),
        }
    };
    // Close in on the nearest point between the neighbouring samples.
    let nearest = |i: usize, t: f64| {
        let e = b.edge(fins[i].edge);
        let g = &e.geom;
        let h = (g.t1 - g.t0) / SAMPLES as f64;
        let (mut lo, mut hi) = (t - h, t + h);
        if !e.is_ring() {
            (lo, hi) = (lo.max(g.t0), hi.min(g.t1));
        }
        let gap = |t: f64| gap(g.curve.eval(put(i, t)));
        for _ in 0..60 {
            let (m, n) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if gap(m) <= gap(n) { hi = n } else { lo = m }
        }
        put(i, 0.5 * (lo + hi))
    };
    // Unit vector from the edge into the face, in the metric of `gap`, and the
    // way from the edge to the point.
    let side = |i: usize, t: f64| -> (Vec3, Vec3) {
        let g = &b.edge(fins[i].edge).geom;
        let (q, d) = g.curve.d1(t);
        let d = if fins[i].fwd { d } else { -d };
        if !unrolls {
            return (f.normal(q).cross(d).unit(), x - q);
        }
        let h = 1e-6 * (g.t1 - g.t0);
        let (p, r) = (flat(g.curve.eval(put(i, t - h))), flat(g.curve.eval(put(i, t + h))));
        let d = way(r, p);
        let turn = if fins[i].fwd == f.sense { 1.0 } else { -1.0 };
        let to = flat(q);
        (vec3(-d.y * turn, d.x * turn, 0.0).unit(), vec3(-to.x, -to.y, 0.0))
    };
    // Every edge that comes about as close as the closest sample can hold the
    // nearest point, above all the two edges at a corner. One edge can come
    // close in several places, or with both of its ends. It comes nearer than its
    // samples by less than the step from one to the next.
    let near: Vec<(usize, f64, f64, Point)> =
        samples(b, f).map(|(i, t, q)| (i, t, gap(q), q)).collect();
    let least = near.iter().map(|s| s.2).fold(f64::INFINITY, f64::min);
    let is_low = |k: usize| {
        let (i, _, d, q) = near[k];
        let beside = |k: usize| near.get(k).filter(|o| o.0 == i);
        let (prev, next) = (k.checked_sub(1).and_then(beside), beside(k + 1));
        let step = |o: &(usize, f64, f64, Point)| {
            if unrolls { (flat(o.3) - flat(q)).norm() } else { o.3.dist(q) }
        };
        prev.is_none_or(|o| d < o.2)
            && next.is_none_or(|o| d <= o.2)
            && d - prev.map_or(0.0, step).max(next.map_or(0.0, step)) <= least
    };
    let (_, i, t) = (0..near.len())
        .filter(|&k| is_low(k))
        .map(|k| {
            let (i, t, ..) = near[k];
            let t = nearest(i, t);
            (gap(b.edge(fins[i].edge).geom.curve.eval(t)), i, t)
        })
        .min_by(|p, q| p.0.total_cmp(&q.0))
        .expect("the closest sample is one of them");
    let e = b.edge(fins[i].edge);
    let g = &e.geom;
    let (into, to) = side(i, t);
    let end = 1e-6 * (g.t1 - g.t0);
    if e.is_ring() || (t - g.t0 > end && g.t1 - t > end) {
        return into.dot(to) > 0.0;
    }
    // At a corner the first edge that comes counterclockwise from the point
    // decides. Edges can leave in the same direction, and more than two meet
    // where the face touches itself, so their order is taken a little way along
    // them.
    let v = e.v[(t - g.t0 > end) as usize];
    let mut ends: Vec<(usize, f64, f64)> = Vec::new();
    for (j, fin) in fins.iter().enumerate() {
        let e = b.edge(fin.edge);
        for (k, t, way) in [(0, e.geom.t0, 1.0), (1, e.geom.t1, -1.0)] {
            if e.v[k] == v {
                ends.push((j, t, way));
            }
        }
    }
    let geom = |j: usize| &b.edge(fins[j].edge).geom;
    let step = ends.iter().map(|e| 0.01 * geom(e.0).length_hint()).fold(f64::INFINITY, f64::min);
    let axis = if unrolls { vec3(0.0, 0.0, 1.0) } else { s.normal(b.vertex(v).p) };
    let ahead = to.reject(axis).unit();
    let left = axis.cross(ahead);
    let next = ends.into_iter().map(|(j, t, way)| {
        let g = geom(j);
        // From its own end, because the ends of loose edges lie apart.
        let start = side(j, t).1;
        let t = t + way * (step / g.curve.d1(t).1.norm()).min(0.01 * (g.t1 - g.t0));
        let (into, from) = side(j, t);
        let mut d = start - from;
        if unrolls {
            let wrap = |x: f64, p: Option<f64>| p.map_or(x, |_| angle_diff(x, 0.0));
            d = vec3(wrap(d.x, periods.0), wrap(d.y, periods.1), 0.0);
        }
        (atan2(d.dot(left), d.dot(ahead)).rem_euclid(TAU), d.cross(into).dot(axis) < 0.0)
    });
    next.min_by(|p, q| p.0.total_cmp(&q.0)).is_some_and(|n| n.1)
}

/// Integral of the outward normal over the boundary, which is zero for a
/// closed body. An edge that lies off one of its faces counts as a gap.
pub fn closure(body: &Body) -> Vec3 {
    let o = body.bbox().center();
    let mut sum = Vec3::ZERO;
    for (_, f) in body.faces() {
        for fin in f.fins() {
            let g = &body.edge(fin.edge).geom;
            let (mut v, mut err) = ([0.0; 3], 0.0);
            let mut c = Sweep { c: &g.curve, s: &f.surface, o };
            integrate_edge(
                &mut c,
                g,
                fin.fwd,
                None,
                &[1.0; 3],
                (f64::INFINITY, f64::INFINITY),
                &mut v,
                &mut err,
            );
            sum += vec3(v[0], v[1], v[2]);
        }
    }
    sum
}

/// Half of `r x dr` along the shadow of an edge on its face.
struct Sweep<'a> {
    c: &'a Curve,
    s: &'a Surface,
    o: Point,
}

impl Integrand<3> for Sweep<'_> {
    fn at(&mut self, t: f64) -> [f64; 3] {
        let (p, d) = self.c.d1(t);
        // To first order in the gap, and exact when there is none.
        let v = (p - self.o).cross(d) * 0.5 + (self.s.closest(p) - p).cross(d);
        [v.x, v.y, v.z]
    }
}

/// Points near the faces of a body, just off the surface on both sides.
struct NearFaces<'a> {
    body: &'a Body,
    faces: Vec<FaceId>,
    size: f64,
}

impl NearFaces<'_> {
    fn new(body: &Body, size: f64) -> NearFaces<'_> {
        NearFaces { body, faces: body.faces().map(|f| f.0).collect(), size }
    }

    /// A point near face number `i`, and its distance from the surface.
    fn pick(&self, i: usize, r: &mut Rng) -> (Point, f64) {
        let f = self.body.face(self.faces[i % self.faces.len()]);
        // Distances spread evenly over the orders of magnitude.
        let span = |r: &mut Rng, lo: f64, hi: f64| lo * libm::pow(hi / lo, r.unit());
        let fins: Vec<_> = f.fins().collect();
        let q = if fins.is_empty() {
            let (u, v) = (2.0 * PI * r.unit(), 2.0 * PI * r.unit());
            f.surface.eval(vec2(u, v))
        } else {
            // Step from a random edge into the face. This may overshoot into
            // the open, where the check holds as well.
            let fin = fins[(r.next_u64() % fins.len() as u64) as usize];
            let g = &self.body.edge(fin.edge).geom;
            let (q, d) = g.curve.d1(g.t0 + (g.t1 - g.t0) * r.unit());
            let into = f.normal(q).cross(if fin.fwd { d } else { -d }).unit();
            f.surface.closest(q + into * span(r, 1e-3 * self.size, 0.3 * self.size))
        };
        let off = span(r, 1e-4 * self.size, 1e-2 * self.size);
        let way = if r.next_u64() & 1 == 0 { off } else { -off };
        (q + f.surface.normal(q) * way, off)
    }
}

/// True when `p` is well clear of all surfaces of the body.
fn is_clear(body: &Body, p: Point, room: f64) -> bool {
    body.faces().all(|(_, f)| f.surface.dist(p).abs() > room)
}

/// The first failure among the points, each with the room it needs around it.
/// Looks at many of them at once.
fn first_failure(
    faces: usize,
    points: &[(Point, f64)],
    test: impl Fn(Point, f64) -> Result<(), AuditFailure> + Sync + Send,
) -> Result<(), AuditFailure> {
    map(points, 2_000 * faces, |&(p, room)| test(p, room)).into_iter().collect()
}

/// Whether numbers at the far end of the body are precise enough to judge it.
fn in_reach(b: &Body) -> Result<(), AuditFailure> {
    let near = b.is_empty() || b.bbox().max_abs() <= crate::REACH;
    if near { Ok(()) } else { Err(AuditFailure::TooFar) }
}

fn random_in(b: &Aabb, r: &mut Rng) -> Point {
    let s = b.size();
    b.min + vec3(s.x * r.unit(), s.y * r.unit(), s.z * r.unit())
}

/// Checks a boolean result against its inputs. `op` says whether a point
/// belongs to the result, given whether it is in `a` and in `b`.
///
/// Looks at `samples` random points and at as many points close to the faces of
/// `a` and `b`, but at one near every face at least. Points too close to a
/// surface of `a` or `b` to be sure of are left out.
pub fn audit_boolean(
    a: &Body,
    b: &Body,
    result: &Body,
    op: impl Fn(bool, bool) -> bool + Sync + Send,
    samples: usize,
    seed: u64,
) -> Result<(), AuditFailure> {
    in_reach(a)?;
    in_reach(b)?;
    let bb = a.bbox().union(b.bbox());
    if bb.is_empty() {
        return Ok(());
    }
    let size = bb.diagonal();
    let mut r = Rng::new(seed);
    let test = |p: Point, room: f64| -> Result<(), AuditFailure> {
        if !is_clear(a, p, room) || !is_clear(b, p, room) {
            return Ok(());
        }
        let wind = |x: &Body| winding_to(x, x.faces().map(|f| f.1), p, COARSE);
        let (wa, wb) = (wind(a), wind(b));
        let (la, lb) = (leak(a, p), leak(b, p));
        for (w, leak) in [(wa, la), (wb, lb)] {
            if !whole(w, w.round(), leak) {
                return Err(AuditFailure::Winding { p, winding: w });
            }
        }
        let want = op(wa > 0.5, wb > 0.5) as u8 as f64;
        let wr = wind(result);
        if !whole(wr, want, leak(result, p)) {
            return Err(AuditFailure::Wrong { p, a: wa, b: wb, result: wr, want });
        }
        Ok(())
    };
    let mut points = Vec::new();
    for x in [a, b] {
        let near = NearFaces::new(x, size);
        for i in 0..near.faces.len().max(if near.faces.is_empty() { 0 } else { samples / 2 }) {
            let (p, off) = near.pick(i, &mut r);
            points.push((p, 0.3 * off));
        }
    }
    let around = bb.grow(0.02 * size);
    points.extend((0..samples).map(|_| (random_in(&around, &mut r), 1e-5 * size)));
    first_failure(a.face_count() + b.face_count() + result.face_count(), &points, test)
}

/// Whether the loops of a face on a cylinder or a torus go around it as often in
/// one direction as in the other, so that the face ends on all sides. The edges
/// alone do not show it: they can match all around while a rim is missing.
/// Between two of the `steps` along an edge there must be less than half a turn.
pub(crate) fn is_bounded<'a>(
    surface: &Surface,
    fins: impl Iterator<Item = (&'a EdgeGeom, bool)>,
    steps: usize,
) -> bool {
    let (around, along) = match *surface {
        Surface::Cylinder { .. } => (true, false),
        // A torus that reaches its axis can end there in a point.
        Surface::Torus { major, minor, .. } => (major > minor, true),
        _ => return true,
    };
    let mut turn = [0.0; 2];
    for (g, fwd) in fins {
        let at =
            |k: usize| surface.invert(g.curve.eval(g.t0 + (g.t1 - g.t0) * k as f64 / steps as f64));
        let sign = if fwd { 1.0 } else { -1.0 };
        let mut last = at(0);
        for q in (1..=steps).map(at) {
            turn[0] += sign * angle_diff(q.x, last.x);
            turn[1] += sign * angle_diff(q.y, last.y);
            last = q;
        }
    }
    !(around && turn[0].abs() > PI || along && turn[1].abs() > PI)
}

/// Two edges of a face that cross. A face with the outline of an 8 has a part
/// that faces the other way. The body can still be sound as a set of points when
/// its other faces agree with that, so no winding number shows it.
fn crossing(body: &Body, f: &Face) -> Option<(EdgeId, EdgeId)> {
    const NEAR: f64 = 1e-6;
    // A loose edge may cross another one within its gap.
    let ids: Vec<EdgeId> =
        f.fins().map(|x| x.edge).filter(|&e| body.edge(e).geom.gap == 0.0).collect();
    let is_inner = |e: EdgeId, p: Point| {
        let e = body.edge(e);
        e.is_ring() || [e.geom.start(), e.geom.end()].iter().all(|q| q.dist(p) > 10.0 * NEAR)
    };
    let cross = |a: EdgeId, b: EdgeId| {
        let (g, h) = (&body.edge(a).geom, &body.edge(b).geom);
        if a == b {
            return false;
        }
        // Every edge lies on two faces, so the first edge meets the second one
        // where it meets the other face of that.
        let mut faces = body.edge(b).uses.iter().map(|u| body.face(u.face));
        let Some(other) = faces.find(|o| !std::ptr::eq(*o, f)) else { return false };
        let hits = curve_surface(&g.curve, g.t0, g.t1, &other.surface, 0.1 * NEAR);
        hits.points().iter().any(|z| {
            // Where the two faces are tangent the place is not sharp, so go back
            // and forth between the edges.
            let mut t = z.t;
            for _ in 0..30 {
                t = g.nearest(h.curve.eval(h.nearest(g.curve.eval(t)).0)).0;
            }
            let (p, d) = g.curve.d1(t);
            let (s, off) = h.nearest(p);
            let slant = d.unit().cross(h.curve.d1(s).1.unit()).norm();
            off <= NEAR && slant > 1e-3 && is_inner(a, p) && is_inner(b, p)
        })
    };
    let near = |&a: &EdgeId| body.edge(a).geom.bbox.grow(NEAR);
    let tree = Bvh::new(ids.iter().map(near).zip(0..).collect());
    ids.iter().find_map(|a| {
        let mut close = Vec::new();
        tree.visit(|b| b.overlaps(&near(a)), |i| close.push(ids[i as usize]));
        close.sort_unstable();
        close.into_iter().find(|&b| cross(*a, b)).map(|b| (*a, b))
    })
}

/// What is wrong with the outline of a face, apart from its area.
fn outline_fault(body: &Body, id: FaceId) -> Option<AuditFailure> {
    let f = body.face(id);
    let fins = f.fins().map(|x| (&*body.edge(x.edge).geom, x.fwd));
    if !is_bounded(&f.surface, fins, 64) {
        return Some(AuditFailure::EndlessFace(id));
    }
    crossing(body, f).map(|(a, b)| AuditFailure::CrossedEdges(id, a, b))
}

/// Checks that a body is closed, as far as its edges say that they fit, that it winds
/// 0 or 1 times around every point tried, that every face ends on all sides, that no
/// edges of a face cross, and that no face or shell is inside out.
pub fn audit_body(body: &Body) -> Result<(), AuditFailure> {
    if body.is_empty() {
        return Ok(());
    }
    in_reach(body)?;
    let bb = body.bbox();
    let size = bb.diagonal();
    let open = closure(body);
    let mut area = 0.0;
    let mut parts = vec![0.0; body.faces().map(|f| f.0.0 as usize + 1).max().unwrap_or(0)];
    let ids: Vec<FaceId> = body.faces().map(|f| f.0).collect();
    for (id, m) in ids.iter().copied().zip(map(&ids, 10_000, |&id| face_mass(body, id))) {
        if m.area <= 0.0 {
            return Err(AuditFailure::InsideOutFace(id, m.area));
        }
        area += m.area;
        parts[id.0 as usize] = m.volume;
    }
    // The faces beside a loose edge leave a slit.
    let slit = |g: &EdgeGeom| if g.gap > 0.0 { 2.0 * g.gap * g.length_hint() } else { 0.0 };
    let slits: f64 = body.edges().map(|(_, e)| slit(&e.geom)).sum();
    if open.norm() > 1e-9 * area + 1e-6 * size + slits {
        return Err(AuditFailure::Open(open));
    }
    if let Some(e) = map(&ids, 10_000, |&id| outline_fault(body, id)).into_iter().flatten().next() {
        return Err(e);
    }
    let mut r = Rng::new(0x5EED);
    let near = NearFaces::new(body, size);
    let around = bb.grow(0.02 * size);
    let mut points = Vec::new();
    for i in 0..2 * near.faces.len() {
        let (p, off) = near.pick(i, &mut r);
        points.push((p, 0.3 * off));
    }
    points.extend((0..64).map(|_| (random_in(&around, &mut r), 1e-5 * size)));
    first_failure(ids.len(), &points, |p, room| {
        if is_clear(body, p, room) {
            let w = winding_to(body, body.faces().map(|f| f.1), p, COARSE);
            let leak = leak(body, p);
            if !whole(w, 0.0, leak) && !whole(w, 1.0, leak) {
                return Err(AuditFailure::Winding { p, winding: w });
            }
        }
        Ok(())
    })?;
    let shells = body.shells();
    for (i, shell) in shells.iter().enumerate() {
        // A shell inside the others is a void and encloses negative volume.
        // Where it touches another shell, that one winds a fraction of a turn.
        let others = shells.iter().enumerate().filter(|s| s.0 != i).flat_map(|s| s.1);
        let others = others.map(|&f| body.face(f));
        // Slits hide less than a corner where another shell touches this one.
        let w = on_shell(body, shell)
            .map(|p| (winding_to(body, others.clone(), p, COARSE), leak(body, p).min(0.1)))
            .find(|&(w, leak)| whole(w, 0.0, leak) || whole(w, 1.0, leak));
        let w = w.map(|x| x.0);
        let v: f64 = shell.iter().map(|f| parts[f.0 as usize]).sum();
        if w.is_none_or(|w| (w > 0.5) == (v > 0.0)) {
            return Err(AuditFailure::InsideOutShell(shell[0], v));
        }
    }
    Ok(())
}

/// Points of a shell, all of them a little inside a face.
fn on_shell<'a>(b: &'a Body, shell: &'a [FaceId]) -> impl Iterator<Item = Point> + 'a {
    let whole = shell.iter().map(|&f| b.face(f)).filter(|f| f.loops.is_empty());
    let whole = whole.map(|f| f.surface.eval(vec2(0.3711, 0.2513)));
    whole.chain(shell.iter().map(|&f| b.face(f)).flat_map(move |f| {
        f.fins().map(move |fin| {
            let g = &b.edge(fin.edge).geom;
            let (q, d) = g.curve.d1(g.mid_param());
            let into = f.normal(q).cross(if fin.fwd { d } else { -d }).unit();
            f.surface.closest(q + into * (1e-3 * g.length_hint()))
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Frame, Transform, sin_cos};
    use crate::primitives::*;
    use crate::topo::{EdgeId, Fin, VertId};
    use std::f64::consts::TAU;
    use std::sync::Arc;

    fn fin(edge: EdgeId, fwd: bool) -> Fin {
        Fin { edge, fwd }
    }

    fn primitives() -> Vec<Body> {
        let f = Frame::from_zx(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.2, 1.0), Vec3::X);
        vec![
            block(&f, vec3(1.0, 2.0, 3.0)),
            cylinder(&f, 2.0, 5.0),
            cone(&f, 3.0, 1.0, 4.0),
            cone(&f, 3.0, 0.0, 4.0),
            cone(&f, 0.0, 2.0, 4.0),
            sphere(&f, 2.0),
            torus(&f, 4.0, 1.0),
            crate::query::tests::plate(2),
        ]
    }

    /// Two unit balls whose centres are 1 apart: their union, the part of `a`
    /// outside `b`, and their intersection, made by hand.
    fn two_balls(axis: Vec3) -> [Body; 5] {
        let s = |o: Vec3| Surface::Sphere { f: Frame::WORLD.at(o), r: 1.0 };
        let make = |fa: bool, fb: bool, sb: bool| {
            let mut b = Body::new();
            let c = Curve::circle(Frame::from_z(axis * 0.5, axis), 0.75f64.sqrt());
            let e = b.add_edge(Arc::new(EdgeGeom::new(c, 0.0, TAU)), [VertId::NONE; 2]);
            b.add_face(Face::new(s(Vec3::ZERO), true, [vec![fin(e, fa)]]));
            b.add_face(Face::new(s(axis), sb, [vec![fin(e, fb)]]));
            b
        };
        [
            sphere(&Frame::WORLD, 1.0),
            sphere(&Frame::WORLD.at(axis), 1.0),
            make(false, true, true),
            make(false, true, false),
            make(true, false, true),
        ]
    }

    #[test]
    fn good_bodies_pass_and_stay_good_when_moved() {
        let t = Transform::mirror(vec3(1.0, 0.0, 0.0), vec3(1.0, 2.0, 0.3))
            .after(&Transform::rotate(Vec3::ZERO, vec3(1.0, 1.0, 0.0), 1.1))
            .after(&Transform::scale(Vec3::ZERO, 2.5));
        for b in primitives() {
            audit_body(&b).unwrap();
            audit_body(&b.transformed(&t)).unwrap();
        }
    }

    #[test]
    fn points_next_to_long_free_form_edges() {
        let mut d = crate::sweep::Profile::on(Frame::WORLD);
        d.move_to((-3.0, 0.0)).bezier_to(&[(-3.0, 9.0), (3.0, 9.0), (3.0, 0.0)]);
        d.line_to((2.0, 0.0)).bezier_to(&[(2.0, 6.0), (-2.0, 6.0), (-2.0, 0.0)]).close();
        let b = crate::sweep::extrude(&d.build().unwrap(), Vec3::Z * 2.0).unwrap();
        let mut r = Rng::new(3);
        for i in 0..3000 {
            // Close to the end of an edge, or anywhere along the floor.
            let off = 10f64.powf(-1.0 - 4.0 * r.unit());
            let from = if i % 2 == 0 {
                vec3(-3.0, 0.0, 0.0)
            } else {
                vec3(6.0 * r.unit() - 3.0, 7.0 * r.unit(), 0.0)
            };
            let p = from + (vec3(r.unit(), r.unit(), r.unit()) - Vec3::splat(0.5)) * off;
            if is_clear(&b, p, 0.02 * off) {
                let w = winding_to(&b, b.faces().map(|f| f.1), p, COARSE);
                assert!(whole(w, 0.0, 0.0) || whole(w, 1.0, 0.0), "{i}: {w} at {p:?}");
            }
        }
    }

    #[test]
    fn bodies_out_of_reach_are_refused_in_words() {
        let far = Frame { o: vec3(1e9, 0.0, 0.0), ..Frame::WORLD };
        let (far, near) = (sphere(&far, 10.0), sphere(&Frame::WORLD, 10.0));
        assert_eq!(audit_body(&far), Err(AuditFailure::TooFar));
        assert_eq!(audit_boolean(&near, &far, &near, |a, _| a, 10, 1), Err(AuditFailure::TooFar));
        // A result that is not the one asked for.
        let wrong = audit_boolean(&near, &near, &near, |_, _| false, 10, 1).unwrap_err();
        assert!(wrong.to_string().starts_with("the result winds 1"), "{wrong}");
        assert!(!whole(f64::NAN, 0.0, 0.0));
    }

    #[test]
    fn winding_agrees_with_the_ray_answer_everywhere() {
        let mut r = Rng::new(5);
        for b in primitives() {
            let bb = b.bbox().grow(0.5);
            for _ in 0..200 {
                let p = random_in(&bb, &mut r);
                let w = winding(&b, p);
                let want = (crate::query::contains(&b, p, 1e-9) == crate::query::Side::In) as u8;
                assert!((w - want as f64).abs() < 1e-9, "{w} at {p:?}");
            }
        }
    }

    #[test]
    fn points_level_with_a_cylinder_wall_that_ends_nearby() {
        // A rod with a bite taken out of its side, seen from where the wall was.
        let rod = cylinder(&Frame::WORLD, 1.0, 4.0);
        let bite = block(&Frame::WORLD.at(vec3(0.3, -0.7, 1.0)), vec3(2.0, 1.5, 2.0));
        let b = crate::boolean::subtract(&rod, &bite).unwrap();
        for away in [1e-13, 1e-10, 1e-7, 1e-4, 1e-2] {
            for (angle, z, want) in [
                (0.1, 2.2, 0.0),
                (0.1, 1.1, 0.0),
                (0.1, 0.5, 1.0),
                (2.0, 2.0, 1.0),
                (1.2, 3.3, 1.0),
            ] {
                let (s, c) = sin_cos(angle);
                let p = vec3(c, s, 0.0) * (1.0 - away) + Vec3::Z * z;
                assert!((winding(&b, p) - want).abs() < 1e-6, "{} {away} {p:?}", winding(&b, p));
                let q = vec3(c, s, 0.0) * (1.0 + away) + Vec3::Z * z;
                assert!(winding(&b, q).abs() < 1e-6, "{} {away} {q:?}", winding(&b, q));
            }
        }
    }

    /// Where the string passes close to an edge, the solid angle once came out
    /// half way between both sides.
    #[test]
    fn the_string_can_pass_close_to_an_edge() {
        let mut r = Rng::new(9);
        let f = Frame::from_zx(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.2, 1.0), Vec3::X);
        let ring = Curve::Ellipse { f, a: 5.0, b: 4.0 };
        let any = |r: &mut Rng| vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5);
        for _ in 0..500 {
            let start = TAU * r.unit();
            let g = EdgeGeom::new(ring.clone(), start, start + TAU);
            // Not close to the plane of the ring, where the angle jumps.
            let p = f.o + f.x * (9.0 * r.unit() - 4.5) + f.y * 3.0 * r.unit() + f.z;
            let miss = libm::pow(10.0, -1.0 - 5.0 * r.unit());
            let q = ring.eval(TAU * r.unit()) + any(&mut r).unit() * miss;
            let w = |a: Vec3| fan(&g, true, p, a, COARSE) / (4.0 * PI);
            let turns = w((p - q).unit()) - w(f.z);
            assert!((turns - turns.round()).abs() < 1e-5, "{turns} at {p:?}, miss {miss:e}");
        }
    }

    #[test]
    fn an_open_body_gives_a_fraction_that_shows_the_hole() {
        // From the middle of a cube, one missing side is a sixth of the view.
        let mut b = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
        let f = b.faces().next().unwrap().0;
        b.remove_face(f);
        let c = Vec3::splat(1.0);
        assert!((winding(&b, c) - 5.0 / 6.0).abs() < 1e-14);
        assert!((closure(&b) - Vec3::Z * 4.0).norm() < 1e-13);
        assert!(matches!(audit_body(&b), Err(AuditFailure::Open(_))));
        // A cylinder without its lid.
        let mut b = cylinder(&Frame::WORLD, 1.0, 2.0);
        let lid = b.faces().last().unwrap().0;
        b.remove_face(lid);
        let want = 1.0 - 0.5 * (1.0 - 0.5f64.sqrt());
        assert!((winding(&b, Vec3::Z) - want).abs() < 1e-11);
        // On a face the answer is one half.
        let b = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
        assert!((winding(&b, vec3(1.0, 0.7, 0.0)) - 0.5).abs() < 1e-13);
    }

    #[test]
    fn hand_made_results_pass_and_mix_ups_are_caught() {
        for axis in [Vec3::Z, Vec3::X, vec3(0.6, 0.0, 0.8), vec3(-0.48, 0.6, 0.64)] {
            let [a, b, union, minus, common] = two_balls(axis);
            for x in [&union, &minus, &common] {
                audit_body(x).unwrap();
            }
            let run = |x: &Body, g: fn(bool, bool) -> bool| audit_boolean(&a, &b, x, g, 60, 7);
            run(&union, |x, y| x || y).unwrap();
            run(&minus, |x, y| x && !y).unwrap();
            run(&common, |x, y| x && y).unwrap();
            assert!(matches!(run(&union, |x, y| x && !y), Err(AuditFailure::Wrong { .. })));
            assert!(matches!(run(&minus, |x, y| x && y), Err(AuditFailure::Wrong { .. })));
            assert!(run(&common, |x, y| x || y).is_err());
        }
    }

    #[test]
    fn a_small_missing_piece_is_found() {
        // The result of cutting a pin hole that was forgotten.
        let a = block(&Frame::WORLD, vec3(10.0, 10.0, 10.0));
        let b = cylinder(&Frame::WORLD.at(vec3(5.0, 5.0, -1.0)), 0.2, 12.0);
        let got = audit_boolean(&a, &b, &a, |x, y| x && !y, 50, 1);
        let Err(AuditFailure::Wrong { p, .. }) = got else { panic!("{got:?}") };
        assert_eq!(crate::query::contains(&b, p, 1e-9), crate::query::Side::In);
    }

    #[test]
    fn inside_out_faces_and_shells_are_found() {
        // All normals pointing in.
        let good = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
        let flipped = |b: &Body| {
            let mut out = Body::new();
            let v: Vec<_> = b.vertices().map(|v| out.add_vertex(v.1.p)).collect();
            for (_, e) in b.edges() {
                let ends = e.v.map(|x| if x.is_none() { x } else { v[x.0 as usize] });
                out.add_edge(e.geom.clone(), ends);
            }
            for (_, f) in b.faces() {
                let loops = f
                    .loops
                    .iter()
                    .map(|l| l.iter().rev().map(|x| fin(x.edge, !x.fwd)).collect::<Vec<_>>());
                out.add_face(Face::new(f.surface.clone(), !f.sense, loops));
            }
            out
        };
        let bad = flipped(&good);
        crate::topo::check(&bad, 1e-9).unwrap();
        assert!(
            matches!(audit_body(&bad), Err(AuditFailure::Winding { winding, .. }) if winding < -0.9)
        );
        // A void inside a block is fine, a lump inside a block is not.
        for (inner, ok) in
            [(flipped(&sphere(&Frame::WORLD, 1.0)), true), (sphere(&Frame::WORLD, 1.0), false)]
        {
            let mut b = block_between(Vec3::splat(-3.0), Vec3::splat(3.0));
            b.append(&inner);
            assert_eq!(audit_body(&b).is_ok(), ok);
        }
        // One face with the wrong sense.
        let mut b = good.clone();
        let (id, f) = b.faces().next().unwrap();
        let wrong = Face::with_loops(f.surface.clone(), !f.sense, f.loops.iter().cloned());
        b.remove_face(id);
        let new = b.add_face(wrong);
        assert_eq!(audit_body(&b), Err(AuditFailure::InsideOutFace(new, -1.0)));
    }

    #[test]
    fn a_face_that_crosses_itself_is_found() {
        // The third and the fourth side reach down through the first one.
        let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (8.0, -1.0), (0.0, 5.0)];
        let b = prism(&Frame::WORLD, &p.map(|(x, y)| vec2(x, y)), 2.0);
        assert!(matches!(audit_body(&b), Err(AuditFailure::CrossedEdges(..))));
        let p = p.map(|(x, y)| vec2(x, y.max(1.0 - 0.1 * x)));
        audit_body(&prism(&Frame::WORLD, &p, 2.0)).unwrap();
    }

    #[test]
    fn a_tube_with_one_rim_is_found() {
        // The top disc of a cylinder is gone, together with the upper rim.
        let mut b = cylinder(&Frame::WORLD, 2.0, 5.0);
        assert_eq!(audit_body(&b), Ok(()));
        let side = b.faces().find(|(_, f)| !f.surface.is_plane()).unwrap().0;
        let top = b.faces().find(|(_, f)| f.normal(Vec3::ZERO).z > 0.5).unwrap().0;
        let rim = b.face(top).fins().next().unwrap().edge;
        let old = b.face(side);
        let loops: Vec<_> =
            old.loops.iter().filter(|l| l[0].edge != rim).map(|l| l.to_vec()).collect();
        let new = Face::new(old.surface.clone(), old.sense, loops);
        b.remove_face(top);
        b.remove_face(side);
        b.remove_edge(rim);
        let side = b.add_face(new);
        assert_eq!(outline_fault(&b, side), Some(AuditFailure::EndlessFace(side)));
        assert!(audit_body(&b).is_err());
    }

    /// Counts how often an integrand is asked.
    struct Counted<'a>(Potential<'a>, usize);

    impl Integrand<1> for Counted<'_> {
        fn at(&mut self, t: f64) -> [f64; 1] {
            self.1 += 1;
            self.0.at(t)
        }
    }

    #[test]
    fn an_edge_close_to_the_string_takes_few_steps() {
        let m = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(0.3, -0.2, 0.4), 0.7);
        let c = Curve::circle(Frame::WORLD, 2.0).transformed(&m);
        let g = EdgeGeom::new(c, 0.0, 0.5 * PI);
        for off in [1e-3, 1e-5, 1e-7] {
            // The string points at a place just outside the arc.
            let ((s, c), p) = (sin_cos(0.9), vec3(0.4, -0.3, 1.5));
            let to = vec3(c, s, 0.0) * (2.0 + off);
            let string = m.dir((to - p).unit());
            let c = Potential { c: &g.curve, p: m.point(p), a: -string };
            let peaks = around_string(&g, c.p, c.a);
            let mut f = Counted(c, 0);
            let (mut out, mut err) = ([0.0], 0.0);
            integrate_edge(
                &mut f,
                &g,
                true,
                peaks.into_iter().map(|t| (t, 0.0)),
                &[1.0],
                (COARSE, f64::INFINITY),
                &mut out,
                &mut err,
            );
            assert!(f.1 < 5000, "{off}: {} steps", f.1);
            assert!(err < 1e-4, "{off}: error {err}");
        }
    }

    #[test]
    fn torus_pieces_seen_from_inside_and_outside() {
        // A bent tube, once with a short and once with a long bend.
        let f = Frame::from_z(vec3(0.5, 0.0, 0.0), vec3(0.2, 0.1, 1.0));
        for turn in [0.4, 5.0] {
            let mut b = Body::new();
            let end = |u: f64| {
                let (s, c) = sin_cos(u);
                let e = f.x * c + f.y * s;
                Frame { o: f.o + e * 5.0, x: e, y: f.z, z: e.cross(f.z) }
            };
            let (g, h) = (end(0.0), end(turn));
            let e = [g, h].map(|g| {
                let c = EdgeGeom::new(Curve::circle(g, 1.0), 0.0, TAU);
                b.add_edge(Arc::new(c), [VertId::NONE; 2])
            });
            let t = Surface::Torus { f, major: 5.0, minor: 1.0 };
            b.add_face(Face::new(t, true, [vec![fin(e[0], false)], vec![fin(e[1], true)]]));
            b.add_face(Face::new(Surface::Plane(g), true, [vec![fin(e[0], true)]]));
            b.add_face(Face::new(Surface::Plane(h.flipped()), true, [vec![fin(e[1], false)]]));
            audit_body(&b).unwrap();
            let mid = end(0.5 * turn).o;
            assert!((winding(&b, mid) - 1.0).abs() < 1e-10);
            let gap = end(0.5 * (turn + TAU)).o;
            assert!(winding(&b, gap).abs() < 1e-10);
        }
    }

    /// A section curve that ends where its two surfaces touch says nothing
    /// about the way on, which once turned a corner of this face inside out.
    #[test]
    fn a_torus_corner_where_two_surfaces_touch() {
        // A wall of a pocket, rounded along all four edges by one radius.
        let f = Frame::WORLD;
        let b = block(&f.at(vec3(-3.0, -3.0, -12.0)), vec3(14.0, 14.0, 12.0));
        let pocket = block(&f.at(vec3(0.0, 0.0, -9.0)), vec3(7.0, 8.0, 10.0));
        let b = crate::boolean::subtract(&b, &pocket).unwrap();
        // What the curve does beyond its end is up to rounding, which is why it
        // takes some odd positions to see it.
        for turn in [0, 10, 14, 16, 24, 26, 35] {
            let k = turn as f64;
            let axis = vec3(0.3, -0.2 + 0.05 * k, 0.4);
            let m = Transform::rotate(vec3(1.0, 2.0, 3.0), axis, 0.7 * k);
            let b = b.transformed(&m);
            let back = m.inverse();
            let on_wall = |g: &EdgeGeom| {
                [g.start(), g.mid(), g.end()].iter().all(|&p| back.point(p).y.abs() < 1e-9)
            };
            let list: Vec<_> =
                b.edges().filter(|(_, e)| on_wall(&e.geom)).map(|(e, _)| (e, 1.75)).collect();
            assert_eq!(list.len(), 4);
            let c = crate::blend::fillet(&b, &list).unwrap();
            let mut seen = 0;
            for (id, f) in c.faces() {
                let Surface::Torus { major, minor, .. } = f.surface else { continue };
                // The points of a grid that are covered make up the area.
                let n = 24;
                let step = TAU / n as f64;
                let mut area = 0.0;
                for k in 0..n * n {
                    let uv = vec2((k / n) as f64 + 0.5, (k % n) as f64 + 0.5) * step;
                    if covers(&c, f, f.surface.eval(uv)) {
                        area += (major + minor * sin_cos(uv.y).1) * minor * step * step;
                    }
                }
                let exact = face_mass(&c, id).area.abs();
                assert!((area / exact - 1.0).abs() < 0.1, "turn {turn}: {area} for {exact}");
                seen += 1;
            }
            assert_eq!(seen, 2);
            audit_body(&c).unwrap();
        }
    }

    /// The common part of two crossed cylinders of radius 5 (along z) and 3
    /// (along x), whose edges are exact intersection curves.
    #[test]
    fn crossed_cylinders_with_section_edges() {
        let outer = Surface::Cylinder { f: Frame::WORLD, r: 5.0 };
        let inner = Surface::Cylinder { f: Frame::from_z(Vec3::ZERO, Vec3::X), r: 3.0 };
        let region = Aabb { min: Vec3::splat(-20.0), max: Vec3::splat(20.0) };
        let crate::intersect::SurfacePair::Meets { curves, .. } =
            crate::intersect::intersect_surfaces(&outer, &inner, &region, 1e-7)
        else {
            panic!()
        };
        assert_eq!(curves.len(), 2);
        let mut body = Body::new();
        let mut wall = Vec::new();
        for c in &curves {
            let g = EdgeGeom::new(c.curve.clone(), c.t0, c.t1);
            assert!(matches!(g.curve, Curve::Section(_)));
            // The cap lies to the left of its boundary.
            let (p, d) = g.curve.d1(g.t0);
            let middle = vec3(5.0 * p.x.signum(), 0.0, 0.0);
            let fwd = outer.normal(p).cross(d).dot(middle - p) > 0.0;
            let e = body.add_edge(Arc::new(g), [VertId::NONE; 2]);
            body.add_face(Face::new(outer.clone(), true, [vec![fin(e, fwd)]]));
            wall.push(vec![fin(e, !fwd)]);
        }
        body.add_face(Face::new(inner.clone(), true, wall));
        crate::topo::check(&body, 1e-9).unwrap();
        audit_body(&body).unwrap();
        // The integral of 4 sqrt(25 - y^2) sqrt(9 - y^2), with y = 3 sin a.
        let n = 64;
        let want = (0..n)
            .map(|i| {
                let (s, c) = sin_cos(PI * i as f64 / n as f64);
                36.0 * c * c * (25.0 - 9.0 * s * s).sqrt() * PI / n as f64
            })
            .sum::<f64>();
        let m = crate::mass::mass(&body);
        assert!((m.volume - want).abs() < 1e-12 * want, "{} {want}", m.volume);
        assert!(m.centroid.norm() < 1e-13);
        // All three ways of telling inside from outside agree.
        let mut r = Rng::new(11);
        let whole = cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -9.0)), 5.0, 18.0);
        let f = Frame::from_z(vec3(-9.0, 0.0, 0.0), Vec3::X);
        audit_boolean(&whole, &cylinder(&f, 3.0, 18.0), &body, |x, y| x && y, 100, 2).unwrap();
        for _ in 0..500 {
            let p = random_in(&body.bbox(), &mut r);
            let want = outer.dist(p) < 0.0 && inner.dist(p) < 0.0;
            assert_eq!(crate::query::contains(&body, p, 1e-9) == crate::query::Side::In, want);
        }
    }

    #[test]
    fn the_generator_matches_the_published_sequence() {
        let mut r = Rng::new(0);
        assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(r.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    }

    /// The volume of such a ring counts the lens in its middle twice. A point in
    /// the middle would show it, but the winding number is off by up to 0.4 for a
    /// point on the axis of a ring, also when the solid is sound.
    #[test]
    #[ignore = "no point is tried in the lens in the middle of a ring when the lens is small"]
    fn a_ring_does_not_run_through_itself() {
        let ring = |minor: f64| {
            let mut b = Body::new();
            let surface = Surface::Torus { f: Frame::WORLD, major: 10.0, minor };
            b.add_face(Face::new(surface, true, []));
            b
        };
        assert_eq!(audit_body(&ring(9.9)), Ok(()));
        for minor in [10.01, 11.0, 30.0] {
            assert!(matches!(audit_body(&ring(minor)), Err(AuditFailure::Winding { .. })));
        }
    }

    /// A wedge that stands in the inner corner of an L touches it along an edge.
    /// Most of what is around that edge is inside the L, but the wedge is not.
    #[test]
    fn shells_may_touch_along_an_edge() {
        let l = [(0., 0.), (4., 0.), (4., 2.), (2., 2.), (2., 4.), (0., 4.)];
        let l = prism(&Frame::WORLD, &l.map(|p| vec2(p.0, p.1)), 3.0);
        let wedge = [vec2(2.0, 2.0), vec2(4.0, 2.5), vec2(2.5, 4.0)];
        let wedge = prism(&Frame::WORLD, &wedge, 3.0);
        let faces: Vec<_> = wedge.faces().map(|f| f.1).collect();
        // Every edge of every face comes first once.
        for (i, turn) in (0..faces.len()).flat_map(|i| (0..4).map(move |k| (i, k))) {
            let mut both = l.clone();
            let verts: Vec<_> = wedge.vertices().map(|(_, v)| both.add_vertex(v.p)).collect();
            let put = |v: VertId| verts[v.0 as usize];
            let edges: Vec<_> =
                wedge.edges().map(|(_, e)| both.add_edge(e.geom.clone(), e.v.map(put))).collect();
            for f in faces[i..].iter().chain(&faces[..i]) {
                let mut ends: Vec<_> =
                    f.fins().map(|x| fin(edges[x.edge.0 as usize], x.fwd)).collect();
                let n = ends.len();
                ends.rotate_left(turn % n);
                both.add_face(Face::new(f.surface.clone(), f.sense, [ends]));
            }
            assert_eq!(both.shells().len(), 2);
            assert_eq!(audit_body(&both), Ok(()));
        }
    }
}
