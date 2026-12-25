//! Curves at a constant distance from an ellipse or a spline.
//!
//! Such a curve is no spline, so it is replaced by polynomials of degree seven that
//! have the right ends and directions there. How far one of them is from the true
//! curve is bounded without samples. Let `p` be the old curve, `q` the new one with
//! the same parameter, and `e = q - p`. If `|e . p'| <= a |p'|` and `||e|^2 - d^2| <=
//! b` everywhere, then `e` splits into a part of at most `a` along the old curve and a
//! part across it whose length is within `(b + a^2) / |d|` of `|d|`. Both conditions
//! are about polynomials, and those lie between their Bernstein coefficients. A piece
//! that misses the tolerance is cut in two. So is one that does not run the same way as
//! the old curve everywhere, which is one more polynomial with one sign.

use crate::TOL;
use crate::geom::nurbs::NurbsCurve;
use crate::math::poly::{Params, find_root, turning_points_of};
use crate::math::vec::{vec2, vec3};
use crate::math::{Frame, Point, Vec2, sq};
use crate::sweep::profile::{Segment, Shape, dist, perp};
use crate::sweep::section::Cut;
use crate::sweep::spline::{self, place};
use std::sync::Arc;

const DEGREE: usize = 7;

/// Where the new curve goes slower than this next to the old one, it counts as
/// standing still. Leaving out a tiny bit too often does no harm.
const SLOW: f64 = 1e-2;

/// Halvings of a piece before it is given up.
const DEPTH: u32 = 24;

/// The curve at the distance `d` to the right of a segment, within `tolerance`. It
/// is cut where it stops or turns back, which it does where the old curve bends with a
/// radius of `d`. `None` when the bound cannot be met.
pub(super) fn parallel(s: &Segment, d: f64, tolerance: f64) -> Option<Vec<Segment>> {
    let c = match &s.shape {
        Shape::Spline(c) => c.clone(),
        _ => Arc::new(spline::lifted(s, &Cut::square(Frame::WORLD))),
    };
    let nets: Vec<_> = spline::nets(&c).collect();
    // Pieces of the new curve since the last stop, with their first parameters.
    let mut run: Vec<(f64, Vec<Vec2>)> = Vec::new();
    let mut end = 0.0;
    let mut out: Vec<Segment> = Vec::new();
    let mut last: Option<bool> = None;
    for (net, w) in nets.iter().zip(c.breaks().windows(2)) {
        // Close to the piece, so that no digits are lost far from the origin.
        let o = place(&net[0]);
        let local = [0, 1, 2]
            .map(|k| net.iter().map(|h| h[k] - [o.x, o.y, 0.0][k] * h[2]).collect::<Vec<f64>>());
        let old = Old { net: local, d };
        let at = |x: f64| if x == 1.0 { w[1] } else { w[0] + (w[1] - w[0]) * x };
        let mut from = (0.0, false);
        for to in old.stops() {
            let (a, b) = (
                if from.1 { old.leave(from.0, to.0, tolerance) } else { from.0 },
                if to.1 { old.leave(to.0, from.0, tolerance) } else { to.0 },
            );
            // Lines lead from the curve to where it stops and on from there.
            let line = |x: f64, y: f64| {
                let (p, q) = (old.moved(x).0 + o, old.moved(y).0 + o);
                (dist(p, q) > TOL).then(|| Segment::line(p, q, s.id))
            };
            // It also turns back where the bend of the old curve jumps.
            let way = old.pace(0.5 * (a + b)) > 0.0;
            if from.1 || last.is_some_and(|l| l != way) {
                out.extend(close(&mut run, end, s)?);
            }
            let start = from;
            from = to;
            if a >= b {
                out.extend(line(start.0, to.0));
                continue;
            }
            if start.1 {
                out.extend(line(start.0, a));
            }
            last = Some(way);
            let mut todo = vec![(a, b, 0u32)];
            while let Some((a, b, depth)) = todo.pop() {
                let new = old.fitted(a, b);
                if old.error(&new, a, b) <= tolerance {
                    run.push((at(a), new.iter().map(|&p| p + o).collect()));
                    end = at(b);
                } else if depth == DEPTH {
                    return None;
                } else {
                    let m = 0.5 * (a + b);
                    todo.push((m, b, depth + 1));
                    todo.push((a, m, depth + 1));
                }
            }
            if to.1 {
                out.extend(close(&mut run, end, s)?);
                out.extend(line(b, to.0));
            }
        }
    }
    out.extend(close(&mut run, end, s)?);
    Some(out)
}

