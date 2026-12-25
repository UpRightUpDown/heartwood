//! Every place where the distance between two simple shapes can be least.
//!
//! A sphere, a cylinder and a torus hold the points at one distance from a point,
//! a line or a circle, which is called their core here. A line that is square to
//! two such surfaces is square to their cores too. So the places come from pairs
//! of points, lines and circles, and those are roots of polynomials of a known
//! degree. All roots are found, so no place is missed. The normals of a cone are
//! as simple, and give polynomials of the same degrees.
//!
//! Two shapes can also run side by side, so that the distance is the same along a
//! whole family of places. Two cases cover this without a search:
//!
//! - The family runs on for ever, like that of two parallel planes. Faces and edges
//!   end, so any place in it can be moved along it until it gets to an edge or a
//!   vertex. Those are looked at anyway, and nothing is reported here.
//! - The family closes on itself, like that of two spheres about one point. One of
//!   its places is reported. Either that one lies in both faces, or on the way to it
//!   from a place that does, an edge is met.

use crate::geom::{Curve, Surface};
use crate::math::{Frame, Point, Vec3, atan2, poly, sin_cos, sq};
use smallvec::SmallVec;
use std::f64::consts::{FRAC_PI_4, PI};

pub(super) type Params = SmallVec<[f64; 16]>;

/// Two directions with a smaller sine between them count as parallel.
const PARALLEL: f64 = 1e-12;

/// Angles where a trigonometric polynomial of degree `deg` is zero, given by its
/// value for a cosine and a sine. Some may come twice, and there may be others. One
/// that stays below `noise` belongs to a distance that is the same all the way
/// round, and gives a single angle.
fn angles(deg: usize, noise: f64, f: impl Fn(f64, f64) -> f64, out: &mut Params) {
    // On an arc, times a power of (1 + x^2), it is an ordinary polynomial in the
    // tangent x of the half angle. The four arcs overlap a little, and start where
    // symmetric models have no root.
    const START: f64 = 0.1234;
    let n = 2 * deg;
    let w = libm::tan(0.5 * FRAC_PI_4 + 1e-3);
    let xs = poly::nodes(n);
    let (mut sm, mut cm) = sin_cos(START);
    let before = out.len();
    for k in 0..4 {
        let mut vals = [0.0; 9];
        for i in 0..=n {
            let x = (2.0 * xs[i] - 1.0) * w;
            let q = 1.0 + x * x;
            let (c, s) = ((1.0 - x * x) / q, 2.0 * x / q);
            let power = if deg == 2 { q * q } else { q * q * q * q };
            vals[i] = f(cm * c - sm * s, sm * c + cm * s) * power;
        }
        let mid = START + 2.0 * FRAC_PI_4 * k as f64;
        if vals[..=n].iter().all(|v| v.abs() <= noise) {
            continue;
        }
        let mut found = |x: f64| out.push(mid + 2.0 * libm::atan((2.0 * x - 1.0) * w));
        if deg == 2 {
            let c: [f64; 5] = poly::bernstein(&std::array::from_fn(|i| vals[i]));
            poly::bernstein_roots(&c, &mut found);
        } else {
            let c: [f64; 9] = poly::bernstein(&vals);
            poly::bernstein_roots(&c, &mut found);
            // Two roots in one place are common in symmetric models, and rounding can
            // lift the polynomial off zero there. It still turns at that place.
            let d: [f64; 8] = std::array::from_fn(|i| c[i + 1] - c[i]);
            poly::bernstein_roots(&d, &mut found);
        }
        (cm, sm) = (-sm, cm);
    }
    if out.len() == before {
        out.push(0.0);
    }
}

fn on_circle(f: &Frame, r: f64, a: f64) -> Point {
    let (s, c) = sin_cos(a);
    f.o + (f.x * c + f.y * s) * r
}

/// Angles of the points of a circle next to a point and opposite to it.
fn circle_point(f: &Frame, p: Point) -> [f64; 2] {
    let w = p - f.o;
    let a = atan2(w.dot(f.y), w.dot(f.x));
    [a, a + PI]
}

