//! Pieces of curves in the picture, and where two of them meet.

use super::eye::Eye;
use super::rim::Path;
use crate::TOL;
use crate::geom::curve::trig_turning_params;
use crate::geom::{Curve, Surface};
use crate::math::poly::{
    Params, find_root, find_root_to, nodes, turning_points, turning_points_of,
};
use crate::math::vec::vec2;
use crate::math::{Aabb, Vec2, Vec3, acos, atan2, sin_cos, wrap_angle};
use smallvec::SmallVec;
use std::f64::consts::{PI, TAU};

/// Curves whose heights differ by less than this where their pictures cross are taken
/// to meet. Then nothing is concluded from the crossing, and the line is looked at anew
/// behind it. So a value that is too large costs time and nothing else.
const LEVEL: f64 = 100.0 * TOL;

/// How a piece looks in the picture. Points of the picture have the height above it as
/// `z`.
#[derive(Clone, Debug)]
pub(super) enum Form {
    /// `o + t d`
    Line { o: Vec3, d: Vec3 },
    /// Half of a circle or ellipse whose plane stands along the view, `c + u cos t + v
    /// sin t`. In the picture it is `c + dir * a * cos(t - mid)`.
    Flat { c: Vec3, u: Vec3, v: Vec3, dir: Vec2, a: f64, mid: f64, back: bool },
    /// `c + u cos t + v sin t`, and the matrix that turns the picture of it into a unit
    /// circle.
    Round { c: Vec3, u: Vec3, v: Vec3, inv: [Vec2; 2], ccw: bool, minor: f64 },
    /// Any other curve, so short that it turns little.
    Free {
        path: Path,
        eye: Eye,
        ends: [Vec2; 2],
        dirs: [Vec2; 2],
        spread: f64,
        thick: f64,
        /// A cubic that is close to the picture of it, and how far off it is at most.
        cubic: [Vec2; 4],
        off: f64,
        /// Its direction, if the picture of it is straight. This is common, because a view
        /// along an axis sees many planes from the side.
        line: Option<Vec2>,
        /// The circle that the picture of it is on, for a curve on a cylinder that is seen
        /// along its axis.
        disc: Option<Disc>,
        /// The parameters at the ends, and the points there. They are asked for often, and
        /// each takes a search.
        span: [f64; 2],
        tips: [Vec3; 2],
        hull: Aabb,
    },
}

/// A circle in the picture.
#[derive(Clone, Copy, Debug)]
pub(super) struct Disc {
    pub c: Vec2,
    pub r: f64,
    /// Whether the piece runs around it against the clock.
    pub ccw: bool,
}

/// Whether a curve lies in a plane that stands along the view, so that its picture is
/// straight.
pub(super) fn from_side(path: &Path, eye: &Eye) -> bool {
    let Path::Curve(Curve::Section(s)) = path else { return false };
    let size = s.nodes.iter().map(|n| n.p.dist(s.nodes[0].p)).fold(0.0, f64::max);
    [&s.a, &s.b].into_iter().any(|s| match s {
        Surface::Plane(f) => f.z.dot(eye.w).abs() * size <= 1e-3 * TOL,
        _ => false,
    })
}

impl Disc {
    /// The circle on which the picture of a curve through `p` with the direction `d` is.
    fn below(path: &Path, eye: &Eye, p: Vec3, d: Vec3) -> Option<Disc> {
        let Path::Curve(Curve::Section(s)) = path else { return None };
        [&s.a, &s.b].into_iter().find_map(|s| {
            let Surface::Cylinder { f, r } = s else { return None };
            let (o, axis) = (eye.to(f.o), eye.dir(f.z) / eye.scale);
            // As far as the curve is from the origin of the cylinder, the axis moves by less
            // than a thousandth of the tolerance.
            let far = p.dist(o) + r * eye.scale;
            let c = flat(o);
            let ccw = (flat(p) - c).cross(flat(d)) > 0.0;
            (flat(axis).norm() * far <= 1e-3 * TOL).then_some(Disc { c, r: r * eye.scale, ccw })
        })
    }
    fn is(&self, o: &Disc) -> bool {
        (self.c - o.c).norm() + (self.r - o.r).abs() <= 0.1 * TOL
    }
}

/// A piece of a line of the drawing. It has no cusp and no corner inside.
#[derive(Clone, Debug)]
pub(super) struct Arc {
    /// The curve that it is a part of.
    pub source: u32,
    pub t0: f64,
    pub t1: f64,
    pub form: Form,
    /// Around the picture of it, with the heights as `z`.
    pub bbox: Aabb,
    /// Sheets of the front that begin here, to the left and to the right.
    pub front: [i8; 2],
    /// The faces that meet here, by their number among all faces.
    pub faces: [u32; 2],
    /// Whether the next piece goes on smoothly and with the same sheets.
    pub goes_on: bool,
}

fn flat(p: Vec3) -> Vec2 {
    vec2(p.x, p.y)
}
fn unit(d: Vec2) -> Option<Vec2> {
    let l = d.norm();
    (l > 1e-300).then(|| vec2(d.x / l, d.y / l))
}
/// The angle from `a` to `b` in `[-π, π]`.
fn angle(a: Vec2, b: Vec2) -> f64 {
    atan2(a.cross(b), a.dot(b))
}

/// Forms of a curve between two parameters, with their ranges. The flag says that the
/// piece goes on into the next one without a cusp between them.
pub(super) fn cut(path: &Path, eye: &Eye, t0: f64, t1: f64, out: &mut Vec<(f64, f64, Form, bool)>) {
    let round = match path {
        Path::Curve(Curve::Circle { f, r }) => {
            conic(eye.to(f.o), eye.dir(f.x) * *r, eye.dir(f.y) * *r, t0, t1, out)
        }
        Path::Curve(Curve::Ellipse { f, a, b }) => {
            conic(eye.to(f.o), eye.dir(f.x) * *a, eye.dir(f.y) * *b, t0, t1, out)
        }
        _ => false,
    };
    if round {
        return;
    }
    match path {
        Path::Curve(Curve::Line { o, d }) => {
            let (o, d) = (eye.to(*o), eye.dir(*d));
            if flat(d).norm() * (t1 - t0) > TOL {
                out.push((t0, t1, Form::Line { o, d }, false));
            }
        }
        _ => free(path, eye, t0, t1, out),
    }
}

