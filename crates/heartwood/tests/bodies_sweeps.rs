//! Primitives and sweeps against closed forms, and what they have to refuse.

use heartwood::audit::winding;
use heartwood::mass::mass;
use heartwood::math::{Frame, Point, Vec3, sin_cos, vec::vec2, vec::vec3};
use heartwood::primitives::{block, block_between, cone, cylinder, prism, torus};
use heartwood::query::{Side, contains};
use heartwood::sweep::{
    Draw, Path, PathError, Profile, ProfileError, SweepError, Turn, Unsupported, extrude,
    extrude_drafted, extrude_symmetric, pipe, revolve,
};
use heartwood::topo::{Body, check};
use std::f64::consts::{PI, TAU};

const W: Frame = Frame::WORLD;

fn tilted() -> Frame {
    Frame::from_zx(vec3(3.0, -2.0, 5.0), vec3(0.3, -0.5, 0.8), vec3(1.0, 0.2, 0.0))
}
fn drawn(f: Frame, draw: impl FnOnce(&mut Draw)) -> Result<Profile, ProfileError> {
    let mut d = Profile::on(f);
    draw(&mut d);
    d.build()
}
/// Asserts that a body is a solid with this volume and centroid.
fn right(b: &Body, volume: f64, centroid: Point) {
    check(b, 1e-7).unwrap();
    let m = mass(b);
    assert!((m.volume - volume).abs() < 1e-11 * (1.0 + volume), "{} {volume}", m.volume);
    assert!(m.centroid.dist(centroid) < 1e-10, "{:?} {centroid:?}", m.centroid);
}

#[test]
fn extrusions_start_and_end_where_they_should() {
    for f in [W, tilted()] {
        let p = drawn(f, |d| _ = d.rectangle((1.0, 0.0), (3.0, 1.0))).unwrap();
        let at = |x: f64, y: f64, z: f64| f.to_world(vec3(x, y, z));
        right(&extrude(&p, f.z * 4.0).unwrap(), 8.0, at(2.0, 0.5, 2.0));
        right(&extrude(&p, f.z * -4.0).unwrap(), 8.0, at(2.0, 0.5, -2.0));
        // At a slant, also one of 0.0005 for every unit of height.
        for lean in [0.75, -0.75, 5e-4, 1e-6] {
            right(
                &extrude(&p, f.z * 4.0 + f.x * (4.0 * lean)).unwrap(),
                8.0,
                at(2.0 + 2.0 * lean, 0.5, 2.0),
            );
            right(
                &extrude(&p, f.z * -4.0 + f.x * lean).unwrap(),
                8.0,
                at(2.0 + 0.5 * lean, 0.5, -2.0),
            );
        }
        right(&extrude_symmetric(&p, 4.0).unwrap(), 8.0, at(2.0, 0.5, 0.0));
        for v in
            [f.z * 5e-8, f.x * 3.0, f.x * 3.0 + f.z * 5e-8, f.z * f64::NAN, f.z * f64::INFINITY]
        {
            assert_eq!(extrude(&p, v).unwrap_err(), SweepError::Flat);
        }
    }
}