/// The pieces so far, if any, as one curve that ends at the parameter `end`.
fn close(run: &mut Vec<(f64, Vec<Vec2>)>, end: f64, s: &Segment) -> Option<Option<Segment>> {
    if run.is_empty() {
        return Some(None);
    }
    let run = std::mem::take(run);
    let mut points: Vec<Point> = Vec::with_capacity(DEGREE * run.len() + 1);
    let mut knots = vec![run.first()?.0; DEGREE + 1];
    let up = |p: &Vec2| vec3(p.x, p.y, 0.0);
    for (k, (t, net)) in run.iter().enumerate() {
        if k == 0 {
            points.extend(net.iter().map(up));
            continue;
        }
        // Where the old curve runs evenly through a joint, both pieces have one
        // derivative there. Then the point at the joint follows from its neighbours,
        // and without it the curve is smooth however tightly it bends.
        let (before, after) = (*t - run[k - 1].0, run.get(k + 1).map_or(end, |r| r.0) - *t);
        let old = &run[k - 1].1;
        let mean = old[DEGREE - 1].lerp(net[1], before / (before + after));
        let even = dist(mean, net[0]) <= 1e-9 * dist(old[DEGREE - 1], net[1]);
        if even {
            points.pop();
        }
        knots.extend(std::iter::repeat_n(*t, DEGREE - even as usize));
        points.extend(net[1..].iter().map(up));
    }
    knots.extend([end; DEGREE + 1]);
    let c = NurbsCurve::new(DEGREE, knots, points, None).ok()?;
    Some(Some(spline::whole(Arc::new(c), s.id)))
}

/// A polynomial by its Bernstein coefficients times the binomials. The product of two
/// of them is a plain convolution.
#[derive(Clone)]
struct Poly(Vec<f64>);

fn binomials(n: usize) -> impl Iterator<Item = f64> {
    let mut b = 1.0;
    (0..=n).map(move |k| {
        let now = b;
        b = b * (n - k) as f64 / (k + 1) as f64;
        now
    })
}

impl Poly {
    fn new(c: &[f64]) -> Poly {
        Poly(c.iter().zip(binomials(c.len() - 1)).map(|(c, b)| c * b).collect())
    }
    fn times(&self, o: &Poly) -> Poly {
        let mut out = vec![0.0; self.0.len() + o.0.len() - 1];
        for (i, a) in self.0.iter().enumerate() {
            for (j, b) in o.0.iter().enumerate() {
                out[i + j] += a * b;
            }
        }
        Poly(out)
    }
    fn plus(&self, o: &Poly, k: f64) -> Poly {
        debug_assert_eq!(self.0.len(), o.0.len());
        Poly(self.0.iter().zip(&o.0).map(|(a, b)| a + k * b).collect())
    }
    /// The coefficients themselves. The polynomial lies between the smallest and the
    /// largest of them.
    fn coefficients(&self) -> impl Iterator<Item = f64> + '_ {
        self.0.iter().zip(binomials(self.0.len() - 1)).map(|(c, b)| c / b)
    }
    fn size(&self) -> f64 {
        self.coefficients().fold(0.0, |m, c| m.max(c.abs()))
    }
}

/// The differences of coefficients, times the degree.
fn slope(c: &[f64]) -> Vec<f64> {
    let n = (c.len() - 1) as f64;
    c.windows(2).map(|w| n * (w[1] - w[0])).collect()
}

/// One piece of the old curve, as `(x w, y w, w)`.
struct Old {
    net: [Vec<f64>; 3],
    d: f64,
}

/// A value and its first two derivatives.
fn jet(c: &[f64], x: f64) -> [f64; 3] {
    let n = c.len() - 1;
    let mut w = c.to_vec();
    let mut out = [0.0; 3];
    for k in 0..=n {
        let left = n - k;
        match left {
            2 => out[2] = (n * (n - 1)) as f64 * (w[2] - 2.0 * w[1] + w[0]),
            1 => out[1] = n as f64 * (w[1] - w[0]),
            0 => out[0] = w[0],
            _ => {}
        }
        for i in 0..left {
            w[i] = w[i] * (1.0 - x) + w[i + 1] * x;
        }
    }
    out
}

/// The coefficients of the part between `a` and `b`.
fn clip(c: &[f64], a: f64, b: f64) -> Vec<f64> {
    let n = c.len() - 1;
    let mut w = c.to_vec();
    for k in 1..=n {
        for i in (k..=n).rev() {
            w[i] = w[i - 1] * (1.0 - b) + w[i] * b;
        }
    }
    let x = a / b;
    for k in 1..=n {
        for i in 0..=n - k {
            w[i] = w[i] * (1.0 - x) + w[i + 1] * x;
        }
    }
    w
}

