//! Global closest point search on Bezier pieces.
//!
//! The squared distance from a point to a rational piece is `N / W`, two
//! polynomials whose Bernstein coefficients follow from the control points.
//! With `best` the smallest squared distance found so far, a piece cannot hold
//! a closer point when `F = N - best W` is nowhere negative on it. Two tests
//! prove that:
//!
//! 1. All Bernstein coefficients of `F` are at least zero. This settles pieces
//!    that are clearly farther away, and also pieces at a constant distance,
//!    such as a sphere seen from its centre.
//! 2. `F` curves upwards and its slope at the point found is zero. This settles
//!    the piece that holds the answer.
//!
//! A piece that passes neither test is cut in two. Curves are pieces of degree zero
//! in `v`.

use super::Hom;
use super::basis::{self, BINOMIAL};
use crate::math::Point;

/// A point on the shape with its squared distance from the target.
#[derive(Clone, Copy, Debug)]
pub(super) struct Foot {
    pub u: f64,
    pub v: f64,
    pub d2: f64,
}

/// Rounding error in a squared distance, given that in the distance. Near a
/// minimum the last Newton steps change the squared distance by less.
pub(super) fn rounding(d2: f64, noise: f64) -> f64 {
    8.0 * f64::EPSILON * d2 + 2.0 * noise * (d2.sqrt() + noise)
}

pub(super) struct Search<'a> {
    degree: (usize, usize),
    target: Point,
    /// Rounding error in the distance between a control point and the target.
    noise: f64,
    /// Periods in `u` and `v`, zero for open directions.
    period: (f64, f64),
    pub best: Foot,
    /// No point has a squared distance below that of `best` less this. It holds
    /// the margins that the proofs needed and the rounding in them.
    pub gap: f64,
    /// Walks downhill from a parameter to a nearby minimum.
    refine: &'a dyn Fn(f64, f64) -> Foot,
    stack: Vec<Piece>,
    /// Control points of the pieces on the stack, relative to the target.
    nets: Vec<Hom>,
    /// Bernstein coefficients of `N`, `W` and of `N` with all terms made
    /// positive, which measures its rounding error.
    squares: Vec<[f64; 3]>,
    f: Vec<f64>,
}

#[derive(Clone, Copy)]
struct Piece {
    u: (f64, f64),
    v: (f64, f64),
}

/// What is known about a piece.
enum Next {
    /// No point of it has a squared distance below the best one less this.
    Done(f64),
    /// It has to be cut. The closest point seems to be at `near`, and `short` is
    /// how far below the best one a squared distance may be.
    Split { along_v: bool, near: (f64, f64), short: f64 },
}

/// Rounding error in a coefficient of the squared distance, as a part of its
/// terms.
const RELATIVE: f64 = 64.0 * f64::EPSILON;

/// Bounds on the second derivatives of `F` over a piece, in positions from 0
/// to 1: the smallest `Fuu` and `Fvv` and the largest `|Fuv|`.
struct Bend {
    uu: f64,
    vv: f64,
    uv: f64,
    /// Which direction bends `F` more.
    split_v: bool,
}

impl Bend {
    /// How far `F` can fall below its value at a point with slope `(gu, gv)`.
    fn drop(&self, gu: f64, gv: f64) -> f64 {
        // When Fuv^2 <= k^2 Fuu Fvv with k below one, F bends at least as much
        // as without Fuv but with the other two scaled by 1 - k.
        let k = if self.uu > 0.0 && self.vv > 0.0 {
            self.uv / (self.uu * self.vv).sqrt()
        } else {
            f64::INFINITY
        };
        let (a, b, cross) = if k < 0.999 {
            ((1.0 - k) * self.uu, (1.0 - k) * self.vv, 0.0)
        } else {
            (self.uu, self.vv, self.uv)
        };
        let along = |g: f64, a: f64| {
            if a > 0.0 {
                (g * g / (2.0 * a)).min(g.abs())
            } else {
                g.abs() - 0.5 * a
            }
        };
        cross + along(gu, a) + along(gv, b)
    }
}