/// A wall with a lean of `t` for each unit of height moves by `h t` over the height `h`.
#[test]
fn drafted_walls_lean_the_right_way() {
    for f in [W, tilted()] {
        for (h, draft) in [(2.0f64, 0.1), (2.0, -0.1), (-2.0, 0.1), (-2.0, -0.1)] {
            let (s, c) = sin_cos(draft);
            let (t, l) = (s / c, h.abs());
            let volume = |b: &Body, want: f64, name: &str| {
                check(b, 1e-7).unwrap();
                let got = mass(b).volume;
                assert!((got - want).abs() < 1e-11, "{name} {h} {draft}: {got} {want}");
            };
            // The integral of (3 - 2 t z) (2 - 2 t z), and of the circle that grows in it.
            let bar = 6.0 * l - 5.0 * t * l * l + 4.0 / 3.0 * t * t * l * l * l;
            let round = |r: f64, k: f64| PI * (r * r * l + r * k * l * l + k * k * l * l * l / 3.0);
            let p = drawn(f, |d| _ = d.rectangle((0.0, 0.0), (3.0, 2.0)).circle((1.5, 1.0), 0.3));
            volume(&extrude_drafted(&p.unwrap(), h, draft).unwrap(), bar - round(0.3, t), "bar");
            let p = drawn(f, |d| _ = d.circle((1.0, 1.0), 1.0)).unwrap();
            volume(&extrude_drafted(&p, h, draft).unwrap(), round(1.0, -t), "rod");
            // A half disc. Its round wall becomes a cone about an axis that its flat wall
            // does not hold any more: at the height z the radius is 1 - t z, and the
            // chord is t z from the centre.
            let p = drawn(f, |d| {
                d.move_to((0.0, 0.0))
                    .line_to((2.0, 0.0))
                    .arc_to((1.0, 0.0), (0.0, 0.0), Turn::Left)
                    .close();
            });
            let n = 2000;
            let area = |z: f64| {
                let (r, k) = (1.0 - t * z, t * z);
                r * r * heartwood::math::acos(k / r) - k * (r * r - k * k).sqrt()
            };
            // Simpson's rule, which is off by far less than 1e-9 here.
            let sum: f64 = (0..=n)
                .map(|i| {
                    let w = if i == 0 || i == n { 1.0 } else { 2.0 + 2.0 * (i % 2) as f64 };
                    w * area(l * i as f64 / n as f64)
                })
                .sum();
            volume(
                &extrude_drafted(&p.unwrap(), h, draft).unwrap(),
                sum * l / (3.0 * n as f64),
                "half",
            );
        }
    }
}

#[test]
fn drafts_that_leave_nothing_are_refused() {
    use SweepError::*;
    let rod = drawn(W, |d| _ = d.circle((0.0, 0.0), 1.0)).unwrap();
    let bar = drawn(W, |d| _ = d.rectangle((0.0, 0.0), (4.0, 1.0))).unwrap();
    let tube = drawn(W, |d| _ = d.circle((0.0, 0.0), 1.0).circle((0.0, 0.0), 0.8)).unwrap();
    // A hole near one side, which breaks through before the bar ends.
    let side =
        drawn(W, |d| _ = d.rectangle((0.0, 0.0), (4.0, 4.0)).circle((1.0, 2.0), 0.5)).unwrap();
    // A side with an arc that shrinks to nothing, and would come back turned over.
    let bay = drawn(W, |d| {
        d.move_to((0.0, 0.0)).line_to((4.0, 0.0)).line_to((4.0, 3.0));
        d.line_to((2.5, 3.0))
            .arc_to((2.0, 3.0), (1.5, 3.0), Turn::Left)
            .line_to((0.0, 3.0))
            .close();
    })
    .unwrap();
    for (name, p, h) in [
        ("rod", &rod, 5.0),
        ("bar", &bar, 3.0),
        ("tube", &tube, 1.0),
        ("side", &side, 2.0),
        ("bay", &bay, 3.0),
    ] {
        // A lean of 0.309 for each unit of height.
        let got = extrude_drafted(p, h, 0.3);
        assert!(matches!(got, Err(Collapses(_))), "{name}: {:?}", got.map(|b| mass(&b).volume));
        assert!(extrude_drafted(p, 0.1, 0.3).is_ok(), "{name}");
    }
    for draft in [PI / 2.0, -PI / 2.0, 2.0, 3.5, f64::NAN] {
        assert_eq!(extrude_drafted(&bar, 1.0, draft).unwrap_err(), BadDraft);
    }
    assert_eq!(extrude_drafted(&bar, 5e-8, 0.1).unwrap_err(), Flat);
}