impl Old {
    /// The point and two derivatives at a fraction of the piece.
    fn at(&self, x: f64) -> [Vec2; 3] {
        let [u, v, w] = [0, 1, 2].map(|k| jet(&self.net[k], x));
        let p = vec2(u[0], v[0]) / w[0];
        let d = (vec2(u[1], v[1]) - p * w[1]) / w[0];
        [p, d, (vec2(u[2], v[2]) - d * (2.0 * w[1]) - p * w[2]) / w[0]]
    }

    /// The new curve and its derivative.
    fn moved(&self, x: f64) -> (Vec2, Vec2) {
        let [p, d, e] = self.at(x);
        let l = d.norm();
        (p - perp(d) * (self.d / l), d * (1.0 + self.d * d.cross(e) / (l * l * l)))
    }

    /// How fast the new curve goes next to the old one. Negative when it goes back.
    fn pace(&self, x: f64) -> f64 {
        let [_, d, e] = self.at(x);
        let l = d.norm();
        1.0 + self.d * d.cross(e) / (l * l * l)
    }

    /// Where the new curve stops, or nearly does, and the end of the piece. Each with
    /// whether it is a stop.
    fn stops(&self) -> Vec<(f64, bool)> {
        let g = |x: f64| self.pace(x);
        let mut turning = Params::new();
        turning_points_of(&g, 0.0, 1.0, 1e-9, &mut turning);
        let mut at: Vec<f64> = vec![0.0];
        at.extend(turning.iter().copied().filter(|&x| x > 0.0 && x < 1.0));
        at.push(1.0);
        at.sort_by(f64::total_cmp);
        let slow = |x: f64| g(x).abs() < SLOW;
        let mut out: Vec<(f64, bool)> = Vec::new();
        for (k, &x) in at.iter().enumerate() {
            if k > 0 {
                let y = at[k - 1];
                let (a, b) = (g(y), g(x));
                if a * b < 0.0 {
                    out.push((find_root(g, y, a, x, b), true));
                }
            }
            // Turning points in a row that are all slow make one stop each.
            if x == 0.0 || x == 1.0 || slow(x) {
                out.push((x, slow(x)));
            }
        }
        // What starts with an ordinary place needs no entry for it.
        if out[0] == (0.0, false) {
            out.remove(0);
        }
        out
    }

    /// How far from the stop `x` towards `y` a line is as good as the curve.
    ///
    /// The new curve has the directions of the old one. While those stay within an
    /// angle, it stays within that angle times the length of the line. Any fit of the
    /// curve closer to the stop would have directions made of nothing but its error.
    fn leave(&self, x: f64, y: f64, tolerance: f64) -> f64 {
        let (o, d) = (self.moved(x).0, self.at(x)[1]);
        let is = |z: f64| {
            let e = self.at(z)[1];
            let turn = crate::math::atan2(d.cross(e), d.dot(e)).abs();
            (self.moved(z).0 - o).norm() * turn > 0.25 * tolerance
        };
        let mut step = 1e-7;
        while !is(x + (y - x) * step) {
            step *= 2.0;
            if step >= 1.0 {
                return y;
            }
        }
        let (mut lo, mut hi) = (0.5 * step, step);
        for _ in 0..30 {
            let m = 0.5 * (lo + hi);
            if is(x + (y - x) * m) { hi = m } else { lo = m }
        }
        x + (y - x) * lo
    }

