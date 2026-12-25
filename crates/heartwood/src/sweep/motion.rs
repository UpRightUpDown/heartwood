//! Sections that move through space, as polynomials.
//!
//! The point `(x, y)` of a profile is at `O(t) + x A(t) + y B(t)`. A straight
//! motion, a shift along any curve and a turn are exact in this form, if the
//! three have a common weight. The other motions are made of pieces of degree
//! seven that come as close as asked:
//!
//! * Along a curve `A` and `B` stay square to the path. Their sizes, the angles
//!   between them and the path, and the speed at which they turn about it are
//!   polynomials themselves, so their coefficients bound how far off they are. This
//!   holds for each piece by itself. The next piece goes on from where the last one
//!   ended.
//! * Along a helix all three turn about an axis, and the remainder of the
//!   interpolation of a sine is known.

use super::bern::{Poly, Way, mul, plus, size};
use super::carrier::point;
use super::profile::Segment;
use super::rate;
use crate::geom::nurbs::Hom;
use crate::mass::Rule;
use crate::math::{Frame, Point, Vec2, Vec3, powf, sin_cos};
use smallvec::{SmallVec, smallvec};
use std::sync::OnceLock;

/// How the profile turns while it goes along a path.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Turning {
    /// It stays square to the path and does not turn about it. Around a closed
    /// path it may arrive turned. What is missing is then spread evenly over the
    /// length.
    #[default]
    Least,
    /// It stays square to the path and keeps its angle to this direction, like a
    /// road that must not bank. The path must not run along the direction.
    Upright(Vec3),
    /// It does not turn at all, so it needs not be square to the path.
    Fixed,
}

/// Degree of a piece. Eight conditions fix it: the points and slopes at both ends
/// and four points on the way.
const DEGREE: usize = 7;

/// Where those four points are. The largest value of the product of the distances
/// from all eight is then as small as it can be, which is [`REST`].
const INNER: [f64; 4] = [0.18645, 0.390283, 0.609717, 0.81355];
const REST: f64 = 7.4e-5;

/// One piece of a motion, over a range of length `long` of the parameter.
#[derive(Clone, Debug)]
pub(super) struct Stretch {
    /// These three are multiplied by the weight.
    pub o: Way,
    pub a: Way,
    pub b: Way,
    pub w: Poly,
    pub long: f64,
}

/// The place of a section: its origin and the images of the unit vectors.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stand {
    pub o: Point,
    pub a: Vec3,
    pub b: Vec3,
}

impl Stretch {
    /// From one place to the other, evenly and straight.
    pub fn straight(from: &Stand, to: &Stand, long: f64) -> Stretch {
        let way = |x: Vec3, y: Vec3| Way(smallvec![x, y]);
        let (o, a, b) = (way(from.o, to.o), way(from.a, to.a), way(from.b, to.b));
        Stretch { o, a, b, w: smallvec![1.0; 2], long }
    }

    /// A turn about the unit vector `z` at `c` by at most half a turn.
    pub fn turn(s: &Stand, (c, z): (Point, Vec3), angle: f64) -> Stretch {
        let (sn, cs) = sin_cos(0.5 * angle);
        let way = |v: Vec3, by: f64| -> SmallVec<[Vec3; 10]> {
            let along = z * v.dot(z);
            let x = v - along;
            let y = z.cross(x) * by;
            // The control point in the middle lies further out.
            let mid = along * cs + x * cs + y * sn;
            let end = along + x * (cs * cs - sn * sn) + y * (2.0 * sn * cs);
            smallvec![v, mid, end]
        };
        let w: Poly = smallvec![1.0, cs, 1.0];
        let mut o = way(s.o - c, 1.0);
        o.iter_mut().zip(&w).for_each(|(p, &w)| *p += c * w);
        Stretch { o: Way(o), a: Way(way(s.a, 1.0)), b: Way(way(s.b, 1.0)), w, long: angle }
    }

