mod coils;
mod corners;
mod free;
mod loft;
mod ways;

use super::*;
use crate::audit::{Rng, audit_body, audit_boolean};
use crate::boolean::{Op, boolean};
use crate::geom::nurbs::{NurbsCurve, Spacing};
use crate::geom::{Curve, Surface};
use crate::math::vec::vec3;
use crate::math::{Frame, Point, Transform, Vec3, sin_cos, sq};
use crate::primitives::{block_between, cylinder, sphere};
use crate::topo::{Body, check};
use crate::{mass, mesh};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const W: Frame = Frame::WORLD;

fn tilted() -> Frame {
    Frame::from_zx(vec3(3.0, -2.0, 5.0), vec3(0.3, -0.5, 0.8), vec3(1.0, 0.2, 0.0))
}

/// Checks a body in every way there is, and its number of faces, edges and
/// corners.
#[track_caller]
fn sound(b: &Body, counts: [usize; 3]) {
    if let Err(e) = check(b, 1e-9) {
        panic!("check: {e}");
    }
    if let Err(e) = audit_body(b) {
        panic!("audit: {e}");
    }
    assert_eq!([b.face_count(), b.edge_count(), b.vertex_count()], counts, "faces, edges, corners");
    let size = b.bbox().diagonal();
    let m = mesh::mesh(b, &mesh::MeshOptions { chord: 1e-3 * size, angle: 0.3 });
    assert!(m.is_closed(), "the mesh is open");
    let bad = m.bad_faces.iter().map(|&f| format!("{:?}", b.face(f).surface));
    assert!(
        m.bad_faces.is_empty(),
        "chord {}, bad faces {:?}",
        1e-3 * size,
        bad.collect::<Vec<_>>()
    );
    let mass::Mass { volume: v, area: a, .. } = mass::mass(b);
    assert!((m.volume() - v).abs() <= 2e-3 * size * a, "mesh volume {}, want {v}", m.volume());
}

/// Checks a body, and says whether its mesh is without bad faces.
#[track_caller]
fn whole(b: &Body) -> bool {
    check(b, 1e-9).unwrap();
    audit_body(b).unwrap();
    let size = b.bbox().diagonal();
    let m = mesh::mesh(b, &mesh::MeshOptions { chord: 1e-3 * size, angle: 0.3 });
    assert!(m.is_closed(), "the mesh is open");
    if !m.bad_faces.is_empty() {
        return false;
    }
    let mass::Mass { volume: v, area: a, .. } = mass::mass(b);
    assert!((m.volume() - v).abs() <= 2e-3 * size * a, "mesh volume {}, want {v}", m.volume());
    true
}

#[track_caller]
fn near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() <= 1e-11 * want.abs(), "{what}: got {got}, want {want}");
}

/// Checks volume, area and centroid.
#[track_caller]
fn measures(b: &Body, volume: f64, area: f64, centroid: Point) {
    let m = mass::mass(b);
    near(m.volume, volume, "volume");
    near(m.area, area, "area");
    let off = m.centroid.dist(centroid);
    assert!(off <= 1e-10 * b.bbox().diagonal(), "centroid {:?}, want {centroid:?}", m.centroid);
}

fn el(f: Frame) -> Profile {
    let c = [(0.0, 0.0), (6.0, 0.0), (6.0, 1.0), (1.0, 1.0), (1.0, 4.0), (0.0, 4.0)];
    Profile::on(f).polygon(&c).build().unwrap()
}

#[test]
fn an_l_section() {
    for f in [W, tilted()] {
        let b = extrude(&el(f), f.z * 10.0).unwrap();
        sound(&b, [8, 18, 12]);
        let c = vec3((6.0 * 3.0 + 3.0 * 0.5) / 9.0, (6.0 * 0.5 + 3.0 * 2.5) / 9.0, 5.0);
        measures(&b, 90.0, 18.0 + 200.0, f.to_world(c));
    }
}

#[test]
fn drawing_errors_name_the_segment() {
    use ProfileError::*;
    let id = |wire, segment| SegmentId { wire, segment };
    let err = |d: &mut Draw| d.build().unwrap_err();
    let on = || Profile::on(W);
    assert_eq!(err(&mut on()), Empty);
    assert_eq!(err(on().line_to((1.0, 0.0))), NoStart(id(0, 0)));
    assert_eq!(err(on().move_to((0.0, 0.0)).line_to((1.0, 0.0))), Open(0));
    assert_eq!(err(on().circle((0.0, 0.0), 1.0).move_to((5.0, 0.0)).line_to((6.0, 0.0))), Open(1));
    let mut d = on();
    d.move_to((0.0, 0.0)).line_to((1.0, 0.0)).line_to((1.0, 0.0)).line_to((0.0, 1.0)).close();
    assert_eq!(err(&mut d), ZeroLength(id(0, 1)));
    let mut d = on();
    d.move_to((0.0, 0.0)).line_to((f64::NAN, 0.0)).line_to((0.0, 1.0)).close();
    assert_eq!(err(&mut d), NotFinite(id(0, 0)));
    let mut d = on();
    d.move_to((0.0, 0.0)).arc_to((1.0, 0.0), (3.0, 0.0), Turn::Left).close();
    assert_eq!(err(&mut d), BadArc(id(0, 0)));
    let mut d = on();
    d.move_to((0.0, 0.0)).arc_through((3.0, 0.0), (1.0, 0.0)).close();
    assert_eq!(err(&mut d), BadArc(id(0, 0)));
    assert_eq!(err(on().move_to((0.0, 0.0)).tangent_arc_to((1.0, 1.0))), NoTangent(id(0, 0)));
    assert_eq!(err(on().circle((0.0, 0.0), 0.0)), BadArc(id(0, 0)));
    assert_eq!(err(on().rounded_rectangle((0.0, 0.0), (4.0, 2.0), 1.5)), BadArc(id(0, 0)));
    // There and back again.
    let mut d = on();
    d.move_to((0.0, 0.0)).line_to((1.0, 0.0)).close();
    assert_eq!(err(&mut d), NoArea(0));
    // A bow tie, and one that only touches itself.
    let mut d = on();
    d.polygon(&[(0.0, 0.0), (2.0, 2.0), (2.0, 0.0), (0.0, 3.0)]);
    assert_eq!(err(&mut d), Contact(id(0, 0), id(0, 2)));
    // The same with halves whose areas cancel out.
    let mut d = on();
    d.polygon(&[(0.0, 0.0), (2.0, 2.0), (2.0, 0.0), (0.0, 2.0)]);
    assert_eq!(err(&mut d), Contact(id(0, 0), id(0, 2)));
    let mut d = on();
    d.polygon(&[(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (2.0, 0.0), (0.0, 2.0)]);
    assert_eq!(err(&mut d), Contact(id(0, 0), id(0, 2)));
    // A line that comes back along the one before it.
    let mut d = on();
    d.polygon(&[(0.0, 0.0), (4.0, 0.0), (2.0, 0.0), (2.0, 2.0)]);
    assert!(matches!(err(&mut d), Contact(..)));
    // Holes that touch the boundary, or each other.
    let mut d = on();
    d.rectangle((0.0, 0.0), (4.0, 4.0)).circle((1.0, 2.0), 1.0);
    assert_eq!(err(&mut d), Contact(id(0, 3), id(1, 0)));
    let mut d = on();
    d.rectangle((0.0, 0.0), (9.0, 9.0)).circle((3.0, 4.0), 1.0).circle((5.0, 4.0), 1.0);
    assert_eq!(err(&mut d), Contact(id(1, 0), id(2, 0)));
    let mut d = on();
    d.circle((0.0, 0.0), 2.0).circle((0.0, 0.0), 2.0);
    assert_eq!(err(&mut d), Contact(id(0, 0), id(1, 0)));
    // An arc that bulges through the far side.
    let mut d = on();
    d.move_to((0.0, 0.0)).line_to((4.0, 0.0)).line_to((4.0, 1.0));
    d.arc_through((2.0, -0.5), (0.0, 1.0)).close();
    assert_eq!(err(&mut d), Contact(id(0, 0), id(0, 2)));
    assert_eq!(err(&mut d).to_string(), "wire 0 crosses itself: segment 0 runs into segment 2");
}

/// Numbers that are finite, with products that are not.
#[test]
fn numbers_near_the_largest_one_are_refused() {
    for far in [1e101, 1e160, 1e300, f64::MAX] {
        let draws: [&dyn Fn(&mut Draw); 8] = [
            &|d| _ = d.polygon(&[(far, far), (-1e6, far), (6.5, -5.5), (1.0, 0.2)]),
            &|d| _ = d.circle((0.0, 0.0), far),
            &|d| _ = d.circle((far, 0.0), 1.0),
            &|d| _ = d.ellipse((0.0, 0.0), (far, 1.0), 0.3),
            &|d| _ = d.closed_spline(&[(0.0, 0.0), (far, 0.0), (0.0, far)]),
            &|d| _ = d.move_to((0.0, 0.0)).arc_through((far, 1.0), (2.0, 0.0)).close(),
            &|d| _ = d.move_to((0.0, 0.0)).spline_to(&[(far, 1.0), (2.0, 0.0)]).close(),
            &|d| _ = d.move_to((0.0, 0.0)).bezier_to(&[(0.0, far), (far, far), (1.0, 0.0)]).close(),
        ];
        for (i, draw) in draws.iter().enumerate() {
            let mut d = Profile::on(W);
            draw(&mut d);
            let p = d.build();
            assert!(p.is_err(), "drawing {i} with {far:e} has the area {}", p.unwrap().area());
        }
    }
    // What is merely out of reach is a profile, and refused by the sweeps.
    let mut d = Profile::on(W);
    d.polygon(&[(0.0, 0.0), (1e90, 0.0), (0.0, 1e90)]);
    let p = d.build().unwrap();
    assert!(p.area().is_finite() && p.area() > 0.0);
    assert_eq!(extrude(&p, Vec3::Z).unwrap_err(), SweepError::TooFar);
}

/// The hole and the outline share one point, so the solid has a line where four faces meet.
#[test]
#[ignore = "a profile cannot say yet that two of its wires share a point, so it refuses this"]
fn a_hole_may_touch_the_outline_in_one_point() {
    let mut d = Profile::on(W);
    d.rectangle((0.0, 0.0), (8.0, 8.0)).circle((2.0, 4.0), 2.0);
    let b = extrude(&d.build().unwrap(), Vec3::Z * 3.0).unwrap();
    let block = block_between(Vec3::ZERO, vec3(8.0, 8.0, 3.0));
    let rod = cylinder(&W.at(vec3(2.0, 4.0, 0.0)), 2.0, 3.0);
    let same = boolean(&block, &rod, Op::Subtract).unwrap();
    assert!(whole(&b) && whole(&same));
    assert!((mass::volume(&b) - 3.0 * (64.0 - 4.0 * PI)).abs() < 1e-9);
    assert_eq!(b.edge_count(), same.edge_count());
}

#[test]
fn drawings_are_brought_into_standard_form() {
    // Both ways around, collinear points and split circles give one result.
    let square = [(0.0, 0.0), (2.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0), (0.0, 1.0)];
    let mut back = square;
    back.reverse();
    for c in [square, back] {
        let mut d = Profile::on(W);
        d.polygon(&c).move_to((3.0, 2.0));
        d.arc_to((2.0, 2.0), (1.0, 2.0), Turn::Right).arc_through((2.0, 3.0), (3.0, 2.0)).close();
        let p = d.build().unwrap();
        let wires: Vec<_> = p.wires().map(|w| (w.0.len(), w.1)).collect();
        assert_eq!(wires, [(4, false), (1, true)]);
        near(p.area(), 16.0 - PI, "area");
        let b = extrude(&p, Vec3::Z).unwrap();
        sound(&b, [7, 14, 8]);
    }
    // Nested wires, drawn from the inside out: lump, hole, lump, hole.
    let mut d = Profile::on(W);
    for r in 1..=4 {
        d.rectangle((-r as f64, -r as f64), (r as f64, r as f64));
    }
    d.circle((10.0, 0.0), 1.0);
    let p = d.build().unwrap();
    let kinds: Vec<_> = p.wires().map(|w| (w.0[0].id.wire, w.1)).collect();
    assert_eq!(kinds, [(1, false), (0, true), (3, false), (2, true), (4, false)]);
    near(p.area(), 16.0 - 4.0 + 64.0 - 36.0 + PI, "area");
    let b = extrude(&p, Vec3::Z).unwrap();
    assert_eq!(b.shells().len(), 3);
    sound(&b, [19 + 4, 50, 32]);
}

#[test]
fn boxes_of_arcs_are_tight() {
    let mut r = Rng::new(3);
    let mut any = |k: f64| (r.unit() - 0.5) * k;
    for i in 0..500 {
        let f = Frame::from_zx(
            vec3(any(9.0), any(9.0), any(9.0)),
            vec3(any(1.0), any(1.0), any(1.0)),
            vec3(any(1.0), any(1.0), any(1.0)),
        );
        let t = if i == 0 { TAU } else { any(TAU) + PI };
        let c = crate::geom::Curve::circle(f, 2.0);
        let g = section::arc(f, 2.0, t, c.eval(0.0), c.eval(t));
        let want = c.bbox(0.0, t);
        let off = (g.bbox.min - want.min).abs().max((g.bbox.max - want.max).abs());
        assert!(off.max_elem() < 1e-14, "{i}: {:?} {want:?}", g.bbox);
    }
}

// ------------------------------------------------------------------ extrusions

#[test]
fn t_and_u_sections() {
    let t = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 1.0),
        (3.5, 1.0),
        (3.5, 4.0),
        (2.5, 4.0),
        (2.5, 1.0),
        (0.0, 1.0),
    ];
    let u = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 4.0),
        (5.0, 4.0),
        (5.0, 1.0),
        (1.0, 1.0),
        (1.0, 4.0),
        (0.0, 4.0),
    ];
    for f in [W, tilted()] {
        let b = extrude(&Profile::on(f).polygon(&t).build().unwrap(), f.z * 2.0).unwrap();
        sound(&b, [10, 24, 16]);
        measures(&b, 18.0, 18.0 + 40.0, f.to_world(vec3(3.0, 10.5 / 9.0, 1.0)));
        let b = extrude(&Profile::on(f).polygon(&u).build().unwrap(), f.z * -2.0).unwrap();
        sound(&b, [10, 24, 16]);
        measures(&b, 24.0, 24.0 + 52.0, f.to_world(vec3(3.0, 1.5, -1.0)));
    }
}

