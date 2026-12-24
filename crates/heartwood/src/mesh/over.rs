//! How far a free-form surface is from the triangles of its mesh.
//!
//! # The bound
//!
//! Nothing here is an estimate, unless it says so. Let `l` be the weights of a
//! place in a triangle, `c(l)` the place itself and `q(l)` parameters that are
//! those of the corners there. With the surface `S` and the normals `n_i` at the
//! corners,
//!
//! ```text
//! F(l) = S(q(l)) - c(l)      n(l) = sum of l_i n_i      G(l) = F(l) . n(l)
//! ```
//!
//! No place of the triangle is further from the surface than `F` is long there.
//! `G` is nearly all of that. `F` is zero at the corners, and the slope of `G`
//! along an edge `e` is exactly `-e . n_i` there, because the surface is tangent
//! to its own normal plane. So the corners tell all of a cubic function but for
//! one number, its value in the middle. What `G` differs from that cubic by
//! depends on fourth derivatives only, which [`super::sure`] bounds.
//!
//! The rest of `F` is along the surface. It comes from parameters that run
//! unevenly. In a small triangle `q(l)` can be a straight mix of the parameters
//! of the corners and the value in the middle can be bounded by third
//! derivatives. Where that does not decide, `q(l)` is given a bend that makes
//! up for the uneven run, and the surface is evaluated once, in the middle.
//!
//! Where that does not decide either the triangle is taken apart into four, with
//! new corners in the middle of its edges, about which the same is asked.
//!
//! # Exceptions
//!
//! Where a triangle crosses a line at which the first derivatives of the surface
//! jump there is no bound of this kind. The surface is evaluated at several
//! places there.

use super::bend::{Bends, Map};
use super::refine::largest;
use super::sure::{Crossed, Sure};
use crate::geom::nurbs::NurbsSurface;
use crate::math::vec::vec2;
use crate::math::{Point, Vec2, Vec3};

/// The surface may be higher between the places that were looked at than at any
/// of them. Only used where there is no bound.
const BETWEEN: f64 = 1.05;

/// How many times a triangle is taken apart to find out whether it is close
/// enough. Each time what is not known gets about 8 times smaller. That always
/// tells in the end, unless the height is just about at the limit, and then one
/// more point costs less.
const DEEPEST: u32 = 3;
const DEEPER: u32 = 8;

/// How far the place that stands for the foot of a corner may be beside it, in
/// parts of the limit. It only counts by its square where the height is near the
/// limit.
const ASIDE: f64 = 0.05;

/// Largest value on a triangle of the sum over the edges of
/// `|l_i l_j (l_i - l_j)|`.
const ODD: f64 = 0.1176;

/// What a function on a triangle may differ by from the cubic with the same
/// values and slopes at the corners and the same value in the middle: by a
/// fourth derivative of at most 1, by a third one that jumps by 1 across a line,
/// and by a second one that does. A step from one corner to another counts as 1.
const CUBIC: [f64; 3] = [1.0 / 310.0, 1.0 / 190.0, 1.0 / 61.0];

/// A place on the surface with its outward normal and the derivatives by the
/// parameters `x` and `y`.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub p: Point,
    pub n: Vec3,
    pub dx: Vec3,
    pub dy: Vec3,
}

/// A place on the surface as the corner of a triangle: with its parameters, as
/// seen from the others, and the cell of the table that holds them.
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    pub spot: Spot,
    pub q: Vec2,
    pub cell: [u16; 2],
}

/// Heights of the surface over the chord between two places, as far as the
/// normals at the ends can tell.
#[derive(Clone, Copy, Debug, Default)]
pub struct Arch {
    /// In the middle. Positive when the surface bends away from its outside.
    pub mid: f64,
    /// The largest size.
    pub most: f64,
}

/// A corner of a triangle that need not be on the surface itself.
#[derive(Clone, Copy)]
struct Node {
    at: Stop,
    /// The way from the corner to the surface at the same parameters.
    off: Vec3,
}