/// Angles on a circle where its distance from the line through `o` along `z` can be
/// least.
fn circle_line(f: &Frame, r: f64, o: Point, z: Vec3, out: &mut Params) {
    let w0 = (f.o - o).reject(z);
    let turn = |c: f64, s: f64| {
        let (e, t) = (f.x * c + f.y * s, f.y * c - f.x * s);
        let w = w0 + e * r;
        w.dot(t) - w.dot(z) * t.dot(z)
    };
    angles(2, 1e-15 * (w0.norm() + r), turn, out);
}

/// Angles on a circle where its distance from another circle can be least.
fn circle_circle(f: &Frame, r: f64, g: &Frame, q: f64, out: &mut Params) {
    // With A the squared distance from the centre of the other circle and B the one
    // from its axis, the squared distance is A + q^2 - 2 q sqrt(B). Its derivative
    // times that of the same with a plus is a polynomial in sine and cosine.
    let w0 = f.o - g.o;
    let turn = |c: f64, s: f64| {
        let (e, t) = (f.x * c + f.y * s, f.y * c - f.x * s);
        let w = w0 + e * r;
        let (h, a) = (w.dot(g.z), w.dot(t));
        let b = a - h * t.dot(g.z);
        sq(q * b) - sq(a) * (w.norm2() - h * h)
    };
    let l2 = sq(w0.norm() + r);
    angles(4, 1e-24 * l2 * (l2 + q * q), turn, out);
}

/// A cone by its tip, its direction and the sine and cosine of its half angle.
#[derive(Clone, Copy)]
struct Cone {
    tip: Point,
    z: Vec3,
    sin: f64,
    cos: f64,
}

impl Cone {
    fn new(s: &Surface) -> Option<Cone> {
        let Surface::Cone { f, sin, cos, .. } = s else { return None };
        Some(Cone { tip: s.apex()?, z: f.z, sin: *sin, cos: *cos })
    }

    /// Normals of the cone through a point, on its own side of the axis and on the
    /// other.
    fn normals(&self, p: Point) -> [Vec3; 2] {
        let e = (p - self.tip).reject(self.z);
        let e = e.try_unit().unwrap_or_else(|| self.z.any_perp());
        [e * self.cos - self.z * self.sin, e * -self.cos - self.z * self.sin]
    }

    /// Angles on a circle where its distance from the cone can be least.
    fn circle(&self, f: &Frame, r: f64, out: &mut Params) {
        let w0 = f.o - self.tip;
        let turn = |c: f64, s: f64| {
            let (e, t) = (f.x * c + f.y * s, f.y * c - f.x * s);
            let w = w0 + e * r;
            let (h, rise) = (w.dot(self.z), t.dot(self.z));
            let b = w.dot(t) - h * rise;
            sq(self.cos * b) - sq(self.sin * rise) * (w.norm2() - h * h)
        };
        angles(4, 1e-24 * sq(w0.norm() + r), turn, out);
    }

    /// Places on the line `o + s u` where its distance from the cone can be least.
    fn line(&self, o: Point, u: Vec3, out: &mut Params) {
        let w = o - self.tip;
        let (h, k) = (w.dot(self.z), u.dot(self.z));
        // The squared distance from the axis is a s^2 + 2 b s + c.
        let a = 1.0 - k * k;
        let b = w.dot(u) - h * k;
        let c = w.norm2() - h * h;
        let k2 = sq(k * self.sin / self.cos);
        if a > PARALLEL && (a - k2).abs() > PARALLEL {
            let m = b / a;
            // The distance of the line from the axis, squared.
            let least = (c - b * m).max(0.0);
            let root = least * k2 / (a * (a - k2));
            if root >= 0.0 {
                let root = root.sqrt();
                out.extend([-m - root, -m + root]);
            }
        }
    }

