//! Paths whose drawing was rounded.
//!
//! With six digits after the point, a line meets an arc at a millionth of a right angle
//! and not smoothly, and a profile that is taken around that corner has a step in its
//! walls. So the pieces of a path are moved until they are tangent, by less than
//! [`TOL`] everywhere. A path that needs more than that keeps its corner.
//!
//! In the plane of an arc this is almost free. When the places where pieces meet may
//! slide along the path, the arc has to move by no more than half of its radius times
//! the square of the angle. Out of that plane there is no such way, and the arc
//! becomes a curve that bends into the direction of its neighbour near its end.
//!
//! Each place where pieces meet has a position and a direction, and each piece asks for
//! four numbers about its two ends to be zero. The smallest change that does so comes
//! from linear equations, and a few rounds of them are enough for angles this small.

use super::bern::{Way as Vectors, mul};
use super::carrier::point;
use super::path::{Bend, Piece, Way};
use crate::TOL;
use crate::geom::nurbs::NurbsCurve;
use crate::math::{Frame, Point, Vec3};
use smallvec::SmallVec;
use std::ops::Range;

/// The sine of the largest angle that may come from rounding a drawing. With a radius
/// of a fifth, an arc moves by [`TOL`] for it.
const SLIGHT: f64 = 1e-3;

/// How much easier a place slides along the path than away from it, and how much easier
/// it turns.
const EASY: f64 = 1e3;

/// How the pieces before and after a place meet.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Seam {
    Smooth,
    /// At an angle that may come from a rounded drawing, by its sine.
    Slight(f64),
    Corner,
}

pub(super) fn seam(p: &Piece, q: &Piece) -> Seam {
    let (s, t) = (p.directions().1, q.directions().0);
    let sine = s.cross(t).norm();
    // Rounding turns a short piece by more than a long one.
    let far = p.far().max(q.far());
    let long = |p: &Piece| match &p.way {
        Way::Curve(c) => legs(c).into_iter().fold(f64::INFINITY, f64::min),
        _ => p.length(),
    };
    let rounding = 1e-12 + 4e-15 * far / long(p).min(long(q));
    match s.dot(t) > 0.0 {
        true if sine <= rounding => Seam::Smooth,
        // Two lines have no way to give in, and need none.
        true if sine <= SLIGHT && !(p.is_line() && q.is_line()) => Seam::Slight(sine),
        _ => Seam::Corner,
    }
}

/// Where two pieces meet.
#[derive(Clone, Debug)]
struct Joint {
    p: Point,
    /// The direction of the path there.
    t: Vec3,
    /// The ways in which both may change. A longer way is an easier one.
    ways: SmallVec<[(Vec3, Vec3); 5]>,
}

impl Joint {
    fn new(p: Point, t: Vec3) -> Joint {
        Joint { p, t, ways: SmallVec::new() }
    }

    /// May turn. `size` is the length of the pieces around it.
    fn turning(mut self, size: f64) -> Joint {
        let x = self.t.any_perp();
        self.ways.extend([x, self.t.cross(x)].map(|x| (Vec3::ZERO, x * (EASY / size))));
        self
    }

    /// May move aside.
    fn aside(mut self) -> Joint {
        let x = self.t.any_perp();
        self.ways.extend([x, self.t.cross(x)].map(|x| (x, Vec3::ZERO)));
        self
    }

    /// May slide along the path, on a circle about `c` if there is one.
    fn sliding(mut self, c: Option<Point>) -> Joint {
        let turn = c.map_or(Vec3::ZERO, |c| (c - self.p) * (EASY / self.p.dist2(c)));
        self.ways.push((self.t * EASY, turn));
        self
    }

    fn at(&self, x: &[f64]) -> Joint {
        let sum = |k: fn(&(Vec3, Vec3)) -> Vec3| {
            self.ways.iter().zip(x).fold(Vec3::ZERO, |s, (w, x)| s + k(w) * *x)
        };
        Joint::new(self.p + sum(|w| w.0), (self.t + sum(|w| w.1)).unit())
    }
}