/// What is known about the height of a surface over a triangle.
struct Guess {
    high: f64,
    /// How far off that may be.
    doubt: f64,
}

/// Largest size on [0, 1] of the quadratic with the values `a` and `b` at the
/// ends that is `c y (1 - y)` above the straight line between them.
fn hump(a: f64, b: f64, c: f64) -> f64 {
    let ends = a.abs().max(b.abs());
    let off = b - a;
    if off.abs() >= c.abs() {
        return ends;
    }
    ends.max((0.5 * (a + b) + 0.25 * c + 0.25 * off * off / c).abs())
}

/// Largest size over a triangle of the quadratic with the values `h` at the
/// corners that is `m` above the straight line in the middle of each edge, the
/// first of which runs from corner 0 to 1.
#[inline]
fn dome(h: [f64; 3], m: [f64; 3]) -> f64 {
    // Where the slope is zero, in parts of the way to corners 1 and 2.
    let (a, b, c) = (8.0 * m[0], 4.0 * (m[0] + m[2] - m[1]), 8.0 * m[2]);
    let (u, v) = (h[1] - h[0] + 4.0 * m[0], h[2] - h[0] + 4.0 * m[2]);
    let det = a * c - b * b;
    let (x, y) = (u * c - v * b, a * v - b * u);
    let inside = if det > 0.0 {
        x > 0.0 && y > 0.0 && x + y < det
    } else {
        x < 0.0 && y < 0.0 && x + y > det
    };
    let top = if inside {
        (h[0] + 0.5 * (u * x + v * y) / det).abs()
    } else {
        0.0
    };
    if h == [0.0; 3] {
        return top.max(largest(m));
    }
    let edges = [0, 1, 2].map(|k| hump(h[k], h[(k + 1) % 3], 4.0 * m[k]));
    top.max(largest(edges))
}

/// Whether a triangle looks in quite another direction than the surface at one
/// of its corners.
pub fn tilted(c: [&Spot; 3]) -> bool {
    let n = (c[1].p - c[0].p).cross(c[2].p - c[0].p);
    let least = 0.25 * n.norm2();
    c.iter().any(|c| {
        let up = n.dot(c.n);
        up <= 0.0 || up * up < least
    })
}

impl Spot {
    /// The place `q` of the surface, whose derivatives by its own parameters are
    /// `du` and `dv`.
    #[inline]
    pub fn new(srf: &NurbsSurface, map: Map, q: Vec2, (p, du, dv): (Point, Vec3, Vec3)) -> Spot {
        let n = du.cross(dv);
        let l2 = n.norm2();
        let n = if l2 > 1e-14 * du.norm2() * dv.norm2() && l2 > 0.0 {
            n * (map.flip / l2.sqrt())
        } else {
            let uv = map.uv(q);
            srf.normal(uv.x, uv.y) * map.flip
        };
        let (dx, dy) = map.slopes(du, dv);
        Spot { p, n, dx, dy }
    }
}

/// The heights over the edge between two places.
#[inline]
pub fn arch(a: &Spot, b: &Spot) -> Arch {
    let e = b.p - a.p;
    let (s, t) = (e.dot(a.n), e.dot(b.n));
    let (mid, odd) = (0.125 * (t - s), 0.5 * (t + s).abs());
    // The cubic with these slopes. The odd part of it moves the highest place to
    // one side and makes it a little higher.
    let m = mid.abs();
    let most = m + (odd * odd).min(6.2 * m * odd) / (64.0 * m).max(1e-300);
    Arch { mid, most }
}

/// Sums over the corners of a triangle of the powers of the ways from its
/// middle: `|x|^3`, `x^2 |y|` and so on, then the same with two factors.
struct Moments([f64; 4], [f64; 3]);

impl Moments {
    #[inline]
    fn new(w: [Vec2; 3]) -> Moments {
        let (mut a, mut b) = ([0.0; 4], [0.0; 3]);
        for w in w {
            let (x, y) = (w.x.abs(), w.y.abs());
            let (xx, xy, yy) = (x * x, x * y, y * y);
            a = [a[0] + xx * x, a[1] + xx * y, a[2] + x * yy, a[3] + yy * y];
            b = [b[0] + xx, b[1] + xy, b[2] + yy];
        }
        Moments(a, b)
    }
}