    /// Points of this cone where its distance from another one can be least.
    fn cone(&self, o: &Cone, emit: &mut impl FnMut(Point)) {
        let x = self.z.cross(o.z);
        let (g, det) = (self.z.dot(o.z), x.norm2());
        if det < PARALLEL {
            // The rulings that face each other are parallel.
            return;
        }
        for way in [1.0, -1.0] {
            // A direction that is a normal of both.
            let (s, t) = (-self.sin, -way * o.sin);
            let flat = (self.z * (s - g * t) + o.z * (t - g * s)) / det;
            let rest = 1.0 - flat.norm2();
            if rest < 0.0 {
                continue;
            }
            for side in [1.0, -1.0] {
                let n = flat + x * (side * (rest / det).sqrt());
                // The rulings with this normal, and where they are closest.
                let ruling = |c: &Cone, n: Vec3| (n * c.sin + c.z).unit();
                let (u, v) = (ruling(self, n), ruling(o, n * way));
                if let Some((a, b)) = lines(self.tip, u, o.tip, v)
                    && a > 0.0
                    && b > 0.0
                {
                    emit(self.tip + u * a);
                }
            }
        }
    }
}

/// Where two lines are closest. None for parallel ones.
fn lines(o: Point, u: Vec3, p: Point, v: Vec3) -> Option<(f64, f64)> {
    let x = u.cross(v);
    let n2 = x.norm2();
    let w = p - o;
    (n2 > PARALLEL * PARALLEL).then(|| (w.cross(v).dot(x) / n2, w.cross(u).dot(x) / n2))
}

/// Parameters of a line or circle where its distance from a surface can be least.
/// The place on the surface is the closest one. Returns false for other curves and
/// for free-form surfaces.
pub(super) fn on_curve(c: &Curve, s: &Surface, out: &mut Params) -> bool {
    match (c, s) {
        (Curve::Line { .. }, Surface::Plane(_)) => {}
        (Curve::Line { o, d }, Surface::Sphere { f, .. }) => out.push((f.o - *o).dot(*d)),
        (Curve::Line { o, d }, Surface::Cylinder { f, .. }) => {
            out.extend(lines(*o, *d, f.o, f.z).map(|x| x.0))
        }
        (Curve::Line { o, d }, Surface::Cone { .. }) => {
            if let Some(cone) = Cone::new(s) {
                cone.line(*o, *d, out);
            }
        }
        (Curve::Line { o, d }, Surface::Torus { f, major, .. }) => {
            let mut a = Params::new();
            circle_line(f, *major, *o, *d, &mut a);
            out.extend(a.iter().map(|&a| (on_circle(f, *major, a) - *o).dot(*d)));
        }
        (Curve::Circle { f, .. }, Surface::Plane(g)) => {
            out.extend(circle_point(f, f.o + g.z.reject(f.z)))
        }
        (Curve::Circle { f, .. }, Surface::Sphere { f: g, .. }) => out.extend(circle_point(f, g.o)),
        (Curve::Circle { f, r }, Surface::Cylinder { f: g, .. }) => {
            circle_line(f, *r, g.o, g.z, out)
        }
        (Curve::Circle { f, r }, Surface::Cone { .. }) => {
            if let Some(cone) = Cone::new(s) {
                cone.circle(f, *r, out);
            }
        }
        (Curve::Circle { f, r }, Surface::Torus { f: g, major, .. }) => {
            circle_circle(f, *r, g, *major, out)
        }
        _ => return false,
    }
    true
}

/// Parameters of the first of two lines or circles where its distance from the
/// second can be least. Returns false for other curves.
pub(super) fn on_curves(c: &Curve, e: &Curve, out: &mut Params) -> bool {
    match (c, e) {
        (Curve::Line { o, d }, Curve::Line { o: p, d: v }) => {
            out.extend(lines(*o, *d, *p, *v).map(|x| x.0))
        }
        (Curve::Line { o, d }, Curve::Circle { f, r }) => {
            let mut a = Params::new();
            circle_line(f, *r, *o, *d, &mut a);
            out.extend(a.iter().map(|&a| (on_circle(f, *r, a) - *o).dot(*d)));
        }
        (Curve::Circle { f, r }, Curve::Line { o, d }) => circle_line(f, *r, *o, *d, out),
        (Curve::Circle { f, r }, Curve::Circle { f: g, r: q }) => circle_circle(f, *r, g, *q, out),
        _ => return false,
    }
    true
}

/// What a surface keeps a constant distance from.
enum Core<'a> {
    Point(Point),
    Line(Point, Vec3),
    Circle(&'a Frame, f64),
}

