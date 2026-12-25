//! The curves in which two surfaces with formulas meet.

use crate::big::*;
use crate::search::*;
use crate::shape::*;
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::{SectionPiece, SurfacePair, intersect_surfaces};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Aabb, Frame, Transform, Vec3};
use std::f64::consts::{PI, TAU};

const TOL: f64 = 1e-7;

fn numbers(f: &Frame) -> Vec<f64> {
    [f.o, f.z, f.x].iter().flat_map(|p| [p.x, p.y, p.z]).collect()
}

/// Two surfaces through one point, square to each other, touching or anything in
/// between, and a region around the point.
fn draw(r: &mut Rng, ka: usize, kb: usize) -> Vec<f64> {
    loop {
        let (lo, hi) = if r.upto(4) == 0 && !parts() { (-3.0, 5.0) } else { (-1.0, 2.5) };
        let mut g = draw_frame(r, 3.0);
        g.extend(draw_sizes(r, ka, lo, hi));
        let Some(a) = surface(ka, &g) else { continue };
        let size = |k: usize, g: &[f64]| match k {
            0 => 10.0,
            2 => g[9].max(1.0),
            4 => g[9] + g[10],
            _ => g[9],
        };
        let place = |r: &mut Rng, k: usize, l: f64| {
            vec2(
                r.range(0.0, TAU),
                match k {
                    3 => r.range(-1.5, 1.5),
                    4 => r.range(-PI, PI),
                    _ => l * r.range(-1.0, 1.0),
                },
            )
        };
        let la = size(ka, &g);
        let uv = place(r, ka, la);
        let p = a.eval(uv);
        let mut h = vec![0.0; 3];
        h.extend(r.dir());
        h.extend(r.dir());
        h.extend(draw_sizes(r, kb, lo, hi));
        // Now and then the same radius, or the axis of the first.
        if r.upto(5) == 0 {
            h[9] = g[9] * if r.upto(2) == 0 { 1.0 } else { 1.0 + r.sign() * r.size(-12.0, -2.0) }
        }
        let Some(b) = surface(kb, &h) else { continue };
        let lb = size(kb, &h);
        let q0 = b.eval(place(r, kb, lb));
        let mut t = Transform::IDENTITY;
        if r.upto(3) != 0 {
            // Turn the normals towards each other, up to a tilt.
            let (n, m) = (a.normal(p), b.normal(q0) * r.sign());
            let axis = m.cross(n);
            if axis.norm() > 1e-9 {
                t = Transform::rotate(
                    Vec3::ZERO,
                    axis,
                    m.angle(n) - if r.upto(3) == 0 { 0.0 } else { r.size(-9.0, 0.0) },
                );
            }
        }
        let mut f = *b.transformed(&t).0.frame();
        f.o = f.o
            + (p - t.point(q0))
            + a.normal(p)
                * if r.upto(2) == 0 { 0.0 } else { la.min(lb) * r.size(-12.0, -0.5) * r.sign() };
        if r.upto(8) == 0 {
            // A common axis, or nearly so.
            let e = if r.upto(2) == 0 { 0.0 } else { r.size(-12.0, -1.0) };
            let z = a.frame().z + vec3(r.range(-e, e), r.range(-e, e), r.range(-e, e));
            f = Frame::from_zx(
                a.frame().o + a.frame().z * (la * r.range(-1.0, 1.0)) + a.frame().x * (e * la),
                z,
                a.frame().x,
            );
        }
        h.splice(0..9, numbers(&f));
        g.extend(h);
        g.extend([p.x, p.y, p.z, (la.max(lb) * r.size(-1.0, 0.7)).min(1e4)]);
        return g;
    }
}

struct Pair {
    a: Surface,
    b: Surface,
    region: Aabb,
}

fn pair(ka: usize, kb: usize, g: &[f64]) -> Option<Pair> {
    let (a, b) = (surface(ka, &g[..11])?, surface(kb, &g[11..22])?);
    let (c, l) = (vec3(g[22], g[23], g[24]), g[25]);
    if !(1e-2..=if parts() { 2e3 } else { 1e5 }).contains(&l) || !(c.abs().max_elem() < limits().2)
    {
        return None;
    }
    Some(Pair { a, b, region: Aabb { min: c - Vec3::splat(l), max: c + Vec3::splat(l) } })
}