/// A square plate with `n` by `n` round holes.
fn plate(f: Frame, n: usize) -> Profile {
    let mut d = Profile::on(f);
    d.rectangle((0.0, 0.0), (10.0 * n as f64, 10.0 * n as f64));
    for i in 0..n * n {
        d.circle((10.0 * (i % n) as f64 + 5.0, 10.0 * (i / n) as f64 + 5.0), 3.0);
    }
    d.build().unwrap()
}

#[test]
fn a_plate_with_many_holes() {
    let f = tilted();
    let n = 8;
    let b = extrude(&plate(f, n), f.z * 5.0).unwrap();
    let (s, k) = (10.0 * n as f64, (n * n) as f64);
    sound(&b, [n * n + 6, 2 * n * n + 12, 8]);
    let flat = s * s - k * PI * 9.0;
    let c = f.to_world(vec3(0.5 * s, 0.5 * s, 2.5));
    measures(&b, flat * 5.0, 2.0 * flat + 5.0 * (4.0 * s + k * TAU * 3.0), c);
}

#[test]
fn a_plate_with_very_many_holes() {
    let b = extrude(&plate(W, 32), Vec3::Z * 5.0).unwrap();
    check(&b, 1e-9).unwrap();
    assert_eq!([b.face_count(), b.edge_count(), b.vertex_count()], [1030, 2060, 8]);
    let flat = 320.0 * 320.0 - 1024.0 * PI * 9.0;
    let area = 2.0 * flat + 5.0 * (1280.0 + 1024.0 * TAU * 3.0);
    measures(&b, flat * 5.0, area, vec3(160.0, 160.0, 2.5));
    // A full audit looks from thousands of points at every face. A few points
    // do here, and the test below does it all.
    let mut r = Rng::new(9);
    for _ in 0..40 {
        let p = vec3(320.0 * r.unit(), 320.0 * r.unit(), 7.0 * r.unit() - 1.0);
        let q = vec3(p.x % 10.0 - 5.0, p.y % 10.0 - 5.0, 0.0);
        let want = p.z > 0.0 && p.z < 5.0 && q.norm() > 3.0;
        assert!((crate::audit::winding(&b, p) - want as u8 as f64).abs() < 1e-9, "{p:?}");
    }
}

#[test]
#[ignore = "takes long; run with --ignored"]
fn a_full_audit_of_a_plate_with_very_many_holes() {
    audit_body(&extrude(&plate(W, 32), Vec3::Z * 5.0).unwrap()).unwrap();
}

#[test]
fn slots_and_rounded_rectangles() {
    for f in [W, tilted()] {
        let mut d = Profile::on(f);
        let b = extrude(&d.slot((1.0, 1.0), (4.0, 5.0), 2.0).build().unwrap(), f.z * 3.0).unwrap();
        sound(&b, [6, 12, 8]);
        let (a, p) = (20.0 + 4.0 * PI, 10.0 + 4.0 * PI);
        measures(&b, 3.0 * a, 2.0 * a + 3.0 * p, f.to_world(vec3(2.5, 3.0, 1.5)));
        let mut d = Profile::on(f);
        d.rounded_rectangle((6.0, 4.0), (0.0, 0.0), 1.0);
        let b = extrude(&d.build().unwrap(), f.z * 3.0).unwrap();
        sound(&b, [10, 24, 16]);
        let (a, p) = (24.0 - 4.0 + PI, 12.0 + TAU);
        measures(&b, 3.0 * a, 2.0 * a + 3.0 * p, f.to_world(vec3(3.0, 2.0, 1.5)));
    }
    // Corners that use up two sides, and all four.
    let d = |w: f64| Profile::on(W).rounded_rectangle((0.0, 0.0), (w, 4.0), 2.0).build().unwrap();
    sound(&extrude(&d(6.0), Vec3::Z).unwrap(), [6, 12, 8]);
    sound(&extrude(&d(4.0), Vec3::Z).unwrap(), [3, 2, 0]);
}

#[test]
fn slanted_symmetric_and_two_sided() {
    let f = tilted();
    let p = el(f);
    let v = f.dir_to_world(vec3(3.0, 1.0, 10.0));
    let c = vec3(19.5 / 9.0 + 0.0, 10.5 / 9.0, 0.0);
    let c = vec3((18.0 + 1.5) / 9.0, c.y, 0.0);
    // Sides along x have area |x × v|, those along y |y × v|.
    let sides = 12.0 * 101f64.sqrt() + 8.0 * 109f64.sqrt();
    for (v, k) in [(v, 0.5), (-v, -0.5)] {
        let b = extrude(&p, v).unwrap();
        sound(&b, [8, 18, 12]);
        measures(&b, 90.0, 18.0 + sides, f.to_world(c + vec3(3.0, 1.0, 10.0) * k));
    }
    let b = extrude_symmetric(&p, 4.0).unwrap();
    sound(&b, [8, 18, 12]);
    measures(&b, 36.0, 18.0 + 80.0, f.to_world(c));
    for (from, to) in [(-1.0, 3.0), (3.0, -1.0)] {
        let b = extrude_between(&p, from, to).unwrap();
        sound(&b, [8, 18, 12]);
        measures(&b, 36.0, 18.0 + 80.0, f.to_world(c + Vec3::Z));
    }
    assert_eq!(extrude(&p, f.x * 3.0).unwrap_err(), SweepError::Flat);
    assert_eq!(extrude(&p, Vec3::ZERO).unwrap_err(), SweepError::Flat);
    assert_eq!(extrude_between(&p, 2.0, 2.0).unwrap_err(), SweepError::Flat);
}

#[test]
fn slanted_circles_and_ellipses() {
    // The walls are cylinders that are not round.
    let circle = Profile::on(W).circle((0.0, 0.0), 1.0).build().unwrap();
    let b = extrude(&circle, vec3(1.0, 0.0, 5.0)).unwrap();
    sound(&b, [3, 2, 0]);
    near(mass::volume(&b), 5.0 * PI, "volume");
    let mut d = Profile::on(W);
    let ellipse = d.ellipse((1.0, 2.0), (5.0, 3.0), 0.4).build().unwrap();
    near(ellipse.area(), 15.0 * PI, "area");
    let b = extrude(&ellipse, Vec3::Z).unwrap();
    sound(&b, [3, 2, 0]);
    near(mass::volume(&b), 15.0 * PI, "volume");
    // Seen at the right slant, the ellipse is a circle of radius 3.
    let (s, c) = sin_cos(0.4);
    let v = vec3(4.0 * c, 4.0 * s, 3.0);
    let b = extrude(&ellipse, v).unwrap();
    sound(&b, [3, 2, 0]);
    let m = mass::mass(&b);
    near(m.volume, 45.0 * PI, "volume");
    near(m.area, 30.0 * PI + TAU * 3.0 * 5.0, "area");
    // Half of it, drawn in three arcs of which two are one.
    let mut d = Profile::on(W);
    let at = |t: f64| {
        let (sn, cs) = sin_cos(t);
        (1.0 + 5.0 * cs * c - 3.0 * sn * s, 2.0 + 5.0 * cs * s + 3.0 * sn * c)
    };
    d.move_to(at(0.0));
    for t in [1.0, 2.0, PI] {
        d.ellipse_arc_to((1.0, 2.0), (5.0, 3.0), 0.4, at(t), Turn::Left);
    }
    let b = extrude(&d.close().build().unwrap(), v).unwrap();
    sound(&b, [4, 6, 4]);
    near(mass::volume(&b), 22.5 * PI, "volume");
}

#[test]
fn arcs_that_leave_a_corner_in_one_direction() {
    // A crescent between two circles that touch from inside.
    for (r, q) in [(2.0, 1.0), (2.0, 1.9), (1.0, 0.3)] {
        let mut d = Profile::on(W);
        d.move_to((-r, 0.0)).arc_to((0.0, 0.0), (-r, 0.0), Turn::Left).close();
        d.circle((q - r + 1e-3, 0.0), q);
        let b = extrude(&d.build().unwrap(), Vec3::Z).unwrap();
        sound(&b, [4, 4, 0]);
        // Half a crescent has a corner without an angle.
        let mut d = Profile::on(W);
        d.move_to((-r, 0.0)).arc_to((0.0, 0.0), (r, 0.0), Turn::Left);
        d.line_to((2.0 * q - r, 0.0)).arc_to((q - r, 0.0), (-r, 0.0), Turn::Right).close();
        let b = extrude(&d.build().unwrap(), Vec3::Z).unwrap();
        sound(&b, [5, 9, 6]);
        near(mass::volume(&b), 0.5 * PI * (r * r - q * q), "volume");
    }
}

