//! Blends that are wider than a step beside them.
//!
//! Where the wall of the step ends in an edge that turns the other way, the
//! ball rests on that edge, and the section is an arc from there. Where it ends
//! in one that turns the same way, the arc keeps its place and the face beyond
//! cuts it off.

use super::*;
use heartwood::topo::EdgeGeom;

/// Radius of the blends and height of the steps.
const R: f64 = 2.0;
const H: f64 = 1.0;

/// Integral over the depth of a step.
fn sum(f: impl Fn(f64) -> f64) -> f64 {
    // Simpson after y = H s^2, which tames the root at zero.
    const N: usize = 1000;
    let g = |k: usize| {
        let s = k as f64 / N as f64;
        let w = [2.0, 4.0][k % 2] - if k == 0 || k == N { 1.0 } else { 0.0 };
        w * 2.0 * s * f(H * s * s)
    };
    (0..=N).map(g).sum::<f64>() * H / (3 * N) as f64
}

fn arc(y: f64) -> f64 {
    (y * (2.0 * R - y)).sqrt()
}
/// How far a ball that rests on the foot of the step takes the wall back.
fn rest(y: f64) -> f64 {
    arc(H) - arc(y)
}
/// The same for a ball that touches where the wall would go on.
fn cut_off(y: f64) -> f64 {
    R - arc(y)
}
/// And for a chamfer of the same size.
fn slope(y: f64) -> f64 {
    R - y
}

const LIFT: f64 = 4.0;

fn plate() -> Body {
    block(&Frame::WORLD, vec3(20.0, 20.0, LIFT))
}
fn on_plate(b: &Body) -> Body {
    union(&plate(), b).unwrap()
}
fn boss() -> Body {
    on_plate(&block(&Frame::WORLD.at(vec3(5.0, 5.0, 3.0)), vec3(8.0, 9.0, 1.0 + H)))
}
fn puck() -> Body {
    on_plate(&cylinder(&Frame::WORLD.at(vec3(9.0, 9.0, 3.0)), 6.0, 1.0 + H))
}
fn step() -> Body {
    on_plate(&block(&Frame::WORLD.at(vec3(0.0, 0.0, 3.0)), vec3(8.0, 20.0, 1.0 + H)))
}
fn sheet() -> Body {
    block(&Frame::WORLD.at(vec3(0.0, 0.0, LIFT)), vec3(20.0, 15.0, H))
}

fn level(g: &EdgeGeom, z: f64) -> bool {
    (g.start().z - z).abs() < 1e-9 && (g.end().z - z).abs() < 1e-9
}
fn top(g: &EdgeGeom) -> bool {
    level(g, LIFT + H)
}
/// The foot of something on the plate, which leaves out the rim of the plate.
fn foot(g: &EdgeGeom) -> bool {
    let p = g.mid();
    level(g, LIFT) && p.x > 0.5 && p.x < 19.5 && p.y > 0.5 && p.y < 19.5
}
fn along(g: &EdgeGeom, axis: Vec3, at: f64) -> bool {
    (g.start().dot(axis) - at).abs() < 1e-9 && (g.end().dot(axis) - at).abs() < 1e-9
}

#[track_caller]
fn run(b: &Body, pick: impl Fn(&EdgeGeom) -> bool, flat: bool, volume: f64) {
    let turn = Transform::rotate(vec3(3.0, -7.0, 2.0), vec3(1.0, 0.4, -0.7).unit(), 1.1);
    for (tr, k) in
        [(Transform::IDENTITY, 1.0), (turn, 1.0), (Transform::scale(Vec3::ZERO, 2.0), 2.0)]
    {
        let moved = b.transformed(&tr);
        // Ask about the edges where they came from.
        let mids: Vec<Point> =
            b.edges().filter(|e| pick(&e.1.geom)).map(|e| tr.point(e.1.geom.mid())).collect();
        assert!(!mids.is_empty());
        let list = edges_where(&moved, |p| mids.iter().any(|m| m.dist(p) < 1e-8));
        assert_eq!(list.len(), mids.len());
        let got = if flat {
            cut(&moved, &list, Chamfer::Equal(k * R))
        } else {
            round(&moved, &list, k * R)
        };
        let got = got.unwrap();
        sound(&got);
        let (v, want) = (mass(&got).volume, volume * k * k * k);
        assert!((v - want).abs() < 1e-11 * want, "volume {v}, expected {want}");
    }
}