/// A surface and the table of how it bends.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub srf: &'a NurbsSurface,
    pub map: Map,
    pub bends: &'a Bends,
}

impl Look<'_> {
    /// The surface at the parameters `q`.
    pub fn stop(&self, q: Vec2) -> Stop {
        let uv = self.map.uv(q);
        Stop {
            spot: Spot::new(self.srf, self.map, q, self.srf.d1(uv.x, uv.y)),
            q,
            cell: self.bends.cell_of(q),
        }
    }

    /// The heights over the edge between two places. Looks at the surface in the
    /// middle where the normals at the ends tell little about it, which is not
    /// enough to be sure.
    pub fn over(&self, a: &Stop, b: &Stop) -> Arch {
        let mut arch = arch(&a.spot, &b.spot);
        let x = (b.q.x - a.q.x).abs();
        let y = (b.q.y - a.q.y).abs();
        let doubt = match self.bends.sure.over([(a.cell, a.q), (b.cell, b.q), (b.cell, b.q)]) {
            Some((s, _)) => (quartic(&s.four, x, y) + 4.0 * a.spot.n.dist(b.spot.n) * cubic(&s.three, x, y)) / 384.0,
            None => f64::INFINITY,
        };
        if doubt > 0.05 * arch.most {
            let mid = self.stop((a.q + b.q) * 0.5);
            let off = a.spot.p.lerp(b.spot.p, 0.5) - mid.spot.p;
            arch.most = arch.most.max(off.dot(mid.spot.n).abs());
        }
        arch
    }

    /// Bound of the distance from the surface over the triangle between three
    /// places, or some distance above the limit. A distance above the limit may
    /// also stand for a triangle about which that could not be found out.
    #[inline]
    pub fn inside(&self, c: [&Stop; 3], limit: f64) -> f64 {
        let guess = self.guess(c, None, limit);
        if guess.high + guess.doubt <= limit {
            guess.high + guess.doubt
        } else if guess.high - guess.doubt > limit {
            guess.high
        } else {
            let c = c.map(|c| Node {
                at: *c,
                off: Vec3::ZERO,
            });
            self.apart([&c[0], &c[1], &c[2]], limit, 1)
        }
    }

    /// The same for a triangle whose corners need not be on the surface, by
    /// taking it apart.
    #[cold]
    fn apart(&self, c: [&Node; 3], limit: f64, depth: u32) -> f64 {
        let mids = [0, 1, 2].map(|k| self.halfway(c[k], c[(k + 1) % 3], limit));
        let [x, y, z] = &mids;
        let mut most = 0f64;
        for t in [[x, y, z], [c[0], x, z], [x, c[1], y], [z, y, c[2]]] {
            let guess = self.guess(t.map(|t| &t.at), Some(t.map(|t| t.off)), limit);
            let one = if guess.high + guess.doubt <= limit {
                guess.high + guess.doubt
            } else if guess.high - guess.doubt > limit {
                guess.high
            } else if depth >= 2 && guess.doubt == f64::INFINITY && self.jumps(t) {
                BETWEEN * guess.high
            } else if depth < DEEPEST
                || depth < DEEPER && (guess.high < 0.9 * limit || guess.high + 0.125 * guess.doubt < limit)
            {
                self.apart(t, limit, depth + 1)
            } else {
                guess.high.max(1.01 * limit)
            };
            most = most.max(one);
            if most > limit {
                break;
            }
        }
        most
    }

    /// A step from `q` that does not leave the surface. Close to a pole a short
    /// way can lead round it, and then there is no step.
    #[inline]
    fn step(&self, q: Vec2, step: Vec2) -> Vec2 {
        if self.bends.wraps(4.0 * step.x.abs(), 4.0 * step.y.abs()) {
            q
        } else {
            self.bends.hold(q + step)
        }
    }

    /// Parameters close to those of the foot of the middle of an edge. Those in
    /// the middle may be far from that where the parameters run unevenly.
    pub fn between(&self, a: &Stop, b: &Stop) -> Vec2 {
        let q = (a.q + b.q) * 0.5;
        let (s, t, d) = (&a.spot, &b.spot, b.q - a.q);
        let Some(way) = Dual::new((s.dx + t.dx) * 0.5, (s.dy + t.dy) * 0.5) else {
            return q;
        };
        // The difference of the slopes at the ends, as in `Edge`.
        let even = (s.dx - t.dx) * (0.5 * d.x) + (s.dy - t.dy) * (0.5 * d.y);
        self.step(q, way.of(even) * -0.25)
    }

    /// The middle of the edge between two corners.
    fn halfway(&self, a: &Node, b: &Node, limit: f64) -> Node {
        let mut at = self.stop(self.between(&a.at, &b.at));
        let p = a.at.spot.p.lerp(b.at.spot.p, 0.5);
        let mut off = at.spot.p - p;
        // What is left along the surface comes back in every smaller triangle, so
        // it has to go. Each step leaves about the square of it.
        for _ in 0..5 {
            let n = at.spot.n;
            if (off - n * off.dot(n)).norm2() <= ASIDE * ASIDE * limit * limit {
                break;
            }
            let Some(way) = Dual::new(at.spot.dx, at.spot.dy) else { break };
            let next = self.stop(self.step(at.q, -way.of(off)));
            let left = next.spot.p - p;
            if left.norm2() >= off.norm2() {
                break;
            }
            (at, off) = (next, left);
        }
        at.spot.p = p;
        Node { at, off }
    }

    /// Parameters close to those of the foot of the middle of a triangle.
    pub fn centre(&self, c: [&Stop; 3]) -> Vec2 {
        let third = 1.0 / 3.0;
        let q = (c[0].q + c[1].q + c[2].q) * third;
        let mean = |d: fn(&Spot) -> Vec3| (d(&c[0].spot) + d(&c[1].spot) + d(&c[2].spot)) * third;
        let Some(way) = Dual::new(mean(|s| s.dx), mean(|s| s.dy)) else {
            return q;
        };
        let e = Corners::new(c, None).edges;
        self.step(q, way.of(e[0].even + e[1].even + e[2].even) * (-1.0 / 9.0))
    }

    /// Whether first derivatives jump inside a triangle.
    fn jumps(&self, c: [&Node; 3]) -> bool {
        let (lo, hi) = range(c.map(|c| c.at.q));
        !self.bends.wraps(hi.x - lo.x, hi.y - lo.y) && self.bends.sure.over(c.map(|c| (c.at.cell, c.at.q))).is_none()
    }

    /// The largest height over a triangle, and how far off it may be. `off` are
    /// the ways from the corners to the surface, when they are not on it.
    #[inline]
    fn guess(&self, c: [&Stop; 3], off: Option<[Vec3; 3]>, limit: f64) -> Guess {
        let corners = Corners::new(c, off);
        // No place of a triangle is further from all three corners than its
        // longest side over the root of three. That is little for a triangle at a
        // pole, which may still reach far round the surface.
        let near = corners.long / 3f64.sqrt() + corners.high.map(f64::abs).into_iter().fold(0.0, f64::max) + corners.flat;
        if near <= limit {
            return Guess {
                high: corners.top,
                doubt: near - corners.top,
            };
        }
        let q = c.map(|c| c.q);
        let (lo, hi) = range(q);
        let (x, y) = (hi.x - lo.x, hi.y - lo.y);
        let sure = &self.bends.sure;
        // Half a turn is far more than a triangle can have.
        let known = !self.bends.wraps(x, y);
        let first = if known && c[0].cell == c[1].cell && c[1].cell == c[2].cell {
            let s = sure.get(c[0].cell);
            if s.pole.is_some() {
                corners.small(q, (x, y), &s.within(q), None)
            } else {
                corners.small(q, (x, y), s, None)
            }
        } else if known && let Some((s, crossed)) = sure.over(c.map(|c| (c.cell, c.q))) {
            corners.small(q, (x, y), &s, Some(&crossed))
        } else {
            return Guess {
                high: corners.top,
                doubt: f64::INFINITY,
            };
        };
        // Another look never finds that it is lower than that.
        if first.high + first.doubt <= limit || first.high > limit {
            return first;
        }
        self.middle(c, off, &corners).unwrap_or(first)
    }

    /// The same with one more look at the surface, in the middle of the triangle.
    /// Nothing where the parameters do not span the surface.
    fn middle(&self, c: [&Stop; 3], off: Option<[Vec3; 3]>, corners: &Corners) -> Option<Guess> {
        let third = 1.0 / 3.0;
        let s = c.map(|c| &c.spot);
        let mean = |v: [Vec3; 3]| (v[0] + v[1] + v[2]) * third;
        let way = Dual::new(mean(s.map(|s| s.dx)), mean(s.map(|s| s.dy)))?;
        // The bend of `q(l)` over each edge. It is that times the weights of both
        // corners.
        let mut bend = corners.edges.map(|e| way.of(e.even) * -1.0);
        let q = c.map(|c| c.q);
        let (mut lo, mut hi) = range(q);
        let wide = hi - lo;
        let most = |bend: &[Vec2; 3]| {
            let one = |v: [f64; 3]| v[0].abs().max(v[1].abs()).max(v[2].abs());
            vec2(one(bend.map(|b| b.x)), one(bend.map(|b| b.y)))
        };
        // The bend must not lead over the end of the surface.
        let mut far = most(&bend);
        let end = self.bends.hold(lo - far * third) - (lo - far * third) + (hi + far * third)
            - self.bends.hold(hi + far * third);
        if end.x > 0.0 {
            bend = bend.map(|b| vec2(0.0, b.y));
        }
        if end.y > 0.0 {
            bend = bend.map(|b| vec2(b.x, 0.0));
        }
        if end.x > 0.0 || end.y > 0.0 {
            far = most(&bend);
        }
        (lo, hi) = (lo - far * third, hi + far * third);
        let size = hi - lo;
        if self.bends.wraps(size.x, size.y) {
            return None;
        }
        let ends = [lo, hi].map(|q| (self.bends.cell_of(q), q));
        let (b, crossed) = if ends[0].0 == ends[1].0 {
            (self.bends.sure.get(ends[0].0).within([lo, hi, hi]), Crossed::default())
        } else {
            self.bends.sure.over([ends[0], ends[1], ends[1]])?
        };

        let at = (q[0] + q[1] + q[2]) * third + (bend[0] + bend[1] + bend[2]) * (1.0 / 9.0);
        let uv = self.map.uv(at);
        let f = self.srf.eval(uv.x, uv.y) - (s[0].p + ((s[1].p - s[0].p) + (s[2].p - s[0].p)) * third);
        let n = mean(s.map(|s| s.n));
        let n2 = n.norm2();
        // The square of the part along the surface.
        let flat = |v: Vec3| {
            let up = v.dot(n);
            (v.norm2() - up * up / n2).max(0.0)
        };
        let (mut even, mut odd) = (0f64, 0f64);
        let mut sum = Vec3::ZERO;
        for (k, e) in corners.edges.iter().enumerate() {
            let (s, t, b) = (s[k], s[if k == 2 { 0 } else { k + 1 }], bend[k]);
            let one = e.even + (s.dx + t.dx) * (0.5 * b.x) + (s.dy + t.dy) * (0.5 * b.y);
            let two = e.odd + (s.dx - t.dx) * (0.5 * b.x) + (s.dy - t.dy) * (0.5 * b.y);
            sum += one;
            even = even.max(flat(one));
            odd = odd.max(flat(two));
        }
        let (mut start, mut corner) = (Vec3::ZERO, 0.0);
        if let Some(off) = off {
            start = mean(off);
            corner = off.map(flat).into_iter().fold(0.0, f64::max).sqrt();
        }
        // What is in the middle that the corners do not tell.
        let extra = f - start - sum * (1.0 / 9.0);
        let [h, m] = [&corners.high, &corners.mids].map(|v| v[0] + v[1] + v[2]);
        let bubble = f.dot(n) - h * third - m * (4.0 / 9.0);

        // The largest first and second derivative of `q(l)` for a step from one
        // corner to another.
        let run = wide + far * 2.0;
        let turn = far * 2.5;
        let steps = Steps::new(&b, run, turn);
        let (rest, more) = steps.rest(c, &crossed, corners.turn);
        let flat = corner + even.sqrt() * third + ODD * odd.sqrt() + flat(extra).sqrt() + more;
        // The middle is lower than the edges tell, or higher.
        let side = |x: f64| x * bubble <= 0.0;
        let top = if corners.high.into_iter().chain(corners.mids).all(side) {
            corners.top.max(bubble.abs())
        } else {
            corners.top + bubble.abs()
        };
        Some(corners.total(top, ODD * corners.odd + rest, flat))
    }
}