/// How far a point is from the common curve, by its distances from both surfaces
/// and the sine of the angle between them.
fn from_curve(a: &Exact, b: &Exact, p: &V) -> (f64, f64) {
    let (x, y) = (a.dist(p), b.dist(p));
    let (Some(m), Some(n)) = (a.normal(p), b.normal(p)) else {
        return (x.abs().max(y.abs()).f(), 0.0);
    };
    let (c, s) = (m.dot(&n), m.cross(&n).norm());
    let d = (x.sq() + y.sq() - &x * &y * &c * 2.0).sqrt();
    let s = s.f();
    (if s > 0.0 { d.f() / s } else { x.abs().max(y.abs()).f() }, s)
}

/// Distance of a point from the found curves. The two sides of a slim curve can both
/// come close within one step, so the steps around each close place are divided again.
fn nearest(curves: &[SectionPiece], p: Vec3) -> f64 {
    fn search(c: &Curve, p: Vec3, stops: &[f64], depth: usize) -> f64 {
        let all: Vec<f64> = stops.iter().map(|&t| c.eval(t).dist(p)).collect();
        let last = stops.len() - 1;
        let mut best = f64::INFINITY;
        for i in 0..=last {
            // Every place that is closer than its neighbours.
            if i > 0 && all[i - 1] < all[i] || i < last && all[i + 1] < all[i] {
                continue;
            }
            let (mut lo, mut hi) = (stops[i.max(1) - 1], stops[(i + 1).min(last)]);
            if depth > 0 {
                let fine: Vec<f64> =
                    (0..=40).map(|k| lo + (hi - lo) * (k as f64 / 40.0)).collect();
                best = best.min(search(c, p, &fine, depth - 1));
                continue;
            }
            let at = |t: f64| c.eval(t).dist(p);
            for _ in 0..50 {
                let (x, y) = (lo + (hi - lo) * 0.382, lo + (hi - lo) * 0.618);
                if at(x) < at(y) { hi = y } else { lo = x }
            }
            best = best.min(all[i]).min(at(0.5 * (lo + hi)));
        }
        best
    }
    let of = |c: &SectionPiece| {
        let mut stops: Vec<f64> =
            (0..=200).map(|i| c.t0 + (c.t1 - c.t0) * (i as f64 / 200.0)).collect();
        if let Curve::Section(s) = &c.curve {
            stops.extend(s.nodes.iter().map(|n| n.t).filter(|t| (c.t0..=c.t1).contains(t)));
            stops.sort_by(f64::total_cmp);
            // Between two that are almost one, rounding would tell which is closer.
            stops.dedup_by(|b, a| *b - *a < 1e-6 * (c.t1 - c.t0));
        }
        search(&c.curve, p, &stops, 2)
    };
    curves.iter().map(of).fold(f64::INFINITY, f64::min)
}