/// The half axes of the picture of `u cos t + v sin t`: the longer one, the parameter
/// where it is reached, and the shorter one.
pub(super) fn axes(u: Vec2, v: Vec2) -> (Vec2, f64, Vec2) {
    let mid = 0.5 * atan2(2.0 * u.dot(v), u.dot(u) - v.dot(v));
    let (s, c) = sin_cos(mid);
    (u * c + v * s, mid, v * c - u * s)
}

/// An ellipse whose axes differ by more than this factor is cut into short pieces like any
/// other curve. Its two long sides are so close together that a distance from the whole
/// ellipse does not tell one from the other.
const THIN: f64 = 0.02;

/// Forms of a circle or ellipse. False when it has to be cut like other curves.
fn conic(
    c: Vec3,
    u: Vec3,
    v: Vec3,
    t0: f64,
    t1: f64,
    out: &mut Vec<(f64, f64, Form, bool)>,
) -> bool {
    let (long, mid, short) = axes(flat(u), flat(v));
    let (a, b) = (long.norm(), short.norm());
    if a <= TOL {
        return true;
    }
    if b > 0.5 * TOL {
        if b < THIN * a {
            return false;
        }
        let det = flat(u).cross(flat(v));
        let inv = [vec2(v.y, -v.x) / det, vec2(-u.y, u.x) / det];
        out.push((t0, t1, Form::Round { c, u, v, inv, ccw: det > 0.0, minor: b }, false));
        return true;
    }
    // Seen from the side it runs to and fro on a line.
    let dir = long / a;
    let first = wrap_angle(mid, t0);
    let mut at = t0;
    let mut stop = if first - PI > t0 { first - PI } else { first };
    loop {
        let end = if stop >= t1 - 1e-12 { t1 } else { stop };
        if end - at > 1e-12 {
            // On a half where the angle to `mid` goes from -π to 0 it runs along `dir`.
            let m = wrap_angle(0.5 * (at + end) - mid, -PI);
            let back = m > 0.0;
            let far = |t: f64| a * sin_cos(t - mid).1;
            if (far(at) - far(end)).abs() > TOL {
                out.push((at, end, Form::Flat { c, u, v, dir, a, mid, back }, false));
            }
        }
        if end == t1 {
            return true;
        }
        at = end;
        stop += PI;
    }
}

/// Whether a curve turns so little between two directions that its picture has no cusp in
/// between. Far from the direction of view more turning does no harm.
fn little(u: Vec3, v: Vec3, turn: f64) -> bool {
    let calm = |d: Vec3| flat(d).norm() > 0.5 * d.norm();
    let a = u.angle(v);
    a < turn || a < 0.7 && calm(u) && calm(v)
}

fn free(path: &Path, eye: &Eye, t0: f64, t1: f64, out: &mut Vec<(f64, f64, Form, bool)>) {
    // The path may have many more cuts than it needs. Take stretches together that turn
    // little as a whole.
    let cuts = path.cuts(t0, t1);
    let dirs: SmallVec<[Option<(Vec2, Vec3)>; 32]> = cuts
        .iter()
        .map(|t| {
            let d = eye.dir(path.rough(*t).1);
            unit(flat(d)).filter(|_| flat(d).norm() > 1e-6 * d.norm()).map(|w| (w, d))
        })
        .collect();
    let mut stack: SmallVec<[(f64, f64); 32]> = SmallVec::new();
    let mut i = 0;
    while i + 1 < cuts.len() {
        let mut j = i + 1;
        while j + 1 < cuts.len()
            && let (Some((a, u)), Some((b, v))) = (dirs[i], dirs[j + 1])
            && dirs[j].is_some_and(|(c, _)| angle(a, c).abs() < 0.15)
            && angle(a, b).abs() < 0.15
            && little(u, v, 0.15)
        {
            j += 1;
        }
        stack.push((cuts[i], cuts[j]));
        i = j;
    }
    stack.reverse();
    let size = |a: Vec3| 1.0 + a.norm();
    while let Some((a, b)) = stack.pop() {
        const AT: [f64; 5] = [0.02, 0.25, 0.5, 0.75, 0.98];
        let look: [(Vec3, Vec3); 5] = AT.map(|x| {
            // Exact, because everything that is said about the piece rests on these places.
            let (p, d) = path.d1(a + (b - a) * x);
            (eye.to(p), eye.dir(d))
        });
        let ways: SmallVec<[Vec2; 5]> = look
            .iter()
            .filter_map(|(_, d)| unit(flat(*d)).filter(|_| flat(*d).norm() > 1e-9 * d.norm()))
            .collect();
        let turns = look.iter().any(|(_, d)| !little(*d, look[2].1, 0.3));
        let bad = turns || ways.len() < 5 || ways.iter().any(|w| angle(ways[2], *w).abs() > 0.3);
        let (p, q) = (eye.to(path.eval(a)), eye.to(path.eval(b)));
        let long = p.dist(q);
        let wide = look.iter().map(|(m, _)| (flat(*m) - flat(p)).norm()).fold(0.0, f64::max);
        let wide = wide.max((flat(q) - flat(p)).norm());
        let point = wide <= 2.0 * TOL && !turns;
        if !point && bad && long > 10.0 * TOL && b - a > 1e-12 * (1.0 + a.abs()) {
            let m = 0.5 * (a + b);
            stack.push((m, b));
            stack.push((a, m));
            continue;
        }
        if point || long <= 1e-15 * size(p) || wide <= 2.0 * TOL {
            // It is seen as a point. If it is a short one, the picture turns back here.
            if let Some(l) = out.last_mut()
                && l.0 >= t0
            {
                l.3 = false;
            }
            continue;
        }
        if bad {
            // Short, and still with a turn or a place without a direction in it. A straight
            // piece takes the place of it.
            if let Some(l) = out.last_mut()
                && l.0 >= t0
            {
                l.3 = false;
            }
            let d = (q - p) / (b - a);
            out.push((a, b, Form::Line { o: p - d * a, d }, false));
            continue;
        }
        let spread = ways.iter().map(|w| angle(ways[2], *w).abs()).fold(0.0, f64::max);
        let ends = [flat(p), flat(q)];
        let way = |x: f64, k: usize| {
            let d = flat(eye.dir(path.d1(x).1));
            unit(d).filter(|w| angle(ways[2], *w).abs() < 0.6).unwrap_or(ways[k])
        };
        let dirs = [way(a, 0), way(b, 4)];
        let spread =
            1.5 * spread.max(angle(ways[2], dirs[0]).abs()).max(angle(ways[2], dirs[1]).abs());
        // How far the picture is from its chord.
        let thick = ends[0].lerp(ends[1], 0.0);
        let chord = vec2(ends[1].x - thick.x, ends[1].y - thick.y);
        let along = unit(chord).unwrap_or(ways[2]);
        let thick =
            look.iter().map(|(m, _)| along.cross(flat(*m) - ends[0]).abs()).fold(0.0, f64::max)
                * 1.5
                + 0.02 * chord.norm() * spread;
        // The cubic with these ends and directions. Its handles are as long as the speed says.
        let speed =
            |x: f64, k: usize| flat(look[k].1).norm().max(flat(eye.dir(path.rough(x).1)).norm());
        let third = (b - a) / 3.0;
        let long = chord.norm();
        let handle = |x: f64, k: usize| (speed(x, k) * third).clamp(0.1 * long, 0.6 * long);
        let cubic =
            [ends[0], ends[0] + dirs[0] * handle(a, 0), ends[1] - dirs[1] * handle(b, 4), ends[1]];
        let off = look
            .iter()
            .map(|(m, _)| {
                let x = foot(&cubic, flat(*m));
                (bezier(&cubic, x).0 - flat(*m)).norm()
            })
            .fold(0.0, f64::max);
        let line = (thick <= 1e-3 * TOL).then_some(along);
        let off = 2.0 * off + 1e-4 * thick + 1e-3 * TOL;
        let points = look.iter().map(|l| l.0).chain([p, q]);
        let hull = Aabb::from_points(points);
        let step = look.windows(2).map(|w| w[0].0.dist(w[1].0)).fold(0.0, f64::max);
        let form = Form::Free {
            path: path.clone(),
            eye: *eye,
            ends,
            dirs,
            spread: spread + 1e-6,
            thick,
            cubic,
            off,
            line,
            disc: Disc::below(path, eye, look[2].0, look[2].1),
            span: [a, b],
            tips: [p, q],
            // Between two places the curve cannot go far beyond them, as it turns little.
            hull: hull.grow(0.15 * step),
        };
        // Pieces that follow each other without a gap go on.
        if let Some(l) = out.last_mut()
            && l.0 >= t0
            && l.1 != a
        {
            l.3 = false;
        }
        out.push((a, b, form, true));
    }
    if let Some(l) = out.last_mut() {
        l.3 = false;
    }
}

