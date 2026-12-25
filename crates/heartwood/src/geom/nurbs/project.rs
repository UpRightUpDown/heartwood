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
//! 2. From its value, slope and second derivatives at one place, `F` cannot fall
//!    below zero. This settles the piece that holds the answer, where `F` curves
//!    upwards, and pieces with an edge from which `F` rises.
//!
//! Before either of them, a plane that keeps all control points at a distance
//! settles most pieces in much less time.
//!
//! A piece that passes no test is cut in two. Curves are pieces of degree zero
//! in `v`.
//!
//! Rounding in a squared distance grows with the square of the size of the
//! piece. Next to the shape the distance is small and that error can be more
//! than all of its square. The tests therefore count it against the piece. A
//! smaller piece has a smaller error, so cutting it goes on until the digits
//! are good enough.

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
    /// What the proofs let pass: how far a squared distance may be below that of
    /// `best`.
    pub short: f64,
    /// The same as `short` for the piece that was looked at last.
    open: f64,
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

/// Bounds on the second derivatives of `F` over a piece, in positions from 0
/// to 1: the smallest `Fuu` and `Fvv` and the largest `|Fuv|`.
struct Bend {
    uu: f64,
    vv: f64,
    uv: f64,
    /// Which direction bends `F` more.
    split_v: bool,
}

/// What is known of `F` on a piece.
struct Shape {
    bend: Bend,
    /// The least square of the weight.
    least: f64,
    /// Where the distance seems to be smallest, from 0 to 1 each way.
    near: (f64, f64),
    /// `F` is nowhere negative.
    clear: bool,
}

impl Bend {
    /// How far `F` can fall below its value at a position with these slopes.
    fn drop(&self, u: Slope, v: Slope) -> f64 {
        // From an edge with a steep rise into the piece, `F` is nowhere lower than
        // on that edge.
        let steep = |s: Slope, a: f64| s.edge && s.g >= self.uv - 0.5 * a.min(0.0);
        if steep(u, self.uu) {
            return v.drop(self.vv);
        }
        if steep(v, self.vv) {
            return u.drop(self.uu);
        }
        // When Fuv^2 <= k^2 Fuu Fvv with k below one, F bends at least as much
        // as without Fuv but with the other two scaled by 1 - k.
        let k = if self.uu > 0.0 && self.vv > 0.0 {
            self.uv / (self.uu * self.vv).sqrt()
        } else {
            f64::INFINITY
        };
        if k < 0.999 {
            u.drop((1.0 - k) * self.uu) + v.drop((1.0 - k) * self.vv)
        } else {
            self.uv + u.drop(self.uu) + v.drop(self.vv)
        }
    }
}

/// The slope of `F` in one direction. At an edge of the piece with a rise into the
/// piece, `g` is that rise.
#[derive(Clone, Copy)]
struct Slope {
    g: f64,
    edge: bool,
}

impl Slope {
    fn new(g: f64, x: f64) -> Slope {
        let into = if x == 0.0 { g } else { -g };
        if (x == 0.0 || x == 1.0) && into >= 0.0 {
            Slope { g: into, edge: true }
        } else {
            Slope { g: g.abs(), edge: false }
        }
    }