/// Makes the pieces of a path tangent where they almost are.
///
/// The first piece stays on its line, circle or curve, since the profile is square to
/// it. The path starts and ends where it did, and its corners stay.
pub(super) fn smooth(pieces: &mut [Piece], closed: bool) {
    let m = pieces.len();
    // The seam `k` is in front of the piece `k`, and the last one of a closed path in
    // front of the first.
    let seams: Vec<Seam> = (0..=m)
        .map(|k| match k {
            0 => Seam::Corner,
            _ if k == m && !(closed && m > 1) => Seam::Corner,
            _ => seam(&pieces[k - 1], &pieces[k % m]),
        })
        .collect();
    let mut from = 1;
    while from < m {
        let more = seams[from + 1..].iter().position(|&s| s == Seam::Corner);
        let to = more.map_or(m, |n| from + 1 + n);
        if seams[from..=to].iter().any(|s| matches!(s, Seam::Slight(_))) {
            adjust(pieces, &seams, from..to);
        }
        from = to;
    }
}

/// Makes a row of pieces tangent that has no corner in it. The pieces beside the row
/// matter only when one of them is the first of the path.
fn adjust(pieces: &mut [Piece], seams: &[Seam], row: Range<usize>) {
    let slides = |k: usize| seams[k] != Seam::Corner;
    let head = pieces[0].clone();
    let mut old: Vec<Piece> = pieces[row.clone()].to_vec();
    for bent in [false, true] {
        for (p, seams) in old.iter_mut().zip(seams[row.start..].windows(2)) {
            let turn = [seams[0], seams[1]].map(|s| match s {
                Seam::Slight(sine) => sine,
                _ => 0.0,
            });
            let is_curve = matches!(p.way, Way::Curve(_));
            if (is_curve || bent && !p.is_line() && turn != [0.0; 2])
                && let Some(c) = with_short_ends(p, turn)
            {
                *p = c;
            }
        }
        let joints = joints(&old, slides(row.start), slides(row.end), &head);
        let Some(new) = tangent(&old, &joints) else { continue };
        // The first piece ends where the row starts, or the other way round.
        let a = if slides(row.end) { new[new.len() - 1].b } else { head.a };
        let b = if slides(row.start) { new[0].a } else { head.b };
        let Some(head) = head.between(a, b) else { continue };
        pieces[row].clone_from_slice(&new);
        pieces[0] = head;
        return;
    }
}

/// The places in front of all pieces of a row, and the one behind the last. The first
/// and the last one may be at an end of the piece `head`, which stays where it is.
fn joints(row: &[Piece], first: bool, last: bool, head: &Piece) -> Vec<Joint> {
    let is_curve = |p: &Piece| matches!(p.way, Way::Curve(_));
    let end = |p: &Piece, at: Point, own: Vec3, on: Vec3, joined: bool| {
        if !joined {
            return Joint::new(at, own).turning(p.length());
        }
        // The points of a curve would all have to follow.
        let j = Joint::new(at, on);
        if is_curve(p) || is_curve(head) { j } else { j.sliding(head.bend().map(|b| b.c)) }
    };
    let (a, b) = (&row[0], &row[row.len() - 1]);
    let mut all = vec![end(a, a.a, a.directions().0, head.directions().1, first)];
    for w in row.windows(2) {
        let (p, q) = (&w[0], &w[1]);
        let t = (p.directions().1 + q.directions().0).unit();
        let j = Joint::new(q.a, t).turning(p.length().min(q.length())).aside();
        all.push(if is_curve(p) || is_curve(q) { j } else { j.sliding(None) });
    }
    all.push(end(b, b.b, b.directions().1, head.directions().0, last));
    all
}

/// The pieces after the smallest change that makes them tangent, if none of them
/// moves by as much as [`TOL`].
fn tangent(old: &[Piece], joints: &[Joint]) -> Option<Vec<Piece>> {
    let ends = solve(old, joints)?;
    let new: Option<Vec<Piece>> =
        old.iter().zip(ends.windows(2)).map(|(p, e)| fitted(p, &e[0], &e[1])).collect();
    let new = new?;
    let moved = old.iter().zip(&new).map(|(p, q)| off(p, q)).fold(0.0, f64::max);
    // Where a place slides, one piece takes over from another. This is how far the two
    // are from each other there.
    let slid = |k: usize| {
        let (j, before, after) = (&joints[k], k.checked_sub(1).map(|k| &old[k]), old.get(k));
        let ways = [before.map(|p| p.directions().1), after.map(|p| p.directions().0)];
        let angle: f64 = ways.iter().flatten().map(|t| t.cross(j.t).norm()).sum();
        let bends = [before, after].into_iter().flatten().filter_map(|p| p.bend());
        // What the first piece of the path does is known from how the place turns.
        let along = (ends[k].p - j.p).norm();
        let own = j.t.cross(ends[k].t).norm();
        let bend: f64 = bends.map(|b| along / j.p.dist(b.c)).sum();
        along * (angle + own + bend)
    };
    let slid = (0..joints.len()).map(slid).fold(0.0, f64::max);
    let fine = moved + slid < TOL
        && new.windows(2).all(|w| seam(&w[0], &w[1]) == Seam::Smooth)
        && new.iter().zip(old).all(|(p, q)| (p.length() / q.length() - 1.0).abs() < 0.1);
    fine.then_some(new)
}