/// A turned profile has the volume of its area times the way of its centroid.
#[test]
fn turns_follow_pappus() {
    for f in [W, tilted()] {
        let axis = f.y * 0.3;
        for angle in [0.3, -0.3, PI, -PI, 4.0, -4.0, TAU - 1e-4, TAU, -TAU] {
            // The area of each, and the integral of the distance from the axis over it.
            let list = [
                (drawn(f, |d| _ = d.rectangle((0.0, 0.0), (2.0, 1.0))), 2.0, 2.0),
                (drawn(f, |d| _ = d.rectangle((1.0, 0.0), (3.0, 1.0))), 2.0, 4.0),
                (drawn(f, |d| _ = d.rectangle((-3.0, 0.0), (-1.0, 1.0))), 2.0, 4.0),
                (
                    drawn(f, |d| _ = d.circle((3.0, 0.0), 1.0).circle((3.0, 0.0), 0.5)),
                    0.75 * PI,
                    2.25 * PI,
                ),
                (
                    drawn(f, |d| {
                        _ = d
                            .move_to((0.0, -1.0))
                            .arc_to((0.0, 0.0), (0.0, 1.0), Turn::Left)
                            .close()
                    }),
                    0.5 * PI,
                    2.0 / 3.0,
                ),
                (
                    drawn(f, |d| {
                        _ = d.move_to((0.0, 0.0)).line_to((3.0, 0.0)).line_to((0.0, 2.0)).close()
                    }),
                    3.0,
                    3.0,
                ),
            ];
            for (i, (p, area, first)) in list.into_iter().enumerate() {
                let p = p.unwrap();
                assert!((p.area() - area).abs() < 1e-14);
                let b = revolve(&p, f.o + f.y * 7.0, axis, angle).unwrap();
                check(&b, 1e-7).unwrap_or_else(|e| panic!("{i} by {angle}: {e}"));
                let (got, want) = (mass(&b).volume, first * angle.abs());
                assert!((got - want).abs() < 1e-11 * want, "{i} by {angle}: {got} {want}");
                // A point in the middle of the way, on the right side of the axis.
                let (s, c) = sin_cos(0.5 * angle);
                let (x, y) =
                    [(1.0, 0.5), (1.5, 0.5), (-1.5, 0.5), (2.3, 0.2), (0.5, 0.2), (1.0, 0.2)][i];
                let p = f.to_world(vec3(x * c, y, -x * s));
                assert_eq!(contains(&b, p, 1e-9), Side::In, "{i} by {angle}");
            }
        }
    }
}

#[test]
fn turns_that_make_no_solid_are_refused() {
    use SweepError::*;
    let p = drawn(W, |d| _ = d.rectangle((1.0, 0.0), (3.0, 1.0))).unwrap();
    let turn =
        |o: Vec3, axis: Vec3, angle: f64| revolve(&p, o, axis, angle).map(|b| mass(&b).volume);
    for angle in [0.0, 6.3, -6.3, f64::NAN, f64::INFINITY] {
        assert_eq!(turn(Vec3::ZERO, Vec3::Y, angle), Err(BadAngle));
    }
    for (o, axis) in [
        (Vec3::ZERO, Vec3::Z),
        (Vec3::ZERO, Vec3::ZERO),
        (Vec3::Z * 1e-6, Vec3::Y),
        (Vec3::ZERO, vec3(0.0, 1.0, 1e-7)),
        (Vec3::X * f64::NAN, Vec3::Y),
    ] {
        assert_eq!(turn(o, axis, 1.0), Err(BadAxis), "{o:?} {axis:?}");
    }
    assert!(matches!(turn(Vec3::X * 2.0, Vec3::Y, 1.0), Err(CrossesAxis(_))));
    // The ends would be 3e-8 long or 3e-8 apart.
    assert!(matches!(turn(Vec3::ZERO, Vec3::Y, 1e-8), Err(TooThin(_))));
    assert!(matches!(turn(Vec3::ZERO, Vec3::Y, TAU - 1e-8), Err(TooThin(_))));
    // Next to the axis is on it.
    let near = drawn(W, |d| _ = d.rectangle((5e-8, 0.0), (1.0, 1.0))).unwrap();
    let b = revolve(&near, Vec3::ZERO, Vec3::Y, TAU).unwrap();
    assert_eq!(b.face_count(), 3, "a rod without a hole");
}

