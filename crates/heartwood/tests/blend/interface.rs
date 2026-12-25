//! What a caller can rely on: errors that name the edge, handles that stay, and
//! a result that does not depend on the order of the edges.

use super::*;
use heartwood::convert::to_nurbs_where;
use heartwood::topo::{FaceId, VertId};

fn at(b: &Body, x: Option<f64>, y: Option<f64>, z: Option<f64>) -> EdgeId {
    let near = |a: f64, b: Option<f64>| b.is_none_or(|b| (a - b).abs() < 1e-9);
    let list = edges_where(b, |p| near(p.x, x) && near(p.y, y) && near(p.z, z));
    assert_eq!(list.len(), 1);
    list[0]
}

fn limit(r: Result<Body, BlendError>, edge: EdgeId) -> f64 {
    match r {
        Err(BlendError::TooLarge { edge: e, limit: Some(l) }) if e == edge => l,
        r => panic!("expected a limit for {edge:?}, got {:?}", r.map(|_| ())),
    }
}

#[test]
fn bad_input() {
    let b = test_block();
    let e = all_edges(&b)[0];
    let gone = EdgeId(999);
    assert_eq!(fillet(&b, &[(gone, 1.0)]).err(), Some(BlendError::NoSuchEdge(gone)));
    assert_eq!(fillet(&b, &[(e, 1.0), (e, 2.0)]).err(), Some(BlendError::Repeated(e)));
    for r in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(fillet(&b, &[(e, r)]).err(), Some(BlendError::BadSize(e)), "{r}");
        for c in [Chamfer::Equal(r), Chamfer::Setbacks(1.0, r), Chamfer::Angle(1.0, r)] {
            assert_eq!(chamfer(&b, &[(e, c)]).err(), Some(BlendError::BadSize(e)), "{c:?}");
        }
    }
    // Nothing to do gives the body back.
    expect(&fillet(&b, &[]).unwrap(), 24000.0, (6, 12, 8));
}

/// The checks of a result are made for exact edges and for planes, cylinders,
/// cones, spheres and tori. Anything else is refused.
#[test]
fn loose_and_free_form_bodies() {
    let b = test_block();
    let e = all_edges(&b)[0];
    let mut loose = b.clone();
    loose.add_vertex_tol(vec3(1.0, 1.0, 1.0), 1e-4);
    assert_eq!(round(&loose, &[e], 1.0).err(), Some(BlendError::Loose(e)));

    let height = b.bbox().max.z;
    let is_top = |f: FaceId| b.face(f).normal(Vec3::ZERO).z > 0.5;
    let free = to_nurbs_where(&b, is_top).unwrap();
    // The rim of the free-form face, an edge that ends there, and one far away.
    let rim = edges_where(&free, |p| (p.z - height).abs() < 1e-9)[0];
    let upright = edges_where(&free, |p| p.z > 1e-9 && p.z < height - 1e-9)[0];
    for e in [rim, upright] {
        assert_eq!(round(&free, &[e], 1.0).err(), Some(BlendError::Unsupported(e)));
        let flat = cut(&free, &[e], Chamfer::Equal(1.0));
        assert_eq!(flat.err(), Some(BlendError::Unsupported(e)));
    }
    let floor = edges_where(&free, |p| p.z.abs() < 1e-9);
    assert_eq!(floor.len(), 4);
    sound(&round(&free, &floor, 1.0).unwrap());
}

#[test]
fn smooth_edges() {
    let b = bracket_fillet1();
    let e = edges_where(&b, |p| p.y > 0.1 && p.y < 29.9 && (p.x - 14.0).abs() < 1e-9)[0];
    assert_eq!(round(&b, &[e], 1.0).err(), Some(BlendError::Smooth(e)));
}

#[test]
fn a_blend_has_to_follow_a_smooth_chain() {
    let b = bracket_fillet1();
    let rim = edges_where(&b, |p| p.y.abs() < 1e-9);
    let one = rim[0];
    let chain = smooth_chain(&b, &[one]);
    assert!(chain.len() > 1);
    match round(&b, &[one], 1.0) {
        Err(BlendError::Continues { edge, next }) => {
            assert_eq!(edge, one);
            assert!(chain.contains(&next));
        }
        r => panic!("{:?}", r.map(|_| ())),
    }
    sound(&round(&b, &chain, 1.0).unwrap());
}