/// Point and derivative of a cubic.
#[inline]
fn bezier(c: &[Vec2; 4], x: f64) -> (Vec2, Vec2) {
    let y = 1.0 - x;
    let (a, b, d) = (c[0] * y + c[1] * x, c[1] * y + c[2] * x, c[2] * y + c[3] * x);
    let (e, f) = (a * y + b * x, b * y + d * x);
    (e * y + f * x, (f - e) * 3.0)
}

/// The parameter in `[0, 1]` of the point of a cubic that is closest to `q`, for a cubic
/// that turns little.
#[inline]
fn foot(c: &[Vec2; 4], q: Vec2) -> f64 {
    let chord = c[3] - c[0];
    let mut x = ((q - c[0]).dot(chord) / chord.dot(chord).max(1e-300)).clamp(0.0, 1.0);
    for _ in 0..8 {
        let (p, d) = bezier(c, x);
        let next = (x + (q - p).dot(d) / d.dot(d).max(1e-300)).clamp(0.0, 1.0);
        if (next - x).abs() < 1e-7 {
            return next;
        }
        x = next;
    }
    x
}

impl Form {
    pub fn at(&self, t: f64) -> Vec3 {
        match self {
            Form::Line { o, d } => *o + *d * t,
            Form::Flat { c, u, v, .. } | Form::Round { c, u, v, .. } => {
                let (s, k) = sin_cos(t);
                *c + *u * k + *v * s
            }
            Form::Free { span, tips, .. } if t == span[0] => tips[0],
            Form::Free { span, tips, .. } if t == span[1] => tips[1],
            Form::Free { path, eye, .. } => eye.to(path.eval(t)),
        }
    }
    pub fn along(&self, t: f64) -> Vec3 {
        match self {
            Form::Line { d, .. } => *d,
            Form::Flat { u, v, .. } | Form::Round { u, v, .. } => {
                let (s, k) = sin_cos(t);
                *v * k - *u * s
            }
            Form::Free { path, eye, .. } => eye.dir(path.d1(t).1),
        }
    }
    /// The direction in the picture at `t`.
    fn way(&self, t: f64) -> Vec2 {
        match self {
            Form::Flat { dir, back, .. } => {
                if *back {
                    *dir * -1.0
                } else {
                    *dir
                }
            }
            _ => unit(flat(self.along(t))).unwrap_or_default(),
        }
    }
    pub fn is_straight(&self) -> bool {
        matches!(self, Form::Line { .. } | Form::Flat { .. })
    }
}

/// What two pieces have to do with each other in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Meet {
    /// The number of sheets in front changes by this much.
    Step(i8),
    /// Something happens that is not simply a crossing. Count anew after it.
    Stop,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Event {
    pub arc: u32,
    pub t: f64,
    pub what: Meet,
    /// The other piece.
    #[allow(dead_code)]
    pub by: u32,
}

/// A stretch where two pieces fall onto each other.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lap {
    pub arc: u32,
    pub other: u32,
    pub t0: f64,
    pub t1: f64,
    /// 1 when the other piece is closer to the viewer, -1 when it is farther away, and 0
    /// when both are the same in space.
    pub above: i8,
    /// They run in opposite directions.
    pub turned: bool,
}

#[derive(Default)]
pub(super) struct Found {
    pub events: Vec<Event>,
    pub laps: Vec<Lap>,
}

impl Arc {
    pub fn new(source: u32, t0: f64, t1: f64, form: Form) -> Arc {
        let mut a = Arc {
            source,
            t0,
            t1,
            bbox: Aabb::EMPTY,
            front: [0; 2],
            faces: [u32::MAX; 2],
            goes_on: false,
            form,
        };
        a.bbox = a.around();
        a
    }