#[test]
fn profiles_are_regions() {
    // Wires may be drawn either way round, and in any order.
    let square = |d: &mut Draw, k: f64, back: bool| {
        let c = [(-k, -k), (k, -k), (k, k), (-k, k)];
        let c: Vec<_> = if back { c.iter().rev().copied().collect() } else { c.to_vec() };
        d.polygon(&c);
    };
    for i in 0..8 {
        let back = |k: i32| i >> k & 1 == 1;
        let p = drawn(tilted(), |d| {
            square(d, 1.0, back(0));
            square(d, 3.0, back(1));
            square(d, 2.0, back(2));
        })
        .unwrap();
        // An island in a hole.
        assert_eq!(p.area(), 36.0 - 16.0 + 4.0);
        let holes: Vec<_> = p.wires().filter(|w| w.1).map(|w| w.0[0].a.x.abs()).collect();
        assert_eq!(holes, [2.0], "{i}");
    }
    // The same with many holes, for which the boxes are put into a tree.
    let p = drawn(W, |d| {
        d.rectangle((0.0, 0.0), (20.0, 20.0));
        for i in 0..64 {
            d.circle((2.0 * (i % 8) as f64 + 2.0, 2.0 * (i / 8) as f64 + 2.0), 0.5);
        }
    });
    assert!((p.unwrap().area() - 400.0 + 16.0 * PI).abs() < 1e-11);
    // Arcs of more and of less than half a turn.
    for (turn, area) in [(Turn::Left, 0.75 * PI + 0.5), (Turn::Right, 0.25 * PI - 0.5)] {
        let p = drawn(W, |d| {
            let (a, b) = ((0.0, 1.0), (1.0, 0.0));
            _ = d.move_to(a).arc_to((0.0, 0.0), b, turn).line_to(a).close();
        });
        assert!((p.unwrap().area() - area).abs() < 1e-14);
    }
    // A shallow arc is not a line: it rises by 1e-4.
    let p = drawn(W, |d| {
        d.move_to((0.0, 0.0)).line_to((2.0, 0.0)).line_to((2.0, 1.0));
        d.arc_through((1.0, 1.0001), (0.0, 1.0)).close();
    });
    assert!((p.unwrap().area() - 2.0 - 4.0 / 3.0 * 1e-4).abs() < 1e-10);
}

