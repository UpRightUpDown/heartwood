//! The boundary of a face laid out in the parameters of a NURBS surface.
//!
//! Both the reader, which cuts faces along creases, and the writer, which cuts
//! them along seams, have to know where the edges of a face run in `u` and `v`.

use heartwood::TOL;
use heartwood::geom::Curve;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::math::poly::find_root;
use heartwood::math::{Point, Vec2, unwrap_near};
use std::ops::Range;

/// Points this close to a pole have no parameter round it.
const TIP: f64 = 1e-6;

/// One coordinate of a place: `u` for 0 and `v` for 1.
pub fn get(p: Vec2, d: usize) -> f64 {
    if d == 0 { p.x } else { p.y }
}
pub fn set(p: &mut Vec2, d: usize, x: f64) {
    *(if d == 0 { &mut p.x } else { &mut p.y }) = x;
}

/// A side of the domain that is drawn together to a point.
#[derive(Clone, Copy, Debug)]
pub struct Tip {
    pub p: Point,
    /// The coordinate that is constant along the side.
    pub d: usize,
    pub high: bool,
    /// Its value.
    pub at: f64,
}

/// A surface with what is needed to follow curves on it.
pub struct Sheet<'a> {
    pub s: &'a NurbsSurface,
    /// How far each direction runs until it comes back, or zero.
    pub period: [f64; 2],
    pub domain: [(f64, f64); 2],
    pub tips: Vec<Tip>,
    /// About how long a unit of each parameter is.
    scale: [f64; 2],
}

/// An edge of a loop on a surface.
#[derive(Clone, Debug)]
pub struct Track {
    /// Parameters of the edge and places on the surface, in the direction of
    /// the loop. A place continues from the one before, so it may be outside
    /// the domain in a closed direction.
    pub at: Vec<(f64, Vec2)>,
    /// The tips at the start and at the end, by number.
    pub tips: [Option<usize>; 2],
    /// Places round the tip at the end, up to the start of the next edge.
    pub round: Vec<Vec2>,
    /// The largest distance of the edge from the surface.
    pub off: f64,
}

/// A curve with its range and whether the loop runs along it.
pub type Run<'c> = (&'c Curve, f64, f64, bool);

