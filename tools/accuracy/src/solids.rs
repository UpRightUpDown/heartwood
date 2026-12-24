//! Bodies made from two simple solids. Whether a point is in them is known
//! exactly from the surfaces of the two.

use crate::big::*;
use crate::search::*;
use crate::shape::*;
use heartwood::boolean::{Op, boolean};
use heartwood::geom::Surface;
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Aabb, Frame, Vec3};
use heartwood::primitives as prim;
use heartwood::query::{Side, closest_point, contains, contains_many, first_hit, ray};
use heartwood::topo::Spot;
use heartwood::{Body, mass};
use std::f64::consts::{PI, TAU};

/// A solid as the common part of the insides of its surfaces.
pub struct Solid {
    pub body: Body,
    pub walls: Vec<(Surface, bool)>,
}

/// Numbers of a solid: a frame, a kind and three sizes, 13 in all.
fn draw_solid(r: &mut Rng, near: f64) -> Vec<f64> {
    let mut g: Vec<f64> = (0..3).map(|_| near * r.range(-1.0, 1.0)).collect();
    g.extend(r.dir());
    g.extend(r.dir());
    g.push(r.upto(5) as f64);
    g.extend([r.range(0.5, 2.0), r.range(0.5, 2.0), r.range(0.5, 2.0)]);
    g
}

fn solid(g: &[f64], k: f64, o: Vec3) -> Option<Solid> {
    let mut h = g[..9].to_vec();
    for i in 0..3 {
        h[i] = g[i] * k + o[i]
    }
    let f = frame(&h)?;
    let (a, b, c) = (g[10] * k, g[11] * k, g[12] * k);
    if g[10..13].iter().any(|x| !(0.05..=20.0).contains(x)) || g[..3].iter().any(|x| x.abs() > 20.0)
    {
        return None;
    }
    let body = match g[9].round() as i32 {
        0 => prim::block(&f, vec3(a, b, c)),
        1 => prim::cylinder(&f, a, b),
        2 if (g[10] - g[12]).abs() > 0.02 => prim::cone(&f, a, c, b),
        3 => prim::sphere(&f, a),
        4 if g[11] < 0.95 * g[10] && std::env::var("NO_RINGS").is_err() => prim::torus(&f, a, b),
        _ => return None,
    };
    let walls = body.faces().map(|x| (x.1.surface.clone(), x.1.sense)).collect();
    Some(Solid { body, walls })
}

struct Known(Vec<(Exact, f64)>);

impl Known {
    fn new(s: &Solid) -> Known {
        Known(s.walls.iter().map(|w| (Exact::new(&w.0), if w.1 { 1.0 } else { -1.0 })).collect())
    }
    /// The largest of the signed distances, negative inside.
    fn depth(&self, p: &V) -> f64 {
        self.0.iter().map(|w| w.0.dist(p).f() * w.1).fold(f64::NEG_INFINITY, f64::max)
    }
}

pub struct Case {
    a: Known,
    b: Known,
    pub op: Op,
    pub body: Body,
    pub size: f64,
    pub solids: [Solid; 2],
}

impl Case {
    /// Negative inside the result. Its size is at most the distance from the
    /// nearest wall.
    pub fn depth(&self, p: &V) -> f64 {
        let (x, y) = (self.a.depth(p), self.b.depth(p));
        match self.op {
            Op::Union => x.min(y),
            Op::Subtract => x.max(-y),
            _ => x.max(y),
        }
    }
}

pub fn draw_case(r: &mut Rng) -> Vec<f64> {
    let mut g = draw_solid(r, 0.3);
    g.extend(draw_solid(r, 1.8));
    g.push(r.upto(3) as f64);
    g.push(if parts() { r.size(-0.5, 1.5) } else { r.size(-1.0, 3.0) });
    let far = if r.upto(2) == 0 { 0.0 } else { r.size(0.0, if parts() { 3.5 } else { 6.5 }) };
    g.extend([far * r.range(-1.0, 1.0), far * r.range(-1.0, 1.0), far * r.range(-1.0, 1.0)]);
    g
}

const CASE: usize = 31;

