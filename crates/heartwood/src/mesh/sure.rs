//! How fast the derivatives of a free-form surface can change, as a table over
//! the parameters of a face.
//!
//! Each patch is a polynomial, or one divided by another, and so it is a power
//! series around the middle of each cell of the table. The first terms of that
//! are worked out, and the rest is bounded. The sum of the sizes of all terms of
//! a derivative is a bound of it in the whole cell, and it gets close to the
//! truth as the cells get small.
//!
//! Between patches the higher derivatives may jump. The table knows by how much.

use super::bend::Map;
use crate::geom::nurbs::{Hom, MAX_DEGREE, NurbsSurface, SurfaceD2};
use crate::math::vec::vec2;
use crate::math::{Vec2, Vec3};
use std::borrow::Cow;
use std::f64::consts::TAU;

/// Order up to which the terms of a series are worked out.
const TERMS: usize = 6;

/// Order up to which the terms are bounded at least, all of one order together.
const FAR: usize = 16;

/// The highest order there can be in a polynomial.
const LAST: usize = 2 * MAX_DEGREE;

/// Each order after `FAR` is at most this much of the one before.
const SHRINK: f64 = 0.75;

/// How much the weight may vary in a cell, with the powers of `SHRINK` taken
/// out. Otherwise the cell is taken in halves.
const OVER: f64 = 0.35;

/// Largest sizes of the derivatives in one cell of the table.
#[derive(Clone, Copy, Debug)]
pub struct Sure {
    /// By `xx`, `xy` and `yy`.
    pub two: [f64; 3],
    /// By `xxx`, `xxy`, `xyy` and `yyy`.
    pub three: [f64; 4],
    /// By `xxxx` and so on.
    pub four: [f64; 5],
    pub pole: Option<Pole>,
}

/// A side of a cell that is only one point. The derivatives along it are zero
/// there, and grow with the distance.
#[derive(Clone, Copy, Debug)]
pub struct Pole {
    /// Whether this is a line of constant `y`, and where.
    pub level: bool,
    pub at: f64,
    /// By how much the second, the third and the fourth derivative along the
    /// side grow at most for a step of 1 away from it. These numbers hold for
    /// the cells next to this one too.
    pub grow: [f64; 3],
}

impl Pole {
    fn both(a: &Option<Pole>, b: &Option<Pole>) -> Option<Pole> {
        let (a, b) = ((*a)?, (*b)?);
        (a.level == b.level && a.at == b.at).then(|| Pole {
            grow: std::array::from_fn(|k| a.grow[k].max(b.grow[k])),
            ..a
        })
    }

    /// The greatest distance from it in a triangle.
    fn far(&self, q: [Vec2; 3]) -> f64 {
        let far = q.map(|q| (if self.level { q.y } else { q.x } - self.at).abs());
        far[0].max(far[1]).max(far[2])
    }
}

impl Sure {
    /// Nothing is known.
    const NONE: Sure = Sure {
        two: [f64::INFINITY; 3],
        three: [f64::INFINITY; 4],
        four: [f64::INFINITY; 5],
        pole: None,
    };

    /// The bounds between two places of the cell when it is at a pole, where they
    /// are smaller. Nothing when it is not.
    #[inline]
    pub fn near(&self, [lo, hi]: [Vec2; 2]) -> Option<Sure> {
        let p = self.pole?;
        let far = p.far([lo, hi, hi]);
        let k = 1 - p.level as usize;
        let [two, three, four] = p.grow.map(|g| g * far);
        let mut b = *self;
        b.two[2 * k] = b.two[2 * k].min(two);
        b.three[3 * k] = b.three[3 * k].min(three);
        b.four[4 * k] = b.four[4 * k].min(four);
        Some(b)
    }

    /// Bounds that hold in both cells.
    fn both(&self, o: &Sure) -> Sure {
        Sure {
            two: std::array::from_fn(|k| self.two[k].max(o.two[k])),
            three: std::array::from_fn(|k| self.three[k].max(o.three[k])),
            four: std::array::from_fn(|k| self.four[k].max(o.four[k])),
            pole: Pole::both(&self.pole, &o.pole),
        }
    }

    /// The same for a table whose new `x` is the old `y`.
    fn turned(&self) -> Sure {
        fn back<const N: usize>(a: [f64; N]) -> [f64; N] {
            std::array::from_fn(|k| a[N - 1 - k])
        }
        Sure {
            two: back(self.two),
            three: back(self.three),
            four: back(self.four),
            pole: self.pole.map(|p| Pole {
                level: !p.level,
                at: if p.level { p.at } else { -p.at },
                ..p
            }),
        }
    }
}

/// The jump of the second derivative across a line where patches meet.
#[derive(Clone, Copy, Debug)]
struct Jump {
    /// A part of it is this multiple of the first derivative.
    pull: f64,
    /// Bound of the size of the rest.
    rest: f64,
    /// By how much the rest grows at most for a step of 1 away from the pole at
    /// one end of the line.
    grow: f64,
}

/// Nothing when the first derivative jumps.
type Kink = Option<Jump>;

/// The lines between cells that a triangle crosses, as far as derivatives jump
/// there. First those of constant `x`, then those of constant `y`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Crossed {
    /// Number of lines where the third derivative by `x`, or by `y`, jumps and
    /// nothing else.
    pub third: [f64; 2],
    /// Number of lines where lower ones jump, and the sum of these jumps: the
    /// multiple of the first derivative, and the rest.
    pub kinks: f64,
    pub kink: [[f64; 2]; 2],
}

