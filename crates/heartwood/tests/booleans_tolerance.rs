//! Booleans where the size of a tolerance decides: solids whose edges lie a little off
//! their faces, as in imported parts, faces that agree with a third one but not with
//! each other, and walls that leave each other at a small angle.
//!
//! Each test notices a fault that somebody put into the code on purpose and that no
//! other test saw. `docs/research/break-booleans.md` lists them.

use heartwood::TOL;
use heartwood::boolean::{Op, boolean, intersect, subtract, union};
use heartwood::mass::volume;
use heartwood::math::{Frame, Transform, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use heartwood::sweep::{Profile, extrude};
use heartwood::topo::{Body, Face, Fin, check};
use std::collections::HashMap;
use std::f64::consts::PI;

fn boxed(x: f64, y: f64, z: f64, a: f64, b: f64, c: f64) -> Body {
    block_between(vec3(x, y, z), vec3(x + a, y + b, z + c))
}
fn turned() -> Transform {
    Transform::rotate(vec3(1.0, 2.0, 0.5), vec3(0.3, -0.5, 0.8).unit(), 0.777)
}
#[track_caller]
fn is(b: &Body, want: f64, by: f64) {
    check(b, 1e-6).unwrap();
    assert!((volume(b) - want).abs() < by, "{} and not {want}", volume(b));
}

/// The farthest that an edge is from one of its faces, in tolerances.
fn edges_off(b: &Body) -> f64 {
    let mut most = 0.0f64;
    for (_, e) in b.edges() {
        for k in 0..=12 {
            let p = e.geom.curve.eval(e.geom.t0 + (e.geom.t1 - e.geom.t0) * k as f64 / 12.0);
            for u in &e.uses {
                most = most.max(b.face(u.face).surface.dist(p).abs());
            }
        }
    }
    most / TOL
}

/// A block from `z = 0` to 1 whose upper edges and corners lie `off` below its top, as a
/// file from another program may have them. The corners say so in their tolerance.
fn loose_block(x: f64, y: f64, a: f64, b: f64, off: f64) -> Body {
    let tight = boxed(x, y, 0.0, a, b, 1.0);
    let mut out = Body::new();
    let mut corner = HashMap::new();
    for (id, v) in tight.vertices() {
        let up = v.p.z > 0.5;
        let p = if up { v.p - Vec3::Z * off } else { v.p };
        corner.insert(id, out.add_vertex_tol(p, if up { off.abs() } else { 0.0 }));
    }
    let mut edge = HashMap::new();
    for (id, e) in tight.edges() {
        edge.insert(id, out.add_line(corner[&e.v[0]], corner[&e.v[1]]));
    }
    for (_, f) in tight.faces() {
        let fins = f
            .loops
            .iter()
            .map(|l| l.iter().map(|x| Fin { edge: edge[&x.edge], fwd: x.fwd }).collect());
        out.add_face(Face::new(f.surface.clone(), f.sense, fins.collect::<Vec<_>>()));
    }
    check(&out, 1e-6).unwrap();
    out
}

/// The boxes of faces are made of edges. Where these are a few tolerances off, a face
/// that lies flush is still found.
#[test]
#[ignore = "contradictory evidence about the face with the loose edges"]
fn faces_are_found_although_their_edges_are_off() {
    for off in [0.5, 1.5, 3.0, 7.0, -0.5, -1.5, -3.0].map(|k| k * TOL) {
        for t in [Transform::IDENTITY, turned()] {
            let low = loose_block(0.0, 0.0, 4.0, 4.0, off).transformed(&t);
            let post = boxed(1.0, 1.0, 1.0, 2.0, 2.0, 1.0).transformed(&t);
            // Beside it, as high or a little lower.
            let wide = boxed(4.0, 0.0, 0.0, 4.0, 4.0, 1.0).transformed(&t);
            let less = boxed(4.0, 0.0, 0.0, 4.0, 4.0, 1.0 - 0.5 * TOL).transformed(&t);
            for (what, other, v, faces) in
                [("on top", &post, 20.0, 11), ("beside", &wide, 32.0, 6), ("lower", &less, 32.0, 6)]
            {
                // Edges that are too far apart do not run together.
                if what == "lower" && !(0.0..4.0 * TOL).contains(&off) {
                    continue;
                }
                for (a, b) in [(&low, other), (other, &low)] {
                    let c = union(a, b).unwrap();
                    is(&c, v, 1e-4);
                    assert_eq!(
                        (c.shells().len(), c.face_count()),
                        (1, faces),
                        "{what}, {off:e} off"
                    );
                    assert!(intersect(a, b).unwrap().is_empty());
                    is(&subtract(&c, other).unwrap(), 16.0, 1e-4);
                    // Corners of a body that is only copied keep what they are off by.
                    let far = boxed(50.0, 0.0, 0.0, 1.0, 1.0, 1.0);
                    for d in [union(&far, &low).unwrap(), union(&low, &far).unwrap()] {
                        let most = d.vertices().map(|v| v.1.tol).fold(0.0, f64::max);
                        assert_eq!(most, off.abs());
                    }
                }
            }
        }
    }
}

/// Posts in a row and the beams between them, each with a height of its own that agrees
/// with its neighbours. No edge may end up farther than a tolerance from its faces.
#[track_caller]
fn row(posts: &[f64], beams: &[f64], t: &Transform) {
    let mut all = [Body::new(), Body::new()];
    for (body, (from, list)) in all.iter_mut().zip([(0.0, posts), (1.0, beams)]) {
        for (k, h) in list.iter().enumerate() {
            let next = boxed(from + 2.0 * k as f64, 0.0, 0.0, 1.0, 1.0, 2.0 + h * TOL);
            body.append(&next);
        }
    }
    let [a, b] = all.map(|b| b.transformed(t));
    for (a, b) in [(&a, &b), (&b, &a)] {
        let c = union(a, b).unwrap();
        is(&c, 2.0 * (posts.len() + beams.len()) as f64, 1e-5);
        assert_eq!(c.shells().len(), 1);
        assert!(edges_off(&c) < 1.01, "{posts:?} {beams:?}: {} tolerances", edges_off(&c));
    }
}

/// Which plane the joined top gets depends on all of the row, not on the first two.
#[test]
fn a_row_of_posts_and_beams_of_almost_one_height() {
    for t in [Transform::IDENTITY, turned()] {
        row(&[-0.3, -0.6], &[-0.9, 0.3], &t);
        row(&[-0.3, 0.3], &[0.0, 0.9], &t);
        row(&[0.3, 0.6], &[0.9, -0.3], &t);
        row(&[0.3, -0.3], &[0.0, -0.9], &t);
    }
}

/// `Sew::unite` keeps the plane of the first of two that serve equally well. The second
/// one would have served the next post, too.
#[test]
#[ignore = "an edge lies 1.8 tolerances off its face"]
fn a_beam_that_agrees_with_both_posts() {
    row(&[-0.9, 0.9], &[0.0], &Transform::IDENTITY);
}

/// The pad agrees with the round plate where they meet, and its plane is five
/// tolerances off at the far side. Circles show that only between their ends.
#[test]
fn a_small_pad_does_not_tilt_a_round_plate() {
    for axis in [Vec3::X, Vec3::Y, vec3(1.0, 1.0, 0.0)] {
        for s in [1.0, -1.0] {
            let plate = cylinder(&Frame::WORLD, 100.0, 10.0);
            let lean = Transform::rotate(vec3(0.0, 0.0, 10.0), axis.unit(), s * 5e-9);
            let pad = boxed(-1.0, -1.0, 9.0, 2.0, 2.0, 1.0);
            let hole = cylinder(&Frame::WORLD, 0.5, 20.0);
            let pad = subtract(&pad, &hole).unwrap().transformed(&lean);
            let plate = subtract(&plate, &hole).unwrap();
            for (a, b) in [(&plate, &pad), (&pad, &plate)] {
                let c = union(a, b).unwrap();
                assert!(edges_off(&c) < 1.01, "{} tolerances", edges_off(&c));
                is(&c, PI * 1e5 - PI * 2.5, 1e-2);
            }
        }
    }
}

/// A lens and a ball with nearly the same centre agree where the lens is, and not on
/// the other side of the ball, where no edge shows it.
#[test]
fn a_lens_does_not_move_the_ball_it_lies_on() {
    let ball = sphere(&Frame::WORLD, 10.0);
    let beside = sphere(&Frame::WORLD.at(vec3(1.8e-7, 0.0, 0.0)), 10.0);
    let lens = intersect(&beside, &boxed(-1.0, -1.0, 8.0, 2.0, 2.0, 3.0)).unwrap();
    for t in [Transform::IDENTITY, turned()] {
        let (ball, lens) = (ball.transformed(&t), lens.transformed(&t));
        for (a, b) in [(&ball, &lens), (&lens, &ball)] {
            let c = union(a, b).unwrap();
            is(&c, 4e3 / 3.0 * PI, 1e-3);
            for d in [Vec3::X, -Vec3::X] {
                let p = t.point(d * 10.0);
                let near =
                    c.faces().map(|f| f.1.surface.dist(p).abs()).fold(f64::INFINITY, f64::min);
                assert!(near < 1.01 * TOL, "the ball moved by {} tolerances", near / TOL);
            }
        }
    }
}

/// The wall of the plate goes on smoothly into its round edge. The edges of the bar
/// lie in that wall and leave it there, or pass it just beyond its end.
#[test]
fn a_bar_that_is_flush_with_a_rounded_plate() {
    let mut draw = Profile::on(Frame::WORLD);
    draw.rounded_rectangle(vec2(0.0, 0.0), vec2(6.0, 4.0), 1.0);
    let plate = extrude(&draw.build().unwrap(), Vec3::Z).unwrap();
    let area = 24.0 - 4.0 + PI;
    // What the bar covers of a corner, per height: the square less the round.
    for (z, h) in [(0.25, 0.5), (0.2, 0.8), (0.2, 0.8005), (-0.0005, 0.5), (0.2, 0.8 + 2e-6)] {
        for (y, what) in [(-1.0, "outside"), (0.0, "inside")] {
            let bar = boxed(-1.0, y, z, 4.0, 1.0, h);
            // Outside the bar only touches. Inside it adds the corner and what sticks out.
            let own = 4.0 * h;
            let shared = if y < 0.0 {
                0.0
            } else {
                let deep = (z + h).min(1.0) - z.max(0.0);
                deep * (3.0 - 1.0 + PI / 4.0)
            };
            for t in [Transform::IDENTITY, turned()] {
                let (p, q) = (plate.transformed(&t), bar.transformed(&t));
                for (a, b) in [(&p, &q), (&q, &p)] {
                    is(&union(a, b).unwrap(), area + own - shared, 1e-5);
                    let both = intersect(a, b).unwrap();
                    assert!(
                        (volume(&both) - shared).abs() < 1e-5,
                        "{what} {z} {h}: {}",
                        volume(&both)
                    );
                }
                is(&subtract(&p, &q).unwrap(), area - shared, 1e-5);
            }
        }
    }
    // A slanted edge that passes the end of the wall's border at a small distance.
    for d in [1e-6, 1e-5, 3e-4, -1e-5] {
        let z = 1.0 + d;
        let f = Frame::from_zx(vec3(0.0, 0.0, 0.0), -Vec3::Y, Vec3::X);
        let outline = [vec2(1.9, z - 0.9), vec2(1.9, z + 0.5), vec2(0.5, z + 0.5)];
        let wedge = prism(&f, &outline, 1.0);
        for t in [Transform::IDENTITY, turned()] {
            let (p, q) = (plate.transformed(&t), wedge.transformed(&t));
            let [c, d] = [union(&p, &q).unwrap(), union(&q, &p).unwrap()];
            is(&c, area + 0.5 * 1.4 * 1.4, 1e-5);
            is(&d, area + 0.5 * 1.4 * 1.4, 1e-5);
            assert_eq!((c.face_count(), c.edge_count()), (d.face_count(), d.edge_count()));
            assert!(intersect(&p, &q).unwrap().is_empty());
        }
    }
}

/// A lid lies flush on a plate for half of its length, within a tolerance or a little
/// more, and then leaves it upwards or enters it at a small angle. Such a crossing is
/// known less well than a steep one: the place moves by many tolerances along the plate.
#[test]
fn a_lid_that_leaves_a_plate_at_a_small_angle() {
    let plate = boxed(0.0, 0.0, 0.0, 4.0, 2.0, 1.0);
    for slope in [0.05, 0.02, 0.005, -0.05, -0.02, -0.005] {
        for off in [0.0, 0.4, 0.8, 0.99, -0.6, -0.99, 1.5, -1.5, 3.0, -3.0] {
            let h = 1.0 + off * TOL;
            let end = h + 2.0 * slope;
            let f = Frame::from_zx(vec3(0.0, 2.0, 0.0), -Vec3::Y, Vec3::X);
            let outline = [[0.0, h], [2.0, h], [4.0, end], [4.0, 2.0], [0.0, 2.0]];
            // Wider than the plate, as wide, and narrower.
            for (foot, wide) in [(-0.5, 3.0), (0.0, 2.0), (0.5, 1.0)] {
                let lid = prism(
                    &f.at(vec3(0.0, 2.0 - foot, 0.0)),
                    &outline.map(|p| vec2(p[0], p[1])),
                    wide,
                );
                let own = wide * (8.0 - 2.0 * (h + 0.5 * (h + end)));
                let shared = wide.min(2.0) * 2.0 * (-slope).max(0.0);
                for t in [Transform::IDENTITY, turned()] {
                    let (p, q) = (plate.transformed(&t), lid.transformed(&t));
                    let what = format!("slope {slope}, {off} tolerances off, {wide} wide");
                    let get = |a: &Body, b: &Body, op: Op, want: f64| {
                        let c = boolean(a, b, op).unwrap_or_else(|e| panic!("{what}: {op:?}: {e}"));
                        check(&c, 1e-6).unwrap_or_else(|e| panic!("{what}: {op:?}: {e}"));
                        let v = volume(&c);
                        assert!((v - want).abs() < 1e-5, "{what}: {op:?} has {v} and not {want}");
                    };
                    for (a, b) in [(&p, &q), (&q, &p)] {
                        get(a, b, Op::Union, 8.0 + own - shared);
                        get(a, b, Op::Intersect, shared);
                    }
                    get(&p, &q, Op::Subtract, 8.0 - shared);
                    get(&q, &p, Op::Subtract, own - shared);
                }
            }
        }
    }
}
