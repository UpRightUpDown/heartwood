//! Box trees, exact predicates, meshes, and cuts of free-form sheets.

use crate::big::*;
use crate::maths::p3;
use crate::search::*;
use crate::shape::*;
use crate::solids::case;
use crate::splines::sheet;
use heartwood::bvh::{Bvh, Ray, Tree};
use heartwood::geom::{Curve, Surface};
use heartwood::intersect::{SurfacePair, intersect_surfaces};
use heartwood::math::vec::vec2;
use heartwood::math::{Aabb, Vec3};
use heartwood::mesh::triangulate::orient2d;
use heartwood::mesh::{MeshOptions, mesh};
use std::cell::Cell;
use std::collections::HashSet;

pub fn trees() {
    climb(
        "orient2d",
        |r| {
            let k = r.size(-3.0, 7.0);
            let (a, b) = (
                [k * r.range(-1.0, 1.0), k * r.range(-1.0, 1.0)],
                [k * r.range(-1.0, 1.0), k * r.range(-1.0, 1.0)],
            );
            let t = r.range(-1.0, 2.0);
            let mut g =
                vec![a[0], a[1], b[0], b[1], a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            for x in &mut g {
                if r.upto(3) == 0 {
                    *x = f64::from_bits(x.to_bits() + r.upto(3) as u64)
                }
            }
            g
        },
        |g| {
            if g.iter().any(|x| x.abs() > 1e8 || (*x != 0.0 && x.abs() < 1e-100)) {
                return None;
            }
            let p = [vec2(g[0], g[1]), vec2(g[2], g[3]), vec2(g[4], g[5])];
            let got = orient2d(p[0], p[1], p[2]);
            let want = (q(g[0]) - g[4]) * (q(g[3]) - g[5]) - (q(g[1]) - g[5]) * (q(g[2]) - g[4]);
            let s = want.sign();
            let bad = s
                != if got > 0.0 {
                    1
                } else if got < 0.0 {
                    -1
                } else {
                    0
                };
            // Aim at values near zero.
            let size = ((q(g[0]) - g[4]) * (q(g[3]) - g[5])).abs().f() + 1e-300;
            Some(Got {
                score: -(want.f().abs() / size).max(1e-40).log10() + if bad { 1e3 } else { 0.0 },
                bad,
                note: format!("{got:e} for {:e}", want.f()),
                ..Got::default()
            })
        },
    );
    let boxes = |r: &mut Rng| {
        let k = r.size(-2.0, 6.0);
        let far = if r.upto(2) == 0 { 0.0 } else { r.size(0.0, 6.9) };
        let o = [0; 3].map(|_| far * r.range(-1.0, 1.0));
        let mut g = vec![];
        for _ in 0..20 {
            let c: Vec<f64> = (0..3).map(|i| o[i] + k * r.range(-1.0, 1.0)).collect();
            let h: Vec<f64> =
                (0..3).map(|_| if r.upto(3) == 0 { 0.0 } else { k * r.size(-6.0, 0.0) }).collect();
            g.extend(c);
            g.extend(h);
        }
        // A line through a corner or an edge of the first box, or anywhere.
        let c: Vec<f64> = (0..3).map(|i| g[i] + g[i + 3] * [-1.0, 0.0, 1.0][r.upto(3)]).collect();
        let d = r.dir();
        let t = k * r.range(0.0, 3.0);
        g.extend((0..3).map(|i| c[i] - d[i] * t));
        g.extend(d);
        g
    };
    climb("Ray::enter, Tree and Bvh along a ray and near a point", boxes, |g| {
        if g.iter().any(|x| x.abs() > 1e7) {
            return None;
        }
        let items: Vec<(Aabb, u32)> = g[..120]
            .chunks_exact(6)
            .enumerate()
            .map(|(i, c)| {
                let h = Vec3::new(c[3].abs(), c[4].abs(), c[5].abs());
                (Aabb { min: p3(c) - h, max: p3(c) + h }, i as u32)
            })
            .collect();
        let (o, d) = (p3(&g[120..]), p3(&g[123..]).try_unit()?);
        let ray = Ray::new(o, d, 1e-7);
        let (tree, bvh) = (Tree::new(&items), Bvh::new(items.clone()));
        let far = Cell::new(f64::INFINITY);
        let mut seen: [HashSet<u32>; 4] = Default::default();
        tree.visit(
            |s| heartwood::bvh::NearRay::new(&tree, &ray).test(s),
            |i| {
                seen[0].insert(i);
            },
        );
        bvh.visit_nearest(
            |b| ray.enter(b),
            &far,
            |i| {
                seen[1].insert(i);
            },
        );
        // Everything within reach of a point.
        let p = o + d;
        let limit = 0.3 * items[0].0.dist2(p) + 1e-9;
        tree.near(p, &Cell::new(limit), |i| {
            seen[2].insert(i);
        });
        bvh.visit_nearest(
            |b| b.dist2(p),
            &Cell::new(limit),
            |i| {
                seen[3].insert(i);
            },
        );
        let mut lost = (0.0f64, "");
        let mut meets = 0;
        for (b, i) in &items {
            // The exact stretch of the ray in the box as it is, without the room.
            let (mut t0, mut t1) = (q(0.0), q(1e9));
            for k in 0..3 {
                if d[k] == 0.0 {
                    if o[k] < b.min[k] || o[k] > b.max[k] {
                        t1 = q(-1.0)
                    }
                    continue;
                }
                let (x, y) = ((q(b.min[k]) - o[k]) / d[k], (q(b.max[k]) - o[k]) / d[k]);
                t0 = t0.max(x.clone().min(y.clone()));
                t1 = t1.min(x.max(y));
            }
            if t0 <= t1 {
                meets += 1;
                for (k, name) in [(0, "tree along a ray"), (1, "Bvh along a ray")] {
                    if !seen[k].contains(i) {
                        lost = (1.0, name)
                    }
                }
            }
            let gap = (0..3).fold(q(0.0), |s, k| {
                s + (q(b.min[k]) - p[k]).max(q(p[k]) - b.max[k]).max(q(0.0)).sq()
            });
            if gap < q(limit) * (1.0 - 1e-12) {
                for (k, name) in [(2, "tree near a point"), (3, "Bvh near a point")] {
                    if !seen[k].contains(i) {
                        lost = (1.0, name)
                    }
                }
            }
        }
        Some(Got {
            score: lost.0,
            bad: lost.0 > 0.0,
            loose: seen[0].len() as f64 / (meets as f64).max(1.0),
            note: lost.1.into(),
            ..Got::default()
        })
    });
}

pub fn meshes() {
    let draw = |r: &mut Rng| {
        // The numbers of a pair of solids, and the height of a chord.
        let mut g = crate::solids::draw_case(r);
        g.push(r.size(-4.0, -1.0));
        g
    };
    climb("mesh: height over the surface, and whether it is closed", draw, |g| {
        let c = case(g)?;
        if !(1e-5..0.5).contains(&g[31]) {
            return None;
        }
        let chord = g[31] * c.size;
        let m = mesh(&c.body, &MeshOptions { chord, angle: 0.5 });
        let exact: Vec<(_, Exact)> =
            c.body.faces().map(|f| (f.0, Exact::new(&f.1.surface))).collect();
        let mut worst = (0.0f64, String::new());
        let mut corner = 0.0f64;
        for (t, f) in m.triangles.iter().zip(&m.face_of_triangle) {
            let e = &exact.iter().find(|e| e.0 == *f)?.1;
            let p = t.map(|i| p3(&m.positions[i as usize]));
            for x in p {
                corner = corner.max(e.dist(&v(x)).abs().f())
            }
            for w in [[0.34, 0.33, 0.33], [0.5, 0.5, 0.0], [0.0, 0.5, 0.5], [0.5, 0.0, 0.5]] {
                let x = p[0] * w[0] + p[1] * w[1] + p[2] * w[2];
                // Any 53 digits would do for a height.
                let d = c.body.face(*f).surface.dist(x).abs();
                if d > worst.0 {
                    worst = (d, format!("{:?} of {}", f, NAMES[e.kind]))
                }
            }
        }
        let closed = m.is_closed();
        // The volume between the mesh and the body is at most area times height.
        let (v0, v1) = (heartwood::mass::mass(&c.body), m.volume());
        let far = (v0.volume - v1).abs() / (v0.area * chord);
        let over = worst.0 / chord;
        let bad = over > 1.0 + 1e-6 || corner > 1e-6 || !closed || far > 1.0;
        Some(Got {
            score: over + if closed { 0.0 } else { 100.0 },
            abs: worst.0,
            rel: far,
            bad,
            loose: over,
            note: format!(
                "{} , corners off by {corner:.1e}, closed {closed}, volume off by {far:.2} of area times height, {} bad faces, {} triangles",
                worst.1,
                m.bad_faces.len(),
                m.triangles.len()
            ),
            ..Got::default()
        })
    });
}

/// Cuts of a sheet by surfaces with formulas.
pub fn sheets() {
    const N: usize = 18 + 324;
    for kind in 0..5 {
        climb(
            &format!("intersect_surfaces: free-form and {}", NAMES[kind]),
            |r| {
                loop {
                    let mut g = crate::splines::draw_sheet(r, 4);
                    let Some(s) = sheet(&g, 4) else { continue };
                    let ((_, u), (_, w)) = s.s.domain();
                    let l = s.s.bounds().diagonal();
                    // A surface through a point of the sheet, often touching it.
                    let (x, y) = (u * r.unit(), w * r.unit());
                    let p = s.s.eval(x, y);
                    let mut h = draw_frame(r, 1.0);
                    h.extend(draw_sizes(r, kind, l.log10() - 1.0, l.log10() + 0.5));
                    let Some(t) = surface(kind, &h) else { continue };
                    let q0 = t.eval(vec2(r.range(0.0, 6.28), r.range(-1.4, 1.4)));
                    let mut m = heartwood::math::Transform::IDENTITY;
                    if r.upto(2) == 0 {
                        let (a, b) = (s.s.normal(x, y), t.normal(q0));
                        if b.cross(a).norm() > 1e-9 {
                            m = heartwood::math::Transform::rotate(
                                Vec3::ZERO,
                                b.cross(a),
                                b.angle(a) - r.size(-5.0, 0.0),
                            )
                        }
                    }
                    let mut f = *t.transformed(&m).0.frame();
                    f.o = f.o
                        + (p - m.point(q0))
                        + s.s.normal(x, y) * (l * r.size(-9.0, -1.0) * r.sign());
                    h.splice(0..9, [f.o, f.z, f.x].iter().flat_map(|p| [p.x, p.y, p.z]));
                    g.extend(h);
                    return g;
                }
            },
            |g| {
                let s = sheet(g, 4)?;
                let a = Surface::nurbs(&s.s).ok()?;
                let b = surface(kind, &g[N..])?;
                let f = a.free()?;
                let region = f.bbox();
                let e = Exact::new(&b);
                let l = region.diagonal();
                if !(1e-2..1e5).contains(&l) {
                    return None;
                }
                let SurfacePair::Meets { curves, .. } = intersect_surfaces(&a, &b, &region, 1e-7)
                else {
                    return Some(Got {
                        loose: 1e-9,
                        note: "refused or the same".into(),
                        ..Got::default()
                    });
                };
                let mut off = 0.0f64;
                let mut note = String::new();
                let mut line: Vec<Vec3> = vec![];
                for c in &curves {
                    for i in 0..=60 {
                        let t = c.t0 + (c.t1 - c.t0) * i as f64 / 60.0;
                        let p = c.curve.eval(t);
                        let d = b.dist(p).abs().max(f.near(p).0.abs());
                        if d > off {
                            off = d;
                            note = format!("{d:.1e} off at {t:e} of {:e}..{:e}", c.t0, c.t1)
                        }
                    }
                    if let Curve::Section(x) = &c.curve {
                        line.extend(x.nodes.iter().map(|n| n.p))
                    }
                }
                // Places where a parameter line of the sheet clearly changes sides.
                let ((u0, u1), (v0, v1)) = f.border();
                let mut lost = 0.0f64;
                for k in 0..9 {
                    let at = |t: f64| {
                        if k < 5 {
                            vec2(u0 + (u1 - u0) * (k as f64 + 0.37) / 5.0, v0 + (v1 - v0) * t)
                        } else {
                            vec2(u0 + (u1 - u0) * t, v0 + (v1 - v0) * (k as f64 - 4.63) / 4.0)
                        }
                    };
                    let h = |t: f64| b.dist(f.eval(at(t)));
                    let n = 40;
                    let y: Vec<f64> = (0..=n).map(|i| h(i as f64 / n as f64)).collect();
                    for i in 0..n {
                        if !(y[i] * y[i + 1] < 0.0) || y[i].abs().min(y[i + 1].abs()) < 1e-5 {
                            continue;
                        }
                        let t = heartwood::math::poly::find_root(
                            h,
                            i as f64 / n as f64,
                            y[i],
                            (i + 1) as f64 / n as f64,
                            y[i + 1],
                        );
                        let p = f.eval(at(t));
                        if h(t).abs() > 1e-9 || kind == 2 && (p - b.apex()?).dot(b.frame().z) < 0.0
                        {
                            continue;
                        }
                        if a.normal(p).cross(b.normal(p)).norm() < 1e-3 {
                            continue;
                        }
                        let mut best = f64::INFINITY;
                        for c in &curves {
                            let x = c.curve.project(p, c.t0);
                            best = best.min(c.curve.eval(x.clamp(c.t0, c.t1)).dist(p));
                            // The projection may settle in the wrong place, so look closer
                            // around the nearest of many points.
                            let at = |i: usize| c.t0 + (c.t1 - c.t0) * i as f64 / 600.0;
                            let i = (0..=600)
                                .min_by(|&i, &j| {
                                    c.curve
                                        .eval(at(i))
                                        .dist(p)
                                        .total_cmp(&c.curve.eval(at(j)).dist(p))
                                })
                                .unwrap();
                            let (mut x, mut y) = (at(i.saturating_sub(1)), at((i + 1).min(600)));
                            for _ in 0..60 {
                                let (m, n) = (x + (y - x) * 0.382, x + (y - x) * 0.618);
                                if c.curve.eval(m).dist(p) < c.curve.eval(n).dist(p) {
                                    y = n
                                } else {
                                    x = m
                                }
                            }
                            best = best.min(c.curve.eval(0.5 * (x + y)).dist(p));
                        }
                        if best > 1e-5 && best > lost {
                            lost = best;
                            note = format!(
                                "no curve at {p:?}, the nearest is {best:.1e} away, {} curves",
                                curves.len()
                            )
                        }
                    }
                }
                let _ = (&e, line.len());
                Some(Got {
                    score: off / 1e-7
                        + if lost > 0.0 { 1e6 * (1.0 + lost / l).min(10.0) } else { 0.0 },
                    abs: off,
                    bad: off > 1e-7 || lost > 0.0,
                    note,
                    ..Got::default()
                })
            },
        );
    }
}