impl Crossed {
    /// The sum of the jumps of the third derivative of the surface, for a step
    /// between two corners. They are at most twice the size of what jumps.
    #[inline]
    pub fn leap(&self, b: &Sure, step: Vec2) -> f64 {
        let cube = |x: f64| x * x * x;
        2.0 * (self.third[0] * b.three[0] * cube(step.x) + self.third[1] * b.three[3] * cube(step.y))
    }
}

/// What happens at a line between two cells of the table.
#[derive(Clone)]
enum Line {
    Smooth,
    /// Only the third derivative across it jumps, and higher ones.
    Third,
    /// By cell along the line.
    Kinks(Vec<Kink>),
}

/// The table for the cells between the lines `xs` and `ys`.
pub struct Table {
    /// One entry for each pair of steps between lines that are not next to each
    /// other within rounding.
    at: Vec<Sure>,
    /// The number of the cell in the table for each step between lines.
    rank: [Vec<u16>; 2],
    /// The low and the high end of each cell.
    ends: [Vec<[f64; 2]>; 2],
    /// What happens at the low end of each cell.
    lines: [Vec<Line>; 2],
    closed: [bool; 2],
}

/// What the table is made from.
pub struct Source<'a> {
    pub srf: &'a NurbsSurface,
    pub map: Map,
    pub lines: [&'a [f64]; 2],
    pub closed: [bool; 2],
    pub jet: &'a dyn Fn(usize, usize) -> &'a SurfaceD2,
    /// The lines on which the surface is only one point: whether `y` is
    /// constant there, and where.
    pub poles: &'a [(bool, f64)],
}

/// Which steps between lines are cells of their own, and the number of the cell
/// that each step belongs to.
fn ranks(v: &[f64]) -> (Vec<usize>, Vec<u16>) {
    let tiny = 1e-6 * (v[v.len() - 1] - v[0]);
    let mut from = Vec::with_capacity(v.len());
    let mut rank = Vec::with_capacity(v.len());
    for (i, w) in v.windows(2).enumerate() {
        if w[1] - w[0] > tiny {
            from.push(i);
        }
        rank.push(from.len().max(1) as u16 - 1);
    }
    if from.is_empty() {
        from.push(0);
    }
    (from, rank)
}

impl Table {
    pub fn new(s: &Source) -> Table {
        let (fx, rx) = ranks(s.lines[0]);
        let (fy, ry) = ranks(s.lines[1]);
        let n = [fx.len(), fy.len()];
        let turn = s.map.turn;
        let breaks = s.srf.breaks();
        let span = |v: &[f64], x: f64| v.partition_point(|&b| b <= x).clamp(1, v.len() - 1) - 1;
        // For each step in one direction the patch, the part of it that is
        // covered, and the powers for that.
        let steps = |k: usize, from: &[usize]| -> Vec<Step> {
            let u = (k == 0) != turn;
            let (v, p) = if u { (breaks.0, s.srf.degrees().0) } else { (breaks.1, s.srf.degrees().1) };
            let at = |i: usize| {
                let uv = s.map.uv(vec2(s.lines[k][i], s.lines[k][i]));
                if u { uv.x } else { uv.y }
            };
            from.iter()
                .map(|&i| {
                    let (a, b) = (at(i), at(i + 1));
                    let patch = span(v, 0.5 * (a + b));
                    let h = v[patch + 1] - v[patch];
                    let [a, b] = [a.min(b), a.max(b)].map(|x| ((x - v[patch]) / h).clamp(0.0, 1.0));
                    Step::new(patch, h, p, [a, b])
                })
                .collect()
        };
        let (sx, sy) = (steps(0, &fx), steps(1, &fy));
        let mut work = Work::new(s.srf, turn);
        let mut at = Vec::with_capacity(n[0] * n[1]);
        let mut patch = Vec::with_capacity(n[0] * n[1]);
        for (b, y) in fy.iter().zip(&sy) {
            work.of = None;
            for (a, x) in fx.iter().zip(&sx) {
                let pole = s.poles.iter().find(|p| {
                    let (v, i) = if p.0 { (s.lines[1], *b) } else { (s.lines[0], *a) };
                    (v[i] - p.1).abs() < 1e-9 || (v[i + 1] - p.1).abs() < 1e-9
                });
                at.push(work.cell(x, y, pole.copied(), 0));
                patch.push([x.patch, y.patch]);
            }
        }
        // At a pole the growth has to hold in the cells beside each one too.
        if !s.poles.is_empty() {
            let near = |k: usize, i: usize| {
                let last = n[k] - 1;
                let before = if i > 0 { Some(i - 1) } else { s.closed[k].then_some(last) };
                let after = if i < last { Some(i + 1) } else { s.closed[k].then_some(0) };
                [before, Some(i), after].into_iter().flatten()
            };
            let poles: Vec<Option<Pole>> = (0..at.len())
                .map(|c| {
                    let (i, j, pole) = (c % n[0], c / n[0], at[c].pole);
                    let level = pole?.level;
                    let along = |k: usize| if level { at[j * n[0] + k].pole } else { at[k * n[0] + i].pole };
                    let there = if level { near(0, i) } else { near(1, j) };
                    there.map(along).fold(pole, |a, b| Pole::both(&a, &b))
                })
                .collect();
            for (here, pole) in at.iter_mut().zip(poles) {
                here.pole = pole;
            }
        }
        let joints = Joints::new(s.srf);
        let line = |k: usize, i: usize| {
            if i == 0 && !s.closed[k] {
                return Line::Smooth;
            }
            // A cell on each side, the first one along the line.
            let place = |i: usize, o: usize| if k == 0 { patch[o * n[0] + i] } else { patch[i * n[0] + o] };
            let before = place(if i > 0 { i } else { n[k] } - 1, 0)[k];
            let (here, axis) = (place(i, 0)[k], k ^ turn as usize);
            if i > 0 && here == before {
                return Line::Smooth;
            }
            match &joints.at[axis][here.max(before) * (i > 0) as usize] {
                Joint::Smooth => Line::Smooth,
                Joint::Third => Line::Third,
                Joint::Kinks(v) => {
                    let jump = |o: usize| v[place(i, o)[1 - k]].then(|| {
                        let cell = |i: usize| if k == 0 { &at[o * n[0] + i] } else { &at[i * n[0] + o] };
                        self::jump(s, [&fx, &fy], k, i, o, [cell(if i > 0 { i } else { n[k] } - 1), cell(i)])
                    });
                    Line::Kinks((0..n[1 - k]).map(jump).collect())
                }
            }
        };
        let lines = [0, 1].map(|k| (0..n[k]).map(|i| line(k, i)).collect());
        // What lies between two cells is less than the rounding of parameters, and
        // counts to the first one.
        let from = [&fx, &fy];
        let ends = [0, 1].map(|k| {
            let (v, from) = (s.lines[k], from[k]);
            let end = |i: usize| if i < from.len() { v[from[i]] } else { v[v.len() - 1] };
            (0..from.len()).map(|i| [if i > 0 { end(i) } else { v[0] }, end(i + 1)]).collect()
        });
        Table {
            at,
            rank: [rx, ry],
            ends,
            lines,
            closed: s.closed,
        }
    }