/// The core of a surface, and the distance from it.
fn core(s: &Surface) -> Option<(Core<'_>, f64)> {
    match s {
        Surface::Sphere { f, r } => Some((Core::Point(f.o), *r)),
        Surface::Cylinder { f, r } => Some((Core::Line(f.o, f.z), *r)),
        Surface::Torus { f, major, minor } => Some((Core::Circle(f, *major), *minor)),
        _ => None,
    }
}

impl Core<'_> {
    /// Direction of the core at a point of it.
    fn along(&self, p: Point) -> Option<Vec3> {
        match self {
            Core::Point(_) => None,
            Core::Line(_, z) => Some(*z),
            Core::Circle(f, _) => f.z.cross(p - f.o).try_unit(),
        }
    }
}

/// Pairs of points at which a line is square to both cores.
fn cores(a: &Core, b: &Core, emit: &mut dyn FnMut(Point, Point)) {
    match (a, b) {
        (Core::Point(p), Core::Point(q)) => emit(*p, *q),
        (Core::Point(p), Core::Line(o, z)) => emit(*p, *o + *z * (*p - *o).dot(*z)),
        (Core::Point(p), Core::Circle(f, r)) => {
            circle_point(f, *p).iter().for_each(|&a| emit(*p, on_circle(f, *r, a)))
        }
        (Core::Line(o, z), Core::Line(p, v)) => {
            if let Some((s, t)) = lines(*o, *z, *p, *v) {
                emit(*o + *z * s, *p + *v * t);
            }
        }
        (Core::Line(o, z), Core::Circle(f, r)) => {
            let mut at = Params::new();
            circle_line(f, *r, *o, *z, &mut at);
            for a in at {
                let q = on_circle(f, *r, a);
                emit(*o + *z * (q - *o).dot(*z), q);
            }
        }
        (Core::Circle(f, r), Core::Circle(g, q)) => {
            let mut at = Params::new();
            circle_circle(f, *r, g, *q, &mut at);
            for a in at {
                let p = on_circle(f, *r, a);
                circle_point(g, p).iter().for_each(|&b| emit(p, on_circle(g, *q, b)));
            }
        }
        _ => cores(b, a, &mut |q, p| emit(p, q)),
    }
}

/// Finds points next to which the distance between two surfaces can be least. The
/// closest point of the first surface is one end of the way between them, and the
/// point of the second surface closest to that is the other. Returns false when one
/// of them is a free-form surface.
pub(super) fn on_surfaces(a: &Surface, b: &Surface, emit: &mut impl FnMut(Point)) -> bool {
    let both = |x: Point, r: f64, n: Vec3, emit: &mut dyn FnMut(Point)| {
        emit(x + n * r);
        emit(x - n * r);
    };
    if let (Some((c, r)), Some((d, _))) = (core(a), core(b)) {
        cores(&c, &d, &mut |x, y| {
            let (t, u, w) = (c.along(x), d.along(y), y - x);
            let across = t.zip(u).map(|(t, u)| t.cross(u)).filter(|x| x.norm() > 1e-3);
            let apart = w.norm() > PARALLEL * (1.0 + r + x.norm());
            let n = match (across, t.or(u)) {
                (Some(x), _) => x.unit(),
                _ if apart => w.unit(),
                // One around the other: every way out is as good.
                (_, Some(t)) => t.any_perp(),
                _ => Vec3::Z,
            };
            both(x, r, n, emit);
        });
        return true;
    }
    if let (Some(c), Some(d)) = (Cone::new(a), Cone::new(b)) {
        c.cone(&d, emit);
        return true;
    }
    let (first, second) = if core(a).is_some() { (b, a) } else { (a, b) };
    let Some((c, r)) = core(second) else {
        return !matches!((a, b), (Surface::Nurbs(_), _) | (_, Surface::Nurbs(_)));
    };
    if let Surface::Plane(f) = first {
        match c {
            Core::Point(p) => both(p, r, f.z, emit),
            Core::Line(..) => {}
            Core::Circle(g, major) => {
                let e = f.z.reject(g.z).try_unit().unwrap_or(g.x);
                both(g.o + e * major, r, f.z, emit);
                both(g.o - e * major, r, f.z, emit);
            }
        }
        return true;
    }
    let Some(cone) = Cone::new(first) else { return false };
    let mut at = Params::new();
    let mut points: SmallVec<[Point; 8]> = SmallVec::new();
    match c {
        Core::Point(p) => points.push(p),
        Core::Line(o, z) => {
            cone.line(o, z, &mut at);
            points.extend(at.iter().map(|&s| o + z * s));
        }
        Core::Circle(f, major) => {
            cone.circle(f, major, &mut at);
            points.extend(at.iter().map(|&a| on_circle(f, major, a)));
        }
    }
    for p in points {
        cone.normals(p).iter().for_each(|&n| both(p, r, n, emit));
    }
    true
}

