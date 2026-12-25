//! Faces on surfaces with creases, which the reader cuts into smooth ones. Each test is
//! here because a fault went unnoticed without it. The report is
//! docs/research/break-step.md.

mod by_hand;

use by_hand::*;
use heartwood::mass::mass;
use heartwood::math::{Transform, Vec3, vec::vec3};
use std::f64::consts::PI;

/// Places of a body: as it is drawn, turned about every axis, and moved.
fn poses() -> Vec<Option<Transform>> {
    let spin = |a: f64, z: Vec3| Transform::rotate(Vec3::ZERO, z, a);
    let far = Transform::translate(vec3(300.0, -200.0, 100.0));
    vec![
        None,
        Some(spin(0.7, vec3(1.0, 2.0, 0.5))),
        Some(far.after(&spin(2.5, vec3(-0.3, 1.0, 1.0)))),
    ]
}

/// A surface of these rows of control points, whose knots are given for each direction as
/// how often they are repeated and as values.
fn surface(h: &mut Hand, degrees: [usize; 2], rows: &[Vec<[f64; 3]>], knots: [&str; 2]) -> usize {
    let mut list = Vec::new();
    for r in rows {
        let ids: Vec<_> = r.iter().map(|&p| format!("#{}", h.point(p))).collect();
        list.push(format!("({})", ids.join(",")));
    }
    let [(m, k), (n, l)] = knots.map(|k| k.split_once(' ').unwrap());
    h.add(&format!(
        "B_SPLINE_SURFACE_WITH_KNOTS('',{},{},({}),.UNSPECIFIED.,.F.,.F.,.F.,({m}),({n}),({k}),({l}),.UNSPECIFIED.)",
        degrees[0], degrees[1], list.join(",")
    ))
}

/// A tube around the outline of a drop, which has a corner at (0, 3) and is smooth and
/// flat at the other end. The reader cuts it at the corner and once more, at (0, 0). Round
/// pegs of radius 0.3 and length 1 stand there, at these places in x and z. The triangle in
/// the drop has the area 12, and each round side adds 2/3 of a triangle of 3/2.
fn drop(
    turned: bool,
    ring: bool,
    height: f64,
    pegs: &[[f64; 2]],
    pose: Option<Transform>,
) -> String {
    let mut h = Hand::placed(pose);
    let mut profile =
        vec![[0.0, 3.0], [-5.0, 0.0], [-4.0, 0.0], [0.0, 0.0], [4.0, 0.0], [5.0, 0.0], [0.0, 3.0]];
    let knots = "(3,2,2,3),(0.,1.,5.,6.),.UNSPECIFIED.";
    let mut rims = Vec::new();
    for z in [0.0, height] {
        let v = h.vertex([0.0, 3.0, z]);
        let p: Vec<_> = profile.iter().map(|p| [p[0], p[1], z]).collect();
        let c = h.spline("B_SPLINE_CURVE_WITH_KNOTS", 2, &p, &format!(",{knots}"));
        rims.push(h.edge(v, v, c));
    }
    if turned {
        profile.reverse();
    }
    let rows: Vec<_> =
        profile.iter().map(|p| vec![[p[0], p[1], 0.0], [p[0], p[1], height]]).collect();
    let wall = surface(&mut h, [2, 1], &rows, ["3,2,2,3 0.,1.,5.,6.", "2,2 0.,1."]);
    let back = [0.0, -1.0, 0.0];
    let mut faces = Vec::new();
    let mut b = vec![h.bound(&[(rims[0], true)]), h.bound(&[(rims[1], false)])];
    for &[x, z] in pegs {
        // Circles that run around -y or y.
        let mut round = |y: f64| {
            let v = h.vertex([x + 0.3, y, z]);
            let f = h.frame([x, y, z], if ring { back } else { Y }, X);
            let c = h.add(&format!("CIRCLE('',#{f},0.3)"));
            h.edge(v, v, c)
        };
        let (foot, tip) = (round(0.0), round(-1.0));
        b.push(h.bound(&[(foot, !ring)]));
        let l = [h.bound(&[(foot, ring)]), h.bound(&[(tip, !ring)])];
        let f = h.frame([x, 0.0, z], back, X);
        let side = h.add(&format!("CYLINDRICAL_SURFACE('',#{f},0.3)"));
        faces.push(h.face(&l, side, true));
        let (l, p) = (h.bound(&[(tip, ring)]), h.plane([x, -1.0, z], back, X));
        faces.push(h.face(&[l], p, true));
    }
    faces.push(h.face(&b, wall, !turned));
    let (b, p) = (h.bound(&[(rims[0], false)]), h.plane([0.0; 3], DOWN, X));
    faces.push(h.face(&[b], p, true));
    let (b, p) = (h.bound(&[(rims[1], true)]), h.plane([0.0, 0.0, height], Z, X));
    faces.push(h.face(&[b], p, true));
    let solid = h.solid(&faces);
    h.text(&[solid])
}

