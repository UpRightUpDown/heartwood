//! Free-form surfaces that touch others, or nearly do.

use heartwood::audit::{audit_body, audit_boolean};
use heartwood::boolean::{Op, boolean};
use heartwood::convert::to_nurbs;
use heartwood::geom::Surface;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::intersect::{SurfacePair, intersect_surfaces};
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