impl<'a> Sheet<'a> {
    /// `meets` says for each direction whether its ends lie on each other. They
    /// may do so at an angle.
    pub fn new(s: &'a NurbsSurface, meets: [bool; 2]) -> Sheet<'a> {
        let (u, v) = s.domain();
        let domain = [u, v];
        let size = s.bbox(u, v).diagonal();
        let mut tips = Vec::new();
        let mut scale = [0.0; 2];
        for d in 0..2 {
            let point = |x: f64, k: f64| {
                let r = domain[1 - d];
                let y = r.0 + (r.1 - r.0) * k;
                if d == 0 { s.eval(x, y) } else { s.eval(y, x) }
            };
            for (high, at) in [(false, domain[d].0), (true, domain[d].1)] {
                let p = point(at, 0.0);
                if [0.13, 0.37, 0.61, 0.89]
                    .iter()
                    .all(|&k| point(at, k).dist(p) <= 1e-9 * size)
                {
                    tips.push(Tip { p, d, high, at });
                }
            }
            // Length of a few lines across the surface.
            let r = domain[d];
            let long = |k: f64| {
                let at = |i: usize| point(r.0 + (r.1 - r.0) * i as f64 / 8.0, k);
                (0..8).map(|i| at(i).dist(at(i + 1))).sum::<f64>()
            };
            let long = long(0.21).max(long(0.52)).max(long(0.83));
            scale[d] = (long / (r.1 - r.0)).max(1e-300);
        }
        let period = [0, 1].map(|d| {
            if meets[d] {
                domain[d].1 - domain[d].0
            } else {
                0.0
            }
        });
        Sheet {
            s,
            period,
            domain,
            tips,
            scale,
        }
    }

    /// The way from `b` to `a` in one direction, the short way round.
    pub fn step(&self, d: usize, a: f64, b: f64) -> f64 {
        if self.period[d] > 0.0 {
            unwrap_near(a - b, 0.0, self.period[d])
        } else {
            a - b
        }
    }
    /// The same place in the turn that is closest to `near`.
    pub fn close_to(&self, mut p: Vec2, near: Vec2) -> Vec2 {
        for d in 0..2 {
            let x = get(near, d) + self.step(d, get(p, d), get(near, d));
            set(&mut p, d, x);
        }
        p
    }
    /// A step in parameters as about its length on the surface.
    pub fn long(&self, d: usize, x: f64) -> f64 {
        x * self.scale[d]
    }
    fn scaled(&self, p: Vec2) -> Vec2 {
        Vec2::new(p.x * self.scale[0], p.y * self.scale[1])
    }

    /// The place of a point and its distance from the surface.
    pub fn foot(&self, p: Point, hint: Option<Vec2>) -> (Vec2, f64) {
        let off = |uv: Vec2| self.s.eval(uv.x, uv.y).dist(p);
        if let Some(h) = hint {
            let uv = self.s.project(p, Some(h));
            let d = off(uv);
            if d < 1e-3 {
                return (self.close_to(uv, h), d);
            }
        }
        let uv = self.s.project(p, None);
        (hint.map_or(uv, |h| self.close_to(uv, h)), off(uv))
    }

    /// Follows an edge. `from` is the place where the edge before it ended.
    fn track(&self, (c, t0, t1, fwd): Run, from: Option<Vec2>) -> Track {
        let mut ts = Vec::new();
        params(c, t0, t1, &mut ts);
        if !fwd {
            ts.reverse();
        }
        let tip = |p: Point| self.tips.iter().position(|t| t.p.dist(p) < TIP);
        let ends = [ts[0], ts[ts.len() - 1]];
        let tips = ends.map(|t| tip(c.eval(t)));
        let mut off = 0.0f64;
        let mut hint = from;
        let mut at: Vec<(f64, Vec2)> = Vec::with_capacity(ts.len() + 8);
        let inner = tips[0].is_some() as usize..ts.len() - tips[1].is_some() as usize;
        for &t in &ts[inner] {
            // Steps that go far are taken in smaller ones. Where the places jump at random,
            // smaller steps do not help, and without a limit there would be no end to them.
            let least = at.last().map_or(0.0, |x| (t - x.0).abs() / 1024.0);
            let mut todo = vec![t];
            while let Some(&t) = todo.last() {
                let (uv, d) = self.foot(c.eval(t), hint);
                if let Some(&(last, was)) = at.last() {
                    let wide = |d: usize| {
                        let r = self.domain[d];
                        (get(uv, d) - get(was, d)).abs() > 0.12 * (r.1 - r.0)
                    };
                    let mid = 0.5 * (last + t);
                    let far = (t - last).abs() > least && mid != last && mid != t;
                    if far && (wide(0) || wide(1)) && todo.len() < 8 {
                        todo.push(mid);
                        continue;
                    }
                }
                off = off.max(d);
                at.push((t, uv));
                hint = Some(uv);
                todo.pop();
            }
        }
        // At a tip the parameter round it is that of the way in or out.
        for (end, tip) in tips.into_iter().enumerate() {
            let Some(tip) = tip.map(|i| self.tips[i]) else {
                continue;
            };
            let next = if end == 0 { at.first() } else { at.last() };
            let mut uv = next.map_or(Vec2::new(self.domain[0].0, self.domain[1].0), |x| x.1);
            let x = get(uv, tip.d);
            set(&mut uv, tip.d, x + self.step(tip.d, tip.at, x));
            if end == 0 {
                at.insert(0, (ends[0], uv));
            } else {
                at.push((ends[1], uv));
            }
        }
        Track {
            at,
            tips,
            round: Vec::new(),
            off,
        }
    }

    /// Lays out a loop. `left` says whether the face is on the left of it, seen
    /// with `u` to the right and `v` up.
    pub fn lap<'c>(&self, runs: impl Iterator<Item = Run<'c>>, left: bool) -> Vec<Track> {
        let mut out: Vec<Track> = Vec::new();
        for run in runs {
            // Behind a tip the edge starts at a new place round it.
            let from = out.last().filter(|t| t.tips[1].is_none());
            let from = from.and_then(|t| t.at.last()).map(|x| x.1);
            let t = self.track(run, from);
            out.push(t);
        }
        for i in 0..out.len() {
            let Some(tip) = out[i].tips[1].map(|k| self.tips[k]) else {
                continue;
            };
            let j = (i + 1) % out.len();
            if out[j].tips[0].is_none() {
                continue;
            }
            let (a, b) = (out[i].at[out[i].at.len() - 1].1, out[j].at[0].1);
            let r = 1 - tip.d;
            let (x, y) = (get(a, r), get(b, r));
            let mut way = y - x;
            if self.period[r] > 0.0 {
                // The surface is on the left of a walk along `v` low towards
                // larger `u`, and along `u` low towards smaller `v`.
                let up = (tip.d == 1) != tip.high;
                let sign = if up == left { 1.0 } else { -1.0 };
                way = (way * sign).rem_euclid(self.period[r]);
                if way < 1e-9 * self.period[r] {
                    way += self.period[r];
                }
                way *= sign;
            }
            let n = (way.abs() / (0.1 * (self.domain[r].1 - self.domain[r].0))).ceil();
            let n = n.clamp(1.0, 20.0) as usize;
            out[i].round = (1..=n)
                .map(|k| {
                    let mut p = a;
                    set(&mut p, r, x + way * k as f64 / n as f64);
                    p
                })
                .collect();
            // What follows goes on from there.
            if j > 0 {
                let end = out[i].round[n - 1];
                let by = [0, 1].map(|d| get(end, d) - get(b, d));
                for t in &mut out[j..] {
                    for x in t.at.iter_mut() {
                        x.1 = Vec2::new(x.1.x + by[0], x.1.y + by[1]);
                    }
                }
            }
        }
        out
    }