#[test]
fn a_ring_across_a_cut_is_divided_in_the_right_order() {
    for pose in poses() {
        for (turned, ring) in [(false, false), (false, true), (true, false), (true, true)] {
            // In the middle of the cut, only just across it, and only just beside it.
            for (x, faces) in [(0.0, 6), (0.28, 6), (-0.28, 6), (0.299, 6), (0.302, 6), (-0.4, 6)] {
                let b = with_volume(&drop(turned, ring, 2.0, &[[x, 1.0]], pose), 28.0 + 0.09 * PI);
                assert_eq!(b.face_count(), faces, "{x}");
            }
        }
    }
}

/// So many pegs that the outline of the wall is looked at in pieces.
#[test]
fn a_cut_goes_on_between_many_rings() {
    let mut s = 1u64;
    let mut random = || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 40) as f64 / (1u64 << 24) as f64
    };
    for round in 0..8 {
        let mut pegs: Vec<[f64; 2]> = Vec::new();
        for _ in 0..400 {
            let p = [2.4 * (random() - 0.5), 0.5 + 19.0 * random()];
            if pegs.iter().all(|q| (p[0] - q[0]).hypot(p[1] - q[1]) > 0.62) {
                pegs.push(p);
            }
        }
        let n = pegs.len() as f64;
        assert!(n > 20.0);
        let b = with_volume(
            &drop(round % 2 == 0, round % 4 < 2, 20.0, &pegs, None),
            280.0 + n * 0.09 * PI,
        );
        assert_eq!(b.face_count(), 4 + 2 * pegs.len());
    }
}

/// A folded wall from (-1, 0) over (0, -1/2) to (1, 0), whose left half goes up to 2 and
/// whose right half goes up to 1. So one side of the face lies on the fold for a part of
/// its way. The solid behind it goes to y = 1.
fn folded(turned: bool, off: [f64; 2], pose: Option<Transform>) -> String {
    let mut h = Hand::placed(pose);
    let mut frame = Frame::default();
    let at = |x: f64, z: f64| [x, if x == 0.0 { -0.5 } else { 0.0 }, z];
    let behind = |x: f64, z: f64| [x, 1.0, z];
    let mut faces = Vec::new();
    for f in [
        // Below, the two steps on top, and the sides.
        vec![
            at(-1.0, 0.0),
            behind(-1.0, 0.0),
            behind(0.0, 0.0),
            behind(1.0, 0.0),
            at(1.0, 0.0),
            at(0.0, 0.0),
        ],
        vec![at(0.0, 1.0), at(1.0, 1.0), behind(1.0, 1.0), behind(0.0, 1.0)],
        vec![at(-1.0, 2.0), at(0.0, 2.0), behind(0.0, 2.0), behind(-1.0, 2.0)],
        vec![at(1.0, 0.0), behind(1.0, 0.0), behind(1.0, 1.0), at(1.0, 1.0)],
        vec![at(0.0, 1.0), behind(0.0, 1.0), behind(0.0, 2.0), at(0.0, 2.0)],
        vec![at(-1.0, 0.0), at(-1.0, 2.0), behind(-1.0, 2.0), behind(-1.0, 0.0)],
        vec![
            behind(-1.0, 0.0),
            behind(-1.0, 2.0),
            behind(0.0, 2.0),
            behind(0.0, 1.0),
            behind(1.0, 1.0),
            behind(1.0, 0.0),
            behind(0.0, 0.0),
        ],
    ] {
        faces.push(frame.flat(&mut h, &f, false));
    }
    let l = [
        at(-1.0, 0.0),
        at(0.0, 0.0),
        at(1.0, 0.0),
        at(1.0, 1.0),
        at(0.0, 1.0),
        at(0.0, 2.0),
        at(-1.0, 2.0),
    ];
    let uses = frame.around(&mut h, &l);
    let b = h.bound(&uses);
    let mut rows: Vec<_> = [-1.0, 0.0, 1.0]
        .iter()
        .map(|&x| {
            [0.0, 2.0]
                .map(|z| {
                    let p = at(x, z);
                    [p[0] + off[0], p[1] + off[1], p[2]]
                })
                .to_vec()
        })
        .collect();
    if turned {
        rows.reverse();
    }
    let s = surface(&mut h, [1, 1], &rows, ["2,1,2 0.,1.,2.", "2,2 0.,1."]);
    faces.push(h.face(&[b], s, !turned));
    let solid = h.solid(&faces);
    h.text(&[solid])
}

