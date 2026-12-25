//! Curves with formulas against surfaces with formulas, and boxes, closest points
//! and turning points of these curves.

use crate::big::*;
use crate::search::*;
use crate::shape::*;
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::curve_surface;
use heartwood::intersect::surfaces::line_quadric;
use heartwood::math::poly::{Zero, Zeros};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Vec3};
use std::f64::consts::{PI, TAU};

const EPS: f64 = f64::EPSILON;
pub const CURVES: [&str; 5] = ["line", "circle", "ellipse", "parabola", "hyperbola"];

/// Numbers of a curve: a frame, two sizes and two parameters, 13 in all.
pub fn curve(kind: usize, g: &[f64]) -> Option<(Curve, f64, f64)> {
    let f = frame(g)?;
    let (a, b, t0, t1) = (g[9], g[10], g[11], g[12]);
    let (lo, hi, reach) = limits();
    let fine = |x: f64| (lo..=hi).contains(&x);
    if !(t1 > t0) || !fine(a) || !fine(b) {
        return None;
    }
    let c = match kind {
        0 => Curve::Line { o: f.o, d: f.z },
        1 => Curve::Circle { f, r: a },
        2 => Curve::Ellipse { f, a: a.max(b), b: a.min(b) },
        3 => Curve::Parabola { f, focal: a },
        _ => Curve::Hyperbola { f, a, b },
    };
    match kind {
        1 | 2 if !(t0.abs() < 10.0 && t1 - t0 <= TAU) => return None,
        4 if t0.abs().max(t1.abs()) > 30.0 => return None,
        _ => {}
    }
    // No piece that is shorter than the tolerance, and none too far away.
    let (p, m, e) = (c.eval(t0), c.eval(0.5 * (t0 + t1)), c.eval(t1));
    let far = p.abs().max_elem().max(e.abs().max_elem()).max(m.abs().max_elem());
    (far <= reach && p.dist(m).max(p.dist(e)) > 1e-6).then_some((c, t0, t1))
}

/// A curve through a place `p`, with the direction `d` there.
fn draw_through(r: &mut Rng, kind: usize, p: Vec3, d: Vec3, size: f64) -> Vec<f64> {
    let (a, b) = (size * r.size(-2.0, 1.0), size * r.size(-2.0, 1.0));
    let mut g;
    let at;
    if kind == 0 {
        at = if r.upto(4) == 0 { 0.0 } else { size * r.range(-3.0, 3.0) };
        let o = p - d * at;
        g = vec![o.x, o.y, o.z, d.x, d.y, d.z, 0.3, 0.2, 0.7, a, b];
    } else {
        // Any plane through the direction, then the frame moved so that the
        // curve passes through the place.
        let w = d.cross(vec3(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0))).unit();
        let hint = vec3(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
        let mut f = Frame::from_zx(Vec3::ZERO, w, hint);
        let t = r.range(-1.5, 1.5);
        let make = |f: Frame| match kind {
            1 => Curve::Circle { f, r: a },
            2 => Curve::Ellipse { f, a: a.max(b), b: a.min(b) },
            3 => Curve::Parabola { f, focal: a },
            _ => Curve::Hyperbola { f, a, b },
        };
        // Turn it until the direction is right.
        for _ in 0..3 {
            let e = make(f).d1(t).1.unit();
            let turn = heartwood::math::atan2(e.cross(d).dot(f.z), e.dot(d));
            let x = f.x * turn.cos() + f.z.cross(f.x) * turn.sin();
            f = Frame::from_zx(Vec3::ZERO, f.z, x);
        }
        let o = p - make(f).eval(t);
        g = vec![o.x, o.y, o.z, f.z.x, f.z.y, f.z.z, f.x.x, f.x.y, f.x.z, a, b];
        at = t;
    }
    let long = if kind == 0 || kind == 3 { size * r.size(-3.0, 1.0) } else { r.size(-3.0, 0.0) };
    // The place may be at an end or anywhere inside.
    let k = [0.0, 1.0, r.unit(), r.unit()][r.upto(4)];
    let (t0, t1) = if (kind == 1 || kind == 2) && r.upto(3) == 0 {
        (at - PI, at + PI)
    } else {
        (at - k * long, at + (1.0 - k) * long)
    };
    g.extend([t0, t1]);
    g
}