/// Bound of the derivative over a step of at most `x` and `y`, from bounds of
/// its parts.
#[inline]
fn square(b: &[f64; 3], x: f64, y: f64) -> f64 {
    (b[0] * x + 2.0 * b[1] * y) * x + b[2] * y * y
}
#[inline]
fn cubic(b: &[f64; 4], x: f64, y: f64) -> f64 {
    ((b[0] * x + 3.0 * b[1] * y) * x + 3.0 * b[2] * y * y) * x + b[3] * y * y * y
}
#[inline]
fn quartic(b: &[f64; 5], x: f64, y: f64) -> f64 {
    let yy = y * y;
    ((b[0] * x + 4.0 * b[1] * y) * x + 6.0 * b[2] * yy) * x * x + (4.0 * b[3] * x + b[4] * y) * yy * y
}

/// The vectors that turn a way along the surface into steps of the parameters.
struct Dual {
    x: Vec3,
    y: Vec3,
}

impl Dual {
    /// For the derivatives `dx` and `dy`. Nothing where they are on one line.
    #[inline]
    fn new(dx: Vec3, dy: Vec3) -> Option<Dual> {
        let n = dx.cross(dy);
        let n2 = n.norm2();
        (n2 > 1e-12 * dx.norm2() * dy.norm2()).then(|| {
            let k = 1.0 / n2;
            Dual {
                x: dy.cross(n) * k,
                y: n.cross(dx) * k,
            }
        })
    }
    #[inline]
    fn of(&self, way: Vec3) -> Vec2 {
        vec2(way.dot(self.x), way.dot(self.y))
    }
}