#[test]
fn a_side_that_lies_on_a_crease_is_not_cut_again() {
    for pose in poses() {
        for turned in [false, true] {
            let b = with_volume(&folded(turned, [0.0; 2], pose), 3.75);
            assert_eq!((b.face_count(), b.vertex_count()), (9, 14));
        }
    }
    // The surface is beside the edges of its face.
    refused(&folded(false, [0.0, -0.03], None), "away from the surface of its face");
}

/// The fold is beside the vertices on it by rounding, so these are the ones to cut at.
#[test]
fn vertices_next_to_a_crease_are_on_it() {
    for by in [4e-7, -4e-7] {
        let b = one(&folded(false, [by, 0.0], None));
        assert_eq!((b.face_count(), b.edge_count(), b.vertex_count()), (9, 21, 14), "{by}");
        assert!((mass(&b).volume - 3.75).abs() < 1e-5);
    }
}

/// A wall of three panels with folds at x = 0 and x = 1, and a flat back at y = 1. A
/// square hole goes through the first fold, and a slot cuts the last panel into two arms.
/// So the second fold is inside the face on two stretches, and the last panel is two faces.
fn slotted(turned: bool, pose: Option<Transform>) -> String {
    let mut h = Hand::placed(pose);
    let mut frame = Frame::default();
    let at = |x: f64, z: f64| {
        [
            x,
            if x < 0.0 {
                -0.5 - 0.5 * x
            } else if x < 1.0 {
                0.5 * x - 0.5
            } else {
                0.5 - 0.5 * x
            },
            z,
        ]
    };
    let behind = |x: f64, z: f64| [x, 1.0, z];
    let mut faces = Vec::new();
    let level = |z: f64, up: bool, xs: &[f64]| {
        let mut l: Vec<_> = xs.iter().map(|&x| at(x, z)).collect();
        l.extend([behind(xs[xs.len() - 1], z), behind(xs[0], z)]);
        if !up {
            l.reverse();
        }
        l
    };
    let upright = |x: f64, z: [f64; 2], right: bool| {
        let mut l = vec![at(x, z[0]), behind(x, z[0]), behind(x, z[1]), at(x, z[1])];
        if !right {
            l.reverse();
        }
        l
    };
    for f in [
        level(0.0, false, &[-1.0, 0.0, 1.0, 2.0]),
        level(3.0, true, &[-1.0, 0.0, 1.0, 2.0]),
        // The slot and the hole, from below.
        level(1.0, true, &[1.0, 2.0]),
        level(2.0, false, &[1.0, 2.0]),
        level(1.0, true, &[-0.5, 0.0, 0.5]),
        level(2.0, false, &[-0.5, 0.0, 0.5]),
        upright(-1.0, [0.0, 3.0], false),
        upright(2.0, [0.0, 1.0], true),
        upright(2.0, [2.0, 3.0], true),
        upright(1.0, [1.0, 2.0], true),
        upright(-0.5, [1.0, 2.0], true),
        upright(0.5, [1.0, 2.0], false),
    ] {
        faces.push(frame.flat(&mut h, &f, false));
    }
    let outline = [(2.0, 0.0), (2.0, 1.0), (1.0, 1.0), (1.0, 2.0), (2.0, 2.0), (2.0, 3.0)];
    let mut back: Vec<_> = outline.iter().rev().map(|p| behind(p.0, p.1)).collect();
    back.splice(0..0, [behind(-1.0, 0.0), behind(-1.0, 3.0)]);
    let hole = [(-0.5, 1.0), (0.5, 1.0), (0.5, 2.0), (-0.5, 2.0)];
    // The first corner has to be a square one for the plane.
    faces.push(frame.with_hole(&mut h, &back, &hole.map(|p| behind(p.0, p.1)), false));
    let mut front = vec![at(-1.0, 0.0), at(0.0, 0.0), at(1.0, 0.0)];
    front.extend(outline.iter().map(|p| at(p.0, p.1)));
    front.extend([at(1.0, 3.0), at(0.0, 3.0), at(-1.0, 3.0)]);
    let inner = [(-0.5, 1.0), (-0.5, 2.0), (0.0, 2.0), (0.5, 2.0), (0.5, 1.0), (0.0, 1.0)]
        .map(|p| at(p.0, p.1));
    let l = [&front[..], &inner[..]].map(|l| {
        let uses = frame.around(&mut h, l);
        h.bound(&uses)
    });
    let mut rows: Vec<_> =
        [-1.0, 0.0, 1.0, 2.0].iter().map(|&x| vec![at(x, 0.0), at(x, 3.0)]).collect();
    if turned {
        rows.reverse();
    }
    let s = surface(&mut h, [1, 1], &rows, ["2,1,1,2 0.,1.,2.,3.", "2,2 0.,1."]);
    faces.push(h.face(&l, s, !turned));
    let solid = h.solid(&faces);
    h.text(&[solid])
}

