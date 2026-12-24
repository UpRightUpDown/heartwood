//! Distances, normals and parameters of the surfaces with formulas.

use crate::big::*;
use crate::maths::p3;
use crate::search::*;
use crate::shape::*;
use heartwood::geom::Surface;
use heartwood::math::vec::vec2;
use heartwood::math::{Aabb, Vec3};
use std::f64::consts::{PI, TAU};

const EPS: f64 = f64::EPSILON;

/// A surface and a point in a hard place: on it, on its axis, at its tip or its
/// poles, or a tiny way from there.
fn draw(r: &mut Rng, kind: usize) -> Vec<f64> {
    loop {
        let mut g = draw_frame(r, 7.0);
        g.extend(draw_sizes(r, kind, -6.0, 7.0));
        let Some(s) = surface(kind, &g) else { continue };
        let f = s.frame();
        let size = match kind {
            0 => 100.0,
            2 => g[9].max(1.0),
            4 => g[9] + g[10],
            _ => g[9],
        };
        let on = s.eval(vec2(
            if kind == 0 { r.any(-3.0, 5.0) } else { r.range(0.0, TAU) },
            match kind {
                3 => r.range(-PI / 2.0, PI / 2.0),
                4 => r.range(-PI, PI),
                _ => r.any(-3.0, 5.0),
            },
        ));
        let axis = f.o + f.z * r.any(-6.0, 6.0);
        let base = match r.upto(6) {
            0 => axis,
            1 => s.singular_points().first().copied().unwrap_or(f.o),
            2 => f.o + f.x * size,
            _ => on,
        };
        let e = if r.upto(4) == 0 { 0.0 } else { size * r.size(-16.0, 1.0) };
        let p = base + Vec3::new(r.range(-e, e), r.range(-e, e), r.range(-e, e));
        if p.abs().max_elem() > 1e7 || !p.is_finite() {
            continue;
        }
        g.extend([p.x, p.y, p.z]);
        return g;
    }
}

/// The size of the numbers that go into a distance.
fn size(s: &Surface, p: Vec3) -> f64 {
    let own = match s {
        Surface::Plane(_) => 0.0,
        Surface::Cylinder { r, .. } | Surface::Cone { r, .. } | Surface::Sphere { r, .. } => *r,
        Surface::Torus { major, minor, .. } => major + minor,
        Surface::Nurbs(_) => unreachable!(),
    };
    p.norm() + s.frame().o.norm() + own
}

fn setup(kind: usize, g: &[f64]) -> Option<(Surface, Vec3)> {
    let (s, p) = (surface(kind, g)?, p3(&g[11..]));
    (p.abs().max_elem() <= limits().2).then_some((s, p))
}

