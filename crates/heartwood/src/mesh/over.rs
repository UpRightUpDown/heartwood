//! How far a free-form surface is from the triangles of its mesh.
//!
//! # The bound
//!
//! Nothing here is an estimate, unless it says so. Let `l` be the weights of a
//! place in a triangle, `c(l)` the place itself and `q(l)` the same mix of the
//! parameters of the corners. With the surface `S` and the normals `n_i` at the
//! corners,
//!
//! ```text
//! F(l) = S(q(l)) - c(l)      n(l) = sum of l_i n_i      G(l) = F(l) . n(l)
//! ```
//!
//! `F` is zero at the corners, and the slope of `G` along an edge `e` is exactly
//! `-e . n_i` there, because the surface is tangent to its own normal plane. So
//! the corners tell all of a cubic function but for one number, that of
//! `l_1 l_2 l_3`. What `G` differs from that cubic by depends on fourth
//! derivatives only, which [`super::sure`] bounds, and that number on third ones.
//!
//! `G` is not the height yet. `S(q(l))` is a little to the side of the foot of
//! `c(l)`. A step `d` in the parameters that goes back to it changes `G` by the
//! slope of `G` over `d`, and the slope is known in the same way as `G`. The rest
//! is quadratic in `d` and very small. In a triangle that is almost a line even a
//! short step may cross it many times, and the slope is then bounded by how far
//! `n(l)` can be from the normal of the surface.
//!
//! The parts of the bound that are not known shrink with the third and fourth
//! power of the size of a triangle, its height with the second. Where they are
//! too large to decide, the surface is evaluated in the middle of the edges, and
//! the four triangles between are looked at instead.
//!
//! # Exceptions
//!
//! Where a triangle crosses a line at which the first derivatives of the surface
//! jump there is no bound of this kind. The surface is evaluated at several
//! places there. The same holds for the way to the side at the end of a surface,
//! which is taken to go on.

use super::bend::{Bends, Map};
use super::refine::largest;
use super::sure::{Crossed, Sure};
use crate::geom::nurbs::NurbsSurface;
use crate::math::vec::vec2;
use crate::math::{Point, Vec2, Vec3, sq};

/// The surface may be higher between the places that were looked at than at any
/// of them. Only used where there is no bound.
const BETWEEN: f64 = 1.05;

/// How many times a triangle is taken apart to find out whether it is close
/// enough. Each time what is not known gets about 8 times smaller. That always
/// tells in the end, unless the height is just about at the limit, and then one
/// more point costs less.
const DEEPEST: u32 = 3;
const DEEPER: u32 = 8;

/// Largest value on a triangle of the sum over the edges of
/// `|l_i l_j (l_i - l_j)|`.
const ODD: f64 = 0.1176;