pub fn judge(ka: usize, kb: usize, g: &[f64]) -> Option<Got> {
    let Pair { a, b, region } = pair(ka, kb, g)?;
    let (ea, eb) = (Exact::new(&a), Exact::new(&b));
    let l = g[25];
    let got = intersect_surfaces(&a, &b, &region, TOL);
    let near = region.grow(0.01 * l);
    // Known places of the true curve: where parameter lines of the first surface
    // pass through the second.
    let f = *a.frame();
    let mut known: Vec<(Vec3, f64)> = vec![];
    let mut most = 0.0f64;
    let c0 = a.invert(vec3(g[22], g[23], g[24]));
    let real = |p: &V| {
        ka != 2 || {
            let (_, h, _) = ea.flat(p);
            (&h + &ea.r * &ea.cos / &ea.sin).sign() > 0
        }
    };
    let real_b = |p: &V| {
        kb != 2 || {
            let (_, h, _) = eb.flat(p);
            (&h + &eb.r * &eb.cos / &eb.sin).sign() > 0
        }
    };
    for k in 0..7 {
        let x = k as f64 / 7.0 - 0.41;
        let mut lines: Vec<(Curve, f64, f64)> = vec![];
        let circle = |o: Vec3, x: Vec3, y: Vec3, r: f64| Curve::Circle {
            f: Frame { o, x, y, z: x.cross(y) },
            r,
        };
        let e = |u: f64| f.x * u.cos() + f.y * u.sin();
        match &a {
            Surface::Plane(_) => {
                lines.push((
                    Curve::Line { o: a.eval(vec2(c0.x, c0.y + 2.0 * l * x)), d: f.x },
                    -2.0 * l,
                    2.0 * l,
                ));
                lines.push((
                    Curve::Line { o: a.eval(vec2(c0.x + 2.0 * l * x, c0.y)), d: f.y },
                    -2.0 * l,
                    2.0 * l,
                ));
            }
            Surface::Cylinder { r, .. } => {
                lines.push((
                    Curve::Line { o: a.eval(vec2(c0.x + TAU * x, c0.y)), d: f.z },
                    -2.0 * l,
                    2.0 * l,
                ));
                lines.push((circle(f.o + f.z * (c0.y + 2.0 * l * x), f.x, f.y, *r), 0.0, TAU));
            }
            Surface::Cone { r, sin, cos, .. } => {
                let u = c0.x + TAU * x;
                lines.push((
                    Curve::Line { o: a.eval(vec2(u, c0.y)), d: e(u) * *sin + f.z * *cos },
                    -2.0 * l,
                    2.0 * l,
                ));
                let v = c0.y + 2.0 * l * x;
                let rho = r + v * sin;
                if rho > 1e-3 {
                    lines.push((circle(f.o + f.z * (v * cos), f.x, f.y, rho), 0.0, TAU))
                }
            }
            Surface::Sphere { r, .. } => {
                lines.push((circle(f.o, e(c0.x + PI * x), f.z, *r), 0.0, TAU));
                let v = 1.5 * x / 0.5;
                lines.push((circle(f.o + f.z * (r * v.sin()), f.x, f.y, r * v.cos()), 0.0, TAU));
            }
            Surface::Torus { major, minor, .. } => {
                let u = c0.x + TAU * x;
                lines.push((circle(f.o + e(u) * *major, e(u), f.z, *minor), 0.0, TAU));
                let v = c0.y + TAU * x;
                let rho = major + minor * v.cos();
                if rho > 1e-3 {
                    lines.push((circle(f.o + f.z * (minor * v.sin()), f.x, f.y, rho), 0.0, TAU))
                }
            }
            _ => unreachable!(),
        }
        for (c, t0, t1) in lines {
            if ka == 4 && ea.major < ea.r {
                continue;
            }
            let ev = events(&eb, &c, t0, t1);
            for i in 0..ev.len() {
                let p = curve_at(&c, &ev[i].0);
                let pf = p.f();
                if region.contains(pf) && real(&p) {
                    most = most.max(eb.dist(&p).abs().f())
                }
                if !ev[i].1 || !region.grow(-1e-3 * l).contains(pf) || !real(&p) || !real_b(&p) {
                    continue;
                }
                // Clear of the tolerance on both sides.
                let side = |j: usize| curve_at(&c, &((&ev[i].0 + &ev[j].0) * 0.5));
                if i == 0 || i + 1 == ev.len() {
                    continue;
                }
                let (x, y) = (eb.dist(&side(i - 1)).f(), eb.dist(&side(i + 1)).f());
                if x.abs().min(y.abs()) < 100.0 * TOL {
                    continue;
                }
                let off = ea.dist(&p).abs().f() + eb.dist(&p).abs().f();
                let (_, s) = from_curve(&ea, &eb, &p);
                if off < 1e-8 && s > 1e-3 {
                    known.push((pf, s))
                }
            }
        }
    }
    match got {
        SurfacePair::Unknown => Some(Got { loose: 1e-9, note: "refused".into(), ..Got::default() }),
        SurfacePair::Coincident(_) => Some(Got {
            score: most / TOL,
            abs: most,
            bad: most > 1.01 * TOL,
            note: "same".into(),
            ..Got::default()
        }),
        SurfacePair::Meets { curves, .. } => {
            let (mut off, mut wide, mut noise, mut jump) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            let mut note = String::new();
            let mut length = 0.0f64;
            for c in &curves {
                let mut stops: Vec<f64> =
                    (0..=24).map(|i| c.t0 + (c.t1 - c.t0) * (i as f64 / 24.0)).collect();
                if let Curve::Section(s) = &c.curve {
                    let n = &s.nodes;
                    let step = (n.len() / 24).max(1);
                    for i in (0..n.len() - 1).step_by(step).chain([n.len() - 2]) {
                        stops.extend([0.11, 0.5, 0.83].map(|k| n[i].t + (n[i + 1].t - n[i].t) * k));
                    }
                }
                length = length.max(c.t1 - c.t0);
                for t in stops {
                    let (p, d) = c.curve.d1(t);
                    if !near.contains(p) {
                        continue;
                    }
                    let x = v(p);
                    let far = ea.dist(&x).abs().max(eb.dist(&x).abs()).f();
                    if !(far <= off) {
                        off = if far.is_nan() { f64::MAX } else { far };
                        note = format!(
                            "{far:.2e} off at {t:e} of {:e}..{:e} of {}",
                            c.t0,
                            c.t1,
                            name(&c.curve)
                        );
                    }
                    let (way, sin) = from_curve(&ea, &eb, &x);
                    if sin > 1e-5 {
                        wide = wide.max(way)
                    }
                    if let Curve::Section(s) = &c.curve
                        && sin > 1e-5
                    {
                        noise = noise.max(way / s.noise(t).max(1e-300).max(1e-16 * p.norm()));
                    }
                    // The derivative against a small step.
                    let h = 1e-5 * (c.t1 - c.t0);
                    if t - h > c.t0 && t + h < c.t1 && d.norm() > 0.0 {
                        let e = (c.curve.eval(t + h) - c.curve.eval(t - h)) / (2.0 * h);
                        jump = jump.max((e - d).norm() / d.norm());
                    }
                }
            }
            let mut lost = 0.0f64;
            for &(p, s) in &known {
                let d = nearest(&curves, p);
                if d > 1e-6 / s && d > lost {
                    lost = d;
                    note = format!(
                        "no curve at {p:?}, the nearest is {d:.2e} away; {} curves",
                        curves.len()
                    );
                }
            }
            let bad = off > TOL || lost > 0.0;
            Some(Got {
                score: off / TOL + if lost > 0.0 { 1e6 + (lost / l) * 1e6 } else { 0.0 },
                abs: off,
                rel: noise,
                bad,
                note: format!(
                    "{note}; from the curve {wide:.1e}, over noise {noise:.1}, slope off by {jump:.1e}, {} known places",
                    known.len()
                ),
                ..Got::default()
            })
        }
    }
}

