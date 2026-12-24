//! How strongly a free-form surface bends, as a table over the parameters of a
//! face. The mesher takes all its step sizes from here.
//!
//! Over a small piece of surface the height above the tangent plane is a
//! quadratic form of the way gone in the parameters. A triangle inscribed in a
//! circle of radius `r`, as measured by the size of that form, is at most
//! `r^2 / 2` away from the surface. So the form is the right measure of length
//! for meshing: it does not care how fast or how skewed the parameters run.

use crate::geom::free::Free;
use crate::geom::nurbs::{NurbsSurface, SurfaceD2};
use crate::math::vec::vec2;
use crate::math::{Point, Vec2, Vec3, ln};
use std::f64::consts::TAU;

/// The plane in which a face is laid out. Its outside is on the left-handed
/// side whatever the sense of the face: `x` is `u`, or `-u` when the outward
/// normal is not the natural one, and `y` is `v`. When `turn` is set `x` is `v`
/// and `y` is minus that.
#[derive(Clone, Copy, Debug)]
pub struct Map {
    pub flip: f64,
    pub turn: bool,
}

impl Map {
    #[inline]
    pub fn uv(&self, q: Vec2) -> Vec2 {
        if self.turn {
            vec2(-self.flip * q.y, q.x)
        } else {
            vec2(self.flip * q.x, q.y)
        }
    }
    #[inline]
    pub fn q(&self, uv: Vec2) -> Vec2 {
        if self.turn {
            vec2(uv.y, -self.flip * uv.x)
        } else {
            vec2(self.flip * uv.x, uv.y)
        }
    }
}

/// The surface around one place.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bend {
    /// The size of the second fundamental form: the form itself where the
    /// surface bends to one side only, and with both principal curvatures made
    /// positive elsewhere.
    pub xx: f64,
    pub xy: f64,
    pub yy: f64,
    /// Squared turn of the normal per unit of `x` and of `y`.
    pub turn_x: f64,
    pub turn_y: f64,
    /// How much lines along `x` bend sideways within the surface: over a step
    /// `h` they leave the straight chord by `side_x h^2 / 8`, in units of `y`.
    /// The other way round for lines along `y`.
    pub side_x: f64,
    pub side_y: f64,
}

impl Bend {
    fn mix(&self, o: &Bend, k: f64) -> Bend {
        let mix = |a: f64, b: f64| a + (b - a) * k;
        Bend {
            xx: mix(self.xx, o.xx),
            xy: mix(self.xy, o.xy),
            yy: mix(self.yy, o.yy),
            turn_x: mix(self.turn_x, o.turn_x),
            turn_y: mix(self.turn_y, o.turn_y),
            side_x: mix(self.side_x, o.side_x),
            side_y: mix(self.side_y, o.side_y),
        }
    }

    /// The part of `yy` that is left when points in neighbouring rows are
    /// joined along the direction in which that costs least. They are joined
    /// about one step to the side at most, so not all of it can be saved.
    pub fn across(&self) -> f64 {
        if self.xx <= 0.0 {
            return self.yy;
        }
        let skew = self.xy * self.xy / self.xx;
        (self.yy - skew).max(0.36 * skew)
    }
}

/// The surface with its derivatives at the crossings of lines.
struct Grid {
    jets: Vec<SurfaceD2>,
    /// Steps in the list for one step in `x` and in `y`.
    step: [usize; 2],
    turn: bool,
}

impl Grid {
    fn new(srf: &NurbsSurface, map: Map, xs: &[f64], ys: &[f64]) -> Grid {
        let mut jets = vec![SurfaceD2::default(); xs.len() * ys.len()];
        let u = |q: Vec2| map.uv(q).x;
        let step = if map.turn {
            let us: Vec<f64> = ys.iter().map(|&y| u(vec2(0.0, y))).collect();
            srf.d2_grid(&us, xs, &mut jets);
            [ys.len(), 1]
        } else {
            let us: Vec<f64> = xs.iter().map(|&x| u(vec2(x, 0.0))).collect();
            srf.d2_grid(&us, ys, &mut jets);
            [1, xs.len()]
        };
        Grid {
            jets,
            step,
            turn: map.turn,
        }
    }
    fn jet(&self, i: usize, j: usize) -> &SurfaceD2 {
        &self.jets[i * self.step[0] + j * self.step[1]]
    }
    /// How far the surface goes per unit of `x` and of `y`.
    fn speeds(&self, i: usize, j: usize) -> (f64, f64) {
        let d = self.jet(i, j);
        let (u, v) = (d.du.norm(), d.dv.norm());
        if self.turn { (v, u) } else { (u, v) }
    }
}

