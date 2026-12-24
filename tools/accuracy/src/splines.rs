//! Splines: points, derivatives, boxes, cones of normals, closest points, and
//! operations that keep the shape.

use crate::big::*;
use crate::search::*;
use heartwood::geom::Free;
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::intersect::free::side::Side;
use heartwood::math::vec::{Vec2, vec3};
use heartwood::math::{Aabb, Vec3};

const EPS: f64 = f64::EPSILON;

/// One direction of a spline: degree, number of points and knots.
#[derive(Clone)]
pub struct Line {
    p: usize,
    n: usize,
    knots: Vec<f64>,
}

/// Room for the numbers of one direction: degree, points beyond the least, and
/// the steps between knots.
const AXIS: usize = 9;

fn draw_axis(r: &mut Rng, most: usize) -> Vec<f64> {
    let mut g = vec![(1 + r.upto(most)) as f64, r.upto(5) as f64];
    let k = r.size(-2.0, 3.0);
    for _ in 2..AXIS {
        // Repeated knots, and spans of very different lengths.
        g.push(match r.upto(5) {
            0 => 0.0,
            1 => k * r.size(-6.0, 0.0),
            _ => k,
        });
    }
    g
}

fn axis(g: &[f64], most: usize) -> Option<Line> {
    let (p, more) = (g[0].round(), g[1].round());
    if !(p >= 1.0 && p <= most as f64 && (0.0..=5.0).contains(&more))
        || g[2..].iter().any(|x| *x < 0.0 || *x > 1e6)
    {
        return None;
    }
    let (p, more) = (p as usize, more as usize);
    let mut knots = vec![0.0; p + 1];
    let mut t = 0.0;
    for k in 0..=more {
        t += g[2 + k];
        if k < more {
            knots.push(t)
        }
    }
    // Knots closer together than this are taken as one, on purpose.
    if !(t > 1e-3)
        || g[2..=2 + more].iter().any(|x| *x != 0.0 && *x < if parts() { 1e-3 } else { 1e-7 } * t)
    {
        return None;
    }
    knots.extend(vec![t; p + 1]);
    Some(Line { p, n: p + 1 + more, knots })
}

impl Line {
    fn span(&self, t: &Q) -> usize {
        let mut k = self.p;
        for i in self.p..self.n {
            if self.knots[i] < self.knots[i + 1] && *t >= q(self.knots[i]) {
                k = i
            }
        }
        k
    }
    /// The B-splines that are not zero on a span, by the recurrence of Cox and de
    /// Boor. Outside of the span the polynomials go on.
    fn basis(&self, k: usize, t: &Q) -> Vec<Q> {
        let u = &self.knots;
        let mut b = vec![q(1.0)];
        for d in 1..=self.p {
            let mut next = vec![q(0.0); d + 1];
            for (j, x) in b.iter().enumerate() {
                let i = k + 1 + j - d;
                let w = (t - u[i]) / (q(u[i + d]) - u[i]);
                next[j + 1] = &next[j + 1] + x * &w;
                next[j] = &next[j] + x * (q(1.0) - w);
            }
            b = next;
        }
        b
    }
}

type H = (V, Q);

fn mixed(b: &[Q], pts: &[H]) -> H {
    b.iter().zip(pts).fold((V(q(0.0), q(0.0), q(0.0)), q(0.0)), |s, (b, h)| {
        (s.0.plus(&h.0.times(b)), s.1 + &h.1 * b)
    })
}
fn down(h: &H) -> V {
    h.0.times(&(q(1.0) / &h.1))
}
fn hom(p: &[Vec3], w: &[f64]) -> Vec<H> {
    p.iter().zip(w).map(|(p, w)| (v(*p).times(&q(*w)), q(*w))).collect()
}