    /// A shift along one piece of a curve.
    pub fn shift(net: &[Hom], (a, b): (Vec3, Vec3), long: f64) -> Stretch {
        let w: Poly = net.iter().map(|h| h[3]).collect();
        let by = |v: Vec3| Way(w.iter().map(|&w| v * w).collect());
        Stretch { o: path_of(net), a: by(a), b: by(b), w, long }
    }

    pub fn degree(&self) -> usize {
        self.w.len() - 1
    }

    /// Where the control point `i` of the way of a point of the profile is.
    pub fn at(&self, i: usize, p: Vec2) -> Point {
        (self.o.0[i] + self.a.0[i] * p.x + self.b.0[i] * p.y) / self.w[i]
    }

    /// Where the section is at the end.
    pub fn end(&self) -> Stand {
        let last = |way: &Way| way.0[self.degree()] / self.w[self.degree()];
        Stand { o: last(&self.o), a: last(&self.a), b: last(&self.b) }
    }

    /// The velocity of one of the three ways, times the square of the weight.
    pub fn velocity(&self, way: &Way) -> Way {
        if self.w.iter().all(|&w| w == 1.0) {
            return way.slope(1.0);
        }
        let n = self.degree() as f64;
        let dw: Poly = self.w.windows(2).map(|p| (p[1] - p[0]) * n).collect();
        way.slope(1.0).times(&self.w).plus(-1.0, &way.times(&dw))
    }

    /// Rows of control points for a row of points `(w x, w y, w)` in the plane of
    /// the profile.
    pub fn rows<'a>(&'a self, flat: &'a [[f64; 3]]) -> impl Iterator<Item = Vec<Hom>> + 'a {
        (0..self.w.len()).map(move |i| {
            let (o, a, b, w) = (self.o.0[i], self.a.0[i], self.b.0[i], self.w[i]);
            let at = |h: &[f64; 3]| {
                let p = o * h[2] + a * h[0] + b * h[1];
                [p.x, p.y, p.z, w * h[2]]
            };
            flat.iter().map(at).collect()
        })
    }

    /// Whether the whole profile moves forwards, out of the plane that it is in,
    /// all the way. Then no two sections close to each other meet. The weights
    /// must be one.
    pub fn forwards(&self, segs: &[Segment], reach: f64) -> bool {
        let n = self.a.cross(&self.b);
        let speed = |v: &Way| v.slope(1.0).dot(&n);
        let speeds = [speed(&self.o), speed(&self.a), speed(&self.b)];
        rate::all_positive(speeds, |d| support(segs, d), reach)
    }
}

/// How far a profile reaches along `d`, times the length of `d`.
pub(super) fn support(segs: &[Segment], d: Vec2) -> f64 {
    if d == Vec2::default() {
        return 0.0;
    }
    segs.iter().map(|s| s.farthest(d).dot(d)).fold(f64::NEG_INFINITY, f64::max)
}

/// The piece of degree seven through the points at the ends and at [`INNER`], with
/// the given slopes by the fraction of the range.
fn through(points: &[Vec3; 6], slopes: [Vec3; 2]) -> Way {
    // The four coefficients in the middle from the points on the way.
    static SOLVE: OnceLock<[[f64; 4]; 4]> = OnceLock::new();
    let solve = SOLVE.get_or_init(|| {
        inverse(INNER.map(|x| {
            let b = weights(x);
            [b[2], b[3], b[4], b[5]]
        }))
    });
    let n = DEGREE as f64;
    let mut c = [points[0]; 8];
    c[7] = points[5];
    (c[1], c[6]) = (c[0] + slopes[0] / n, c[7] - slopes[1] / n);
    // Differences from the first point keep all digits.
    let left: [Vec3; 4] = std::array::from_fn(|i| {
        let b = weights(INNER[i]);
        [1, 6, 7].iter().fold(points[i + 1] - c[0], |s, &k| s - (c[k] - c[0]) * b[k])
    });
    for i in 0..4 {
        c[2 + i] = (0..4).fold(c[0], |s, j| s + left[j] * solve[i][j]);
    }
    Way(SmallVec::from_slice(&c))
}