/// Each panel has the area 5/4 seen from above. The hole takes away 11/8, and the slot
/// as much as one panel over a third of the height.
#[test]
fn a_part_between_creases_may_be_two_faces() {
    for pose in poses() {
        for turned in [false, true] {
            let b = with_volume(&slotted(turned, pose), 3.0 * 3.75 - 1.375 - 1.25);
            assert_eq!(b.face_count(), 13 + 4);
        }
    }
}

/// A square tube with a waist: 4 x 4 at the bottom, 2 x 2 at the height 1, and 6 x 6 at
/// the height 3. All of its sides are one face with five corners in one direction and
/// three in the other. Each of its two parts is a pyramid without its tip.
fn vase(turned: bool, first: usize, pose: Option<Transform>) -> String {
    let mut h = Hand::placed(pose);
    let ring = |r: f64, z: f64| -> Vec<[f64; 3]> {
        let c = [[r, -r, z], [r, r, z], [-r, r, z], [-r, -r, z]];
        (0..5).map(|i| c[(i + first) % 4]).collect()
    };
    let levels = [ring(2.0, 0.0), ring(1.0, 1.0), ring(3.0, 3.0)];
    let mut rims = Vec::new();
    for r in [&levels[0], &levels[2]] {
        let v = h.vertex(r[0]);
        let c = h.spline(
            "B_SPLINE_CURVE_WITH_KNOTS",
            1,
            r,
            ",(2,1,1,1,2),(0.,1.,2.,3.,4.),.UNSPECIFIED.",
        );
        rims.push(h.edge(v, v, c));
    }
    let mut rows: Vec<Vec<_>> = (0..5).map(|i| levels.iter().map(|l| l[i]).collect()).collect();
    if turned {
        rows.reverse();
    }
    let s = surface(&mut h, [1, 1], &rows, ["2,1,1,1,2 0.,1.,2.,3.,4.", "2,1,2 0.,1.,2."]);
    let b = [h.bound(&[(rims[0], true)]), h.bound(&[(rims[1], false)])];
    let mut faces = vec![h.face(&b, s, !turned)];
    let (b, p) = (h.bound(&[(rims[0], false)]), h.plane([0.0; 3], DOWN, X));
    faces.push(h.face(&[b], p, true));
    let (b, p) = (h.bound(&[(rims[1], true)]), h.plane([0.0, 0.0, 3.0], Z, X));
    faces.push(h.face(&[b], p, true));
    let solid = h.solid(&faces);
    h.text(&[solid])
}