#[test]
fn drawings_that_are_no_regions_are_refused() {
    use ProfileError::*;
    let run = |draw: &dyn Fn(&mut Draw)| drawn(W, draw).map(|p| p.area());
    let got = [
        run(&|d| _ = d.polygon(&[(0.0, 0.0), (2.0, 2.0), (2.0, 0.0), (0.0, 2.0)])),
        run(&|d| _ = d.circle((0.0, 0.0), 1.0).circle((1.5, 0.0), 1.0)),
        // They touch in one point, from outside and from inside.
        run(&|d| _ = d.circle((0.0, 0.0), 1.0).circle((2.0, 0.0), 1.0)),
        run(&|d| _ = d.circle((0.0, 0.0), 1.0).circle((0.5, 0.0), 0.5)),
        // Closer than the tolerance.
        run(&|d| _ = d.rectangle((0.0, 0.0), (1.0, 1.0)).rectangle((1.0 + 5e-8, 0.2), (2.0, 0.8))),
        // A corner on a side.
        run(&|d| {
            _ = d.rectangle((0.0, 0.0), (1.0, 1.0)).polygon(&[(1.0, 0.5), (2.0, 0.0), (2.0, 1.0)])
        }),
        run(&|d| _ = d.ellipse((0.0, 0.0), (2.0, 1.0), 0.0).rectangle((1.5, -0.2), (3.0, 0.2))),
    ];
    for (i, x) in got.iter().enumerate() {
        assert!(matches!(x, Err(Contact(..))), "{i}: {x:?}");
    }
    let apart =
        run(&|d| _ = d.rectangle((0.0, 0.0), (1.0, 1.0)).rectangle((1.0 + 2e-7, 0.2), (2.0, 0.8)));
    assert!((apart.unwrap() - 1.6).abs() < 1e-6);
    // The centre is 1e-3 off the middle of the ends.
    let off =
        run(&|d| _ = d.move_to((1.0, 0.0)).arc_to((1e-3, 0.0), (-1.0, 0.0), Turn::Left).close());
    assert!(matches!(off, Err(BadArc(_))), "{off:?}");
    assert!(matches!(
        run(&|d| _ = d.polygon(&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)])),
        Err(NoArea(0))
    ));
}

#[test]
fn paths_that_cannot_be_swept_are_refused() {
    let rod = |path: &Path| {
        let p = drawn(path.start_frame(), |d| _ = d.circle((0.0, 0.0), 0.2)).unwrap();
        pipe(&p, path).map(|b| mass(&b).volume)
    };
    let corners = [Vec3::ZERO, Vec3::X * 5.0, vec3(5.0, 5.0, 0.0), vec3(5.0, 5.0, 5.0)];
    let area = 0.04 * PI;
    // Two bends of a quarter take the place of four pieces of 1.
    let got = rod(&Path::rounded(&corners, 1.0)).unwrap();
    assert!((got - area * (11.0 + PI)).abs() < 1e-11);
    assert_eq!(rod(&Path::rounded(&corners, 2.6)), Err(SweepError::Path(PathError::NoRoom(2))));
    assert_eq!(rod(&Path::rounded(&corners, 6.0)), Err(SweepError::Path(PathError::NoRoom(1))));
    let mut ring = Path::start(Vec3::ZERO);
    ring.line_to(Vec3::X * 3.0).line_to(vec3(3.0, 3.0, 0.0)).line_to(Vec3::Y * 3.0).close();
    // Mitred corners cut away what they add.
    assert!((rod(&ring).unwrap() - area * 12.0).abs() < 1e-11);
    ring.line_to(Vec3::X);
    assert_eq!(rod(&ring), Err(SweepError::Path(PathError::Closed)));
    // Three quarters of a turn.
    let mut long = Path::start(vec3(2.0, 0.0, 0.0));
    let k = 2.0 * 0.5f64.sqrt();
    long.arc_through(vec3(-k, k, 0.0), vec3(0.0, -2.0, 0.0));
    assert!((long.length() - 3.0 * PI).abs() < 1e-13);
    assert!((rod(&long).unwrap() - area * 3.0 * PI).abs() < 1e-11);
}

