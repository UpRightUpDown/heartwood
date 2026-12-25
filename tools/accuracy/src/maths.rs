//! Elementary functions, vectors, frames, boxes and roots of polynomials.

use crate::big::*;
use crate::search::*;
use heartwood::math::poly::{self, Params};
use heartwood::math::vec::vec3;
use heartwood::math::*;

const EPS: f64 = f64::EPSILON;

fn ulp(x: f64) -> f64 {
    let x = x.abs().max(f64::MIN_POSITIVE);
    x.next_up() - x
}

/// The error of a function that should be right to a few steps of rounding.
fn plain(got: f64, want: &Q, allowed: f64) -> Option<Got> {
    if !got.is_finite() || !want.0.is_finite() {
        return None;
    }
    let abs = want.off(got);
    let steps = abs / ulp(want.f());
    let rel = if want.sign() == 0 { 0.0 } else { abs / want.f().abs() };
    Some(Got {
        score: steps,
        abs,
        rel,
        bad: steps > allowed,
        note: format!("{steps:.2} steps"),
        ..Got::default()
    })
}

pub fn elementary() {
    let one = |r: &mut Rng| vec![r.any(-20.0, 3.0)];
    let far = |r: &mut Rng| vec![r.any(-10.0, 9.0)];
    climb("sin_cos: sin", far, |g| plain(sin_cos(g[0]).0, &q(g[0]).sin(), 1.0));
    climb("sin_cos: cos", far, |g| plain(sin_cos(g[0]).1, &q(g[0]).cos(), 1.0));
    let two = |r: &mut Rng| vec![r.any(-20.0, 7.0), r.any(-20.0, 7.0)];
    climb("atan2", two, |g| {
        if g[0] == 0.0 && g[1] == 0.0 {
            return None;
        }
        plain(atan2(g[0], g[1]), &q(g[0]).atan2(&q(g[1])), 2.0)
    });
    let near = |r: &mut Rng| {
        vec![if r.upto(2) == 0 { 1.0 - r.size(-16.0, 0.0) } else { r.any(-18.0, 0.0) }]
    };
    climb("asin", near, |g| {
        (g[0].abs() <= 1.0).then(|| plain(asin(g[0]), &q(g[0]).asin(), 2.0)).flatten()
    });
    climb("acos", near, |g| {
        (g[0].abs() <= 1.0).then(|| plain(acos(g[0]), &q(g[0]).acos(), 2.0)).flatten()
    });
    let hyp = |r: &mut Rng| vec![r.any(-18.0, 1.5)];
    climb("sinh", hyp, |g| {
        (g[0].abs() < 700.0).then(|| plain(sinh(g[0]), &q(g[0]).sinh(), 3.0)).flatten()
    });
    climb("cosh", hyp, |g| {
        (g[0].abs() < 700.0).then(|| plain(cosh(g[0]), &q(g[0]).cosh(), 3.0)).flatten()
    });
    climb("asinh", one, |g| plain(asinh(g[0]), &Q(q(g[0]).0.asinh()), 3.0));
    climb("hypot", two, |g| plain(hypot(g[0], g[1]), &(q(g[0]).sq() + q(g[1]).sq()).sqrt(), 1.0));
    climb(
        "ln",
        |r| vec![r.size(-20.0, 20.0)],
        |g| (g[0] > 0.0).then(|| plain(ln(g[0]), &Q(q(g[0]).0.ln()), 1.0)).flatten(),
    );
    climb(
        "wrap_angle",
        |r| vec![r.any(-17.0, 4.0), r.any(-3.0, 1.0)],
        |g| {
            if g[0].abs() > 1e4 || g[1].abs() > 100.0 {
                return None;
            }
            let got = wrap_angle(g[0], g[1]);
            let tau = Q::pi() * 2.0;
            // Off from some whole number of turns, and inside the range.
            let k = ((q(g[0]) - got) / &tau).0.round();
            let abs = (q(g[0]) - got - Q(k) * &tau).abs().f();
            let out = got < g[1] || got >= g[1] + std::f64::consts::TAU;
            let scale = EPS * (g[0].abs() + g[1].abs() + 6.3);
            let bad = out || abs > 4.0 * scale;
            Some(Got {
                score: abs / scale + if out { 1e3 } else { 0.0 },
                abs,
                bad,
                note: format!("outside {out}"),
                ..Got::default()
            })
        },
    );
    climb(
        "angle_diff",
        |r| vec![r.any(-17.0, 2.0), r.any(-17.0, 2.0)],
        |g| {
            let got = angle_diff(g[0], g[1]);
            let tau = Q::pi() * 2.0;
            let d = q(g[0]) - g[1];
            let k = ((&d - got) / &tau).0.round();
            let abs = (d - got - Q(k) * &tau).abs().f();
            let out = got.abs() > std::f64::consts::PI;
            let scale = EPS * (g[0].abs() + g[1].abs());
            Some(Got {
                score: abs / scale + if out { 1e3 } else { 0.0 },
                abs,
                bad: out || abs > 4.0 * scale,
                note: format!("outside {out}: {got:e}"),
                ..Got::default()
            })
        },
    );
}