#[test]
fn creases_in_both_directions_cut_a_face_into_all_of_its_parts() {
    let part = |a: f64, b: f64, h: f64| h / 3.0 * (a * a + a * b + b * b);
    for pose in poses() {
        for turned in [false, true] {
            for first in 0..4 {
                let b = with_volume(
                    &vase(turned, first, pose),
                    part(4.0, 2.0, 1.0) + part(2.0, 6.0, 2.0),
                );
                assert_eq!((b.face_count(), b.edge_count(), b.vertex_count()), (10, 20, 12));
            }
        }
    }
}

/// A folded wall from (-1, 0) over (0, -1/2) to (1, 0) with a square hole that stands on
/// one corner. That corner lies on the fold, so there the panel has a choice of ways.
fn pointed(turned: bool, side: f64, pose: Option<Transform>) -> String {
    let mut h = Hand::placed(pose);
    let mut frame = Frame::default();
    let at = |x: f64, z: f64| [x, 0.5 * x.abs() - 0.5, z];
    let behind = |x: f64, z: f64| [x, 1.0, z];
    let hole = [(0.0, 1.0), (0.4 * side, 0.6), (0.8 * side, 1.0), (0.4 * side, 1.4)];
    let mut faces = Vec::new();
    for f in [
        vec![at(-1.0, 0.0), behind(-1.0, 0.0), behind(1.0, 0.0), at(1.0, 0.0), at(0.0, 0.0)],
        vec![at(-1.0, 2.0), at(0.0, 2.0), at(1.0, 2.0), behind(1.0, 2.0), behind(-1.0, 2.0)],
        vec![at(-1.0, 0.0), at(-1.0, 2.0), behind(-1.0, 2.0), behind(-1.0, 0.0)],
        vec![at(1.0, 0.0), behind(1.0, 0.0), behind(1.0, 2.0), at(1.0, 2.0)],
    ] {
        faces.push(frame.flat(&mut h, &f, false));
    }
    // The hole runs clockwise seen from the front if its corners run to the right.
    let mut around = hole.to_vec();
    if side < 0.0 {
        around.reverse();
    }
    for i in 0..4 {
        let (p, q) = (around[i], around[(i + 1) % 4]);
        let f = [at(p.0, p.1), at(q.0, q.1), behind(q.0, q.1), behind(p.0, p.1)];
        faces.push(frame.flat(&mut h, &f, false));
    }
    let back = [behind(-1.0, 0.0), behind(-1.0, 2.0), behind(1.0, 2.0), behind(1.0, 0.0)];
    let inner: Vec<_> = around.iter().map(|p| behind(p.0, p.1)).collect();
    faces.push(frame.with_hole(&mut h, &back, &inner, false));
    let front =
        [at(-1.0, 0.0), at(0.0, 0.0), at(1.0, 0.0), at(1.0, 2.0), at(0.0, 2.0), at(-1.0, 2.0)];
    let inner: Vec<_> = around.iter().rev().map(|p| at(p.0, p.1)).collect();
    let l = [&front[..], &inner[..]].map(|l| {
        let uses = frame.around(&mut h, l);
        h.bound(&uses)
    });
    let mut rows: Vec<_> = [-1.0, 0.0, 1.0].iter().map(|&x| vec![at(x, 0.0), at(x, 2.0)]).collect();
    if turned {
        rows.reverse();
    }
    let s = surface(&mut h, [1, 1], &rows, ["2,1,2 0.,1.,2.", "2,2 0.,1."]);
    faces.push(h.face(&l, s, !turned));
    let solid = h.solid(&faces);
    h.text(&[solid])
}

/// The hole has the area 0.32, and the solid is 1.3 deep in its middle.
#[test]
fn a_hole_may_touch_a_crease_with_one_corner() {
    for pose in poses() {
        for turned in [false, true] {
            for side in [1.0, -1.0] {
                let b = with_volume(&pointed(turned, side, pose), 2.0 * 2.5 - 0.32 * 1.3);
                assert_eq!(b.face_count(), 11);
            }
        }
    }
}