/// The slopes of `F` along an edge, less that of the straight line between its
/// values at the ends.
#[derive(Clone, Copy, Default)]
struct Edge {
    /// Half of the one at the start less the one at the end.
    even: Vec3,
    /// Half of their sum.
    odd: Vec3,
}

/// What the corners of a triangle tell by themselves.
struct Corners {
    edges: [Edge; 3],
    /// The values of `G` at the corners.
    high: [f64; 3],
    /// How much `G` is above the straight line in the middle of each edge.
    mids: [f64; 3],
    /// The largest odd slope of `G`.
    odd: f64,
    /// The largest size of the quadratic with these values.
    top: f64,
    /// The longest side.
    long: f64,
    /// The largest distance between two normals.
    turn: f64,
    /// The largest slope of `F` along the surface, and along its normal.
    slip: f64,
    steep: f64,
    /// The largest part of the ways to the surface that is not along the normal.
    flat: f64,
}

impl Corners {
    #[inline]
    fn new(c: [&Stop; 3], off: Option<[Vec3; 3]>) -> Corners {
        let mut out = Corners {
            edges: [Edge::default(); 3],
            high: [0.0; 3],
            mids: [0.0; 3],
            odd: 0.0,
            top: 0.0,
            long: 0.0,
            turn: 0.0,
            slip: 0.0,
            steep: 0.0,
            flat: 0.0,
        };
        if let Some(off) = &off {
            out.high = [0, 1, 2].map(|k| off[k].dot(c[k].spot.n));
            for k in 0..3 {
                out.flat = out.flat.max((off[k] - c[k].spot.n * out.high[k]).norm());
            }
        }
        for k in 0..3 {
            let j = if k == 2 { 0 } else { k + 1 };
            let (p, r) = (&c[k].spot, &c[j].spot);
            let d = c[j].q - c[k].q;
            let e = r.p - p.p;
            let (s, t) = (e.dot(p.n), e.dot(r.n));
            out.long = out.long.max(e.norm2());
            let (f, g) = (p.dx * d.x + p.dy * d.y - e, r.dx * d.x + r.dy * d.y - e);
            out.slip = out.slip.max(f.norm2() - s * s).max(g.norm2() - t * t);
            out.steep = out.steep.max(s.abs()).max(t.abs());
            let bend = r.n - p.n;
            out.turn = out.turn.max(bend.norm2());
            out.edges[k] = Edge {
                even: (f - g) * 0.5,
                odd: (f + g) * 0.5,
            };
            let (mut s, mut t) = (-s, -t);
            if let Some(off) = &off {
                out.edges[k].odd -= off[j] - off[k];
                let rise = out.high[j] - out.high[k];
                s += off[k].dot(bend) - rise;
                t += off[j].dot(bend) - rise;
            }
            out.mids[k] = 0.125 * (s - t);
            out.odd = out.odd.max(0.5 * (s + t).abs());
        }
        out.slip = out.slip.max(0.0).sqrt();
        out.turn = out.turn.sqrt();
        out.long = out.long.sqrt();
        out.top = dome(out.high, out.mids);
        out
    }