/// What a function on a triangle may differ by from the cubic with the same
/// values and slopes at the corners and the same value in the middle: by a
/// fourth derivative of at most 1, by a third one that jumps by 1 across a line,
/// and by a second one that does. Then the same for its slope. A step from one
/// corner to another counts as 1.
const CUBIC: [f64; 3] = [1.0 / 310.0, 1.0 / 190.0, 1.0 / 61.0];
const SLOPE: [f64; 3] = [1.0 / 21.0, 1.0 / 26.0, 1.0 / 6.5];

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
        let mids = [0, 1, 2].map(|k| self.halfway(c[k], c[(k + 1) % 3]));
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
            } else if depth < if guess.high < 0.8 * limit { DEEPER } else { DEEPEST } {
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

    /// The middle of the edge between two corners, with parameters that are close
    /// to those of its foot. Those in the middle may be far from that where the
    /// parameters run unevenly, and stay as far when a triangle gets smaller.
    fn halfway(&self, a: &Node, b: &Node) -> Node {
        let p = a.at.spot.p.lerp(b.at.spot.p, 0.5);
        let near = sq(0.004) * a.at.spot.p.dist2(b.at.spot.p);
        let mut q = (a.at.q + b.at.q) * 0.5;
        let mut tries = 0;
        loop {
            let mut at = self.stop(q);
            let off = at.spot.p - p;
            let s = &at.spot;
            let side = off - s.n * off.dot(s.n);
            let (e, f, g) = (s.dx.norm2(), s.dx.dot(s.dy), s.dy.norm2());
            let det = e * g - f * f;
            tries += 1;
            if side.norm2() <= near || tries == 4 || !(det > 1e-12 * e * g) {
                at.spot.p = p;
                return Node { at, off };
            }
            let (u, v) = (side.dot(s.dx), side.dot(s.dy));
            let step = vec2((u * g - v * f) / det, (v * e - u * f) / det);
            // Close to a pole a short way can lead round the surface many times.
            if self.bends.wraps(4.0 * step.x.abs(), 4.0 * step.y.abs()) {
                at.spot.p = p;
                return Node { at, off };
            }
            q = self.bends.hold(q - step);
        }
    }

    /// Whether first derivatives jump inside a triangle.
    fn jumps(&self, c: [&Node; 3]) -> bool {
        let (x, y) = widest(c.map(|c| c.at.q));
        !self.bends.wraps(x, y) && self.bends.sure.over(c.map(|c| (c.at.cell, c.at.q))).is_none()
    }

    /// The largest height over a triangle, and how far off it may be. `off` are
    /// the ways from the corners to the surface, when they are not on it.
    #[inline]
    fn guess(&self, c: [&Stop; 3], off: Option<[Vec3; 3]>, limit: f64) -> Guess {
        let (x, y) = widest(c.map(|c| c.q));
        let sure = &self.bends.sure;
        let q = c.map(|c| c.q);
        // Half a turn is far more than a triangle can have.
        let known = !self.bends.wraps(x, y);
        if known && c[0].cell == c[1].cell && c[1].cell == c[2].cell {
            let s = sure.get(c[0].cell);
            if s.pole.is_some() {
                guess(c, off, (x, y), &s.within(q), None, limit)
            } else {
                guess(c, off, (x, y), s, None, limit)
            }
        } else {
            match known.then(|| sure.over(c.map(|c| (c.cell, c.q)))).flatten() {
                Some((s, crossed)) => guess(c, off, (x, y), &s, Some(&crossed), limit),
                None => {
                    // The heights at the corners, or some that depend on the
                    // normals only.
                    let high = match off {
                        Some(off) => [0, 1, 2].map(|k| off[k].dot(c[k].spot.n)),
                        None => [0.0; 3],
                    };
                    Guess {
                        high: largest(high),
                        doubt: f64::INFINITY,
                    }
                }
            }
        }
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

/// Everything that the corners of a triangle and the bounds `b` tell about the
/// height of the surface. `wide` are the largest steps in the parameters.
///
/// All steps below are measured in the triangle: from one corner to another is
/// 1, and a step has the largest change of a weight as its size.
#[inline]
fn guess(
    c: [&Stop; 3],
    off: Option<[Vec3; 3]>,
    (x, y): (f64, f64),
    b: &Sure,
    crossed: Option<&Crossed>,
    limit: f64,
) -> Guess {
    // For each edge the slopes of `G` at its ends, less that of the straight
    // line between its values there: an even part, by the height that it makes
    // in the middle, and an odd one.
    let (mut mids, mut odd) = ([0f64; 3], 0f64);
    // Squared turn of the normal from corner to corner.
    let mut turn2 = 0f64;
    // Largest slopes of `F` at the corners, squared: along the surface, and
    // along its normal.
    let (mut slip2, mut steep) = (0f64, 0f64);
    let mut long2 = 0f64;
    let mut high = [0f64; 3];
    // Parts of the ways to the surface that are not along the normal.
    let mut flat = 0f64;
    if let Some(off) = &off {
        high = [0, 1, 2].map(|k| off[k].dot(c[k].spot.n));
        for k in 0..3 {
            flat = flat.max((off[k] - c[k].spot.n * high[k]).norm());
        }
    }
    let mut e = [Vec3::ZERO; 3];
    for k in 0..3 {
        let j = if k == 2 { 0 } else { k + 1 };
        let (p, r) = (&c[k].spot, &c[j].spot);
        let d = c[j].q - c[k].q;
        e[k] = r.p - p.p;
        long2 = long2.max(e[k].norm2());
        let (s, t) = (e[k].dot(p.n), e[k].dot(r.n));
        let (f, g) = (
            p.dx * d.x + p.dy * d.y - e[k],
            r.dx * d.x + r.dy * d.y - e[k],
        );
        slip2 = slip2.max(f.norm2() - s * s).max(g.norm2() - t * t);
        steep = steep.max(s.abs()).max(t.abs());
        let bend = r.n - p.n;
        turn2 = turn2.max(bend.norm2());
        let (mut s, mut t) = (-s, -t);
        if let Some(off) = &off {
            let rise = high[j] - high[k];
            s += off[k].dot(bend) - rise;
            t += off[j].dot(bend) - rise;
        }
        mids[k] = 0.125 * (s - t);
        odd = odd.max(0.5 * (s + t).abs());
    }
    let turn = turn2.sqrt();
    let low = largest(high);
    let top = dome(high, mids);

    let (two, three, four) = (square(&b.two, x, y), cubic(&b.three, x, y), quartic(&b.four, x, y));
    let mid = (c[0].q + c[1].q + c[2].q) * (1.0 / 3.0);
    let Moments(w3, w2) = Moments::new(c.map(|c| c.q - mid));
    // The number that the corners do not tell is the sum over them of an
    // integral of the third derivative along the way there from the middle, with
    // a weight that comes to 1/36.
    let third = (b.three[0] * w3[0] + 3.0 * (b.three[1] * w3[1] + b.three[2] * w3[2]) + b.three[3] * w3[3]) / 36.0;
    let second = (b.two[0] * w2[0] + 2.0 * b.two[1] * w2[1] + b.two[2] * w2[2]) / 18.0;
    let mut bubble = third + turn * second;
    let fourth = four + 4.0 * turn * three;
    let (mut rest, mut slope) = (CUBIC[0] * fourth, SLOPE[0] * fourth);
    // The same for `F`, whose derivatives are those of the surface.
    let mut way = third + CUBIC[0] * four;
    let mut speed = 2.0 / 9.0 * three;
    // Jumps of the second derivative of `G` by `x`, and by `y`.
    let mut jump = [0.0; 2];
    if let Some(j) = crossed {
        // Jumps are at most twice the size of what jumps.
        let leap = 2.0 * (j.third[0] * b.three[0] * x * x * x + j.third[1] * b.three[3] * y * y * y);
        rest += CUBIC[1] * leap;
        slope += SLOPE[1] * leap;
        way += CUBIC[1] * leap;
        if j.kinks > 0.0 {
            // The second derivative of `F` jumps by a multiple of the first one
            // and a rest. In `G` the first one counts by how far it is off the
            // plane across the mean normal, which is zero at the corners.
            let (mut wide, mut up) = (0.0, 0.0);
            for (k, w) in [x, y].into_iter().enumerate() {
                let [pull, more] = [j.kink[k][0] * w, j.kink[k][1] * w * w];
                let d = |s: &Stop| if k == 0 { s.spot.dx } else { s.spot.dy };
                let fast = c.map(|c| d(c).norm()).into_iter().fold(0.0, f64::max) * w + two;
                let lean = (2.0 / 9.0 * (three + 2.0 * turn * two) + 0.25 * more) / (1.0 - 0.25 * pull);
                wide += pull * fast + more;
                jump[k] = if pull < 3.0 { pull * lean + more } else { f64::INFINITY };
                up += jump[k];
            }
            let leap = 2.0 * j.kinks * three + 3.0 * turn * wide;
            bubble += up / 36.0;
            rest += CUBIC[1] * leap + CUBIC[2] * up;
            slope += SLOPE[1] * leap + SLOPE[2] * up;
            way += wide / 36.0 + CUBIC[1] * 2.0 * j.kinks * three + CUBIC[2] * wide;
            speed += 0.25 * wide;
        }
    }

    // The part of `F` along the surface. With slopes of at most `s` at the
    // corners the cubic with these slopes is at most 0.451 s. The surface has
    // turned a little from the corners to where it is looked at.
    let slip = slip2.max(0.0).sqrt();
    let aside = (1.0 + 2.0 * ODD) * flat + 0.451 * slip + (0.5 * steep + 0.7 * low) * turn + way;
    let known = ODD * odd + bubble + rest;
    // No place is further from the surface than `F` is long there, and that needs
    // no way back.
    let plain = if turn < 0.6 {
        // The mean normal is a little shorter than 1.
        (sq(top + known) / (1.0 - turn2 / 3.0) + aside * aside).sqrt()
    } else {
        // Next to a pole the normals say nothing about small triangles.
        (1.0 + 2.0 * ODD) * (flat + low) + 0.451 * (slip2.max(0.0) + steep * steep).sqrt() + way
    };
    let plain = Guess {
        high: top,
        doubt: plain - top,
    };
    if plain.high + plain.doubt <= limit {
        return plain;
    }
    // A step of size 1 from any place is at least the least height of the
    // triangle long, and on the surface shorter by at most this.
    let thin = e[0].cross(e[1]).norm() / long2.sqrt();
    let lost = 2.0 * (slip2.max(0.0) + steep * steep).sqrt() + speed;
    let left = thin - lost;
    // The slope of `G` along the way back to the foot, for a step of size 1.
    let lean = 8.0 / 3.0 * odd + 9.0 * bubble + slope + turn * (1.1 * aside + (steep + low) * turn);
    let step = aside / left;
    let with = |back: &Back| {
        // The mean normal leans a little too.
        let short = turn2 / 3.0 + back.lean * back.lean;
        if !(turn < 0.6 && short < 0.5 && back.x < b.room[0] && back.y < b.room[1]) {
            return plain.doubt;
        }
        let doubt = known + back.tilt;
        let round = 0.5 * square(&b.near, back.x, back.y);
        plain.doubt.min(doubt + (top + doubt) * (0.5 * short + short * short) + round)
    };
    let mut back = Back::NONE;
    if left > 0.1 * thin {
        back = Back {
            tilt: step * lean,
            lean: lean / left,
            x: x * step,
            y: y * step,
        };
    }
    let mut doubt = with(&back);
    if (top - limit).abs() <= doubt {
        let other = thinner(c, (x, y), b, turn, aside - 0.451 * slip, jump);
        back = Back {
            tilt: back.tilt.min(other.tilt),
            lean: back.lean.min(other.lean),
            x: back.x.min(other.x),
            y: back.y.min(other.y),
        };
        doubt = with(&back);
    }
    Guess { high: top, doubt }
}

/// The way back from the surface at the parameters of a place in a triangle to
/// the foot of that place.
struct Back {
    /// How much that changes the height.
    tilt: f64,
    /// The largest angle, about, between the mean normal and that of the surface.
    lean: f64,
    /// The steps in the parameters.
    x: f64,
    y: f64,
}

impl Back {
    const NONE: Back = Back {
        tilt: f64::INFINITY,
        lean: f64::INFINITY,
        x: f64::INFINITY,
        y: f64::INFINITY,
    };
}

/// The way back in a triangle that may be as thin as a line. It goes by how fast
/// the parameters run over the surface and not by the triangle. `known` is the
/// length of the part of it that does not come from the slopes at the corners,
/// and `up` bounds the jumps of the second derivatives along the normal.
#[cold]
fn thinner(c: [&Stop; 3], (x, y): (f64, f64), b: &Sure, turn: f64, known: f64, up: [f64; 2]) -> Back {
    // First derivatives are at most this far from those in the middle.
    let mean = |f: fn(&Spot) -> Vec3| {
        let v = c.map(|c| f(&c.spot));
        let m = (v[0] + v[1] + v[2]) / 3.0;
        (m, v.map(|v| v.dist(m)).into_iter().fold(0.0, f64::max))
    };
    let ((dx, ox), (dy, oy)) = (mean(|s| s.dx), mean(|s| s.dy));
    // A function that is zero at the corners is at most 2/9 of a bound of its
    // second derivative.
    let bend = |k: usize| b.three[k] * x * x + 2.0 * b.three[k + 1] * x * y + b.three[k + 2] * y * y;
    let (bx, by) = (2.0 / 9.0 * bend(0), 2.0 / 9.0 * bend(1));
    let (ox, oy) = (ox + bx, oy + by);
    let (lx, ly) = (dx.norm(), dy.norm());
    let n = dx.cross(dy);
    let area = n.norm() - ox * ly - oy * lx - ox * oy;
    if !(area > 0.0) {
        return Back::NONE;
    }
    // A length of 1 along the surface is at most this much in the parameters.
    let (ax, ay) = ((ly + oy) / area, (lx + ox) / area);
    // The slopes at the corners in terms of the derivatives in the middle.
    let to = 1.0 / n.norm2();
    let (to_x, to_y) = (dy.cross(n) * to, n.cross(dx) * to);
    let (mut sx, mut sy) = (0f64, 0f64);
    for k in 0..3 {
        let j = (k + 1) % 3;
        let (d, e) = (c[j].q - c[k].q, c[j].spot.p - c[k].spot.p);
        for s in [&c[k].spot, &c[j].spot] {
            let f = s.dx * d.x + s.dy * d.y - e;
            sx = sx.max(f.dot(to_x).abs());
            sy = sy.max(f.dot(to_y).abs());
        }
    }
    let (sx, sy) = (0.451 * sx, 0.451 * sy);
    // What is left because the derivatives are not everywhere those in the
    // middle.
    let more = known + ox * sx + oy * sy;
    let (sx, sy) = (sx + more * ax, sy + more * ay);
    // The derivatives along the mean normal, which is square to them at the
    // corners. Where patches meet only the one across the joint has a kink.
    let far = 4.0 / 9.0 * turn;
    let wx = bx + far * (b.two[0] * x + b.two[1] * y) + 0.25 * up[0] / x.max(1e-300);
    let wy = by + far * (b.two[1] * x + b.two[2] * y) + 0.25 * up[1] / y.max(1e-300);
    Back {
        tilt: sx * wx + sy * wy,
        lean: wx * ax + wy * ay,
        x: sx,
        y: sy,
    }
}

/// The largest steps between three places in each parameter.
#[inline]
fn widest(q: [Vec2; 3]) -> (f64, f64) {
    let one = |a: f64, b: f64, c: f64| a.max(b).max(c) - a.min(b).min(c);
    let v = vec2(one(q[0].x, q[1].x, q[2].x), one(q[0].y, q[1].y, q[2].y));
    (v.x, v.y)
}