pub fn p3(g: &[f64]) -> Vec3 {
    vec3(g[0], g[1], g[2])
}

pub fn vectors() {
    let pair = |r: &mut Rng| {
        let (a, k) = (r.dir(), r.size(-6.0, 7.0));
        let a = a.map(|x| x * k);
        let e = r.size(-17.0, 0.0);
        let near = r.upto(2) == 0;
        let b: Vec<f64> = (0..3)
            .map(|i| if near { a[i] + k * e * r.range(-1.0, 1.0) } else { r.any(-6.0, 7.0) })
            .collect();
        [a.to_vec(), b].concat()
    };
    climb("Vec3::dist", pair, |g| {
        plain(p3(g).dist(p3(&g[3..])), &v(p3(g)).dist(&v(p3(&g[3..]))), 4.0)
    });
    climb("Vec3::norm", pair, |g| plain(p3(g).norm(), &v(p3(g)).norm(), 3.0));
    climb(
        "Vec3::unit",
        |r| r.dir().to_vec(),
        |g| {
            let u = p3(g).try_unit()?;
            let abs = v(p3(g)).unit().off(u);
            Some(Got { score: abs / EPS, abs, bad: abs > 4.0 * EPS, ..Got::default() })
        },
    );
    climb("Vec3::angle", pair, |g| {
        let (a, b) = (p3(g), p3(&g[3..]));
        if a.norm() == 0.0 || b.norm() == 0.0 {
            return None;
        }
        let (x, y) = (v(a), v(b));
        let want = x.cross(&y).norm().atan2(&x.dot(&y));
        let abs = want.off(a.angle(b));
        Some(Got {
            score: abs / EPS,
            abs,
            rel: abs / want.f().max(1e-300),
            bad: abs > 4.0 * EPS,
            ..Got::default()
        })
    });
    // Any vector against a unit vector: what is left has to be square to it.
    let along = |r: &mut Rng| {
        let (n, k, e) = (r.dir(), r.size(-6.0, 7.0), r.size(-18.0, 0.0));
        let w: Vec<f64> = (0..3).map(|i| k * (n[i] + e * r.range(-1.0, 1.0))).collect();
        [w, n.to_vec()].concat()
    };
    climb("Vec3::reject", along, |g| {
        let (w, n) = (p3(g), p3(&g[3..]).try_unit()?);
        let got = w.reject(n);
        let (x, m) = (v(w), v(n).unit());
        let abs = x.minus(&m.times(&x.dot(&m))).off(got);
        let skew = (v(got).dot(&m).abs() / v(got).norm().max(q(1e-300))).f();
        let score = abs / (EPS * w.norm());
        Some(Got {
            score,
            abs,
            rel: skew,
            bad: score > 8.0,
            note: format!("sine off square {skew:.2e}"),
            ..Got::default()
        })
    });
    climb(
        "Frame::from_z",
        |r| r.dir().to_vec(),
        |g| {
            p3(g).try_unit()?;
            square(&Frame::from_z(Vec3::ZERO, p3(g)))
        },
    );
    climb("Frame::from_zx", along, |g| {
        p3(&g[3..]).try_unit()?;
        square(&Frame::from_zx(Vec3::ZERO, p3(&g[3..]), p3(g)))
    });
    climb(
        "Transform::rotate",
        |r| {
            [
                vec![r.any(-6.0, 1.0)],
                r.dir().to_vec(),
                [0; 3].map(|_| r.any(-6.0, 7.0)).to_vec(),
                [0; 3].map(|_| r.any(-6.0, 7.0)).to_vec(),
            ]
            .concat()
        },
        |g| {
            p3(&g[1..]).try_unit()?;
            let t = Transform::rotate(p3(&g[4..]), p3(&g[1..]), g[0]);
            let p = p3(&g[7..]);
            // Rodrigues' formula.
            let (a, o) = (v(p3(&g[1..])).unit(), v(p3(&g[4..])));
            let w = v(p).minus(&o);
            let (s, c) = (q(g[0]).sin(), q(g[0]).cos());
            let along = a.times(&(a.dot(&w) * (q(1.0) - &c)));
            let want = w.times(&c).plus(&a.cross(&w).times(&s)).plus(&along).plus(&o);
            let abs = want.off(t.point(p));
            let scale = EPS * (p.norm() + p3(&g[4..]).norm());
            let back = v(p).off(t.inverse().point(t.point(p)));
            Some(Got {
                score: abs.max(back) / scale,
                abs: abs.max(back),
                bad: abs.max(back) > 32.0 * scale,
                note: format!("there {abs:.2e}, back {back:.2e}"),
                ..Got::default()
            })
        },
    );
    let line = |r: &mut Rng| {
        let k = r.size(-3.0, 7.0);
        let mut g: Vec<f64> = (0..3).map(|_| r.range(-k, k)).collect();
        g.extend(r.dir());
        let lo: Vec<f64> = (0..3).map(|_| r.range(-k, k)).collect();
        g.extend(&lo);
        g.extend(lo.iter().map(|_| if r.upto(4) == 0 { 0.0 } else { r.size(-6.0, 0.0) * k }));
        g
    };
    climb("Aabb::clip_line", line, |g| {
        let (o, d) = (p3(g), p3(&g[3..]).try_unit()?);
        if g[9..].iter().any(|x| *x < 0.0) {
            return None;
        }
        let b = Aabb { min: p3(&g[6..]), max: p3(&g[6..]) + p3(&g[9..]) };
        // The exact range, and by how much the found one is short of it.
        let (mut t0, mut t1) = (q(-1e12), q(1e12));
        for i in 0..3 {
            if d[i] == 0.0 {
                if o[i] < b.min[i] || o[i] > b.max[i] {
                    return None;
                }
                continue;
            }
            let (x, y) = ((q(b.min[i]) - o[i]) / d[i], (q(b.max[i]) - o[i]) / d[i]);
            t0 = t0.max(x.clone().min(y.clone()));
            t1 = t1.min(x.max(y));
        }
        if t0 > t1 {
            return None;
        }
        let scale = EPS * (o.norm() + b.max_abs());
        let long = (&t1 - &t0).f();
        match b.clip_line(o, d, -1e12, 1e12) {
            None => Some(Got {
                score: 1.0 + long / scale,
                abs: long,
                bad: true,
                note: format!("misses a box it meets for {long:.2e}"),
                ..Got::default()
            }),
            Some((a, c)) => {
                let abs = (q(a) - &t0).f().max((&t1 - c).f());
                // As a way through the box, square to its side.
                Some(Got { score: 0.0, abs, bad: false, ..Got::default() })
            }
        }
    });
}