/// The Bernstein polynomials of degree seven.
fn weights(x: f64) -> [f64; 8] {
    const CHOOSE: [f64; 8] = [1.0, 7.0, 21.0, 35.0, 35.0, 21.0, 7.0, 1.0];
    let power = |x: f64, n: usize| (0..n).fold(1.0, |p, _| p * x);
    std::array::from_fn(|k| CHOOSE[k] * power(x, k) * power(1.0 - x, 7 - k))
}

fn inverse(m: [[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut m = m;
    let mut out: [[f64; 4]; 4] =
        std::array::from_fn(|i| std::array::from_fn(|j| f64::from(i == j)));
    for i in 0..4 {
        let best = (i..4).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs())).unwrap_or(i);
        m.swap(i, best);
        out.swap(i, best);
        let k = 1.0 / m[i][i];
        (m[i], out[i]) = (m[i].map(|x| x * k), out[i].map(|x| x * k));
        for r in (0..4).filter(|&r| r != i) {
            let f = m[r][i];
            for c in 0..4 {
                m[r][c] -= f * m[i][c];
                out[r][c] -= f * out[i][c];
            }
        }
    }
    out
}

// ---------------------------------------------------------------------- screws

/// Number of pieces for a turn by `angle` that moves points at most `reach` from
/// the axis, with an error below `tol`.
pub(super) fn pieces_of_turn(angle: f64, reach: f64, tol: f64) -> usize {
    // All derivatives by the angle are as long as the radius.
    let most = powf(tol * 40320.0 / (REST * reach), 0.125).min(1.5);
    (angle.abs() / most).ceil().max(1.0) as usize
}

/// A motion that turns about an axis, goes along it and away from it, all evenly.
#[derive(Clone, Copy, Debug)]
pub(super) struct Screw {
    pub o: Point,
    pub z: Vec3,
    pub angle: f64,
    pub rise: f64,
    /// The direction away from the axis at the start, which turns too, and how far
    /// it goes that way.
    pub out: Vec3,
    pub grow: f64,
}

impl Screw {
    /// Where a section is after a share of the motion.
    pub fn at(&self, s: &Stand, share: f64) -> Stand {
        let (sn, cs) = sin_cos(self.angle * share);
        let turned = |v: Vec3| {
            let along = self.z * v.dot(self.z);
            let v = v - along;
            along + v * cs + self.z.cross(v) * sn
        };
        let o = self.o + turned(s.o - self.o + self.out * (self.grow * share));
        Stand { o: o + self.z * (self.rise * share), a: turned(s.a), b: turned(s.b) }
    }

    pub fn stretches(&self, s: &Stand, count: usize) -> Vec<Stretch> {
        let step = self.angle / count as f64;
        // One piece of a turn does for all: `x` and `y` are its cosine and sine.
        let turn = |x: f64| {
            let (s, c) = sin_cos(step * x);
            Vec3::new(c, s, 0.0)
        };
        let slope = |x: f64| Vec3::Z.cross(turn(x)) * step;
        let i = INNER.map(turn);
        let points = [turn(0.0), i[0], i[1], i[2], i[3], turn(1.0)];
        let arc = through(&points, [slope(0.0), slope(1.0)]);
        let raised = arc.raised(DEGREE + usize::from(self.grow != 0.0));
        let n = raised.0.len() - 1;
        let piece = |k: usize| {
            let (sn, cs) = sin_cos(step * k as f64);
            // The way of a vector that takes part in the turn.
            let way = |v: Vec3, arc: &Way| {
                let along = self.z * v.dot(self.z);
                let v = v - along;
                let w = self.z.cross(v);
                let (x, y) = (v * cs + w * sn, w * cs - v * sn);
                Way(arc.0.iter().map(|c| along + x * c.x + y * c.y).collect())
            };
            let share = |x: f64| (k as f64 + x) / count as f64;
            let mut o = way(s.o - self.o, &raised);
            if self.grow != 0.0 {
                let far = [self.grow * share(0.0), self.grow * share(1.0)];
                o = o.plus(1.0, &way(self.out, &arc).times(&far));
            }
            for (i, p) in o.0.iter_mut().enumerate() {
                *p = self.o + *p + self.z * (self.rise * share(i as f64 / n as f64));
            }
            let (a, b) = (way(s.a, &raised), way(s.b, &raised));
            Stretch { o, a, b, w: smallvec![1.0; n + 1], long: step.abs() }
        };
        (0..count).map(piece).collect()
    }
}

