//! Least distances where there is no formula, found by cutting the shapes up.
//!
//! The distance is a smooth function of one or two parameters. Over a small piece it
//! is as good as a polynomial, whose coefficients in Bernstein form say much about
//! it: it lies between the smallest and the largest of them, and the same holds for
//! its derivatives. So for each piece one of these is found true, or the piece is
//! halved:
//!
//! - It is farther away than a place that is known already.
//! - One of the derivatives has one sign all over it, so nothing in it is least.
//! - The function bends upwards in all directions. Then it has one least value, and
//!   Newton's method finds it.
//! - The function is the same all over it.
//!
//! In the last two cases a single place stands for all of the piece. Should it lie
//! outside of a face while another one, just as close, lies inside, then the way
//! between them crosses an edge at the same distance, and edges are looked at apart.

use crate::geom::Curve;
use crate::math::poly::{self, Params as Turns, turning_points_of};
use crate::math::{Aabb, Point, sq};
use crate::topo::EdgeGeom;
use smallvec::SmallVec;
use std::cell::Cell;

/// Differences between distances that do not matter.
pub(super) const SAME: f64 = 1e-9;

type Range = (f64, f64);

fn mix(r: Range, k: f64) -> f64 {
    r.0 + (r.1 - r.0) * k
}

/// Pieces of an edge that are smooth and do not turn far.
pub(super) fn pieces(g: &EdgeGeom) -> SmallVec<[f64; 32]> {
    let mut cuts = SmallVec::new();
    g.curve.smooth_cuts(g.t0, g.t1, &mut cuts);
    cuts
}

/// Finds the parameters of an edge where its distance from something can be least.
/// `dist` is the distance, smooth and with a sign, `limit` the square of the one
/// beyond which nothing matters.
pub(super) fn along(
    g: &EdgeGeom,
    dist: impl Fn(Point) -> f64,
    limit: &Cell<f64>,
    mut emit: impl FnMut(f64),
) {
    for w in pieces(g).windows(2) {
        let b = g.curve.bbox(w[0], w[1]);
        // The distance changes no faster than the point moves.
        let least = dist(b.center()).abs() - 0.5 * b.diagonal();
        if least > 0.0 && sq(least) > limit.get() {
            continue;
        }
        let mut turns = Turns::new();
        turning_points_of(&|t| dist(g.curve.eval(t)), w[0], w[1], 0.1 * SAME, &mut turns);
        emit(w[0]);
        turns.into_iter().for_each(&mut emit);
    }
}

/// Finds the parameters of two edges where the distance between them can be least.
/// Returns false when it could not be settled.
pub(super) fn between_curves(
    a: &EdgeGeom,
    b: &EdgeGeom,
    limit: &Cell<f64>,
    mut emit: impl FnMut(f64, f64),
) -> bool {
    let boxes = |g: &EdgeGeom| -> SmallVec<[(Range, Aabb); 16]> {
        let cuts = pieces(g);
        cuts.windows(2).map(|w| ((w[0], w[1]), g.curve.bbox(w[0], w[1]))).collect()
    };
    let others = boxes(b);
    let mut near: SmallVec<[(f64, Range, Range); 16]> = SmallVec::new();
    for (s, x) in boxes(a) {
        near.extend(others.iter().map(|(t, y)| (x.gap2(y), s, *t)));
    }
    near.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));
    let row = |c: &Curve, xs: &[f64; M]| xs.map(|t| c.eval(t));
    let grid = |s: &[f64; M], t: &[f64; M]| {
        let (p, q) = (row(&a.curve, s), row(&b.curve, t));
        Some(p.map(|p| q.map(|q| p.dist2(q))))
    };
    let mut good = true;
    for (gap, s, t) in near {
        if gap > limit.get() {
            break;
        }
        let at = |s: f64, t: f64| a.curve.eval(s).dist2(b.curve.eval(t));
        let gap = Gap { grid: &grid, at: &at, square: &|x| x, signed: false };
        let mut exact = |x: f64, y: f64| {
            let (x, y) = downhill((a, s), (b, t), (x, y));
            emit(x, y)
        };
        good &= settle(&gap, (s, t), limit, &mut exact) != Settled::Not;
    }
    good
}