#[test]
fn edges_without_an_analytic_blend() {
    // Two cylinders that cross.
    let b = union(
        &cylinder(&Frame::from_z(vec3(0.0, 0.0, -9.0), Vec3::Z), 4.0, 18.0),
        &cylinder(&Frame::from_z(vec3(0.0, 0.0, 0.0), Vec3::X), 2.0, 12.0),
    )
    .unwrap();
    let e = edges_where(&b, |p| p.x > 1.0 && p.x < 5.0 && p.z.abs() < 2.5)[0];
    assert_eq!(round(&b, &[e], 0.5).err(), Some(BlendError::Unsupported(e)));
    assert_eq!(cut(&b, &[e], Chamfer::Equal(0.5)).err(), Some(BlendError::Unsupported(e)));
}

#[test]
fn limits() {
    // The ball no longer touches the short leg.
    let b = bracket();
    let e = at(&b, Some(8.0), None, Some(8.0));
    assert!(matches!(round(&b, &[e], 40.0), Err(BlendError::TooLarge { .. })));
    // A ball that does not fit into a groove.
    let groove = subtract(
        &test_block(),
        &cylinder(
            &Frame::from_z(vec3(20.0, 15.0, 20.0), Vec3::Z).at(vec3(20.0, 15.0, 10.0)),
            5.0,
            20.0,
        ),
    )
    .unwrap();
    let floor = edges_where(&groove, |p| (p.z - 10.0).abs() < 1e-9)[0];
    let l = limit(round(&groove, &[floor], 6.0), floor);
    assert!((l - 5.0).abs() < 1e-6, "{l}");
    sound(&round(&groove, &[floor], l * 0.999).unwrap());
}

#[test]
fn the_order_of_the_edges_does_not_matter() {
    let b = bracket();
    let rim = edges_where(&b, |p| p.y.abs() < 1e-9);
    let inner = at(&b, Some(8.0), None, Some(8.0));
    let mut list: Vec<(EdgeId, f64)> = rim.iter().map(|&e| (e, 1.5)).collect();
    list.push((inner, 4.0));
    let want = fillet(&b, &list).unwrap();
    sound(&want);
    for k in 1..list.len() {
        list.rotate_left(1);
        if k % 2 == 1 {
            list.swap(0, 3);
        }
        let got = fillet(&b, &list).unwrap();
        assert!((mass(&got).volume - mass(&want).volume).abs() < 1e-9);
        assert_eq!(got.face_count(), want.face_count());
        assert_eq!(got.edge_count(), want.edge_count());
    }
}

#[test]
fn everything_else_keeps_its_handle_and_its_storage() {
    let b = bracket();
    let e = at(&b, Some(8.0), None, Some(8.0));
    let c = round(&b, &[e], 3.0).unwrap();
    let [f, g] = edge_faces(&b, e).unwrap();
    let ends = b.edge(e).v;
    let touched = |id: FaceId| {
        id == f
            || id == g
            || b.face(id).fins().any(|x| b.edge(x.edge).v.iter().any(|v| ends.contains(v)))
    };
    let mut kept = 0;
    for (id, face) in b.faces() {
        // Every old face is there, with the same surface.
        assert_eq!(c.face(id).surface, face.surface);
        if !touched(id) {
            assert!(std::ptr::eq(face, c.face(id)), "face {} was copied", id.0);
            kept += 1;
        }
    }
    assert!(kept >= 2);
    for (id, edge) in b.edges().filter(|x| x.0 != e) {
        let new = c.edge(id);
        if edge.v.iter().all(|v| !ends.contains(v)) {
            assert_eq!(new.v, edge.v);
            assert!(std::ptr::eq(&*new.geom, &*edge.geom), "edge {} was copied", id.0);
        }
    }
    let left: Vec<VertId> = c.vertices().map(|v| v.0).collect();
    assert!(ends.iter().all(|v| !left.contains(v)));
}