    /// The cell of the table for a step between two lines in each direction.
    #[inline]
    pub fn cell(&self, i: usize, j: usize) -> [u16; 2] {
        [self.rank[0][i], self.rank[1][j]]
    }

    /// The pole at a side of a cell.
    #[inline]
    pub fn pole(&self, [i, j]: [u16; 2]) -> Option<&Pole> {
        self.at[j as usize * self.ends[0].len() + i as usize].pole.as_ref()
    }

    /// The bounds in the range between two places, when that lies in one cell,
    /// which is where the corners `c` of a triangle in this range are. The second
    /// result is the range of the cell.
    #[inline]
    pub fn one(&self, c: [[u16; 2]; 3], [lo, hi]: [Vec2; 2]) -> Option<(&Sure, [Vec2; 2])> {
        if c[0] != c[1] || c[1] != c[2] {
            return None;
        }
        let [i, j] = c[0].map(usize::from);
        let ([a, b], [d, e]) = (self.ends[0][i], self.ends[1][j]);
        (a <= lo.x && hi.x <= b && d <= lo.y && hi.y <= e)
            .then(|| (&self.at[j * self.ends[0].len() + i], [vec2(a, d), vec2(b, e)]))
    }

    /// Bounds for the range between two places that holds a triangle, whose
    /// corners are given with their cells, the lines that cross it, and the range
    /// of all cells that it meets. Nothing when the first derivatives jump on the
    /// way.
    pub fn over(
        &self,
        c: [([u16; 2], Vec2); 3],
        [low, high]: [Vec2; 2],
    ) -> Option<(Cow<'_, Sure>, Crossed, [Vec2; 2])> {
        // The cells in each direction. On a closed surface they may run over the
        // end.
        let n = [self.ends[0].len(), self.ends[1].len()];
        let range = [0, 1].map(|k| {
            let of = |q: Vec2| if k == 0 { q.x } else { q.y };
            let at = c.map(|(cell, q)| {
                let [a, b] = self.ends[k][cell[k] as usize];
                let off = of(q) - 0.5 * (a + b);
                let turns = if self.closed[k] && off.abs() > 3.0 { (off / TAU).round() as i64 } else { 0 };
                cell[k] as i64 + n[k] as i64 * turns
            });
            let (mut lo, mut hi) = (at[0].min(at[1]).min(at[2]), at[0].max(at[1]).max(at[2]));
            // An end of a cell with a number that may be over the end.
            let end = |i: i64, side: usize| match self.ends[k].get(i as usize) {
                Some(ends) => ends[side],
                None => {
                    let turn = i.div_euclid(n[k] as i64);
                    self.ends[k][i.rem_euclid(n[k] as i64) as usize][side] + turn as f64 * TAU
                }
            };
            while (self.closed[k] || lo > 0) && of(low) < end(lo, 0) {
                lo -= 1;
            }
            while (self.closed[k] || hi + 1 < n[k] as i64) && of(high) > end(hi, 1) {
                hi += 1;
            }
            (lo.rem_euclid(n[k] as i64) as usize, (hi - lo) as usize, [end(lo, 0), end(hi, 1)])
        });
        let [x, y] = [range[0].2, range[1].2];
        let room = [vec2(x[0], y[0]), vec2(x[1], y[1])];
        let cells = |k: usize| {
            let (from, more, _) = range[k];
            (0..=more.min(n[k] - 1)).map(move |i| (from + i) % n[k])
        };
        let mut sure = Cow::Borrowed(&self.at[range[1].0 * n[0] + range[0].0]);
        for j in cells(1) {
            for i in cells(0) {
                if (i, j) != (range[0].0, range[1].0) {
                    sure = Cow::Owned(sure.both(&self.at[j * n[0] + i]));
                }
            }
        }
        let mut crossed = Crossed::default();
        for k in 0..2 {
            let (from, more, _) = range[k];
            for i in 1..=more {
                match &self.lines[k][(from + i) % n[k]] {
                    Line::Smooth => {}
                    Line::Third => crossed.third[k] += 1.0,
                    Line::Kinks(v) => {
                        let far = match sure.pole {
                            Some(p) if p.level == (k == 0) => p.far([low, high, high]),
                            _ => f64::INFINITY,
                        };
                        let mut most = [0f64; 2];
                        for o in cells(1 - k) {
                            let one = v[o]?;
                            let rest = one.rest.min(one.grow * far);
                            most = [most[0].max(one.pull), most[1].max(rest)];
                        }
                        crossed.kinks += 1.0;
                        crossed.kink[k][0] += most[0];
                        crossed.kink[k][1] += most[1];
                    }
                }
            }
        }
        Some((sure, crossed, room))
    }