/// Area that two discs with centres `d` apart share.
fn lens(r: f64, q: f64, d: f64) -> f64 {
    let part = |r: f64, q: f64| {
        let x = (d * d + r * r - q * q) / (2.0 * d);
        r * r * crate::math::acos(x / r) - x * (r * r - x * x).sqrt()
    };
    part(r, q) + part(q, r)
}

/// Integral of a smooth function by Simpson's rule on many pieces.
fn integral(f: impl Fn(f64) -> f64, h: f64) -> f64 {
    let n = 2000;
    let x = |i: usize| h * i as f64 / n as f64;
    let w = |i: usize| {
        if i == 0 || i == n {
            1.0
        } else if i % 2 == 1 {
            4.0
        } else {
            2.0
        }
    };
    (0..=n).map(|i| w(i) * f(x(i))).sum::<f64>() * h / (3.0 * n as f64)
}

#[test]
fn drafted_walls() {
    let f = tilted();
    let h = 5.0;
    let draw = |make: &dyn Fn(&mut Draw)| {
        let mut d = Profile::on(f);
        make(&mut d);
        d.build().unwrap()
    };
    let block = draw(&|d| {
        d.rectangle((0.0, 0.0), (10.0, 8.0)).circle((4.0, 4.0), 1.5);
    });
    let round = draw(&|d| {
        d.rounded_rectangle((0.0, 0.0), (10.0, 8.0), 3.0);
    });
    let el = el(f);
    // A half disc: a chord and an arc at right angles.
    let half = draw(&|d| {
        d.move_to((4.0, 0.0)).arc_to((0.0, 0.0), (-4.0, 0.0), Turn::Left).close();
    });
    // What two discs share, and one disc without the other.
    let y = (16.0f64 - 6.25).sqrt();
    let eye = draw(&|d| {
        d.move_to((2.5, -y)).arc_to((0.0, 0.0), (2.5, y), Turn::Left);
        d.arc_to((5.0, 0.0), (2.5, -y), Turn::Left).close();
    });
    let bite = draw(&|d| {
        d.move_to((2.5, y)).arc_to((0.0, 0.0), (2.5, -y), Turn::Left);
        d.arc_to((5.0, 0.0), (2.5, y), Turn::Right).close();
    });
    type Case<'a> = (&'a str, &'a Profile, [usize; 3], &'a dyn Fn(f64) -> f64);
    let cases: [Case; 6] = [
        ("block", &block, [7, 14, 8], &|d| {
            (10.0 - 2.0 * d) * (8.0 - 2.0 * d) - PI * (1.5 + d) * (1.5 + d)
        }),
        ("round", &round, [10, 24, 16], &|d| {
            (10.0 - 2.0 * d) * (8.0 - 2.0 * d) - (4.0 - PI) * (3.0 - d) * (3.0 - d)
        }),
        ("el", &el, [8, 18, 12], &|d| (6.0 - 2.0 * d) * (1.0 - 2.0 * d) + 3.0 * (1.0 - 2.0 * d)),
        ("half", &half, [4, 6, 4], &|d| {
            let r = 4.0 - d;
            r * r * crate::math::acos(d / r) - d * (r * r - d * d).sqrt()
        }),
        ("eye", &eye, [4, 6, 4], &|d| lens(4.0 - d, 4.0 - d, 5.0)),
        ("bite", &bite, [4, 6, 4], &|d| PI * (4.0 - d) * (4.0 - d) - lens(4.0 - d, 4.0 + d, 5.0)),
    ];
    for (name, p, counts, area) in cases {
        for draft in [0.05, -0.05, 0.02] {
            let k = libm::tan(draft);
            for h in [h, -h] {
                println!("{name} {draft} {h}");
                let b = extrude_drafted(p, h, draft).unwrap();
                sound(&b, counts);
                near(mass::volume(&b), integral(|x| area(x * k), h.abs()), "volume");
            }
        }
    }
    // The cone of a drafted disc.
    let disc = draw(&|d| {
        d.circle((1.0, 1.0), 3.0);
    });
    let b = extrude_drafted(&disc, 2.0, 0.5).unwrap();
    sound(&b, [3, 2, 0]);
    let r = 3.0 - 2.0 * libm::tan(0.5);
    near(mass::volume(&b), PI * 2.0 / 3.0 * (9.0 + 3.0 * r + r * r), "volume");
    // No draft at all is a plain extrusion.
    sound(&extrude_drafted(&half, 2.0, 0.0).unwrap(), [4, 6, 4]);
}

/// A disc without a part of another one. The rims meet in two sharp corners.
fn bitten(f: Frame, size: f64) -> Profile {
    let at = |x: f64, y: f64| Vec2 { x: x * size, y: y * size };
    let y = (16.0f64 - 6.25).sqrt();
    let mut d = Profile::on(f);
    d.move_to(at(2.5, y)).arc_to(at(0.0, 0.0), at(2.5, -y), Turn::Left);
    d.arc_to(at(5.0, 0.0), at(2.5, y), Turn::Right).close();
    d.build().unwrap()
}

/// With a small draft, two cones share a piece of a conic that is far larger than
/// the body.
#[test]
fn small_drafts_of_sharp_corners() {
    let half = |size: f64| {
        let mut d = Profile::on(tilted());
        d.move_to(Vec2 { x: 4.0 * size, y: 0.0 });
        d.arc_to(Vec2 { x: 0.0, y: 0.0 }, Vec2 { x: -4.0 * size, y: 0.0 }, Turn::Left).close();
        d.build().unwrap()
    };
    // Areas after all outlines have moved in by `d`, for a size of one.
    let bite = |d: f64| PI * sq(4.0 - d) - lens(4.0 - d, 4.0 + d, 5.0);
    let cut = |d: f64| {
        let w = (sq(4.0 - d) - sq(d)).sqrt();
        sq(4.0 - d) * crate::math::atan2(w, d) - d * w
    };
    for size in [1.0, 100.0, 6000.0] {
        let cases: [(_, &dyn Fn(f64) -> f64); 2] =
            [(bitten(tilted(), size), &bite), (half(size), &cut)];
        for (k, (p, area)) in (2..=18).flat_map(|k| cases.iter().map(move |c| (k, c))) {
            let draft = crate::math::powf(10.0, -0.5 * f64::from(k));
            let (s, c) = sin_cos(draft);
            for (h, draft, lean) in [(2.0, draft, s / c), (-3.0, -draft, -s / c)] {
                let b = extrude_drafted(p, h * size, draft)
                    .unwrap_or_else(|e| panic!("size {size}, draft {draft}: {e}"));
                check(&b, 1e-9f64.max(1e-14 * size)).unwrap();
                audit_body(&b).unwrap();
                let want = integral(|z| area(z * lean), h.abs());
                // The mass of cones with a far apex is a little rough.
                let got = mass::volume(&b) / size / size / size;
                assert!((got / want - 1.0).abs() < 1e-9, "draft {draft}: {got}, not {want}");
            }
        }
    }
}

#[test]
fn drafts_that_use_up_a_wall_are_refused() {
    let id = |wire, segment| SegmentId { wire, segment };
    let collapse =
        |p: &Profile, h: f64, k: f64| match extrude_drafted(p, h, crate::math::atan2(k, 1.0)) {
            Err(SweepError::Collapses(s)) => Some(s),
            Err(e) => panic!("{e}"),
            Ok(b) => {
                sound(&b, [b.face_count(), b.edge_count(), b.vertex_count()]);
                None
            }
        };
    let on = || Profile::on(W);
    // A square of side 4 ends in a point at height 2.
    let p = on().rectangle((0.0, 0.0), (4.0, 4.0)).build().unwrap();
    assert_eq!(collapse(&p, 1.9, 1.0), None);
    assert_eq!(collapse(&p, 2.0, 1.0), Some(id(0, 0)));
    assert!(collapse(&p, 9.0, 1.0).is_some());
    assert_eq!(collapse(&p, 9.0, -1.0), None);
    // The leg of an L is 1 thick.
    assert_eq!(collapse(&el(W), 0.4, 1.0), None);
    assert!(collapse(&el(W), 0.6, 1.0).is_some());
    // A hole that grows into the wall, or closes.
    let p = on().rectangle((0.0, 0.0), (9.0, 9.0)).circle((3.0, 4.5), 1.0).build().unwrap();
    assert_eq!(collapse(&p, 0.95, 1.0), None);
    assert!(collapse(&p, 1.05, 1.0).is_some());
    assert_eq!(collapse(&p, 0.95, -1.0), None);
    assert_eq!(collapse(&p, 1.05, -1.0), Some(id(1, 0)));
    // Rounded corners get sharp.
    let p = on().rounded_rectangle((0.0, 0.0), (9.0, 9.0), 1.0).build().unwrap();
    assert_eq!(collapse(&p, 0.95, 1.0), None);
    assert!(collapse(&p, 1.0, 1.0).is_some());
    // A narrow neck between two wide ends.
    let c = [
        (0.0, 0.0),
        (3.0, 0.0),
        (3.0, 1.0),
        (6.0, 1.0),
        (6.0, 0.0),
        (9.0, 0.0),
        (9.0, 3.0),
        (6.0, 3.0),
        (6.0, 2.0),
        (3.0, 2.0),
        (3.0, 3.0),
        (0.0, 3.0),
    ];
    let p = on().polygon(&c).build().unwrap();
    assert_eq!(collapse(&p, 0.45, 1.0), None);
    assert!(collapse(&p, 0.55, 1.0).is_some());
    assert_eq!(extrude_drafted(&p, 1.0, FRAC_PI_2).unwrap_err(), SweepError::BadDraft);
    assert_eq!(extrude_drafted(&p, 0.0, 0.1).unwrap_err(), SweepError::Flat);
}

/// Two outlines can pass each other on the way and be clear of each other at the end.
#[test]
fn drafts_that_move_a_hole_past_its_outline_are_refused() {
    let go = |d: &mut Draw, k: f64| {
        extrude_drafted(&d.build().unwrap(), 1.0, crate::math::atan2(k, 1.0))
            .map(|b| sound(&b, [b.face_count(), b.edge_count(), b.vertex_count()]))
    };
    let gone = |r: Result<(), SweepError>| matches!(r, Err(SweepError::Collapses(_)));
    // The hole of the frame gets larger than what is around it. The plate beside it
    // keeps the area of the whole above zero.
    let frame = |d: &mut Draw| {
        d.rectangle((-10.0, -10.0), (10.0, 10.0));
        d.rectangle((20.0, -1.5), (23.0, 1.5)).rectangle((20.5, -1.0), (22.5, 1.0));
    };
    let mut d = Profile::on(W);
    frame(&mut d);
    assert_eq!(go(&mut d, 0.2), Ok(()));
    assert!(gone(go(&mut d, 1.0)));
    // A loose block grows past the hole that it lies in.
    let mut d = Profile::on(W);
    d.rectangle((-10.0, -10.0), (10.0, 10.0)).rectangle((-2.0, -2.0), (2.0, 2.0));
    d.rectangle((-0.5, -0.5), (0.5, 0.5));
    assert_eq!(go(&mut d, -0.7), Ok(()));
    assert!(gone(go(&mut d, -1.0)));
}

