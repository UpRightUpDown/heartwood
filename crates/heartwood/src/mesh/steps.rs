//! Points along the edges.
//!
//! The curvature tells how many steps each part of a curve needs. The steps are
//! then spread so that each of them takes the same share. That needs fewer
//! points than halving steps until they fit, which makes them up to twice as
//! short as they have to be.

use crate::geom::Curve;
use crate::math::{Point, Vec3};

/// A smooth part of a curve, over which the number of steps per unit of the
/// parameter goes from one value to another.
#[derive(Clone, Copy)]
struct Part {
    t: [f64; 2],
    d: [f64; 2],
}

impl Part {
    fn steps(&self) -> f64 {
        0.5 * (self.d[0] + self.d[1]) * (self.t[1] - self.t[0])
    }
    /// Where a number of steps from the start of the part ends.
    fn place(&self, s: f64) -> f64 {
        let w = self.t[1] - self.t[0];
        let slope = (self.d[1] - self.d[0]) / w;
        let root = (self.d[0] * self.d[0] + 2.0 * slope * s).max(0.0).sqrt();
        self.t[0] + (2.0 * s / (self.d[0] + root).max(1e-300)).clamp(0.0, w)
    }
}

/// A point on a curve, with its parameter and the unit tangent.
#[derive(Clone, Copy)]
struct Stop {
    t: f64,
    p: Point,
    d: Vec3,
}

/// Memory for the sampling of edges.
#[derive(Default)]
pub struct Steps {
    parts: Vec<Part>,
    /// The parts at whose start the curve has a corner.
    corners: Vec<usize>,
    cuts: Vec<f64>,
}

/// Two directions this close count as one: more than the turn of a smooth curve
/// over a billionth of a piece, and less than anybody can see.
const SAME: f64 = 1e-6;

/// Steps get no shorter than this part of the chord height for the sake of the turn
/// alone. Nobody sees a bend that small at this height.
const SMALL: f64 = 0.01;

/// How far a straight step may be from the curve.
#[derive(Clone, Copy)]
pub struct Reach {
    pub chord: f64,
    pub angle: f64,
    /// Least number of steps per unit of the parameter.
    pub least: f64,
}

impl Reach {
    /// Steps per unit of the parameter where the curve has these derivatives.
    fn density(&self, d: Vec3, dd: Vec3) -> f64 {
        let speed2 = d.norm2();
        let bend = if speed2 > 0.0 {
            dd - d * (dd.dot(d) / speed2)
        } else {
            dd
        };
        let bend = bend.norm();
        // Where the curve stops for a moment it can turn at once, and no number of
        // steps makes that smooth.
        let by_turn = (bend / (speed2.sqrt() * self.angle).max(1e-300)).min(speed2.sqrt() / (SMALL * self.chord));
        // A little less than allowed, since the curvature changes on the way.
        let by_chord = (bend / (8.0 * 0.99 * self.chord)).sqrt();
        if by_turn.is_finite() {
            by_chord.max(by_turn).max(self.least)
        } else {
            by_chord.max(self.least)
        }
    }

    /// Whether a straight step is close enough to the curve, going by the
    /// tangents at both ends. Exact for circles.
    fn holds(&self, a: &Stop, b: &Stop) -> bool {
        let e = b.p - a.p;
        let len = e.norm();
        if len == 0.0 {
            return false;
        }
        let dir = e / len;
        let or = |d: Vec3| if d == Vec3::ZERO { dir } else { d };
        let (a, b) = (Stop { d: or(a.d), ..*a }, Stop { d: or(b.d), ..*b });
        let (x, y) = (a.d.dot(dir), b.d.dot(dir));
        let (s, t) = (a.d - dir * x, b.d - dir * y);
        let most = 0.25 * self.chord * (2.0 + x + y) / len;
        // The cubic with these tangents, at a quarter, half and three quarters.
        let off = |h: f64, k: f64| (s * h - t * k).norm2() <= most * most;
        x > 0.0
            && y > 0.0
            && a.d.dist(b.d) <= self.angle * 1.02
            && off(0.125, 0.125)
            && off(9.0 / 64.0, 3.0 / 64.0)
            && off(3.0 / 64.0, 9.0 / 64.0)
    }
}