    /// The same table for rows that run the other way: the new `x` is the old
    /// `y`, the new `y` is minus the old `x`.
    pub fn turned(&self) -> Table {
        let [nx, ny] = [self.ends[0].len(), self.ends[1].len()];
        let mut at = Vec::with_capacity(self.at.len());
        for i in (0..nx).rev() {
            at.extend((0..ny).map(|j| self.at[j * nx + i].turned()));
        }
        let last = nx as u16 - 1;
        // The low end of a cell was the high end, which is the low end of the
        // next one. The first cell on a surface that is not closed has none.
        let from_x = (0..nx).map(|i| self.lines[0][(nx - i) % nx].clone());
        let from_y = self.lines[1].iter().map(|l| match l {
            Line::Kinks(v) => Line::Kinks(v.iter().rev().copied().collect()),
            l => l.clone(),
        });
        Table {
            at,
            rank: [
                self.rank[1].clone(),
                self.rank[0].iter().rev().map(|r| last - r).collect(),
            ],
            ends: [self.ends[1].clone(), self.ends[0].iter().rev().map(|[a, b]| [-b, -a]).collect()],
            lines: [from_y.collect(), from_x.collect()],
            closed: [self.closed[1], self.closed[0]],
        }
    }
}

/// A step of the table in one direction.
struct Step {
    patch: usize,
    /// The part of the patch, which runs from 0 to 1.
    part: [f64; 2],
    /// Size of the patch in the parameter.
    size: f64,
    /// For each control point its polynomial, in powers of the distance from the
    /// middle of the step. Half of the step counts as 1.
    powers: Vec<f64>,
}

impl Step {
    fn new(patch: usize, size: f64, degree: usize, part: [f64; 2]) -> Step {
        let n = degree + 1;
        let (m, h) = (0.5 * (part[0] + part[1]), 0.5 * (part[1] - part[0]));
        let mut b = vec![0.0; n * n];
        b[0] = 1.0;
        for r in 1..n {
            for i in (0..=r).rev() {
                for k in (0..=r).rev() {
                    // Each is a mix of two from the degree below.
                    let old = |i: usize, k: usize| b[i * n + k];
                    let mut sum = (1.0 - m) * old(i, k);
                    if k > 0 {
                        sum -= h * old(i, k - 1);
                    }
                    if i > 0 {
                        sum += m * old(i - 1, k);
                    }
                    if i > 0 && k > 0 {
                        sum += h * old(i - 1, k - 1);
                    }
                    b[i * n + k] = sum;
                }
            }
        }
        Step {
            patch,
            part,
            size,
            powers: b,
        }
    }

    fn half(&self) -> f64 {
        0.5 * (self.part[1] - self.part[0]) * self.size
    }

    /// The lower and the upper half.
    fn halves(&self, degree: usize) -> [Step; 2] {
        let [a, b] = self.part;
        let m = 0.5 * (a + b);
        [[a, m], [m, b]].map(|part| Step::new(self.patch, self.size, degree, part))
    }
}

/// Works out the bounds for the cells of a table.
struct Work<'a> {
    srf: &'a NurbsSurface,
    /// The first parameter of the table is the second one of the surface.
    turn: bool,
    degrees: [usize; 2],
    /// Control points in powers of `y`, for the patch with this number in `x`
    /// and the row of cells that is being worked on.
    row: Vec<Hom>,
    of: Option<usize>,
    /// The same in powers of `x` too.
    both: Vec<Hom>,
    rest: Vec<Hom>,
}

/// `n (n - 1) (n - 2) ...` with `k` factors, what is left of a power after `k`
/// derivatives.
const FALL: [[f64; 5]; LAST + 1] = {
    let mut out = [[1.0; 5]; LAST + 1];
    let mut n = 0;
    while n <= LAST {
        let mut k = 1;
        while k < 5 {
            out[n][k] = if n >= k { out[n][k - 1] * (n - k + 1) as f64 } else { 0.0 };
            k += 1;
        }
        n += 1;
    }
    out
};

/// One over the powers of `SHRINK`.
const GROW: [f64; LAST + 1] = {
    let mut out = [1.0; LAST + 1];
    let mut n = 1;
    while n <= LAST {
        out[n] = out[n - 1] / SHRINK;
        n += 1;
    }
    out
};

/// Sum of `FALL[n][k]` times the power `n` of `SHRINK` over all `n` above
/// `FAR`, by `k`.
const BEYOND: [f64; 5] = {
    let mut out = [0.0; 5];
    let mut k = 0;
    while k < 5 {
        let (mut n, mut power) = (1, SHRINK);
        // What comes after this many is nothing within rounding.
        while n < 400 {
            if n > FAR {
                let (mut fall, mut i) = (1.0, 0);
                while i < k {
                    fall *= (n - i) as f64;
                    i += 1;
                }
                out[k] += fall * power;
            }
            power *= SHRINK;
            n += 1;
        }
        k += 1;
    }
    out
};