// ----------------------------------------------------------------------- curves

/// How a section goes along a path.
#[derive(Clone, Copy, Debug)]
pub(super) struct Law {
    pub turning: Turning,
    /// Turn about the path for each unit of its length.
    pub twist: f64,
    /// By how much the section grows for each unit of length. It starts with
    /// size one.
    pub grow: f64,
    /// The farthest that the profile reaches from the path.
    pub reach: f64,
    pub tol: f64,
    /// The largest coordinate on the way.
    pub far: f64,
}

/// Where a section has got to: the length of the path so far, the normal of the
/// section and its first axis, as unit vectors.
#[derive(Clone, Copy, Debug)]
pub(super) struct Progress {
    pub length: f64,
    pub t: Vec3,
    pub x: Vec3,
}

/// Why there is no motion along a curve.
#[derive(Clone, Copy, Debug)]
pub(super) enum Stuck {
    /// The curve stops, or turns on the spot.
    Stops,
    /// The curve runs along the direction that it must keep away from.
    AlongGuide,
}

/// A place on a curve: the point, the unit tangent, how fast the point moves and
/// how fast the tangent turns.
struct Jet {
    p: Point,
    t: Vec3,
    speed: f64,
    dt: Vec3,
}

/// At a fraction of a piece, with all derivatives by that fraction.
fn jet(net: &[Hom], x: f64) -> Jet {
    let n = net.len() - 1;
    let mut c: SmallVec<[(Vec3, f64); 16]> =
        net.iter().map(|h| (Vec3::new(h[0], h[1], h[2]), h[3])).collect();
    let step =
        |a: (Vec3, f64), b: (Vec3, f64), f: usize| ((b.0 - a.0) * f as f64, (b.1 - a.1) * f as f64);
    let (mut d1, mut d2) = ((Vec3::ZERO, 0.0), (Vec3::ZERO, 0.0));
    for k in (0..n).rev() {
        match k {
            0 => d1 = step(c[0], c[1], n),
            1 => d2 = step(step(c[0], c[1], n), step(c[1], c[2], n), n - 1),
            _ => {}
        }
        for i in 0..=k {
            let (a, b) = (c[i], c[i + 1]);
            c[i] = (a.0 * (1.0 - x) + b.0 * x, a.1 * (1.0 - x) + b.1 * x);
        }
    }
    let w = c[0].1;
    let p = c[0].0 / w;
    let d = (d1.0 - p * d1.1) / w;
    let dd = (d2.0 - p * d2.1 - d * (2.0 * d1.1)) / w;
    let speed = d.norm();
    let t = d / speed;
    Jet { p, t, speed, dt: (dd - t * t.dot(dd)) / speed }
}

/// What the bounds on a motion need to know about its piece of a curve.
struct Flow {
    w: Poly,
    /// Whether all weights are the same.
    plain: bool,
    light: f64,
    run: Way,
    /// The least speed along the chord.
    slowest: f64,
}

impl Flow {
    /// `None` when the piece bends too much to be followed as a whole.
    fn new(net: &[Hom]) -> Option<Flow> {
        let chord = (point(&net[net.len() - 1]) - point(&net[0])).try_unit()?;
        let run = velocity(net);
        let w: Poly = net.iter().map(|h| h[3]).collect();
        let plain = w.iter().all(|&x| x == w[0]);
        let (light, heavy) =
            w.iter().fold((f64::INFINITY, 0.0f64), |r, &x| (r.0.min(x), r.1.max(x)));
        let slowest = run.0.iter().map(|d| d.dot(chord)).fold(f64::INFINITY, f64::min);
        let slowest = slowest / (heavy * heavy);
        let forwards = slowest * light * light > 0.2 * run.size();
        forwards.then_some(Flow { w, plain, light, run, slowest })
    }
}