#[test]
fn a_contact_that_just_touches_the_next_rim() {
    // Two pockets that overlap, near the side of a triangle. The contact circle
    // of the larger one, with radius 9, touches the rim of the smaller one from
    // outside, so two edges leave that point in the same direction.
    let (r, h) = (11.0, 6.0);
    let p: Vec<_> = (0..3)
        .map(|k| {
            let (s, c) = heartwood::math::sin_cos(0.65 + 2.0 * PI * k as f64 / 3.0);
            vec2(r * c, r * s)
        })
        .collect();
    let b = prism(&Frame::WORLD, &p, h);
    let pocket = |x: f64, y: f64, r: f64| cylinder(&Frame::WORLD.at(vec3(x, y, 1.0)), r, h);
    let b = subtract(&subtract(&b, &pocket(4.0, -10.0, 5.0)).unwrap(), &pocket(0.0, -7.0, 4.0))
        .unwrap();
    let e = edges_where(&b, |q| {
        q.z == h && (vec3(q.x - 4.0, q.y + 10.0, 0.0).norm() - 5.0).abs() < 1e-9
    });
    assert_eq!(e.len(), 1);
    let c = round(&b, &e, 4.0).unwrap();
    sound(&c);
    assert!(mass(&c).volume < mass(&b).volume);
    // Outside, on the far side of the touching point.
    let w = heartwood::audit::winding(&c, vec3(-7.38, -9.52, 2.63));
    assert!(w.abs() < 1e-6, "winds {w} times");
}

/// A hole that breaks through the wall next to an upright edge. All corners of
/// the notch lie in the part that a large round takes away, but the notch is
/// deeper than the round.
#[test]
fn a_notch_deeper_than_the_round() {
    let b = block(&Frame::WORLD, vec3(17.0, 24.0, 5.0));
    let hole = cylinder(&Frame::WORLD.at(vec3(2.309, 1.354, 1.0)), 2.0, 5.0);
    let b = subtract(&b, &hole).unwrap();
    let e = edges_where(&b, |p| p.x == 0.0 && p.y == 0.0);
    assert_eq!(e.len(), 1);
    assert!(matches!(round(&b, &e, 4.0), Err(BlendError::TooLarge { .. })));
    // A small one ends before the notch.
    sound(&round(&b, &e, 0.5).unwrap());
}

/// The same rim on both sides of a notch. A chamfer that is wider than the
/// notch would run on along the other piece.
#[test]
fn an_edge_that_goes_on_behind_a_notch() {
    let b = block(&Frame::WORLD, vec3(21.0, 28.0, 4.0));
    let hole = cylinder(&Frame::WORLD.at(vec3(21.0, 7.0, -1.0)), 1.0, 6.0);
    let b = subtract(&b, &hole).unwrap();
    let rim = edges_where(&b, |p| p.x == 21.0 && p.z == 4.0);
    assert_eq!(rim.len(), 2);
    for d in [2.0, 4.0] {
        let c = Chamfer::Equal(d);
        assert!(matches!(cut(&b, &rim[..1], c), Err(BlendError::TooLarge { .. })));
        assert!(matches!(round(&b, &rim[1..], d), Err(BlendError::TooLarge { .. })));
    }
    sound(&cut(&b, &rim[..1], Chamfer::Equal(0.8)).unwrap());
    sound(&cut(&b, &rim, Chamfer::Equal(0.8)).unwrap());
}

/// The contact on the floor of a hole is a circle that touches an inner corner
/// of the floor from inside. It has no end there.
#[test]
fn a_contact_around_an_inner_corner() {
    let l = [(0, 0), (24, 0), (24, 6), (6, 6), (6, 11), (0, 11)];
    let b = prism(&Frame::WORLD, &l.map(|(x, y)| vec2(x as f64, y as f64)), 16.0);
    let hole = cylinder(&Frame::WORLD.at(vec3(6.0, 5.0, 5.0)), 4.0, 12.0);
    let b = subtract(&b, &hole).unwrap();
    let rim = edges_where(&b, |p| p.z == 5.0 && (p.x - 6.0).hypot(p.y - 5.0) > 3.9);
    assert_eq!(rim.len(), 1);
    // A larger one would come around the corner and run into itself.
    assert!(matches!(round(&b, &rim, 3.5), Err(BlendError::TooLarge { .. })));
    for r in [1.0, 2.9, 3.0] {
        let c = round(&b, &rim, r).unwrap_or_else(|e| panic!("{r}: {e}"));
        sound(&c);
        assert!(mass(&c).volume > mass(&b).volume);
    }
}