impl<'a> Work<'a> {
    fn new(srf: &'a NurbsSurface, turn: bool) -> Work<'a> {
        let (p, q) = srf.degrees();
        Work {
            srf,
            turn,
            degrees: if turn { [q, p] } else { [p, q] },
            row: Vec::new(),
            of: None,
            both: Vec::new(),
            rest: Vec::new(),
        }
    }

    /// The bounds in the cell of two steps. `pole` tells the side of it that is
    /// one point: whether `y` is constant there, and where.
    fn cell(&mut self, x: &Step, y: &Step, pole: Option<(bool, f64)>, depth: u32) -> Sure {
        let [p, q] = self.degrees;
        if self.of != Some(x.patch) {
            let (i, j) = if self.turn { (y.patch, x.patch) } else { (x.patch, y.patch) };
            let net = self.srf.patch(i, j).points;
            let step = if self.turn { [q + 1, 1] } else { [1, p + 1] };
            self.row.clear();
            for i in 0..=p {
                for l in 0..=q {
                    self.row.push(mix((0..=q).map(|j| (y.powers[j * (q + 1) + l], &net[i * step[0] + j * step[1]]))));
                }
            }
            self.of = Some(x.patch);
        }
        self.both.clear();
        for k in 0..=p {
            for l in 0..=q {
                self.both.push(mix((0..=p).map(|i| (x.powers[i * (p + 1) + k], &self.row[i * (q + 1) + l]))));
            }
        }
        let half = [x.half(), y.half()];
        if half[0] > 0.0 && half[1] > 0.0 {
            let grow = match pole {
                Some((level, _)) => self.grow(x, y, half, level),
                None => Some([0.0; 3]),
            };
            if let Some(grow) = grow
                && let Some(most) = bounds(&mut self.both, self.degrees)
            {
                let power = |h: f64| [1.0, h, h * h, h * h * h, h * h * h * h];
                let (a, b) = (power(1.0 / half[0]), power(1.0 / half[1]));
                let of = |i: usize, j: usize| most[i][j] * a[i] * b[j];
                return Sure {
                    two: [of(2, 0), of(1, 1), of(0, 2)],
                    three: [of(3, 0), of(2, 1), of(1, 2), of(0, 3)],
                    four: [of(4, 0), of(3, 1), of(2, 2), of(1, 3), of(0, 4)],
                    pole: pole.map(|(level, at)| Pole { level, at, grow }),
                };
            }
        }
        if depth == 8 || !(half[0] > 0.0 && half[1] > 0.0) {
            return Sure::NONE;
        }
        // The weights differ too much for a cell of this size.
        if x.part[1] - x.part[0] >= y.part[1] - y.part[0] {
            let [a, b] = x.halves(p).map(|x| self.cell(&x, y, pole, depth + 1));
            a.both(&b)
        } else {
            let [a, b] = y.halves(q).map(|y| {
                self.of = None;
                self.cell(x, &y, pole, depth + 1)
            });
            self.of = None;
            a.both(&b)
        }
    }
}

impl Work<'_> {
    /// How fast the derivatives along a side of the cell that is one point grow
    /// with the distance from it.
    ///
    /// The surface, seen from that point, is the distance times another quotient
    /// of polynomials. The derivatives along the side leave the distance alone.
    fn grow(&mut self, x: &Step, y: &Step, half: [f64; 2], level: bool) -> Option<[f64; 3]> {
        let [p, q] = self.degrees;
        let (n, other) = if level { (q, p) } else { (p, q) };
        let step = if level { y } else { x };
        let at = |along: usize, k: usize| if level { along * (q + 1) + k } else { k * (q + 1) + along };
        // The side is at -1 or at 1, as seen from the middle.
        let end = if step.part[0] <= 1.0 - step.part[1] { -1.0 } else { 1.0 };
        let here = |c: usize| (0..=n).rev().fold(0.0, |sum, k| sum * end + self.both[at(0, k)][c]);
        let w = here(3);
        let point = [here(0) / w, here(1) / w, here(2) / w];
        self.rest.clear();
        self.rest.resize(self.both.len(), [0.0; 4]);
        for a in 0..=other {
            // Division by the distance, from the highest power down.
            let mut last = [0.0; 3];
            for k in (0..=n).rev() {
                let h = self.both[at(a, k)];
                self.rest[at(a, k)] = [last[0], last[1], last[2], h[3]];
                last = std::array::from_fn(|c| last[c] * end + h[c] - point[c] * h[3]);
            }
        }
        let most = bounds(&mut self.rest, self.degrees)?;
        let h = 1.0 / half[!level as usize];
        // The distance counts in halves of the cell too.
        let far = 1.0 / half[level as usize];
        let most = |k: usize| if level { most[k][0] } else { most[0][k] };
        Some([most(2) * h * h * far, most(3) * h * h * h * far, most(4) * h * h * h * h * far])
    }
}

fn mix<'a>(all: impl Iterator<Item = (f64, &'a Hom)>) -> Hom {
    all.fold([0.0; 4], |sum, (k, h)| std::array::from_fn(|c| sum[c] + k * h[c]))
}