    fn around(&self) -> Aabb {
        let mut b = Aabb::from_points([self.form.at(self.t0), self.form.at(self.t1)]);
        match &self.form {
            Form::Line { .. } => {}
            Form::Flat { c, u, v, .. } | Form::Round { c, u, v, .. } => {
                for i in 0..3 {
                    let t = wrap_angle(atan2(v[i], u[i]), self.t0);
                    for t in [t, wrap_angle(t + PI, self.t0)] {
                        if t < self.t1 {
                            let (s, k) = sin_cos(t);
                            b.add(*c + *u * k + *v * s);
                        }
                    }
                }
            }
            Form::Free { hull, .. } => b = *hull,
        }
        b.grow(TOL)
    }

    #[inline]
    pub fn at(&self, t: f64) -> Vec3 {
        self.form.at(t)
    }

    /// Whether the front begins or ends here, so that the piece can hide others.
    #[inline]
    pub fn hides(&self) -> bool {
        self.front[0] != self.front[1]
    }

    /// Signed distance from the piece in the picture, positive to its left, and the
    /// parameter of the closest point. Lines, circles and ellipses count as a whole.
    /// Other curves go on straight beyond their ends.
    pub fn near(&self, q: Vec2) -> (f64, f64) {
        self.near_at(q, &mut None)
    }

    /// The place of the piece closest to `q` in the picture, and the point there.
    pub fn above(&self, q: Vec2) -> (f64, Vec3) {
        let mut at = None;
        let s = self.near_at(q, &mut at).1;
        let t = s.clamp(self.t0, self.t1);
        (t, at.filter(|_| s == t).unwrap_or_else(|| self.at(t)))
    }

    /// The same as `near`, and the point of the piece there, if it is known.
    fn near_at(&self, q: Vec2, at: &mut Option<Vec3>) -> (f64, f64) {
        match &self.form {
            Form::Line { o, d } => {
                let (d, w) = (flat(*d), q - flat(*o));
                let l2 = d.dot(d);
                (d.cross(w) / l2.sqrt(), w.dot(d) / l2)
            }
            Form::Flat { c, dir, a, mid, back, .. } => {
                let w = q - flat(*c);
                let k = acos((w.dot(*dir) / a).clamp(-1.0, 1.0));
                let (side, t) = if *back { (-1.0, mid + k) } else { (1.0, mid - k) };
                let (t, over) = (self.wrap(t), w.dot(*dir).abs() - a);
                // Past the place where it turns back the parameter goes on as a length.
                let t = if over <= 0.0 {
                    t
                } else if (t - self.t1).abs() < 1e-9 {
                    self.t1 + over
                } else if (t - self.t0).abs() < 1e-9 {
                    self.t0 - over
                } else {
                    t
                };
                (side * dir.cross(w), t)
            }
            Form::Round { c, inv, .. } => {
                let w = q - flat(*c);
                (self.off(q), self.wrap(atan2(inv[1].dot(w), inv[0].dot(w))))
            }
            Form::Free { path, eye, ends, dirs, cubic, .. } => {
                let w = q - ends[0];
                if w.dot(dirs[0]) <= 0.0 {
                    return (dirs[0].cross(w), self.t0 + w.dot(dirs[0]));
                }
                let v = q - ends[1];
                if v.dot(dirs[1]) >= 0.0 {
                    return (dirs[1].cross(v), self.t1 + v.dot(dirs[1]));
                }
                let mut t = self.t0 + (self.t1 - self.t0) * foot(cubic, q);
                // The way along the piece to the foot of `q` changes its sign once.
                let (mut lo, mut hi) = (self.t0, self.t1);
                let mut out = (0.0, t);
                for k in 0..40 {
                    let (p, d) = path.d1(t);
                    let (p, d) = (eye.to(p), flat(eye.dir(d)));
                    *at = Some(p);
                    let p = flat(p);
                    let l = d.norm();
                    let w = q - p;
                    let way = w.dot(d) / l;
                    out = (d.cross(w) / l, t);
                    // Being off by a little along the piece changes the distance by the square.
                    let least = (1e-12 * (1.0 + p.x.abs().max(p.y.abs()))).max(1e-4 * TOL);
                    if way.abs() <= least || !way.is_finite() {
                        break;
                    }
                    if way > 0.0 {
                        lo = t
                    } else {
                        hi = t
                    }
                    let next = t + way / l;
                    let next =
                        if next > lo && next < hi && k < 12 { next } else { 0.5 * (lo + hi) };
                    if (next - t).abs() <= 1e-15 * (1.0 + t.abs()) {
                        break;
                    }
                    t = next;
                }
                out
            }
        }
    }

    /// The same distance without the parameter, which takes less time where the picture is
    /// straight.
    fn off(&self, q: Vec2) -> f64 {
        match &self.form {
            Form::Free { ends, line: Some(d), .. } => d.cross(q - ends[0]),
            Form::Free { disc: Some(d), .. } => {
                let out = (q - d.c).norm() - d.r;
                if d.ccw { -out } else { out }
            }
            Form::Round { c, inv, ccw, .. } => {
                let w = q - flat(*c);
                let (x, y) = (inv[0].dot(w), inv[1].dot(w));
                let g = inv[0] * x + inv[1] * y;
                let f = 0.5 * (x * x + y * y - 1.0) / g.norm().max(1e-300);
                if *ccw { -f } else { f }
            }
            Form::Flat { c, dir, back, .. } => {
                let side = dir.cross(q - flat(*c));
                if *back { -side } else { side }
            }
            _ => self.near(q).0,
        }
    }

    /// About the same as [`near`](Self::near), without the parameter, and how far off it can
    /// be.
    fn about(&self, q: Vec2) -> (f64, f64) {
        let Form::Free { ends, dirs, cubic, off, .. } = &self.form else {
            return (self.off(q), 0.0);
        };
        let w = q - ends[0];
        if w.dot(dirs[0]) <= 0.0 {
            return (dirs[0].cross(w), 0.0);
        }
        let v = q - ends[1];
        if v.dot(dirs[1]) >= 0.0 {
            return (dirs[1].cross(v), 0.0);
        }
        let (p, d) = bezier(cubic, foot(cubic, q));
        (d.cross(q - p) / d.norm().max(1e-300), *off)
    }

