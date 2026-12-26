//! Splines of a file, and what the reader makes simpler about them. Each test is here
//! because a fault went unnoticed without it. The report is docs/research/break-step.md.

mod by_hand;

use by_hand::*;
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::geom::{Curve as Geom, Surface};
use heartwood::mass::mass;
use heartwood::math::{Vec3, vec::vec3};
use heartwood_step::nurbs::{BsplineCurve, ends_meet, line_or_circle, plane_of, tidy, tidy_curve};
use std::f64::consts::FRAC_1_SQRT_2;

fn curve(degree: usize, points: &[Vec3], weights: Option<Vec<f64>>, knots: &[f64]) -> NurbsCurve {
    let c = BsplineCurve { degree, points: points.to_vec(), weights, knots: knots.to_vec() };
    c.to_nurbs().unwrap()
}

/// Quarter turns of radius 1 through these points, with the corner of the square between
/// any two of them, over ranges that end at `knots`.
fn arcs(points: &[Vec3], knots: &[f64]) -> NurbsCurve {
    let n = points.len();
    let mut all = vec![points[0]];
    let mut at = vec![knots[0]; 3];
    for i in 1..n {
        all.extend([points[i - 1] + points[i], points[i]]);
        at.extend(vec![knots[i]; if i == n - 1 { 3 } else { 2 }]);
    }
    let w = (0..all.len()).map(|i| if i % 2 == 0 { 1.0 } else { FRAC_1_SQRT_2 }).collect();
    curve(2, &all, Some(w), &at)
}

/// A patch of degree 2 over the unit square. `z` gives the heights.
fn patch(z: impl Fn(usize, usize) -> f64) -> NurbsSurface {
    let k = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0].to_vec();
    let at = |k: usize| vec3(0.5 * (k % 3) as f64, 0.5 * (k / 3) as f64, z(k % 3, k / 3));
    NurbsSurface::new(2, 2, k.clone(), k, (0..9).map(at).collect(), None).unwrap()
}

/// A knot that is named twice counts as often as both say.
#[test]
fn knots_that_fall_are_refused_and_those_that_repeat_add_up() {
    let points = [[2.0, 0.0], [1.5, 2.0], [1.0, 3.0], [0.5, 2.0], [0.0, 0.0]];
    let arch = |times: &str, knots: &str| {
        let rest = format!(",({times}),({knots}),.UNSPECIFIED.");
        let c = move |h: &mut Hand, z: f64| {
            let p = points.map(|p| [p[0], p[1], z]);
            h.spline("B_SPLINE_CURVE_WITH_KNOTS", 2, &p, &rest)
        };
        let (a, b) = ([0.0, 0.0], [2.0, 0.0]);
        prism(1.0, &[(a, &straight(a, b), None), (b, &c, None)])
    };
    one(&arch("3,1,1,3", "0.,1.,2.,3."));
    refused(&arch("3,1,1,3", "0.,2.,1.,3."), "the knots do not increase");
    // Two parabolas: each takes two thirds of the triangle around it from its chord.
    let area = 3.0 + 4.0 / 3.0 * 0.25;
    for (times, knots) in [
        ("3,2,3", "0.,1.,3."),
        ("3,1,1,3", "0.,1.,1.,3."),
        ("1,2,1,1,2,1", "0.,0.,1.,1.,3.,3."),
    ] {
        let got = mass(&one(&arch(times, knots))).volume;
        assert!((got - area).abs() < 1e-12, "{times}: {got} and not {area}");
    }
}

/// Knots that differ by rounding leave a piece without length. Short pieces stay.
#[test]
fn only_pieces_without_length_are_cut_off() {
    let p = [vec3(0.0, 0.0, 0.0), vec3(1.0, 2.0, 0.0), vec3(2.0, -1.0, 1.0), vec3(3.0, 0.0, 0.0)];
    let at = |k: f64| curve(2, &p, None, &[0.0, 0.0, 0.0, k, 1.0, 1.0, 1.0]);
    assert_eq!(at(1e-12).breaks(), [1e-12, 1.0]);
    assert_eq!(at(1.0 - 1e-12).breaks(), [0.0, 1.0 - 1e-12]);
    assert_eq!(at(0.005).breaks(), [0.0, 0.005, 1.0]);
}

#[test]
fn a_curve_becomes_a_line_only_if_it_runs_along_one() {
    let k = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let bow = |by: f64| curve(2, &[Vec3::ZERO, vec3(0.5, by, 0.0), Vec3::X], None, &k);
    assert!(matches!(line_or_circle(&bow(0.0)), Some(Geom::Line { .. })));
    assert!(matches!(line_or_circle(&bow(1e-11)), Some(Geom::Line { .. })));
    assert!(!matches!(line_or_circle(&bow(2e-6)), Some(Geom::Line { .. })));
    // To 2, back to 1 and on to 3.
    let p = [0.0, 2.0, 1.0, 3.0].map(|x| Vec3::X * x);
    assert!(line_or_circle(&curve(1, &p, None, &[0.0, 0.0, 1.0, 2.0, 3.0, 3.0])).is_none());
}