/// Length of a piece of a curve.
pub(super) fn length(net: &[Hom]) -> f64 {
    let whole =
        |net: &[Hom]| -> f64 { Rule::with(16).unit().map(|(x, w)| w * jet(net, x).speed).sum() };
    fn go(net: &[Hom], all: f64, whole: &impl Fn(&[Hom]) -> f64, depth: u32) -> f64 {
        let two = halves(net);
        let [l, r] = two.each_ref().map(|n| whole(n));
        // Not `<`, so that a sum that is not a number ends the search.
        if depth == 0 || !((l + r - all).abs() > 1e-13 * all) {
            return l + r;
        }
        go(&two[0], l, whole, depth - 1) + go(&two[1], r, whole, depth - 1)
    }
    go(net, whole(net), &whole, 12)
}

pub(super) fn halves(net: &[Hom]) -> [Vec<Hom>; 2] {
    split(net, 0.5)
}

/// Both parts of a piece of a curve, cut at a fraction of it.
fn split(net: &[Hom], x: f64) -> [Vec<Hom>; 2] {
    let n = net.len();
    let mut right = net.to_vec();
    let mut left = Vec::with_capacity(n);
    for k in 0..n {
        left.push(right[0]);
        for i in 0..n - 1 - k {
            let (a, b) = (right[i], right[i + 1]);
            right[i] = std::array::from_fn(|c| (1.0 - x) * a[c] + x * b[c]);
        }
    }
    [left, right]
}

pub(super) fn path_of(net: &[Hom]) -> Way {
    Way(net.iter().map(|h| Vec3::new(h[0], h[1], h[2])).collect())
}

/// The velocity by the fraction of a piece, times the square of the weight. That
/// is a polynomial, and the factor does not change its direction.
pub(super) fn velocity(net: &[Hom]) -> Way {
    let (path, n) = (path_of(net), net.len() - 1);
    if net.iter().all(|h| h[3] == net[0][3]) {
        return path.slope(1.0).times(&[net[0][3]]);
    }
    let w: Poly = net.iter().map(|h| h[3]).collect();
    let dw: Poly = w.windows(2).map(|p| (p[1] - p[0]) * n as f64).collect();
    path.slope(1.0).times(&w).plus(-1.0, &path.times(&dw))
}

impl Law {
    /// Takes a section along one polynomial or rational piece of a curve whose
    /// range has length `long`. Adds the pieces of the motion to `out` and moves
    /// `at` to the end.
    pub fn follow(
        &self,
        net: &[Hom],
        long: f64,
        at: &mut Progress,
        out: &mut Vec<Stretch>,
    ) -> Result<(), Stuck> {
        let mut todo: Vec<(Vec<Hom>, f64, u32)> = vec![(net.to_vec(), long, 0)];
        while let Some((net, long, depth)) = todo.pop() {
            let off = match self.piece(&net, long, at) {
                Ok((s, end)) => {
                    out.push(s);
                    *at = end;
                    continue;
                }
                Err(off) => off,
            };
            if depth == 24 || out.len() > 50_000 {
                return Err(match self.turning {
                    Turning::Upright(up) if up.unit().cross(at.t).norm() < 0.01 => {
                        Stuck::AlongGuide
                    }
                    _ => Stuck::Stops,
                });
            }
            // The error goes down with the eighth power of the length. Thirds and
            // halves together come closer to the number of pieces that it takes
            // than halves alone.
            let parts = powf(off, 0.125).min(20.0).ceil();
            if [3.0, 5.0, 6.0, 9.0].contains(&parts) {
                let [l, r] = split(&net, 1.0 / 3.0);
                let [m, r] = halves(&r);
                todo.extend([r, m, l].map(|p| (p, long / 3.0, depth + 1)));
            } else {
                let [l, r] = halves(&net);
                todo.extend([r, l].map(|p| (p, 0.5 * long, depth + 1)));
            }
        }
        Ok(())
    }