    /// Whether a point of a curve that this piece is also on lies between its ends, going by
    /// the cubic. `e` is how far off the point can be.
    fn beside(&self, (q, e): (Vec2, f64)) -> bool {
        let Form::Free { ends, dirs, off, .. } = &self.form else { return false };
        let inside = |k: usize, way: f64| (q - ends[k]).dot(dirs[k]) * way > e + 10.0 * TOL;
        inside(0, 1.0) && inside(1, -1.0) && self.about(q).0.abs() <= e + off + TOL
    }

    /// About the point at `t`, and how far off it can be.
    fn about_at(&self, t: f64) -> (Vec2, f64) {
        match &self.form {
            Form::Free { cubic, off, .. } => {
                (bezier(cubic, (t - self.t0) / (self.t1 - self.t0)).0, *off)
            }
            _ => (flat(self.at(t)), 0.0),
        }
    }

    /// Whether a quick look proves that this piece stays on one side of the other one.
    /// `None` if it stays too close to tell or passes over.
    fn aside(&self, o: &Arc) -> bool {
        const N: usize = 8;
        let mut last: Option<(Vec2, f64)> = None;
        for k in 0..=N {
            let (p, e) = self.about_at(self.t0 + (self.t1 - self.t0) * k as f64 / N as f64);
            let (d, f) = o.about(p);
            let room = d.abs() - e - f - 10.0 * TOL;
            if let Some((q, r)) = last {
                // The way from one side to the other is as long as both distances.
                if d * r < 0.0 || room + r.abs() <= 1.1 * (p - q).norm() {
                    return false;
                }
            }
            if room <= 0.0 {
                return false;
            }
            last = Some((p, room.copysign(d)));
        }
        true
    }

    /// Brings an angle to where the piece is, if it is there at all.
    fn wrap(&self, t: f64) -> f64 {
        let t = wrap_angle(t, self.t0 - 1e-9);
        // A little before the start and just past the end are the same for a ring.
        if t > self.t1 && t - self.t1 > self.t0 + TAU - t { t - TAU } else { t }
    }

    /// The circle that the picture is on, if there is one.
    fn disc(&self) -> Option<Disc> {
        match &self.form {
            Form::Free { disc, .. } => *disc,
            Form::Round { c, u, v, ccw, .. } => {
                let (u, v) = (flat(*u), flat(*v));
                let r = u.norm();
                let even = (v.norm() - r).abs() <= 1e-3 * TOL && u.dot(v).abs() <= 1e-3 * TOL * r;
                even.then_some(Disc { c: flat(*c), r, ccw: *ccw })
            }
            _ => None,
        }
    }

    /// Whether the pictures of both pieces are on one line or one circle, so that they do
    /// nothing but share a stretch.
    fn together(&self, o: &Arc) -> bool {
        if let (Some(a), Some(b)) = (self.disc(), o.disc()) {
            return a.is(&b);
        }
        let Form::Free { line: Some(_), ends, .. } = &self.form else { return false };
        if !o.form.is_straight() && !matches!(o.form, Form::Free { line: Some(_), .. }) {
            return false;
        }
        ends.iter().all(|p| o.off(*p).abs() <= 0.1 * TOL)
    }

    fn is_round(&self) -> bool {
        matches!(self.form, Form::Round { .. })
    }

    /// Whether a parameter is on the piece, and the parameter moved onto it when it is
    /// past an end by less than the tolerance in the picture.
    fn clamp(&self, t: f64) -> Option<f64> {
        let c = t.clamp(self.t0, self.t1);
        if c == t {
            return Some(t);
        }
        let step = match &self.form {
            // Past its end the parameter of such a piece is a length.
            Form::Free { .. } | Form::Flat { .. } => (t - c).abs(),
            _ => (t - c).abs() * flat(self.form.along(c)).norm(),
        };
        (step <= TOL).then_some(c)
    }

    /// Bounds on the direction: the middle and how far it goes to both sides.
    fn cone(&self) -> Option<(Vec2, f64)> {
        match &self.form {
            Form::Line { .. } | Form::Flat { .. } => Some((self.form.way(self.t0), 0.0)),
            Form::Free { dirs, spread, .. } => {
                Some((unit(dirs[0] + dirs[1]).unwrap_or(dirs[0]), *spread))
            }
            Form::Round { .. } => None,
        }
    }

    /// Whether this piece stays clear of all of the whole curve of `o`, as far as a quick
    /// look can tell.
    fn clear_of(&self, o: &Arc) -> bool {
        let (c, h) = (self.bbox.center(), self.bbox.size() * 0.5);
        let (c, r) = (flat(c), vec2(h.x, h.y).norm() + 2.0 * TOL);
        match &o.form {
            Form::Line { .. } | Form::Flat { .. } => o.near(c).0.abs() > r,
            Form::Round { c: m, inv, minor, .. } => {
                let w = c - flat(*m);
                let rho = vec2(inv[0].dot(w), inv[1].dot(w)).norm();
                (rho - 1.0).abs() * minor > r
            }
            Form::Free { ends, thick, .. } => {
                let along = unit(ends[1] - ends[0]).unwrap_or_default();
                along.cross(c - ends[0]).abs() > r + thick
            }
        }
    }

    /// Whether a straight piece misses a box, seen across the piece.
    pub fn misses(&self, b: &Aabb) -> bool {
        if !self.form.is_straight() {
            return false;
        }
        let d = self.form.way(self.t0);
        let (c, h) = (b.center(), b.size() * 0.5);
        let o = self.bbox.center();
        let off = d.cross(flat(c) - flat(o)).abs();
        off > d.y.abs() * h.x + d.x.abs() * h.y + 2.0 * TOL
    }
}

/// Finds everything that two pieces have to do with each other. `i` and `j` are their
/// numbers.
pub(super) fn meet(arcs: &[Arc], i: u32, j: u32, out: &mut Found) {
    let (a, b) = (&arcs[i as usize], &arcs[j as usize]);
    if a.source == b.source && i.abs_diff(j) == 1 {
        let first = &arcs[i.min(j) as usize];
        if first.goes_on {
            return;
        }
    }
    let hides = a.hides() || b.hides();
    if a.form.is_straight() && b.form.is_straight() {
        return straight(arcs, i, j, hides, out);
    }
    // Follow the piece that takes longer to evaluate, and measure from the other one.
    let rank = |a: &Arc| match a.form {
        Form::Free { .. } => 2,
        Form::Round { .. } => 1,
        _ => 0,
    };
    if rank(a) < rank(b) {
        general(arcs, j, i, hides, out)
    } else {
        general(arcs, i, j, hides, out)
    }
}