/// A plate whose lower side has a step: an arc of radius `r1` around a point `y1`
/// over the step, a line, and an arc of radius `r2` that turns the other way. The
/// line is as long as it takes to have `left` of it after a move by `d`. Also says
/// how long it is after any other move.
fn step(f: Frame, [r1, y1, r2, y2]: [f64; 4], d: f64, left: f64) -> (Draw, impl Fn(f64) -> f64) {
    let arcs = move |d: f64| {
        let (a, b) = (r1 * r1 - y1 * y1, r2 * r2 - y2 * y2);
        (a - 2.0 * d * (r1 - y1)).sqrt() + (b + 2.0 * d * (r2 + y2)).sqrt()
    };
    let whole = left + arcs(d);
    let long = whole - arcs(0.0);
    let (c, e) = (-(r1 * r1 - y1 * y1).sqrt(), long + (r2 * r2 - y2 * y2).sqrt());
    let far = 5.0 * (r1 + r2);
    let mut p = Profile::on(f);
    p.move_to((-far, y1 - r1)).line_to((c, y1 - r1));
    p.arc_to((c, y1), (0.0, 0.0), Turn::Left).line_to((long, 0.0));
    p.arc_to((e, y2), (e - r2, y2), Turn::Right);
    p.line_to((e - r2, far)).line_to((-far, far)).close();
    (p, move |d| whole - arcs(d))
}

#[test]
fn a_draft_that_uses_up_a_wall_for_a_while_is_refused() {
    let (sizes, d) = ([66.528, 53.305, 89.035, 74.247], 57.878);
    let far = Frame::from_zx(vec3(4e4, -7e4, 1e4), vec3(0.3, -0.5, 0.8), vec3(1.0, 0.2, 0.0));
    for f in [W, tilted(), far] {
        let (p, line) = step(f, sizes, d, 0.02);
        let p = p.build().unwrap();
        let drafted = |d: f64| extrude_drafted(&p, 2.0 * d, crate::math::atan2(0.5, 1.0));
        // The line has some length at both ends and at the eighths between them,
        // but not all the way.
        assert!((0..=8).all(|i| line(d * i as f64 / 8.0) > 0.019));
        assert!(line(50.73) > 0.0 && line(50.74) < 0.0 && line(57.84) < 0.0 && line(57.85) > 0.0);
        for d in [10.0, 50.0, 50.73] {
            let b = drafted(d).unwrap();
            check(&b, 1e-9).unwrap();
            audit_body(&b).unwrap();
        }
        for d in [50.74, 54.868, 57.84, 57.85, d] {
            let id = SegmentId { wire: 0, segment: 2 };
            assert_eq!(drafted(d).unwrap_err(), SweepError::Collapses(id), "{d}");
        }
    }
}

// ----------------------------------------------------------------- revolutions

/// Checks turns of a profile drawn in the x-z half plane of `f` by several
/// angles, around its z axis. `whole` holds the counts for a full turn, `part`
/// for a part of one and `half` for half a turn, `v` and `a` the volume and the
/// area of the walls of a full turn. The area comes with how close it has to be.
#[track_caller]
fn turns(
    draw: &dyn Fn(&mut Draw),
    whole: [usize; 3],
    part: [usize; 3],
    half: [usize; 3],
    v: f64,
    (a, close): (f64, f64),
) {
    let near_area = |got: f64, want: f64, what: &str| {
        assert!((got - want).abs() <= close * want, "{what}: got {got}, want {want}");
    };
    for f in [W, tilted()] {
        // Two ways of placing the drawing: x outwards and y along the axis, or
        // mirrored on the far side of the axis.
        let near_side = Frame { o: f.o, x: f.x, y: f.z, z: -f.y };
        let far_side = Frame { o: f.o, x: -f.x, y: f.z, z: f.y };
        for g in [near_side, far_side] {
            let mut d = Profile::on(g);
            draw(&mut d);
            let p = d.build().unwrap();
            for sign in [1.0, -1.0] {
                let b = revolve(&p, f.o + f.z * 7.0, f.z * 3.0, TAU * sign).unwrap();
                sound(&b, whole);
                let m = mass::mass(&b);
                near(m.volume, v, "volume");
                near_area(m.area, a, "area");
                for angle in [0.3, 1.7, PI, 4.0, 6.0] {
                    let b = revolve(&p, f.o, f.z, angle * sign).unwrap();
                    sound(&b, if angle == PI { half } else { part });
                    let m = mass::mass(&b);
                    near(m.volume, v * angle / TAU, "volume of a part");
                    near_area(m.area, a * angle / TAU + 2.0 * p.area(), "area of a part");
                    // The body starts at the profile and turns the right way.
                    let mid = Transform::rotate(f.o, f.z, 0.5 * angle * sign);
                    let c = m.centroid - f.o;
                    let want = mid.dir(g.x) * c.reject(f.z).norm();
                    assert!((c.reject(f.z) - want).norm() < 1e-9 * (1.0 + c.norm()));
                }
            }
        }
    }
}

#[test]
fn balls_cones_and_cylinders() {
    // A half disc with its edge on the axis.
    let ball = |d: &mut Draw| {
        d.move_to((0.0, -3.0)).arc_to((0.0, 0.0), (0.0, 3.0), Turn::Left).close();
    };
    turns(&ball, [1, 0, 0], [3, 3, 2], [2, 1, 0], 36.0 * PI, (36.0 * PI, 1e-11));
    let cone = |d: &mut Draw| {
        d.polygon(&[(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)]);
    };
    turns(&cone, [2, 1, 0], [4, 6, 4], [3, 4, 3], 12.0 * PI, (24.0 * PI, 1e-11));
    let cylinder = |d: &mut Draw| {
        d.rectangle((0.0, 1.0), (2.0, 6.0));
    };
    turns(&cylinder, [3, 2, 0], [5, 9, 6], [4, 6, 4], 20.0 * PI, (28.0 * PI, 1e-11));
    // A round nose on a cylinder: the join is smooth and keeps its edge.
    let nose = |d: &mut Draw| {
        d.move_to((0.0, 0.0)).line_to((2.0, 0.0)).line_to((2.0, 5.0));
        d.arc_to((0.0, 5.0), (0.0, 7.0), Turn::Left).close();
    };
    turns(&nose, [3, 2, 0], [5, 9, 6], [4, 6, 4], 20.0 * PI + 16.0 / 3.0 * PI, (32.0 * PI, 1e-11));
}

#[test]
fn bodies_that_touch_the_axis_at_points_or_twice() {
    // Two cones with a common axis, base to base.
    let spindle = |d: &mut Draw| {
        d.polygon(&[(0.0, -4.0), (3.0, 0.0), (0.0, 4.0)]);
    };
    turns(&spindle, [2, 1, 0], [4, 6, 4], [3, 5, 4], 24.0 * PI, (30.0 * PI, 1e-11));
    // Pinched in the middle: a cylinder less two cones that meet at a point.
    let pinched = |d: &mut Draw| {
        d.polygon(&[(0.0, 0.0), (3.0, -4.0), (3.0, 4.0)]);
    };
    turns(&pinched, [3, 2, 0], [5, 8, 5], [5, 8, 5], 48.0 * PI, (48.0 * PI + 30.0 * PI, 1e-11));
    // A box with a cylindrical void: the profile meets the axis twice.
    let void = |d: &mut Draw| {
        d.polygon(&[
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 6.0),
            (0.0, 6.0),
            (0.0, 5.0),
            (3.0, 5.0),
            (3.0, 1.0),
            (0.0, 1.0),
        ]);
    };
    let (v, a) = ((96.0 - 36.0) * PI, (32.0 + 48.0 + 18.0 + 24.0) * PI);
    turns(&void, [6, 4, 0], [8, 18, 12], [7, 12, 8], v, (a, 1e-11));
    // A ball with a round void, and a lump apart from the axis.
    let shell = |d: &mut Draw| {
        d.move_to((0.0, -3.0)).arc_to((0.0, 0.0), (0.0, 3.0), Turn::Left).line_to((0.0, 2.0));
        d.arc_to((0.0, 0.0), (0.0, -2.0), Turn::Right).close();
        d.rectangle((5.0, 0.0), (6.0, 1.0));
    };
    let (v, a) = (36.0 * PI - 32.0 / 3.0 * PI + 11.0 * PI, (36.0 + 16.0 + 22.0 + 22.0) * PI);
    turns(&shell, [6, 4, 0], [10, 18, 12], [9, 14, 8], v, (a, 1e-11));
}

#[test]
fn rings_and_tori() {
    let torus = |d: &mut Draw| {
        d.circle((5.0, 1.0), 2.0);
    };
    turns(&torus, [1, 0, 0], [3, 2, 0], [3, 2, 0], 40.0 * PI * PI, (40.0 * PI * PI, 1e-11));
    let tube = |d: &mut Draw| {
        d.rectangle((2.0, 0.0), (3.0, 4.0));
    };
    turns(&tube, [4, 4, 0], [6, 12, 8], [6, 12, 8], 20.0 * PI, (50.0 * PI, 1e-11));
    // A cylinder with a ring-shaped void.
    let void = |d: &mut Draw| {
        d.rectangle((0.0, 0.0), (6.0, 6.0)).circle((3.0, 3.0), 1.0);
    };
    let (v, a) = (216.0 * PI - 6.0 * PI * PI, 144.0 * PI + 12.0 * PI * PI);
    turns(&void, [4, 2, 0], [6, 11, 6], [5, 8, 4], v, (a, 1e-11));
    // Fillets of both kinds and slopes: a turned part with a bore.
    let part = |d: &mut Draw| {
        d.move_to((2.0, 0.0)).line_to((8.0, 0.0)).line_to((8.0, 1.0)).tangent_arc_to((7.0, 2.0));
        d.line_to((5.0, 2.0)).arc_to((5.0, 3.0), (4.0, 3.0), Turn::Right).line_to((4.0, 8.0));
        d.line_to((3.0, 9.0)).line_to((2.0, 9.0)).close();
    };
    let mut d = Profile::on(W);
    part(&mut d);
    let p = d.build().unwrap();
    let (v, a) = pappus(&p);
    turns(&part, [9, 9, 0], [11, 27, 18], [11, 27, 18], v, (a, 1e-11));
}

/// Volume and area of a full turn about `x = 0`, from Green's theorem.
fn pappus(p: &Profile) -> (f64, f64) {
    let (mut v, mut a) = (0.0, 0.0);
    for s in p.wires().flat_map(|w| w.0) {
        match s.shape {
            Shape::Line => {
                let (x, y) = (s.a.x, s.b.x);
                v += (s.b.y - s.a.y) * (x * x + x * y + y * y) / 3.0;
                a += (x + y) * (s.b - s.a).norm();
            }
            Shape::Arc { c, r, sweep } => {
                let t0 = crate::math::atan2(s.a.y - c.y, s.a.x - c.x);
                // The integrals of x^2 dy and 2 x ds.
                let big = |t: f64| {
                    let (sn, cs) = sin_cos(t);
                    let v = c.x * c.x * sn
                        + c.x * r * (t + sn * cs)
                        + r * r * (sn - sn * sn * sn / 3.0);
                    (v * r, 2.0 * r * (c.x * t + r * sn) * sweep.signum())
                };
                let (e, f) = (big(t0 + sweep), big(t0));
                v += e.0 - f.0;
                a += e.1 - f.1;
            }
            Shape::Ellipse { .. } | Shape::Spline(_) => {
                let [_, m, _, n] = free::integrals(s);
                v += m;
                a += n;
            }
        }
    }
    (v * PI, a * PI)
}