pub fn run() {
    for kind in 0..5 {
        let name = NAMES[kind];
        let hard = |r: &mut Rng| draw(r, kind);
        climb(&format!("near, distance: {name}"), hard, |g| {
            let (s, p) = setup(kind, g)?;
            let abs = Exact::new(&s).dist(&v(p)).off(s.near(p).0);
            let score = abs / (EPS * size(&s, p));
            Some(Got { score, abs, bad: abs > 1e-7, ..Got::default() })
        });
        climb(&format!("near, normal: {name}"), hard, |g| {
            let (s, p) = setup(kind, g)?;
            let e = Exact::new(&s);
            let want = e.normal(&v(p))?;
            let n = s.near(p).1;
            let abs = want.off(n);
            // The normal turns by the rounding over the distance from where
            // there is none.
            let (rho, h, _) = e.flat(&v(p));
            let lever = match kind {
                0 => 1e300,
                3 => (rho.sq() + h.sq()).sqrt().f(),
                4 => rho.clone().min(((rho - &e.major).sq() + h.sq()).sqrt()).f(),
                _ => rho.f(),
            };
            let long = (n.norm() - 1.0).abs();
            let score = abs / (EPS * (1.0 + size(&s, p) / lever));
            // Where rounding leaves no normal any one will do, but a unit one.
            Some(Got {
                score,
                abs: if lever > 1e-7 { abs } else { 0.0 },
                rel: long,
                bad: long > 1e-14 || score > 64.0,
                note: format!("lever {lever:.1e}, length off by {long:.1e}"),
                ..Got::default()
            })
        });
        climb(&format!("closest: {name}"), hard, |g| {
            let (s, p) = setup(kind, g)?;
            let c = s.closest(p);
            // It has to be on the surface and at the distance of the surface.
            let e = Exact::new(&s);
            // Points that are nearest to a tip or to the pinch of a ring that
            // crosses its axis are measured apart.
            let (rho, h, _) = e.flat(&v(p));
            let up = &h + &e.r * &e.cos / &e.sin.clone().max(q(1e-30));
            if kind == 2 && (&rho * &e.sin + up * &e.cos).sign() <= 0 || kind == 4 && e.major < e.r
            {
                return None;
            }
            let off = e.dist(&v(c)).abs().f();
            let d = (v(c).dist(&v(p)) - e.dist(&v(p)).abs()).abs().f();
            let abs = off.max(d);
            Some(Got {
                score: abs / (EPS * size(&s, p)),
                abs,
                bad: abs > 1e-7,
                note: format!("off {off:.1e}"),
                ..Got::default()
            })
        });
        climb(&format!("invert, then eval: {name}"), hard, |g| {
            let (s, p) = setup(kind, g)?;
            let e = Exact::new(&s);
            // Only for points on the surface, where the way back is the point.
            let d = e.dist(&v(p)).abs().f();
            if d > 1e-8 {
                return None;
            }
            let uv = s.invert(p);
            let back = s.eval(uv);
            let abs = (v(back).dist(&v(p)).f() - d).max(0.0);
            // The curve of rounding in the angle, at the radius.
            Some(Got {
                score: abs / (EPS * size(&s, p)),
                abs,
                bad: abs > 1e-7,
                note: format!("uv {uv:?}, {d:.1e} off the surface"),
                ..Got::default()
            })
        });
        climb(
            &format!("eval: {name}"),
            |r| {
                let mut g = draw(r, kind);
                g.extend([r.any(-6.0, 4.0), r.any(-6.0, 4.0)]);
                g
            },
            |g| {
                let (s, _) = setup(kind, g)?;
                let uv = vec2(g[14], g[15]);
                if uv.norm() > 1e7 {
                    return None;
                }
                let e = Exact::new(&s);
                let want = e.eval(&q(uv.x), &q(uv.y));
                let p = s.eval(uv);
                if p.abs().max_elem() > 1e7 {
                    return None;
                }
                let abs = want.off(p);
                let d = s.d2(uv);
                // First derivatives against a tiny step of the exact surface.
                let h = 1e-25;
                let slope = |a: f64, b: f64| {
                    let (x, y) = (
                        e.eval(&(q(uv.x) + a), &(q(uv.y) + b)),
                        e.eval(&(q(uv.x) - a), &(q(uv.y) - b)),
                    );
                    x.minus(&y).times(&(q(0.5) / h))
                };
                let long = |a: Vec3| EPS * (a.norm() + 1e-300);
                let slopes = (slope(h, 0.0).off(d.du) / long(d.du))
                    .max(slope(0.0, h).off(d.dv) / long(d.dv));
                let same = d.p == p;
                let bend = |a: f64, b: f64| {
                    let (x, y) = (
                        e.eval(&(q(uv.x) + a), &(q(uv.y) + b)),
                        e.eval(&(q(uv.x) - a), &(q(uv.y) - b)),
                    );
                    x.plus(&y).minus(&want.times(&q(2.0))).times(&(q(1.0) / h / h))
                };
                let duv = {
                    let c = |a: f64, b: f64| e.eval(&(q(uv.x) + a), &(q(uv.y) + b));
                    c(h, h)
                        .minus(&c(h, -h))
                        .minus(&c(-h, h))
                        .plus(&c(-h, -h))
                        .times(&(q(0.25) / h / h))
                };
                let own = size(&s, Vec3::ZERO) - s.frame().o.norm() + uv.y.abs() + 1.0;
                let second =
                    bend(h, 0.0).off(d.duu).max(bend(0.0, h).off(d.dvv)).max(duv.off(d.duv))
                        / (EPS * own);
                Some(Got {
                    score: abs / (EPS * (size(&s, p) + own + uv.norm())),
                    abs,
                    rel: slopes * EPS,
                    bad: abs > 1e-7 || second > 64.0 || !same && abs > 1e-7,
                    note: format!("first derivatives {slopes:.1} eps, second {second:.1} eps"),
                    ..Got::default()
                })
            },
        );
        climb(
            &format!("normal_curvature and max_curvature: {name}"),
            |r| {
                let mut g = draw(r, kind);
                g.push(r.range(0.0, TAU));
                g
            },
            |g| {
                let (s, p) = setup(kind, g)?;
                let e = Exact::new(&s);
                let (rho, _, _) = e.flat(&v(p));
                // On the surface, away from tips.
                if e.dist(&v(p)).abs().f() > 1e-7 || rho.f() < 1e-3 {
                    return None;
                }
                let n = s.normal(p);
                let a = n.any_perp();
                let t = a * g[14].cos() + n.cross(a) * g[14].sin();
                // Principal curvatures by formula: along the profile and around.
                let en = e.normal(&v(p))?;
                let around = e.z.cross(&en).norm();
                let (k1, k2) = match kind {
                    0 => (q(0.0), q(0.0)),
                    1 => (q(0.0), q(-1.0) / &e.r),
                    2 => (q(0.0), -(&e.cos / &rho)),
                    3 => (q(-1.0) / &e.r, q(-1.0) / &e.r),
                    _ => (q(-1.0) / &e.r, -((&rho - &e.major) / &e.r / &rho)),
                };
                if around.f() < 1e-9 && kind != 0 {
                    return None;
                }
                let side = if kind == 0 { e.x.clone() } else { e.z.cross(&en).unit() };
                let c = v(t).unit().dot(&side).sq();
                let want = &k2 * &c + &k1 * (q(1.0) - &c);
                let got = s.normal_curvature(p, t);
                let most = k1.abs().max(k2.abs()).f();
                let abs = want.off(got);
                let max = s.max_curvature(p);
                let loose = if most > 0.0 { max / most } else { 0.0 };
                // The point is up to 1e-7 off, and so is the radius there.
                let slack = 1.0 + 1e-6 / rho.f().min(1.0) * 1.0;
                let bad = max * slack < most * (1.0 - 1e-9)
                    || abs > 1e-9 * (most + 1.0 / rho.f()) * (1.0 + size(&s, p) * 1e-3);
                Some(Got {
                    score: abs / (EPS * (most + 1e-300)),
                    abs,
                    rel: abs / (most + 1e-300),
                    bad,
                    loose,
                    note: format!("{got:e}, largest {max:e} for {most:e}"),
                })
            },
        );
    }
    // Beyond the tip of a cone the nearest point is the tip.
    climb(
        "near beyond the tip of a cone",
        |r| {
            let mut g = draw(r, 2);
            let s = surface(2, &g).unwrap();
            let (a, f) = (s.apex().unwrap(), s.frame());
            let k = r.size(-6.0, 2.0);
            let p = a - f.z * k + f.x * (k * r.unit());
            g.splice(11.., [p.x, p.y, p.z]);
            g
        },
        |g| {
            let (s, p) = setup(2, g)?;
            let e = Exact::new(&s);
            let tip = e.o.minus(&e.z.times(&(&e.r * &e.cos / &e.sin)));
            let w = v(p).minus(&tip);
            let h = w.dot(&e.z);
            let rho = w.minus(&e.z.times(&h)).norm();
            // Nearest to the tip when it is behind the plane square to the ruling.
            if (&rho * &e.sin + &h * &e.cos).sign() > 0 {
                return None;
            }
            let true_ = w.norm();
            let got = s.near(p).0.abs();
            let short = (true_.clone() - got).f();
            Some(Got {
                score: short / true_.f(),
                abs: short,
                rel: short / true_.f(),
                bad: short > 1e-7,
                note: format!("{got:e} for {:e}", true_.f()),
                ..Got::default()
            })
        },
    );
    // The same where the tube of a ring crosses the axis.
    climb(
        "near, a ring that crosses its axis",
        |r| loop {
            let mut g = draw(r, 4);
            if g[9] < g[10] {
                return g;
            }
            g.swap(9, 10);
        },
        |g| {
            let (s, p) = setup(4, g)?;
            let e = Exact::new(&s);
            if !(e.major < e.r) {
                return None;
            }
            // In the half plane of the point the ring is an arc from pinch to pinch.
            let (rho, h, _) = e.flat(&v(p));
            let pinch = (e.r.sq() - e.major.sq()).sqrt();
            let x = &rho - &e.major;
            let long = (x.sq() + h.sq()).sqrt();
            if long.sign() == 0 {
                return None;
            }
            let foot = &e.major + &x * &e.r / &long;
            let want = if foot.sign() >= 0 {
                (&long - &e.r).abs()
            } else {
                (rho.sq() + (h.abs() - pinch).sq()).sqrt()
            };
            let got = s.near(p).0.abs();
            let short = (&want - got).f();
            Some(Got {
                score: short / want.f().max(1e-9),
                abs: short,
                rel: short / want.f().max(1e-9),
                bad: short > 1e-7,
                note: format!("{got:e} for {:e}", want.f()),
                ..Got::default()
            })
        },
    );
    // A ring seen from its axis, where rounding decides which way is outwards.
    climb(
        "near a ring from its axis",
        |r| loop {
            let mut g = draw(r, 4);
            if g[0].abs() > 1e3 {
                continue;
            }
            let s = surface(4, &g).unwrap();
            let p = s.frame().o + s.frame().z * r.any(-6.0, 5.0);
            g.splice(11.., [p.x, p.y, p.z]);
            return g;
        },
        |g| {
            let (s, p) = setup(4, g)?;
            let e = Exact::new(&s);
            let abs = e.dist(&v(p)).off(s.near(p).0);
            let n = s.near(p).1;
            Some(Got {
                score: abs / (EPS * size(&s, p)),
                abs,
                bad: abs > 1e-7,
                note: format!("{:.1e} from the axis, normal {:.17}", e.flat(&v(p)).0.f(), n.norm()),
                ..Got::default()
            })
        },
    );
    climb(
        "apex",
        |r| draw(r, 2),
        |g| {
            let (s, _) = setup(2, g)?;
            let e = Exact::new(&s);
            let tip = e.o.minus(&e.z.times(&(&e.r * &e.cos / &e.sin)));
            if tip.f().abs().max_elem() > 1e7 {
                return None;
            }
            let a = s.apex().unwrap();
            let abs = tip.off(a);
            // What it is good for: the point has to be on the cone and its axis.
            let off = e.dist(&v(a)).abs().f();
            Some(Got {
                score: abs / (EPS * size(&s, a)),
                abs,
                bad: abs > 1e-7,
                note: format!("{off:.1e} off the cone"),
                ..Got::default()
            })
        },
    );
    coincides();
    boxes();
}