fn straight(arcs: &[Arc], i: u32, j: u32, hides: bool, out: &mut Found) {
    let (a, b) = (&arcs[i as usize], &arcs[j as usize]);
    let (u, v) = (a.form.way(a.t0), b.form.way(b.t0));
    let sine = u.cross(v);
    if !hides && sine.abs() > 1e-3 {
        // Two lines at an angle share no stretch, and neither can hide the other. For
        // short pieces of less than a thousand tolerances this may miss a stretch
        // shorter than the tolerance.
        return;
    }
    let ends = |x: &Arc| [flat(x.at(x.t0)), flat(x.at(x.t1))];
    let ([a0, a1], [b0, b1]) = (ends(a), ends(b));
    let (p0, p1) = (v.cross(a0 - b0), v.cross(a1 - b0));
    let (q0, q1) = (u.cross(b0 - a0), u.cross(b1 - a0));
    let apart = |x: f64, y: f64| x > TOL && y > TOL || x < -TOL && y < -TOL;
    if apart(p0, p1) || apart(q0, q1) {
        return;
    }
    if sine.abs() < 1e-3 {
        // The stretch of the first line next to the second one.
        let long = (a1 - a0).dot(u);
        let (s0, s1) = ((b0 - a0).dot(u), (b1 - a0).dot(u));
        let (lo, hi) = (s0.min(s1).max(0.0), s0.max(s1).min(long));
        let off = |s: f64| v.cross(a0 + u * s - b0).abs();
        if hi - lo > 2.0 * TOL && off(lo) <= TOL && off(hi) <= TOL {
            let on = |x: &Arc, s: f64, end: [Vec2; 2]| {
                let p = a0 + u * s;
                if p.x == end[0].x && p.y == end[0].y {
                    return x.t0;
                }
                x.near(p).1.clamp(x.t0, x.t1)
            };
            let (t0, t1) = (on(a, lo, [a0, a1]), on(a, hi, [a0, a1]));
            return lap(arcs, i, j, t0, t1, out);
        }
    }
    if !hides {
        return;
    }
    let mut touched = false;
    let mut touch = |x: &Arc, id: u32, p: Vec2, d: f64, by: &Arc| {
        if d.abs() <= TOL
            && let Some(t) = x.clamp(x.near(p).1)
            && flat(x.at(t)).dist2(p) <= 4.0 * TOL * TOL
        {
            touched = true;
            if by.hides() {
                out.events.push(Event {
                    arc: id,
                    t,
                    what: Meet::Stop,
                    by: if id == i { j } else { i },
                });
            }
        }
    };
    touch(a, i, b0, q0, b);
    touch(a, i, b1, q1, b);
    touch(b, j, a0, p0, a);
    touch(b, j, a1, p1, a);
    if touched || (p0 > 0.0) == (p1 > 0.0) || (q0 > 0.0) == (q1 > 0.0) {
        return;
    }
    let p = a0 + (a1 - a0) * (p0 / (p0 - p1));
    let (t, s) = (a.near(p).1.clamp(a.t0, a.t1), b.near(p).1.clamp(b.t0, b.t1));
    cross(arcs, i, j, t, s, p0 > 0.0, out);
}

trait Far {
    fn dist2(self, o: Self) -> f64;
}
impl Far for Vec2 {
    fn dist2(self, o: Vec2) -> f64 {
        let d = self - o;
        d.dot(d)
    }
}

/// A proper crossing. `from_left` when the first piece comes from the left side of the
/// second one.
fn cross(arcs: &[Arc], i: u32, j: u32, t: f64, s: f64, from_left: bool, out: &mut Found) {
    let (a, b) = (&arcs[i as usize], &arcs[j as usize]);
    let gap = b.at(s).z - a.at(t).z;
    let mut add = |arc: u32, t: f64, what: Meet| {
        out.events.push(Event { arc, t, what, by: if arc == i { j } else { i } })
    };
    if gap.abs() <= LEVEL {
        if b.hides() {
            add(i, t, Meet::Stop);
        }
        if a.hides() {
            add(j, s, Meet::Stop);
        }
        return;
    }
    // Going from left to right, the sheets on the left are lost.
    let gain = |o: &Arc, from_left: bool| {
        if from_left { o.front[1] - o.front[0] } else { o.front[0] - o.front[1] }
    };
    if gap > 0.0 && b.hides() {
        add(i, t, Meet::Step(gain(b, from_left)));
    }
    if gap < 0.0 && a.hides() {
        add(j, s, Meet::Step(gain(a, !from_left)));
    }
}