    /// The polynomial with the ends and directions of the new curve between `a` and
    /// `b`, and four more points of it.
    fn fitted(&self, a: f64, b: f64) -> Vec<Vec2> {
        const N: usize = DEGREE;
        let l = b - a;
        let ((p, dp), (q, dq)) = (self.moved(a), self.moved(b));
        let mut c = vec![Vec2::default(); N + 1];
        c[0] = p;
        c[1] = p + dp * (l / N as f64);
        c[N - 1] = q - dq * (l / N as f64);
        c[N] = q;
        // Four equations for the four coefficients in the middle.
        let mut m = [[0.0; 4]; 4];
        let mut r = [Vec2::default(); 4];
        for (i, x) in [0.17, 0.39, 0.61, 0.83].into_iter().enumerate() {
            let mut rest = self.moved(a + l * x).0;
            for (k, b) in binomials(N).enumerate() {
                let w =
                    b * crate::math::powi(x, k as u32) * crate::math::powi(1.0 - x, (N - k) as u32);
                if (2..N - 1).contains(&k) {
                    m[i][k - 2] = w;
                } else {
                    rest -= c[k] * w;
                }
            }
            r[i] = rest;
        }
        for i in 0..4 {
            let top = (i..4).max_by(|&j, &k| m[j][i].abs().total_cmp(&m[k][i].abs())).unwrap_or(i);
            m.swap(i, top);
            r.swap(i, top);
            for j in i + 1..4 {
                let f = m[j][i] / m[i][i];
                for k in i..4 {
                    m[j][k] -= f * m[i][k];
                }
                r[j] -= r[i] * f;
            }
        }
        for i in (0..4).rev() {
            let mut v = r[i];
            for k in i + 1..4 {
                v -= c[k + 2] * m[i][k];
            }
            c[i + 2] = v / m[i][i];
        }
        c
    }

    /// A bound on the distance of the new curve from the true one, between `a` and
    /// `b` of this piece.
    fn error(&self, new: &[Vec2], a: f64, b: f64) -> f64 {
        // Seen from the start of the piece, so that short ones lose no digits. For the same
        // reason the derivative is cut, and not taken from what was cut: the distance
        // times the error of a direction counts.
        let o = self.at(a)[0];
        let near = |k: usize, o: f64| -> Vec<f64> {
            self.net[k].iter().zip(&self.net[2]).map(|(x, w)| x - o * w).collect()
        };
        let net = [near(0, o.x), near(1, o.y), self.net[2].clone()];
        let part = net.each_ref().map(|c| clip(c, a, b));
        let [x, y, w] = [0, 1, 2].map(|k| Poly::new(&part[k]));
        let [dx, dy, dw] = net.each_ref().map(|c| {
            let c = clip(&slope(c), a, b);
            Poly::new(&c.iter().map(|x| x * (b - a)).collect::<Vec<_>>())
        });
        let new: Vec<Vec2> = new.iter().map(|&p| p - o).collect();
        let new = &new[..];
        let part_of = |f: fn(&Vec2) -> f64| Poly::new(&new.iter().map(f).collect::<Vec<_>>());
        let one = Poly::new(&[1.0; DEGREE + 1]);
        // e times the weight, and p' times its square.
        let ex = w.times(&part_of(|p| p.x)).plus(&x.times(&one), -1.0);
        let ey = w.times(&part_of(|p| p.y)).plus(&y.times(&one), -1.0);
        let tx = w.times(&dx).plus(&x.times(&dw), -1.0);
        let ty = w.times(&dy).plus(&y.times(&dw), -1.0);
        let light = part[2].iter().copied().fold(f64::INFINITY, f64::min);
        // The slowest that the old curve gets, along the way it goes on the whole.
        let ways: Vec<Vec2> =
            tx.coefficients().zip(ty.coefficients()).map(|(x, y)| vec2(x, y)).collect();
        let mean = ways.iter().fold(Vec2::default(), |s, &v| s + v);
        let mean = mean / mean.norm().max(1e-300);
        let slow = ways.iter().map(|v| v.dot(mean)).fold(f64::INFINITY, f64::min);
        if !(light > 0.0 && slow > 0.0) {
            return f64::INFINITY;
        }
        // It must go along the old curve all the way, or against it all the way.
        let step = |f: fn(&Vec2) -> f64| Poly::new(&slope(&new.iter().map(f).collect::<Vec<_>>()));
        let pace = step(|p| p.x).times(&tx).plus(&step(|p| p.y).times(&ty), 1.0);
        let least = pace.coefficients().fold(f64::INFINITY, f64::min);
        let most = pace.coefficients().fold(f64::NEG_INFINITY, f64::max);
        if least <= 0.0 && most >= 0.0 {
            return f64::INFINITY;
        }
        let along = ex.times(&tx).plus(&ey.times(&ty), 1.0).size() / (light * slow);
        // The weight squared, with as many coefficients as e squared.
        let ww = w.times(&one);
        let across = ex.times(&ex).plus(&ey.times(&ey), 1.0).plus(&ww.times(&ww), -sq(self.d));
        let across = across.size() / sq(light);
        if across + sq(along) >= sq(self.d) {
            return f64::INFINITY;
        }
        // The ends are on the right side, and nothing between them reaches the old
        // curve, so all of it is.
        (sq(along) + sq((across + sq(along)) / self.d)).sqrt()
    }
}