/// Adds places where the speed changes much from one to the next, since values
/// in between are taken to change evenly.
fn crowd(v: &[f64], speed: impl Fn(usize) -> f64) -> Vec<f64> {
    const MOST: f64 = 1.5;
    let tiny = 1e-6 * (v[v.len() - 1] - v[0]);
    let mut out = Vec::with_capacity(v.len());
    let mut last = speed(0);
    for (i, w) in v.windows(2).enumerate() {
        let next = speed(i + 1);
        let ratio = (last / next).max(next / last);
        last = next;
        let n = if ratio > MOST && ratio.is_finite() && w[1] - w[0] > tiny && v.len() < 100 {
            (ln(ratio) / ln(MOST)).ceil().min(6.0) as usize
        } else {
            1
        };
        out.extend((0..n).map(|k| w[0] + (w[1] - w[0]) * k as f64 / n as f64));
    }
    out.push(v[v.len() - 1]);
    out
}

/// A place at which the surface was measured: the point, the normal, and the
/// speeds along `x` and `y`.
struct Site {
    p: Point,
    n: Vec3,
    dx: f64,
    dy: f64,
    /// Curvatures along both parameters, and the twist between them.
    k: [f64; 3],
}

/// How much the surface varies over a cell of the table.
#[derive(Clone, Copy, Default)]
struct Vary {
    /// Range of the heights over a unit step: along `x`, for the mixed part,
    /// and along `y`.
    k: [f64; 3],
    /// A straight step leaves the line of the parameters sideways, and the
    /// surface may bend much more in that direction. That adds these heights
    /// for a unit step in `x` and in `y`, rising with its fourth power.
    aside: [f64; 2],
    /// One over the size of the cell.
    per: [f64; 2],
}

impl Vary {
    fn turned(&self) -> Vary {
        let ([a, b, c], [d, e], [f, g]) = (self.k, self.aside, self.per);
        Vary {
            k: [c, b, a],
            aside: [e, d],
            per: [g, f],
        }
    }
}

/// Parts of the range of the heights in a cell by which the height in the middle
/// of a step, or inside a triangle, may be off when it is as long as the cell.
const OVER: f64 = 0.5;
const INSIDE: f64 = 0.3;

/// Values at the crossings of lines of constant `x` and constant `y`, linear in
/// between.
pub struct Bends {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    at: Vec<Bend>,
    vary: Vec<Vary>,
    /// The surface bends the same way everywhere, like a sphere.
    pub even: bool,
    closed: [bool; 2],
}