fn name(c: &Curve) -> &'static str {
    match c {
        Curve::Line { .. } => "a line",
        Curve::Circle { .. } => "a circle",
        Curve::Ellipse { .. } => "an ellipse",
        Curve::Parabola { .. } => "a parabola",
        Curve::Hyperbola { .. } => "a hyperbola",
        Curve::Section(_) => "a section",
        Curve::Nurbs(_) => "a spline",
    }
}

pub fn run() {
    for ka in 0..5 {
        for kb in ka..5 {
            climb(
                &format!("intersect_surfaces: {} and {}", NAMES[ka], NAMES[kb]),
                |r| draw(r, ka, kb),
                |g| judge(ka, kb, g),
            );
        }
    }
}

/// Boxes around pieces of section curves.
pub fn boxes() {
    for (ka, kb) in [(1, 1), (1, 2), (1, 3), (2, 3), (0, 4), (1, 4), (4, 4)] {
        climb(
            &format!("SectionCurve::bbox: {} and {}", NAMES[ka], NAMES[kb]),
            |r| {
                let mut g = draw(r, ka, kb);
                g.extend([r.unit(), r.unit()]);
                g
            },
            |g| {
                let Pair { a, b, region } = pair(ka, kb, g)?;
                let (x, y) = (g[26].min(g[27]), g[26].max(g[27]));
                if !(x >= 0.0 && y <= 1.0 && y - x > 1e-9) {
                    return None;
                }
                let SurfacePair::Meets { curves, .. } = intersect_surfaces(&a, &b, &region, TOL)
                else {
                    return None;
                };
                let mut out = Got { score: -1e300, ..Got::default() };
                for c in curves.iter().filter(|c| matches!(c.curve, Curve::Section(_))) {
                    let (t0, t1) = (c.t0 + (c.t1 - c.t0) * x, c.t0 + (c.t1 - c.t0) * y);
                    let bb = c.curve.bbox(t0, t1);
                    let mut tight = Aabb::EMPTY;
                    for i in 0..=80 {
                        tight.add(c.curve.eval(t0 + (t1 - t0) * i as f64 / 80.0));
                    }
                    let short = (bb.min - tight.min).max(tight.max - bb.max).max_elem();
                    let size = tight.diagonal();
                    if size < 1e-6 {
                        continue;
                    }
                    if short / size > out.score {
                        let bad = short > TOL;
                        out = Got {
                            score: short / size,
                            abs: short,
                            bad,
                            loose: bb.diagonal() / size,
                            note: format!("{t0:e}..{t1:e}"),
                            ..Got::default()
                        };
                    }
                }
                (out.score > -1e299).then_some(out)
            },
        );
    }
}