#[test]
fn primitives_at_their_limits() {
    let volume = |b: Body| {
        check(&b, 1e-7).unwrap();
        mass(&b).volume
    };
    // Radii that differ by 1e-4 make a cone and not a rod.
    let want = PI * 2.0 / 3.0 * (1.0 + 1.0001 + 1.0001 * 1.0001);
    assert!((volume(cone(&W, 1.0, 1.0001, 2.0)) - want).abs() < 1e-11);
    assert_eq!(volume(block_between(vec3(2.0, 0.0, 5.0), vec3(1.0, 3.0, 1.0))), 12.0);
    let l = [(0.0, 0.0), (3.0, 0.0), (3.0, 1.0), (1.0, 1.0), (1.0, 2.0), (0.0, 2.0)];
    right(&prism(&W, &l.map(|(x, y)| vec2(x, y)), 2.0), 8.0, vec3(5.0 / 4.0, 3.0 / 4.0, 1.0));
    // A size that makes no sense is refused.
    type Make = Box<dyn Fn() -> Body + std::panic::UnwindSafe>;
    let bad: Vec<Make> = vec![
        Box::new(|| block(&W, vec3(1.0, 1.0, 0.0))),
        Box::new(|| block(&W, vec3(1.0, -1.0, 1.0))),
        Box::new(|| block(&W, vec3(f64::NAN, 1.0, 1.0))),
        Box::new(|| cylinder(&W, 1.0, -1.0)),
        Box::new(|| cylinder(&W, 0.0, 1.0)),
        Box::new(|| cone(&W, 0.0, 0.0, 1.0)),
        Box::new(|| torus(&W, 1.0, 1.0)),
        Box::new(|| torus(&W, 1.0, 2.0)),
        Box::new(|| torus(&W, 1.0, 0.0)),
    ];
    for (i, make) in bad.into_iter().enumerate() {
        assert!(std::panic::catch_unwind(make).is_err(), "{i}");
    }
}

/// A tube whose hole outgrows its outside, next to a large plate. The area that is left
/// is far above zero, so only the nesting shows it.
#[test]
fn a_hole_that_outgrows_its_outside() {
    let p = drawn(W, |d| {
        d.rectangle((10.0, 0.0), (30.0, 20.0)).circle((0.0, 0.0), 1.0).circle((0.0, 0.0), 0.8);
    });
    let got = extrude_drafted(&p.unwrap(), 1.0, 0.3);
    assert!(matches!(got, Err(SweepError::Collapses(_))));
}

/// A wedge of 60 degrees whose tip is cut off by an arc of radius 1 about the origin. The
/// tip of the lines would be 1.2 from there. When the walls move in, the lines get to the
/// arc after 0.2 and the arc is gone. After 0.73 both would meet again, on the far side.
#[test]
fn an_arc_that_goes_and_comes_back() {
    // On the lines through (1.2, 0) with the slope 1/2 : sqrt(3)/2, where the circle is.
    let (s, c) = sin_cos(PI / 6.0);
    let k = 1.2 * c - (1.0 - 1.44 * s * s).sqrt();
    let (x, y) = (1.2 - k * c, k * s);
    let p = drawn(W, |d| {
        d.move_to((1.2 - 20.0 * c, -20.0 * s)).line_to((x, -y));
        d.arc_to((0.0, 0.0), (x, y), Turn::Left).line_to((1.2 - 20.0 * c, 20.0 * s)).close();
    })
    .unwrap();
    assert!(extrude_drafted(&p, 1.0, heartwood::math::atan2(0.1, 1.0)).is_ok());
    for lean in [0.5, 0.75, 0.8, 0.9] {
        let got = extrude_drafted(&p, 1.0, heartwood::math::atan2(lean, 1.0));
        assert!(matches!(got, Err(SweepError::Collapses(_))), "{lean}");
    }
}

/// Three quarters of a disc of radius 2, which has a corner at its centre.
fn three_quarters(d: &mut Draw) {
    d.move_to((0.0, 0.0)).line_to((2.0, 0.0)).arc_to((0.0, 0.0), (0.0, -2.0), Turn::Left).close();
}