impl Bends {
    /// Measures the surface over a range of parameters. Closed directions are
    /// covered all round. `floor` is a curvature that is added everywhere, so
    /// that lengths have a meaning where the surface is flat.
    pub fn new(s: &Free, map: Map, x: [f64; 2], y: [f64; 2], floor: f64) -> Bends {
        let srf = s.surface();
        let (bu, bv) = srf.breaks();
        let (pu, pv) = srf.degrees();
        let (cu, cv) = (srf.closed_u(), srf.closed_v());
        let more = srf.is_rational() as usize;
        let sign = if map.turn { -map.flip } else { map.flip };
        let u = |r: [f64; 2]| places(bu, pu + more, cu, sign, r);
        let v = |r: [f64; 2]| places(bv, pv + more, cv, 1.0, r);
        let (mut xs, mut ys, closed) = if map.turn {
            (v(x), u(y), [cv, cu])
        } else {
            (u(x), v(y), [cu, cv])
        };
        // Where the curvature jumps it is measured on both sides, a tiny bit
        // apart.
        let look = |q: Vec2| {
            let uv = map.uv(q);
            (!at_pole(s, uv)).then(|| bend(&s.d2(uv), map, floor))?
        };
        let (rough_u, rough_v) = (joints(srf.knots().0, bu, pu), joints(srf.knots().1, bv, pv));
        let (rough_x, rough_y) = if map.turn {
            (rough_v, rough_u)
        } else {
            (rough_u, rough_v)
        };
        let sign_x = if map.turn { 1.0 } else { sign };
        let sign_y = if map.turn { sign } else { 1.0 };
        let old = xs.clone();
        split(&mut xs, &rough_x, sign_x, closed[0], &|x, k| {
            look(vec2(x, ys[0] + (ys[ys.len() - 1] - ys[0]) * k))
        });
        split(&mut ys, &rough_y, sign_y, closed[1], &|y, k| {
            look(vec2(old[0] + (old[old.len() - 1] - old[0]) * k, y))
        });
        let mut grid = Grid::new(srf, map, &xs, &ys);
        for _ in 0..3 {
            let (nx, ny) = (xs.len(), ys.len());
            let along = |i: usize| (0..ny).map(|j| grid.speeds(i, j).0).sum();
            let up = |j: usize| (0..nx).map(|i| grid.speeds(i, j).1).sum();
            let (a, b) = (crowd(&xs, along), crowd(&ys, up));
            if a.len() == nx && b.len() == ny {
                break;
            }
            (xs, ys) = (a, b);
            grid = Grid::new(srf, map, &xs, &ys);
        }
        let mut at = Vec::with_capacity(xs.len() * ys.len());
        let ends = |v: &[f64]| (v[0], v[v.len() - 1]);
        let ((x0, x1), (y0, y1)) = (ends(&xs), ends(&ys));
        let pole = |i: usize, j: usize| at_pole(s, map.uv(vec2(xs[i], ys[j])));
        for (j, &y) in ys.iter().enumerate() {
            for (i, &x) in xs.iter().enumerate() {
                let b = if pole(i, j) {
                    // At a pole the parameters say nothing. Take a place close
                    // by, towards the middle.
                    let mid = vec2(0.5 * (x0 + x1), 0.5 * (y0 + y1));
                    look(vec2(x, y) + (mid - vec2(x, y)) * 1e-4)
                } else {
                    bend(grid.jet(i, j), map, floor)
                };
                at.push(b.unwrap_or_default());
            }
        }
        let site = |k: usize| {
            let (i, j) = (k % xs.len(), k / xs.len());
            let d = grid.jet(i, j);
            let n = d.du.cross(d.dv);
            let (dx, dy) = grid.speeds(i, j);
            (!pole(i, j) && n.norm2() > 0.0).then(|| {
                let n = n.unit();
                let (e, g) = (d.du.norm2(), d.dv.norm2());
                Site {
                    p: d.p,
                    n,
                    dx,
                    dy,
                    k: [
                        d.duu.dot(n) / e,
                        d.duv.dot(n) / (e * g).sqrt(),
                        d.dvv.dot(n) / g,
                    ],
                }
            })
        };
        let sites: Vec<Option<Site>> = (0..at.len()).map(site).collect();
        let mut out = Bends {
            xs,
            ys,
            at,
            vary: Vec::new(),
            even: false,
            closed,
        };
        out.calm(&sites);
        out.vary(&sites);
        out
    }

