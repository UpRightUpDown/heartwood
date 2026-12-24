//! Free-form surfaces that touch others, or nearly do.

use heartwood::audit::{audit_body, audit_boolean};
use heartwood::boolean::{Op, boolean};
use heartwood::convert::to_nurbs;
use heartwood::geom::Surface;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::intersect::{SectionPiece, SurfacePair, intersect_surfaces};
use heartwood::mass::volume;
use heartwood::math::{Aabb, Frame, Point, Transform, Vec3, vec::vec3};
use heartwood::primitives::block_between;
use heartwood::topo::check::check;

const TOL: f64 = 1e-7;

/// The sheet `z = sum of c x^i y^j` over the square [-1, 1]^2, given as
/// `(i, j, c)` and made `size` times larger.
fn graph(terms: &[(usize, usize, f64)], size: f64) -> NurbsSurface {
    let n = terms.iter().map(|t| t.0.max(t.1)).max().unwrap().max(1);
    // Bernstein coefficients of a power of `2 t - 1`.
    let power = |k: usize| -> Vec<f64> {
        let choose =
            |n: usize, k: usize| (0..k).fold(1.0, |r, i| r * (n - i) as f64 / (i + 1) as f64);
        let part = |i: usize, j: usize| {
            let sign = if (k - j) % 2 == 1 { -1.0 } else { 1.0 };
            sign * choose(k, j) * choose(n - k, i - j) / choose(n, i)
        };
        (0..=n)
            .map(|i| (0..=k.min(i)).filter(|j| i - j <= n - k).map(|j| part(i, j)).sum())
            .collect()
    };
    let p: Vec<Vec<f64>> = (0..=n).map(power).collect();
    let point = |m: usize| {
        let (i, j) = (m % (n + 1), m / (n + 1));
        let z = terms.iter().map(|&(k, l, c)| c * p[k][i] * p[l][j]).sum();
        vec3(p[1][i], p[1][j], z) * size
    };
    let knots = [vec![0.0; n + 1], vec![1.0; n + 1]].concat();
    let points = (0..(n + 1) * (n + 1)).map(point).collect();
    NurbsSurface::new(n, n, knots.clone(), knots, points, None).unwrap()
}

fn sheet(s: &NurbsSurface) -> Surface {
    Surface::nurbs(s).unwrap()
}

/// The plane z = 0, as a plane and as a free-form surface.
fn planes(size: f64) -> [Surface; 2] {
    let f = Frame::from_z(Point::ZERO, Vec3::Z);
    let r = (-1.5 * size, 1.5 * size);
    [Surface::Plane(f), sheet(&NurbsSurface::plane_patch(&f, r, r).unwrap())]
}

fn cube(size: f64) -> Aabb {
    Aabb { min: Vec3::splat(-size), max: Vec3::splat(size) }
}