    /// The height with the parameters `q`, whose largest steps are `x` and `y`,
    /// and what the bounds `b` say about the rest.
    #[inline]
    fn small(&self, q: [Vec2; 3], (x, y): (f64, f64), b: &Sure, crossed: Option<&Crossed>) -> Guess {
        let mid = (q[0] + q[1] + q[2]) * (1.0 / 3.0);
        let Moments(w3, w2) = Moments::new(q.map(|q| q - mid));
        // The value in the middle is the sum over the corners of an integral of
        // the third derivative along the way there from the middle, with a weight
        // that comes to 1/36.
        let third = (b.three[0] * w3[0] + 3.0 * (b.three[1] * w3[1] + b.three[2] * w3[2]) + b.three[3] * w3[3]) / 36.0;
        let second = (b.two[0] * w2[0] + 2.0 * b.two[1] * w2[1] + b.two[2] * w2[2]) / 18.0;
        let (three, four) = (cubic(&b.three, x, y), quartic(&b.four, x, y));
        let rest = CUBIC[0] * (four + 4.0 * self.turn * three);
        // A line across which more than the third derivative jumps is left to a
        // closer look.
        let leap = match crossed {
            None => 0.0,
            Some(j) if j.kinks == 0.0 => {
                2.0 * (j.third[0] * b.three[0] * x * x * x + j.third[1] * b.three[3] * y * y * y)
            }
            Some(_) => f64::INFINITY,
        };
        let known = ODD * self.odd + third + self.turn * second + rest + CUBIC[1] * leap;
        // The cubic with slopes of at most 1 at the corners is at most 0.451. The
        // surface has turned a little from the corners to where it is looked at.
        let flat = (1.0 + 2.0 * ODD) * self.flat
            + 0.451 * self.slip
            + (0.5 * self.steep + 0.7 * largest(self.high)) * self.turn
            + third
            + CUBIC[0] * four
            + CUBIC[1] * leap;
        self.total(self.top, known, flat)
    }