fn draw_net(r: &mut Rng, n: usize) -> Vec<f64> {
    let far = if r.upto(3) == 0 { r.size(0.0, 6.0) } else { 0.0 };
    let (o, k) = ([0; 3].map(|_| far * r.range(-1.0, 1.0)), r.size(-1.0, 3.0));
    let even = r.upto(3) == 0;
    let mut g = vec![];
    for _ in 0..n {
        g.extend(o.map(|o| o + k * r.range(-1.0, 1.0)));
        g.push(if even {
            1.0
        } else {
            if parts() { r.size(-1.0, 1.0) } else { r.size(-3.0, 3.0) }
        });
    }
    g
}

fn net(g: &[f64]) -> Option<(Vec<Vec3>, Vec<f64>)> {
    let p: Vec<Vec3> = g.chunks_exact(4).map(|c| vec3(c[0], c[1], c[2])).collect();
    let w: Vec<f64> = g.chunks_exact(4).map(|c| c[3]).collect();
    (p.iter().all(|p| p.abs().max_elem() <= limits().2)
        && w.iter()
            .all(|w| if parts() { (0.1..=10.0).contains(w) } else { (1e-3..=1e3).contains(w) }))
    .then_some((p, w))
}

pub struct Curve {
    l: Line,
    pts: Vec<H>,
    pub c: NurbsCurve,
    size: f64,
}

const NC: usize = 15;

pub fn curve(g: &[f64]) -> Option<Curve> {
    let l = axis(&g[..AXIS], 9)?;
    let (p, w) = net(&g[AXIS..AXIS + 4 * l.n])?;
    let c = NurbsCurve::new(l.p, l.knots.clone(), p.clone(), Some(w.clone())).ok()?;
    let size = p.iter().fold(0.0f64, |s, p| s.max(p.abs().max_elem()));
    Some(Curve { pts: hom(&p, &w), l, c, size })
}

impl Curve {
    fn at(&self, k: usize, t: &Q) -> V {
        down(&mixed(&self.l.basis(k, t), &self.pts[k - self.l.p..=k]))
    }
    fn end(&self) -> f64 {
        self.l.knots[self.l.n]
    }
}

/// A parameter from a number between 0 and 1. Knots and ends come up often.
fn param(l: &Line, x: f64) -> Option<f64> {
    let end = l.knots[l.n];
    if (2.0..3.0).contains(&x) {
        return Some(l.knots[(((x - 2.0) * l.knots.len() as f64) as usize).min(l.knots.len() - 1)]);
    }
    if (3.0..4.0).contains(&x) {
        return Some(
            l.knots[(((x - 3.0) * l.knots.len() as f64) as usize).min(l.knots.len() - 1)]
                .next_down()
                .max(0.0),
        );
    }
    (0.0..=1.0).contains(&x).then_some((x * end).min(end))
}
fn draw_param(r: &mut Rng) -> f64 {
    match r.upto(4) {
        0 => 2.0 + r.unit(),
        1 => 3.0 + r.unit(),
        _ => r.unit(),
    }
}

pub struct Sheet {
    u: Line,
    v: Line,
    pts: Vec<H>,
    pub s: NurbsSurface,
    size: f64,
}

/// Two directions and a net of at most 6 by 6 points.
pub fn draw_sheet(r: &mut Rng, most: usize) -> Vec<f64> {
    let mut g = draw_axis(r, most);
    g.extend(draw_axis(r, most));
    g[1] = r.upto(3) as f64;
    g[AXIS + 1] = r.upto(3) as f64;
    let n = (g[0] + g[1] + 1.0) as usize;
    let m = (g[AXIS] + g[AXIS + 1] + 1.0) as usize;
    let mut pts = draw_net(r, 81);
    // Mostly a sheet that does not fold: a grid, moved a little.
    if r.upto(4) != 0 {
        let least = [-12.0, -4.0][r.upto(2)];
        let (k, a) = (r.size(-1.0, 3.0), r.size(least, -0.3));
        let o = [pts[0], pts[1], pts[2]];
        for j in 0..m {
            for i in 0..n {
                let c = &mut pts[4 * (i + j * n)..][..4];
                let x = [i as f64, j as f64, 0.0];
                for l in 0..3 {
                    c[l] = o[l] + k * (x[l] + a * r.range(-1.0, 1.0));
                }
                if r.upto(2) == 0 {
                    c[3] = 1.0 + r.range(-0.2, 0.2)
                }
            }
        }
    }
    g.extend(pts);
    g
}

