//! Bodies and results of booleans with one fault each, for the audit.

#[path = "common/lists.rs"]
mod lists;

use heartwood::audit::{AuditFailure, audit_body, audit_boolean, winding};
use heartwood::geom::Surface;
use heartwood::math::{Frame, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::{block, cylinder, sphere};
use heartwood::topo::{Body, CheckError};
use lists::{Lists, walled_ring};

const W: Frame = Frame::WORLD;

fn cube(at: Vec3, side: f64) -> Body {
    block(&W.at(at), Vec3::splat(side))
}
fn both(mut a: Body, b: &Body) -> Body {
    a.append(b);
    a
}
fn turned(b: &Body) -> Body {
    Lists::of(b).turned().body()
}

/// A square of 2 by 2 at the height 0 in the middle of a pile of plates. Seen from
/// there, the next plane is always 1.8 times as far as the last one, on both sides. So
/// a point at any distance from the square is close to one of the other planes.
fn pile() -> Body {
    let steps: Vec<f64> = (0..10).map(|k| 1.5e-4 * heartwood::math::powi(1.8, k)).collect();
    let mut at: Vec<f64> = steps.iter().map(|h| -h).chain([0.0]).chain(steps.clone()).collect();
    at.push(0.1);
    at.sort_unstable_by(f64::total_cmp);
    let plate = |w: &[f64]| block(&W.at(Vec3::Z * w[0]), vec3(2.0, 2.0, w[1] - w[0]));
    at.chunks(2).map(plate).fold(Body::new(), |x, y| both(x, &y))
}

#[test]
fn faces_without_room_beside_them_are_counted() {
    assert_eq!(audit_body(&cube(Vec3::ZERO, 2.0)), Ok(0));
    let unseen = audit_body(&pile()).unwrap();
    assert!(unseen >= 1);
    let far = cube(vec3(0.0, 0.0, 5.0), 2.0);
    let all = both(pile(), &far);
    for (a, b) in [(&pile(), &far), (&far, &pile())] {
        let got = audit_boolean(a, b, &all, |x, y| x || y, 0, 3).unwrap();
        assert!(got >= 1);
    }
}

/// A step of 1e-6 in the top of a block. A point next to it that is clear of the two
/// tops does not exist, so the audit cannot have looked at it.
#[test]
#[ignore = "audit_body takes a point beyond the end of a narrow face for one beside it"]
fn a_step_too_low_to_be_seen_is_counted() {
    let corners =
        [(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (2.0, 1.0), (2.0, 1.0 + 1e-6), (0.0, 1.0 + 1e-6)];
    let step = heartwood::primitives::prism(&W, &corners.map(|(x, y)| vec2(x, y)), 3.0);
    assert_eq!(audit_body(&step), Ok(1));
}

/// A hole through a plate was forgotten. The drill is 3 long and sticks out of the plate
/// by 1 on both sides. The points next to its wall are all within a third of its length
/// of one of its ends, so none of them is in the plate. Of 200 seeds, 192 miss it.
#[test]
#[ignore = "audit_boolean does not see that a hole is missing when the drill sticks out by a third"]
fn a_forgotten_hole_is_found() {
    let plate = block(&W, vec3(10.0, 10.0, 1.0));
    let drill = cylinder(&W.at(vec3(5.0, 5.0, -1.0)), 0.1, 3.0);
    for seed in 0..5 {
        assert!(audit_boolean(&plate, &drill, &plate, |x, y| x && !y, 1000, seed).is_err());
    }
}

#[test]
fn single_bodies_are_refused_for_the_right_reason() {
    use AuditFailure::*;
    let at = |x: f64| cube(Vec3::splat(x), 1.0);
    let outer = cube(Vec3::ZERO, 4.0);
    let tilted = |x: f64| {
        let mut l = Lists::of(&outer);
        l.faces[0].0 = Surface::Plane(Frame::from_z(Vec3::ZERO, vec3(x, 0.0, -1.0)));
        l.body()
    };
    let mut open = Lists::of(&outer);
    open.faces.pop();
    let mut turn = Lists::of(&outer);
    turn.faces[0].1 = false;
    let mut wide = Lists::of(&cylinder(&W, 1.0, 2.0));
    wide.faces[0].0 = Surface::Cylinder { f: W, r: 1.5 };
    let wide = wide.body();
    macro_rules! refused {
        ($($body:expr => $why:pat,)+) => {$({
            let got = audit_body(&$body);
            assert!(matches!(got, Err($why)), "{}: {got:?}", stringify!($body));
        })+};
    }
    refused! {
        open.body() => Broken(CheckError::EdgeUses(..)),
        turn.body() => InsideOutFace(..),
        // The bottom leans away from its edges by 1e-3.
        tilted(1e-3) => Open(_),
        both(outer.clone(), &at(1.0)) => Winding { .. },
        both(outer.clone(), &turned(&at(5.0))) => Winding { .. },
        // One lies on the other, as deep as the surfaces go.
        both(outer.clone(), &turned(&outer)) => Sides(..),
        both(outer.clone(), &cube(Vec3::X * 4.0, 4.0)) => Sides(..),
        // The surface of a ring with a lid on top of the tube. It is no boundary of
        // anything, and its volume shows that.
        walled_ring(&W, 3.0, 1.0, &[(0.0, true), (1.0, true), (3.0, false), (4.0, false)]).body() => Volume { .. },
        // The wall is so wide that the volume does not fit into the box of the edges.
        wide => Volume { .. },
        // The same ring with one wall the other way round has no volume at all.
        walled_ring(&W, 3.0, 1.0, &[(0.0, false)]).body() => InsideOutShell(..),
        sphere(&W.at(Vec3::X * 1.1e7), 1.0) => TooFar,
    }
    // A lump in a void in a block.
    let nested = both(both(outer.clone(), &turned(&cube(Vec3::splat(1.0), 2.0))), &at(1.5));
    assert_eq!(audit_body(&nested), Ok(0));
    assert_eq!(audit_body(&sphere(&W.at(Vec3::X * 9e6), 1.0)), Ok(0));
}

/// How often a cube winds around a point when one side of it is turned over. Seen from
/// the height h over its middle, a square of side 2 covers 4 asin(1 / (1 + h^2)).
#[test]
fn a_cube_with_one_side_turned_over() {
    let mut l = Lists::of(&cube(Vec3::splat(-1.0), 2.0));
    let one = Lists { faces: vec![l.faces[1].clone()], ..Lists::default() }.turned();
    l.faces[1] = one.faces[0].clone();
    let b = l.body();
    let covers = |h: f64| heartwood::math::asin(1.0 / (1.0 + h * h)) / std::f64::consts::PI;
    assert!((winding(&b, Vec3::ZERO) - 2.0 / 3.0).abs() < 1e-13);
    for h in [0.1, 1.0, 5.0] {
        // From outside the top looks away, so it counts below zero where it is right.
        let got = winding(&b, Vec3::Z * (1.0 + h));
        assert!((got - 2.0 * covers(h)).abs() < 1e-13, "{h}: {got} {}", covers(h));
        let got = winding(&b, Vec3::Z * (1.0 - h));
        let want = if h < 2.0 { 1.0 - 2.0 * covers(h) } else { -2.0 * covers(h) };
        assert!((got - want).abs() < 1e-13, "{h}: {got} {want}");
    }
}

/// Close to a round wall the half line of the formula runs past the rim at that small
/// distance. The answer keeps its digits all the same.
#[test]
fn the_winding_close_to_round_walls() {
    let rod = cylinder(&W, 1.0, 2.0);
    let cone = heartwood::primitives::cone(&W, 1.0, 0.4, 2.0);
    for away in [1e-2, 1e-3, 3e-4, 1.1e-4, 1e-5, 1e-7] {
        for i in 0..40 {
            let (s, c) = heartwood::math::sin_cos(0.37 * i as f64);
            let z = 0.02 + 0.049 * i as f64;
            for (b, r) in [(&rod, 1.0), (&cone, 1.0 - 0.3 * z)] {
                for (way, want) in [(1.0 - away, 1.0), (1.0 + away, 0.0)] {
                    let w = winding(b, vec3(c * r * way, s * r * way, z));
                    assert!((w - want).abs() < 1e-9, "{away} {i}: {w}");
                }
            }
        }
    }
}

#[test]
fn results_with_one_mistake_are_refused() {
    let union = |x, y| x || y;
    let (a, b) = (cube(Vec3::ZERO, 1.0), cube(Vec3::splat(9.0), 1.0));
    let right = both(a.clone(), &b);
    assert_eq!(audit_boolean(&a, &b, &right, union, 300, 1), Ok(0));
    let wrong = |x: &Body, y: &Body, r: &Body, op: fn(bool, bool) -> bool, samples: usize| {
        let got = audit_boolean(x, y, r, op, samples, 1);
        assert!(matches!(got, Err(AuditFailure::Wrong { .. })), "{got:?}");
    };
    // A ball where there is nothing, far from all faces of both.
    wrong(&a, &b, &both(right.clone(), &sphere(&W.at(Vec3::splat(5.0)), 2.5)), union, 300);
    // Twelve balls are missing. There is a point next to every face, even if nobody asks
    // for more, and it is inside every other time.
    let ball = |i: i32| sphere(&W.at(Vec3::X * (3.0 * i as f64)), 1.0);
    let (one, many) = (ball(0), (1..13).fold(Body::new(), |x, i| both(x, &ball(i))));
    wrong(&one, &many, &one, union, 0);
    wrong(&many, &one, &one, union, 0);
    // A corner that reaches 0.01 into the other solid. No other place shows it.
    let (big, next) = (cube(Vec3::ZERO, 10.0), cube(Vec3::splat(9.99), 10.0));
    wrong(&big, &next, &Body::new(), |x, y| x && y, 0);
    // An input with a side missing is no solid.
    let mut open = Lists::of(&big);
    open.faces.pop();
    let got = audit_boolean(&open.body(), &b, &open.body(), union, 50, 1);
    assert!(matches!(got, Err(AuditFailure::Winding { .. })), "{got:?}");
}

/// The least that the audit has to do: tell a rod from one with a wall that is wider
/// than its two ends.
#[test]
#[ignore = "audit_body does not see that the wall of a rod is a tenth wider than its ends"]
fn a_wall_beside_its_edges_is_a_gap() {
    let mut l = Lists::of(&cylinder(&W, 1.0, 2.0));
    l.faces[0].0 = Surface::Cylinder { f: W, r: 1.1 };
    assert!(audit_body(&l.body()).is_err());
}

/// One wall across the tube of a ring. Whoever goes round comes from one side of it to
/// the other, so it parts nothing, and the two faces bound no solid.
#[test]
#[ignore = "a ring with one wall across its tube passes check and audit_body"]
fn a_ring_with_one_wall_is_no_solid() {
    let b = walled_ring(&W, 3.0, 1.0, &[(0.0, true)]).body();
    assert!(heartwood::topo::check(&b, 1e-6).is_err() && audit_body(&b).is_err());
}

/// A ball whose face lies above one circle and below another one that is lower.
#[test]
#[ignore = "check takes two circles on a ball for one region although they contradict each other"]
fn circles_on_a_ball_that_contradict_each_other() {
    use heartwood::geom::Curve;
    let ring = |z: f64| {
        let c = Curve::circle(W.at(Vec3::Z * z), (1.0 - z * z).sqrt());
        (heartwood::topo::EdgeGeom::new(c, 0.0, std::f64::consts::TAU), vec![])
    };
    let up = |z: f64| Surface::Plane(W.at(Vec3::Z * z));
    let l = Lists {
        verts: vec![],
        edges: vec![ring(-0.5), ring(0.3)],
        faces: vec![
            (Surface::Sphere { f: W, r: 1.0 }, true, vec![vec![(0, false)], vec![(1, false)]]),
            (up(-0.5), true, vec![vec![(0, true)]]),
            (up(0.3), true, vec![vec![(1, true)]]),
        ],
    };
    assert_eq!(
        heartwood::topo::check(&l.body(), 1e-6),
        Err(CheckError::Loops(heartwood::topo::FaceId(0)))
    );
}