/// What a piece asks of its ends, as lengths that should be zero.
fn misfit(piece: &Piece, a: &Joint, b: &Joint) -> [f64; 4] {
    let (s, t) = piece.directions();
    let aside = |t: Vec3, v: Vec3| {
        let x = t.any_perp();
        [v.dot(x), v.dot(t.cross(x))]
    };
    let chord = b.p - a.p;
    let u = chord.unit();
    let [[p, q], [r, s]] = match &piece.way {
        // It runs in the direction of both.
        Way::Line => {
            [aside(s, u - a.t), aside(s, b.t - a.t)].map(|v| v.map(|x| x * piece.length()))
        }
        // It ends in the direction that the first one takes in the mirror. Its middle
        // stays where it was.
        Way::Bend(bend) => {
            let along = a.t.dot(u);
            let radius = piece.a.dist(bend.c);
            let turned = aside(t, b.t - (u * (2.0 * along) - a.t));
            let side = a.t - u * along;
            let mid = a.p.lerp(b.p, 0.5) + side * (0.5 * chord.norm() / (1.0 + along));
            let was = piece.part(0.0, 0.5).b;
            let out = (was - bend.c).unit();
            [
                turned.map(|x| x * radius * bend.angle.min(1.0)),
                [(mid - was).dot(out), (mid - was).dot(bend.axis)],
            ]
        }
        // The next points of the curve turn with its ends.
        Way::Curve(c) => {
            let [l, m] = legs(c);
            [aside(s, a.t - s).map(|x| x * l), aside(t, b.t - t).map(|x| x * m)]
        }
    };
    [p, q, r, s]
}

/// How far each of the four numbers may be from zero, for a cost of one.
fn slack(piece: &Piece) -> [f64; 4] {
    match piece.way {
        Way::Line => [0.0; 4],
        Way::Bend(_) => [0.0, 0.0, 1.0, 1.0],
        Way::Curve(_) => [1.0; 4],
    }
}

/// Moves the joints so that all pieces between them fit, each as little as possible.
fn solve(pieces: &[Piece], joints: &[Joint]) -> Option<Vec<Joint>> {
    type Column = [f64; 4];
    let mut x: Vec<SmallVec<[f64; 5]>> =
        joints.iter().map(|j| SmallVec::from_elem(0.0, j.ways.len())).collect();
    let place = |x: &[SmallVec<[f64; 5]>]| -> Vec<Joint> {
        joints.iter().zip(x).map(|(j, x)| j.at(x)).collect()
    };
    for _ in 0..8 {
        let now = place(&x);
        // How the four numbers of a piece follow the ways of its two ends.
        let slopes = |k: usize, end: usize| -> SmallVec<[Column; 5]> {
            let size = pieces[k].length();
            let j = &joints[k + end];
            let slope = |w: usize| {
                let (dp, dt) = j.ways[w];
                let h = 1e-4 * size / dp.norm().max(size * dt.norm());
                let at = |h: f64| {
                    let mut x = x[k + end].clone();
                    x[w] += h;
                    let moved = j.at(&x);
                    match end {
                        0 => misfit(&pieces[k], &moved, &now[k + 1]),
                        _ => misfit(&pieces[k], &now[k], &moved),
                    }
                };
                let (lo, hi) = (at(-h), at(h));
                std::array::from_fn(|i| (hi[i] - lo[i]) / (2.0 * h))
            };
            (0..j.ways.len()).map(slope).collect()
        };
        let rows: Vec<[SmallVec<[Column; 5]>; 2]> =
            (0..pieces.len()).map(|k| [slopes(k, 0), slopes(k, 1)]).collect();
        // Row `i` of the equations, from `i - 7` on. Pieces share no joint with others
        // than their neighbours.
        let times = |a: &[Column], i: usize, b: &[Column], j: usize| -> f64 {
            a.iter().zip(b).map(|(a, b)| a[i] * b[j]).sum()
        };
        let mut band = vec![[0.0f64; 8]; 4 * pieces.len()];
        let mut y = vec![0.0f64; 4 * pieces.len()];
        for (k, [low, high]) in rows.iter().enumerate() {
            let (r, free) = (misfit(&pieces[k], &now[k], &now[k + 1]), slack(&pieces[k]));
            for i in 0..4 {
                let row = &mut band[4 * k + i];
                for j in 0..=i {
                    row[7 + j - i] = times(low, i, low, j) + times(high, i, high, j);
                }
                row[7] += free[i] * free[i];
                if k > 0 {
                    (0..4).for_each(|j| row[3 + j - i] = times(low, i, &rows[k - 1][1], j));
                }
                let moved = |s: &[Column], x: &[f64]| -> f64 {
                    s.iter().zip(x).map(|(s, x)| s[i] * x).sum()
                };
                y[4 * k + i] = moved(low, &x[k]) + moved(high, &x[k + 1]) - r[i];
            }
        }
        solve_band(&mut band, &mut y)?;
        for (j, x) in x.iter_mut().enumerate() {
            for (w, x) in x.iter_mut().enumerate() {
                let part = |k: usize, end: usize| -> f64 {
                    rows[k][end][w].iter().zip(&y[4 * k..]).map(|(s, y)| s * y).sum()
                };
                *x = if j > 0 { part(j - 1, 1) } else { 0.0 }
                    + if j < pieces.len() { part(j, 0) } else { 0.0 };
            }
        }
    }
    let ends = place(&x);
    ends.iter().all(|j| j.p.is_finite() && j.t.is_finite()).then_some(ends)
}