    /// How often a loop runs round each direction.
    pub fn turns(&self, lap: &[Track]) -> [i32; 2] {
        let ends = |t: &Track| {
            let last = t.round.last().copied().unwrap_or(t.at[t.at.len() - 1].1);
            (t.at[0].1, last)
        };
        [0, 1].map(|d| {
            if self.period[d] == 0.0 || lap.is_empty() {
                return 0;
            }
            // Between edges only whole turns can be missing.
            let whole: f64 = lap
                .iter()
                .map(|t| get(ends(t).1, d) - get(ends(t).0, d))
                .sum();
            (whole / self.period[d]).round() as i32
        })
    }

    /// The parameter at which a stretch of an edge reaches the line where
    /// coordinate `d` is `x`. The two places must be on different sides.
    pub fn meet(&self, c: &Curve, a: (f64, Vec2), b: (f64, Vec2), d: usize, x: f64) -> (f64, Vec2) {
        let place = |t: f64| {
            let k = (t - a.0) / (b.0 - a.0);
            self.foot(c.eval(t), Some(a.1.lerp(b.1, k))).0
        };
        let f = |t: f64| self.step(d, get(place(t), d), x);
        let (fa, fb) = (self.step(d, get(a.1, d), x), self.step(d, get(b.1, d), x));
        let t = find_root(f, a.0, fa, b.0, fb);
        (t, place(t))
    }
}

/// Loops as closed lines, for finding out what is inside.
pub struct Outline {
    /// The points of each loop in units of length, and how far the last one is
    /// from the first after a round trip.
    laps: Vec<Vec<Vec2>>,
    /// Boxes around some pieces in a row, as the middle and half the size, with
    /// the number of the loop and the pieces.
    boxes: Vec<(Vec2, Vec2, usize, Range<usize>)>,
    left: bool,
}