/// The curves end where the surfaces touch, and there the normals say nothing
/// about the way on.
#[test]
fn curves_are_exact_next_to_the_place_where_the_surfaces_touch() {
    let turn = Transform::rotate(vec3(1.0, 2.0, 0.0), vec3(1.0, 0.4, 0.3), 0.6);
    // Each with the number of curves.
    let shapes: [(usize, &[(usize, usize, f64)]); 3] = [
        (5, &[(2, 0, 1e-2), (0, 2, -1e-2), (3, 0, 0.3), (1, 2, -0.9)]),
        (4, &[(2, 0, 1e-2), (0, 2, -1e-2), (4, 0, 0.3), (0, 4, -0.4)]),
        (3, &[(2, 0, 0.3), (0, 2, -0.2), (0, 3, 0.4), (1, 1, 0.1)]),
    ];
    for (count, terms) in shapes {
        for size in [1.0, 100.0] {
            let a = sheet(&graph(terms, size).transformed(&turn));
            for b in planes(size) {
                let b = b.transformed(&turn).0;
                let SurfacePair::Meets { curves, singular } =
                    intersect_surfaces(&a, &b, &cube(9.0 * size), TOL)
                else {
                    panic!("{terms:?} at size {size}: no answer")
                };
                assert_eq!((curves.len(), singular.len()), (count, 1), "{terms:?} at size {size}");
                for c in &curves {
                    let len = c.t1 - c.t0;
                    for i in 0..80 {
                        let x = 0.5 * len * 10f64.powf(-0.1 * i as f64);
                        for t in [c.t0 + x, c.t1 - x] {
                            let p = c.curve.eval(t);
                            let off = a.dist(p).abs().max(b.dist(p).abs());
                            assert!(
                                off < 0.02 * TOL,
                                "{terms:?} at size {size}: {off:e} off, {x:e} from an end"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// `z = c x^9` keeps close to the plane over most of its length. Where the
/// other end is farther off than the tolerance, the two are not the same.
#[test]
fn a_sheet_that_leaves_a_plane_slowly_is_not_the_plane() {
    let knots = [[0.0; 10], [1.0; 10]].concat();
    let region = Aabb { min: vec3(0.0, 0.0, -1e-3), max: vec3(1.0, 1.0, 1e-3) };
    for (c, same) in [(5e-8, true), (2e-7, false), (1e-6, false), (1e-5, false), (1e-4, false)] {
        let z = |i: usize| if i == 9 { c } else { 0.0 };
        let net =
            (0..20).map(|k| vec3((k % 10) as f64 / 9.0, (k / 10) as f64, z(k % 10))).collect();
        let s =
            NurbsSurface::new(9, 1, knots.clone(), vec![0.0, 0.0, 1.0, 1.0], net, None).unwrap();
        for b in planes(4.0) {
            let found = sheet(&s).coincides(&b, &region, TOL);
            assert_eq!(found, same.then_some(true), "{c:e} off at the far end");
        }
    }
}

/// The large face is one smooth piece, and the small one takes up only a tiny
/// part of it.
#[test]
fn a_tiny_box_joins_a_large_free_form_face() {
    let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(1.0, 2.0, 0.5), 0.7);
    let big =
        to_nurbs(&block_between(vec3(0.0, 0.0, 0.0), vec3(100.0, 100.0, 20.0)).transformed(&turn))
            .unwrap();
    for size in [1.0, 0.1] {
        let (o, d) = (vec3(37.3, 37.3, 20.0), Vec3::splat(size));
        let small = block_between(o, o + d).transformed(&turn);
        for small in [to_nurbs(&small).unwrap(), small] {
            for (a, b) in [(&big, &small), (&small, &big)] {
                let r = boolean(a, b, Op::Union).unwrap();
                check(&r, 1e-6).unwrap();
                audit_body(&r).unwrap();
                audit_boolean(a, b, &r, |x, y| x || y, 100, 3).unwrap();
                assert!((volume(&r) - 2e5 - size.powi(3)).abs() < 1e-6);
            }
        }
    }
}

/// What two surfaces have in common: the curves, and the points where several of them meet.
fn meets(a: &Surface, b: &Surface, size: f64) -> (Vec<SectionPiece>, Vec<Point>) {
    match intersect_surfaces(a, b, &cube(9.0 * size), TOL) {
        SurfacePair::Meets { curves, singular } => (curves.into_vec(), singular.to_vec()),
        x => panic!("no answer but {x:?}"),
    }
}

/// `z = (x^2 + y^2) ((x - a)^2 + (y - b)^2 - r^2)` touches the plane at the
/// origin and passes through it in a small circle around `(a, b)`.
#[test]
fn a_loop_beside_a_touching_point_is_found() {
    for (a, b, r) in [(0.046, 0.019, 0.015), (0.13, 0.053, 0.084), (0.1, 0.0, 0.01)] {
        let around: [(usize, usize, f64); 5] =
            [(2, 0, 1.0), (1, 0, -2.0 * a), (0, 2, 1.0), (0, 1, -2.0 * b), (0, 0, a * a + b * b - r * r)];
        let mut terms = Vec::new();
        for (i, j) in [(2, 0), (0, 2)] {
            terms.extend(around.iter().map(|&(k, l, c)| (i + k, j + l, c)));
        }
        let s = sheet(&graph(&terms, 20.0));
        for plane in planes(20.0) {
            let (curves, singular) = meets(&s, &plane, 20.0);
            assert_eq!((curves.len(), singular.len()), (1, 0), "a circle of {r} at ({a}, {b})");
            let c = &curves[0];
            assert!(c.closed);
            for i in 0..50 {
                let p = c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / 50.0);
                let off = p.dist(vec3(a, b, 0.0) * 20.0) - 20.0 * r;
                assert!(off.abs() < 1e-2 * r, "{off:e} off a circle of {r} at ({a}, {b})");
            }
        }
    }
}

/// `z = 0.3 x^4 + c y^2 - 0.4 y^4` touches the plane at the origin from above. It
/// passes through it along two branches that come no closer than `sqrt(c / 0.4)`.
#[test]
fn branches_beside_a_touching_point_stay_apart() {
    for (size, c) in [(1.0, 0.01), (20.0, 0.0167), (20.0, 1e-3)] {
        let s = sheet(&graph(&[(4, 0, 0.3), (0, 2, c), (0, 4, -0.4)], size));
        for plane in planes(size) {
            let (curves, singular) = meets(&s, &plane, size);
            assert_eq!((curves.len(), singular.len()), (2, 0), "c = {c} at size {size}");
            for k in &curves {
                let at = |i: usize| k.curve.eval(k.t0 + (k.t1 - k.t0) * i as f64 / 200.0);
                let least = (0..=200).map(|i| at(i).norm()).fold(f64::INFINITY, f64::min);
                let want = size * (c / 0.4).sqrt();
                assert!((least - want).abs() < 1e-3 * want, "{least} and not {want} from the origin");
            }
        }
    }
}

/// `e^x cos y - x - 1` is a saddle all over, and still has two places where it
/// crosses zero without a slope: at `y = 0` and at `y = 2 pi`.
#[test]
fn a_sheet_that_is_a_saddle_all_over_crosses_a_plane_twice() {
    let (n, m) = (31, 121);
    let grid: Vec<Point> = (0..n * m)
        .map(|k| {
            let x = 2.0 * (k % n) as f64 / (n - 1) as f64 - 1.0;
            let y = 8.0 * (k / n) as f64 / (m - 1) as f64 - 1.0;
            vec3(x, y, x.exp() * y.cos() - x - 1.0)
        })
        .collect();
    let s = sheet(&NurbsSurface::interpolate_grid(&grid, n, 5, 5).unwrap());
    for plane in planes(8.0) {
        let (curves, singular) = meets(&s, &plane, 8.0);
        assert_eq!((curves.len(), singular.len()), (8, 2));
        for y in [0.0, std::f64::consts::TAU] {
            let off = singular.iter().map(|p| p.dist(vec3(0.0, y, 0.0))).fold(f64::INFINITY, f64::min);
            assert!(off < 1e-6, "no crossing at y = {y}, the nearest is {off:e} away");
        }
    }
}

/// `x^2 = y^3`, and two sheets that differ from it by less than the tolerance
/// next to the tip.
#[test]
fn a_cusp_is_a_point_where_two_curves_end() {
    let turn = Transform::rotate(vec3(1.0, 2.0, 0.0), vec3(1.0, 0.4, 0.3), 0.6);
    for (size, bow) in [(1.0, 0.0), (1.0, 1e-5), (100.0, 1e-8), (100.0, -1e-8)] {
        let s = graph(&[(2, 0, 0.5), (0, 3, -0.5), (0, 2, bow)], size);
        let s = sheet(&s.transformed(&turn));
        for plane in planes(size) {
            let (curves, singular) = meets(&s, &plane.transformed(&turn).0, size);
            assert_eq!((curves.len(), singular.len()), (2, 1), "bow {bow} at size {size}");
            // The curves used to creep around the tip in 120,000 steps.
            for c in &curves {
                let mut cuts = Default::default();
                c.curve.smooth_cuts(c.t0, c.t1, &mut cuts);
                assert!(cuts.len() < 100, "{} pieces, bow {bow} at size {size}", cuts.len());
            }
        }
    }
}

/// Two sheets that touch along a wavy curve, `gap` times the tolerance apart
/// there. Below zero one goes through the other.
#[test]
fn sheets_that_touch_along_a_wavy_curve() {
    // The curve is x = w(y), and both sheets carry the same hill.
    let w = [(1, 0.35), (3, -0.5)];
    let hill = [(2, 0, 0.2), (1, 1, 0.15), (0, 2, -0.1), (2, 1, 0.1)];
    let lower = sheet(&graph(&hill, 1.0));
    for (gap, slope, count) in [
        (0.5, 0.0, 0),
        (2.0, 0.0, 0),
        (-0.5, 0.0, 0),
        (-2.0, 0.0, 2),
        (-1.5, 0.0, 2),
        // From one side to the other: a tongue with its tip in the middle.
        (0.0, 4.0, 1),
    ] {
        // (x - w)^2 + gap
        let mut terms = hill.to_vec();
        terms.extend([(2, 0, 1.0), (0, 0, gap * TOL), (0, 1, slope * TOL)]);
        for (i, a) in w {
            terms.push((1, i, -2.0 * a));
            terms.extend(w.iter().map(|&(j, b)| (0, i + j, a * b)));
        }
        let upper = sheet(&graph(&terms, 1.0));
        for (a, b) in [(&upper, &lower), (&lower, &upper)] {
            let (curves, singular) = meets(a, b, 1.0);
            let what = format!("gap {gap}, slope {slope}: {} curves, {} nodes", curves.len(), singular.len());
            // A tongue may be one curve that turns back, or two that end in a node.
            assert!(curves.len() == count + singular.len() && singular.len() <= count % 2, "{what}");
            for c in &curves {
                for i in 0..=200 {
                    let p = c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / 200.0);
                    let off = a.dist(p).abs().max(b.dist(p).abs());
                    assert!(off < TOL, "{what}: {off:e} off");
                }
            }
        }
    }
}

/// Two sheets meet in two curves that run side by side, `x = w(y) - h` and
/// `x = w(y) + h`. Every point of a curve lies on its own one of the two.
#[test]
fn a_curve_stays_on_its_own_branch() {
    let w = [(1, 0.5), (2, 0.45)];
    let hill = [(2, 0, 0.2), (1, 1, 0.15), (0, 2, -0.1), (2, 1, 0.1)];
    for h in [0.05, 0.003, 0.001] {
        // (x - w)^2 - h^2
        let mut terms = hill.to_vec();
        terms.extend([(2, 0, 1.0), (0, 0, -h * h)]);
        for (i, a) in w {
            terms.push((1, i, -2.0 * a));
            terms.extend(w.iter().map(|&(j, b)| (0, i + j, a * b)));
        }
        for (a, b) in [
            (sheet(&graph(&terms, 1.0)), sheet(&graph(&hill, 1.0))),
            (sheet(&graph(&terms[hill.len()..], 1.0)), Surface::Plane(Frame::from_z(Point::ZERO, Vec3::Z))),
        ] {
            for (a, b) in [(&a, &b), (&b, &a)] {
                let (curves, _) = meets(a, b, 1.0);
                assert_eq!(curves.len(), 2);
                for c in &curves {
                    let off = |i: usize| {
                        let p = c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / 500.0);
                        p.x - w.iter().map(|&(i, a)| a * p.y.powi(i as i32)).sum::<f64>()
                    };
                    let own = h * off(250).signum();
                    for i in 0..=500 {
                        assert!((off(i) - own).abs() < 0.01 * h, "{} from the middle, not {own}", off(i));
                    }
                }
            }
        }
    }
}

/// A sheet over the square [-1, 1]^2 with bumps, given by its knots and the
/// decimal logarithm of the largest weight compared with the least.
fn bumps(knots: &[f64], weights: f64) -> NurbsSurface {
    let n = knots.len() - 4;
    let end = knots[knots.len() - 1];
    let at = |i: usize| 2.0 * knots[i + 1..i + 4].iter().sum::<f64>() / (3.0 * end) - 1.0;
    let mix = |i: usize, j: usize, k: usize| ((7 * i + 3 * j + k * i * j) % 11) as f64 / 10.0;
    let net = (0..n * n).map(|m| (m % n, m / n));
    let points = net.clone().map(|(i, j)| vec3(at(i), at(j), 0.8 * mix(i, j, 5) - 0.4)).collect();
    let w = net.map(|(i, j)| 10f64.powf(weights * (mix(i, j, 2) - 0.5))).collect();
    let knots = knots.to_vec();
    NurbsSurface::new(3, 3, knots.clone(), knots, points, (weights > 0.0).then_some(w)).unwrap()
}

/// Weights that differ by a factor of ten thousand within one patch.
#[test]
fn a_sheet_with_very_uneven_weights_is_cut() {
    let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
    for weights in [2.0, 4.0] {
        let s = sheet(&bumps(&knots, weights));
        let ball = Surface::Sphere { f: Frame::from_z(vec3(0.1, 0.2, 0.0), Vec3::Z), r: 0.6 };
        for other in planes(1.0).into_iter().chain([ball]) {
            let (curves, _) = meets(&s, &other, 1.0);
            assert!(!curves.is_empty());
            for c in &curves {
                for i in 0..=200 {
                    let p = c.curve.eval(c.t0 + (c.t1 - c.t0) * i as f64 / 200.0);
                    assert!(s.dist(p).abs().max(other.dist(p).abs()) < TOL);
                }
            }
        }
    }
}

/// A sheet that bends sharply within a very short span. The long and smooth
/// steps next to that used to get as many points as if they bent as sharply.
#[test]
fn a_sharp_bend_does_not_fill_the_curve_with_points() {
    let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0 + 1e-6, 1.0 + 2e-6, 2.0, 3.0, 3.0, 3.0, 3.0];
    let s = sheet(&bumps(&knots, 0.0));
    for plane in planes(1.0) {
        let (curves, _) = meets(&s, &plane, 1.0);
        for c in &curves {
            let mut cuts = Default::default();
            c.curve.smooth_cuts(c.t0, c.t1, &mut cuts);
            assert!(cuts.len() < 500, "{} pieces", cuts.len());
        }
    }
}

/// A bent wall with straight lines, cut by a plane along these lines.
#[test]
fn a_wall_is_cut_along_its_straight_lines() {
    let heights = [0.3, 0.3, -0.6, 0.3, 0.3];
    let turn = Transform::rotate(vec3(3.0, 1.0, 2.0), vec3(0.3, 1.0, 0.5), 1.1);
    let knots = [0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0].to_vec();
    for far in [0.0, 1e4] {
        for turned in [false, true] {
            let points = (0..10)
                .map(|k| vec3((k % 5) as f64, 6.0 * (k / 5) as f64, heights[k % 5]) + vec3(far, -far, 0.0))
                .collect();
            let s = NurbsSurface::new(2, 1, knots.clone(), vec![0.0, 0.0, 1.0, 1.0], points, None);
            let mut s = sheet(&s.unwrap());
            let mut plane = Surface::Plane(Frame::from_z(vec3(far, -far, 0.0), Vec3::Z));
            if turned {
                (s, plane) = (s.transformed(&turn).0, plane.transformed(&turn).0);
            }
            let region = Aabb { min: Vec3::splat(-1e6), max: Vec3::splat(1e6) };
            let SurfacePair::Meets { curves, singular } = intersect_surfaces(&s, &plane, &region, TOL)
            else {
                panic!("no answer {far} away, turned: {turned}")
            };
            assert_eq!((curves.len(), singular.len()), (2, 0), "{far} away, turned: {turned}");
            for c in &curves {
                assert!((c.t1 - c.t0 - 6.0).abs() < 1e-4);
            }
        }
    }
}