/// Solves equations with a symmetric positive matrix that has seven numbers to the left
/// of its diagonal. Each row ends with the diagonal. `None` if it is not positive.
fn solve_band(a: &mut [[f64; 8]], y: &mut [f64]) -> Option<()> {
    let n = a.len();
    for i in 0..n {
        let whole = a[i][7];
        for j in i.saturating_sub(7)..=i {
            let from = i.saturating_sub(7);
            let sum: f64 = (from..j).map(|k| a[i][7 + k - i] * a[j][7 + k - j]).sum();
            let left = a[i][7 + j - i] - sum;
            a[i][7 + j - i] = if j < i {
                left / a[j][7]
            } else if left > 1e-13 * whole {
                left.sqrt()
            } else {
                return None;
            };
        }
        let sum: f64 = (i.saturating_sub(7)..i).map(|k| a[i][7 + k - i] * y[k]).sum();
        y[i] = (y[i] - sum) / a[i][7];
    }
    for i in (0..n).rev() {
        let sum: f64 = (i + 1..n.min(i + 8)).map(|k| a[k][7 + i - k] * y[k]).sum();
        y[i] = (y[i] - sum) / a[i][7];
    }
    Some(())
}

/// How far the second point of a curve is from the first one, and the same at its end.
fn legs(c: &NurbsCurve) -> [f64; 2] {
    let p = c.control_points();
    [[0, 1], [p.len() - 1, p.len() - 2]].map(|[i, j]| point(&p[i]).dist(point(&p[j])))
}

/// A piece as a curve that can turn at its ends by angles with these sines, and moves
/// by a quarter of [`TOL`] at most when it does.
fn with_short_ends(p: &Piece, turn: [f64; 2]) -> Option<Piece> {
    let mut c = match &p.way {
        Way::Line => return None,
        Way::Curve(c) => c.as_ref().clone(),
        Way::Bend(b) => {
            let f = Frame::from_zx(b.c, b.axis, p.a - b.c);
            NurbsCurve::arc(&f, p.a.dist(b.c), 0.0, b.angle).ok()?
        }
    };
    // Both ends turn without each other.
    if c.degree() < 3 {
        c = c.elevate_degree(3 - c.degree()).ok()?;
    }
    for (end, sine) in turn.into_iter().enumerate() {
        let part = 0.25 * TOL / (sine * legs(&c)[end]);
        if part < 1.0 {
            let b = c.breaks();
            let (from, to) = if end == 0 { (b[0], b[1]) } else { (b[b.len() - 1], b[b.len() - 2]) };
            c = c.insert_knot(from + part * (to - from), 1).ok()?;
        }
    }
    Piece::curve(&c, p.a, p.b)
}