/// A tunnel that touches an upright edge in one point. The parts of the body
/// above and below that point share a vertex, and only one part changes.
#[test]
fn parts_that_touch_in_a_vertex() {
    let p = [(0.0, 0.0), (19.0, 0.0), (19.0, 16.0), (2.0, 16.0)];
    let b = prism(&Frame::WORLD, &p.map(|(x, y)| vec2(x, y)), 9.0);
    let along = Frame { o: vec3(2.0, -1.0, 7.0), x: Vec3::X, y: -Vec3::Z, z: Vec3::Y };
    let b = subtract(&b, &cylinder(&along, 2.0, 18.0)).unwrap();
    sound(&b);
    let e = edges_where(&b, |p| p.x == 0.0 && p.y == 0.0 && p.z < 7.0);
    assert_eq!(e.len(), 1);
    let c = round(&b, &e, 2.0).unwrap();
    sound(&c);
    assert!(mass(&c).volume < mass(&b).volume);
}

/// A boss with a quarter cut away. The strip along one side of the cut ends on
/// the other side drawn on through the boss, and has to fit into the boss there.
#[test]
fn a_strip_that_ends_inside_a_round_face() {
    let b = block(&Frame::WORLD, vec3(20.0, 20.0, 10.0));
    let boss = cylinder(&Frame::WORLD.at(vec3(10.0, 10.0, 9.0)), 3.0, 6.0);
    let quarter = block(&Frame::WORLD.at(vec3(2.0, 2.0, 4.0)), vec3(7.0, 10.0, 20.0));
    let b = subtract(&union(&b, &boss).unwrap(), &quarter).unwrap();
    let e = edges_where(&b, |p| p.x == 9.0 && p.z == 15.0);
    assert_eq!(e.len(), 1);
    // The line y = 12 leaves the boss at x = 12.236.
    for r in [1.0, 3.2] {
        sound(&round(&b, &e, r).unwrap_or_else(|e| panic!("{r}: {e}")));
        sound(&cut(&b, &e, Chamfer::Equal(r)).unwrap_or_else(|e| panic!("{r}: {e}")));
    }
    for r in [3.3, 3.9] {
        assert!(matches!(round(&b, &e, r), Err(BlendError::TooLarge { .. })), "{r}");
        assert!(matches!(cut(&b, &e, Chamfer::Equal(r)), Err(BlendError::TooLarge { .. })), "{r}");
    }
}

/// The round rim of a boss that hangs over the corner of a block, seen from
/// below: two edges meet in an outer corner on the disc. The contacts of wide
/// strips cross each other only beyond the rim.
#[test]
fn strips_that_meet_outside_a_round_face() {
    let b = block(&Frame::WORLD, vec3(20.0, 20.0, 10.0));
    let boss = cylinder(&Frame::WORLD.at(vec3(18.0, 18.0, 9.0)), 5.0, 6.0);
    let b = union(&b, &boss).unwrap();
    let e = edges_where(&b, |p| p.z == 9.0 && (p.x == 20.0 || p.y == 20.0));
    assert_eq!(e.len(), 2);
    // The point (20 + r, 20 + r) leaves the disc at r = 1.536.
    for r in [0.5, 1.5] {
        sound(&cut(&b, &e, Chamfer::Equal(r)).unwrap_or_else(|e| panic!("{r}: {e}")));
        sound(&round(&b, &e, r).unwrap_or_else(|e| panic!("{r}: {e}")));
    }
    for r in [1.6, 2.5] {
        assert!(cut(&b, &e, Chamfer::Equal(r)).is_err(), "{r}");
        assert!(round(&b, &e, r).is_err(), "{r}");
    }
}