    /// Lowers values that hold for a tiny spot only. Where the parameters
    /// almost come to a halt the surface can bend as sharply as an edge, but
    /// what counts is how much that is over a whole cell.
    fn calm(&mut self, sites: &[Option<Site>]) {
        let (nx, ny) = (self.xs.len(), self.ys.len());
        for k in 0..nx * ny {
            let (i, j) = (k % nx, k / nx);
            let Some(here) = &sites[k] else {
                continue;
            };
            // Turn of the normal and way gone per unit, to the neighbours on
            // both sides, whichever is more. A line that is there twice says
            // nothing about its copy.
            let mean = |v: &[f64], i: usize, step: usize| {
                let tiny = 1e-6 * (v[v.len() - 1] - v[0]);
                let one = |there: usize, h: f64| {
                    let s = sites[there].as_ref().filter(|_| h > tiny)?;
                    Some((here.n.dist(s.n) / h, here.p.dist(s.p) / h))
                };
                let a = (i > 0).then(|| one(k - step, v[i] - v[i - 1])).flatten();
                let b = (i + 1 < v.len())
                    .then(|| one(k + step, v[i + 1] - v[i]))
                    .flatten();
                match (a, b) {
                    (Some(a), Some(b)) => Some((a.0.max(b.0), a.1.max(b.1))),
                    (a, b) => a.or(b),
                }
            };
            let (x, y) = (mean(&self.xs, i, 1), mean(&self.ys, j, nx));
            let b = &mut self.at[k];
            let (mut kx, mut ky) = (1.0, 1.0);
            if let Some((turn, way)) = x {
                let most = 2.0 * turn;
                if b.turn_x > most * most {
                    b.turn_x = most * most;
                    kx = (most * here.dx.max(way) / b.xx).min(1.0);
                }
                b.side_y *= (2.0 * here.dx / way).min(1.0);
            }
            if let Some((turn, way)) = y {
                let most = 2.0 * turn;
                if b.turn_y > most * most {
                    b.turn_y = most * most;
                    ky = (most * here.dy.max(way) / b.yy).min(1.0);
                }
                b.side_x *= (2.0 * here.dy / way).min(1.0);
            }
            b.xx *= kx;
            b.yy *= ky;
            b.xy *= (kx * ky).sqrt();
        }
    }