/// The piece of the same kind that starts and ends at these places. An arc leaves the
/// first one in its direction.
fn fitted(p: &Piece, a: &Joint, b: &Joint) -> Option<Piece> {
    match &p.way {
        Way::Line => Some(Piece::line(a.p, b.p)),
        Way::Bend(_) => {
            let chord = b.p - a.p;
            let side = chord.reject(a.t);
            let c = a.p + side * (0.5 * chord.norm2() / side.norm2());
            Piece::arc(a.p, b.p, c, a.t.cross(side))
        }
        Way::Curve(c) => {
            let mut points = c.control_points().to_vec();
            let n = points.len();
            for (i, j, from, along) in [(0, 1, a, 1.0), (n - 1, n - 2, b, -1.0)] {
                let next = from.p + from.t * (along * point(&points[i]).dist(point(&points[j])));
                for (k, p) in [(i, from.p), (j, next)] {
                    let w = points[k][3];
                    points[k] = [p.x * w, p.y * w, p.z * w, w];
                }
            }
            let c = NurbsCurve::from_homogeneous(c.degree(), c.knots().to_vec(), points).ok()?;
            Piece::curve(&c, a.p, b.p)
        }
    }
}

/// A bound of the distance from each point of a piece to the line or the circle that
/// it was on, or to the same point of the curve that it was.
fn off(old: &Piece, new: &Piece) -> f64 {
    match (&old.way, &new.way) {
        (Way::Line, _) => {
            let u = old.directions().0;
            [new.a, new.b].iter().map(|&p| (p - old.a).reject(u).norm()).fold(0.0, f64::max)
        }
        (Way::Bend(b), _) => {
            new.nets().iter().map(|n| off_circle(&n.0, b, old.a)).fold(0.0, f64::max)
        }
        (Way::Curve(c), Way::Curve(d)) => {
            let pairs = c.control_points().iter().zip(d.control_points());
            pairs.map(|(p, q)| point(p).dist(point(q))).fold(0.0, f64::max)
        }
        _ => f64::INFINITY,
    }
}

/// How far a piece of a curve is from the circle through `on` at most.
fn off_circle(net: &[[f64; 4]], b: &Bend, on: Point) -> f64 {
    let radius = on.dist(b.c);
    let from = Vectors(net.iter().map(|h| Vec3::new(h[0], h[1], h[2]) - b.c * h[3]).collect());
    let w: SmallVec<[f64; 16]> = net.iter().map(|h| h[3]).collect();
    let high = from.0.iter().zip(&w).map(|(v, w)| (v.dot(b.axis) / w).abs()).fold(0.0, f64::max);
    // The square of the distance from the centre, less that of the radius.
    let (square, one) = (from.dot(&from), mul(&w, &w));
    let more = |(s, o): (&f64, &f64)| (s / o - radius * radius).abs() / radius;
    let wide = square.iter().zip(&one).map(more).fold(0.0, f64::max);
    crate::math::hypot(high, wide + high * high / radius)
}

#[cfg(test)]
mod tests {
    use super::super::path::Path;
    use super::*;
    use crate::audit::Rng;
    use crate::math::Transform;
    use crate::math::vec::vec3;
    use std::f64::consts::{PI, TAU};

    /// The distance from a point to a piece.
    fn dist(p: &Piece, x: Point) -> f64 {
        let ends = x.dist(p.a).min(x.dist(p.b));
        match &p.way {
            Way::Line => {
                let d = p.b - p.a;
                x.dist(p.a + d * ((x - p.a).dot(d) / d.norm2()).clamp(0.0, 1.0))
            }
            Way::Bend(b) => {
                let (v, w) = (p.a - b.c, (x - b.c).reject(b.axis));
                let t = crate::math::atan2(v.cross(w).dot(b.axis), v.dot(w));
                let t = if t < 0.0 { t + TAU } else { t };
                if t > b.angle { ends } else { x.dist(b.c + w.unit() * v.norm()) }
            }
            Way::Curve(c) => ends.min(x.dist(c.eval(c.project(x, None, c.domain())))),
        }
    }

    fn at(p: &Piece, s: f64) -> Point {
        match &p.way {
            Way::Curve(c) => c.eval(c.domain().0 + s * (c.domain().1 - c.domain().0)),
            _ => p.part(0.0, s).b,
        }
    }