    /// The first axis where the path runs along `j.t`, but for the twist and for
    /// the turn that is left to take back, and how fast it turns about the path.
    fn across(&self, from: &Progress, j: &Jet) -> Option<(Vec3, f64)> {
        match self.turning {
            // The smallest turn from the start of the piece. All on its own it
            // turns the section a little about the path.
            Turning::Least => {
                let c = 1.0 + from.t.dot(j.t);
                let x = from.x - (from.t + j.t) * (from.x.dot(j.t) / c);
                (c > 1.5).then(|| (x, -from.t.dot(j.t.cross(j.dt)) / c))
            }
            Turning::Upright(up) => {
                let side = up.cross(j.t);
                let n = side.norm();
                if from.t.dot(j.t) < 0.5 || !(n > 1e-3 * up.norm()) {
                    return None;
                }
                let e = side / n;
                let (c, s) = level(from, up);
                Some((e * c + j.t.cross(e) * s, up.cross(j.dt).dot(j.t.cross(e)) / n))
            }
            Turning::Fixed => Some((from.x, 0.0)),
        }
    }

    /// One piece of the motion for one piece of the path. If that is not close
    /// enough, it says how many times too far off it is.
    fn piece(&self, net: &[Hom], long: f64, from: &Progress) -> Result<(Stretch, Progress), f64> {
        const FAR: f64 = f64::INFINITY;
        let fixed = matches!(self.turning, Turning::Fixed);
        let flow = Flow::new(net).ok_or(FAR)?;

        // The section at the ends and at the four places between them, from one
        // to the next.
        let (mut o, mut a, mut b, mut l) =
            ([Vec3::ZERO; 6], [Vec3::ZERO; 6], [Vec3::ZERO; 6], [Vec3::ZERO; 6]);
        let mut slopes = [[Vec3::ZERO; 2]; 4];
        let (mut gone, mut back, mut end) = (0.0, 0.0, *from);
        let stops = [0.0, INNER[0], INNER[1], INNER[2], INNER[3], 1.0];
        for (i, &x) in stops.iter().enumerate() {
            if i > 0 {
                let h = x - stops[i - 1];
                for (y, w) in Rule::with(8).unit() {
                    let j = jet(net, stops[i - 1] + h * y);
                    gone += w * h * j.speed;
                    if let Turning::Least = self.turning {
                        back += w * h * self.across(from, &j).ok_or(FAR)?.1;
                    }
                }
            }
            let j = jet(net, x);
            let (e, spin) = self.across(from, &j).ok_or(FAR)?;
            let spin = if let Turning::Upright(_) = self.turning { spin } else { 0.0 };
            let spin = spin + self.twist * j.speed;
            let (t, dt) = if fixed { (from.t, Vec3::ZERO) } else { (j.t, j.dt) };
            let (sn, cs) = sin_cos(self.twist * gone - back);
            let x1 = e * cs + t.cross(e) * sn;
            // The axis stays square to the path and turns about it.
            let dx = t.cross(x1) * spin - t * x1.dot(dt);
            let (y1, dy) = (t.cross(x1), dt.cross(x1) + t.cross(dx));
            let (s, ds) = (1.0 + self.grow * (from.length + gone), self.grow * j.speed);
            (o[i], a[i], b[i], l[i]) = (j.p, x1 * s, y1 * s, Vec3::X * gone);
            if i == 0 || i == 5 {
                let all = [j.t * j.speed, x1 * ds + dx * s, y1 * ds + dy * s, Vec3::X * j.speed];
                slopes.iter_mut().zip(all).for_each(|(s, d)| s[i / 5] = d);
            }
            if i == 5 {
                end = Progress { length: from.length + gone, t, x: x1.unit() };
            }
        }
        let s = Stretch {
            o: if flow.plain && net.len() <= DEGREE + 1 {
                path_of(net).times(&[1.0 / flow.w[0]]).raised(DEGREE)
            } else {
                through(&o, slopes[0])
            },
            a: through(&a, slopes[1]),
            b: through(&b, slopes[2]),
            w: smallvec![1.0; DEGREE + 1],
            long,
        };
        let off = self.off(net, &flow, from, &s, &through(&l, slopes[3]));
        if off <= 1.0 { Ok((s, end)) } else { Err(off) }
    }