#[test]
fn arcs_of_more_than_half_a_turn_are_seen_all_along() {
    let with = |c: (f64, f64), r: f64| {
        drawn(W, |d| {
            three_quarters(d);
            d.circle(c, r);
        })
    };
    // A hole near the far side of the arc, and one lump in the missing quarter.
    assert!((with((-1.0, 1.0), 0.5).unwrap().area() - 2.75 * PI).abs() < 1e-13);
    assert!((with((1.0, -1.0), 0.5).unwrap().area() - 3.25 * PI).abs() < 1e-13);
    // Circles that cross the arc at different places, and one that touches it.
    for c in [(2.0f64.sqrt(), 2.0f64.sqrt()), (0.0, 2.0), (-2.0, 0.0), (-1.4, -1.4), (-2.5, 0.0)] {
        let got = with(c, 0.5);
        assert!(matches!(got, Err(ProfileError::Contact(..))), "{c:?}");
    }
    let solid = extrude(&drawn(W, three_quarters).unwrap(), Vec3::Z).unwrap();
    assert_eq!(solid.bbox().min, vec3(-2.0, -2.0, 0.0));
}

/// The line that follows an arc cuts the last 0.05 of it off.
#[test]
fn a_wire_that_crosses_itself_next_to_a_corner() {
    let (s, c) = sin_cos(PI / 2.0 - 0.05);
    let got = drawn(W, |d| {
        d.move_to((1.0, 0.0)).arc_to((0.0, 0.0), (0.0, 1.0), Turn::Left);
        // Through the point of the arc at 0.05 from its end, and on outside of it.
        d.line_to((3.0 * c, 1.0 + 3.0 * (s - 1.0))).line_to((3.0, 1.0)).line_to((3.0, 0.0)).close();
    });
    assert!(matches!(got, Err(ProfileError::Contact(..))), "{got:?}");
}

#[test]
fn walls_that_are_not_round_and_walls_that_look_inwards() {
    // A circle pushed at a slant, along an axis of its frame and between the two.
    let disc = drawn(W, |d| _ = d.circle((0.0, 0.0), 1.0)).unwrap();
    for lean in [Vec3::X, Vec3::X * 1e-3, vec3(1.0, 1.0, 0.0), vec3(1e-3, 1e-3, 0.0)] {
        let got = extrude(&disc, Vec3::Z + lean).unwrap_err();
        assert!(matches!(got, SweepError::Unsupported(Unsupported::EllipticCylinder, _)));
    }
    // Half of a flat ring about the origin gives a hollow ball, and a bent bar.
    let p = drawn(W, |d| {
        d.move_to((0.0, -2.0)).arc_to((0.0, 0.0), (0.0, 2.0), Turn::Left);
        d.line_to((0.0, 1.0)).arc_to((0.0, 0.0), (0.0, -1.0), Turn::Right).close();
    })
    .unwrap();
    for angle in [TAU, 2.0] {
        let b = revolve(&p, Vec3::ZERO, Vec3::Y, angle).unwrap();
        check(&b, 1e-7).unwrap();
        let want = 14.0 / 3.0 * angle;
        assert!((mass(&b).volume - want).abs() < 1e-12 * want, "{}", mass(&b).volume);
    }
}

/// The last leg is too short for its bend.
#[test]
fn a_bend_without_room_after_it() {
    let path = Path::rounded(&[Vec3::ZERO, Vec3::X * 9.0, vec3(9.0, 1.0, 0.0)], 2.0);
    let p = drawn(path.start_frame(), |d| _ = d.circle((0.0, 0.0), 0.2)).unwrap();
    assert_eq!(pipe(&p, &path).unwrap_err(), SweepError::Path(PathError::NoRoom(1)));
}

// ------------------------------------------------- faults of the kernel

/// A ring of which 1e-6 radians are missing, which is a gap of 3e-6 in the middle of
/// the tube and so 30 times the tolerance. Its volume comes out as -9.4e-6, and
/// nothing is inside.
#[test]
#[ignore = "a ring that is turned to almost a whole one is empty, and nobody says so"]
fn a_ring_that_is_almost_whole_is_full() {
    let p = drawn(W, |d| _ = d.circle((3.0, 0.0), 1.0)).unwrap();
    let angle = TAU - 1e-6;
    let b = revolve(&p, Vec3::ZERO, Vec3::Y, angle).unwrap();
    let middle = vec3(-3.0, 0.0, 0.0);
    assert!((mass(&b).volume - 3.0 * PI * angle).abs() < 1e-9, "{}", mass(&b).volume);
    assert!((winding(&b, middle) - 1.0).abs() < 1e-6);
    assert_eq!(contains(&b, middle, 1e-9), Side::In);
    check(&b, 1e-6).unwrap();
}