impl Steps {
    /// Calls `out` with the points of a curve strictly between two parameters,
    /// in order, until it returns false. With `ring` the first point is included
    /// and there are at least three in all.
    ///
    /// `over` tells how far a straight step is from the surfaces beside the
    /// curve. A step follows the curve as far as its tangents can tell, and
    /// this adds what they cannot.
    pub fn walk(
        &mut self,
        curve: &Curve,
        [t0, t1]: [f64; 2],
        reach: Reach,
        ring: bool,
        over: impl Fn(Point, Point) -> f64,
        mut out: impl FnMut(Point) -> bool,
    ) {
        self.measure(curve, t0, t1, &reach);
        let stop = |t: f64| {
            let (p, d) = curve.d1(t);
            Stop {
                t,
                p,
                d: d.try_unit().unwrap_or(Vec3::ZERO),
            }
        };
        let mut last = stop(t0);
        if ring && !out(last.p) {
            return;
        }
        // From corner to corner.
        self.corners.push(self.parts.len());
        let mut from = 0;
        let runs = self.corners.len();
        for (r, &to) in self.corners.iter().enumerate() {
            let parts = &self.parts[std::mem::replace(&mut from, to)..to];
            let end = parts.last().map_or(t1, |p| p.t[1]);
            let total: f64 = parts.iter().map(Part::steps).sum();
            let least = if ring { 3usize.div_ceil(runs) } else { 1 };
            let n = ((total - 1e-9).ceil() as usize).max(least);
            let (mut i, mut done) = (0, 0.0);
            for k in 1..=n {
                let t = if k == n {
                    end
                } else {
                    let s = total * k as f64 / n as f64;
                    while i + 1 < parts.len() && done + parts[i].steps() < s {
                        done += parts[i].steps();
                        i += 1;
                    }
                    parts[i].place(s - done)
                };
                let mut now = stop(t);
                if k == n && r + 1 < runs {
                    // The tangent just before the corner.
                    now.d = stop(beside(end, last.t)).d;
                }
                let done = k == n && r + 1 == runs;
                if !(fill(&stop, &reach, &over, &last, &now, 0, &mut out) && (done || out(now.p))) {
                    return;
                }
                last = if k == n && !done {
                    // And just after it, where the curve may stand still at it.
                    let (at, after) = (stop(t), stop(beside(t, self.parts[to].t[1])));
                    if at.d.dist(after.d) > SAME { Stop { d: after.d, ..at } } else { at }
                } else {
                    now
                };
            }
        }
    }