/// A few steps of Newton's method to the closest places of two curves, within a range
/// of each. The place found on the polynomials is off by a little.
fn downhill(a: (&EdgeGeom, Range), b: (&EdgeGeom, Range), at: (f64, f64)) -> (f64, f64) {
    let gap = |(s, t): (f64, f64)| a.0.curve.eval(s).dist2(b.0.curve.eval(t));
    let (mut at, mut last) = (at, gap(at));
    for _ in 0..4 {
        let ((p, u), (q, v)) = (a.0.curve.d1(at.0), b.0.curve.d1(at.1));
        let w = p - q;
        let (x, y) = (u.norm2() + w.dot(a.0.curve.d2(at.0)), v.norm2() - w.dot(b.0.curve.d2(at.1)));
        let (m, g, h) = (-u.dot(v), w.dot(u), -w.dot(v));
        let det = x * y - m * m;
        if !(x > 0.0 && det > 1e-9 * x * y) {
            break;
        }
        let step = ((m * h - y * g) / det, (m * g - x * h) / det);
        let next = ((at.0 + step.0).clamp(a.1.0, a.1.1), (at.1 + step.1).clamp(b.1.0, b.1.1));
        let new = gap(next);
        let closer = new < last;
        if !closer {
            break;
        }
        (at, last) = (next, new);
    }
    at
}

/// Degree of the polynomials that stand for a piece, and their coefficients in one
/// direction.
pub(super) const N: usize = 5;
pub(super) const M: usize = N + 1;

/// Values for `M` places in each direction.
pub(super) type Grid = [[f64; M]; M];

/// Gives the values for a row of each of the parameters. `None` when nothing between
/// them matters.
pub(super) type Rows<'a> = dyn Fn(&[f64; M], &[f64; M]) -> Option<Grid> + 'a;

/// A smooth function that stands for a distance: it rises and falls where the
/// distance does.
pub(super) struct Gap<'a> {
    pub grid: &'a Rows<'a>,
    /// A single value.
    pub at: &'a dyn Fn(f64, f64) -> f64,
    /// Turns a value into the square of the distance.
    pub square: &'a dyn Fn(f64) -> f64,
    /// Whether the values are negative on one side of the other shape. Then the
    /// places wanted are those where the function is closest to zero without
    /// changing its sign.
    pub signed: bool,
}

/// How a search ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Settled {
    /// All places are found.
    Clear,
    /// The same, and somewhere the function may change its sign.
    Crosses,
    /// There are too many pieces that say nothing.
    Not,
}

impl Settled {
    /// What holds for two pieces together.
    pub fn and(self, o: Settled) -> Settled {
        match (self, o) {
            (Settled::Not, _) | (_, Settled::Not) => Settled::Not,
            (Settled::Crosses, _) | (_, Settled::Crosses) => Settled::Crosses,
            _ => Settled::Clear,
        }
    }
}