#[test]
fn a_curve_becomes_a_circle_only_if_it_runs_around_once() {
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let round = |n: usize| -> Vec<Vec3> { (0..=n).map(|i| [x, y, -x, -y][i % 4]).collect() };
    let even = |n: usize| -> Vec<f64> { (0..=n).map(|i| i as f64).collect() };
    for n in 1..=4 {
        assert!(
            matches!(line_or_circle(&arcs(&round(n), &even(n))), Some(Geom::Circle { .. })),
            "{n}"
        );
    }
    for n in [5, 8] {
        assert!(line_or_circle(&arcs(&round(n), &even(n))).is_none(), "{n}");
    }
    // Two quarters forwards and one back. Three points of the first two say that it is a
    // circle.
    assert!(line_or_circle(&arcs(&[x, y, -x, y], &[0.0, 1.0, 4.0, 5.0])).is_none());
    // Half a turn about z, and then along another great circle of the same ball.
    assert!(line_or_circle(&arcs(&[x, y, -x, z], &[0.0, 1.0, 4.0, 5.0])).is_none());
}

#[test]
fn a_patch_becomes_a_plane_only_if_it_is_flat() {
    let Some(Surface::Plane(f)) = plane_of(&patch(|_, _| 0.0)) else { panic!() };
    assert_eq!(f.z, Vec3::Z);
    // The middle point alone moves, so the corners and the border are flat.
    let bump = |by: f64| plane_of(&patch(|i, j| if (i, j) == (1, 1) { by } else { 0.0 }));
    assert!(bump(1e-11).is_some());
    assert!(bump(2e-6).is_none());
}

/// A joint between two pieces that is beside the straight way between its neighbours.
#[test]
fn joints_are_put_right_by_rounding_and_no_more() {
    let k = [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0];
    let at = |by: f64| {
        let p = [
            vec3(0.0, 5.0, 0.0),
            Vec3::ZERO,
            vec3(5.0, by, 0.0),
            vec3(10.0, 0.0, 0.0),
            vec3(10.0, 5.0, 0.0),
        ];
        curve(2, &p, None, &k)
    };
    assert_eq!(tidy_curve(at(5e-7)).control_points()[2][1], 0.0);
    assert_eq!(tidy_curve(at(5e-4)).control_points()[2][1], 5e-4);
    assert_eq!(tidy_curve(at(5e-4)).corners(), [1.0]);
}

#[test]
fn ends_are_joined_by_rounding_and_no_more() {
    let k = [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0];
    let at = |by: f64| {
        let p = [
            vec3(by, 0.0, 0.0),
            vec3(5.0, 0.0, 0.0),
            vec3(5.0, 5.0, 0.0),
            vec3(5.0, 9.0, 0.0),
            Vec3::ZERO,
        ];
        curve(2, &p, None, &k)
    };
    let gap = |c: NurbsCurve| {
        let (a, b) = c.domain();
        c.eval(a).dist(c.eval(b))
    };
    assert_eq!(gap(tidy_curve(at(5e-7))), 0.0);
    assert_eq!(gap(tidy_curve(at(5e-4))), 5e-4);
    // A side of a surface that is nearly a point.
    let k = [0.0, 0.0, 1.0, 1.0].to_vec();
    let at = |by: f64| {
        let p = [Vec3::ZERO, vec3(1.0, 0.0, 0.0), vec3(0.0, by, 0.0), vec3(1.0, 1.0, 0.0)];
        NurbsSurface::new(1, 1, k.clone(), k.clone(), p.to_vec(), None).unwrap()
    };
    let side = |s: NurbsSurface| s.eval(0.0, 0.0).dist(s.eval(0.0, 1.0));
    assert_eq!(side(tidy(at(5e-7), 1e-6)), 0.0);
    assert_eq!(side(tidy(at(5e-4), 1e-6)), 5e-4);
}

/// A closed surface, and one whose two sides are drawn together to the same point.
#[test]
fn two_sides_that_are_one_point_are_no_seam() {
    let k = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0].to_vec();
    let at = |rows: [[Vec3; 3]; 3]| {
        // The first index runs along a row.
        let p = rows.iter().flatten().copied().collect();
        NurbsSurface::new(2, 2, k.clone(), k.clone(), p, None).unwrap()
    };
    let row = |z: f64| [vec3(0.0, 0.0, z), vec3(1.0, 1.0, z), vec3(0.0, 0.0, z)];
    assert!(ends_meet(&at([row(0.0), row(1.0), row(2.0)]), false));
    let row = |y: f64| [Vec3::ZERO, vec3(1.0, y, y * y), Vec3::ZERO];
    assert!(!ends_meet(&at([row(0.0), row(1.0), row(2.0)]), false));
}