/// A crescent between two round walls. The contacts on its floor cross at an
/// ever smaller angle as the horn gets narrower.
#[test]
fn a_crescent_with_a_sharp_horn() {
    let a = cylinder(&Frame::WORLD, 3.25, 6.0);
    // The angle between the contacts is 13 degrees, then 1.7.
    for (x, fits) in [(2.65, true), (2.5031, true), (2.50001, false), (2.45, false)] {
        let hole = cylinder(&Frame::WORLD.at(vec3(x, 0.0, -1.0)), 3.25, 8.0);
        let b = subtract(&a, &hole).unwrap();
        let mut list = edges_where(&b, |p| p.z == 0.0);
        list.extend(edges_where(&b, |p| p.y > 0.0 && p.z > 0.0 && p.z < 6.0));
        list.dedup();
        assert_eq!(list.len(), 3);
        match round(&b, &list, 1.25) {
            Ok(c) => sound(&c),
            Err(e) => assert!(!fits, "{x}: {e}"),
        }
    }
}

/// A tunnel that cuts a notch into the bottom of a boss that hangs over the side
/// of a block. A strip along the notch that covers all of its wall would take
/// the end of the tunnel with it.
#[test]
fn a_notch_that_goes_on_as_a_tunnel() {
    let b = block(&Frame::WORLD, vec3(16.0, 5.0, 9.0));
    let boss = cylinder(&Frame::WORLD.at(vec3(9.75, 1.5, 8.0)), 2.75, 2.25);
    let along = Frame::from_z(vec3(13.0, -2.0, 7.125), Vec3::Y);
    let b = subtract(&union(&b, &boss).unwrap(), &cylinder(&along, 1.5, 18.0)).unwrap();
    let e = edges_where(&b, |p| p.z == 8.0 && (p.x - 11.781).abs() < 1e-3);
    assert_eq!(e.len(), 1);
    for r in [0.2, 1.0, 1.2] {
        sound(&round(&b, &e, r).unwrap_or_else(|e| panic!("{r}: {e}")));
    }
    for r in [1.5, 2.25] {
        assert!(matches!(round(&b, &e, r), Err(BlendError::TooLarge { .. })), "{r}");
    }
}

/// Simpson's rule.
fn sum(a: f64, b: f64, f: &dyn Fn(f64) -> f64) -> f64 {
    let n = 2000;
    let h = (b - a) / n as f64;
    let w = |k| if k == 0 || k == n { 1.0 } else { 2.0 + 2.0 * (k % 2) as f64 };
    (0..=n).map(|k| w(k) * f(a + h * k as f64)).sum::<f64>() * h / 3.0
}