fn square(f: &Frame) -> Option<Got> {
    let (x, y, z) = (v(f.x), v(f.y), v(f.z));
    let abs = [
        x.dot(&y).abs().f(),
        y.dot(&z).abs().f(),
        z.dot(&x).abs().f(),
        x.norm().off(1.0),
        y.norm().off(1.0),
        z.norm().off(1.0),
    ]
    .into_iter()
    .fold(0.0, f64::max);
    Some(Got { score: abs / EPS, abs, bad: abs > 1e-14, ..Got::default() })
}

/// The largest value of a polynomial and of its negative on [a, b].
fn both(c: &[Q], turns: &[Q], a: &Q, b: &Q) -> (Q, Q) {
    let (mut hi, mut lo) = (q(f64::NEG_INFINITY), q(f64::INFINITY));
    for x in [a, b].into_iter().chain(turns.iter().filter(|x| *x > a && *x < b)) {
        let y = horner(c, x);
        hi = hi.max(y.clone());
        lo = lo.min(y);
    }
    (hi, -lo)
}

/// Judges a list of roots in [0, 1] of a polynomial in Bernstein form. Between
/// two of them the polynomial may not have both signs. The error is how far it
/// goes to the wrong side, relative to its largest coefficient. That is the
/// change of the coefficients that would make the list right.
fn judge_roots(c: &[f64], mut found: Vec<f64>) -> Option<Got> {
    let size = c.iter().fold(0.0f64, |s, x| s.max(x.abs()));
    // Products of coefficients below 1e-150 would vanish. No caller has those.
    if !(size > 1e-100) || c.iter().any(|x| *x != 0.0 && x.abs() < 1e-60 * size) {
        return None;
    }
    let p = powers(c);
    let turns = roots(&derivative(&p), &q(0.0), &q(1.0));
    found.sort_by(f64::total_cmp);
    let far = found.iter().map(|&x| (horner(&p, &q(x)).abs() / size).f()).fold(0.0, f64::max);
    let mut stops = vec![0.0];
    stops.extend(&found);
    stops.push(1.0);
    let mut lost = 0.0f64;
    let mut place = String::new();
    for w in stops.windows(2) {
        let (hi, lo) = both(&p, &turns, &q(w[0]), &q(w[1]));
        let x = (hi.min(lo) / size).f();
        if x > lost {
            lost = x;
            place = format!("both signs between {} and {}", w[0], w[1]);
        }
    }
    let n = c.len() as f64;
    let abs = lost.max(far);
    Some(Got {
        score: abs / EPS,
        abs,
        rel: far,
        bad: abs > 1e3 * n * EPS,
        note: format!("lost {lost:.2e}, residual {far:.2e}, found {found:?}, {place}"),
        ..Got::default()
    })
}