    /// How far `F` can fall in this direction when its second derivative is at
    /// least `a`.
    fn drop(self, a: f64) -> f64 {
        if self.edge {
            (-0.5 * a - self.g).max(0.0)
        } else if a > 0.0 {
            (self.g * self.g / (2.0 * a)).min(self.g)
        } else {
            self.g - 0.5 * a
        }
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
            short: 0.0,
            open: 0.0,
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
                self.short = f64::INFINITY;
                return;
            }
            match self.settle(piece, at, slack) {
                None => self.nets.truncate(at),
                Some((split_v, near)) => self.split(piece, at, split_v, near),
            }
        }
    }

    /// Tries to prove that the piece holds nothing closer than `best`, after
    /// improving `best` where that is easy. Returns the direction to split in,
    /// and where the closest point seems to be, when it cannot.
    fn settle(&mut self, piece: Piece, at: usize, slack: f64) -> Option<(bool, (f64, f64))> {
        // How much closer a point may be without being looked for. The second part
        // is the rounding in the coefficients, which grows with the distance and
        // not with the size of the piece. Without it no piece at an even distance
        // would ever be settled, however small it is.
        let (noise, part) = (self.noise, 2.0 * self.rounding_part());
        let miss = |d: f64| (8.0 * noise + part * d) * slack;
        // The same in the squared distance.
        let loss = |best: Foot| {
            let d = best.d2.sqrt();
            let miss = miss(d);
            if d <= miss { best.d2 } else { miss * (2.0 * d - miss) }
        };
        let reach = |best: Foot| best.d2.sqrt() - miss(best.d2.sqrt());
        if self.beyond(at, reach(self.best)) {
            self.short = self.short.max(loss(self.best));
            return None;
        }
        let lerp = |r: (f64, f64), x: f64| r.0 * (1.0 - x) + r.1 * x;
        let refine = self.refine;
        let down = |(x, y): (f64, f64)| refine(lerp(piece.u, x), lerp(piece.v, y));
        // The coefficients of `F` take long to find, so first try to come closer
        // from the control point that is nearest.
        let start = self.nearest(at);
        if self.value(at, start).0 < 0.0 {
            let foot = down(start);
            if foot.d2 < self.best.d2 {
                self.best = foot;
                if reach(foot) <= 0.0 || self.beyond(at, reach(foot)) {
                    self.short = self.short.max(loss(foot));
                    return None;
                }
            }
        }
        self.square(at);
        let mut next = None;
        for attempt in 0..3 {
            let loss = loss(self.best);
            if reach(self.best) <= 0.0 {
                self.short = self.short.max(loss);
                return None;
            }
            let Shape { bend, least, near, clear } = self.shape(loss);
            let floor = loss * least;
            let covered = |from: (f64, f64)| self.covered(at, from, &bend, floor);
            if clear || covered(self.within(&piece, self.best)) || covered(near) {
                self.short = self.short.max(loss);
                return None;
            }
            next = Some((bend.split_v, near));
            let level = Slope { g: 0.0, edge: false };
            let convex = bend.drop(level, level) <= floor;
            if attempt == 2 || !(convex || self.value(at, near).0 < 0.0) {
                break;
            }
            let foot = down(near);
            if foot.d2 < self.best.d2 {
                self.best = foot;
            } else if convex && self.covered(at, self.within(&piece, foot), &bend, floor) {
                self.short = self.short.max(loss);
                return None;
            } else {
                break;
            }
        }
        next
    }

    /// The position of the control point that is nearest to the target.
    fn nearest(&self, at: usize) -> (f64, f64) {
        let (mut low, mut low_at) = (f64::INFINITY, 0);
        for (i, h) in self.nets[at..].iter().enumerate() {
            let d2 = h[0] * h[0] + h[1] * h[1] + h[2] * h[2];
            if d2 < low * h[3] * h[3] {
                (low, low_at) = (d2 / (h[3] * h[3]), i);
            }
        }
        position(low_at, self.degree.0 + 1, self.degree.1 + 1)
    }

    /// True when a plane at the distance `reach` from the target has all control
    /// points of the piece on its far side.
    ///
    /// The normal of the plane comes from Gilbert's method, which walks to the
    /// point of the hull that is closest to the target.
    fn beyond(&self, at: usize, reach: f64) -> bool {
        let net = &self.nets[at..];
        let point = |h: &Hom| [h[0] / h[3], h[1] / h[3], h[2] / h[3]];
        let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (first, last) = (point(&net[0]), point(&net[net.len() - 1]));
        let mut x = [0, 1, 2].map(|k| 0.5 * (first[k] + last[k]));
        for _ in 0..6 {
            let size = dot(&x, &x).sqrt();
            if !(size > reach) {
                return false;
            }
            let to = x.map(|c| c / size);
            let (mut low, mut low_at) = (f64::INFINITY, 0);
            for (i, h) in net.iter().enumerate() {
                let d = h[0] * to[0] + h[1] * to[1] + h[2] * to[2];
                if d < low * h[3] {
                    (low, low_at) = (d / h[3], i);
                }
            }
            if low >= reach + 2.0 * self.noise {
                return true;
            }
            // The point nearest to the target on the way to that control point.
            let s = point(&net[low_at]);
            let way = [0, 1, 2].map(|k| s[k] - x[k]);
            let k = -dot(&x, &way) / dot(&way, &way);
            if !(k > 0.0) {
                return false;
            }
            let k = k.min(1.0);
            x = [0, 1, 2].map(|c| x[c] + way[c] * k);
        }
        false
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

    /// Rounding in a coefficient of the squared distance, as a part of its terms.
    fn rounding_part(&self) -> f64 {
        4.0 * (4 + self.degree.0 + self.degree.1) as f64 * f64::EPSILON
    }

    /// The shape of `F` from its Bernstein coefficients.
    fn shape(&mut self, loss: f64) -> Shape {
        let (m, n) = (2 * self.degree.0 + 1, 2 * self.degree.1 + 1);
        let best = self.best.d2;
        let rel = self.rounding_part();
        let (mut error, mut least, mut clear) = (0.0f64, f64::INFINITY, true);
        let (mut low, mut low_at) = (f64::INFINITY, 0);
        for (i, &[nn, ww, size]) in self.squares.iter().enumerate() {
            let f = nn - best * ww;
            let e = rel * (size + best * ww) + 2.0 * self.noise * (size * ww).sqrt();
            self.f[i] = f;
            error = error.max(e);
            least = least.min(ww);
            clear &= f - e >= -loss * ww;
            if nn < low * ww {
                (low, low_at) = (nn / ww, i);
            }
        }
        // The squared distance is a mean of the ratios, so none is below the
        // smallest one.
        self.open = best - low;
        Shape { bend: self.bend(m, n, error), least, near: position(low_at, m, n), clear }
    }

    /// `error` is the rounding error in `F`.
    fn bend(&self, m: usize, n: usize, error: f64) -> Bend {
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
            uu: (uu - 4.0 * error) * du * (du - 1.0),
            vv: if flat { 0.0 } else { (vv - 4.0 * error) * dv * (dv - 1.0) },
            uv: if flat { 0.0 } else { (uv + 4.0 * error) * du * dv },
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

    /// The position in the piece that is nearest to `foot`.
    fn within(&self, piece: &Piece, foot: Foot) -> (f64, f64) {
        (place(foot.u, piece.u, self.period.0), place(foot.v, piece.v, self.period.1))
    }

    /// True when the bend of `F` proves that it stays above `-floor` on the
    /// whole piece, given its value and slope at one position.
    fn covered(&self, at: usize, (x, y): (f64, f64), bend: &Bend, floor: f64) -> bool {
        let (f, gu, gv) = self.value(at, (x, y));
        f - bend.drop(Slope::new(gu, x), Slope::new(gv, y)) >= -floor
    }

    /// Replaces the last piece by two parts, the more promising one last.
    ///
    /// Cutting through the best point found makes `F` start from zero with no
    /// slope in both parts, so that its coefficients are more often positive.
    /// Without such a point the cut is in the middle.
    fn split(&mut self, piece: Piece, at: usize, split_v: bool, near: (f64, f64)) {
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
            // Too small to divide: the parameters have no more digits.
            self.short = self.short.max(self.open);
            self.nets.truncate(at);
            return;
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

/// The position from 0 to 1 each way of a coefficient in a net of `m` by `n`.
fn position(k: usize, m: usize, n: usize) -> (f64, f64) {
    let part = |i: usize, n: usize| if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 };
    (part(k % m, m), part(k / m, n))
}