#[test]
fn turns_that_cannot_be_made() {
    let id = |segment| SegmentId { wire: 0, segment };
    let p = |c: &[(f64, f64)]| Profile::on(W).polygon(c).build().unwrap();
    let turn = |p: &Profile, a: f64| revolve(p, Vec3::ZERO, Vec3::Y, a);
    let across = p(&[(-1.0, 0.0), (2.0, 0.0), (2.0, 1.0), (-1.0, 1.0)]);
    assert_eq!(turn(&across, 1.0).unwrap_err(), SweepError::CrossesAxis(id(0)));
    let ok = p(&[(1.0, 0.0), (2.0, 0.0), (2.0, 1.0)]);
    for a in [0.0, 7.0, -7.0, f64::NAN] {
        assert_eq!(turn(&ok, a).unwrap_err(), SweepError::BadAngle);
    }
    for (o, d) in [(Vec3::ZERO, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::ZERO, Vec3::ZERO)] {
        assert_eq!(revolve(&ok, o, d, 1.0).unwrap_err(), SweepError::BadAxis);
    }
    assert!(matches!(turn(&ok, 1e-9), Err(SweepError::TooThin(_))));
    assert!(matches!(turn(&ok, TAU - 2e-8), Err(SweepError::TooThin(_))));
    sound(&turn(&ok, TAU - 1e-14).unwrap(), [3, 3, 0]);
    // Curves that touch the axis on their way, that arrive along it, and that
    // cross it.
    let touching = |draw: &dyn Fn(&mut Draw)| {
        let mut d = Profile::on(W);
        draw(&mut d);
        [1.0, TAU].map(|a| turn(&d.build().unwrap(), a).unwrap_err())
    };
    assert_eq!(touching(&|d| _ = d.circle((2.0, 0.0), 2.1)), [SweepError::CrossesAxis(id(0)); 2]);
    let along = |d: &mut Draw| {
        d.move_to((2.0, 0.0))
            .arc_to((2.0, 2.0), (0.0, 2.0), Turn::Right)
            .line_to((2.0, 5.0))
            .close();
    };
    assert_eq!(touching(&along), [SweepError::TouchesAxis(id(0)); 2]);
    let spike = |d: &mut Draw| {
        d.move_to((0.0, 0.0)).bezier_to(&[(0.0, 1.0), (2.0, 2.0)]).line_to((2.0, 0.0)).close();
    };
    assert_eq!(touching(&spike), [SweepError::TouchesAxis(id(0)); 2]);
}

/// A whole turn of a circle that touches the axis is a ring without a hole. Less of it
/// would have two ends that touch in one point.
#[test]
fn a_circle_that_touches_the_axis() {
    let (axis, r) = (Vec3::Y, 2.0);
    let volume = 2.0 * PI * PI * r * r * r;
    // Also not quite there, a little beyond, and on the other side of the axis.
    for x in [r, r + 5e-8, r - 5e-8, -r] {
        for turn in [TAU, -TAU] {
            let p = Profile::on(W).circle((x, 1.0), r).build().unwrap();
            let b = revolve(&p, Vec3::ZERO, axis, turn).unwrap();
            sound(&b, [1, 0, 0]);
            near(mass::mass(&b).volume, volume, "ring without a hole");
            for part in [1.0, PI, TAU - 1e-3] {
                let e = revolve(&p, Vec3::ZERO, axis, part.copysign(turn)).unwrap_err();
                assert_eq!(e, SweepError::TouchesAxis(SegmentId { wire: 0, segment: 0 }));
            }
        }
    }
    // The circle starts where it touches.
    let mut d = Profile::on(W);
    d.move_to((0.0, 1.0)).arc_to((r, 1.0), (0.0, 1.0), Turn::Left).close();
    let b = revolve(&d.build().unwrap(), Vec3::ZERO, axis, TAU).unwrap();
    sound(&b, [1, 0, 0]);
    // Turned, far from the origin, and with a hole.
    let f = Frame::from_z(vec3(300.0, -200.0, 100.0), vec3(1.0, 2.0, 3.0));
    let p = Profile::on(f).circle((r, 0.0), r).circle((r, 0.5), 1.0).build().unwrap();
    let b = revolve(&p, f.o, f.y, TAU).unwrap();
    sound(&b, [2, 0, 0]);
    near(mass::mass(&b).volume, 2.0 * PI * PI * r * (r * r - 1.0), "with a hole");
}

const BARREL: &str = "revolve makes no barrels";

/// Half of a barrel or of a fat ring's outside, 3 wide and `2 h` high. Its side
/// is an arc with a centre at `c` from the axis.
fn staved(c: f64, h: f64) -> Profile {
    let r = 3.0 - c;
    let e = (r * r - h * h).sqrt() + c;
    let mut d = Profile::on(W);
    d.move_to((0.0, -h)).line_to((e, -h)).arc_to((c, 0.0), (e, h), Turn::Left);
    d.line_to((0.0, h)).close().build().unwrap()
}

#[test]
fn arcs_that_end_on_the_axis_at_an_angle() {
    // The arc runs from the axis to the axis. With its centre beyond the axis
    // the solid has two points, and else two dimples.
    for c in [-1.0, 1.0] {
        let draw = |d: &mut Draw| {
            d.move_to((0.0, -2.0)).arc_to((c, 0.0), (0.0, 2.0), Turn::Left).close();
        };
        let mut d = Profile::on(W);
        draw(&mut d);
        let p = d.build().unwrap();
        let (v, a) = pappus(&p);
        turns(&draw, [1, 0, 0], [3, 3, 2], [2, 2, 2], v, (a, 1e-6));
        turned_and_combined(&p);
    }
}

#[test]
fn barrels() {
    let draw = |d: &mut Draw| {
        d.move_to((0.0, -6.0)).line_to((2.0, -6.0)).arc_to((-6.0, 0.0), (2.0, 6.0), Turn::Left);
        d.line_to((0.0, 6.0)).close();
    };
    let mut d = Profile::on(W);
    draw(&mut d);
    let (v, a) = pappus(&d.build().unwrap());
    turns(&draw, [3, 2, 0], [5, 9, 6], [4, 6, 4], v, (a, 1e-11));
    for c in [-6.0, -1.0, 0.5, 1.2] {
        let a = revolve(&staved(c, 1.7), Vec3::ZERO, Vec3::Y, TAU).expect(BARREL);
        assert!((a.bbox().max - vec3(3.0, 1.7, 3.0)).norm() < 1e-6, "{:?}", a.bbox());
        assert_eq!(crate::query::ray(&a, vec3(0.1, 0.2, 0.3), vec3(1.0, 0.1, 0.2)).len(), 1);
        combine_with_everything(&a);
    }
}

// ----------------------------------------------------------------------- pipes

/// A round profile, solid or hollow, at the start of a path.
fn round(path: &Path, r: f64, bore: f64) -> Profile {
    let mut d = Profile::on(path.start_frame());
    d.circle((0.0, 0.0), r);
    if bore > 0.0 {
        d.circle((0.0, 0.0), bore);
    }
    d.build().unwrap()
}

/// A rectangle around the start of a path, with sides along and square to `up`.
fn bar(path: &Path, up: Vec3, w: f64, h: f64) -> Profile {
    let f = path.start_frame();
    let f = Frame::from_zx(f.o, f.z, up.cross(f.z));
    Profile::on(f).rectangle((-0.5 * w, -0.5 * h), (0.5 * w, 0.5 * h)).build().unwrap()
}

#[test]
fn a_round_pipe_with_bends() {
    let mut path = Path::start(vec3(0.0, 0.0, 0.0));
    path.line_to(vec3(10.0, 0.0, 0.0)).tangent_arc_to(vec3(15.0, 5.0, 0.0));
    path.line_to(vec3(15.0, 12.0, 0.0)).tangent_arc_to(vec3(15.0, 15.0, 3.0));
    path.tangent_arc_to(vec3(15.0, 18.0, 6.0));
    let l = 10.0 + 2.5 * PI + 7.0 + 1.5 * PI + 1.5 * PI;
    near(path.length(), l, "length");
    let b = pipe(&round(&path, 1.0, 0.0), &path).unwrap();
    sound(&b, [7, 6, 0]);
    let m = mass::mass(&b);
    near(m.volume, PI * l, "volume");
    near(m.area, TAU * l + TAU, "area");
    let b = pipe(&round(&path, 1.0, 0.5), &path).unwrap();
    sound(&b, [12, 12, 0]);
    near(mass::volume(&b), 0.75 * PI * l, "volume");
    // The same from rounding a polyline.
    let points = [Vec3::ZERO, vec3(15.0, 0.0, 0.0), vec3(15.0, 12.0, 0.0), vec3(15.0, 12.0, 9.0)];
    let path = Path::rounded(&points, 3.0);
    let b = pipe(&round(&path, 1.0, 0.0), &path).unwrap();
    sound(&b, [7, 6, 0]);
    near(mass::volume(&b), PI * (12.0 + 6.0 + 6.0 + 3.0 * PI), "volume");
}

#[test]
fn bars_along_flat_paths_keep_flat_sides() {
    let mut path = Path::start(vec3(0.0, 0.0, 0.0));
    path.line_to(vec3(10.0, 0.0, 0.0)).tangent_arc_to(vec3(15.0, 5.0, 0.0));
    path.line_to(vec3(15.0, 12.0, 0.0));
    let l = 17.0 + 2.5 * PI;
    let b = pipe(&bar(&path, Vec3::Z, 2.0, 1.0), &path).unwrap();
    sound(&b, [10, 24, 16]);
    let m = mass::mass(&b);
    near(m.volume, 2.0 * l, "volume");
    near(m.area, 6.0 * l + 4.0, "area");
    // On edge, no side stays flat.
    let b = pipe(&bar(&path, vec3(0.0, 1.0, 1.0), 2.0, 2.0), &path).unwrap();
    sound(&b, [14, 28, 16]);
    near(mass::volume(&b), 4.0 * l, "volume");
    // A profile off the path: the centroid goes around the bend further out.
    let f = Frame { o: Vec3::ZERO, x: Vec3::Y, y: Vec3::Z, z: Vec3::X };
    let p = Profile::on(f).rectangle((-3.0, 0.0), (-1.0, 2.0)).build().unwrap();
    let b = pipe(&p, &path).unwrap();
    sound(&b, [10, 24, 16]);
    near(mass::volume(&b), 4.0 * (17.0 + 7.0 * FRAC_PI_2), "volume");
    // Drawn from the back, the profile gives the same body.
    let q = Profile::on(f.flipped()).rectangle((-3.0, 0.0), (-1.0, -2.0)).build().unwrap();
    let c = pipe(&q, &path).unwrap();
    sound(&c, [10, 24, 16]);
    let (m, n) = (mass::mass(&b), mass::mass(&c));
    near(m.volume, n.volume, "volume");
    assert!(m.centroid.dist(n.centroid) < 1e-12);
}