/// A strip that ends in a groove across the end of its edge, or beyond it. The
/// groove is one deep and goes from `x = 1` to `x = 3`. Its walls do not reach
/// the corner. A half round groove meets a round in a loop, with one half of it
/// outside the body, and both halves can be equally far from the corner.
#[test]
fn a_groove_across_the_end() {
    let turns = [
        Transform::IDENTITY,
        Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(1.0, 0.4, -0.7).unit(), 1.1),
        Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(1.0, -0.4, 0.7).unit(), 2.1),
    ];
    let post = block(&Frame::WORLD, vec3(8.0, 18.0, 19.0));
    for (top, square) in [(true, true), (true, false), (false, true), (false, false)] {
        let z = if top { 19.0 } else { 0.0 };
        let tool = if square {
            block(&Frame { o: vec3(1.0, -1.0, z - 1.0), ..Frame::WORLD }, vec3(2.0, 21.0, 2.0))
        } else {
            cylinder(&Frame::from_z(vec3(2.0, -1.0, z), Vec3::Y), 1.0, 21.0)
        };
        for r in [0.7, 1.5, 2.0, 2.9, 3.0, 3.5] {
            // The strip takes the part of the groove up to `x = r` with it. At
            // `x = 2 - cos a` the half round groove is `sin a` deep.
            let end = f64::clamp(r, 1.0, 3.0);
            let groove = |taken: &dyn Fn(f64) -> f64| {
                if square {
                    sum(1.0, end, taken)
                } else {
                    let last = heartwood::math::acos(2.0 - end);
                    sum(0.0, last, &|a| {
                        let (s, c) = heartwood::math::sin_cos(a);
                        taken(2.0 - c) * s * s
                    })
                }
            };
            let arc = 19.0 * r * r * (1.0 - PI / 4.0)
                - groove(&|x| r - (r * r - (r - x) * (r - x)).sqrt());
            let flat = 19.0 * r * r / 2.0 - groove(&|x| r - x);
            for t in &turns {
                let b = subtract(&post.transformed(t), &tool.transformed(t)).unwrap();
                let back = t.inverse();
                let e = edges_where(&b, |p| {
                    let p = back.point(p);
                    p.x.abs() < 1e-9 && p.y.abs() < 1e-9
                });
                for (c, gone) in [(round(&b, &e, r), arc), (cut(&b, &e, Chamfer::Equal(r)), flat)] {
                    // The half round groove meets the end of this strip in a cusp.
                    if !square && r == 3.0 && c.is_err() {
                        continue;
                    }
                    let c = c.unwrap_or_else(|e| panic!("{top} {square} {r}: {e:?}"));
                    sound(&c);
                    let lost = mass(&b).volume - mass(&c).volume;
                    assert!((lost - gone).abs() < 1e-8, "{top} {square} {r}: {lost}, not {gone}");
                }
            }
        }
    }
}

/// A round boss over the corner of a block, two deep in it. A blended edge ends
/// at its wall, and the strip runs on under it, or in front of it when it is
/// wider. The rim under the boss grows, because the block below it goes.
#[test]
fn a_boss_over_the_end_of_an_edge() {
    let boss = cylinder(&Frame { o: vec3(21.0, -1.0, 8.0), ..Frame::WORLD }, 4.0, 6.0);
    let b = union(&block(&Frame::WORLD, vec3(20.0, 20.0, 10.0)), &boss).unwrap();
    let e = edges_where(&b, |p| p.y.abs() < 1e-9 && (p.z - 10.0).abs() < 1e-9 && p.x < 17.2);
    // Where the wall of the boss leaves the block through the side `x = 20`.
    let last = 15.0f64.sqrt() - 1.0;
    let deep = |y: f64| 20.0 - (21.0 - (16.0 - (y + 1.0) * (y + 1.0)).sqrt());
    for r in [2.1, 2.5, 2.8, 3.2, 4.0] {
        // Height that goes at a distance from the side of the block, and where
        // the strip comes out under the boss.
        let arc = |y: f64| r - (r * r - (r - y) * (r - y)).sqrt();
        let flat = |y: f64| r - y;
        let end = f64::min(r, last);
        // The round is steep at the side of the block, so the sum goes by angle.
        let angle = |y: f64| heartwood::math::acos(1.0 - y / r);
        let kept = |cut: &dyn Fn(f64) -> f64, y: f64| {
            let above = |a: f64| {
                let (s, c) = heartwood::math::sin_cos(a);
                let y = r * (1.0 - c);
                deep(y) * cut(y) * r * s
            };
            2.0 * sum(0.0, y, &deep) + sum(angle(y), angle(end), &above)
        };
        let round_gone = 20.0 * r * r * (1.0 - PI / 4.0)
            - kept(&arc, r - (r * r - (r - 2.0) * (r - 2.0)).sqrt());
        let flat_gone = 20.0 * r * r / 2.0 - kept(&flat, r - 2.0);
        let cases = [(round(&b, &e, r), round_gone), (cut(&b, &e, Chamfer::Equal(r)), flat_gone)];
        for (c, gone) in cases {
            let c = c.unwrap_or_else(|e| panic!("{r}: {e:?}"));
            sound(&c);
            let lost = mass(&b).volume - mass(&c).volume;
            assert!((lost - gone).abs() < 1e-8, "{r}: {lost}, not {gone}");
        }
    }
}

