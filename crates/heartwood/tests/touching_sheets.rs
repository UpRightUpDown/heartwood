//! Free-form surfaces that touch others, or nearly do.

use heartwood::geom::Surface;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::intersect::{SurfacePair, intersect_surfaces};
use heartwood::math::{Aabb, Frame, Point, Transform, Vec3, vec::vec3};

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