#[test]
fn mitred_corners() {
    let points = [Vec3::ZERO, vec3(10.0, 0.0, 0.0), vec3(10.0, 10.0, 0.0), vec3(14.0, 13.0, 12.0)];
    let path = Path::rounded(&points, 0.0);
    let b = pipe(&round(&path, 1.0, 0.0), &path).unwrap();
    sound(&b, [5, 4, 0]);
    let m = mass::mass(&b);
    near(m.volume, 33.0 * PI, "volume");
    near(m.area, 66.0 * PI + TAU, "area");
    // A profile of lines and arcs.
    let mut d = Profile::on(path.start_frame());
    d.slot((-1.0, 0.0), (1.0, 0.0), 0.5).circle((0.0, 0.0), 0.25);
    let p = d.build().unwrap();
    let b = pipe(&p, &path).unwrap();
    // The flat sides of the slot go around the first corner in their planes.
    sound(&b, [5 * 3 + 2 - 2, 3 * 4 + 5 * 4 - 2, 16]);
    near(mass::volume(&b), 33.0 * p.area(), "volume");
    // Flat sides stay whole around the corner.
    let path = Path::rounded(&points[..3], 0.0);
    let b = pipe(&bar(&path, Vec3::Z, 2.0, 1.0), &path).unwrap();
    sound(&b, [8, 18, 12]);
    near(mass::volume(&b), 40.0, "volume");
}

#[test]
fn closed_paths() {
    // A picture frame.
    let c = [Vec3::ZERO, vec3(10.0, 0.0, 0.0), vec3(10.0, 6.0, 0.0), vec3(0.0, 6.0, 0.0)];
    let mut path = Path::rounded(&c, 0.0);
    path.close();
    let b = pipe(&bar(&path, Vec3::Z, 2.0, 1.0), &path).unwrap();
    sound(&b, [10, 24, 16]);
    near(mass::volume(&b), 64.0, "volume");
    sound(&pipe(&round(&path, 1.0, 0.5), &path).unwrap(), [8, 8, 0]);
    // A race track.
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(vec3(10.0, 0.0, 0.0)).tangent_arc_to(vec3(10.0, 8.0, 0.0));
    path.line_to(vec3(0.0, 8.0, 0.0)).tangent_arc_to(Vec3::ZERO).close();
    let l = 20.0 + 8.0 * PI;
    let b = pipe(&round(&path, 1.0, 0.0), &path).unwrap();
    sound(&b, [4, 4, 0]);
    near(mass::volume(&b), PI * l, "volume");
    let b = pipe(&bar(&path, Vec3::Z, 2.0, 1.0), &path).unwrap();
    sound(&b, [10, 24, 16]);
    near(mass::volume(&b), 2.0 * l, "volume");
    // Whole circles in one and in two pieces.
    let mut path = Path::start(vec3(5.0, 0.0, 0.0));
    path.arc_through(vec3(0.0, 5.0, 0.0), vec3(-5.0, 0.0, 0.0));
    path.tangent_arc_to(vec3(5.0, 0.0, 0.0)).close();
    let b = pipe(&round(&path, 1.0, 0.0), &path).unwrap();
    sound(&b, [1, 0, 0]);
    near(mass::volume(&b), 10.0 * PI * PI, "volume");
    sound(&pipe(&bar(&path, Vec3::Z, 2.0, 1.0), &path).unwrap(), [4, 4, 0]);
    // Around the edges of a box and back, a frame comes back turned.
    let c = [Vec3::ZERO, vec3(9.0, 0.0, 0.0), vec3(9.0, 7.0, 0.0), vec3(0.0, 9.0, 6.0)];
    let mut path = Path::rounded(&c, 0.0);
    path.close();
    let b = pipe(&round(&path, 1.0, 0.0), &path).unwrap();
    sound(&b, [4, 4, 0]);
    near(mass::volume(&b), PI * path.length(), "volume");
    let bad = pipe(&bar(&path, Vec3::Z, 1.0, 1.0), &path);
    assert_eq!(bad.err(), Some(SweepError::Path(PathError::Twisted)));
}

#[test]
fn paths_that_cannot_be_followed() {
    use PathError::*;
    let err = |r: Result<Body, SweepError>| match r.err() {
        Some(SweepError::Path(e)) => e,
        e => panic!("{e:?}"),
    };
    let go = |path: &Path, r: f64| pipe(&round(path, r, 0.0), path);
    let x = |x: f64, y: f64| vec3(x, y, 0.0);
    let path = |make: &dyn Fn(&mut Path)| {
        let mut p = Path::start(Vec3::ZERO);
        make(&mut p);
        p
    };
    assert_eq!(err(go(&path(&|_| {}), 1.0)), Empty);
    assert_eq!(
        err(go(
            &path(&|p| {
                p.line_to(Vec3::ZERO);
            }),
            1.0
        )),
        BadPiece(0)
    );
    assert_eq!(
        err(go(
            &path(&|p| {
                p.tangent_arc_to(Vec3::X);
            }),
            1.0
        )),
        BadArc(0)
    );
    let bend = path(&|p| {
        p.line_to(x(5.0, 0.0)).tangent_arc_to(x(7.0, 2.0));
    });
    assert_eq!(err(go(&bend, 2.0)), TooTight(1));
    sound(&go(&bend, 1.9).unwrap(), [4, 3, 0]);
    let wave = NurbsCurve::interpolate(
        &[x(5.0, 0.0), x(6.0, 2.0), x(5.0, 4.0)],
        2,
        Spacing::Chord,
        (None, None),
    );
    let kink = path(&|p| {
        p.line_to(x(5.0, 0.0)).curve_to(wave.as_ref().unwrap());
    });
    assert!(matches!(err(go(&kink, 0.1)), Kink(1, _)));
    let back = path(&|p| {
        p.line_to(x(5.0, 0.0)).line_to(x(1.0, 0.0));
    });
    assert_eq!(err(go(&back, 0.1)), TurnsBack(1));
    let short = path(&|p| {
        p.line_to(x(5.0, 0.0)).line_to(x(5.0, 1.0)).line_to(x(0.0, 1.0));
    });
    assert_eq!(err(go(&short, 0.6)), TooShort(1));
    sound(&go(&short, 0.4).unwrap(), [5, 4, 0]);
    let step = path(&|p| {
        p.line_to(x(5.0, 0.0)).line_to(x(5.0, 1.0)).line_to(x(9.0, 1.0));
    });
    sound(&go(&step, 0.6).unwrap(), [5, 4, 0]);
    // Its cuts are parallel, so that any width fits.
    sound(&go(&step, 1.1).unwrap(), [5, 4, 0]);
    let p = round(&bend, 1.0, 0.0);
    assert_eq!(err(pipe(&p, Path::start(Vec3::X).line_to(x(5.0, 0.0)))), NotSquare);
    assert_eq!(err(pipe(&p, Path::start(Vec3::ZERO).line_to(x(5.0, 1.0)))), NotSquare);
    let room = Path::rounded(&[Vec3::ZERO, x(5.0, 0.0), x(5.0, 5.0), x(0.0, 5.0)], 3.0);
    assert_eq!(err(go(&room, 1.0)), NoRoom(2));
    let closed = path(&|p| {
        p.line_to(x(5.0, 0.0)).line_to(x(5.0, 5.0)).close().line_to(x(1.0, 1.0));
    });
    assert_eq!(err(go(&closed, 1.0)), Closed);
}

#[test]
fn pipes_do_not_run_into_themselves() {
    // A loop that crosses its own start at a height `h`.
    let go = |h: f64, r: f64| {
        let points = [
            vec3(-9.0, 0.0, 0.0),
            vec3(10.0, 0.0, 0.0),
            vec3(10.0, 10.0, 0.0),
            vec3(0.0, 10.0, h),
            vec3(0.0, -9.0, h),
        ];
        let path = Path::rounded(&points, 3.0);
        let b = pipe(&round(&path, r, 0.0), &path);
        let square = pipe(&bar(&path, Vec3::Z, 2.0 * r, 2.0 * r), &path);
        (b, square)
    };
    let hit = |r: Result<Body, SweepError>| {
        let e = r.err();
        assert!(matches!(e, Some(SweepError::Path(PathError::Contact(..)))), "{e:?}");
    };
    let (b, _) = go(2.1, 1.0);
    sound(&b.unwrap(), [9, 8, 0]);
    hit(go(1.9, 1.0).0);
    hit(go(1.9, 1.0).1);
    hit(go(0.0, 1.0).0);
    // Close, but apart: only a look at the solids tells.
    let (b, square) = go(2.6, 1.0);
    sound(&b.unwrap(), [9, 8, 0]);
    let b = square.unwrap();
    sound(&b, [b.face_count(), b.edge_count(), b.vertex_count()]);
    // Short pieces and small angles are no reason to refuse.
    let mut path = Path::start(Vec3::ZERO);
    path.line_to(vec3(5.0, 0.0, 0.0));
    for i in 1..8 {
        let (s, c) = sin_cos(0.1 * i as f64);
        path.line_to(path.end() + vec3(c, s, 0.0) * 0.3);
    }
    let b = pipe(&round(&path, 1.0, 0.0), &path).unwrap();
    sound(&b, [10, 9, 0]);
    // An arc that comes around to the line it started from.
    for (turn, ok) in [(5.0, true), (6.1, false)] {
        let mut path = Path::start(vec3(-9.0, 0.0, 0.0));
        let at = |t: f64| vec3(4.0 * sin_cos(t).0, 4.0 - 4.0 * sin_cos(t).1, 0.0);
        path.line_to(Vec3::ZERO).arc_through(at(1.0), at(turn));
        let b = pipe(&round(&path, 1.0, 0.0), &path);
        if ok { sound(&b.unwrap(), [4, 3, 0]) } else { hit(b) }
    }
}

#[test]
fn gently_curved_walls() {
    // The radius is far larger than the body. Measuring such walls once took
    // time without end.
    for r in [1e1, 1e2, 1e3, 1e4, 1e5, 1e6] {
        let sag = 4.0 / (r + f64::sqrt(r * r - 4.0));
        let mut d = Profile::on(W);
        d.move_to((1.0, -2.0)).line_to((3.0, -2.0)).arc_through((3.0 - sag, 0.0), (3.0, 2.0));
        let p = d.line_to((1.0, 2.0)).close().build().unwrap();
        let near = |b: &Body, v: f64| {
            let got = mass::volume(b);
            assert!((got - v).abs() <= 1e-15 * (r + 30.0) * v, "radius {r}: got {got}, want {v}");
        };
        near(&extrude(&p, W.z * 3.0).unwrap(), 3.0 * p.area());
        for angle in [2.0, TAU] {
            let b = revolve(&p, Vec3::ZERO, Vec3::Y, angle).unwrap();
            check(&b, 1e-9).unwrap();
            // Simpson's rule over the height, for the square of the radius.
            let n = 4000;
            let outer = |i: usize| {
                let y = 4.0 * i as f64 / n as f64 - 2.0;
                3.0 - sag + y * y / (r + (r * r - y * y).sqrt())
            };
            let sum = (0..=n).map(|i| {
                let w = if i == 0 || i == n { 1.0 } else { 2.0 + 2.0 * (i % 2) as f64 };
                w * (outer(i) * outer(i) - 1.0)
            });
            near(&b, 0.5 * angle * sum.sum::<f64>() * 4.0 / (3.0 * n as f64));
        }
        let b = extrude_drafted(&p, 3.0, 0.1).unwrap();
        check(&b, 1e-9).unwrap();
        let part = mass::volume(&b) / (3.0 * p.area());
        assert!(part > 0.7 && part < 0.9, "{part}");
    }
}