/// A surface, and a curve that touches it or nearly so, passes through its tip or
/// its axis, or crosses it anywhere.
pub fn draw_pair(r: &mut Rng, surf: usize, crv: usize, lo: f64, hi: f64) -> Vec<f64> {
    loop {
        let mut g = draw_frame(r, hi.min(4.0));
        g.extend(draw_sizes(r, surf, lo, hi));
        let Some(s) = surface(surf, &g) else { continue };
        let size = match surf {
            0 => 10.0,
            2 => g[9].max(1.0),
            4 => g[9] + g[10],
            _ => g[9],
        };
        let uv = vec2(
            r.range(0.0, TAU),
            match surf {
                3 | 4 => r.range(-1.5, 1.5) * if surf == 4 && r.upto(2) == 0 { 2.0 } else { 1.0 },
                _ => size * r.range(-1.0, 1.0),
            },
        );
        let mut p = s.eval(uv);
        if r.upto(8) == 0 {
            p = s.singular_points().first().copied().unwrap_or(s.frame().o);
        }
        let n = s.normal(p);
        let t = n.any_perp();
        let k = if r.upto(4) == 0 { [0.0, PI / 2.0][r.upto(2)] } else { r.range(0.0, PI) };
        // Along the surface, up to a little tilt.
        let tilt = match r.upto(4) {
            0 => 0.0,
            1 => r.size(-12.0, 0.0),
            2 => r.size(-4.0, 0.0),
            _ => 1.0,
        };
        let d = (t * k.cos() + n.cross(t) * k.sin() + n * (tilt * r.sign())).unit();
        let off = if r.upto(3) == 0 { 0.0 } else { size * r.size(-14.0, -1.0) };
        let start = p + n * (off * r.sign());
        let mut c = draw_through(r, crv, start, d, size);
        // The surface's own axis as the direction of a line, now and then.
        if crv == 0 && r.upto(6) == 0 {
            let z = s.frame().z;
            c.splice(3..6, [z.x, z.y, z.z]);
        }
        g.extend(c);
        return g;
    }
}