#[test]
fn rims_of_a_low_boss() {
    let b = boss();
    let base = 400.0 * LIFT;
    let v = |inset: fn(f64) -> f64| sum(|y| (8.0 - 2.0 * inset(y)) * (9.0 - 2.0 * inset(y)));
    run(&b, top, false, base + v(rest));
    run(&b, top, true, base + v(slope));
    // One side, and two that meet.
    let left = |g: &EdgeGeom| top(g) && along(g, Vec3::X, 5.0);
    let front = |g: &EdgeGeom| top(g) && along(g, Vec3::Y, 5.0);
    run(&b, left, false, base + 72.0 * H - 9.0 * sum(rest));
    let v = sum(|y| (8.0 - rest(y)) * (9.0 - rest(y)));
    run(&b, |g| left(g) || front(g), false, base + v);
}

#[test]
fn foot_of_a_low_boss() {
    let b = boss();
    let v = |out: fn(f64) -> f64| sum(|y| (8.0 + 2.0 * out(y)) * (9.0 + 2.0 * out(y)));
    run(&b, foot, false, 400.0 * LIFT + v(rest));
    run(&b, foot, true, 400.0 * LIFT + v(slope));
}

#[test]
fn a_low_round_boss() {
    let b = puck();
    let v = |f: fn(f64) -> f64, k: f64| 400.0 * LIFT + sum(|y| PI * (6.0 - k * f(y)).powi(2));
    run(&b, top, false, v(rest, 1.0));
    run(&b, top, true, v(slope, 1.0));
    run(&b, foot, false, v(rest, -1.0));
    run(&b, foot, true, v(slope, -1.0));
}

#[test]
fn a_step_across_a_plate() {
    let b = step();
    let edge = |z: f64| move |g: &EdgeGeom| level(g, z) && along(g, Vec3::X, 8.0);
    let base = 400.0 * LIFT + 160.0 * H;
    run(&b, edge(LIFT + H), false, base - 20.0 * sum(rest));
    run(&b, edge(LIFT), false, base + 20.0 * sum(rest));
    run(&b, edge(LIFT + H), true, base - 20.0 * sum(slope));
}

#[test]
fn rims_of_thin_plates() {
    let b = sheet();
    let v = |inset: fn(f64) -> f64| sum(|y| (20.0 - 2.0 * inset(y)) * (15.0 - 2.0 * inset(y)));
    run(&b, top, false, v(cut_off));
    run(&b, top, true, v(slope));
    let disc = cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, LIFT)), 7.0, H);
    run(&disc, top, false, sum(|y| PI * (7.0 - cut_off(y)).powi(2)));
    run(&disc, top, true, sum(|y| PI * (7.0 - slope(y)).powi(2)));
}

#[test]
fn a_thin_plate_with_round_corners() {
    let upright: Vec<EdgeId> =
        edges_where(&sheet(), |p| p.z > LIFT + 0.1 * H && p.z < LIFT + 0.9 * H);
    let b = round(&sheet(), &upright, 3.0).unwrap();
    let v = sum(|y| {
        let i = cut_off(y);
        (20.0 - 2.0 * i) * (15.0 - 2.0 * i) - (4.0 - PI) * (3.0 - i).powi(2)
    });
    run(&b, top, false, v);
}

/// The ball would turn on the spot if the boss were high enough. Here it rests
/// on the foot, and its contact with the top is a small circle.
#[test]
fn a_low_boss_as_wide_as_the_ball() {
    let plate = block(&Frame::WORLD, vec3(20.0, 20.0, 7.0));
    let boss = cylinder(&Frame::WORLD.at(vec3(9.0, 10.0, 6.0)), 3.0, 2.0);
    let b = union(&plate, &boss).unwrap();
    let rim = edges_where(&b, |p| p.z == 8.0);
    let c = round(&b, &rim, 3.0).unwrap();
    sound(&c);
    // The ball goes through the foot, one unit below the top, so it touches the
    // top at this distance from the axis.
    let a = 3.0 - 5f64.sqrt();
    let height = |x: f64| if x < a { 1.0 } else { (9.0 - (x - a) * (x - a)).sqrt() - 2.0 };
    let n = 200_000;
    let ring = |k: usize| {
        let x = 3.0 * (k as f64 + 0.5) / n as f64;
        2.0 * PI * x * height(x) * 3.0 / n as f64
    };
    let v = 2800.0 + (0..n).map(ring).sum::<f64>();
    assert!((mass(&c).volume - v).abs() < 1e-7, "{} and not {v}", mass(&c).volume);
    assert_eq!((c.face_count(), c.edge_count()), (8, 14));
}