    /// How many times farther a motion along a piece of a curve is from the exact one
    /// than it may be, or more. `gone` is the length of the way.
    fn off(&self, net: &[Hom], flow: &Flow, from: &Progress, s: &Stretch, gone: &Way) -> f64 {
        const FAR: f64 = f64::INFINITY;
        let Flow { w, plain, light, run, slowest } = flow;
        let fixed = matches!(self.turning, Turning::Fixed);
        let least = |p: &mut dyn Iterator<Item = f64>| p.fold(f64::INFINITY, f64::min);
        // How far off the path is.
        let error = s.o.times(w).plus(-1.0, &path_of(net)).size() / light;
        // How far off the section is, for each unit of its reach: first its size
        // and its right angle.
        let grown: Poly = gone.0.iter().map(|v| 1.0 + self.grow * (from.length + v.x)).collect();
        let small = least(&mut grown.iter().copied());
        if !(small > 0.0) {
            return FAR;
        }
        let area = mul(&grown, &grown);
        let bent = |v: &Way| size(&plus(&v.dot(v), -1.0, &area)) / (2.0 * small);
        let mut shape = bent(&s.a) + bent(&s.b) + size(&s.a.dot(&s.b)) / small;
        // Then the angles with the path.
        let slow = slowest * light * light;
        if !fixed {
            shape += (size(&s.a.dot(run)) + size(&s.b.dot(run))) / slow;
        }
        let rate: Poly = gone.slope(1.0).0.iter().map(|v| v.x).collect();
        if self.twist != 0.0 || self.grow != 0.0 {
            // The length of the path, from the square of its speed.
            let mut square = mul(&rate, &rate);
            if !*plain {
                let w2 = mul(w, w);
                square = mul(&square, &mul(&w2, &w2));
            } else {
                square.iter_mut().for_each(|x| *x *= w[0] * w[0] * w[0] * w[0]);
            }
            let off = size(&plus(&square, -1.0, &run.dot(run))) / (slow * light * light);
            shape += off * (self.twist.abs() * size(&grown) + self.grow.abs());
        }
        // Last the turn about the path.
        let mut steep = 1.0;
        match self.turning {
            Turning::Least => {
                let spin = s.a.slope(1.0).dot(&s.b);
                let twist: Poly = rate.iter().map(|r| r * self.twist).collect();
                shape += size(&plus(&spin, -1.0, &mul(&area, &twist))) / small;
            }
            Turning::Upright(up) => {
                // The sum of both axes that stays level, and how steep the path
                // gets at most.
                let ((c, k), e) = (level(from, up), up.cross(from.t).unit());
                let wide = least(&mut run.0.iter().map(|d| up.cross(*d).dot(e)));
                let flat = wide / (run.size() * up.norm());
                if !(flat > 1e-3) {
                    return FAR;
                }
                let tilt = s.a.times(&[c]).plus(-k, &s.b);
                let tilt = tilt.0.iter().map(|v| v.dot(up).abs()).fold(0.0, f64::max);
                shape += tilt / (up.norm() * flat);
                steep = flat;
            }
            Turning::Fixed => {}
        }
        // The points of the path are rounded, and that turns a short piece by more
        // than a long one. Nothing can be closer than this.
        let noise = 64.0 * f64::EPSILON * self.far * (1.0 + self.reach / (slowest * steep));
        (error + self.reach * shape) / (self.tol + noise.min(1e-12 * self.far))
    }

    /// How sharply the walls bend at the joint of two pieces, as an angle that is
    /// too large rather than too small. A wall that only follows its path goes on
    /// smoothly where the path does. One that also turns about it does not, unless
    /// the path bends evenly.
    pub fn crease(&self, before: &[Hom], after: &[Hom], at: &Progress) -> f64 {
        let (l, r) = (jet(before, 1.0), jet(after, 0.0));
        let grown = 1.0 + self.grow * at.length;
        let reach = self.reach * grown;
        let bend = (l.dt / l.speed - r.dt / r.speed).norm();
        let spin = |j: &Jet| match self.turning {
            Turning::Upright(_) => {
                let from = Progress { t: j.t, ..*at };
                self.across(&from, j).map_or(0.0, |x| x.1 / j.speed)
            }
            _ => self.twist,
        };
        let (p, q) = (spin(&l), spin(&r));
        reach * ((p - q).abs() + bend * (reach * p.abs() + self.reach * self.grow.abs()))
    }
}