/// Judges places where a curve meets a surface.
pub fn judge_zeros(e: &Exact, c: &Curve, t0: f64, t1: f64, got: &Zeros, tol: f64) -> Option<Got> {
    let ev = events(e, c, t0, t1);
    // Places at which the exact distance is asked for.
    let mut at: Vec<Q> = vec![q(t0)];
    for w in ev.windows(2) {
        if !w[0].1 {
            at.push(w[0].0.clone())
        }
        at.push((&w[0].0 + &w[1].0) * 0.5);
    }
    at.push(q(t1));
    let vals: Vec<(Q, f64)> = at
        .into_iter()
        .map(|t| {
            let d = e.dist(&curve_at(c, &t)).f();
            (t, d)
        })
        .collect();
    let most = vals.iter().fold(0.0f64, |m, x| m.max(x.1.abs()));
    let zs: &[Zero] = match got {
        Zeros::Everywhere => {
            return Some(Got {
                score: most / tol,
                abs: most,
                bad: most > tol * (1.0 + 1e-6) + 1e-8,
                note: "everywhere".into(),
                ..Got::default()
            });
        }
        Zeros::At(z) => z,
    };
    // Rounding of a distance at this size.
    let size = c.eval(t0).norm() + c.eval(t1).norm() + e.o.norm().f() + e.r.f() + e.major.f();
    let fair = tol * 1.001 + 16.0 * EPS * size;
    let mut worst = 0.0f64;
    let mut note = String::new();
    let mut stops: Vec<(f64, i8, i8)> = vec![(f64::NEG_INFINITY, 0, 0)];
    stops.extend(zs.iter().map(|z| (z.t, z.before, z.after)));
    stops.push((f64::INFINITY, 0, 0));
    for w in stops.windows(2) {
        let mine =
            vals.iter().filter(|x| x.0 > q(w[0].0.max(-1e300)) && x.0 < q(w[1].0.min(1e300)));
        let (mut hi, mut lo) = (0.0f64, 0.0f64);
        mine.for_each(|x| (hi, lo) = (hi.max(x.1), lo.max(-x.1)));
        let lost = hi.min(lo);
        if lost > worst {
            worst = lost;
            note = format!("both sides by {lost:.2e} between {:e} and {:e}", w[0].0, w[1].0);
        }
        // The signs that were given have to be those of the stretch.
        for s in [w[0].2, w[1].1] {
            let other = if s > 0 {
                lo
            } else if s < 0 {
                hi
            } else {
                0.0
            };
            if other > worst && hi.max(lo) == other {
                worst = other;
                note = format!("wrong side by {other:.2e} between {:e} and {:e}", w[0].0, w[1].0);
            }
        }
        // Two signs in a row have to agree.
        if w[0].2 * w[1].1 < 0 {
            worst = worst.max(1e3 * tol);
            note = "signs of neighbours disagree".into();
        }
    }
    let mut off = 0.0f64;
    for z in zs {
        let d = e.dist(&curve_at(c, &q(z.t))).abs().f();
        off = off.max(d);
        if !(t0..=t1).contains(&z.t) {
            off = f64::MAX
        }
    }
    let bad = worst > fair || off > fair;
    let crossed = zs
        .iter()
        .filter(|z| z.crosses())
        .map(|z| e.dist(&curve_at(c, &q(z.t))).abs().f())
        .fold(0.0, f64::max);
    Some(Got {
        score: (worst / fair).max(off / fair) + crossed / fair,
        abs: worst.max(off),
        rel: crossed,
        bad,
        note: format!(
            "{note}; found {:?}, off the surface {off:.1e}, crossings {crossed:.1e}",
            zs.iter().map(|z| (z.t, z.before, z.after)).collect::<Vec<_>>()
        ),
        ..Got::default()
    })
}

pub fn pair(surf: usize, crv: usize, g: &[f64]) -> Option<(Surface, Curve, f64, f64)> {
    let s = surface(surf, g)?;
    let (c, t0, t1) = curve(crv, &g[11..])?;
    Some((s, c, t0, t1))
}

pub fn run() {
    let tol = 1e-7;
    for crv in 0..5 {
        for surf in 0..5 {
            climb(
                &format!("curve_surface: {} against {}", CURVES[crv], NAMES[surf]),
                |r| {
                    let (lo, hi) = [(-1.0, 3.0), (-6.0, 7.0)][r.upto(2)];
                    draw_pair(r, surf, crv, lo, hi)
                },
                |g| {
                    let (s, c, t0, t1) = pair(surf, crv, g)?;
                    let got = curve_surface(&c, t0, t1, &s, tol);
                    judge_zeros(&Exact::new(&s), &c, t0, t1, &got, tol)
                },
            );
        }
    }
}