    /// Notes how many steps each part of the curve needs, and where its corners
    /// are.
    fn measure(&mut self, curve: &Curve, t0: f64, t1: f64, reach: &Reach) {
        self.parts.clear();
        self.corners.clear();
        self.cuts.clear();
        let parts = &mut self.parts;
        match curve {
            Curve::Section(s) => {
                let len = s.domain().1;
                for turn in 0..if s.closed { 2 } else { 1 } {
                    let shift = turn as f64 * len;
                    for w in s.nodes.windows(2) {
                        let (a, b) = (&w[0], &w[1]);
                        let from = a.t + shift;
                        let t = [from.max(t0), (b.t + shift).min(t1)];
                        if t[0] >= t[1] {
                            continue;
                        }
                        // The cubic between the nodes.
                        let h = b.t - a.t;
                        let e = (b.p - a.p) / h;
                        let (c2, c3) = (e * 3.0 - a.d * 2.0 - b.d, a.d + b.d - e * 2.0);
                        let f = |t: f64| {
                            let x = (t - from) / h;
                            let d = a.d + (c2 * 2.0 + c3 * (3.0 * x)) * x;
                            reach.density(d, (c2 * 2.0 + c3 * (6.0 * x)) / h)
                        };
                        add(parts, &f, t, t.map(&f), 0);
                    }
                }
            }
            Curve::Nurbs(s) => {
                self.cuts.push(t0);
                self.cuts.extend(s.breaks_in(t0, t1));
                self.cuts.push(t1);
                let per = (s.degree() - 1).clamp(1, 4);
                let look = |t: f64| {
                    let (_, d, dd) = s.d2(t);
                    (d.try_unit(), reach.density(d, dd))
                };
                let f = |t: f64| look(t).1;
                let mut end: Option<Vec3> = None;
                for w in self.cuts.windows(2) {
                    let at = |k: usize| w[0] + (w[1] - w[0]) * k as f64 / per as f64;
                    let mut last = look(w[0]);
                    // Three equal control points make a corner as well. The curve
                    // stands still there, and has a direction only next to it.
                    let turns = |a: Vec3, b: Option<Vec3>| b.is_none_or(|b| a.dist(b) > SAME);
                    if let Some(a) = end
                        && turns(a, last.0)
                        && turns(a, look(beside(w[0], w[1])).0)
                    {
                        self.corners.push(parts.len());
                    }
                    for k in 0..per {
                        let to = if k + 1 == per {
                            beside(w[1], w[0])
                        } else {
                            at(k + 1)
                        };
                        let next = look(to);
                        add(parts, &f, [at(k), at(k + 1)], [last.1, next.1], 0);
                        last = next;
                    }
                    end = last.0;
                }
            }
            _ => {
                let n = match curve {
                    Curve::Line { .. } => 1,
                    _ => 4,
                };
                let f = |t: f64| reach.density(curve.d1(t).1, curve.d2(t));
                for k in 0..n {
                    let at = |k: usize| t0 + (t1 - t0) * k as f64 / n as f64;
                    let t = [at(k), at(k + 1)];
                    add(parts, &f, t, t.map(&f), 0);
                }
            }
        }
    }
}

/// Adds a part of a curve, in halves where the density `f` is not close to
/// linear.
fn add(parts: &mut Vec<Part>, f: &impl Fn(f64) -> f64, t: [f64; 2], d: [f64; 2], depth: u32) {
    let (m, w) = (0.5 * (t[0] + t[1]), t[1] - t[0]);
    let (now, even) = (f(m), 0.5 * (d[0] + d[1]));
    if depth >= 8 || (now - even).abs() * w <= 0.004 * (now * w).max(0.5) {
        parts.push(Part {
            t: [t[0], m],
            d: [d[0], now],
        });
        parts.push(Part {
            t: [m, t[1]],
            d: [now, d[1]],
        });
    } else {
        add(parts, f, [t[0], m], [d[0], now], depth + 1);
        add(parts, f, [m, t[1]], [now, d[1]], depth + 1);
    }
}

/// A parameter next to `t`, on the side of `from`.
fn beside(t: f64, from: f64) -> f64 {
    t - (t - from) * 1e-9
}

/// Halves a step until it follows the curve. Returns what `out` did last.
fn fill(
    stop: &impl Fn(f64) -> Stop,
    reach: &Reach,
    over: &impl Fn(Point, Point) -> f64,
    a: &Stop,
    b: &Stop,
    depth: u32,
    out: &mut impl FnMut(Point) -> bool,
) -> bool {
    if depth >= 12 || (depth > 0 && a.p == b.p) {
        return true;
    }
    let holds = reach.holds(a, b);
    let gap = if holds { over(a.p, b.p) } else { f64::INFINITY };
    if gap <= reach.chord {
        return true;
    }
    let m = stop(0.5 * (a.t + b.t));
    // A curve may itself be off the surface, as far as the tolerance of its body
    // allows, and shorter steps do not change that.
    let off = |s: &Stop| over(s.p, s.p);
    if holds && gap - off(a).max(off(b)).max(off(&m)) <= reach.chord {
        return true;
    }
    fill(stop, reach, over, a, &m, depth + 1, out)
        && out(m.p)
        && fill(stop, reach, over, &m, b, depth + 1, out)
}