fn general(arcs: &[Arc], i: u32, j: u32, hides: bool, out: &mut Found) {
    let (a, b) = (&arcs[i as usize], &arcs[j as usize]);
    if a.clear_of(b) || b.clear_of(a) {
        return;
    }
    // At an angle everywhere they cross once at most.
    let steady = match (a.cone(), b.cone()) {
        (Some((u, x)), Some((v, y))) => {
            let turn = angle(u, v).abs();
            turn.min(PI - turn) > x + y + 0.05
        }
        _ => false,
    };
    let together = !steady && a.together(b);
    if steady && !hides || !together && matches!(a.form, Form::Free { .. }) && a.aside(b) {
        return;
    }
    let ends = |x: &Arc| {
        let ring = x.is_round() && x.t1 - x.t0 >= TAU - 1e-9;
        (if ring { 0 } else { 2 }, [x.t0, x.t1])
    };
    // Ends of one piece on the other.
    let mut stops: SmallVec<[(f64, Vec2); 4]> = SmallVec::new();
    let mut cuts: SmallVec<[f64; 24]> = SmallVec::new();
    cuts.push(a.t0);
    let near = |x: &Arc, p: Vec2| {
        let b = x.bbox;
        p.x >= b.min.x - TOL && p.x <= b.max.x + TOL && p.y >= b.min.y - TOL && p.y <= b.max.y + TOL
    };
    let (count, ts) = ends(b);
    for s in &ts[..count] {
        let p = flat(b.at(*s));
        if !near(a, p) {
            continue;
        }
        let (d, t) = a.near(p);
        if d.abs() <= TOL
            && let Some(t) = a.clamp(t)
            && flat(a.at(t)).dist2(p) <= 4.0 * TOL * TOL
        {
            stops.push((t, p));
            cuts.push(t);
            if b.hides() {
                out.events.push(Event { arc: i, t, what: Meet::Stop, by: j });
            }
        }
    }
    let (count, ts) = ends(a);
    for t in &ts[..count] {
        let p = flat(a.at(*t));
        if !near(b, p) {
            continue;
        }
        let (d, s) = b.near(p);
        if d.abs() <= TOL
            && let Some(s) = b.clamp(s)
            && flat(b.at(s)).dist2(p) <= 4.0 * TOL * TOL
        {
            stops.push((*t, p));
            if a.hides() {
                out.events.push(Event { arc: j, t: s, what: Meet::Stop, by: i });
            }
        }
    }
    let g = |t: f64| b.off(flat(a.at(t)));
    let mut turning = Params::new();
    if !steady && !together {
        // Two pieces that turn little and agree in several places run together. This is
        // common, and following their distance would take long.
        cuts.sort_unstable_by(f64::total_cmp);
        cuts.push(a.t1);
        let free = matches!(a.form, Form::Free { .. });
        for w in cuts.windows(2) {
            let same = |x: f64| g(w[0] + (w[1] - w[0]) * x).abs() <= 0.5 * TOL;
            if w[1] <= w[0] || free && [0.5, 0.17, 0.83, 0.31, 0.69].into_iter().all(same) {
                continue;
            }
            turns(a, b, (w[0], w[1]), &g, &mut turning);
        }
        cuts.pop();
    }
    cuts.extend(turning.iter().copied().filter(|t| *t > a.t0 && *t < a.t1));
    cuts.push(a.t1);
    cuts.sort_unstable_by(f64::total_cmp);
    let values: SmallVec<[f64; 24]> =
        cuts.iter().map(|t| if together { 0.0 } else { g(*t) }).collect();
    // A stretch on the other piece, as far as it is known.
    let mut run: Option<(f64, f64)> = None;
    for k in 1..cuts.len() {
        let ((t0, g0), (t1, g1)) = ((cuts[k - 1], values[k - 1]), (cuts[k], values[k]));
        if t1 <= t0 {
            continue;
        }
        let mid = 0.5 * (t0 + t1);
        if together && b.beside(a.about_at(mid)) {
            run = match run {
                Some((x, y)) if y == t0 => Some((x, t1)),
                _ => Some((t0, t1)),
            };
            continue;
        }
        if g0.abs() <= TOL && g1.abs() <= TOL {
            let (d, s) = b.near(flat(a.at(mid)));
            if d.abs() <= TOL && s >= b.t0 && s <= b.t1 {
                run = match run {
                    Some((x, y)) if y == t0 => Some((x, t1)),
                    old => {
                        if let Some((x, y)) = old {
                            lap(arcs, i, j, x, y, out);
                        }
                        Some((t0, t1))
                    }
                };
                continue;
            }
        }
        if !hides || (g0 > 0.0) == (g1 > 0.0) {
            continue;
        }
        let t = find_root_to(g, t0, g0, t1, g1, 1e-15 * (1.0 + t0.abs()));
        let p = flat(a.at(t));
        let s = b.near(p).1;
        let sine = a.form.way(t).cross(b.form.way(s.clamp(b.t0, b.t1))).abs();
        if stops.iter().any(|(_, q)| p.dist2(*q).sqrt() * sine <= 2.0 * TOL) {
            // It belongs to the end that is close by.
            if b.hides() {
                out.events.push(Event { arc: i, t, what: Meet::Stop, by: j });
            }
            if a.hides() {
                out.events.push(Event { arc: j, t: s.clamp(b.t0, b.t1), what: Meet::Stop, by: i });
            }
        } else if s >= b.t0 && s <= b.t1 {
            cross(arcs, i, j, t, s, g0 > 0.0, out);
        }
    }
    if let Some((x, y)) = run {
        lap(arcs, i, j, x, y, out);
    }
}

/// Places between which the distance of `a` from `b` only rises or only falls.
fn turns(a: &Arc, b: &Arc, (t0, t1): (f64, f64), g: &impl Fn(f64) -> f64, out: &mut Params) {
    if let Form::Round { c, u, v, .. } = &a.form {
        // Distances of a circle from a line are a cos t + b sin t + c. Its square distance
        // from the centre of a circle in a parallel plane is, too.
        let mut value: Box<dyn Fn(f64) -> f64> = Box::new(|t| g(t));
        let mut degree = 1;
        if let Form::Round { c: m, inv, .. } = &b.form {
            let (inv, m, form) = (*inv, flat(*m), &a.form);
            let turn = move |d: Vec2| vec2(inv[0].dot(d), inv[1].dot(d));
            let (x, y) = (turn(flat(*u)), turn(flat(*v)));
            let (lx, ly) = (x.dot(x), y.dot(y));
            let alike = x.dot(y).abs().max((lx - ly).abs()) <= 1e-12 * (lx + ly);
            if alike {
                let o = turn(flat(*c) - m);
                if o.norm() < 1e-9 {
                    // The same centre: they fall together or do not meet.
                    return out.push(t0 + 0.4831 * (t1 - t0));
                }
            } else {
                degree = 2;
            }
            value = Box::new(move |t| {
                let w = turn(flat(form.at(t)) - m);
                w.dot(w)
            });
        }
        if degree == 1 {
            let [p, q, r] = [0.0, 0.5 * PI, PI].map(&value);
            let k = 0.5 * (p + r);
            let mut t = wrap_angle(atan2(q - k, p - k), t0);
            if t - PI > t0 {
                t -= PI;
            }
            while t < t1 {
                out.push(t);
                t += PI;
            }
        } else {
            trig_turning_params(value, 2, t0, t1, 1e-15, out);
        }
        return;
    }
    // Follow the cubics first. Only where they come close to each other does it matter
    // what they leave out.
    let rough = |t: f64| b.about(a.about_at(t).0).0;
    let size = vec2(a.bbox.size().x, a.bbox.size().y).norm();
    let off = a.about_at(a.t0).1 + b.about(flat(a.at(a.t0))).1;
    let off = match &b.form {
        Form::Free { off: o, .. } => a.about_at(a.t0).1 + o,
        _ => off,
    };
    let mut quick = Params::new();
    turns_near(&rough, t0, t1, 1e-6 * size, 0, &mut quick);
    if quick.iter().all(|t| rough(*t).abs() > 4.0 * off + 1e-5 * size + 10.0 * TOL) {
        return out.extend(quick);
    }
    turns_near(g, t0, t1, 0.01 * TOL, 0, out);
}