pub fn quadrics() {
    for surf in 0..4 {
        climb(
            &format!("line_quadric: {}", NAMES[surf]),
            |r| draw_pair(r, surf, 0, -6.0, 7.0),
            |g| {
                let (s, c, _, _) = pair(surf, 0, g)?;
                let Curve::Line { o, d } = c else { unreachable!() };
                let e = Exact::new(&s);
                if surf == 0 && d.dot(s.frame().z).abs() < 1e-9 {
                    return None;
                }
                let got = line_quadric(o, d, &s);
                // All exact places, in a range that holds everything within reach.
                let far = 2e7;
                let ch = &charts(&c, -far, far)[0];
                let (p, _) = equation(&e, ch);
                let want: Vec<Q> = roots(&p, &q(-far), &q(far))
                    .into_iter()
                    .filter(|t| {
                        surf != 2 || {
                            let (_, h, _) = e.flat(&curve_at(&c, t));
                            (&h + &e.r * &e.cos / &e.sin).sign() >= 0
                        }
                    })
                    .collect();
                let size = o.norm() + s.frame().o.norm() + e.r.f();
                let mut off = 0.0f64;
                for &t in &got {
                    if t.abs() > far || curve_at(&c, &q(t)).f().abs().max_elem() > limits().2 {
                        continue;
                    }
                    off = off.max(e.dist(&curve_at(&c, &q(t))).abs().f());
                }
                // How deep a pair of places is that was not found.
                let mut lost = 0.0f64;
                if got.len() < want.len() {
                    for w in want.windows(2) {
                        lost = lost.max(e.dist(&curve_at(&c, &((&w[0] + &w[1]) * 0.5))).abs().f());
                    }
                    if want.len() == 1
                    // Where the line only touches there is nothing to lose.
                    && [-1e-6, 1e-6].map(|k| e.dist(&curve_at(&c, &(&want[0] + q(k * size)))).sign()).iter().product::<i32>() < 0
                    && curve_at(&c, &want[0]).f().abs().max_elem() < limits().2
                    {
                        lost = 1.0
                    }
                }
                let abs = off.max(lost);
                let fair = 1e-7f64;
                Some(Got {
                    score: abs / (EPS * size),
                    abs,
                    bad: abs > fair,
                    note: format!(
                        "off {off:.1e}, lost {lost:.1e}, found {got:?}, true {:?}",
                        want.iter().map(|x| x.f()).collect::<Vec<_>>()
                    ),
                    ..Got::default()
                })
            },
        );
    }
}