    /// Notes how much the curvature varies over each cell.
    fn vary(&mut self, sites: &[Option<Site>]) {
        let nx = self.xs.len();
        self.even = (0..3).all(|c| {
            let k = sites.iter().flatten().map(|s| s.k[c]);
            let (lo, hi) = k.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), k| {
                (lo.min(k), hi.max(k))
            });
            let size = sites
                .iter()
                .flatten()
                .map(|s| s.k[0].abs().max(s.k[2].abs()));
            hi - lo <= 1e-6 * size.fold(0.0, f64::max)
        });
        let cells = (0..self.ys.len() - 1).flat_map(|j| (0..nx - 1).map(move |i| (i, j)));
        self.vary = cells
            .map(|(i, j)| {
                let k = j * nx + i;
                let corners = [k, k + 1, k + nx, k + nx + 1];
                let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                let (mut dx, mut dy) = (0f64, 0f64);
                for s in corners.iter().filter_map(|&k| sites[k].as_ref()) {
                    (dx, dy) = (dx.max(s.dx), dy.max(s.dy));
                    for c in 0..3 {
                        lo[c] = lo[c].min(s.k[c]);
                        hi[c] = hi[c].max(s.k[c]);
                    }
                }
                if dx == 0.0 {
                    return Vary::default();
                }
                let off = |c: usize| hi[c] - lo[c];
                let most = lo.iter().chain(&hi).fold(0.0, |a, b| b.abs().max(a));
                let even = (0..3).all(|c| off(c) <= 0.05 * most);
                let top = |f: fn(&Bend) -> f64| {
                    corners.iter().map(|&k| f(&self.at[k])).fold(0.0, f64::max)
                };
                let aside =
                    |bend: f64, side: f64| if even { 0.0 } else { bend * side * side / 64.0 };
                Vary {
                    k: [off(0) * dx * dx, 2.0 * off(1) * dx * dy, off(2) * dy * dy]
                        .map(|k| k / 8.0),
                    aside: [
                        aside(top(|b| b.yy), top(|b| b.side_x)),
                        aside(top(|b| b.xx), top(|b| b.side_y)),
                    ],
                    per: [
                        1.0 / (self.xs[i + 1] - self.xs[i]),
                        1.0 / (self.ys[j + 1] - self.ys[j]),
                    ],
                }
            })
            .collect();
    }

    /// How far the surface may be higher over a step `d` in a cell, and inside
    /// a triangle with such a side, than the normals at the ends say. They tell
    /// all as long as the curvature changes evenly along the step.
    #[inline]
    pub fn doubt(&self, [i, j]: [u16; 2], d: Vec2) -> (f64, f64) {
        let v = &self.vary[j as usize * (self.xs.len() - 1) + i as usize];
        let (x, y) = (d.x.abs(), d.y.abs());
        let (x2, y2) = (x * x, y * y);
        let part = (x * v.per[0]).max(y * v.per[1]).min(1.0);
        let k = (v.k[0] * x2 + v.k[1] * x * y + v.k[2] * y2) * part;
        let aside = v.aside[0] * x2 * x2 + v.aside[1] * y2 * y2;
        (OVER * k * part + aside, INSIDE * k)
    }

    /// The same table for rows that run the other way, with `turn` set.
    pub fn turned(&self) -> Bends {
        let (nx, ny) = (self.xs.len(), self.ys.len());
        let mut at = Vec::with_capacity(nx * ny);
        // The new `x` is the old `y`, the new `y` is minus the old `x`.
        for i in (0..nx).rev() {
            at.extend((0..ny).map(|j| {
                let b = self.node(i, j);
                Bend {
                    xx: b.yy,
                    xy: -b.xy,
                    yy: b.xx,
                    turn_x: b.turn_y,
                    turn_y: b.turn_x,
                    side_x: b.side_y,
                    side_y: b.side_x,
                }
            }));
        }
        let cells = (0..nx - 1)
            .rev()
            .flat_map(|i| (0..ny - 1).map(move |j| (i, j)));
        Bends {
            xs: self.ys.clone(),
            ys: self.xs.iter().rev().map(|x| -x).collect(),
            at,
            even: self.even,
            vary: cells
                .map(|(i, j)| self.vary[j * (nx - 1) + i].turned())
                .collect(),
            closed: [self.closed[1], self.closed[0]],
        }
    }

    #[inline]
    pub fn node(&self, i: usize, j: usize) -> &Bend {
        &self.at[j * self.xs.len() + i]
    }

    /// The cell that holds a value, and the position in it from 0 to 1.
    #[inline]
    fn cell(v: &[f64], closed: bool, x: f64) -> (usize, f64) {
        let mut x = x;
        if closed && !(x >= v[0] && x <= v[v.len() - 1]) {
            x -= ((x - v[0]) / TAU).floor() * TAU;
        }
        let i = v.partition_point(|&a| a <= x).clamp(1, v.len() - 1) - 1;
        (i, ((x - v[i]) / (v[i + 1] - v[i])).clamp(0.0, 1.0))
    }

    /// The row of values at the height `y`.
    pub fn row(&self, y: f64, mut out: impl FnMut(Bend)) {
        let (j, k) = Self::cell(&self.ys, self.closed[1], y);
        for i in 0..self.xs.len() {
            out(self.node(i, j).mix(self.node(i, j + 1), k));
        }
    }

    /// How the surface bends at a place, and the cell that holds it.
    pub fn at(&self, q: Vec2) -> (Bend, [u16; 2]) {
        let (i, a) = Self::cell(&self.xs, self.closed[0], q.x);
        let (j, b) = Self::cell(&self.ys, self.closed[1], q.y);
        let low = self.node(i, j).mix(self.node(i + 1, j), a);
        let high = self.node(i, j + 1).mix(self.node(i + 1, j + 1), a);
        (low.mix(&high, b), [i as u16, j as u16])
    }

    /// The cell that holds a place.
    pub fn cell_of(&self, q: Vec2) -> [u16; 2] {
        [
            Self::cell(&self.xs, self.closed[0], q.x).0 as u16,
            Self::cell(&self.ys, self.closed[1], q.y).0 as u16,
        ]
    }

    /// How many cells lie from one to another.
    #[inline]
    pub fn apart(&self, a: [u16; 2], b: [u16; 2]) -> usize {
        if a == b {
            return 0;
        }
        let n = [self.xs.len() - 1, self.ys.len() - 1];
        let one = |k: usize| {
            let d = a[k].abs_diff(b[k]) as usize;
            if self.closed[k] { d.min(n[k] - d) } else { d }
        };
        one(0).max(one(1))
    }
}