    /// The pieces of a path as they were drawn.
    fn drawn(path: &Path) -> Vec<Piece> {
        path.drawn().cloned().collect()
    }

    /// Whether the pieces go on into each other, and none is farther than `TOL` from
    /// the drawing.
    fn judge(old: &[Piece], new: &[Piece], closed: bool, name: &str) {
        let m = new.len();
        for k in 1..if closed { m + 1 } else { m } {
            let (p, q) = (&new[k - 1], &new[k % m]);
            assert_eq!(p.b, q.a, "{name}: a gap at {k}");
            // Two lines may meet at any angle.
            let fine = seam(p, q) == Seam::Smooth || p.is_line() && q.is_line();
            assert!(fine, "{name}, {k}: {p:?} {q:?}");
        }
        for (from, to) in [(old, new), (new, old)] {
            for (k, p) in from.iter().enumerate() {
                for i in 0..=20 {
                    let x = at(p, i as f64 / 20.0);
                    let off = to.iter().map(|q| dist(q, x)).fold(f64::INFINITY, f64::min);
                    assert!(off < TOL, "{name}: piece {k} moved by {off:e}");
                }
            }
        }
    }

    /// Lines and arcs that go on into each other, with all points rounded to six
    /// digits. In a plane, or anywhere in space.
    fn rounded_drawing(rng: &mut Rng, flat: bool, size: f64) -> Path {
        let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
        let round = |p: Point| {
            let digit = |x: f64| (x * 1e6).round() * 1e-6;
            vec3(digit(p.x), digit(p.y), digit(p.z))
        };
        let mut o = vec3(r(-1.0, 1.0), r(-1.0, 1.0), 0.0) * size;
        let mut t = vec3(r(-1.0, 1.0), r(-1.0, 1.0), 0.0).unit();
        let mut path = Path::start(round(o));
        for k in 0..6 {
            if k == 0 || r(0.0, 1.0) < 0.4 {
                o += t * (size * r(0.5, 3.0));
                path.line_to(round(o));
                continue;
            }
            let side = if flat {
                Vec3::Z * r(-1.0, 1.0).signum()
            } else {
                vec3(r(-1.0, 1.0), r(-1.0, 1.0), r(-1.0, 1.0))
            };
            let axis = side.reject(t).unit();
            let c = o + axis.cross(t) * (size * r(0.5, 2.0));
            let angle = r(0.2, 2.8);
            let on = |k: f64| Transform::rotate(c, axis, k * angle);
            path.arc_through(round(on(0.5).point(o)), round(on(1.0).point(o)));
            (o, t) = (on(1.0).point(o), on(1.0).dir(t));
        }
        path
    }

    #[test]
    fn drawings_with_six_digits_become_smooth() {
        let mut rng = Rng::new(61);
        let (mut slight, mut bent, mut rough) = (0, 0, 0);
        for i in 0..200 {
            let flat = i % 2 == 0;
            let path = rounded_drawing(&mut rng, flat, [1.0, 3.0, 10.0][i % 3]);
            let old = drawn(&path);
            let (new, _, _) = path.pieces().unwrap();
            // Lines may have become one.
            slight +=
                old.windows(2).filter(|w| matches!(seam(&w[0], &w[1]), Seam::Slight(_))).count();
            let curves = new.iter().filter(|p| matches!(p.way, Way::Curve(_))).count();
            if flat {
                rough += usize::from(curves > 0);
            } else {
                bent += curves;
            }
            assert_eq!((old[0].a, old[old.len() - 1].b), (new[0].a, new[new.len() - 1].b));
            let (s, t) = (old[0].directions().0, new[0].directions().0);
            assert!(s.cross(t).norm() < 1e-14);
            judge(&old, &new, false, &format!("path {i}"));
        }
        assert!(slight > 400 && bent > 20, "{slight} {bent}");
        // Two arcs with almost the same circle, such as radii of 1.96 and 1.88, become
        // tangent only when they move by a little more than `TOL`.
        assert!(rough <= 3, "curves in {rough} flat drawings");
    }

