use super::*;
use crate::audit::{Rng, audit_body, audit_boolean};
use crate::boolean::{intersect, subtract, union};
use crate::math::vec::vec3;
use crate::math::{Frame, Point, Transform, Vec3, sin_cos};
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
    assert_eq!(err(&mut d).to_string(), "segment 0 of wire 0 runs into segment 2 of wire 0");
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
    let t = [(0.0, 0.0), (6.0, 0.0), (6.0, 1.0), (3.5, 1.0), (3.5, 4.0), (2.5, 4.0), (2.5, 1.0), (0.0, 1.0)];
    let u = [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (5.0, 4.0), (5.0, 1.0), (1.0, 1.0), (1.0, 4.0), (0.0, 4.0)];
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
fn ellipses_only_make_round_cylinders() {
    let id = SegmentId { wire: 0, segment: 0 };
    let no = SweepError::Unsupported(Unsupported::EllipticCylinder, id);
    let circle = Profile::on(W).circle((0.0, 0.0), 1.0).build().unwrap();
    assert_eq!(extrude(&circle, vec3(1.0, 0.0, 5.0)).unwrap_err(), no);
    let mut d = Profile::on(W);
    let ellipse = d.ellipse((1.0, 2.0), (5.0, 3.0), 0.4).build().unwrap();
    near(ellipse.area(), 15.0 * PI, "area");
    assert_eq!(extrude(&ellipse, Vec3::Z).unwrap_err(), no);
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
    let w = |i: usize| if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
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
    let block = draw(&|d| drop(d.rectangle((0.0, 0.0), (10.0, 8.0)).circle((4.0, 4.0), 1.5)));
    let round = draw(&|d| drop(d.rounded_rectangle((0.0, 0.0), (10.0, 8.0), 3.0)));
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
        ("block", &block, [7, 14, 8], &|d| (10.0 - 2.0 * d) * (8.0 - 2.0 * d) - PI * (1.5 + d) * (1.5 + d)),
        ("round", &round, [10, 24, 16], &|d| (10.0 - 2.0 * d) * (8.0 - 2.0 * d) - (4.0 - PI) * (3.0 - d) * (3.0 - d)),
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
    let disc = draw(&|d| drop(d.circle((1.0, 1.0), 3.0)));
    let b = extrude_drafted(&disc, 2.0, 0.5).unwrap();
    sound(&b, [3, 2, 0]);
    let r = 3.0 - 2.0 * libm::tan(0.5);
    near(mass::volume(&b), PI * 2.0 / 3.0 * (9.0 + 3.0 * r + r * r), "volume");
    // No draft at all is a plain extrusion.
    sound(&extrude_drafted(&half, 2.0, 0.0).unwrap(), [4, 6, 4]);
}

#[test]
fn drafts_that_use_up_a_wall_are_refused() {
    let id = |wire, segment| SegmentId { wire, segment };
    let collapse = |p: &Profile, h: f64, k: f64| {
        match extrude_drafted(p, h, crate::math::atan2(k, 1.0)) {
            Err(SweepError::Collapses(s)) => Some(s),
            Err(e) => panic!("{e}"),
            Ok(b) => {
                sound(&b, [b.face_count(), b.edge_count(), b.vertex_count()]);
                None
            }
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
    let c = [(0.0, 0.0), (3.0, 0.0), (3.0, 1.0), (6.0, 1.0), (6.0, 0.0), (9.0, 0.0), (9.0, 3.0), (6.0, 3.0), (6.0, 2.0), (3.0, 2.0), (3.0, 3.0), (0.0, 3.0)];
    let p = on().polygon(&c).build().unwrap();
    assert_eq!(collapse(&p, 0.45, 1.0), None);
    assert!(collapse(&p, 0.55, 1.0).is_some());
    assert_eq!(extrude_drafted(&p, 1.0, FRAC_PI_2).unwrap_err(), SweepError::BadDraft);
    assert_eq!(extrude_drafted(&p, 0.0, 0.1).unwrap_err(), SweepError::Flat);
}