/// Bernstein coefficients in doubles of a product of factors, with roots in hard
/// places.
fn hard_poly(r: &mut Rng, n: usize) -> Vec<f64> {
    if r.upto(3) == 0 {
        return (0..=n)
            .map(|_| if r.upto(8) == 0 { 0.0 } else { r.range(-1.0, 1.0) * r.size(-6.0, 0.0) })
            .collect();
    }
    let mut c = vec![q(1.0)];
    let mut last = 0.5;
    while c.len() <= n {
        let x = match r.upto(10) {
            // Where the search cuts first.
            9 => 0.4871,
            0 => 0.0,
            1 => 1.0,
            2 => last,
            3 => last + r.sign() * r.size(-16.0, -1.0),
            4 => r.size(-16.0, 0.0),
            5 => 1.0 - r.size(-16.0, 0.0),
            6 => r.range(-1.0, 2.0),
            _ => r.unit(),
        };
        last = x;
        // Times ((x0 - x) B0 + (1 - x) B1), one degree up.
        let m = c.len();
        c = (0..=m)
            .map(|i| {
                let a = if i < m { &c[i] * (m - i) as f64 * -x } else { q(0.0) };
                let b = if i > 0 { &c[i - 1] * i as f64 * (q(1.0) - x) } else { q(0.0) };
                (a + b) / m as f64
            })
            .collect();
    }
    c.iter().map(|x| x.f()).collect()
}