/// All three booleans of two bodies, checked by points and by volume.
fn combine(a: &Body, b: &Body) -> Result<(), String> {
    let ops: [(&str, Op); 3] =
        [("union", Op::Union), ("intersect", Op::Intersect), ("subtract", Op::Subtract)];
    let mut v = [0.0; 3];
    for (i, (what, op)) in ops.into_iter().enumerate() {
        let r = boolean(a, b, op).map_err(|e| format!("{what}: {e:?}"))?;
        check(&r, crate::TOL).map_err(|e| format!("{what}: check: {e}"))?;
        audit_body(&r).map_err(|e| format!("{what}: audit: {e}"))?;
        audit_boolean(a, b, &r, |a, b| op.keeps(a, b), 60, 7)
            .map_err(|e| format!("{what}: {e}"))?;
        v[i] = mass::volume(&r);
    }
    let ([a, b], [u, i, d]) = ([a, b].map(mass::volume), v);
    if (a + b - u - i).abs() > 1e-6 * (a + b) || (a - i - d).abs() > 1e-6 * a {
        return Err(format!("{a} and {b} give union {u}, intersection {i}, difference {d}"));
    }
    Ok(())
}

/// Booleans with tools that cut through edges, corners and walls.
#[track_caller]
fn combine_with_everything(a: &Body) {
    let rod = |o: Vec3, z: Vec3, r: f64| cylinder(&Frame::from_zx(o, z, Vec3::X), r, 10.0);
    let tools = [
        block_between(vec3(0.3, -5.0, -5.0), vec3(5.0, 5.0, 5.0)),
        block_between(vec3(0.3, -0.7, -0.4), vec3(5.0, 0.8, 0.9)),
        rod(vec3(0.2, 0.35, -5.0), Vec3::Z, 0.6),
        rod(vec3(2.6, 0.3, -5.0), Vec3::Z, 0.9),
        rod(vec3(2.6, -4.0, 0.1), Vec3::Y, 0.9),
        sphere(&Frame { o: vec3(2.0, 1.0, 1.0), ..W }, 1.5),
    ];
    let bad: Vec<_> = tools
        .iter()
        .enumerate()
        .filter_map(|(i, b)| combine(a, b).err().map(|e| format!("tool {i}: {e}")))
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

/// A whole turn and a partial one.
#[track_caller]
fn turned_and_combined(p: &Profile) {
    combine_with_everything(&revolve(p, Vec3::ZERO, Vec3::Y, TAU).unwrap());
    combine_with_everything(&revolve(p, Vec3::ZERO, Vec3::Y, 4.0).unwrap());
}

#[test]
fn booleans_of_turned_staves() {
    turned_and_combined(&staved(1.8, 1.0));
}

#[test]
fn booleans_of_turned_cones() {
    let cone = Profile::on(W).polygon(&[(0.0, -2.0), (3.0, -2.0), (0.0, 2.0)]).build();
    turned_and_combined(&cone.unwrap());
}

#[test]
fn booleans_of_turned_balls() {
    let mut d = Profile::on(W);
    d.move_to((0.0, -3.0)).arc_to((0.0, 0.0), (0.0, 3.0), Turn::Left).close();
    turned_and_combined(&d.build().unwrap());
}

#[test]
fn booleans_of_turned_rings() {
    turned_and_combined(&Profile::on(W).circle((2.1, 0.2), 0.9).build().unwrap());
}

/// A rounded box with a slot through it.
fn pocketed() -> Body {
    let mut d = Profile::on(Frame { o: vec3(0.0, 0.0, -1.3), ..W });
    d.rounded_rectangle((-3.0, -1.7), (3.0, 1.9), 0.8).slot((-1.5, 0.2), (0.4, 0.2), 0.5);
    extrude(&d.build().unwrap(), vec3(0.0, 0.0, 2.7)).unwrap()
}

fn bent() -> Path {
    let c = [vec3(-6.0, 0.1, 0.2), vec3(2.2, 0.1, 0.2), vec3(2.2, 4.0, 0.2), vec3(2.2, 4.0, 5.0)];
    Path::rounded(&c, 1.4)
}

#[test]
fn booleans_of_extrusions() {
    combine_with_everything(&pocketed());
}

#[test]
fn booleans_of_drafted_extrusions() {
    let mut d = Profile::on(Frame { o: vec3(0.0, 0.0, -1.3), ..W });
    d.rounded_rectangle((-3.0, -1.7), (3.0, 1.9), 0.8);
    combine_with_everything(&extrude_drafted(&d.build().unwrap(), 2.7, 0.1).unwrap());
}

/// Two cones meet in very long conics, and with an even smaller draft, where such a
/// conic is no longer exact enough, in free-form curves.
fn slightly_drafted(draft: f64, free: usize) {
    let f = Frame { o: vec3(0.0, 0.0, -1.0), ..W };
    let b = extrude_drafted(&bitten(f, 1.0), 2.7, draft).unwrap();
    let found = b.edges().filter(|e| matches!(e.1.geom.curve, Curve::Nurbs(_))).count();
    assert_eq!(found, free);
    combine_with_everything(&b);
}

#[test]
fn booleans_of_slightly_drafted_extrusions() {
    slightly_drafted(1e-4, 0);
}

#[test]
fn booleans_of_hardly_drafted_extrusions() {
    slightly_drafted(1e-6, 2);
}

#[test]
fn booleans_of_hoses() {
    let hose = pipe(&round(&bent(), 0.8, 0.3), &bent()).unwrap();
    combine_with_everything(&hose);
}

#[test]
fn booleans_of_bent_bars() {
    let rod = pipe(&bar(&bent(), Vec3::Z, 0.9, 1.1), &bent()).unwrap();
    combine_with_everything(&rod);
}

#[test]
fn booleans_of_one_swept_body_with_another() {
    let hose = pipe(&round(&bent(), 0.8, 0.3), &bent()).unwrap();
    let rod = pipe(&bar(&bent(), Vec3::Z, 0.9, 1.1), &bent()).unwrap();
    combine(&pocketed(), &hose).unwrap();
    combine(&pocketed(), &rod).unwrap();
}

#[test]
fn a_mesh_of_a_narrow_belt_inside_a_ring() {
    // The wall next to the axis is so narrow that its mesh has one row, and it
    // passes the place where the angle around the tube jumps.
    let at = |v: f64| vec2(5.0 - sin_cos(v).1, sin_cos(v).0);
    let mut d = Profile::on(W);
    d.move_to(at(-0.1)).line_to((4.5, -0.1)).line_to((4.5, 0.05)).line_to(at(0.05));
    d.arc_through(at(-0.02), at(-0.1));
    let p = d.close().build().unwrap();
    sound(&revolve(&p, Vec3::ZERO, Vec3::Y, TAU).unwrap(), [4, 4, 0]);
}

/// Closed wires of lines and arcs with their exact measures, worked out from
/// the corners and not by the code under test.
struct Sketch {
    /// Corners of each wire and how far the segment after each bulges to its
    /// right, as a fraction of half its length. Anticlockwise.
    wires: Vec<Vec<(Vec2, f64)>>,
}

impl Sketch {
    /// A star shape around the origin with some arcs, and some holes, all
    /// within a distance of about `size`. The wires can cross.
    fn random(rng: &mut Rng, size: f64, arcs: bool) -> Sketch {
        let mut star = |o: Vec2, r: f64| {
            let n = 3 + (rng.unit() * 7.0) as usize;
            let mut bend = || match arcs && rng.unit() < 0.5 {
                true => 1.2 * rng.unit() - 0.5,
                false => 0.0,
            };
            let bends: Vec<f64> = (0..n).map(|_| bend()).collect();
            let place = |(i, b): (usize, f64)| {
                let (s, c) = sin_cos(TAU * (i as f64 + 0.7 * rng.unit()) / n as f64);
                (o + vec2(c, s) * (r * (0.6 + 0.4 * rng.unit())), b)
            };
            bends.into_iter().enumerate().map(place).collect::<Vec<_>>()
        };
        let mut wires = vec![star(vec2(0.0, 0.0), size)];
        for k in 0..size.to_bits() % 4 {
            let (s, c) = sin_cos(TAU * k as f64 / 3.0);
            wires.push(star(vec2(c, s) * (0.3 * size), 0.17 * size));
        }
        Sketch { wires }
    }

    fn draw(&self, f: Frame, rng: &mut Rng) -> Draw {
        let mut d = Profile::on(f);
        for w in &self.wires {
            // Any starting corner and either way around.
            let n = w.len();
            let from = (rng.unit() * n as f64) as usize;
            let back = rng.unit() < 0.5;
            let at = |i: usize| if back { w[(from + n - i % n) % n] } else { w[(from + i) % n] };
            d.move_to(at(0).0);
            for i in 0..n {
                let (a, b) = (at(i).0, at(i + 1).0);
                let bend = if back { -at(i + 1).1 } else { at(i).1 };
                if bend == 0.0 {
                    d.line_to(b);
                } else {
                    let half = (b - a) * 0.5;
                    d.arc_through(a + half + vec2(half.y, -half.x) * bend, b);
                }
            }
            d.close();
        }
        d
    }

    /// Area, first moment about `x = 0`, and length of the boundary.
    fn measures(&self) -> [f64; 3] {
        let mut out = [0.0; 3];
        for (k, w) in self.wires.iter().enumerate() {
            let sign = if k == 0 { 1.0 } else { -1.0 };
            for (i, &(a, bend)) in w.iter().enumerate() {
                let b = w[(i + 1) % w.len()].0;
                let cross = a.x * b.y - a.y * b.x;
                let chord = (b - a).norm();
                let (mut area, mut moment, mut length) =
                    (0.5 * cross, cross * (a.x + b.x) / 6.0, chord);
                if bend != 0.0 {
                    // The piece between the chord and the arc.
                    let t = 4.0 * crate::math::atan2(bend.abs(), 1.0);
                    let (sn, cs) = sin_cos(0.5 * t);
                    let r = 0.5 * chord / sn;
                    let piece = 0.5 * r * r * (t - 2.0 * sn * cs) * bend.signum();
                    let out = vec2(b.y - a.y, a.x - b.x) / chord * bend.signum();
                    let c = (a + b) * 0.5 - out * (r * cs);
                    let off = 4.0 * r * sn * sn * sn / (3.0 * (t - 2.0 * sn * cs));
                    area += piece;
                    moment += piece * (c + out * off).x;
                    length = r * t;
                }
                out[0] += sign * area;
                out[1] += sign * moment;
                out[2] += length;
            }
        }
        out
    }

    /// Whether the wires cross when every arc is replaced by many chords, and
    /// the shortest distance between chords that are not neighbours.
    fn crosses(&self) -> (bool, f64) {
        let mut all: Vec<(usize, usize, usize, Vec2, Vec2)> = Vec::new();
        for (k, w) in self.wires.iter().enumerate() {
            let first = all.len();
            for (i, &(a, bend)) in w.iter().enumerate() {
                let half = (w[(i + 1) % w.len()].0 - a) * 0.5;
                let n = if bend == 0.0 { 1 } else { 24 };
                let t = 2.0 * crate::math::atan2(bend, 1.0);
                let at = |j: usize| {
                    if bend == 0.0 {
                        return a + half * (2.0 * j as f64);
                    }
                    let x = t * (2.0 * j as f64 / n as f64 - 1.0);
                    let ((s, c), (st, ct)) = (sin_cos(x), sin_cos(t));
                    a + half + half * (s / st) + vec2(half.y, -half.x) * ((c - ct) / st)
                };
                for j in 0..n {
                    all.push((k, all.len() - first, 0, at(j), at(j + 1)));
                }
            }
            let n = all.len() - first;
            all[first..].iter_mut().for_each(|s| s.2 = n);
        }
        let (mut hit, mut gap) = (false, f64::INFINITY);
        for (i, s) in all.iter().enumerate() {
            for t in &all[i + 1..] {
                if s.0 == t.0 && (t.1 - s.1 == 1 || t.1 + 1 - s.1 == s.2) {
                    continue;
                }
                let side =
                    |a: Vec2, b: Vec2, p: Vec2| (b - a).x * (p - a).y - (b - a).y * (p - a).x;
                hit |= side(s.3, s.4, t.3) * side(s.3, s.4, t.4) < 0.0
                    && side(t.3, t.4, s.3) * side(t.3, t.4, s.4) < 0.0;
                let off = |p: Vec2, a: Vec2, b: Vec2| {
                    let k = ((p - a).dot(b - a) / (b - a).dot(b - a)).clamp(0.0, 1.0);
                    (a + (b - a) * k - p).norm()
                };
                for d in
                    [off(s.3, t.3, t.4), off(s.4, t.3, t.4), off(t.3, s.3, s.4), off(t.4, s.3, s.4)]
                {
                    gap = gap.min(d);
                }
            }
        }
        (hit, gap)
    }

    /// Whether a wire that should be a hole lies outside the first one.
    fn scattered(&self) -> bool {
        let p = Sketch { wires: self.wires.clone() }.draw(W, &mut Rng::new(1)).build();
        p.is_ok_and(|p| p.wires().filter(|w| !w.1).count() > 1)
    }

    fn corners(&self) -> usize {
        self.wires.iter().map(|w| w.len()).sum()
    }
}

fn any_frame(rng: &mut Rng, far: f64) -> Frame {
    let mut p = |s: f64| vec3(rng.unit() - 0.5, rng.unit() - 0.5, rng.unit() - 0.5) * s;
    Frame::from_zx(p(far), p(1.0).unit(), p(1.0))
}

/// Sizes from 1e-3 to 1e4.
fn any_size(rng: &mut Rng) -> f64 {
    10f64.powf(7.0 * rng.unit() - 3.0)
}

#[track_caller]
fn close(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() <= 1e-9 * want.abs(), "{what}: got {got}, want {want}");
}