/// Largest sizes, in a cell from -1 to 1 in both directions, of the derivatives
/// that are taken `i` times by `x` and `j` times by `y`, as `[i][j]`, up to the
/// fourth. `both` are the polynomials by powers, with the weight last. Nothing
/// when the weight may come close to zero, as far as this can tell.
fn bounds(both: &mut [Hom], [p, q]: [usize; 2]) -> Option<[[f64; 5]; 5]> {
    // The derivatives do not depend on where the surface is. With its middle at
    // zero the terms are smallest.
    let scale = 1.0 / both[0][3];
    let mid = both[0].map(|x| x * scale);
    for h in both.iter_mut() {
        let w = h[3] * scale;
        *h = [h[0] * scale - mid[0] * w, h[1] * scale - mid[1] * w, h[2] * scale - mid[2] * w, w];
    }
    let w = |k: usize, l: usize| both[k * (q + 1) + l][3];
    // The weights of a surface that was made by sweeping or turning a curve are
    // products of one number for each direction. What is less than this next to
    // the weight in the middle comes from rounding.
    if (1..=p).all(|k| (1..=q).all(|l| (w(k, l) - w(k, 0) * w(0, l)).abs() < 1e-13)) {
        apart(both, [p, q])
    } else {
        together(both, [p, q])
    }
}

/// A weight that depends on one direction only, and is 1 in the middle.
struct Weight {
    /// By power, without the 1.
    w: [f64; MAX_DEGREE + 1],
    degree: usize,
    /// The quotient is worked out or bounded term by term up to this power.
    last: usize,
}

/// Sizes of the terms of a series in one direction, by power.
type Sizes = [f64; FAR + 1];

impl Weight {
    fn new(degree: usize, of: impl Fn(usize) -> f64) -> Option<Weight> {
        let mut w = [0.0; MAX_DEGREE + 1];
        let mut over = 0.0;
        for k in (1..=degree).rev() {
            w[k] = of(k);
            over = (over + w[k].abs()) / SHRINK;
        }
        // Without a weight the quotient is the polynomial itself.
        let last = if over > 0.0 { FAR } else { degree };
        (over <= OVER).then_some(Weight { w, degree, last })
    }

    /// The sums over all terms of what is left of them after 0 to 4 derivatives.
    /// `s` holds the sizes of the terms of the quotient up to the power `known`
    /// and those of the polynomial after that.
    fn sums(&self, s: &mut Sizes, known: usize, from: usize) -> [f64; 5] {
        let mut out = [0.0; 5];
        let mut most = 0.0;
        if self.last == FAR {
            for n in known + 1..=FAR {
                s[n] += (1..=self.degree.min(n)).map(|k| self.w[k].abs() * s[n - k]).sum::<f64>();
            }
            // When the last ones are at most `most` times the powers of `SHRINK`,
            // all later ones are too.
            for n in FAR + 1 - self.degree..=FAR {
                most = f64::max(most, s[n] * GROW[n]);
            }
        }
        for n in from..=self.last {
            for k in 0..5 {
                out[k] += s[n] * FALL[n][k];
            }
        }
        for k in 0..5 {
            out[k] += most * BEYOND[k];
        }
        out
    }
}