/// Two surfaces that nearly agree. The answer is judged by the largest distance
/// between them inside the region.
fn coincides() {
    for kind in 0..5 {
        climb(
            &format!("coincides: {}", NAMES[kind]),
            |r| {
                let mut g = draw_frame(r, 4.0);
                g.extend(draw_sizes(r, kind, -2.0, 4.0));
                // The change of the second surface, the middle of the region on the
                // first and its size.
                let e = r.size(-9.0, -6.0);
                let l = r.size(-1.0, 3.0);
                for i in 0..11 {
                    let k = if (3..9).contains(&i) { e / l } else { e };
                    g.push(if r.upto(3) == 0 { 0.0 } else { k * r.range(-1.0, 1.0) });
                }
                g.extend([r.range(-3.0, 3.0), r.range(-3.0, 3.0), l]);
                g
            },
            |g| {
                let s = surface(kind, g)?;
                let h: Vec<f64> = (0..11).map(|i| g[i] + g[11 + i]).collect();
                let t = surface(kind, &h)?;
                let (l, tol) = (g[24], 1e-7);
                if !(1e-2..1e4).contains(&l) || g[22].abs() > 4.0 || g[23].abs() > 4.0 {
                    return None;
                }
                let c = s.eval(vec2(g[22], g[23]));
                if c.abs().max_elem() > 1e6 {
                    return None;
                }
                let region = Aabb { min: c - Vec3::splat(l), max: c + Vec3::splat(l) };
                let same = s.coincides(&t, &region, tol);
                // Points of the first in the region, and how far the second is.
                let e = Exact::new(&t);
                let reach = |rho: f64| (l / rho.max(1e-9)).min(PI);
                let mut most = 0.0f64;
                let mut some = 0;
                for i in 0..=8 {
                    for j in 0..=8 {
                        let (x, y) = (i as f64 / 4.0 - 1.0, j as f64 / 4.0 - 1.0);
                        let uv = match kind {
                            0 => vec2(g[22] + 1.7 * l * x, g[23] + 1.7 * l * y),
                            1 => vec2(g[22] + reach(g[9]) * x, g[23] + 1.7 * l * y),
                            2 => vec2(g[22] + PI * x, g[23] + 1.7 * l * y),
                            3 => vec2(
                                g[22] + PI * x,
                                (g[23] + reach(g[9]) * y).clamp(-PI / 2.0, PI / 2.0),
                            ),
                            _ => vec2(g[22] + reach(g[9]) * x, g[23] + reach(g[10]) * y),
                        };
                        let p = s.eval(uv);
                        let rad = match &s {
                            Surface::Cone { r, sin, .. } => r + uv.y * sin >= 0.0,
                            Surface::Torus { major, minor, .. } => {
                                major + minor * uv.y.cos() >= 0.0
                            }
                            _ => true,
                        };
                        if region.contains(p) && rad {
                            some += 1;
                            most = most.max(e.dist(&v(p)).abs().f());
                        }
                    }
                }
                if some < 3 {
                    return None;
                }
                // Same only if within the tolerance everywhere. A no although the
                // two are far closer than that is a loss of speed or of a merge.
                Some(match same {
                    Some(_) => Got {
                        score: most / tol,
                        abs: most,
                        bad: most > tol * 1.001 + 1e-13 * c.norm(),
                        note: "yes".into(),
                        ..Got::default()
                    },
                    None => Got {
                        score: 0.0,
                        abs: 0.0,
                        loose: tol / most.max(1e-13),
                        note: "no".into(),
                        ..Got::default()
                    },
                })
            },
        );
    }
}

/// The box of a whole ball or ring from its extreme points.
fn boxes() {
    for kind in [3, 4] {
        climb(
            &format!("extreme_points: {}", NAMES[kind]),
            |r| draw(r, kind),
            |g| {
                let (s, _) = setup(kind, g)?;
                let e = Exact::new(&s);
                let mut b = Aabb::EMPTY;
                s.extreme_points(|p| b.add(p));
                // Half the height of the box along each axis, by formula.
                let mut short = f64::NEG_INFINITY;
                for i in 0..3 {
                    let a = e.z.at(i);
                    let half = if kind == 3 {
                        e.r.clone()
                    } else {
                        if e.major < e.r {
                            return None;
                        }
                        &e.major * (q(1.0) - a.sq()).sqrt() + &e.r
                    };
                    short = short
                        .max((e.o.at(i) + &half - b.max[i]).f())
                        .max((q(b.min[i]) - (e.o.at(i) - &half)).f());
                }
                Some(Got {
                    score: short / (EPS * size(&s, Vec3::ZERO)),
                    abs: short,
                    bad: short > 1e-7,
                    ..Got::default()
                })
            },
        );
    }
}