impl<'a> Search<'a> {
    pub fn new(
        degree: (usize, usize),
        target: Point,
        noise: f64,
        period: (f64, f64),
        best: Foot,
        refine: &'a dyn Fn(f64, f64) -> Foot,
    ) -> Self {
        let size = (degree.0 + 1) * (degree.1 + 1);
        let coeffs = (2 * degree.0 + 1) * (2 * degree.1 + 1);
        Search {
            degree,
            target,
            noise,
            period,
            best,
            gap: rounding(best.d2, noise),
            refine,
            stack: Vec::with_capacity(16),
            nets: Vec::with_capacity(16 * size),
            squares: vec![[0.0; 3]; coeffs],
            f: vec![0.0; coeffs],
        }
    }

    /// Searches one piece, whose control points have the `u` index fastest, and
    /// updates `best`.
    pub fn visit(&mut self, u: (f64, f64), v: (f64, f64), net: &[Hom]) {
        let (p, size) = (self.target, net.len());
        self.nets.clear();
        self.nets.extend(net.iter().map(|h| {
            [
                h[0] - p.x * h[3],
                h[1] - p.y * h[3],
                h[2] - p.z * h[3],
                h[3],
            ]
        }));
        // The rounding error of all comparisons in this patch, from its farthest
        // control point.
        let far2 = |h: &Hom| (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]) / (h[3] * h[3]);
        let far2 = self.nets.iter().map(far2).fold(0.0, f64::max);
        let error = RELATIVE * (far2 + self.best.d2) + 4.0 * self.noise * far2.sqrt();
        let mut need = 0.0f64;
        self.stack.push(Piece { u, v });
        let mut count = 0u32;
        while let Some(piece) = self.stack.pop() {
            let at = self.nets.len() - size;
            // The margin is that of rounding for the first 2048 pieces, which is
            // more than a patch of degree 15 with a hundred equal minima needs.
            // Then it doubles every 32 pieces and passes everything after 1472
            // more. So the search ends even where rounding decides every
            // comparison.
            let slack = (1u64 << (count.saturating_sub(2048) / 32).min(52)) as f64;
            count += 1;
            if count > 4096 {
                // Only reached when coordinates overflow to infinity.
                self.stack.clear();
                self.gap = f64::INFINITY;
                return;
            }
            match self.settle(piece, at, slack) {
                Next::Done(short) => {
                    need = need.max(short);
                    self.nets.truncate(at);
                }
                Next::Split { along_v, near, short } => {
                    if !self.split(piece, at, along_v, near) {
                        need = need.max(short);
                    }
                }
            }
        }
        self.gap = self.gap.max(need + error);
    }

    /// Tries to prove that the piece holds nothing closer than `best`, after
    /// improving `best` where that is easy.
    fn settle(&mut self, piece: Piece, at: usize, slack: f64) -> Next {
        let (m, n) = (2 * self.degree.0 + 1, 2 * self.degree.1 + 1);
        self.square(at);
        let rel = RELATIVE * slack;
        let abs = 4.0 * self.noise * slack;
        let mut next = Next::Done(0.0);
        for attempt in 0..3 {
            let best = self.best.d2;
            let (mut floor, mut done) = (f64::INFINITY, true);
            let (mut low, mut low_at) = (f64::INFINITY, 0);
            for (i, &[nn, ww, size]) in self.squares.iter().enumerate() {
                let f = nn - best * ww;
                let margin = rel * (size + best * ww) + abs * (size * ww).sqrt();
                self.f[i] = f;
                floor = floor.min(margin);
                done &= f >= -margin;
                if nn < low * ww {
                    (low, low_at) = (nn / ww, i);
                }
            }
            // The squared distance is a mean of the ratios, so none is below the
            // smallest one.
            let short = (best - low).max(0.0);
            if done {
                return Next::Done(short);
            }
            let bend = self.bend(m, n);
            if self.covered(&piece, at, self.best, &bend, floor) {
                return Next::Done(self.over_weight(floor));
            }
            let near = (
                (low_at % m) as f64 / (m - 1) as f64,
                if n > 1 {
                    (low_at / m) as f64 / (n - 1) as f64
                } else {
                    0.0
                },
            );
            next = Next::Split { along_v: bend.split_v, near, short };
            let convex = bend.drop(0.0, 0.0) <= floor;
            if attempt == 2 || !(convex || self.value(at, near).0 < 0.0) {
                break;
            }
            let lerp = |r: (f64, f64), x: f64| r.0 * (1.0 - x) + r.1 * x;
            let foot = (self.refine)(lerp(piece.u, near.0), lerp(piece.v, near.1));
            if foot.d2 < self.best.d2 {
                self.best = foot;
            } else if convex && self.covered(&piece, at, foot, &bend, floor) {
                return Next::Done(self.over_weight(floor));
            } else {
                break;
            }
        }
        next
    }

    /// What a value of `F` can be as a squared distance.
    fn over_weight(&self, f: f64) -> f64 {
        f / self.squares.iter().map(|s| s[1]).fold(f64::INFINITY, f64::min)
    }

    /// Bernstein coefficients of the squared distance.
    fn square(&mut self, at: usize) {
        basis::wide(
            #[inline(always)]
            || match self.degree {
                (3, 3) => self.square_in::<4>(3, 3, at),
                (2, 2) => self.square_in::<3>(2, 2, at),
                (p @ 0..=5, q @ 0..=5) => self.square_in::<6>(p, q, at),
                (p, q) => self.square_in::<{ super::MAX_DEGREE + 1 }>(p, q, at),
            },
        );
    }

    #[inline(always)]
    fn square_in<const C: usize>(&mut self, p: usize, q: usize, at: usize) {
        let m = 2 * p + 1;
        let net = &self.nets[at..];
        self.squares.fill([0.0; 3]);
        // The binomials turn a product of two Bernstein polynomials into one of
        // twice the degree. Put them on the points first, with the length of
        // each point in a fifth place.
        let mut scaled = [[[0.0; 5]; C]; C];
        for b in 0..=q {
            for a in 0..=p {
                let h = &net[b * (p + 1) + a];
                let k = BINOMIAL[q][b] * BINOMIAL[p][a];
                let size = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt();
                scaled[b][a] = [h[0] * k, h[1] * k, h[2] * k, h[3] * k, size * k];
            }
        }
        // Each pair of rows once.
        for b in 0..=q {
            for d in b..=q {
                let twice = if d > b { 2.0 } else { 1.0 };
                let out = &mut self.squares[(b + d) * m..][..m];
                for a in 0..=p {
                    let h = scaled[b][a].map(|v| v * twice);
                    for (g, o) in scaled[d][..=p].iter().zip(&mut out[a..]) {
                        o[0] += h[0] * g[0] + h[1] * g[1] + h[2] * g[2];
                        o[1] += h[3] * g[3];
                        o[2] += h[4] * g[4];
                    }
                }
            }
        }
        for (b, line) in self.squares.chunks_exact_mut(m).enumerate() {
            for (a, o) in line.iter_mut().enumerate() {
                let k = 1.0 / (BINOMIAL[2 * q][b] * BINOMIAL[2 * p][a]);
                *o = o.map(|v| v * k);
            }
        }
    }

    fn bend(&self, m: usize, n: usize) -> Bend {
        let f = &self.f;
        let (du, dv) = ((m - 1) as f64, (n - 1) as f64);
        let (mut uu, mut vv, mut uv) = (f64::INFINITY, f64::INFINITY, 0.0f64);
        let (mut most_u, mut most_v) = (0.0f64, 0.0f64);
        for j in 0..n {
            for i in 0..m {
                let k = j * m + i;
                if i + 2 < m {
                    let d = (f[k + 2] - f[k + 1]) - (f[k + 1] - f[k]);
                    uu = uu.min(d);
                    most_u = most_u.max(d.abs());
                }
                if j + 2 < n {
                    let d = (f[k + 2 * m] - f[k + m]) - (f[k + m] - f[k]);
                    vv = vv.min(d);
                    most_v = most_v.max(d.abs());
                }
                if i + 1 < m && j + 1 < n {
                    uv = uv.max(((f[k + m + 1] - f[k + m]) - (f[k + 1] - f[k])).abs());
                }
            }
        }
        let flat = n == 1;
        Bend {
            uu: uu * du * (du - 1.0),
            vv: if flat { 0.0 } else { vv * dv * (dv - 1.0) },
            uv: uv * du * dv,
            split_v: !flat && most_v * dv * (dv - 1.0) > most_u * du * (du - 1.0),
        }
    }

    /// `F` and its slopes at a position in the piece.
    fn value(&self, at: usize, (x, y): (f64, f64)) -> (f64, f64, f64) {
        let (p, q) = self.degree;
        let [h, hu, hv] = basis::surface::<2, 3>(p, q, &self.nets[at..], x, y);
        let best = self.best.d2;
        let dot = |a: &Hom, b: &Hom| a[0] * b[0] + a[1] * b[1] + a[2] * b[2] - best * a[3] * b[3];
        (dot(&h, &h), 2.0 * dot(&h, &hu), 2.0 * dot(&h, &hv))
    }

    /// True when the bend of `F` proves that it stays above `-floor` on the
    /// whole piece, given its value and slope at the position nearest to `foot`.
    fn covered(&self, piece: &Piece, at: usize, foot: Foot, bend: &Bend, floor: f64) -> bool {
        if bend.drop(0.0, 0.0) > floor {
            return false;
        }
        let x = place(foot.u, piece.u, self.period.0);
        let y = place(foot.v, piece.v, self.period.1);
        let (f, gu, gv) = self.value(at, (x, y));
        // At an edge of the piece a slope that rises inwards does no harm.
        let inward = |g: f64, x: f64| {
            if (x == 0.0 && g > 0.0) || (x == 1.0 && g < 0.0) {
                0.0
            } else {
                g
            }
        };
        f - bend.drop(inward(gu, x), inward(gv, y)) >= -floor
    }

    /// Replaces the last piece by two parts, the more promising one last.
    ///
    /// Cutting through the best point found makes `F` start from zero with no
    /// slope in both parts, so that its coefficients are more often positive.
    /// Without such a point the cut is in the middle. Returns false when the piece
    /// is too small to divide, and drops it.
    fn split(&mut self, piece: Piece, at: usize, split_v: bool, near: (f64, f64)) -> bool {
        let (p, q) = self.degree;
        let cut = |(a, b): (f64, f64), foot: f64, period: f64| {
            let x = place(foot, (a, b), period);
            let x = if (0.05..=0.95).contains(&x) { x } else { 0.5 };
            let t = a * (1.0 - x) + b * x;
            (t > a && t < b).then_some((x, t))
        };
        let cut_u = cut(piece.u, self.best.u, self.period.0);
        let cut_v = cut(piece.v, self.best.v, self.period.1);
        let split_v = (split_v && cut_v.is_some()) || cut_u.is_none();
        let Some((x, t)) = (if split_v { cut_v } else { cut_u }) else {
            // The parameters have no more digits.
            self.nets.truncate(at);
            return false;
        };
        let size = self.nets.len() - at;
        self.nets.extend_from_within(at..);
        let (net, first) = self.nets[at..].split_at_mut(size);
        let (mut low, mut high) = (piece, piece);
        let near = if split_v {
            for i in 0..=p {
                basis::split(net, first, i, p + 1, q, x);
            }
            (low.v.1, high.v.0) = (t, t);
            near.1
        } else {
            for j in 0..=q {
                basis::split(net, first, j * (p + 1), 1, p, x);
            }
            (low.u.1, high.u.0) = (t, t);
            near.0
        };
        if near > x {
            net.swap_with_slice(first);
            self.stack.extend([low, high]);
        } else {
            self.stack.extend([high, low]);
        }
        true
    }
}

/// The position from 0 to 1 in the range `(a, b)` that is nearest to `t`, or to
/// `t` moved by one period.
fn place(t: f64, (a, b): (f64, f64), period: f64) -> f64 {
    if b <= a {
        return 0.0;
    }
    let gap = |t: f64| (a - t).max(t - b).max(0.0);
    let nearer = |x: f64, y: f64| if gap(y) < gap(x) { y } else { x };
    let t = nearer(nearer(t, t - period), t + period);
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}