/// Finds the places in a rectangle where a distance can be least. `limit` is the
/// square of the distance beyond which nothing matters, and `emit` may lower it.
pub(super) fn settle(
    f: &Gap,
    all: (Range, Range),
    limit: &Cell<f64>,
    emit: &mut dyn FnMut(f64, f64),
) -> Settled {
    const MOST: usize = 5_000;
    const DEEP: u32 = 60;
    let xs: [f64; M] = std::array::from_fn(|i| poly::nodes(N)[i]);
    let mut todo: Vec<(Range, Range, u32)> = vec![(all.0, all.1, 0)];
    let (mut count, mut out) = (0, Settled::Clear);
    while let Some((u, v, depth)) = todo.pop() {
        count += 1;
        if count > MOST {
            return Settled::Not;
        }
        let rows = (xs.map(|x| mix(u, x)), xs.map(|x| mix(v, x)));
        let Some(vals) = (f.grid)(&rows.0, &rows.1) else { continue };
        let mut c = Net::new(&vals);
        let off = [(0.29, 0.63), (0.77, 0.21)]
            .map(|(x, y)| (c.eval(x, y).0 - (f.at)(mix(u, x), mix(v, y))).abs());
        let (mut lo, mut hi) = c.range();
        let err = 4.0 * off[0].max(off[1]) + 1e-15 * lo.abs().max(hi.abs());
        (lo, hi) = (lo - err, hi + err);
        let tiny = if f.signed { SAME } else { 2.0 * SAME * lo.max(0.0).sqrt() + SAME * SAME };
        // In what follows the least value is wanted.
        let crosses = f.signed && lo < 0.0 && hi > 0.0;
        if crosses {
            out = Settled::Crosses;
        } else if (f.square)(if hi <= 0.0 { hi - tiny } else { (lo + tiny).max(0.0) }) > limit.get()
        {
            // Not closer than what is known, by more than matters.
            continue;
        }
        if f.signed && hi <= 0.0 {
            c.flip();
            (lo, hi) = (-hi, -lo);
        }
        let middle = (mix(u, 0.5), mix(v, 0.5));
        if hi - lo <= tiny || depth == DEEP {
            emit(middle.0, middle.1);
            continue;
        }
        let slack = 2.0 * (N * N) as f64 * err;
        let (du, dv) = (c.slopes(false), c.slopes(true));
        if [du, dv].iter().any(|d| d.0 > slack || d.1 < -slack) {
            continue;
        }
        let slack = 4.0 * sq((N * N) as f64) * err;
        let [a, b, m] = c.bends();
        // A saddle has no lowest place.
        let across = m.0.max(-m.1) - slack;
        let along = |x: Range| x.0.abs().max(x.1.abs()) + slack;
        if across > 0.0 && sq(across) > along(a) * along(b) {
            continue;
        }
        let m = m.0.abs().max(m.1.abs());
        // The least and the largest that the function bends in any direction.
        let least = |a: f64, b: f64| 0.5 * (a + b - (sq(a - b) + 4.0 * m * m).sqrt()) - slack;
        if !crosses && (a.1 < -slack || b.1 < -slack) {
            continue;
        }
        let up = least(a.0, b.0) >= -tiny;
        if up || (crosses && least(-a.1, -b.1) >= -tiny) {
            if !up {
                c.flip();
            }
            let (x, y) = c.bottom();
            emit(mix(u, x), mix(v, y));
            continue;
        }
        // Halve the direction in which it bends more.
        let halves = |r: Range| {
            let m = mix(r, 0.4871);
            [(m, r.1), (r.0, m)]
        };
        let (p, q) = (a.0.abs().max(a.1.abs()), b.0.abs().max(b.1.abs()));
        if p > q || (p == q && depth % 2 == 0) {
            todo.extend(halves(u).map(|u| (u, v, depth + 1)));
        } else {
            todo.extend(halves(v).map(|v| (u, v, depth + 1)));
        }
    }
    out
}

/// Bernstein coefficients of a polynomial of degree `N` in each of two parameters.
struct Net(Grid);

impl Net {
    /// From its values at the nodes.
    fn new(vals: &Grid) -> Net {
        let rows = vals.map(|r| poly::bernstein(&r));
        let mut c = [[0.0; M]; M];
        for j in 0..M {
            let column = poly::bernstein(&rows.map(|r| r[j]));
            (0..M).for_each(|i| c[i][j] = column[i]);
        }
        Net(c)
    }

    fn flip(&mut self) {
        self.0.iter_mut().flatten().for_each(|x| *x = -*x);
    }

    fn range(&self) -> Range {
        around(self.0.iter().flatten().copied())
    }