pub fn curves() {
    for kind in 0..5 {
        let hard = |r: &mut Rng| loop {
            let k = r.size(-6.0, 7.0);
            let p = vec3(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0))
                * (k * r.size(-2.0, 2.0));
            let d = r.dir();
            let d = vec3(d[0], d[1], d[2]).unit();
            let g = draw_through(r, kind, p, d, k);
            if curve(kind, &g).is_some() {
                return g;
            }
        };
        let name = CURVES[kind];
        climb(
            &format!("Curve::eval and d1: {name}"),
            |r| {
                let mut g = hard(r);
                g.push(r.unit());
                g
            },
            |g| {
                let (c, t0, t1) = curve(kind, g)?;
                if !(0.0..=1.0).contains(&g[13]) {
                    return None;
                }
                let t = t0 + (t1 - t0) * g[13];
                let (p, d) = c.d1(t);
                let abs = curve_at(&c, &q(t)).off(p).max(curve_at(&c, &q(t)).off(c.eval(t)));
                let h = 1e-25;
                let x = curve_at(&c, &(q(t) + h))
                    .minus(&curve_at(&c, &(q(t) - h)))
                    .times(&(q(0.5) / h));
                let slope = x.off(d) / (EPS * d.norm());
                let o = match &c {
                    Curve::Line { o, .. } => o.norm() + t.abs(),
                    Curve::Circle { f, .. }
                    | Curve::Ellipse { f, .. }
                    | Curve::Parabola { f, .. }
                    | Curve::Hyperbola { f, .. } => f.o.norm(),
                    _ => 0.0,
                };
                let size = EPS * (p.norm() + 2.0 * o);
                Some(Got {
                    score: abs / size,
                    abs,
                    rel: slope * EPS,
                    bad: abs > 1e-7,
                    note: format!("derivative {slope:.1} eps"),
                    ..Got::default()
                })
            },
        );
        climb(&format!("Curve::bbox: {name}"), hard, |g| {
            let (c, t0, t1) = curve(kind, g)?;
            let b = c.bbox(t0, t1);
            // The exact extremes along each axis, as crossings with a plane.
            let mut out = f64::NEG_INFINITY;
            for i in 0..3 {
                let z = [Vec3::X, Vec3::Y, Vec3::Z][i];
                let e = Exact::new(&Surface::plane(Vec3::ZERO, z));
                for (t, _) in events(&e, &c, t0, t1) {
                    let x = curve_at(&c, &t);
                    out = out.max((q(b.min[i]) - x.at(i)).f().max((x.at(i) - b.max[i]).f()));
                }
            }
            let size = EPS * b.max_abs();
            Some(Got {
                score: out / size,
                abs: out,
                bad: out > 1e-9 + 16.0 * size,
                ..Got::default()
            })
        });
        if kind > 0 {
            climb(
                &format!("Curve::project: {name}"),
                |r| {
                    let mut g = hard(r);
                    let (c, t0, t1) = curve(kind, &g).unwrap();
                    let size = g[9].max(g[10]);
                    let e = size * r.size(-15.0, 2.0);
                    let base = [c.eval(r.range(t0, t1)), vec3(g[0], g[1], g[2])][r.upto(2)];
                    let p = base + vec3(r.range(-e, e), r.range(-e, e), r.range(-e, e));
                    g.extend([p.x, p.y, p.z]);
                    g
                },
                |g| {
                    let (c, _, _) = curve(kind, g)?;
                    let p = vec3(g[13], g[14], g[15]);
                    if !(p.abs().max_elem() < limits().2) {
                        return None;
                    }
                    // The squared distance along the curve as a quotient.
                    let (lo, hi) = match kind {
                        1 | 2 => (0.0, TAU),
                        3 => {
                            let k = 2.0 * (p.dist(vec3(g[0], g[1], g[2])) + g[9]);
                            (-k, k)
                        }
                        _ => (-25.0, 25.0),
                    };
                    let ball = Exact::new(&Surface::Sphere { f: Frame::WORLD.at(p), r: 1.0 });
                    let mut best = q(f64::MAX);
                    for (t, _) in events(&ball, &c, lo, hi) {
                        best = best.min(curve_at(&c, &t).dist(&v(p)));
                    }
                    let t = c.project(p, 0.0);
                    if !t.is_finite() {
                        return Some(Got {
                            score: 1e300,
                            bad: true,
                            note: "no number".into(),
                            ..Got::default()
                        });
                    }
                    let got = curve_at(&c, &q(t)).dist(&v(p));
                    let abs = (got.clone() - &best).f();
                    let size = g[9].max(g[10]).max(p.norm()).max(vec3(g[0], g[1], g[2]).norm());
                    let bad = abs > 1e-9 + 64.0 * EPS * size;
                    Some(Got {
                        score: abs / (EPS * size),
                        abs,
                        rel: abs / best.f().max(1e-300),
                        bad,
                        note: format!("{:e} for {:e} at {t:e}", got.f(), best.f()),
                        ..Got::default()
                    })
                },
            );
        }
    }
    climb(
        "arc_step",
        |r| vec![r.size(-6.0, 7.0), r.size(-6.0, 1.0)],
        |g| {
            let (r, chord) = (g[0], g[1]);
            if !(1e-6..=1e7).contains(&r) || !(1e-9..1e3).contains(&chord) {
                return None;
            }
            let a = heartwood::geom::curve::arc_step(r, chord, 1.0);
            // The height of an arc over its chord.
            let sag = (q(a) * 0.25).sin().sq() * 2.0 * r;
            let over = (sag / chord).f();
            Some(Got {
                score: over,
                abs: over * chord,
                bad: over > 1.0 + 1e-6,
                note: format!("step {a:e}"),
                ..Got::default()
            })
        },
    );
}