fn random_sweeps(seed: u64) {
    let mut rng = Rng::new(seed);
    let (mut fine, mut turned) = (0, 0);
    for i in 0..60 {
        let size = any_size(&mut rng);
        let mut sketch = Sketch::random(&mut rng, size, true);
        let f = any_frame(&mut rng, 2.0 * size);
        let (crosses, gap) = sketch.crosses();
        if sketch.draw(f, &mut rng).build().is_err() {
            assert!(crosses || gap < 0.02 * size, "{seed} {i}: refused, with a gap of {gap}");
            continue;
        }
        assert!(!crosses, "{seed} {i}: accepted, though it crosses itself");
        if sketch.scattered() {
            continue;
        }
        fine += 1;
        let n = sketch.corners();
        let h = size * (0.1 + rng.unit());
        let [area, _, length] = sketch.measures();
        let b = extrude(&sketch.draw(f, &mut rng).build().unwrap(), f.z * h).unwrap();
        sound(&b, [n + 2, 3 * n, 2 * n]);
        let m = mass::mass(&b);
        close(m.volume, area * h, "volume");
        close(m.area, 2.0 * area + length * h, "area");
        // Turned about an axis at some distance.
        let far = vec2(size * (1.6 + 4.0 * rng.unit()), 0.0);
        sketch.wires.iter_mut().flatten().for_each(|c| c.0 += far);
        let p = sketch.draw(f, &mut rng).build().unwrap();
        let moment = sketch.measures()[1];
        match revolve(&p, f.o, f.y, TAU) {
            Ok(b) => {
                turned += 1;
                sound(&b, [n, n, 0]);
                close(mass::volume(&b), TAU * moment, "volume of a turn");
                let angle = 6.0 * rng.unit() + 0.1;
                let b = revolve(&p, f.o, f.y, angle).unwrap();
                sound(&b, [n + 2, 3 * n, 2 * n]);
                close(mass::volume(&b), angle * moment, "volume of a part of a turn");
            }
            Err(e) => panic!("{seed} {i}: {e}"),
        }
    }
    assert!(fine >= 20 && turned >= 5, "only {fine} and {turned} of 60 were tried");
}

#[test]
fn random_profiles_1() {
    random_sweeps(1);
}

#[test]
fn random_profiles_2() {
    random_sweeps(2);
}

#[test]
fn random_profiles_3() {
    random_sweeps(3);
}

#[test]
fn random_drafts() {
    let mut rng = Rng::new(4);
    let mut fine = 0;
    for _ in 0..80 {
        let size = any_size(&mut rng);
        let sketch = Sketch::random(&mut rng, size, false);
        let f = any_frame(&mut rng, 2.0 * size);
        let Ok(p) = sketch.draw(f, &mut rng).build() else { continue };
        if sketch.scattered() {
            continue;
        }
        let (h, draft) = (size * (0.05 + 0.2 * rng.unit()), 0.3 * (rng.unit() - 0.5));
        let Ok(b) = extrude_drafted(&p, h, draft) else { continue };
        fine += 1;
        let n = sketch.corners();
        sound(&b, [n + 2, 3 * n, 2 * n]);
        // The area shrinks with the boundary, and grows again at the corners.
        let [area, _, length] = sketch.measures();
        let mut turn = 0.0;
        for (k, w) in sketch.wires.iter().enumerate() {
            for i in 0..w.len() {
                let at = |j: usize| w[(i + j) % w.len()].0;
                let (d, e) = (at(1) - at(0), at(2) - at(1));
                let (d, e) = (d / d.norm(), e / e.norm());
                let half = (d.x * e.y - d.y * e.x) / (1.0 + d.dot(e));
                turn += if k == 0 { half } else { -half };
            }
        }
        let (s, c) = sin_cos(draft);
        let d = h * s / c;
        close(mass::volume(&b), h * (area - 0.5 * d * length + d * d * turn / 3.0), "volume");
    }
    assert!(fine >= 20, "only {fine} of 80 were tried");
}

/// Where a drafted body is made, every lower one is made as well, because it is a
/// part of it. The areas at the tops of the lower ones add up to the volume.
#[test]
fn random_drafts_with_arcs() {
    let mut rng = Rng::new(8);
    let (mut fine, mut worst) = (0, 0.0f64);
    for i in 0..120 {
        let size = any_size(&mut rng);
        let sketch = Sketch::random(&mut rng, size, true);
        let f = any_frame(&mut rng, 2.0 * size);
        let Ok(p) = sketch.draw(f, &mut rng).build() else { continue };
        if sketch.scattered() {
            continue;
        }
        let (h, draft) = (size * (0.05 + 0.4 * rng.unit()), 0.6 * (rng.unit() - 0.5));
        let Ok(b) = extrude_drafted(&p, h, draft) else { continue };
        fine += 1;
        check(&b, 1e-9).unwrap_or_else(|e| panic!("{i}, size {size}: {e}"));
        audit_body(&b).unwrap_or_else(|e| {
            panic!("{i}, size {size}, height {h}, draft {draft}: {e:?}\n{:#?}", p.segs)
        });
        let bottom = sketch.measures()[0];
        let top = |h: f64| {
            let b = extrude_drafted(&p, h, draft).unwrap_or_else(|e| panic!("{i} {h}: {e}"));
            let flat = |s: &Surface| matches!(s, Surface::Plane(g) if g.z.cross(f.z).norm() < 1e-9);
            let caps = b.faces().filter(|(_, face)| flat(&face.surface));
            caps.map(|(id, _)| mass::face_mass(&b, id).area).sum::<f64>() - bottom
        };
        let sum: f64 = mass::Rule::with(16).unit().map(|(x, w)| w * h * top(x * h)).sum();
        worst = worst.max((mass::volume(&b) / sum - 1.0).abs());
    }
    println!("{fine} drafts, volumes off by {worst:.1e} at most");
    assert!(fine >= 20, "only {fine} of 120 were tried");
    // An arc that is nearly used up makes the area a rough function of the height.
    assert!(worst < 1e-6, "a volume is off by {worst:.1e}");
}

#[test]
fn random_drafts_that_use_up_a_wall_for_a_while() {
    let mut rng = Rng::new(10);
    let mut seen = [0; 2];
    for i in 0..3000 {
        let mut any = |a: f64, b: f64| a + (b - a) * rng.unit();
        let (r1, r2) = (any(1.0, 90.0), any(1.0, 90.0));
        let (y1, y2) = (r1 * any(0.3, 0.98), r2 * any(0.3, 0.98));
        // As far as the first arc still reaches the line, and the second one still
        // goes up from it.
        let d = any(0.5, 0.999) * (0.5 * (r1 + y1)).min(y2);
        let (p, line) = step(W, [r1, y1, r2, y2], d, d * crate::math::powf(10.0, any(-5.0, -1.0)));
        let least = (0..=2000).map(|k| line(d * k as f64 / 2000.0)).fold(f64::INFINITY, f64::min);
        // It has to be there at the start, and samples cannot settle close cases.
        if line(0.0) < 1e-3 || least.abs() < 1e-4 {
            continue;
        }
        let made = extrude_drafted(&p.build().unwrap(), d, crate::math::atan2(1.0, 1.0));
        assert_eq!(made.is_ok(), least > 0.0, "{i}: {least} {:?}", made.err());
        seen[usize::from(least > 0.0)] += 1;
    }
    assert!(seen.iter().all(|&n| n > 100), "{seen:?}");
}

#[test]
fn random_pipes() {
    let mut rng = Rng::new(5);
    let (mut fine, mut met) = (0, 0);
    for i in 0..120 {
        let size = any_size(&mut rng);
        let far = any_frame(&mut rng, size);
        let n = 3 + i % 4;
        let c: Vec<Vec3> =
            (0..n).map(|_| far.o + vec3(rng.unit(), rng.unit(), rng.unit()) * size).collect();
        let bend = size * 0.2 * rng.unit() * (i % 3) as f64;
        let path = Path::rounded(&c, bend);
        let r = size * (0.01 + 0.05 * rng.unit());
        let (p, area) = match i % 2 {
            0 => (round(&path, r, 0.5 * r), 0.75 * PI * r * r),
            _ => (bar(&path, far.x, r, 1.5 * r), 1.5 * r * r),
        };
        match pipe(&p, &path) {
            Ok(b) => {
                fine += 1;
                let counts = [b.face_count(), b.edge_count(), b.vertex_count()];
                sound(&b, counts);
                close(mass::volume(&b), area * path.length(), "volume");
            }
            Err(SweepError::Path(PathError::Contact(..))) => met += 1,
            Err(SweepError::Path(_)) => {}
            Err(e) => panic!("{i}: {e}"),
        }
    }
    assert!(fine >= 40 && met >= 1, "{fine} pipes, {met} that run into themselves");
}