/// The same with a gap of 1.5e-5. The volume is right, and still nothing is inside.
#[test]
#[ignore = "contains says out in the middle of a ring that is turned to almost a whole one"]
fn the_middle_of_a_ring_that_is_almost_whole_is_inside() {
    let p = drawn(W, |d| _ = d.circle((3.0, 0.0), 1.0)).unwrap();
    let b = revolve(&p, Vec3::ZERO, Vec3::Y, TAU - 5e-6).unwrap();
    assert_eq!(contains(&b, vec3(-3.0, 0.01, 0.0), 1e-9), Side::In);
}

/// The two ends are 3e-9 apart, so they touch. A square is refused then.
#[test]
#[ignore = "revolve refuses to bring the ends of a circle closer than the tolerance only for profiles with corners"]
fn a_circle_whose_ends_would_touch_is_refused() {
    let turned = |draw: &dyn Fn(&mut Draw)| {
        revolve(&drawn(W, draw).unwrap(), Vec3::ZERO, Vec3::Y, TAU - 1e-9).map(|_| ())
    };
    let square = turned(&|d| _ = d.rectangle((2.0, 0.0), (4.0, 1.0)));
    assert!(matches!(square, Err(SweepError::TooThin(_))));
    let circle = turned(&|d| _ = d.circle((3.0, 0.0), 1.0));
    assert!(matches!(circle, Err(SweepError::TooThin(_))));
}

/// The volume of half a turn is pi squared, or the turn is refused.
#[test]
#[ignore = "a circle that touches the axis gives half of the volume, and a body that check refuses"]
fn a_circle_that_touches_the_axis() {
    let p = drawn(W, |d| _ = d.circle((1.0, 0.0), 1.0)).unwrap();
    for angle in [PI, 1.0, TAU] {
        if let Ok(b) = revolve(&p, Vec3::ZERO, Vec3::Y, angle) {
            let got = mass(&b).volume;
            assert!((got - PI * angle).abs() < 1e-9, "{got} by {angle}");
            assert_eq!(check(&b, 1e-6), Ok(()), "by {angle}");
        }
    }
}

/// A slot turned by half a turn. The point is 0.001 inside the inner wall and 0.001
/// behind the start, at the height where that wall goes over into the round top.
#[test]
#[ignore = "the winding is a half at a point that is level with a smooth edge of a turned slot"]
fn a_point_level_with_a_smooth_edge() {
    let p = drawn(W, |d| _ = d.slot((5.5, 0.0), (5.5, 1.0), 0.5)).unwrap();
    let b = revolve(&p, Vec3::ZERO, Vec3::Y, PI).unwrap();
    let w = winding(&b, vec3(5.001, 1.0, -0.001));
    assert!((w - 1.0).abs() < 1e-6, "{w}");
}

/// The same with an inner wall at 0.01 from the axis. The point is 1e-5 inside the round
/// top and 5e-5 behind the start.
#[test]
#[ignore = "the winding is 2 next to the inside of a tube that nearly reaches its axis"]
fn a_point_next_to_a_tube_with_a_narrow_hole() {
    let p = drawn(W, |d| _ = d.slot((0.51, 0.0), (0.51, 1.0), 0.5)).unwrap();
    let b = revolve(&p, Vec3::ZERO, Vec3::Y, 1.2).unwrap();
    let point = vec3(0.01001, 1.0001, -5e-5);
    assert_eq!(contains(&b, point, 1e-9), Side::In);
    let w = winding(&b, point);
    assert!((w - 1.0).abs() < 1e-6, "{w}");
}