    #[test]
    fn closed_drawings_with_six_digits_become_smooth() {
        let round = |x: f64, y: f64| vec3((x * 1e6).round() * 1e-6, (y * 1e6).round() * 1e-6, 0.0);
        // Two lines and two half circles at any angle, from a corner of a line and from
        // the middle of one.
        for (k, from) in [(1, 0.0), (2, 0.3), (3, 0.0), (4, 0.7)] {
            let (s, c) = crate::math::sin_cos(0.7 * k as f64);
            let p = |x: f64, y: f64| round(3.0 + x * c - y * s, 5.0 + x * s + y * c);
            let mut path = Path::start(p(-4.0 + 8.0 * from, -2.0));
            path.line_to(p(4.0, -2.0)).arc_through(p(6.0, 0.0), p(4.0, 2.0));
            path.line_to(p(-4.0, 2.0)).arc_through(p(-6.0, 0.0), p(-4.0, -2.0)).close();
            let (new, _, closed) = path.pieces().unwrap();
            assert!(closed && new.iter().filter(|p| !p.is_line()).count() == 2, "{new:?}");
            judge(&drawn(&path), &new, true, &format!("track {k}"));
        }
        // An oval of four arcs, two of radius 2 and two of radius 10.
        let half = crate::math::asin(0.5);
        let (x, y) = (4.0 + 2.0 * crate::math::sin_cos(half).0, 2.0 * crate::math::sin_cos(half).1);
        // The centres of the wide arcs are on the lines through those of the narrow ones.
        let down = y - 10.0 * crate::math::sin_cos(half).1;
        let mut path = Path::start(round(x, -y));
        path.arc_through(round(6.0, 0.0), round(x, y));
        path.arc_through(round(x - 10.0 * 0.5, down + 10.0), round(2.0 * (x - 5.0) - x, y));
        let left = 2.0 * (x - 5.0);
        path.arc_through(round(left - 6.0, 0.0), round(left - x, -y));
        path.arc_through(round(x - 5.0, -down - 10.0), round(x, -y)).close();
        let old = drawn(&path);
        assert!(old.windows(2).any(|w| matches!(seam(&w[0], &w[1]), Seam::Slight(_))), "{old:?}");
        let (new, _, _) = path.pieces().unwrap();
        judge(&old, &new, true, "oval");
    }

    #[test]
    fn curves_with_six_digits_become_smooth() {
        let mut rng = Rng::new(62);
        for i in 0..60 {
            let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
            let round = |x: f64| (x * 1e6).round() * 1e-6;
            let t = vec3(r(-1.0, 1.0), r(-1.0, 1.0), r(-1.0, 1.0)).unit();
            // The first two points go on along a line, up to rounding.
            let degree = 2 + i % 3;
            let mut pts = vec![t * r(3.0, 5.0)];
            pts.push(pts[0] + t * r(0.5, 3.0));
            for _ in 0..degree - 1 + i % 4 {
                pts.push(pts[pts.len() - 1] + t * 2.0 + vec3(r(-1.0, 1.0), r(-1.0, 1.0), 0.0));
            }
            let pts: Vec<Point> =
                pts.iter().map(|p| vec3(round(p.x), round(p.y), round(p.z))).collect();
            let spans = pts.len() - degree;
            let ends = |x: usize| vec![x as f64; degree + 1];
            let inner: Vec<f64> = (1..spans).map(|x| x as f64).collect();
            let knots = [ends(0), inner, ends(spans)].concat();
            let c = NurbsCurve::new(degree, knots, pts.clone(), None).unwrap();
            let mut path = Path::start(Vec3::ZERO);
            path.line_to(pts[0]).curve_to(&c);
            let (new, _, _) = path.pieces().unwrap();
            judge(&drawn(&path), &new, false, &format!("curve {i}"));
        }
    }

    #[test]
    fn real_corners_stay() {
        for angle in [2e-3, 0.1, 1.0] {
            let (s, c) = crate::math::sin_cos(angle);
            let mut path = Path::start(vec3(-5.0, 0.0, 0.0));
            // An arc of radius 3 that starts at an angle to the line.
            let turn = |x: f64, y: f64| vec3(x * c - y * s, x * s + y * c, 0.0);
            path.line_to(Vec3::ZERO).arc_through(
                turn(
                    3.0 * crate::math::sin_cos(0.25 * PI).0,
                    3.0 - 3.0 * crate::math::sin_cos(0.25 * PI).1,
                ),
                turn(3.0, 3.0),
            );
            let old = drawn(&path);
            let (new, _, _) = path.pieces().unwrap();
            assert_eq!(seam(&new[0], &new[1]), Seam::Corner);
            assert!(old.iter().zip(&new).all(|(p, q)| p.a == q.a && p.b == q.b));
        }
    }
}