pub fn case(g: &[f64]) -> Option<Case> {
    let k = g[27];
    let o = vec3(g[28], g[29], g[30]);
    if !(1e-2..=1e4).contains(&k) || !(o.abs().max_elem() < limits().2 * 0.9) {
        return None;
    }
    let (a, b) = (solid(&g[..13], k, o)?, solid(&g[13..26], k, o)?);
    let op = [Op::Union, Op::Subtract, Op::Intersect][g[26].round().clamp(0.0, 2.0) as usize];
    let body = boolean(&a.body, &b.body, op).ok()?;
    if body.is_empty() {
        return None;
    }
    Some(Case { a: Known::new(&a), b: Known::new(&b), op, body, size: k, solids: [a, b] })
}

pub fn run() {
    // One boolean and many points, all drawn from one more number.
    let draw = |r: &mut Rng| {
        let mut g = draw_case(r);
        g.push(r.unit());
        g
    };
    climb("Chart: points of a surface in and beside its faces", draw, |g| {
        let c = case(g)?;
        let mut r = Rng::new(g[CASE].to_bits());
        let mut worst = Got::default();
        let near = 1e-6 * c.size.max(1.0) + 1e-6;
        for (s, other, walls) in [(0, &c.b, &c.a), (1, &c.a, &c.b)] {
            for (i, (w, _)) in c.solids[s].walls.iter().enumerate() {
                // Coincident planes would need the rules for shared faces.
                let ids: Vec<_> =
                    c.body.faces().filter(|f| f.1.surface == *w).map(|f| f.0).collect();
                // A joined face has the surface of only one of its parts. What is wrong
                // with a face that is lost shows in the tests of whole bodies.
                if ids.is_empty() {
                    continue;
                }
                let bb = c.solids[s].body.bbox();
                for _ in 0..12 {
                    let q0 = bb.min
                        + vec3(
                            bb.size().x * r.unit(),
                            bb.size().y * r.unit(),
                            bb.size().z * r.unit(),
                        );
                    let mut p = w.closest(q0);
                    if matches!(w, Surface::Cone { .. })
                        && walls.0[i].0.dist(&v(p)).abs().f() > 1e-7
                    {
                        continue;
                    }
                    // Now and then close to the wall of the other solid.
                    if r.upto(3) == 0 {
                        let t = &c.solids[1 - s].walls[r.upto(c.solids[1 - s].walls.len())].0;
                        let l = r.size(-5.5, -1.0) * c.size;
                        for _ in 0..6 {
                            p = w.closest(t.closest(p) + t.normal(p) * l)
                        }
                    }
                    let x = v(p);
                    let own = walls
                        .0
                        .iter()
                        .enumerate()
                        .filter(|k| k.0 != i)
                        .map(|k| k.1.0.dist(&x).f() * k.1.1)
                        .fold(f64::NEG_INFINITY, f64::max);
                    let o = other.depth(&x);
                    if own.abs() < near || o.abs() < near {
                        continue;
                    }
                    let want = own < 0.0
                        && match c.op {
                            Op::Union => o > 0.0,
                            Op::Subtract => (o > 0.0) == (s == 0),
                            _ => o < 0.0,
                        };
                    let got = ids.iter().any(|&f| c.body.locate(f, p, 1e-9) == Spot::In);
                    let on = ids.iter().any(|&f| matches!(c.body.locate(f, p, 1e-9), Spot::On));
                    if got != want {
                        let clear = own.abs().min(o.abs()) / c.size;
                        // The farther the point is from any wall, the worse.
                        if clear > worst.score {
                            worst = Got {
                                score: clear,
                                abs: clear * c.size,
                                bad: true,
                                note: format!(
                                    "{p:?} in {got}, on {on}, should be {want}, {:.1e} clear, surface {i} of solid {s}, {} faces",
                                    clear * c.size,
                                    ids.len()
                                ),
                                ..Got::default()
                            };
                        }
                    }
                }
            }
        }
        Some(worst)
    });
    climb("contains, by cells, by ray and in batches", draw, |g| {
        let c = case(g)?;
        let mut r = Rng::new(g[CASE].to_bits());
        let mut worst = Got::default();
        let bb = c.body.bbox();
        let bb = bb.grow(0.05 * bb.diagonal());
        let pts: Vec<Vec3> = (0..60)
            .map(|i| {
                let p = bb.min
                    + vec3(bb.size().x * r.unit(), bb.size().y * r.unit(), bb.size().z * r.unit());
                if i % 3 == 0 {
                    let s = &c.solids[i / 3 % 2].walls;
                    let w = &s[r.upto(s.len())].0;
                    let q = w.closest(p);
                    return q + w.normal(p) * (c.size * r.size(-5.0, -1.0) * r.sign());
                }
                p
            })
            .collect();
        let many = contains_many(&c.body, &pts, 1e-7);
        for (p, m) in pts.iter().zip(many) {
            let d = c.depth(&v(*p));
            let near = 1e-6 + 1e-6 * c.size;
            if d.abs() < near {
                continue;
            }
            let want = if d < 0.0 { Side::In } else { Side::Out };
            let one = contains(&c.body, *p, 1e-7);
            let by_ray = heartwood::query::by_ray(&c.body, *p, 1e-7);
            if one != want || m != want || by_ray != want {
                let clear = d.abs() / c.size;
                if clear > worst.score {
                    worst = Got {
                        score: clear,
                        abs: d.abs(),
                        bad: true,
                        note: format!(
                            "{p:?}: one {one:?}, batch {m:?}, ray {by_ray:?}, should be {want:?}, {:.1e} clear",
                            d.abs()
                        ),
                        ..Got::default()
                    };
                }
            }
        }
        Some(worst)
    });
    climb("ray and first_hit", draw, |g| {
        let c = case(g)?;
        let mut r = Rng::new(g[CASE].to_bits());
        let mut worst = Got::default();
        let bb = c.body.bbox();
        for _ in 0..12 {
            let mut at = || {
                bb.min
                    + vec3(
                        bb.size().x * r.range(-0.3, 1.3),
                        bb.size().y * r.range(-0.3, 1.3),
                        bb.size().z * r.range(-0.3, 1.3),
                    )
            };
            let (o, e) = (at(), at());
            let d = e - o;
            if d.norm() < 1e-3 * c.size {
                continue;
            }
            let hits = ray(&c.body, o, d);
            if first_hit(&c.body, o, d) != hits.first().copied() {
                worst = Got {
                    score: 1.0,
                    abs: 1.0,
                    bad: true,
                    note: "first_hit is not the first of ray".into(),
                    ..Got::default()
                };
            }
            // Each hit is on a wall, and in the middle between two the side is
            // that of the hits.
            let mut last = 0.0;
            for i in 0..=hits.len() {
                let end = hits.get(i).map_or(last + 3.0 * bb.diagonal() / d.norm(), |h| h.t);
                let inside = if i > 0 {
                    hits[i - 1].enters
                } else {
                    hits.first().is_some_and(|h| !h.enters)
                };
                if let Some(h) = hits.get(i) {
                    let off = c
                        .depth(&v(h.p))
                        .abs()
                        .max(v(h.p).dist(&v(o).plus(&v(d).times(&q(h.t)))).f());
                    if off > 1e-7 && off > worst.abs {
                        worst = Got {
                            score: off / c.size,
                            abs: off,
                            bad: true,
                            note: format!("hit {off:.1e} off"),
                            ..Got::default()
                        };
                    } else if !worst.bad {
                        worst.abs = worst.abs.max(off);
                    }
                }
                for k in [0.21, 0.5, 0.83] {
                    let p = v(o).plus(&v(d).times(&(q(last) + (q(end) - last) * k)));
                    let x = c.depth(&p);
                    if x.abs() > 1e-6 * (1.0 + c.size)
                        && (x < 0.0) != inside
                        && x.abs() / c.size > worst.score
                    {
                        worst = Got {
                            score: x.abs() / c.size,
                            abs: x.abs(),
                            bad: true,
                            note: format!(
                                "wrong side by {:.1e} after hit {i} of {}: from {o:?} along {d:?}",
                                x.abs(),
                                hits.len()
                            ),
                            ..Got::default()
                        };
                    }
                }
                last = end;
            }
        }
        Some(worst)
    });
    climb("closest_point", draw, |g| {
        let c = case(g)?;
        let mut r = Rng::new(g[CASE].to_bits());
        let mut worst = Got::default();
        let bb = c.body.bbox();
        // Points of the boundary to compare with.
        let mut skin: Vec<Vec3> = vec![];
        for s in 0..2 {
            for (w, _) in &c.solids[s].walls {
                for _ in 0..60 {
                    let p = w.closest(
                        bb.min
                            + vec3(
                                bb.size().x * r.unit(),
                                bb.size().y * r.unit(),
                                bb.size().z * r.unit(),
                            ),
                    );
                    let (x, y) = (c.a.depth(&v(p)), c.b.depth(&v(p)));
                    let (own, other) = if s == 0 { (x, y) } else { (y, x) };
                    let there = own.abs() < 1e-9
                        && match c.op {
                            Op::Union => other > 1e-6,
                            Op::Subtract => (other > 1e-6 && s == 0) || (other < -1e-6 && s == 1),
                            _ => other < -1e-6,
                        };
                    if there {
                        skin.push(p)
                    }
                }
            }
        }
        for _ in 0..10 {
            let p = bb.min
                + vec3(
                    bb.size().x * r.range(-0.5, 1.5),
                    bb.size().y * r.range(-0.5, 1.5),
                    bb.size().z * r.range(-0.5, 1.5),
                );
            let k = closest_point(&c.body, p)?;
            let off = c.depth(&v(k.p)).abs().max((v(k.p).dist(&v(p)) - k.dist).abs().f());
            // From the nearest known point, downhill on its own surface.
            let best = skin.iter().map(|s| s.dist(p)).fold(f64::INFINITY, f64::min);
            // No wall is nearer than its distance.
            let abs = off.max(k.dist - best);
            if abs > worst.abs {
                worst = Got {
                    score: abs / c.size,
                    abs,
                    bad: abs > 1e-7,
                    note: format!(
                        "off the boundary {off:.1e}, {:.6e} where {best:.6e} is known, from {p:?} to {:?} on {:?}, but {:?}",
                        k.dist,
                        k.p,
                        k.on,
                        skin.iter().min_by(|a, b| a.dist(p).total_cmp(&b.dist(p)))
                    ),
                    ..Got::default()
                };
            }
        }
        Some(worst)
    });
}