impl Outline {
    pub fn new(sheet: &Sheet, laps: &[Vec<Track>], left: bool) -> Outline {
        let laps = laps.iter().map(|lap| {
            // Two edges meet in one vertex, however far their ends are apart. The step
            // from one end to the other points anywhere, and tells nothing about sides.
            let meet = |i: usize| {
                let before = &lap[(i + lap.len() - 1) % lap.len()];
                before.tips[1].is_none() && lap[i].tips[0].is_none()
            };
            let mut out: Vec<Vec2> = Vec::new();
            for (i, t) in lap.iter().enumerate() {
                for (k, &p) in t.at.iter().map(|x| &x.1).chain(&t.round).enumerate() {
                    let p = sheet.scaled(p);
                    match out.last_mut() {
                        Some(q) if k == 0 && meet(i) => *q = q.lerp(p, 0.5),
                        Some(q) if (p - *q).norm() <= TOL => {}
                        _ => out.push(p),
                    }
                }
            }
            if let [first, .., last] = &mut out[..]
                && meet(0)
            {
                let gap = |d: usize| {
                    let step = (get(*last, d) - get(*first, d)) / sheet.scale[d];
                    0.5 * sheet.scale[d] * sheet.step(d, step, 0.0)
                };
                let gap = Vec2::new(gap(0), gap(1));
                (*first, *last) = (*first + gap, *last - gap);
            }
            out
        });
        let laps: Vec<_> = laps.filter(|l| l.len() > 1).collect();
        let count: usize = laps.iter().map(Vec::len).sum();
        let size = (count as f64).sqrt() as usize + 1;
        let mut boxes = Vec::new();
        for (k, lap) in laps.iter().enumerate() {
            for from in (0..lap.len() - 1).step_by(size) {
                let to = (from + size).min(lap.len() - 1);
                let (mut lo, mut hi) = (lap[from], lap[from]);
                for p in &lap[from..=to] {
                    lo = Vec2::new(lo.x.min(p.x), lo.y.min(p.y));
                    hi = Vec2::new(hi.x.max(p.x), hi.y.max(p.y));
                }
                boxes.push((lo.lerp(hi, 0.5), (hi - lo) * 0.5, k, from..to));
            }
        }
        Outline { laps, boxes, left }
    }

    /// Whether a place is inside the face: whether it is on the inner side of
    /// the closest piece of the boundary.
    pub fn contains(&self, sheet: &Sheet, p: Vec2) -> bool {
        let p = sheet.scaled(p);
        let turn = [0, 1].map(|d| sheet.period[d] * sheet.scale[d]);
        let near = |q: Vec2, m: Vec2| {
            let go = |x: f64, y: f64, t: f64| if t > 0.0 { unwrap_near(x, y, t) } else { x };
            Vec2::new(go(q.x, m.x, turn[0]), go(q.y, m.y, turn[1]))
        };
        let mut best = (f64::INFINITY, self.left);
        // At least so far away is everything in a box.
        let away = |(c, half, ..): &(Vec2, Vec2, usize, Range<usize>)| {
            let to = near(p, *c) - *c;
            let far = |x: f64, half: f64| (x.abs() - half).max(0.0);
            Vec2::new(far(to.x, half.x), far(to.y, half.y)).norm()
        };
        let boxes: Vec<f64> = self.boxes.iter().map(away).collect();
        let first = (0..boxes.len()).min_by(|&i, &j| boxes[i].total_cmp(&boxes[j]));
        for k in first.into_iter().chain(0..boxes.len()) {
            if boxes[k] > best.0 {
                continue;
            }
            let (_, _, lap, pieces) = &self.boxes[k];
            let lap = &self.laps[*lap];
            let n = lap.len();
            for i in pieces.clone() {
                let (a, b) = (lap[i], lap[i + 1]);
                let (q, w) = (near(p, a.lerp(b, 0.5)), b - a);
                let k = ((q - a).dot(w) / w.dot(w)).clamp(0.0, 1.0);
                let to = q - a.lerp(b, k);
                let d = to.norm();
                if d >= best.0 {
                    continue;
                }
                let mut side = w.cross(q - a) > 0.0;
                // Next to a corner both of its sides count. The first point of a
                // loop is also its last.
                let other = if k >= 1.0 {
                    let (c, e) = if i + 2 < n {
                        (b, lap[i + 2])
                    } else {
                        (lap[0], lap[1])
                    };
                    Some((w, e - c))
                } else if k <= 0.0 {
                    let (c, e) = if i > 0 {
                        (lap[i - 1], a)
                    } else {
                        (lap[n - 2], lap[n - 1])
                    };
                    Some((e - c, w))
                } else {
                    None
                };
                if let Some((x, y)) = other {
                    let (l, m) = (x.cross(to) > 0.0, y.cross(to) > 0.0);
                    side = if x.cross(y) > 0.0 { l && m } else { l || m };
                }
                best = (d, side);
            }
        }
        best.1 == self.left
    }
}