pub fn polynomials() {
    climb(
        "quadratic",
        |r| {
            // Two roots close together or far apart, and any factor.
            let (x, k) = (r.any(-6.0, 6.0), r.any(-6.0, 6.0));
            let y = if r.upto(2) == 0 {
                x * (1.0 + r.sign() * r.size(-17.0, 0.0))
            } else {
                r.any(-6.0, 6.0)
            };
            vec![k, -k * (x + y), k * x * y]
        },
        |g| {
            let (a, b, c) = (q(g[0]), q(g[1]), q(g[2]));
            let got = poly::quadratic(g[0], g[1], g[2]);
            if g[0] == 0.0 || g.iter().any(|x| x.abs() > 1e100 || (*x != 0.0 && x.abs() < 1e-100)) {
                return None;
            }
            let disc = b.sq() - &a * &c * 4.0;
            let size = b.sq() + (&a * &c * 4.0).abs();
            // How far the discriminant is from zero, relative to its parts.
            let clear = (disc.abs() / size.clone().max(q(1e-300))).f();
            let want = if disc.sign() < 0 { 0 } else { 2 };
            if got.len() != want {
                return Some(Got {
                    score: clear / EPS,
                    abs: clear,
                    bad: clear > 4.0 * EPS,
                    note: format!(
                        "{} roots for {want}, discriminant {clear:.1e} of its parts",
                        got.len()
                    ),
                    ..Got::default()
                });
            }
            if want == 0 {
                return Some(Got::default());
            }
            let s = disc.sqrt();
            let m = if b.sign() < 0 { -&b + &s } else { -(&b + &s) } * 0.5;
            if m.sign() == 0 {
                return Some(Got::default());
            }
            let (r1, r2) = (&m / &a, &c / &m);
            let (lo, hi) = if r1 < r2 { (r1, r2) } else { (r2, r1) };
            let e = |w: &Q, x: f64| (w.off(x) / w.abs().f().max(1e-300)).min(w.off(x) / 1e-300);
            let rel = e(&lo, got[0]).max(e(&hi, got[1]));
            // A nearly double root moves by the root of the rounding.
            let fair = EPS * (1.0 + 1.0 / clear.max(EPS).sqrt());
            let abs = lo.off(got[0]).max(hi.off(got[1]));
            Some(Got {
                score: rel / fair,
                abs,
                rel,
                bad: rel > 16.0 * fair,
                note: format!("discriminant {clear:.1e} of its parts"),
                ..Got::default()
            })
        },
    );
    for n in [1, 2, 3, 4, 6, 8, 12, 16] {
        climb(
            &format!("bernstein_roots, degree {n}"),
            |r| hard_poly(r, n),
            |c| {
                let mut found = vec![];
                poly::bernstein_roots(c, &mut |x| found.push(x));
                if found.iter().any(|x| !(0.0..=1.0).contains(x)) {
                    return Some(Got {
                        score: 1e30,
                        bad: true,
                        note: format!("outside: {found:?}"),
                        ..Got::default()
                    });
                }
                judge_roots(c, found)
            },
        );
    }
    // Values at the nodes. The polynomial is the one through them, worked out
    // with Lagrange's formula from the nodes in doubles.
    for n in [2, 3, 4, 8, 12, 16] {
        let xs: Vec<Q> = poly::nodes(n).iter().map(|&x| q(x)).collect();
        let base: Vec<Vec<Q>> = (0..=n)
            .map(|i| {
                let mut c = vec![q(1.0)];
                for j in (0..=n).filter(|&j| j != i) {
                    let k = &xs[i] - &xs[j];
                    let mut d = vec![q(0.0); c.len() + 1];
                    for (m, a) in c.iter().enumerate() {
                        d[m] = &d[m] - a * &xs[j] / &k;
                        d[m + 1] = &d[m + 1] + a / &k;
                    }
                    c = d;
                }
                c
            })
            .collect();
        let base = &base;
        let through = move |v: &[f64]| -> Vec<Q> {
            (0..=n).map(|m| (0..=n).fold(q(0.0), |s, i| s + &base[i][m] * v[i])).collect()
        };
        climb(
            &format!("turning_points, degree {n}"),
            |r| {
                let c = powers(&hard_poly(r, n));
                poly::nodes(n).iter().map(|&x| horner(&c, &q(x)).f()).collect()
            },
            |vals| {
                let size = vals.iter().fold(0.0f64, |s, x| s.max(x.abs()));
                if !(size > 1e-200) {
                    return None;
                }
                let p = through(vals);
                let mut found = Params::new();
                poly::turning_points(vals, 0.0, |x| found.push(x));
                found.sort_by(f64::total_cmp);
                let turns = roots(&derivative(&p), &q(0.0), &q(1.0));
                let mut stops = vec![0.0];
                stops.extend(found.iter());
                stops.push(1.0);
                // Between two stops the values may not leave those at the stops.
                let mut worst = 0.0f64;
                for w in stops.windows(2) {
                    let (a, b) = (q(w[0]), q(w[1]));
                    let (hi, lo) = both(&p, &turns, &a, &b);
                    let (ya, yb) = (horner(&p, &a), horner(&p, &b));
                    let over = (hi - ya.clone().max(yb.clone())).max(lo + ya.min(yb)).f();
                    worst = worst.max(over / size);
                }
                Some(Got {
                    score: worst / EPS,
                    abs: worst,
                    bad: worst > 1e-12,
                    note: format!(
                        "found {found:?}, true {:?}",
                        turns.iter().map(|x| x.f()).collect::<Vec<_>>()
                    ),
                    ..Got::default()
                })
            },
        );
        if n == 8 || n == 16 {
            climb(
                &format!("nodes to Bernstein coefficients, degree {n}"),
                |r| (0..=n).map(|_| r.range(-1.0, 1.0)).collect(),
                |vals| {
                    let size = vals.iter().fold(0.0f64, |s, x| s.max(x.abs()));
                    if !(size > 1e-200) {
                        return None;
                    }
                    let p = through(vals);
                    let got: Vec<f64> = if n == 8 {
                        poly::bernstein::<9>(vals.try_into().unwrap()).to_vec()
                    } else {
                        poly::bernstein::<17>(vals.try_into().unwrap()).to_vec()
                    };
                    let g = powers(&got);
                    // As a function on [0, 1], where the two have to agree.
                    let worst = (0..=40)
                        .map(|k| {
                            let x = q(k as f64 / 40.0);
                            (horner(&p, &x) - horner(&g, &x)).abs().f() / size
                        })
                        .fold(0.0, f64::max);
                    Some(Got {
                        score: worst / EPS,
                        abs: worst,
                        bad: worst > 1e-11,
                        ..Got::default()
                    })
                },
            );
        }
    }
    // The walk over signs, with the exact turning points of a polynomial.
    climb(
        "zeros",
        |r| {
            let n = 1 + r.upto(6);
            let mut c = hard_poly(r, n);
            c.push(r.size(-12.0, -3.0));
            c
        },
        |g| {
            let (c, tol) = (&g[..g.len() - 1], g[g.len() - 1]);
            if c.len() < 2 || !(1e-13..0.5).contains(&tol) || c.iter().any(|x| x.abs() > 10.0) {
                return None;
            }
            let p = powers(c);
            let turns = roots(&derivative(&p), &q(0.0), &q(1.0));
            let ts: Params = turns.iter().map(|x| x.f()).collect();
            let z = poly::zeros(|t| horner(&p, &q(t)).f(), 0.0, 1.0, &ts, tol);
            let z = match z {
                poly::Zeros::Everywhere => {
                    let (hi, lo) = both(&p, &turns, &q(0.0), &q(1.0));
                    let most = hi.max(lo).f();
                    return Some(Got {
                        score: 0.0,
                        bad: most > tol * (1.0 + 1e-9) + 1e-14,
                        note: format!("everywhere, {most:e}"),
                        ..Got::default()
                    });
                }
                poly::Zeros::At(z) => z,
            };
            // Each true crossing by more than the tolerance has to be there, with
            // its signs, and nothing else may be called a crossing.
            let mut stops = vec![q(0.0)];
            stops.extend(turns.iter().cloned());
            stops.push(q(1.0));
            let mut want = vec![];
            let mut last = 0;
            for x in &stops {
                let y = horner(&p, x).f();
                if (y.abs() - tol).abs() < 1e-13 {
                    return None;
                }
                let s = if y > tol {
                    1
                } else if y < -tol {
                    -1
                } else {
                    0
                };
                if s != 0 {
                    if last != 0 && s != last {
                        want.push(s);
                    }
                    last = s;
                }
            }
            let got: Vec<i32> = z.iter().filter(|z| z.crosses()).map(|z| z.after as i32).collect();
            let worst = z
                .iter()
                .filter(|z| z.crosses())
                .map(|z| horner(&p, &q(z.t)).abs().f())
                .fold(0.0, f64::max);
            let bad = got != want || worst > 1e-13;
            Some(Got {
                score: worst / EPS + if got != want { 1e30 } else { 0.0 },
                abs: worst,
                bad,
                note: format!("{got:?} for {want:?}"),
                ..Got::default()
            })
        },
    );
    // A steep and a flat function, to see where the root ends up.
    climb(
        "find_root",
        |r| {
            let mut c = hard_poly(r, 3);
            c.push(r.any(-3.0, 3.0));
            c.push(r.size(-6.0, 6.0));
            c
        },
        |g| {
            if g.len() != 6 {
                return None;
            }
            let (a, b) = (g[4], g[4] + g[5].abs());
            if !(b > a) || a.abs() > 1e7 || b.abs() > 1e7 || (b - a) < 1e-9 * (a.abs() + 1e-9) {
                return None;
            }
            let p = powers(&g[..4]);
            let f = |t: f64| horner(&p, &((q(t) - a) / (q(b) - a))).f();
            let (fa, fb) = (f(a), f(b));
            if !(fa * fb < 0.0) {
                return None;
            }
            let calls = std::cell::Cell::new(0);
            let x = poly::find_root(
                |t| {
                    calls.set(calls.get() + 1);
                    f(t)
                },
                a,
                fa,
                b,
                fb,
            );
            let mut best = f64::INFINITY;
            for r in roots(&p, &q(0.0), &q(1.0)) {
                best = best.min((r * (q(b) - a) + a).off(x));
            }
            // Steps of rounding that the root itself is wide.
            let wide = EPS * (a.abs() + b.abs());
            let y = f(x).abs();
            let size = g[..4].iter().fold(0.0f64, |s, x| s.max(x.abs()));
            Some(Got {
                score: best / wide,
                abs: best,
                bad: best > 16.0 * wide && y > 64.0 * EPS * size,
                note: format!("value {:.1e} of the size, {} calls", y / size, calls.get()),
                ..Got::default()
            })
        },
    );
}