    /// Bounds of the derivative in one of the parameters.
    fn slopes(&self, second: bool) -> Range {
        let c = &self.0;
        let step =
            |i: usize, j: usize| if second { c[j][i + 1] - c[j][i] } else { c[i + 1][j] - c[i][j] };
        let (lo, hi) =
            around((0..N).flat_map(|i| (0..M).map(move |j| (i, j))).map(|(i, j)| step(i, j)));
        (lo * N as f64, hi * N as f64)
    }

    /// Bounds of the second derivatives: both in the first, both in the second, and
    /// one in each.
    fn bends(&self) -> [Range; 3] {
        let c = &self.0;
        let k = (N * (N - 1)) as f64;
        let both = |f: &dyn Fn(usize, usize) -> f64| {
            around((0..N - 1).flat_map(|i| (0..M).map(move |j| (i, j))).map(|(i, j)| k * f(i, j)))
        };
        let mixed = |i: usize, j: usize| c[i + 1][j + 1] - c[i + 1][j] - c[i][j + 1] + c[i][j];
        [
            both(&|i, j| c[i + 2][j] - 2.0 * c[i + 1][j] + c[i][j]),
            both(&|i, j| c[j][i + 2] - 2.0 * c[j][i + 1] + c[j][i]),
            around(
                (0..N)
                    .flat_map(|i| (0..N).map(move |j| (i, j)))
                    .map(|(i, j)| (N * N) as f64 * mixed(i, j)),
            ),
        ]
    }

    /// The value, the slopes and the second derivatives at a place.
    fn eval(&self, x: f64, y: f64) -> (f64, [f64; 2], [f64; 3]) {
        let (a, b) = (basis(x), basis(y));
        let sum = |a: &[f64; M], b: &[f64; M]| -> f64 {
            (0..M).map(|i| a[i] * (0..M).map(|j| self.0[i][j] * b[j]).sum::<f64>()).sum()
        };
        (
            sum(&a[0], &b[0]),
            [sum(&a[1], &b[0]), sum(&a[0], &b[1])],
            [sum(&a[2], &b[0]), sum(&a[1], &b[1]), sum(&a[0], &b[2])],
        )
    }

    /// The lowest place of a function that bends upwards.
    fn bottom(&self) -> (f64, f64) {
        let (mut x, mut y) = (0.5, 0.5);
        for _ in 0..30 {
            let (_, [gx, gy], [a, m, b]) = self.eval(x, y);
            // Sides of the square that are in the way.
            let held = |x: f64, g: f64| (x <= 0.0 && g >= 0.0) || (x >= 1.0 && g <= 0.0);
            // A little more bend keeps the step finite where the bottom is a valley.
            let more = 1e-12 * (a.abs() + b.abs()) + 1e-300;
            let (a, b) = (a.max(0.0) + more, b.max(0.0) + more);
            let (dx, dy) = match (held(x, gx), held(y, gy)) {
                (true, true) => break,
                (true, false) => (0.0, -gy / b),
                (false, true) => (-gx / a, 0.0),
                _ => {
                    let det = a * b - m * m;
                    if det > 1e-14 * a * b {
                        ((m * gy - b * gx) / det, (m * gx - a * gy) / det)
                    } else if a > b {
                        (-gx / a, 0.0)
                    } else {
                        (0.0, -gy / b)
                    }
                }
            };
            let next = ((x + dx).clamp(0.0, 1.0), (y + dy).clamp(0.0, 1.0));
            let step = (next.0 - x).abs() + (next.1 - y).abs();
            (x, y) = next;
            if step.is_nan() || step <= 1e-13 {
                break;
            }
        }
        (x, y)
    }
}

fn around(x: impl Iterator<Item = f64>) -> Range {
    x.fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| (r.0.min(x), r.1.max(x)))
}