/// The bounds when the weight is a product of one for each direction. Then the
/// polynomial can be divided by one after the other, and high powers in one
/// direction say nothing about the derivatives in the other.
fn apart(both: &[Hom], [p, q]: [usize; 2]) -> Option<[[f64; 5]; 5]> {
    let at = |k: usize, l: usize| {
        let h = &both[k * (q + 1) + l];
        [h[0], h[1], h[2]]
    };
    let size = |t: [f64; 3]| (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
    let less = |t: [f64; 3], w: f64, o: [f64; 3]| [t[0] - w * o[0], t[1] - w * o[1], t[2] - w * o[2]];
    let x = Weight::new(p, |k| both[k * (q + 1)][3])?;
    let y = Weight::new(q, |l| both[l][3])?;

    // The terms after the division by the weight in `x`, for each power of `y`.
    // Those of high powers are only bounded, all of them together.
    let mut terms = [[[0.0; 3]; MAX_DEGREE + 1]; TERMS + 1];
    let mut high = [[0.0; 5]; MAX_DEGREE + 1];
    let first = TERMS.min(x.last);
    for l in 0..=q {
        for k in 0..=first {
            let mut t = if k <= p { at(k, l) } else { [0.0; 3] };
            if x.last == FAR {
                for a in 1..=k.min(p) {
                    t = less(t, x.w[a], terms[k - a][l]);
                }
            }
            terms[k][l] = t;
        }
        if x.last > TERMS {
            let mut s = [0.0; FAR + 1];
            for k in 0..=p.max(TERMS) {
                s[k] = size(if k <= TERMS { terms[k][l] } else { at(k, l) });
            }
            high[l] = x.sums(&mut s, TERMS, TERMS + 1);
        }
    }
    // Then by the one in `y`.
    let mut out = [[0.0; 5]; 5];
    for (k, row) in terms[..=first].iter().enumerate() {
        let mut s = [0.0; FAR + 1];
        let mut done = [[0.0; 3]; TERMS + 1];
        for l in 0..=TERMS.min(y.last) {
            let mut t = if l <= q { row[l] } else { [0.0; 3] };
            if y.last == FAR {
                for b in 1..=l.min(q) {
                    t = less(t, y.w[b], done[l - b]);
                }
            }
            done[l] = t;
            s[l] = size(t);
        }
        for l in TERMS + 1..=q {
            s[l] = size(row[l]);
        }
        let sums = y.sums(&mut s, TERMS, 0);
        for i in 0..=k.min(4) {
            for j in 0..5 {
                out[i][j] += FALL[k][i] * sums[j];
            }
        }
    }
    if x.last > TERMS {
        for i in 0..5 {
            let mut s = [0.0; FAR + 1];
            for l in 0..=q {
                s[l] = high[l][i];
            }
            let sums = y.sums(&mut s, 0, 0);
            for j in 0..5 {
                out[i][j] += sums[j];
            }
        }
    }
    Some(out)
}

/// The bounds for any other weight. Where the terms are not worked out, those of
/// one order in both directions are bounded together.
fn together(both: &[Hom], [p, q]: [usize; 2]) -> Option<[[f64; 5]; 5]> {
    let at = |k: usize, l: usize| &both[k * (q + 1) + l];
    let mut weight = [0.0; LAST + 1];
    for k in 0..=p {
        for l in 0..=q {
            weight[k + l] += at(k, l)[3].abs();
        }
    }
    let over = weight[1..=p + q].iter().rev().fold(0.0, |over, w| (over + w) / SHRINK);
    if !(over <= OVER) {
        return None;
    }
    let mut terms = [[[0f64; 3]; TERMS + 1]; TERMS + 1];
    let mut size = [[0f64; TERMS + 1]; TERMS + 1];
    for order in 1..=TERMS {
        for k in 0..=order {
            let l = order - k;
            let mut t = [0.0; 3];
            if k <= p && l <= q {
                let h = at(k, l);
                t = [h[0], h[1], h[2]];
            }
            for a in 0..=k.min(p) {
                for b in 0..=l.min(q) {
                    if (a, b) != (0, 0) {
                        let (w, s) = (at(a, b)[3], &terms[k - a][l - b]);
                        t = [t[0] - w * s[0], t[1] - w * s[1], t[2] - w * s[2]];
                    }
                }
            }
            terms[k][l] = t;
            size[k][l] = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
        }
    }
    // What the higher terms come to in a derivative that is taken so many times
    // in one direction, of so many times in all. Only the terms that have at
    // least that power in this direction count.
    let last = FAR.max(p + q);
    let high = |axis: usize| {
        let power = |k: usize, l: usize| if axis == 0 { k } else { l };
        // The weights by order, and by the power in this direction up to 4.
        let mut w = [[0.0; 5]; LAST + 1];
        let mut sums = [[0.0; 5]; LAST + 1];
        for k in 0..=p {
            for l in 0..=q {
                let h = at(k, l);
                w[k + l][power(k, l).min(4)] += h[3].abs();
                if k + l > TERMS {
                    let one = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt();
                    sums[k + l][..=power(k, l).min(4)].iter_mut().for_each(|s| *s += one);
                }
            }
        }
        for order in 1..=TERMS {
            for k in 0..=order {
                let one = size[k][order - k];
                sums[order][..=power(k, order - k).min(4)].iter_mut().for_each(|s| *s += one);
            }
        }
        // The factors with the powers of `SHRINK` taken out.
        let mut factor = [0.0; 5];
        for m in 1..=p + q {
            for a in 0..5 {
                factor[a] += w[m][a] * GROW[m];
            }
        }
        for n in TERMS + 1..=last {
            for m in 1..=(p + q).min(n) {
                let from = sums[n - m];
                for a in 0..=m.min(4) {
                    for i in 0..a {
                        sums[n][i] += w[m][a] * from[0];
                    }
                    for i in a..5 {
                        sums[n][i] += w[m][a] * from[i - a];
                    }
                }
            }
        }
        // As in `Weight::sums`. A term with a power can also come from one with a
        // lower power.
        let mut most = [0f64; 5];
        for i in 0..5 {
            for n in last + 1 - (p + q)..=last {
                most[i] = most[i].max(sums[n][i] * GROW[n]);
            }
            let lower: f64 = (1..=i).map(|a| factor[a] * most[i - a]).sum();
            let same = factor[0] + if i == 0 { factor[1..].iter().sum() } else { factor[i + 1..].iter().sum::<f64>() };
            most[i] = most[i].max(lower / (1.0 - same));
        }
        let mut out = [[0.0; 5]; 5];
        for i in 0..5 {
            for k in i.max(1)..5 {
                let sum: f64 = (TERMS + 1..=last).map(|n| sums[n][i] * FALL[n][k]).sum();
                out[i][k] = sum + most[i] * BEYOND[k];
            }
        }
        out
    };
    let high = [high(0), high(1)];
    let mut out = [[0.0; 5]; 5];
    for i in 0..5 {
        for j in 0..5 - i {
            let mut sum = high[0][i][i + j].min(high[1][j][i + j]);
            for k in i..=TERMS - j {
                for l in j..=TERMS - k {
                    sum += size[k][l] * FALL[k][i] * FALL[l][j];
                }
            }
            out[i][j] = sum;
        }
    }
    Some(out)
}

/// How the patches of a surface meet.
enum Joint {
    Smooth,
    /// Only the third derivative across it jumps, and higher ones.
    Third,
    /// The second one jumps, or may do so. By patch along the joint whether the
    /// first one does not.
    Kinks(Vec<bool>),
}

/// The joints by direction. The seam of a closed direction comes first.
struct Joints {
    at: [Vec<Joint>; 2],
}

impl Joints {
    fn new(srf: &NurbsSurface) -> Joints {
        let breaks = srf.breaks();
        let (p, q) = srf.degrees();
        let (ku, kv) = srf.knots();
        let one = |k: usize| {
            let (knots, breaks, other) = [(ku, breaks.0, breaks.1), (kv, breaks.1, breaks.0)][k];
            let closed = [srf.closed_u(), srf.closed_v()][k];
            let n = breaks.len() - 1;
            let kinks = |i: usize| {
                let along = |j: usize| smooth(srf, k, [(i + n - 1) % n, i], j);
                Joint::Kinks((0..other.len() - 1).map(along).collect())
            };
            let joint = |i: usize| {
                // The derivatives up to this one do not jump.
                let smooth = [p, q][k] as i64 - knots.iter().filter(|&&x| x == breaks[i]).count() as i64;
                match (i, smooth) {
                    (0, _) if closed => kinks(0),
                    (0, _) | (_, 3..) => Joint::Smooth,
                    (_, 2) => Joint::Third,
                    _ => kinks(i),
                }
            };
            (0..n).map(joint).collect()
        };
        Joints { at: [one(0), one(1)] }
    }
}

/// Compares the patches `i` in the direction `k` where they meet, over the
/// patch `j` in the other direction. Returns whether the surface and its first
/// derivatives are the same on both sides.
fn smooth(srf: &NurbsSurface, k: usize, i: [usize; 2], j: usize) -> bool {
    let patch = |i: usize| if k == 0 { srf.patch(i, j) } else { srf.patch(j, i) };
    let (a, b) = (patch(i[0]), patch(i[1]));
    let (p, q) = if k == 0 { a.degree } else { (a.degree.1, a.degree.0) };
    let wide = a.degree.0 + 1;
    // Control point `c` across the joint and `d` along it.
    let at = |s: &[Hom], c: usize, d: usize| if k == 0 { s[c + d * wide] } else { s[d + c * wide] };
    let size = |r: [(f64, f64); 2]| r[k].1 - r[k].0;
    let (ha, hb) = (size([a.u, a.v]), size([b.u, b.v]));
    let long = |h: &Hom| h[0].abs().max(h[1].abs()).max(h[2].abs()) + h[3].abs();
    // The first derivatives are the same when those of the control points differ
    // by one multiple of the points on the joint.
    let sum = |d: usize| -> Hom {
        let (x, y) = (at(a.points, p - 1, d), at(b.points, 1, d));
        std::array::from_fn(|c| x[c] / ha + y[c] / hb)
    };
    let ratio = sum(0)[3] / at(b.points, 0, 0)[3];
    let step = (0..=q)
        .map(|d| {
            let (x, y) = (at(b.points, 0, d), at(b.points, 1, d));
            (0..3).map(|c| (y[c] / y[3] - x[c] / x[3]).abs()).fold(0.0, f64::max) * y[3] / hb
        })
        .fold(0.0, f64::max);
    (0..=q).all(|d| {
        let (s, o, l) = (sum(d), at(b.points, 0, d), at(a.points, p, d));
        let off = (0..4).map(|c| (s[c] - ratio * o[c]).abs()).fold(0.0, f64::max);
        let gap = (0..4).map(|c| (l[c] - o[c]).abs()).fold(0.0, f64::max);
        // A kink of this size changes no height by as much as a millionth of
        // the length of an edge.
        let fine = 1e-7 * step + 1e-12 * long(&s);
        off <= fine && gap <= 1e-9 * long(&o) + fine * hb
    })
}

/// How the second derivative across the low side of a cell jumps there. The cell
/// is the one with the number `i` in the direction `k` and `o` in the other one.
/// `cells` are the bounds for the one before it and for itself.
///
/// The jump is known at both ends of the side. In between it is as far from the
/// straight line as its own second derivative along the side allows.
fn jump(s: &Source, from: [&Vec<usize>; 2], k: usize, i: usize, o: usize, cells: [&Sure; 2]) -> Jump {
    let before = from[k][if i > 0 { i } else { from[k].len() } - 1] + 1;
    let here = from[k][i];
    let jet = |side: usize, end: usize| {
        let (line, end) = ([before, here][side], from[1 - k][o] + end);
        let d = if before != here {
            *if k == 0 { (s.jet)(line, end) } else { (s.jet)(end, line) }
        } else {
            // The line is not there twice when both sides looked the same at the
            // places that were tried.
            let (v, w) = (s.lines[k], s.lines[1 - k][end]);
            let x = v[line] + (side as f64 - 0.5) * 1e-9 * (v[v.len() - 1] - v[0]);
            let uv = s.map.uv(if k == 0 { vec2(x, w) } else { vec2(w, x) });
            s.srf.d2(uv.x, uv.y)
        };
        if (k == 0) != s.map.turn { (d.du, d.duu) } else { (d.dv, d.dvv) }
    };
    let ends = [0, 1].map(|e| {
        let ((_, low), (first, high)) = (jet(0, e), jet(1, e));
        (first, high - low)
    });
    // Where parts of the same curve meet the second derivatives often differ by
    // a multiple of the first one, which only says how fast the parameter runs.
    let sum = |f: &dyn Fn(&(Vec3, Vec3)) -> f64| ends.iter().map(f).sum::<f64>();
    let pull = sum(&|e| e.0.dot(e.1)) / sum(&|e| e.0.norm2()).max(1e-300);
    let rest = ends.map(|e| (e.1 - e.0 * pull).norm());
    let bend = cells[0].four[2] + cells[1].four[2] + pull.abs() * cells[1].three[2 - k];
    let v = s.lines[1 - k];
    let (lo, hi) = (v[from[1 - k][o]], v[from[1 - k][o] + 1]);
    let h = hi - lo;
    let pole = cells[1].pole.filter(|p| p.level == (k == 0));
    Jump {
        pull: pull.abs(),
        rest: rest[0].max(rest[1]) + 0.125 * h * h * bend,
        grow: pole.map_or(f64::INFINITY, |p| {
            let far = if (p.at - lo).abs() < (p.at - hi).abs() { rest[1] } else { rest[0] };
            far / h + 0.5 * h * bend
        }),
    }
}