pub fn sheet(g: &[f64], most: usize) -> Option<Sheet> {
    let (u, vv) = (axis(&g[..AXIS], most)?, axis(&g[AXIS..2 * AXIS], most)?);
    if u.n * vv.n > 81 {
        return None;
    }
    let (p, w) = net(&g[2 * AXIS..2 * AXIS + 4 * u.n * vv.n])?;
    let s =
        NurbsSurface::new(u.p, vv.p, u.knots.clone(), vv.knots.clone(), p.clone(), Some(w.clone()))
            .ok()?;
    let size = p.iter().fold(0.0f64, |s, p| s.max(p.abs().max_elem()));
    Some(Sheet { pts: hom(&p, &w), u, v: vv, s, size })
}

impl Sheet {
    fn at(&self, i: usize, j: usize, x: &Q, y: &Q) -> V {
        let (bu, bv) = (self.u.basis(i, x), self.v.basis(j, y));
        let rows: Vec<H> = (0..=self.v.p)
            .map(|b| {
                let row = (j - self.v.p + b) * self.u.n + i - self.u.p;
                mixed(&bu, &self.pts[row..=row + self.u.p])
            })
            .collect();
        down(&mixed(&bv, &rows))
    }
}

const NS: usize = 2 * AXIS + 4 * 81;