/// The Bernstein polynomials of degree `N` at a place, with first and second
/// derivatives.
fn basis(x: f64) -> [[f64; M]; 3] {
    let y = 1.0 - x;
    // Of each degree from those of the one before.
    let mut b = [0.0; M];
    b[0] = 1.0;
    let mut out = [[0.0; M]; 3];
    for n in 0..=N {
        if n + 2 == N {
            for i in 0..M {
                let at = |k: usize| if i >= k && i - k <= n { b[i - k] } else { 0.0 };
                out[2][i] = (N * (N - 1)) as f64 * (at(2) - 2.0 * at(1) + at(0));
            }
        }
        if n + 1 == N {
            for i in 0..M {
                let at = |k: usize| if i >= k && i - k <= n { b[i - k] } else { 0.0 };
                out[1][i] = N as f64 * (at(1) - at(0));
            }
        }
        if n == N {
            out[0] = b;
            break;
        }
        for i in (0..=n + 1).rev() {
            b[i] = b[i] * y + if i > 0 { b[i - 1] * x } else { 0.0 };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Rng;

    #[test]
    fn nets_agree_with_what_they_were_made_from() {
        let f = |x: f64, y: f64| x * x * x * y - 2.0 * x * y * y + 0.5 * y - 3.0;
        let xs = poly::nodes(N);
        let c = Net::new(&std::array::from_fn(|i| std::array::from_fn(|j| f(xs[i], xs[j]))));
        for (x, y) in [(0.0, 0.0), (0.3, 0.8), (1.0, 0.4)] {
            let (v, d, b) = c.eval(x, y);
            assert!((v - f(x, y)).abs() < 1e-13);
            assert!((d[0] - (3.0 * x * x * y - 2.0 * y * y)).abs() < 1e-12);
            assert!((d[1] - (x * x * x - 4.0 * x * y + 0.5)).abs() < 1e-12);
            assert!((b[0] - 6.0 * x * y).abs() < 1e-11 && (b[2] + 4.0 * x).abs() < 1e-11);
            assert!((b[1] - (3.0 * x * x - 4.0 * y)).abs() < 1e-11);
        }
    }

    /// Functions with several valleys: the lowest place is always found.
    #[test]
    fn the_least_value_is_found_among_many_valleys() {
        let mut r = Rng::new(6);
        for round in 0..200 {
            let k: Vec<f64> = (0..8).map(|_| r.unit()).collect();
            let signed = round % 2 == 1;
            let f = |x: f64, y: f64| {
                let wave = libm::sin(4.0 * k[0] * x + 5.0 * k[1] * y + 6.0 * k[2])
                    + libm::cos(6.0 * k[3] * y - 3.0 * k[4] * x + k[5])
                    + 0.4 * (x - k[6]) * (y - k[7]);
                (wave + 6.0) * if round % 4 == 1 { -1.0 } else { 1.0 }
            };
            let limit = Cell::new(f64::INFINITY);
            let mut best = f64::INFINITY;
            let grid = |xs: &[f64; M], ys: &[f64; M]| Some(xs.map(|x| ys.map(|y| f(x, y))));
            let square = |x: f64| if signed { x * x } else { x };
            let gap = Gap { grid: &grid, at: &f, square: &square, signed };
            let end = settle(&gap, ((-1.0, 2.0), (0.0, 3.0)), &limit, &mut |x, y| {
                best = best.min(f(x, y).abs());
                limit.set(if signed { best * best } else { best });
            });
            assert_ne!(end, Settled::Not);
            let mut brute = f64::INFINITY;
            // On the border nothing has to be found.
            let mut border = f64::INFINITY;
            for i in 0..=300 {
                for j in 0..=300 {
                    let v = f(-1.0 + i as f64 * 0.01, j as f64 * 0.01).abs();
                    brute = brute.min(v);
                    if i % 300 == 0 || j % 300 == 0 {
                        border = border.min(v);
                    }
                }
            }
            assert!(best <= brute + 1e-9 || border <= brute, "{round}: {best} {brute}");
        }
    }
}