/// The strip around a large hole reaches the far side of a small one that cuts
/// it. There it is only a point wide, and its face touches itself.
#[test]
fn a_round_that_just_spans_the_next_hole() {
    let hole = |y: f64, r: f64| cylinder(&Frame::WORLD.at(vec3(15.0, y, -1.0)), r, 16.0);
    let b = subtract(&block(&Frame::WORLD, vec3(22.0, 19.0, 7.0)), &hole(13.0, 2.0)).unwrap();
    let b = subtract(&b, &hole(11.0, 1.0)).unwrap();
    let rim = |p: Point| {
        (p.z - 7.0).abs() < 1e-9
            && p.y > 12.0
            && ((p.x - 15.0).hypot(p.y - 13.0) - 2.0).abs() < 1e-9
    };
    let c = round(&b, &edges_where(&b, rim), 1.0).unwrap();
    sound(&c);
    // The part at a distance from the axis of the large hole, without the part
    // that lies in the small one.
    let gone = sum(0.0, 0.5 * PI, &|a| {
        let (s, k) = heartwood::math::sin_cos(a);
        let rho = 3.0 - k;
        let free = PI - heartwood::math::acos(((rho * rho + 3.0) / (4.0 * rho)).min(1.0));
        (1.0 - s) * rho * 2.0 * free * s
    });
    let lost = mass(&b).volume - mass(&c).volume;
    assert!((lost - gone).abs() < 1e-8, "{lost}, not {gone}");
    for i in 0..9 {
        for j in 0..9 {
            let p = vec3(14.6 + 0.1 * i as f64, 10.4 + 0.1 * j as f64, 5.7);
            assert!(heartwood::audit::winding(&c, p).abs() < 1e-6, "{p:?}");
        }
    }
}

/// The top of a post with a quarter cut out of it. What the ball leaves of the
/// top falls into two parts once the inner corner passes the round contact.
#[test]
fn a_face_that_falls_into_two_parts() {
    let post = cylinder(&Frame::WORLD, 4.4, 8.0);
    let b = subtract(&post, &block(&Frame::WORLD.at(vec3(0.8, 1.8, 5.0)), Vec3::splat(6.0)));
    let b = b.unwrap();
    let rim = edges_where(&b, |p| (p.z - 8.0).abs() < 1e-9);
    assert_eq!(rim.len(), 3);
    // The corner is at (0.8 - r, 1.8 - r) and the contact has a radius of
    // 4.4 - r, so they meet at 2.52666.
    for r in [1.0, 2.5, 2.5266] {
        sound(&round(&b, &rim, r).unwrap());
    }
    for r in [2.5267, 2.53, 2.55, 2.59] {
        let r = round(&b, &rim, r).map(|c| mass(&c).volume);
        assert!(r.is_err(), "{r:?}");
    }
}

/// Half a tunnel along the end of a block touches its bottom. The strip across
/// the tunnel meets it in two mirrored curves, and with a radius of 4 both begin
/// and end in the same points.
#[test]
fn a_strip_as_high_as_half_a_tunnel() {
    let way = Frame::from_zx(vec3(18.0, -1.0, 2.0), vec3(0.0, 1.0, 0.0), vec3(1.0, 0.0, 0.0));
    let b = subtract(&block(&Frame::WORLD, vec3(18.0, 14.0, 6.0)), &cylinder(&way, 2.0, 16.0));
    let b = b.unwrap();
    for r in [3.9, 4.0, 4.1] {
        let c = round(&b, &[at(&b, None, Some(14.0), Some(0.0))], r).unwrap();
        sound(&c);
        let gap = |z: f64| r - (z * (2.0 * r - z)).sqrt();
        let top = heartwood::math::acos((1.0 - 0.5 * r).max(-1.0));
        let beside = sum(0.0, top, &|a| {
            let (s, k) = heartwood::math::sin_cos(a);
            2.0 * s * gap(2.0 - 2.0 * k) * (18.0 - 2.0 * s)
        });
        let above = if r > 4.0 { 18.0 * sum(4.0, r, &gap) } else { 0.0 };
        let lost = mass(&b).volume - mass(&c).volume;
        assert!((lost - beside - above).abs() < 1e-7, "{r}: {lost}, not {}", beside + above);
    }
}