/// Parameters along an edge that are close enough together to follow it, with
/// both ends.
pub fn params(c: &Curve, t0: f64, t1: f64, out: &mut Vec<f64>) {
    let even = |n: usize, a: f64, b: f64, out: &mut Vec<f64>| {
        out.extend((0..n).map(|i| a + (b - a) * i as f64 / n as f64));
    };
    match c {
        Curve::Line { .. } => even(4, t0, t1, out),
        Curve::Circle { .. } | Curve::Ellipse { .. } => even(
            ((t1 - t0) / 0.4).ceil().clamp(3.0, 32.0) as usize,
            t0,
            t1,
            out,
        ),
        Curve::Nurbs(s) => {
            let mut a = t0;
            // A piece of degree n that is zero in n + 1 places is zero everywhere, so
            // what a curve does between these places shows in them.
            let least = if s.breaks().len() > 8 { 2 } else { 3 };
            let n = s.degree().max(least);
            for b in s.breaks_in(t0, t1).chain([t1]) {
                even(n, a, b, out);
                a = b;
            }
        }
        Curve::Section(s) => even((2 * s.nodes.len()).max(8), t0, t1, out),
        _ => even(12, t0, t1, out),
    }
    out.push(t1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use heartwood::math::vec::vec3;

    /// A square whose edges run 0.01 too far at each corner, or end too early.
    #[test]
    fn edges_that_miss_each_other_meet_in_one_corner() {
        let points = [[0.0, 0.0], [0.0, 10.0], [10.0, 0.0], [10.0, 10.0]];
        let points = points.map(|[x, y]| vec3(x, y, 0.0)).to_vec();
        let knots = vec![0.0, 0.0, 10.0, 10.0];
        let s = NurbsSurface::new(1, 1, knots.clone(), knots, points, None).unwrap();
        let sheet = Sheet::new(&s, [false; 2]);
        let corners = [[1.0, 1.0], [9.0, 1.0], [9.0, 9.0], [1.0, 9.0]].map(|c| Vec2::new(c[0], c[1]));
        for (more, side) in [(0.01, 0.0), (-0.01, 0.0), (0.0, 0.01), (0.01, -0.01)] {
            let lap: Vec<Track> = (0..4)
                .map(|i| {
                    let (a, b) = (corners[i], corners[(i + 1) % 4]);
                    let along = (b - a) * (1.0 / 8.0);
                    let by = Vec2::new(-along.y, along.x) * side;
                    let ends = [a - along * more + by, b + along * more + by];
                    Track {
                        at: vec![(0.0, ends[0]), (1.0, ends[1])],
                        tips: [None; 2],
                        round: Vec::new(),
                        off: 0.0,
                    }
                })
                .collect();
            let outline = Outline::new(&sheet, &[lap], true);
            for i in 0..400 {
                let p = Vec2::new(0.25 + 0.5 * (i % 20) as f64, 0.25 + 0.5 * (i / 20) as f64);
                let inside = [p.x, p.y].iter().all(|x| (1.0..9.0).contains(x));
                assert_eq!(outline.contains(&sheet, p), inside, "{more} {side} {p:?}");
            }
        }
    }
}