/// Volumes and areas with a closed form.
pub fn masses() {
    let put = |r: &mut Rng| {
        let mut g = draw_frame(r, if parts() { 3.5 } else { 6.5 });
        g.extend([r.size(-1.0, 3.0), r.range(0.05, 0.95), r.range(0.05, 0.95)]);
        g
    };
    let judge = |b: &Body, volume: Q, area: Option<Q>| {
        let m = mass::mass(b);
        let abs = volume.off(m.volume);
        let rel = abs / volume.f().abs();
        let ar = area.map_or(0.0, |a| a.off(m.area) / a.f().abs());
        let far = b.bbox().max_abs() / b.bbox().diagonal();
        // The points of the body are only known to the rounding at its place.
        let fair = 1e-13 + 8.0 * f64::EPSILON * far;
        Got {
            score: rel.max(ar) / fair,
            abs,
            rel: rel.max(ar),
            bad: rel > 1e-9 || ar > 1e-9 || abs > m.error * 10.0 + volume.f() * fair,
            loose: m.error / abs.max(1e-300),
            note: format!(
                "volume {rel:.1e}, area {ar:.1e}, claimed error {:.1e} of {abs:.1e}",
                m.error
            ),
            ..Got::default()
        }
    };
    let fine = |g: &[f64]| {
        (0.05..=1e4).contains(&g[9])
            && (0.02..=0.98).contains(&g[10])
            && (0.02..=0.98).contains(&g[11])
    };
    let pi = Q::pi;
    climb(
        "mass: primitives",
        |r| {
            let mut g = put(r);
            g.push(r.upto(5) as f64);
            g
        },
        |g| {
            let f = frame(g)?;
            if !fine(g) {
                return None;
            }
            let (a, b, c) = (g[9], g[9] * g[10], g[9] * g[11]);
            let (qa, qb, qc) = (q(a), q(b), q(c));
            Some(match g[12].round() as i32 {
                0 => judge(
                    &prim::block(&f, vec3(a, b, c)),
                    &qa * &qb * &qc,
                    Some((&qa * &qb + &qb * &qc + &qa * &qc) * 2.0),
                ),
                1 => judge(
                    &prim::cylinder(&f, a, b),
                    pi() * qa.sq() * &qb,
                    Some(pi() * &qa * (&qa + &qb) * 2.0),
                ),
                2 if a != c => judge(
                    &prim::cone(&f, a, c, b),
                    pi() * &qb * (qa.sq() + &qa * &qc + qc.sq()) / 3.0,
                    Some(
                        pi() * (qa.sq()
                            + qc.sq()
                            + (&qa + &qc) * ((&qa - &qc).sq() + qb.sq()).sqrt()),
                    ),
                ),
                3 => judge(
                    &prim::sphere(&f, a),
                    pi() * qa.powi(3) * 4.0 / 3.0,
                    Some(pi() * qa.sq() * 4.0),
                ),
                4 => judge(
                    &prim::torus(&f, a, b),
                    pi().sq() * &qa * qb.sq() * 2.0,
                    Some(pi().sq() * &qa * &qb * 4.0),
                ),
                _ => return None,
            })
        },
    );
    let block = |f: &Frame, l: f64, z0: f64| {
        prim::block(&f.at(f.o - f.x * l - f.y * l + f.z * z0), vec3(2.0 * l, 2.0 * l, 3.0 * l))
    };
    climb("mass: a ball cut by a plane", put, |g| {
        let f = frame(g)?;
        if !fine(g) {
            return None;
        }
        let a = g[9];
        let h = a * (2.0 * g[10] - 1.0);
        // The cut runs across the poles of the ball at any angle.
        let ball = prim::sphere(&Frame::from_z(f.o, vec3(0.3, 0.2, 0.9)), a);
        let b = boolean(&ball, &block(&f, 1.5 * a, h), Op::Subtract).ok()?;
        // The part below the height h.
        let t = q(a) + h;
        let volume = pi() * t.sq() * (q(a) * 3.0 - &t) / 3.0;
        let area = pi() * a * &t * 2.0 + pi() * (q(a).sq() - q(h).sq());
        Some(judge(&b, volume, Some(area)))
    });
    climb("mass: a cylinder cut at a slant", put, |g| {
        let f = frame(g)?;
        if !fine(g) {
            return None;
        }
        let a = g[9];
        let tilt = g[10] * 1.2;
        let rod = prim::cylinder(&f, a, 10.0 * a);
        // A plane through the axis at the height 5 a.
        let n = f.z * tilt.cos() + f.x * tilt.sin();
        let c = Frame::from_z(f.o + f.z * (5.0 * a), n);
        let b = boolean(
            &rod,
            &prim::block(
                &c.at(c.o - c.x * (20.0 * a) - c.y * (20.0 * a)),
                vec3(40.0 * a, 40.0 * a, 40.0 * a),
            ),
            Op::Subtract,
        )
        .ok()?;
        // Not where the plane leaves through the top or the bottom.
        if tilt.tan() * a > 4.9 * a {
            return None;
        }
        // The directions of the frame are rounded, so the slant is only good to that.
        Some(judge(&b, pi() * q(a).powi(3) * 5.0, None))
    });
    climb("mass: two crossed cylinders", put, |g| {
        let f = frame(g)?;
        if !fine(g) {
            return None;
        }
        let (a, b) = (g[9], g[9] * g[10]);
        let one = prim::cylinder(&f.at(f.o - f.z * (3.0 * a)), a, 6.0 * a);
        let x = Frame::from_z(f.o, f.x);
        let two = prim::cylinder(&x.at(x.o - x.z * (3.0 * a)), b, 6.0 * a);
        let c = boolean(&one, &two, Op::Intersect).ok()?;
        // Equal steps in the angle about the thin one, as many as 60 digits need:
        // 8 times the integral of b² sin² sqrt(a² - b² cos²) over a quarter.
        let n = 400;
        let mut sum = q(0.0);
        for i in 0..n {
            let t = pi() * 2.0 * (i as f64 + 0.5) / n as f64;
            let (s, k) = (t.sin(), t.cos());
            sum = sum + s.sq() * (q(a).sq() - q(b).sq() * k.sq()).sqrt();
        }
        let volume = sum * q(b).sq() * (pi() * 2.0) / n as f64 * 2.0;
        Some(judge(&c, volume, None))
    });
    climb("mass: a ring cut square to its axis", put, |g| {
        let f = frame(g)?;
        if !fine(g) {
            return None;
        }
        let (a, b) = (g[9], g[9] * g[10] * 0.98);
        let h = b * (2.0 * g[11] - 1.0) * 0.98;
        let c = boolean(&prim::torus(&f, a, b), &block(&f, 3.0 * a, h), Op::Subtract).ok()?;
        // Pappus: the area of the segment below h, times the way of its middle.
        let k = q(h) / b;
        let half = pi() - k.acos();
        let seg = q(b).sq() * (&half + &k * (q(1.0) - k.sq()).sqrt());
        Some(judge(&c, pi() * 2.0 * a * seg, None))
    });
    let _ = (PI, TAU, vec2(0.0, 0.0), Aabb::EMPTY);
}