/// Places at which to measure: the joints of the patches within the range and
/// evenly spaced ones in between, in rising order after the change of sign.
fn places(breaks: &[f64], per: usize, closed: bool, sign: f64, r: [f64; 2]) -> Vec<f64> {
    let last = breaks[breaks.len() - 1];
    // The range in terms of the parameter itself.
    let (lo, hi) = if closed {
        (breaks[0], last)
    } else {
        let (a, b) = (r[0] * sign, r[1] * sign);
        (a.min(b).max(breaks[0]), a.max(b).min(last))
    };
    let mut cuts = vec![lo];
    let tiny = 1e-9 * (hi - lo);
    cuts.extend(breaks.iter().filter(|&&b| b > lo + tiny && b < hi - tiny));
    cuts.push(hi.max(lo + 1e-300));
    let spans = cuts.len() - 1;
    let per = per.clamp(2, 4).min((96 / spans).max(1));
    let mut out = Vec::with_capacity(spans * per + 1);
    for w in cuts.windows(2) {
        out.extend((0..per).map(|k| w[0] + (w[1] - w[0]) * k as f64 / per as f64));
    }
    out.push(cuts[spans]);
    if sign < 0.0 {
        out.reverse();
        out.iter_mut().for_each(|x| *x = -*x);
    }
    out
}

/// Joints of patches at which the second derivative may jump.
fn joints(knots: &[f64], breaks: &[f64], degree: usize) -> Vec<f64> {
    let times = |b: f64| knots.iter().filter(|&&k| k == b).count();
    let mut out: Vec<f64> = breaks[1..breaks.len() - 1]
        .iter()
        .copied()
        .filter(|&b| times(b) + 2 > degree)
        .collect();
    // The seam of a closed direction looks like an end.
    out.push(breaks[0]);
    out
}

/// Doubles the places in `v` where the values on both sides differ. A closed
/// direction has another such place at its ends, where a cell between the last
/// value and the first is not needed.
fn split(
    v: &mut Vec<f64>,
    joints: &[f64],
    sign: f64,
    closed: bool,
    look: &impl Fn(f64, f64) -> Option<Bend>,
) {
    let tiny = 1e-9 * (v[v.len() - 1] - v[0]);
    for (i, &j) in joints.iter().enumerate() {
        let x = j * sign;
        let seam = i + 1 == joints.len();
        if seam && !closed || !seam && (x <= v[0] + tiny || x >= v[v.len() - 1] - tiny) {
            continue;
        }
        let (a, b) = if seam {
            (v[0] + tiny, v[v.len() - 1] - tiny)
        } else {
            (x - tiny, x + tiny)
        };
        let differ = [0.21, 0.52, 0.83]
            .iter()
            .any(|&k| match (look(a, k), look(b, k)) {
                (Some(a), Some(b)) => {
                    let off = |x: f64, y: f64| (x - y).abs() > 0.02 * (x.abs() + y.abs());
                    off(a.xx, b.xx) || off(a.yy, b.yy)
                }
                _ => false,
            });
        if differ {
            if seam {
                let n = v.len();
                v.insert(n - 1, b);
                v.insert(1, a);
            } else {
                let at = v.partition_point(|&y| y < x - tiny);
                v.splice(at..at + 1, [a, b]);
            }
        }
    }
}

fn at_pole(s: &Free, uv: Vec2) -> bool {
    s.poles().iter().any(|p| {
        let x = if p.sideways { uv.x } else { uv.y };
        (x - p.at).abs() < 1e-9
    })
}