/// Turning points of a distance, like [`turning_points_of`], but only where it comes near
/// zero. Elsewhere they decide nothing.
fn turns_near(g: &impl Fn(f64) -> f64, a: f64, b: f64, err: f64, depth: u32, out: &mut Params) {
    const N: usize = 8;
    let xs = nodes(N);
    let v: [f64; N + 1] = std::array::from_fn(|i| g(a + (b - a) * xs[i]));
    let (lo, hi) =
        v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| (r.0.min(*x), r.1.max(*x)));
    if lo > hi - lo + 10.0 * TOL || -hi > hi - lo + 10.0 * TOL {
        return;
    }
    // The polynomial through these values, at the points of Chebyshev.
    let model = |x: f64| {
        let (mut num, mut den) = (0.0, 0.0);
        for i in 0..=N {
            let half = if i == 0 || i == N { 0.5 } else { 1.0 };
            let k = if i % 2 == 0 { half } else { -half } / (x - xs[i]);
            num += k * v[i];
            den += k;
        }
        num / den
    };
    let fits = [0.0903, 0.4371, 0.8237]
        .iter()
        .all(|&x| (model(x) - g(a + (b - a) * x)).abs() <= err.max(1e-3 * lo.abs().min(hi.abs())));
    if fits || depth >= 14 {
        return turning_points(&v, err, |x| out.push(a + (b - a) * x));
    }
    let m = 0.5 * (a + b);
    turns_near(g, a, m, err, depth + 1, out);
    out.push(m);
    turns_near(g, m, b, err, depth + 1, out);
}

/// Notes that `i` runs along `j` from `t0` to `t1`, cut where one passes over the other.
fn lap(arcs: &[Arc], i: u32, j: u32, t0: f64, t1: f64, out: &mut Found) {
    let (a, b) = (&arcs[i as usize], &arcs[j as usize]);
    let on = |t: f64| b.near(flat(a.at(t))).1.clamp(b.t0, b.t1);
    if flat(a.at(t0)).dist2(flat(a.at(t1))) <= 4.0 * TOL * TOL && t1 - t0 < 1.0 {
        return;
    }
    let mid = 0.5 * (t0 + t1);
    let turned = match (a.disc(), b.disc()) {
        (Some(x), Some(y)) => x.ccw != y.ccw,
        _ => a.form.way(mid).dot(b.form.way(on(mid))) < 0.0,
    };
    let gap = |t: f64| {
        let p = a.at(t);
        b.above(flat(p)).1.z - p.z
    };
    let mut cuts: SmallVec<[f64; 8]> = SmallVec::new();
    cuts.push(t0);
    let both = matches!((&a.form, &b.form), (Form::Line { .. }, Form::Line { .. }));
    let small = 10.0 * TOL;
    // Lines that meet at a corner have the same height at one end. That is no reason to
    // follow the heights, if one line is above the other from there on.
    let (low, high) = (b.bbox.min.z - a.bbox.max.z, b.bbox.max.z - a.bbox.min.z);
    let look = if low > small {
        [low; 7]
    } else if high < -small {
        [high; 7]
    } else {
        [0.5, 0.25, 0.75, 0.03, 0.97, 0.0, 1.0].map(|x| gap(t0 + (t1 - t0) * x))
    };
    let side = look[0].signum();
    let steady =
        look[..3].iter().all(|h| h * side > small) && look[3..].iter().all(|h| h * side >= -small);
    let level = look.iter().all(|h| h.abs() <= small);
    if !steady && !level {
        let mut turning = Params::new();
        if !both {
            turning_points_of(&gap, t0, t1, TOL, &mut turning);
        }
        turning.push(t1);
        turning.sort_unstable_by(f64::total_cmp);
        let mut last = (t0, gap(t0));
        for t in turning.into_iter().filter(|t| *t > t0 && *t <= t1) {
            let h = gap(t);
            if last.1 > small && h < -small || last.1 < -small && h > small {
                cuts.push(find_root(gap, last.0, last.1, t, h));
            } else if last.1.abs() <= small && h.abs() > small && last.0 > t0 {
                cuts.push(last.0);
            }
            last = (t, h);
        }
    }
    cuts.push(t1);
    for w in cuts.windows(2) {
        if w[1] <= w[0] {
            continue;
        }
        let h = if low > small || high < -small { look[0] } else { gap(0.5 * (w[0] + w[1])) };
        let above = if h > small {
            1
        } else if h < -small {
            -1
        } else {
            0
        };
        let (s0, s1) = (on(w[0]), on(w[1]));
        let (mut s0, mut s1) = if turned { (s1, s0) } else { (s0, s1) };
        if s1 <= s0 {
            // A whole ring, or one that goes on over the start of the other ring.
            if !b.is_round() {
                continue;
            }
            if b.t1 - b.t0 >= TAU - 1e-9 {
                let mut add = |t0: f64, t1: f64| {
                    if t1 - t0 > 1e-9 {
                        out.laps.push(Lap { arc: j, other: i, t0, t1, above: -above, turned });
                    }
                };
                if s0 - s1 > 1e-9 {
                    add(b.t0, s1);
                    add(s0, b.t1);
                } else {
                    add(b.t0, b.t1);
                }
                out.laps.push(Lap { arc: i, other: j, t0: w[0], t1: w[1], above, turned });
                continue;
            }
            std::mem::swap(&mut s0, &mut s1);
        }
        out.laps.push(Lap { arc: i, other: j, t0: w[0], t1: w[1], above, turned });
        out.laps.push(Lap { arc: j, other: i, t0: s0, t1: s1, above: -above, turned });
    }
}