/// A chamfer at the rim of a pocket, wider than the wall beside it.
#[test]
fn a_pocket_with_a_thin_wall() {
    let b = block(&Frame::WORLD, vec3(20.0, 20.0, 8.0));
    let pocket = block(&Frame::WORLD.at(vec3(5.0, 5.0, 6.5)), vec3(14.6, 5.0, 3.0));
    let b = subtract(&b, &pocket).unwrap();
    let rim = edges_where(&b, |p| (p.x - 19.6).abs() < 1e-9 && p.z == 8.0);
    assert_eq!(rim.len(), 1);
    for d in [1.0, 2.6] {
        let r = cut(&b, &rim, Chamfer::Equal(d));
        assert!(matches!(r, Err(BlendError::Blocked { .. })), "{d}: {:?}", r.err());
        let r = round(&b, &rim, d);
        assert!(matches!(r, Err(BlendError::Blocked { .. })), "{d}: {:?}", r.err());
    }
}

/// A notch in the rim of a block, with both the end and the floor of the notch
/// narrower than the ball. The strips would take out two walls that meet.
#[test]
fn two_walls_of_a_notch_that_are_both_too_narrow() {
    let b = block(&Frame::WORLD, vec3(14.0, 13.0, 14.0));
    let b = subtract(&b, &block(&Frame::WORLD.at(vec3(13.0, 6.0, 12.0)), vec3(4.0, 3.0, 4.0)));
    let b = b.unwrap();
    let floor = edges_where(&b, |p| p.x == 14.0 && p.z == 12.0);
    for y in [6.0, 9.0] {
        let end = edges_where(&b, |p| p.y == y && p.z == 14.0);
        let both = [floor[0], end[0]];
        assert_eq!((floor.len(), end.len()), (1, 1));
        for r in [2.5, 3.5] {
            assert!(matches!(round(&b, &both, r), Err(BlendError::TooLarge { .. })), "{r}");
        }
        sound(&round(&b, &both, 0.4).unwrap());
    }
}

/// A narrow wall between an open tunnel and a ledge. The tunnel dips a little
/// below the ledge. A chamfer with its contact past the dip once took the ledge
/// straight across it, and so filled it.
#[test]
fn a_tunnel_that_dips_below_the_ledge() {
    let p = [(0.0, 0.0), (16.0, 0.0), (16.0, 5.0), (9.5, 5.0), (9.5, 20.0), (0.0, 20.0)];
    let b = prism(&Frame::WORLD, &p.map(|(x, y)| vec2(x, y)), 6.0);
    let b = subtract(&b, &cylinder(&Frame::WORLD.at(vec3(6.0, 10.0, -1.0)), 5.1, 8.0)).unwrap();
    // The other rim of the tunnel is at 13.7.
    let is_rim = |p: Point| (p.x - 9.5).abs() < 1e-9 && p.y > 5.1 && p.y < 10.0;
    let edge = edges_where(&b, |p| is_rim(p) && p.z > 1.0 && p.z < 5.0);
    assert_eq!(edge.len(), 1);
    // Along the tunnel it is 2.84 to the dip and 4.87 to its far end.
    for (size, fits) in [(1.0, true), (2.0, true), (2.8, true), (4.0, false), (5.2, false)] {
        match cut(&b, &edge, Chamfer::Equal(size)) {
            Ok(c) if fits => sound(&c),
            Err(BlendError::TooLarge { .. }) if !fits => {}
            r => panic!("{size}: {:?}", r.map(|c| mass(&c).volume)),
        }
    }
}

/// The strip that covers a narrow wall goes before one that ends at the wall.
#[test]
fn a_narrow_wall_goes_first() {
    let p = [(0.0, 0.0), (16.0, 0.0), (16.0, 7.0), (7.0, 7.0), (7.0, 7.0 + H), (0.0, 7.0 + H)];
    let b = prism(&Frame::WORLD, &p.map(|(x, y)| vec2(x, y)), 6.0);
    let near = |x: f64, y: f64| (x - y).abs() < 1e-9;
    let upright = edges_where(&b, |p| near(p.x, 7.0) && near(p.y, 7.0 + H));
    let top = edges_where(&b, |p| near(p.y, 7.0) && near(p.z, 6.0));
    let all = [upright[0], top[0]];
    type Cut = fn(&Body, &[EdgeId]) -> Result<Body, BlendError>;
    let kinds: [Cut; 2] = [|b, e| round(b, e, R), |b, e| cut(b, e, Chamfer::Equal(R))];
    for blend in kinds {
        let once = blend(&b, &all).unwrap();
        sound(&once);
        let after = blend(&blend(&b, &upright).unwrap(), &top).unwrap();
        let (v, w) = (mass(&once).volume, mass(&after).volume);
        assert!((v - w).abs() < 1e-11 * v, "{v} at once, {w} one after the other");
        // The other way round the wall is no longer the same all along.
        let first = blend(&b, &top).unwrap();
        let e = blend(&first, &upright).unwrap_err();
        assert!(matches!(e, BlendError::TooLarge { edge, .. } if edge == upright[0]), "{e:?}");
    }
}