/// How a surface with these derivatives bends. `None` where the parameters do
/// not span the tangent plane.
#[inline]
fn bend(d: &SurfaceD2, map: Map, floor: f64) -> Option<Bend> {
    let f = map.flip;
    let (dx, dy, xx, xy, yy) = if map.turn {
        (d.dv, d.du * -f, d.dvv, d.duv * -f, d.duu)
    } else {
        (d.du * f, d.dv, d.duu, d.duv * f, d.dvv)
    };
    let (e, f, g) = (dx.norm2(), dx.dot(dy), dy.norm2());
    let det = e * g - f * f;
    if !(det > 1e-16 * e * g && det > 0.0) {
        return None;
    }
    let area = det.sqrt();
    let n: Vec3 = dx.cross(dy) / area;
    let side = |d: Vec3, dd: Vec3| dd.dot(n.cross(d)).abs() / area;
    let (side_x, side_y) = (side(dx, xx), side(dy, yy));
    let (l, m, k) = (xx.dot(n), xy.dot(n), yy.dot(n));
    let sum = (e * k - 2.0 * f * m + g * l) / det;
    let gauss = (l * k - m * m) / det;
    let (a, b) = if gauss >= 0.0 {
        (sum.signum(), 0.0)
    } else {
        let q = (sum * sum - 4.0 * gauss).sqrt();
        (sum / q, -2.0 * gauss / q)
    };
    let b = b + floor;
    let out = Bend {
        xx: a * l + b * e,
        xy: a * m + b * f,
        yy: a * k + b * g,
        turn_x: (sum * l - gauss * e).max(0.0),
        turn_y: (sum * k - gauss * g).max(0.0),
        side_x,
        side_y,
    };
    (out.xx.is_finite() && out.xy.is_finite() && out.yy.is_finite()).then_some(out)
}

/// What a face on a free-form surface is, as far as meshing goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// All of the surface is in the plane through the middle of it.
    Flat,
    /// Straight in one direction, along which the normal stays the same. No
    /// points are needed inside such a face.
    Straight,
    Curved,
}

/// Finds out what kind of surface this is. Most curved surfaces show it at the
/// first place looked at.
pub fn shape(s: &Free) -> Shape {
    let srf = s.surface();
    let f = s.frame();
    let ((u0, u1), (v0, v1)) = srf.domain();
    let size = srf.bbox((u0, u1), (v0, v1)).diagonal();
    let flat = srf.control_points().iter().all(|h| {
        let p = Vec3::new(h[0], h[1], h[2]) / h[3];
        (p - f.o).dot(f.z).abs() <= 1e-12 * (size + p.abs().max_elem())
    });
    if flat {
        return Shape::Flat;
    }
    let (bu, bv) = srf.breaks();
    let (lu, lv) = (u1 - u0, v1 - v0);
    let mut along = [true; 2];
    let small = 1e-9 * size;
    for v in bv.windows(2) {
        for u in bu.windows(2) {
            for (a, b) in [(0.5, 0.5), (0.09, 0.17), (0.87, 0.93), (0.21, 0.71)] {
                let uv = vec2(u[0] + (u[1] - u[0]) * a, v[0] + (v[1] - v[0]) * b);
                let d = s.d2(uv);
                let n = d.du.cross(d.dv).unit();
                // How far the surface leaves its tangent plane, were it to go
                // on like this from end to end.
                let twist = d.duv.dot(n).abs() * lu * lv;
                along[0] &= twist <= small && d.duu.dot(n).abs() * lu * lu <= small;
                along[1] &= twist <= small && d.dvv.dot(n).abs() * lv * lv <= small;
            }
            if along == [false; 2] {
                return Shape::Curved;
            }
        }
    }
    Shape::Straight
}

/// The area of a surface as measured by the size of its second fundamental
/// form, about. A mesh needs triangles in proportion to that.
#[cfg(feature = "parallel")]
pub fn bulk(s: &Free) -> f64 {
    let ((u0, u1), (v0, v1)) = s.surface().domain();
    let sum: f64 = [(0.21, 0.21), (0.79, 0.21), (0.21, 0.79), (0.79, 0.79)]
        .iter()
        .map(|&(a, b)| {
            let d = s.d2(vec2(u0 + (u1 - u0) * a, v0 + (v1 - v0) * b));
            let n = d.du.cross(d.dv).unit();
            let gauss = d.duu.dot(n) * d.dvv.dot(n) - crate::math::sq(d.duv.dot(n));
            gauss.abs().sqrt()
        })
        .sum();
    let out = 0.25 * sum * (u1 - u0) * (v1 - v0);
    if out.is_finite() { out } else { 0.0 }
}