/// Cosine and sine of the angle between the first axis and the level direction.
fn level(from: &Progress, up: Vec3) -> (f64, f64) {
    let e = up.cross(from.t).unit();
    (from.x.dot(e), from.x.dot(from.t.cross(e)))
}

/// Whether a piece of a curve goes forwards along `d` all the way.
pub(super) fn leads(net: &[Hom], d: Vec3) -> bool {
    rate::positive(velocity(net).0.iter().map(|v| v.dot(d)).collect())
}

/// The place of a frame, with the profile grown by `size`.
pub(super) fn stand(f: &Frame, size: f64) -> Stand {
    Stand { o: f.o, a: f.x * size, b: f.y * size }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;
    use crate::math::vec::vec3;

    /// The bound must also see an error that is only a turn about the path, and that has
    /// gone again at both ends. No volume shows it.
    #[test]
    fn a_turn_about_the_path_counts_as_an_error() {
        let mut rng = Rng::new(41);
        let mut made = 0;
        for case in 0..400 {
            let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
            let mut p = Vec3::ZERO;
            let net: Vec<Hom> = (0..4)
                .map(|_| {
                    p += vec3(r(-0.1, 0.1), r(-0.1, 0.1), r(0.9, 1.1)) * 0.1;
                    let w = if case % 2 == 0 { 1.0 } else { r(0.9, 1.1) };
                    [p.x * w, p.y * w, p.z * w, w]
                })
                .collect();
            let turning = match case % 3 {
                0 => Turning::Upright(vec3(1.0, 0.2, 0.0)),
                _ => Turning::Least,
            };
            let law = Law {
                turning,
                twist: if turning == Turning::Least { r(-1.0, 1.0) } else { 0.0 },
                grow: r(-0.5, 0.5),
                reach: r(0.1, 2.0),
                tol: 1e-6,
                far: 1.0,
            };
            let t = velocity(&net).0[0].unit();
            let x = match turning {
                Turning::Upright(up) => up.cross(t).unit(),
                _ => Vec3::X.reject(t).unit(),
            };
            let from = Progress { length: 0.0, t, x };
            let Ok((s, _)) = law.piece(&net, 1.0, &from) else { continue };
            made += 1;
            let flow = Flow::new(&net).unwrap();
            // The length that is gone, as in `piece`.
            let (mut l, mut speeds) = ([Vec3::ZERO; 6], [Vec3::ZERO; 2]);
            let stops = [0.0, INNER[0], INNER[1], INNER[2], INNER[3], 1.0];
            for (i, &x) in stops.iter().enumerate() {
                let part = if x > 0.0 { length(&split(&net, x)[0]) } else { 0.0 };
                l[i] = Vec3::X * part;
            }
            for (k, x) in [0.0, 1.0].into_iter().enumerate() {
                speeds[k] = Vec3::X * jet(&net, x).speed;
            }
            let gone = through(&l, speeds);
            let fine = law.off(&net, &flow, &from, &s, &gone);
            assert!(fine <= 1.0 + 1e-6, "{case}: {fine}");
            // A turn that grows to four times the tolerance in the middle.
            let bump: Poly = smallvec![0.0, 0.0, 6.0, 0.0, 0.0];
            let most = 4.0 * law.tol / law.reach / 2.25;
            let bump: Poly = bump.iter().map(|x| x * most).collect();
            let off = Stretch {
                a: s.a.plus(1.0, &s.b.times(&bump)),
                b: s.b.plus(-1.0, &s.a.times(&bump)),
                ..s.clone()
            };
            let seen = law.off(&net, &flow, &from, &off, &gone);
            assert!(seen > 3.0, "{case}: {seen} with {turning:?}");
        }
        assert!(made > 200, "{made}");
    }
}