    /// The length of `F` when `G` is at most `known` more than `top`, and the part
    /// of `F` along the surface at most `flat`.
    #[inline]
    fn total(&self, top: f64, known: f64, flat: f64) -> Guess {
        let turn2 = self.turn * self.turn;
        let all = if turn2 < 1.0 {
            // The mean normal is a little shorter than 1, and is not the same
            // everywhere in the triangle.
            let up = (top + known + 0.67 * self.turn * flat) / (1.0 - turn2 / 3.0);
            (up * up + flat * flat).sqrt()
        } else {
            f64::INFINITY
        };
        Guess {
            high: top,
            doubt: all - top,
        }
    }
}

/// Bounds of the derivatives of `F` for steps in a triangle, where the parameters
/// have a first derivative of at most `run` and a second one of at most `turn`.
struct Steps<'a> {
    b: &'a Sure,
    run: Vec2,
    turn: Vec2,
    two: f64,
    three: f64,
    four: f64,
}

impl Steps<'_> {
    fn new(b: &Sure, run: Vec2, turn: Vec2) -> Steps<'_> {
        let (x, y, u, v) = (run.x, run.y, turn.x, turn.y);
        let (two, three) = (&b.two, &b.three);
        let mixed = two[0] * x * u + two[1] * (x * v + y * u) + two[2] * y * v;
        let twice = three[0] * x * x * u
            + three[1] * (2.0 * x * y * u + x * x * v)
            + three[2] * (2.0 * x * y * v + y * y * u)
            + three[3] * y * y * v;
        Steps {
            b,
            run,
            turn,
            two: square(two, x, y),
            three: cubic(three, x, y) + 3.0 * mixed,
            four: quartic(&b.four, x, y) + 6.0 * twice + 3.0 * square(two, u, v),
        }
    }

    /// How far `G`, and the part of `F` along the surface, may be from the cubics
    /// with the same slopes at the corners and the same values in the middle.
    fn rest(&self, c: [&Stop; 3], j: &Crossed, turn: f64) -> (f64, f64) {
        let mut rest = CUBIC[0] * (self.four + 4.0 * turn * self.three);
        let mut flat = CUBIC[0] * self.four;
        let (x, y) = (self.run.x, self.run.y);
        // Jumps are at most twice the size of what jumps.
        let three = &self.b.three;
        let leap = 2.0 * (j.third[0] * three[0] * x * x * x + j.third[1] * three[3] * y * y * y);
        rest += CUBIC[1] * leap;
        flat += CUBIC[1] * leap;
        if j.kinks > 0.0 {
            // The second derivative of `F` jumps by a multiple of the first one
            // and a rest. In `G` the first one counts by how far it is off the
            // plane across the mean normal, which is zero at the corners.
            let (mut wide, mut up) = (0.0, 0.0);
            let most = |d: fn(&Spot) -> Vec3| c.map(|c| d(&c.spot).norm()).into_iter().fold(0.0, f64::max);
            let two = self.two + self.turn.x * most(|s| s.dx) + self.turn.y * most(|s| s.dy);
            for (k, w) in [x, y].into_iter().enumerate() {
                let [pull, more] = [j.kink[k][0] * w, j.kink[k][1] * w * w];
                let d = |s: &Stop| if k == 0 { s.spot.dx } else { s.spot.dy };
                let fast = c.map(|c| d(c).norm()).into_iter().fold(0.0, f64::max) * w + two;
                let lean = (2.0 / 9.0 * (self.three + 2.0 * turn * two) + 0.25 * more) / (1.0 - 0.25 * pull);
                wide += pull * fast + more;
                up += if pull < 3.0 { pull * lean + more } else { f64::INFINITY };
            }
            let leap = 2.0 * j.kinks * self.three;
            rest += CUBIC[1] * (leap + 3.0 * turn * wide) + CUBIC[2] * up;
            flat += CUBIC[1] * leap + CUBIC[2] * wide;
        }
        (rest, flat)
    }
}

/// The lowest and the highest parameters of three places.
#[inline]
fn range(q: [Vec2; 3]) -> (Vec2, Vec2) {
    let [a, b, c] = q;
    (
        vec2(a.x.min(b.x).min(c.x), a.y.min(b.y).min(c.y)),
        vec2(a.x.max(b.x).max(c.x), a.y.max(b.y).max(c.y)),
    )
}
