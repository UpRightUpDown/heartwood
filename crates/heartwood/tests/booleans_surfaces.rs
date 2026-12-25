//! Pairs of surfaces: every curve in which they pass through each other, once, and
//! nothing else.
//!
//! Each case notices a fault that somebody put into the code on purpose and that no
//! other test saw. `docs/research/break-booleans.md` lists them.

use heartwood::TOL;
use heartwood::audit::Rng;
use heartwood::convert::to_nurbs;
use heartwood::geom::Surface;
use heartwood::intersect::surfaces::line_quadric;
use heartwood::intersect::{SectionPiece, SurfacePair, intersect_surfaces};
use heartwood::math::{Aabb, Frame, Point, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use std::f64::consts::{PI, TAU};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// `plane`, `rod`, `cone`, `ball` and `ring`, each with a point, an axis and its sizes.
/// A `free` in front makes it a free-form surface that ends 5 from its middle.
fn read(text: &str) -> Surface {
    let (text, free) = match text.trim().strip_prefix("free ") {
        Some(t) => (t, true),
        None => (text.trim(), false),
    };
    let (name, rest) = text.split_once(' ').unwrap();
    let n: Vec<f64> = rest.split_whitespace().map(|w| w.parse().unwrap()).collect();
    let z = vec3(n[3], n[4], n[5]);
    let x = if z.x.abs() > 0.6 * z.norm() { Vec3::Y } else { Vec3::X };
    let f = Frame::from_zx(vec3(n[0], n[1], n[2]), z, x);
    if free {
        let low = f.at(f.o - f.z * 5.0);
        let b = match name {
            "plane" => {
                let corner = f.at(f.o - f.x * 5.0 - f.y * 5.0 - f.z * 10.0);
                block(&corner, vec3(10.0, 10.0, 10.0))
            }
            "rod" => cylinder(&low, n[6], 10.0),
            "cone" => cone(&f, n[6], n[6] + 5.0 * n[7].tan(), 5.0),
            "ball" => sphere(&f, n[6]),
            _ => torus(&f, n[6], n[7]),
        };
        let b = to_nurbs(&b).unwrap();
        let on = |s: &Surface| match name {
            "plane" => s.dist(f.o).abs() < 1e-9 && s.normal(f.o).dot(f.z) > 0.9,
            "rod" => s.dist(f.o + f.x * n[6]).abs() < 1e-9,
            "cone" => s.dist(f.o + f.z + f.x * (n[6] + n[7].tan())).abs() < 1e-9,
            _ => true,
        };
        return b.faces().map(|x| x.1.surface.clone()).find(on).unwrap();
    }
    match name {
        "plane" => Surface::Plane(f),
        "rod" => Surface::Cylinder { f, r: n[6] },
        "cone" => Surface::cone(f, n[6], n[7]),
        "ball" => Surface::Sphere { f, r: n[6] },
        "ring" => Surface::Torus { f, major: n[6], minor: n[7] },
        _ => panic!("no surface is called {name}"),
    }
}

/// Whether a point is not at the border of a free-form surface, or beyond it.
fn within(text: &str, p: Point) -> bool {
    let Some(text) = text.trim().strip_prefix("free ") else { return true };
    let l = read(text).frame().to_local(p);
    match text.split_once(' ').unwrap().0 {
        "plane" => l.x.abs().max(l.y.abs()) < 4.999,
        "rod" => l.z.abs() < 4.999,
        "cone" => l.z > 0.001 && l.z < 4.999,
        _ => true,
    }
}

/// What the kernel says about two surfaces in a box.
fn meet(a: &Surface, b: &Surface, r: &Aabb) -> Result<(Vec<SectionPiece>, Vec<Point>), String> {
    match intersect_surfaces(a, b, r, 1e-7) {
        SurfacePair::Coincident(_) => Err("the same".into()),
        SurfacePair::Unknown => Err("not worked out".into()),
        SurfacePair::Meets { curves, singular } => Ok((curves.to_vec(), singular.to_vec())),
    }
}

fn nearest(c: &SectionPiece, p: Point) -> f64 {
    let t = c.curve.project(p, c.t0);
    let t = if c.closed { t } else { t.clamp(c.t0, c.t1) };
    c.curve.eval(t).dist(p)
}

/// Where the surfaces pass through each other inside `r`, from sign changes of the
/// distance along lines of constant parameters on `a`.
fn crossings(a: &Surface, b: &Surface, r: &Aabb) -> Vec<Point> {
    let c = r.center();
    let half = 0.5 * r.size().max_elem();
    let far = c.dist(a.frame().o) + 2.0 * half;
    let (u, v) = match a {
        Surface::Plane(_) => ((-far, far), (-far, far)),
        Surface::Cylinder { .. } => ((0.0, TAU), (-far, far)),
        Surface::Cone { r, sin, .. } => {
            let tip = -r / sin;
            ((0.0, TAU), if *sin > 0.0 { (tip, tip + 2.0 * far) } else { (tip - 2.0 * far, tip) })
        }
        Surface::Sphere { .. } => ((0.0, TAU), (-0.5 * PI, 0.5 * PI)),
        Surface::Torus { major, minor, .. } if major.abs() < *minor => {
            let half = (-major / minor).acos();
            ((0.0, TAU), (-half, half))
        }
        Surface::Torus { .. } => ((0.0, TAU), (-PI, PI)),
        Surface::Nurbs(s) => s.surface().domain(),
    };
    let n = 24;
    let at = |(lo, hi): (f64, f64), k: f64| lo + (hi - lo) * k;
    let mut out = Vec::new();
    for along_v in [false, true] {
        for i in 0..n {
            let fixed = (i as f64 + 0.4137) / n as f64;
            let eval = |k: f64| {
                if along_v {
                    a.eval(vec2(at(u, fixed), at(v, k)))
                } else {
                    a.eval(vec2(at(u, k), at(v, fixed)))
                }
            };
            let g = |k: f64| b.dist(eval(k));
            for j in 0..n {
                let (mut lo, mut hi) = (j as f64 / n as f64, (j + 1) as f64 / n as f64);
                let up = g(lo) > 0.0;
                if up == (g(hi) > 0.0) {
                    continue;
                }
                for _ in 0..50 {
                    let m = 0.5 * (lo + hi);
                    if (g(m) > 0.0) == up { lo = m } else { hi = m }
                }
                let p = eval(lo);
                // Not a jump of the distance, and not where they nearly touch.
                if r.contains(p)
                    && b.dist(p).abs() < 1e-9
                    && a.normal(p).cross(b.normal(p)).norm() > 0.01
                {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// `half size of the box | surface | surface | curves and singular points`, the last only
/// where they are known, and maybe `at x y z` behind the size for the middle of the box.
fn judge(text: &str) -> Result<(), String> {
    let p: Vec<&str> = text.split('|').map(str::trim).collect();
    let (p1, p2) = (p[1], p[2]);
    let (a, b) = (read(p1), read(p2));
    let mut box_ = p[0].split(" at ");
    let half: f64 = box_.next().unwrap().trim().parse().unwrap();
    let mid = box_.next().map_or(Vec3::ZERO, |t| {
        let n: Vec<f64> = t.split_whitespace().map(|w| w.parse().unwrap()).collect();
        vec3(n[0], n[1], n[2])
    });
    let r = Aabb { min: mid - Vec3::splat(half), max: mid + Vec3::splat(half) };
    let mut lengths = Vec::new();
    for (x, y) in [(&a, &b), (&b, &a)] {
        let (curves, singular) = meet(x, y, &r)?;
        let tips = [&a, &b].map(|s| s.apex().unwrap_or(Vec3::splat(1e9)));
        for p in crossings(x, y, &r) {
            if !within(p1, p) || !within(p2, p) || tips.iter().any(|t| t.dist(p) < 1e-6) {
                continue;
            }
            let off = curves.iter().map(|c| nearest(c, p)).fold(f64::INFINITY, f64::min);
            if off > 1e-6 {
                return Err(format!("{p:?} is missed by {off:e}"));
            }
        }
        let (mut length, mut room) = (0.0, 1e-3);
        for (k, c) in curves.iter().enumerate() {
            let n = 120;
            let at = |i: usize| c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / n as f64);
            for i in 0..=n {
                let p = at(i);
                let off = x.dist(p).abs().max(y.dist(p).abs());
                if !(off <= 1.1e-7) {
                    return Err(format!("{p:?} is {off:e} off"));
                }
                if i > 0 {
                    let step = p.dist(at(i - 1));
                    let inside = [p, at(i - 1)].map(|p| r.contains(p));
                    // Where the curve crosses the border of the box, a step is not known.
                    match inside {
                        [true, true] => length += step,
                        [false, false] => {}
                        _ => room += step,
                    }
                }
                if i % 12 == 7 && r.contains(p) {
                    let twice =
                        curves.iter().enumerate().filter(|(j, d)| *j != k && nearest(d, p) < 1e-7);
                    if twice.count() > 0 && x.normal(p).cross(y.normal(p)).norm() > 0.01 {
                        return Err(format!("two curves at {p:?}"));
                    }
                }
            }
            if c.closed && at(0).dist(at(n)) > 1e-7 {
                return Err(format!("a closed curve ends {:e} from its start", at(0).dist(at(n))));
            }
        }
        lengths.push((length, room));
        for &p in &singular {
            let off = x.dist(p).abs().max(y.dist(p).abs());
            if !(off <= 2e-7) {
                return Err(format!("the singular point {p:?} is {off:e} off"));
            }
        }
        // How many curves come into the box, and how many places where they meet or end.
        if let Some(want) = p.get(3) {
            let inside = |c: &&SectionPiece| {
                (0..=60).any(|i| r.contains(c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / 60.0)))
            };
            let places = singular.iter().filter(|p| r.contains(**p)).count();
            let got = format!("{} {places}", curves.iter().filter(inside).count());
            if got != *want {
                return Err(format!("{got} curves and singular points, not {want}"));
            }
        }
    }
    if (lengths[0].0 - lengths[1].0).abs() > lengths[0].1 + lengths[1].1 {
        return Err(format!("lengths {lengths:?} by the order"));
    }
    Ok(())
}

fn fault(text: &str) -> Option<String> {
    catch_unwind(AssertUnwindSafe(|| judge(text))).unwrap_or_else(|_| Err("a panic".into())).err()
}

const CASES: &str = "
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 -1 2 0 -1 | 0 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 1 2 0 -1 | 1 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 0 2 0 -1 | 0 1
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 -2 0.3 0 1 | 0 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 2 0.3 0 1 | 1 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 -1 2.00001 0 -1 | 0 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 -1 1.99999 0 -1 | 0 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 1 2.00001 0 -1 | 1 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 1 1.99999 0 -1 | 1 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 -1 2.0000000001 0 -1 | 0 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 1 2.0000000001 0 -1 | 1 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 1 0 0 1 0 0 | 1 0
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 0 1 0 0 | 2 1
5 | cone 0 0 0 0 0 1 0 0.4636476090008061 | plane 0 0 0 0 1 3 | 0 1
5 | ball 0 0 0 0 0 1 2 | ball 0 0 3.99999995 0 0 1 2 | 0 0
5 | ball 0 0 0 0 0 1 2 | ball 0 0 3.9999 0 0 1 2 | 1 0
5 | ball 0 0 0 0 0 1 2 | ball 0 0 1.00000005 0 0 1 1 | 0 0
5 | ball 0 0 0 0 0 1 2 | ball 0 0 1.0001 0 0 1 1 | 1 0
5 | ball 0 0 0 0 0 1 2 | ring 0 0 0 0 0 1 3.99999995 2 | 0 0
5 | ball 0 0 0 0 0 1 2 | rod 0 0 0 0 0 1 1.99999995 | 0 0
5 | ball 0 0 0 0 0 1 2 | rod 0 0 0 0 0 1 1.9999 | 2 0
5 | ball 0 0 0 0 0 1 2 | cone 0 0 2 0 0 1 0 0.5 | 0 1
5 | ball 0 0 0 0 0 1 2 | cone 0 0 -2 0 0 1 0 0.5 | 1 1
5 | ball 0 0 0 0 0 1 2 | cone 0 0 0 0 0 1 0 0.5 | 1 0
5 | cone 0 0 0 0 0 1 0 0.5 | cone 0 0 1 0 0 -1 0 0.7 | 1 0
5 | cone 0 0 0 0 0 1 0 0.5 | cone 0 0 0 0 0 1 0 0.7 | 0 1
5 | cone 0 0 0 0 0 1 0 0.5 | cone 0 0 0 0 0 -1 0 0.7 | 0 1
5 | cone 0 0 0 0 0 1 0 0.5 | cone 0 0 1 0 0 1 0 0.7 | 1 0
5 | cone 0 0 0 0 0 1 0 0.5 | cone 0 0 1 0 0 1 0 0.3 | 0 0
5 | rod 0 0 0 0 0 1 1 | cone 1 0 0 1 0 0 0 0.5 | 0 1
5 | rod 0 0 0 0 0 1 1 | cone 1 0 0 -1 0 0 0 0.5 | 1 1
5 | rod 0 0 0 0 0 1 1 | rod 0 0 0 1 0 0 1 | 2 2
5 | rod 0 0 0 0 0 1 1 | rod 0 0 0 1 0 0 2 | 2 0
5 | rod 0 0 0 0 0 1 1 | rod 0 1 0 1 0 0 2 | 2 1
5 | rod 0 0 0 0 0 1 1 | rod 0 0 0 1 2 0 1 | 2 2
9 | ring 0 0 0 0 0 1 2 3 | plane 0 0 0 1 0 0 | 2 2
9 | ring 0 0 0 0 0 1 2 3 | plane 0 0 0 1 2 0 | 2 2
9 | ring 0 0 0 0 0 1 -2 3 | plane 0 0 0 1 0 0 | 2 2
9 | ring 0 0 0 0 0 1 3 1 | plane 0 0 0 1 0 0 | 2 0
9 | ring 0 0 0 0 0 1 3 1 | ball 3 0 0 0 0 1 1 | 0 0
9 | ring 0 0 0 0 0 1 3 1 | ball 3 0 0 0 0 1 1.00000001 | 0 0
9 | ring 0 0 0 0 0 1 3 1 | rod 3 0 0 0 1 0 1 | 2 2
9 | ring 0 0 0 0 0 1 3 1 | plane 2 0 0 1 0 0 | 2 1
9 | ring 0 0 0 0 0 1 3 1 | plane 4 0 0 1 0 0 | 0 0
9 | ring 0 0 0 0 0 1 3 1 | plane 0 0 1 0 0 1 | 0 0
9 | ring 0 0 0 0 0 1 3 1 | rod 0 0 0 1 0 0 1 | 8 4
9 | ring 0 0 0 0 0 1 3 1 | cone 0 0 0 1 0 0 0 0.5
9 | ring 0 0 0 0 0 1 3 1 | cone 0 0 0 1 0 0 0 1.2
9 | ring 0 0 0 0 0 1 3 1 | cone 0 0 -4 0 1 1 0 1
9 | ring 0 0 0 0 0 1 2 3 | ball 1 0 2 0 0 1 1
9 | ring 0 0 0 0 0 1 -2 3 | rod 0.3 0 0 0 1 0 0.5
0.5 at 30 0 0 | rod 0 0 0 1 0 0 1 | plane 0 0 0.5 0 0 1
0.5 at 30 0 1 | rod 0 0 0 1 0 0 1 | plane 0 0 0.5 0.01 0 1
2 at 30 0 0 | rod 0 0 0 1 0 0 1 | plane 0 0 0.5 0.01 0 1
2 at 300 0 0 | rod 0 0 0 1 0 0 1 | rod 300 0 0 0 1 0 0.5 | 2 0
2 at 300 0 0 | rod 0 0 0 1 0 0 1 | cone 300 0 -5 0 0 1 0 0.2
5 | rod 0 0 0 0 0 1 1 | plane 0.3 0 0 1 0 0.019
5 | rod 0 0 0 0 0 1 1 | plane 0.3 0 0 1 0 0.021
5 | rod 0 0 0 0 0 1 1 | plane 0.9 0 0 1 0 0.1
5 | rod 0 0 0 0 0 1 1 | plane 0.99 0 0 1 0 0.001
2 | free plane 0 0 0 1 0 0 | ring 0 0 0 0 0 1 1 2
4 | free plane 0 0 0 1 0 0 | ring 0 0 0 0 0 1 1 2
1 at 1 0 0 | free plane 0 0 1 0 0 1 | free cone 2 -1 -2 -1 0 1 0 0.9
1 | free cone 0 0 1 0 1 0 0 0.0875 | plane 0 0 1 0 0 1
1 | ring 0 1 -2 0 0 1 3 1 | cone 0 0 0 0 0 1 1 -0.7
1 | ring 2 0 0 1 0 0 -1 3 | rod 0 0 0 0 0 1 1
2 at 0 0 1 | rod 2 0 1 0 1 0 2 | ring 0 0 0 0 0 -1 2 3
";

#[test]
fn surfaces_meet_where_they_should() {
    let bad: Vec<String> = CASES
        .lines()
        .filter(|l| !l.is_empty())
        .filter_map(|l| Some(format!("{l}\n    {}", fault(l)?)))
        .collect();
    assert!(bad.is_empty(), "{} wrong\n{}", bad.len(), bad.join("\n"));
}

/// A surface that dents a ring by next to nothing leaves one tiny loop, wherever that is
/// and however the search cuts the ring into cells. One that stays clear leaves none.
#[test]
fn tiny_dents_in_a_ring() {
    let mut r = Rng::new(5);
    let f = Frame::from_zx(vec3(0.3, -0.2, 0.5), vec3(0.2, -0.4, 0.9), Vec3::X);
    let ring = Surface::Torus { f, major: 5.0, minor: 1.5 };
    let all = Aabb { min: Vec3::splat(-20.0), max: Vec3::splat(20.0) };
    for i in 0..120 {
        // On the outside of the ring, where it is round in both directions.
        let (u, v) = (TAU * r.unit(), 2.0 * (r.unit() - 0.5));
        let (p, n) = (ring.eval(vec2(u, v)), ring.normal(ring.eval(vec2(u, v))));
        let along = n.any_perp();
        let turn = TAU * r.unit();
        let z = along * turn.cos() + n.cross(along) * turn.sin();
        let q = 0.3 + r.unit();
        let deep = [1e-2, 1e-3, 1e-4, 1e-5, 1e-6][i % 5];
        for (deep, want) in [(deep, 1), (-deep, 0)] {
            let o = p + n * (q - deep);
            let others = [
                Surface::Cylinder { f: Frame::from_z(o, z), r: q },
                Surface::Torus { f: Frame::from_z(o + n * 2.0, z.cross(n)), major: 2.0, minor: q },
            ];
            for other in others {
                for (a, b) in [(&ring, &other), (&other, &ring)] {
                    let (curves, singular) = meet(a, b, &all).unwrap();
                    // The second ring may reach the first one elsewhere, too.
                    let near = |c: &&SectionPiece| nearest(c, p) < 10.0 * deep.abs().sqrt();
                    let here: Vec<_> = curves.iter().filter(near).collect();
                    assert_eq!(here.len(), want, "{i}: {deep:e} deep, {other:?}");
                    assert!(singular.iter().all(|x| x.dist(p) > 0.01));
                    for c in here {
                        assert!(c.closed);
                        for k in 0..40 {
                            let x = c.curve.eval(c.t0 + (c.t1 - c.t0) * k as f64 / 40.0);
                            assert!(a.dist(x).abs().max(b.dist(x).abs()) < 1e-9);
                            assert!(x.dist(p) < 10.0 * deep.sqrt());
                        }
                    }
                }
            }
        }
    }
}

/// `line_quadric` measures from the tip of a cone. That of a slender one is so far away
/// that the squares of its distance have no digits left for the wall: at a half angle of
/// 1e-5 the hits are 2e-6 off, and at 5e-8 they are 0.02 off. `query::contains` is then
/// wrong for 596 of 4,992 points in and around a cone with the radii 2 and 1.9999998.
#[test]
#[ignore = "a line meets a slender cone up to 0.02 beside its wall"]
fn lines_through_slender_cones() {
    for half in [1e-3, 1e-5, 5e-8] {
        let s = Surface::cone(Frame::WORLD, 2.0, -half);
        for i in 0..50 {
            let z = 0.08 * i as f64;
            let o = vec3(-5.0, 0.3, z);
            let hits = line_quadric(o, Vec3::X, &s);
            let r: f64 = 2.0 - z * half;
            let want = (r * r - 0.09).sqrt();
            assert_eq!(hits.len(), 2, "{half:e} at {z}");
            for (t, x) in hits.iter().zip([-want, want]) {
                assert!((t - 5.0 - x).abs() < TOL, "{half:e} at {z}: off by {:e}", t - 5.0 - x);
            }
        }
    }
}