pub fn run() {
    let draw = |r: &mut Rng| {
        let mut g = draw_axis(r, 9);
        g.extend(draw_net(r, NC));
        g.push(draw_param(r));
        g
    };
    let last = AXIS + 4 * NC;
    climb("NurbsCurve::eval", draw, |g| {
        let c = curve(g)?;
        let t = param(&c.l, g[last])?;
        let k = c.l.span(&q(t));
        let abs = c.at(k, &q(t)).off(c.c.eval(t));
        Some(Got {
            score: abs / (EPS * c.size),
            abs,
            bad: abs > 1e-7,
            note: format!("degree {}", c.l.p),
            ..Got::default()
        })
    });
    climb("NurbsCurve::d2", draw, |g| {
        let c = curve(g)?;
        let t = param(&c.l, g[last])?;
        let k = c.l.span(&q(t));
        let h = q(1e-22);
        let (a, m, b) = (c.at(k, &(q(t) - &h)), c.at(k, &q(t)), c.at(k, &(q(t) + &h)));
        let d1 = b.minus(&a).times(&(q(0.5) / &h));
        let d2 = b.plus(&a).minus(&m.times(&q(2.0))).times(&(q(1.0) / h.sq()));
        let (_, e1, e2) = c.c.d2(t);
        let same = c.c.d1(t).1 == e1;
        // What the derivatives are made of: steps of the net over a span.
        let span = c.l.knots[k + 1] - c.l.knots[k];
        let (o1, o2) = (d1.off(e1), d2.off(e2));
        let p = c.l.p as f64;
        // As a move of the point over the whole span.
        let (abs, bend) = (o1 * span, o2 * span * span);
        Some(Got {
            score: abs.max(bend / p) / (EPS * c.size * p),
            abs,
            rel: bend,
            bad: !same || abs > 1e-7,
            note: format!(
                "degree {}, first off by {:.1e} of {:.1e}, second by {:.1e} of {:.1e}",
                c.l.p,
                o1,
                d1.norm().f(),
                o2,
                d2.norm().f()
            ),
            ..Got::default()
        })
    });
    climb(
        "NurbsCurve::bbox",
        |r| {
            let mut g = draw(r);
            g.push(draw_param(r));
            g.push(r.unit());
            g
        },
        |g| {
            let c = curve(g)?;
            let (a, b) = (param(&c.l, g[last])?, param(&c.l, g[last + 1])?);
            let (a, b) = (a.min(b), a.max(b));
            if !(0.0..=1.0).contains(&g[last + 2]) || c.c.is_closed() {
                return None;
            }
            let bb = c.c.bbox(a, b);
            let t = (q(a) + (q(b) - a) * g[last + 2]).f().clamp(a, b);
            let mut out = f64::NEG_INFINITY;
            let mut tight = Aabb::EMPTY;
            for t in [t, a, b] {
                let p = c.at(c.l.span(&q(t)), &q(t));
                out = out.max(p.outside(&bb));
            }
            for i in 0..=30 {
                tight.add(c.c.eval(a + (b - a) * i as f64 / 30.0))
            }
            // Never larger than the rounding of the largest coordinate.
            Some(Got {
                score: out / (EPS * c.size),
                abs: out,
                bad: out > 1e-9,
                loose: if b > a { bb.diagonal() / tight.diagonal().max(1e-300) } else { 0.0 },
                ..Got::default()
            })
        },
    );
    climb("curves with knots put in, raised, cut, turned round", draw, |g| {
        let c = curve(g)?;
        let t = param(&c.l, g[last])?;
        let e = c.end();
        let want = c.at(c.l.span(&q(t)), &q(t));
        let mut worst = (0.0f64, "");
        let mut see = |name: &'static str, p: Vec3| {
            let d = want.off(p);
            if d > worst.0 {
                worst = (d, name)
            }
        };
        if let Ok(x) = c.c.insert_knot(e * 0.37, 2) {
            see("insert", x.eval(t))
        }
        if c.l.p < 9
            && let Ok(x) = c.c.elevate_degree(2)
        {
            see("elevate", x.eval(t))
        }
        if t < e * 0.61
            && let Ok(x) = c.c.trimmed(0.0, e * 0.61)
        {
            see("trim", x.eval(t))
        }
        if t > e * 0.61
            && let Ok(x) = c.c.trimmed(e * 0.61, e)
        {
            see("trim start", x.eval(t))
        }
        see("reverse", c.c.reversed().reversed().eval(t));
        let slope = c.c.d1(t).1.norm();
        // A knot and the parameter are rounded, which moves the point along.
        let fair = EPS * (c.size + slope * e);
        Some(Got {
            score: worst.0 / fair,
            abs: worst.0,
            bad: worst.0 > 1e-7,
            note: format!("{}, degree {}", worst.1, c.l.p),
            ..Got::default()
        })
    });
    climb(
        "NurbsCurve::project",
        |r| {
            let mut g = draw(r);
            let far = r.size(-6.0, 1.0);
            let Some(c) = curve(&g) else {
                g.extend([0.0; 3]);
                return g;
            };
            let p = c.c.eval(r.unit() * c.end());
            let k = far * c.c.bbox(0.0, c.end()).diagonal();
            g.extend([
                p.x + k * r.range(-1.0, 1.0),
                p.y + k * r.range(-1.0, 1.0),
                p.z + k * r.range(-1.0, 1.0),
            ]);
            g
        },
        |g| {
            let c = curve(g)?;
            let p = vec3(g[last + 1], g[last + 2], g[last + 3]);
            if !(p.abs().max_elem() <= 1e7) {
                return None;
            }
            let e = c.end();
            let got = c.c.eval(c.c.project(p, None, (0.0, e))).dist(p);
            // Many starts, each narrowed down.
            let mut best = f64::INFINITY;
            for s in c.c.breaks().windows(2) {
                let f = |x: f64| c.c.eval(s[0] + (s[1] - s[0]) * x.clamp(0.0, 1.0)).dist2(p);
                let n = 48;
                let y: Vec<f64> = (0..=n).map(|i| f(i as f64 / n as f64)).collect();
                for i in 0..=n {
                    if i > 0 && y[i - 1] < y[i] || i < n && y[i + 1] < y[i] {
                        continue;
                    }
                    let (mut a, mut b) = (
                        (i as f64 - 1.0).max(0.0) / n as f64,
                        (i as f64 + 1.0).min(n as f64) / n as f64,
                    );
                    for _ in 0..45 {
                        let (x, z) = (a + (b - a) * 0.382, a + (b - a) * 0.618);
                        if f(x) < f(z) { b = z } else { a = x }
                    }
                    best = best.min(f(0.5 * (a + b)).min(y[i]).sqrt());
                }
            }
            let abs = got - best;
            Some(Got {
                score: abs / (EPS * (c.size + p.norm())),
                abs,
                bad: abs > 1e-9 + 1e-13 * c.size,
                note: format!("{got:e} for {best:e}, degree {}", c.l.p),
                ..Got::default()
            })
        },
    );

    let two = |r: &mut Rng| {
        let mut g = draw_sheet(r, 5);
        g.extend([draw_param(r), draw_param(r)]);
        g
    };
    climb("NurbsSurface::d2", two, |g| {
        let s = sheet(g, 5)?;
        let (x, y) = (param(&s.u, g[NS])?, param(&s.v, g[NS + 1])?);
        let (i, j) = (s.u.span(&q(x)), s.v.span(&q(y)));
        let h = 1e-18;
        let at = |a: f64, b: f64| s.at(i, j, &(q(x) + a * h), &(q(y) + b * h));
        let m = at(0.0, 0.0);
        let k = q(1.0) / h;
        let du = at(1.0, 0.0).minus(&at(-1.0, 0.0)).times(&(&k * 0.5));
        let dv = at(0.0, 1.0).minus(&at(0.0, -1.0)).times(&(&k * 0.5));
        let k2 = k.sq();
        let duu = at(1.0, 0.0).plus(&at(-1.0, 0.0)).minus(&m.times(&q(2.0))).times(&k2);
        let dvv = at(0.0, 1.0).plus(&at(0.0, -1.0)).minus(&m.times(&q(2.0))).times(&k2);
        let duv = at(1.0, 1.0)
            .minus(&at(1.0, -1.0))
            .minus(&at(-1.0, 1.0))
            .plus(&at(-1.0, -1.0))
            .times(&(&k2 * 0.25));
        let d = s.s.d2(x, y);
        let (hu, hv) = (s.u.knots[i + 1] - s.u.knots[i], s.v.knots[j + 1] - s.v.knots[j]);
        let abs = m.off(d.p);
        let one = (du.off(d.du) * hu).max(dv.off(d.dv) * hv);
        let two =
            (duu.off(d.duu) * hu * hu).max(dvv.off(d.dvv) * hv * hv).max(duv.off(d.duv) * hu * hv);
        let mut grid = [Vec3::ZERO];
        s.s.eval_grid(&[x], &[y], &mut grid);
        let same = grid[0] == d.p && s.s.eval(x, y) == d.p;
        let unit = EPS * s.size;
        Some(Got {
            score: abs / unit + one / unit * 0.01 + two / unit * 1e-4,
            abs,
            rel: one,
            bad: !same || abs > 1e-7,
            note: format!(
                "point {:.1}, first {:.1}, second {:.1} units of rounding",
                abs / unit,
                one / unit,
                two / unit
            ),
            ..Got::default()
        })
    });
    climb(
        "NurbsSurface::bbox",
        |r| {
            let mut g = two(r);
            g.extend([draw_param(r), draw_param(r), r.unit(), r.unit()]);
            g
        },
        |g| {
            let s = sheet(g, 5)?;
            if s.s.closed_u() || s.s.closed_v() {
                return None;
            }
            let (a, b) = (param(&s.u, g[NS])?, param(&s.u, g[NS + 2])?);
            let (c, d) = (param(&s.v, g[NS + 1])?, param(&s.v, g[NS + 3])?);
            let (a, b, c, d) = (a.min(b), a.max(b), c.min(d), c.max(d));
            if !(b > a && d > c)
                || !(0.0..=1.0).contains(&g[NS + 4])
                || !(0.0..=1.0).contains(&g[NS + 5])
            {
                return None;
            }
            let bb = s.s.bbox((a, b), (c, d));
            let mut out = f64::NEG_INFINITY;
            for (x, y) in [(g[NS + 4], g[NS + 5]), (0.0, g[NS + 5]), (1.0, 1.0), (g[NS + 4], 0.0)] {
                let (x, y) = ((a + (b - a) * x).clamp(a, b), (c + (d - c) * y).clamp(c, d));
                out = out.max(s.at(s.u.span(&q(x)), s.v.span(&q(y)), &q(x), &q(y)).outside(&bb));
            }
            Some(Got { score: out / (EPS * s.size), abs: out, bad: out > 1e-9, ..Got::default() })
        },
    );
    let spot = |r: &mut Rng| {
        let mut g = draw_sheet(r, 5);
        g.extend([r.unit(), r.unit(), r.unit(), r.unit(), r.unit()]);
        g
    };
    climb("BezierPatch::normal_cone", spot, |g| {
        let s = sheet(g, 5)?;
        if g[NS..NS + 3].iter().any(|x| !(0.0..=1.0).contains(x)) {
            return None;
        }
        let n = s.s.patches().len();
        let p = s.s.patches().nth(((g[NS] * n as f64) as usize).min(n - 1))?;
        let cone = p.normal_cone();
        let known = cone.half_angle < 3.0;
        // Exact normals at a few places and the one that is searched.
        let (iu, iv) = (s.u.span(&q(p.u.0)), s.v.span(&q(p.v.0)));
        let mut worst = (f64::NEG_INFINITY, 0.0f64);
        for (x, y) in [(g[NS + 1], g[NS + 2]), (0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let (a, b) = (q(p.u.0) + (q(p.u.1) - p.u.0) * x, q(p.v.0) + (q(p.v.1) - p.v.0) * y);
            let h = 1e-25;
            let at = |c: f64, d: f64| {
                s.at(iu, iv, &(&a + c * h * (p.u.1 - p.u.0)), &(&b + d * h * (p.v.1 - p.v.0)))
            };
            let (du, dv) = (at(1.0, 0.0).minus(&at(-1.0, 0.0)), at(0.0, 1.0).minus(&at(0.0, -1.0)));
            let n = du.cross(&dv);
            if (n.norm() / (du.norm() * dv.norm() + 1e-300)).f() < 1e-6 {
                continue;
            }
            let a = v(cone.axis);
            let angle = n.cross(&a).norm().atan2(&n.dot(&a)).f();
            worst = (worst.0.max(angle - cone.half_angle), worst.1.max(angle));
        }
        if worst.0 == f64::NEG_INFINITY {
            return None;
        }
        if !known {
            return Some(Got {
                score: -4.0,
                loose: 1e6,
                note: "nothing known".into(),
                ..Got::default()
            });
        }
        Some(Got {
            score: worst.0,
            abs: worst.0,
            bad: worst.0 > 0.0,
            loose: cone.half_angle / worst.1.max(1e-12),
            note: format!("half angle {:e}, a normal at {:e}", cone.half_angle, worst.1),
            ..Got::default()
        })
    });
    climb("Free: cells of the tree", spot, |g| {
        let s = sheet(g, 5)?;
        if g[NS..NS + 5].iter().any(|x| !(0.0..=1.0).contains(x)) {
            return None;
        }
        let f = Free::new(&s.s).ok()?;
        // Down the tree on a path of its own.
        let mut c = f.cells();
        let mut way = (g[NS] * 1048576.0) as u32;
        while way & 1 == 0
            && let Some(two) = f.halves(c)
        {
            way >>= 1;
            c = &two[(way & 1) as usize];
            way >>= 1;
        }
        let (mut out, mut lean) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (x, y) in
            [(g[NS + 1], g[NS + 2]), (g[NS + 3], g[NS + 4]), (0.0, 1.0), (1.0, 0.0), (0.5, 0.5)]
        {
            let uv = Vec2::new(
                (c.u.0 + (c.u.1 - c.u.0) * x).min(c.u.1),
                (c.v.0 + (c.v.1 - c.v.0) * y).min(c.v.1),
            );
            let (p, du, dv) = f.surface().d1(uv.x, uv.y);
            let b = &c.bbox;
            out = out.max((b.min - p).max(p - b.max).max_elem());
            let h = p.dot(c.axis);
            out = out.max((c.slab.0 - h).max(h - c.slab.1));
            let n = du.cross(dv);
            if n.norm() > 1e-6 * du.norm() * dv.norm() && x > 0.0 && x < 1.0 && y > 0.0 && y < 1.0 {
                lean = lean.max(n.angle(c.axis) - c.spread);
            }
        }
        let unit = EPS * s.size;
        Some(Got {
            score: (out / unit).max(lean * 1e10),
            abs: out,
            rel: lean,
            bad: out > 1e-9 + 64.0 * unit || lean > 1e-9,
            note: format!("point out by {out:.1e}, normal by {lean:.1e}, spread {:.2e}", c.spread),
            ..Got::default()
        })
    });
    climb(
        "Side::cell",
        |r| {
            let mut g = draw_sheet(r, 5);
            let h = [r.size(-3.0, -0.31), r.size(-3.0, -0.31)];
            g.extend([
                r.range(h[0], 1.0 - h[0]),
                r.range(h[1], 1.0 - h[1]),
                h[0],
                h[1],
                r.range(-1.0, 1.0),
                r.range(-1.0, 1.0),
            ]);
            g
        },
        |g| {
            let s = sheet(g, 5)?;
            let (m, h, x) = ([g[NS], g[NS + 1]], [g[NS + 2], g[NS + 3]], [g[NS + 4], g[NS + 5]]);
            for k in 0..2 {
                if !(h[k] > 1e-4 && m[k] - h[k] >= 0.0 && m[k] + h[k] <= 1.0 && x[k].abs() <= 1.0) {
                    return None;
                }
            }
            let origin = s.s.bounds().center();
            let mut side = Side::new(&s.s, origin, (s.s.domain(), 0.0), 1e-9, 1e-13);
            let id = side.patch(0, 0);
            let c = side.cell(id, m, h);
            if c.n == Vec3::ZERO {
                return None;
            }
            let mut worst = (0.0f64, "");
            let noise = 64.0 * EPS * (s.size + s.s.bounds().diagonal());
            for (a, b) in [(x[0], x[1]), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let (p, du, dv) = side.d1(id, m[0] + h[0] * a, m[1] + h[1] * b);
                let r = p - (c.p + c.d[0] * a + c.d[1] * b);
                let mut see = |have: f64, bound: f64, name: &'static str| {
                    let k = have / (bound + noise);
                    if k > worst.0 {
                        worst = (k, name)
                    }
                };
                see(r.norm(), c.off, "off");
                see(r.dot(c.n).abs(), c.off_n, "off along the normal");
                for d in [Vec3::X, Vec3::Y, Vec3::Z] {
                    see(r.dot(d).abs(), c.off_along(d), "off along an axis");
                }
                let n = du.cross(dv);
                if c.tilt.is_finite() && n.norm() > 1e-9 * du.norm() * dv.norm() {
                    let n = n.unit();
                    see(n.cross(c.n).norm(), c.tilt * n.dot(c.n) + 1e-12, "tilt");
                }
                if c.bent.is_some() {
                    see((du * h[0] - c.d[0]).norm(), c.turn[0], "turn in u");
                    see((dv * h[1] - c.d[1]).norm(), c.turn[1], "turn in v");
                }
            }
            Some(Got {
                score: worst.0,
                abs: worst.0,
                bad: worst.0 > 1.0,
                loose: 1.0 / worst.0.max(1e-9),
                note: worst.1.into(),
                ..Got::default()
            })
        },
    );
    climb(
        "NurbsSurface::project",
        |r| {
            let mut g = draw_sheet(r, 4);
            let far = r.size(-6.0, 0.5);
            let Some(s) = sheet(&g, 4) else {
                g.extend([0.0; 3]);
                return g;
            };
            let ((_, u), (_, v)) = s.s.domain();
            let p = s.s.eval(r.unit() * u, r.unit() * v);
            let k = far * s.s.bounds().diagonal();
            g.extend([
                p.x + k * r.range(-1.0, 1.0),
                p.y + k * r.range(-1.0, 1.0),
                p.z + k * r.range(-1.0, 1.0),
            ]);
            g
        },
        |g| {
            let s = sheet(g, 4)?;
            let p = vec3(g[NS], g[NS + 1], g[NS + 2]);
            if !(p.abs().max_elem() <= 1e7) {
                return None;
            }
            let uv = s.s.project(p, None);
            let got = s.s.eval(uv.x, uv.y).dist(p);
            let mut best = (f64::INFINITY, Vec2::new(0.0, 0.0));
            for a in s.s.breaks().0.windows(2) {
                for b in s.s.breaks().1.windows(2) {
                    for k in 0..=14 * 14 {
                        let (x, y) = ((k % 15) as f64 / 14.0, (k / 15) as f64 / 13.0);
                        let at =
                            Vec2::new(a[0] + (a[1] - a[0]) * x, b[0] + (b[1] - b[0]) * y.min(1.0));
                        let d = s.s.eval(at.x, at.y).dist(p);
                        if d < best.0 {
                            best = (d, at)
                        }
                    }
                }
            }
            // Downhill from the best place by shrinking steps along both parameters.
            let ((_, u), (_, w)) = s.s.domain();
            let (mut hu, mut hv) = (u * 0.05, w * 0.05);
            for _ in 0..120 {
                let mut moved = false;
                for (a, b) in [
                    (1.0, 0.0),
                    (-1.0, 0.0),
                    (0.0, 1.0),
                    (0.0, -1.0),
                    (1.0, 1.0),
                    (-1.0, -1.0),
                    (1.0, -1.0),
                    (-1.0, 1.0),
                ] {
                    let at = Vec2::new(
                        (best.1.x + a * hu).clamp(0.0, u),
                        (best.1.y + b * hv).clamp(0.0, w),
                    );
                    let d = s.s.eval(at.x, at.y).dist(p);
                    if d < best.0 {
                        best = (d, at);
                        moved = true
                    }
                }
                if !moved {
                    hu *= 0.5;
                    hv *= 0.5
                }
            }
            let abs = got - best.0;
            Some(Got {
                score: abs / (EPS * (s.size + p.norm())),
                abs,
                bad: abs > 1e-9 + 1e-13 * s.size,
                note: format!("{got:e} for {:e}", best.0),
                ..Got::default()
            })
        },
    );
    climb("Free::bbox_of and the standard form", spot, |g| {
        let s = sheet(g, 5)?;
        if g[NS..NS + 4].iter().any(|x| !(0.0..=1.0).contains(x)) {
            return None;
        }
        let f = Free::new(&s.s).ok()?;
        let ((u0, u1), (v0, v1)) = f.border();
        let b = f.bbox_of((u0, u1), (v0, v1));
        let uv = Vec2::new(u0 + (u1 - u0) * g[NS], v0 + (v1 - v0) * g[NS + 1]);
        let p = f.eval(uv);
        let out = (b.min - p).max(p - b.max).max_elem();
        // The same place of the surface as it came, when nothing was turned.
        let same = !s.s.closed_u() && !s.s.closed_v() && f.poles().is_empty();
        let (x, y) = (g[NS] * s.u.knots[s.u.n], g[NS + 1] * s.v.knots[s.v.n]);
        let moved =
            if same { s.at(s.u.span(&q(x)), s.v.span(&q(y)), &q(x), &q(y)).off(p) } else { 0.0 };
        let (du, dv) = (f.surface().d1(uv.x, uv.y).1.norm(), f.surface().d1(uv.x, uv.y).2.norm());
        let fair = EPS * (s.size + du * (u1 - u0) + dv * (v1 - v0));
        Some(Got {
            score: (moved / fair).max(out / fair),
            abs: moved.max(out),
            bad: out > 1e-9 || moved > 64.0 * fair,
            note: format!("moved {moved:.1e}, out by {out:.1e}"),
            ..Got::default()
        })
    });
}