/// The point of a surface that is closest to `p`. On a cone this can be the tip.
pub(super) fn foot(s: &Surface, p: Point) -> Point {
    if s.free().is_some() {
        return s.closest(p);
    }
    let (d, n) = s.near(p);
    let q = p - n * d;
    match s.apex() {
        Some(tip) if (q - tip).dot(s.frame().z) < 0.0 => tip,
        _ => q,
    }
}

/// Points where a surface comes to a tip, or has poles.
pub(super) fn tips(s: &Surface) -> SmallVec<[Point; 2]> {
    match s {
        Surface::Cone { .. } | Surface::Nurbs(_) => s.singular_points(),
        Surface::Torus { f, major, minor } if major < minor => {
            let h = f.z * ((minor - major) * (minor + major)).sqrt();
            smallvec::smallvec![f.o + h, f.o - h]
        }
        _ => SmallVec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::vec::{vec2, vec3};
    use std::f64::consts::TAU;

    fn any(r: &mut Rng) -> Vec3 {
        vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5)
    }

    fn frame(r: &mut Rng, far: f64) -> Frame {
        Frame::from_zx(any(r) * far, any(r), any(r))
    }

    /// Points spread over a piece of a surface.
    fn spread(s: &Surface, n: usize) -> Vec<(f64, f64, Point)> {
        let (lo, hi) = match s {
            Surface::Sphere { .. } => (-0.5 * PI, 0.5 * PI),
            Surface::Torus { .. } => (0.0, TAU),
            Surface::Cone { r, sin, .. } => (-r / sin, 30.0),
            _ => (-30.0, 30.0),
        };
        let at = |k: usize| (k as f64 + 0.5) / n as f64;
        (0..n * n)
            .map(|i| {
                let (u, v) = (TAU * at(i / n), lo + (hi - lo) * at(i % n));
                (u, v, s.eval(vec2(u, v)))
            })
            .collect()
    }

    /// Goes downhill from a place until the distance gets no less.
    fn slide(s: &Surface, t: &Surface, mut p: Point) -> f64 {
        let gap = |p: Point| foot(t, p).dist(p);
        let mut step = 1.0;
        let mut d = gap(p);
        while step > 1e-9 {
            let n = s.normal(p);
            let e = n.any_perp();
            let mut moved = false;
            for w in
                [e, -e, n.cross(e), -n.cross(e), (e + n.cross(e)) * 0.7, (e - n.cross(e)) * 0.7]
            {
                let q = foot(s, p + w * step);
                if gap(q) < d - 1e-15 {
                    (p, d, moved) = (q, gap(q), true);
                }
            }
            if !moved {
                step *= 0.5;
            }
        }
        d
    }

    /// Every least distance that a search from many places runs into is among the
    /// places found.
    #[test]
    fn no_least_distance_between_surfaces_is_missed() {
        let mut r = Rng::new(40);
        let mut seen = 0;
        for round in 0..150 {
            let mut make = |k: usize| {
                let f = frame(&mut r, 8.0);
                let (a, b) = (0.5 + 2.0 * r.unit(), 0.2 + r.unit());
                match k {
                    0 => Surface::Plane(f),
                    1 => Surface::Sphere { f, r: a },
                    2 => Surface::Cylinder { f, r: a },
                    3 => Surface::Torus { f, major: a + 1.3, minor: b },
                    _ => Surface::cone(f, a, 0.2 + b * 0.7),
                }
            };
            let (s, t) = (make(round % 5), make(round / 5 % 5));
            let mut found: Vec<f64> = Vec::new();
            assert!(on_surfaces(&s, &t, &mut |x| {
                let p = foot(&s, x);
                found.push(foot(&t, p).dist(p));
            }));
            for tip in tips(&s) {
                found.push(foot(&t, tip).dist(tip));
            }
            for tip in tips(&t) {
                found.push(foot(&s, tip).dist(tip));
            }
            // Places where no neighbour is closer.
            const N: usize = 40;
            let all = spread(&s, N);
            let d: Vec<f64> = all.iter().map(|a| foot(&t, a.2).dist(a.2)).collect();
            for i in 0..N * N {
                let (u, v) = (i / N, i % N);
                if v == 0 || v == N - 1 {
                    continue;
                }
                let around = [(u + 1) % N * N + v, (u + N - 1) % N * N + v, i + 1, i - 1];
                if around.iter().any(|&j| d[j] <= d[i]) {
                    continue;
                }
                let least = slide(&s, &t, all[i].2);
                let end = foot(&s, all[i].2).norm() > 25.0;
                if least > 1e-6 && !end {
                    let near = found.iter().map(|x| (x - least).abs()).fold(9.0, f64::min);
                    assert!(near < 1e-6, "{s:?}\n{t:?}\n{least} is not in {found:?}");
                    seen += 1;
                }
            }
        }
        assert!(seen > 60, "{seen}");
    }

    #[test]
    fn no_least_distance_from_a_circle_or_line_is_missed() {
        let mut r = Rng::new(41);
        let mut seen = 0;
        for round in 0..400 {
            let f = frame(&mut r, 6.0);
            let size = 0.5 + 3.0 * r.unit();
            let c = if round % 2 == 0 {
                Curve::Circle { f, r: size }
            } else {
                Curve::Line { o: f.o, d: f.z }
            };
            let g = frame(&mut r, 6.0);
            let (a, b) = (0.5 + 2.0 * r.unit(), 0.2 + r.unit());
            let gap: Box<dyn Fn(Point) -> f64>;
            let mut ends = SmallVec::new();
            let mut at = Params::new();
            if round % 3 == 0 {
                let e = if round % 4 < 2 {
                    Curve::Circle { f: g, r: a }
                } else {
                    Curve::Line { o: g.o, d: g.z }
                };
                assert!(on_curves(&c, &e, &mut at));
                gap = Box::new(move |p| e.eval(e.project(p, 0.0)).dist(p));
            } else {
                let s = match round / 3 % 4 {
                    0 => Surface::Sphere { f: g, r: a },
                    1 => Surface::Cylinder { f: g, r: a },
                    2 => Surface::Torus { f: g, major: a + 1.3, minor: b },
                    _ => Surface::cone(g, a, 0.2 + b * 0.7),
                };
                assert!(on_curve(&c, &s, &mut at));
                ends = tips(&s);
                gap = Box::new(move |p| foot(&s, p).dist(p));
            }
            let (lo, hi) = if round % 2 == 0 { (0.0, TAU) } else { (-20.0, 20.0) };
            let n = 4000;
            let t = |i: usize| lo + (hi - lo) * i as f64 / n as f64;
            let d = |t: f64| gap(c.eval(t));
            for i in 1..n {
                if d(t(i)) < d(t(i - 1)) && d(t(i)) <= d(t(i + 1)) && d(t(i)) > 0.05 {
                    let (mut x, mut y) = (t(i - 1), t(i + 1));
                    for _ in 0..60 {
                        let (p, q) = (x + (y - x) / 3.0, y - (y - x) / 3.0);
                        if d(p) < d(q) { y = q } else { x = p }
                    }
                    let least = d(x);
                    let near = at.iter().map(|&t| (d(t) - least).abs()).fold(9.0, f64::min);
                    // A tip is looked at apart.
                    let tip = ends.iter().any(|e| (e.dist(c.eval(x)) - least).abs() < 1e-9);
                    assert!(near < 1e-7 || tip, "{c:?} {round}: {least}, {near}, {at:?}");
                    seen += 1;
                }
            }
        }
        assert!(seen > 300, "{seen}");
    }
}
