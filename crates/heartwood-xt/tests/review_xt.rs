//! What the review of the reader for Parasolid files found, each reduced to a small
//! file, and laws that hold. docs/research/review-xt.md has the causes and the places.
//!
//! `cargo test --release -p heartwood-xt --test review_xt -- --ignored` runs the faults.

mod common;
mod review_writer;

use common::Val::*;
use common::*;
use heartwood::audit::{Rng, audit_body};
use heartwood::boolean::{Op, boolean};
use heartwood::geom::nurbs::{NurbsCurve, NurbsSurface};
use heartwood::mass::mass;
use heartwood::math::vec::{Vec3, vec3};
use heartwood::math::{Frame, Transform};
use heartwood::primitives as p;
use heartwood_xt::file::File;
use heartwood_xt::{Import, read};
use review_writer::*;
use std::f64::consts::{PI, TAU};
use std::time::Instant;

const X: V3 = [1.0, 0.0, 0.0];
const Y: V3 = [0.0, 1.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];
const DOWN: V3 = [0.0, 0.0, -1.0];

fn volume(x: &Import) -> f64 {
    assert_eq!(x.assembly.solids.len(), 1, "{:?}", x.warnings);
    mass(&x.assembly.solids[0].body).volume
}

fn has_volume(d: &Doc, want: f64, close: f64) -> Import {
    let x = read(&d.text()).unwrap();
    let v = volume(&x);
    assert!((v / want - 1.0).abs() < close, "{v} instead of {want}, {:?}", x.warnings);
    audit_body(&x.assembly.solids[0].body).unwrap();
    x
}

/// An arc from one corner to another, counter-clockwise about `n`. With `back` it is a
/// trimmed curve whose basis runs the other way round and has a negative sense. Real
/// files have thousands of these.
fn arc(m: &mut Model, o: V3, n: V3, r: f64, ends: [usize; 2], back: bool) -> usize {
    let first = m.points[ends[0]];
    let x = unit(add(first, by(o, -1.0)));
    let curve = if back {
        let c = m.circle(o, by(n, -1.0), x, r);
        m.doc.node(c).values[6] = C(b'-');
        let at = ends.map(|i| V(m.pose.at(m.points[i])));
        let [a, b] = at;
        m.shape(133, vec![P(c), a, b, F(TAU), F(0.0)])
    } else {
        m.circle(o, n, x, r)
    };
    m.edges.push(Edge { curve, ends: Some(ends) });
    m.edges.len() - 1
}

/// A cube of 4 mm without the eighth of a ball around its corner at the origin.
fn scooped(back: bool) -> Doc {
    let mut m = Model::new(Pose::HOME);
    let r = 2.0;
    m.points = vec![
        [r, 0.0, 0.0],
        [0.0, r, 0.0],
        [0.0, 0.0, r],
        [4.0, 0.0, 0.0],
        [0.0, 4.0, 0.0],
        [0.0, 0.0, 4.0],
        [4.0, 4.0, 0.0],
        [4.0, 0.0, 4.0],
        [0.0, 4.0, 4.0],
        [4.0; 3],
    ];
    let xy = arc(&mut m, [0.0; 3], Z, r, [0, 1], back);
    let yz = arc(&mut m, [0.0; 3], X, r, [1, 2], back);
    let zx = arc(&mut m, [0.0; 3], Y, r, [2, 0], back);
    let mut l = |a, b| m.straight(a, b);
    let (ax, ay, az) = (l(0, 3), l(1, 4), l(2, 5));
    let (xa, xb) = (l(3, 6), l(3, 7));
    let (ya, yb) = (l(4, 6), l(4, 8));
    let (za, zb) = (l(5, 7), l(5, 8));
    let (tx, ty, tz) = (l(7, 9), l(8, 9), l(6, 9));
    let s = [m.plane([0.0; 3], DOWN, X), m.plane([0.0; 3], [-1.0, 0.0, 0.0], Y)];
    // z = 0 seen from below, x = 0 and y = 0 seen from outside.
    m.face(s[0], true, vec![vec![(xy, true), (ay, true), (ya, true), (xa, false), (ax, false)]]);
    m.face(s[1], true, vec![vec![(yz, true), (az, true), (zb, true), (yb, false), (ay, false)]]);
    let front = m.plane([0.0; 3], [0.0, -1.0, 0.0], X);
    m.face(front, true, vec![vec![(zx, true), (ax, true), (xb, true), (za, false), (az, false)]]);
    let far = [m.plane([4.0; 3], X, Y), m.plane([4.0; 3], Y, X), m.plane([4.0; 3], Z, X)];
    m.face(far[0], true, vec![vec![(xa, true), (tz, true), (tx, false), (xb, false)]]);
    m.face(far[1], true, vec![vec![(yb, true), (ty, true), (tz, false), (ya, false)]]);
    m.face(far[2], true, vec![vec![(za, true), (tx, true), (ty, false), (zb, false)]]);
    let rest = vec![V([0.0; 3]), F(r * 1e-3), V(Z), V(X)];
    let ball = m.shape(53, rest);
    m.face(ball, false, vec![vec![(xy, false), (zx, false), (yz, false)]]);
    m.finish()
}

fn scooped_volume() -> f64 {
    64.0 - 4.0 / 3.0 * PI
}

/// An upright block of 4 by 4 by 6 with one of its upright edges rounded.
struct Rounded {
    model: Model,
    /// The arcs below and above.
    arcs: [usize; 2],
}

fn rounded(r: f64, back: bool) -> Rounded {
    let mut m = Model::new(Pose::HOME);
    let c = 4.0 - r;
    for z in [0.0, 6.0] {
        m.points.extend([[0.0, 0.0, z], [4.0, 0.0, z], [4.0, c, z], [c, 4.0, z], [0.0, 4.0, z]]);
    }
    let mut row = |z: usize| -> (Vec<usize>, usize) {
        let mut all = Vec::new();
        let mut round = 0;
        for i in 0..5 {
            let (a, b) = (5 * z + i, 5 * z + (i + 1) % 5);
            all.push(if i == 2 {
                round = arc(&mut m, [c, c, 6.0 * z as f64], Z, r, [a, b], back);
                round
            } else {
                m.straight(a, b)
            });
        }
        (all, round)
    };
    let ((low, a), (high, b)) = (row(0), row(1));
    let up: Vec<usize> = (0..5).map(|i| m.straight(i, i + 5)).collect();
    let sides = [
        m.plane([0.0; 3], [0.0, -1.0, 0.0], X),
        m.plane([4.0, 0.0, 0.0], X, Y),
        m.cylinder([c, c, 0.0], Z, X, r),
        m.plane([0.0, 4.0, 0.0], Y, X),
        m.plane([0.0; 3], [-1.0, 0.0, 0.0], Y),
    ];
    for i in 0..5 {
        let l = vec![(low[i], true), (up[(i + 1) % 5], true), (high[i], false), (up[i], false)];
        m.face(sides[i], true, vec![l]);
    }
    let (bottom, top) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, 6.0], Z, X));
    m.face(top, true, vec![high.iter().map(|&e| (e, true)).collect()]);
    m.face(bottom, false, vec![low.iter().rev().map(|&e| (e, false)).collect()]);
    Rounded { model: m, arcs: [a, b] }
}

fn rounded_volume(r: f64) -> f64 {
    6.0 * (16.0 - r * r * (1.0 - PI / 4.0))
}

// What works.

/// Booleans of simple solids, with every mixture of senses, come back as they were.
#[test]
fn random_solids_come_back() {
    let mut r = Rng::new(20);
    for i in 0..60 {
        let shape = |r: &mut Rng| {
            let f = anywhere(r, 5.0);
            match (r.unit() * 4.0) as usize {
                0 => p::block(&f, vec3(4.0, 5.0, 6.0)),
                1 => p::cylinder(&f, 1.0 + 2.0 * r.unit(), 8.0),
                2 => p::cone(&f, 1.0, 1.5 + 2.0 * r.unit(), 6.0),
                _ => p::sphere(&f, 1.0 + 3.0 * r.unit()),
            }
        };
        let (a, b) = (shape(&mut r), shape(&mut r));
        let op = [Op::Subtract, Op::Union, Op::Intersect][i % 3];
        let Ok(b) = boolean(&a, &b, op) else { continue };
        if b.is_empty() {
            continue;
        }
        let to = Transform::to_frame(&anywhere(&mut r, [0.0, 1e4][i % 2]));
        let b = b.transformed(&to);
        let doc = export(&b, &MIXED, &mut r);
        let x = read(&if i % 4 < 2 { doc.text() } else { doc.binary() }).unwrap();
        assert!(x.is_well(), "{i} {:?}", x.warnings);
        let (m, n) = (mass(&b), mass(&x.assembly.solids[0].body));
        assert!((m.volume / n.volume - 1.0).abs() < 1e-8, "{i}: {} {}", m.volume, n.volume);
        assert!(m.centroid.dist(n.centroid) < 1e-7, "{i}");
        assert_eq!(b.face_count(), x.assembly.solids[0].body.face_count(), "{i}");
    }
}

/// A hollow with a solid in it that has a hollow of its own.
#[test]
fn shells_inside_each_other() {
    let mut m = Model::new(Pose::HOME);
    m.block([3.0; 3], [7.0; 3], false);
    m.shells.push((1, Vec::new()));
    m.block([1.0; 3], [9.0; 3], true);
    m.shells.push((0, Vec::new()));
    m.block([4.0; 3], [5.0; 3], true);
    m.shells.push((1, Vec::new()));
    m.block([0.0; 3], [10.0; 3], false);
    let x = has_volume(&m.finish(), 1000.0 - 512.0 + 64.0 - 1.0, 1e-12);
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
}

/// Files of version 5059 do not say which shell is around the material, and their fins
/// have no sense.
#[test]
fn old_files_with_hollows_and_round_holes() {
    let mut r = Rng::new(5);
    let f = anywhere(&mut r, 10.0);
    let at = |x: f64, y: f64, z: f64| f.at(f.to_world(vec3(x, y, z)));
    let mut b = p::block(&f, vec3(20.0, 20.0, 20.0));
    b = boolean(&b, &p::cylinder(&at(15.0, 15.0, -1.0), 2.0, 30.0), Op::Subtract).unwrap();
    b = boolean(&b, &p::sphere(&at(5.0, 5.0, 5.0), 3.0), Op::Subtract).unwrap();
    b = boolean(&b, &p::block(&at(3.0, 12.0, 12.0), vec3(4.0, 5.0, 6.0)), Op::Subtract).unwrap();
    for style in [PLAIN, MIXED, MIXED, MIXED] {
        let x = read(&old(&export(&b, &style, &mut r))).unwrap();
        let want = 8000.0 - 80.0 * PI - 36.0 * PI - 120.0;
        assert!((volume(&x) / want - 1.0).abs() < 1e-12, "{} {:?}", volume(&x), x.warnings);
        assert!(x.warnings.is_empty(), "{:?}", x.warnings);
        audit_body(&x.assembly.solids[0].body).unwrap();
    }
}

#[test]
fn the_simple_forms_are_right() {
    has_volume(&scooped(false), scooped_volume(), 1e-12);
    has_volume(&rounded(1.0, false).model.finish(), rounded_volume(1.0), 1e-12);
}

/// Mirrored, turned and made larger.
#[test]
fn a_motion_that_mirrors_and_scales() {
    let mut m = Model::new(Pose::HOME);
    m.block([0.0; 3], [1.0, 2.0, 3.0], false);
    let body = m.body();
    let mut d = m.doc;
    let (top, one) = (d.later(), d.later());
    let mut v = vec![D(0), P(0), P(0), P(0)];
    // x becomes -y, y becomes x, z becomes z, so that it is a mirror image: the
    // determinant is 1 for this turn, and the sign of the last row makes it -1.
    v.extend([0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0].map(F));
    v.extend([V([0.01, 0.0, 0.0]), F(2.0), D(7), NoV]);
    let motion = d.add(100, v);
    let v = vec![D(0), P(0), U(1), P(body), P(motion), P(top), P(0), P(0), P(0), P(0)];
    d.fill(one, 11, v);
    assembly(&mut d, top, one);
    for data in [d.text(), d.binary()] {
        let x = read(&data).unwrap();
        assert!(x.warnings.is_empty(), "{:?}", x.warnings);
        let place = x.assembly.body(&x.assembly.placed()[0]);
        let m = mass(place.body());
        // (y + 10, -x, -z) times 2.
        assert!(m.centroid.dist(vec3(22.0, -1.0, -3.0)) < 1e-12, "{:?}", m.centroid);
        assert!((m.volume - 48.0).abs() < 1e-10);
        audit_body(place.body()).unwrap();
    }
}

/// Real files store a periodic spline with knots that go on beyond its ends, and say so.
/// Here it is the side of a can and one of its rims.
#[test]
fn periodic_splines() {
    let mut m = Model::new(Pose::HOME);
    let side = NurbsSurface::cylinder_patch(&Frame::WORLD, 3.0, (0.0, TAU), (0.0, 4.0)).unwrap();
    let rim = NurbsCurve::arc(&Frame::WORLD, 3.0, 0.0, TAU).unwrap();
    let (side, rim) = (b_surface(&mut m, &side), b_curve(&mut m, &rim));
    for n in &mut m.doc.nodes {
        // The flags say that the splines are periodic and closed.
        match n.kind {
            126 => (n.values[0], n.values[11], n.values[8]) = (L(true), L(true), D(7)),
            136 => (n.values[5], n.values[6], n.values[3]) = (L(true), L(true), D(7)),
            _ => {}
        }
    }
    // Three knots in one place at each end become two, and one a step beyond them.
    let step = TAU / 4.0;
    let around: Vec<u32> =
        m.doc.nodes.iter().filter(|n| n.count == Some(5)).map(|n| n.index).collect();
    assert_eq!(around.len(), 4);
    for i in around {
        let n = m.doc.node(i);
        n.values = match n.kind {
            127 => [1, 2, 2, 2, 2, 2, 1].map(N).to_vec(),
            _ => (-1..=5).map(|k| F(k as f64 * step)).collect(),
        };
        n.count = Some(7);
    }
    let high = m.circle([0.0, 0.0, 4.0], Z, X, 3.0);
    let (low, top) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, 4.0], Z, X));
    let (a, b) = (m.ring(rim), m.ring(high));
    m.face(side, true, vec![vec![(a, true)], vec![(b, false)]]);
    m.face(low, false, vec![vec![(a, false)]]);
    m.face(top, true, vec![vec![(b, true)]]);
    has_volume(&m.finish(), 36.0 * PI, 1e-12);
}

/// A post with an elliptic foot on a plate, and a ball that fills the corner around it. The
/// centre of the ball moves outside of the post, and the round face looks inwards.
#[test]
fn a_filled_corner_around_an_ellipse() {
    let (a, b, h, r) = (10.0, 6.0, 8.0, 1.0);
    let mut m = Model::new(Pose::some()[1]);
    m.block([-20.0, -20.0, -3.0], [20.0, 20.0, 0.0], false);
    let plate = m.shells[0].1[1].surface;
    let foot = m.ellipse([0.0, 0.0, r], Z, X, a, b);
    let up = m.pose.dir(Z);
    let side = m.shape(67, vec![P(foot), V(up), F(1.0)]);
    let around = |z: f64| -> Vec<V3> {
        let at = |i: usize| {
            let (s, c) = (TAU * (i % 24) as f64 / 24.0).sin_cos();
            let n = unit([c / a, s / b, 0.0]);
            [a * c + r * n[0], b * s + r * n[1], z]
        };
        (0..=24).map(at).collect()
    };
    let above = m.plane([0.0, 0.0, r], Z, X);
    let wider = m.shape(60, vec![C(b'U'), L(false), P(side), F(r * 1e-3), NoF]);
    let path = m.ring_between(above, wider, &around(r));
    let mut v = vec![C(b'R'), P(side), P(plate), P(path)];
    v.extend([F(r * 1e-3), F(r * 1e-3), F(1.0), F(1.0), P(0), P(0), P(0), P(0)]);
    let blend = m.shape(56, v);
    let bound = m.shape(59, vec![N(1), P(blend)]);
    let rim = m.ring_between(plate, bound, &around(0.0));
    let top = m.ellipse([0.0, 0.0, h], Z, X, a, b);
    let lid = m.plane([0.0, 0.0, h], Z, X);
    let [foot, rim, top] = [foot, rim, top].map(|c| m.ring(c));
    m.shells[0].1[1].loops.push(vec![(rim, false)]);
    // Its normal points away from the centre of the ball, and so into the material.
    m.face(blend, false, vec![vec![(rim, true)], vec![(foot, false)]]);
    m.face(side, true, vec![vec![(foot, true)], vec![(top, false)]]);
    m.face(lid, true, vec![vec![(top, true)]]);
    let x = read(&m.finish().text()).unwrap();
    let area = r * r * (1.0 - PI / 4.0);
    let moment = r * r * r * (5.0 / 6.0 - PI / 4.0);
    let want = 4800.0 + PI * a * b * h + area * round_ellipse(a, b) + TAU * moment;
    let v = volume(&x);
    assert!((v / want - 1.0).abs() < 1e-9, "{v} instead of {want}, {:?}", x.warnings);
    assert!(x.is_well(), "{:?}", x.warnings);
}

// Wrong solids.

/// What two balls of radius 5 have in common, with centres 6 mm apart. The circle between
/// them is a trimmed curve on a circle with a negative sense.
#[test]
#[ignore = "a trimmed curve ignores the sense of its basis: the union of the balls comes out, 938.3 mm3 instead of 108.9, without a warning"]
fn what_two_balls_share_is_not_their_union() {
    let mut m = Model::new(Pose::HOME);
    let balls =
        [-3.0, 3.0].map(|x| m.shape(53, vec![V([x * 1e-3, 0.0, 0.0]), F(5e-3), V(Z), V(X)]));
    let c = m.circle([0.0; 3], [-1.0, 0.0, 0.0], Y, 4.0);
    m.doc.node(c).values[6] = C(b'-');
    let start = V([0.0, 4e-3, 0.0]);
    let ring = m.shape(133, vec![P(c), start.clone(), start, F(TAU), F(0.0)]);
    let e = m.ring(ring);
    m.face(balls[0], true, vec![vec![(e, true)]]);
    m.face(balls[1], true, vec![vec![(e, false)]]);
    let d = m.finish();
    // Neither the check nor the audit sees anything, because the union is a sound solid.
    audit_body(&read(&d.text()).unwrap().assembly.solids[0].body).unwrap();
    has_volume(&d, 2.0 * PI * 4.0 * 13.0 / 3.0, 1e-12);
}

#[test]
#[ignore = "the same sense, on a cube without a corner: refused, because loops and normal contradict each other"]
fn a_cube_without_a_corner_with_trimmed_arcs() {
    let x = has_volume(&scooped(true), scooped_volume(), 1e-12);
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
}

#[test]
#[ignore = "the same sense, on a block with a rounded edge: 75.9 mm3 instead of 94.7, with a warning that a normal has been turned"]
fn a_rounded_edge_with_trimmed_arcs() {
    let x = has_volume(&rounded(1.0, true).model.finish(), rounded_volume(1.0), 1e-12);
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
}

/// The curve of a fin runs along that fin, not along the edge. If the first fin has no
/// curve, that of the second one is taken, which runs against the edge.
#[test]
#[ignore = "the curve of the second fin is taken to run along the edge"]
fn the_curve_of_a_second_fin_runs_along_that_fin() {
    let made = rounded(1.0, false);
    let mut m = made.model;
    let below = m.edges[made.arcs[0]].clone();
    m.body();
    let mut d = m.doc;
    // The arc below: the fin with a negative sense gets a circle that runs along it.
    let edge =
        d.nodes.iter().find(|n| n.kind == 16 && matches!(n.values[6], P(c) if c == below.curve));
    let edge = edge.unwrap().index;
    let of = |n: &common::Node| n.kind == 17 && matches!(n.values[6], P(e) if e == edge);
    let back = d.nodes.iter().find(|n| of(n) && matches!(n.values[9], C(b'-'))).unwrap().index;
    let c = d.node(below.curve);
    c.values[8] = V(DOWN);
    d.node(edge).values[6] = P(0);
    d.node(edge).values[2] = F(1e-7);
    d.node(back).values[7] = P(below.curve);
    has_volume(&d, rounded_volume(1.0), 1e-9);
}

/// A vertex may have a tolerance larger than the small shapes around it. The file of a
/// real capacitor has 20 rounded edges whose ends lie in such vertices. OpenCASCADE finds
/// 1.0579 mm3 in its STEP twin, and the reader gives 1.0243.
#[test]
#[ignore = "the short arcs of a rounding are missing, and nothing says so"]
fn an_arc_inside_a_wide_vertex_is_not_lost_silently() {
    let r = 0.012;
    let made = rounded(r, false);
    let mut m = made.model;
    // Each arc becomes one vertex halfway along it.
    for (k, e) in made.arcs.into_iter().enumerate() {
        let (a, b) = (5 * k + 2, 5 * k + 3);
        let q = 4.0 - r + r * 0.5f64.sqrt();
        m.points[a] = [q, q, 6.0 * k as f64];
        for x in &mut m.edges {
            if let Some(ends) = &mut x.ends {
                ends.iter_mut().filter(|v| **v == b).for_each(|v| *v = a);
            }
        }
        for f in m.shells.iter_mut().flat_map(|s| &mut s.1) {
            f.loops.iter_mut().for_each(|l| l.retain(|u| u.0 != e));
        }
    }
    // The straight edges and planes stay where they were.
    m.body();
    let mut d = m.doc;
    for n in &mut d.nodes {
        if n.kind == 18 {
            n.values[6] = F(1e-5);
        }
        if n.kind == 16 {
            n.values[2] = F(1e-5);
        }
    }
    let x = read(&d.text()).unwrap();
    for s in &x.assembly.solids {
        for (id, _) in s.body.faces() {
            assert!(heartwood::mass::face_mass(&s.body, id).area > 0.0, "a face without area");
        }
        assert!(s.tolerance > 1e-3 && !x.warnings.is_empty(), "nothing says that corners are off");
    }
}

#[test]
#[ignore = "corners 0.009 mm off are taken without a word, and the tolerance is given as 0"]
fn a_corner_that_is_off_is_said() {
    let mut m = Model::new(Pose::HOME);
    m.block([0.0; 3], [2.0, 3.0, 5.0], false);
    let mut d = m.finish();
    let i = d.nodes.iter().position(|n| n.kind == 29).unwrap();
    d.nodes[i].values[5] = V([9e-6, 0.0, 0.0]);
    let x = read(&d.text()).unwrap();
    assert!(
        x.assembly.solids.is_empty() || x.assembly.solids[0].tolerance > 5e-3,
        "{:?}",
        x.warnings
    );
}

#[test]
#[ignore = "two discs back to back pass as a solid with a volume of zero"]
fn a_solid_has_a_volume() {
    let mut m = Model::new(Pose::HOME);
    let s = m.plane([0.0; 3], Z, X);
    let c = m.circle([0.0; 3], Z, X, 2.0);
    let e = m.ring(c);
    m.face(s, true, vec![vec![(e, true)]]);
    m.face(s, false, vec![vec![(e, false)]]);
    let x = read(&m.finish().text()).unwrap();
    assert!(x.assembly.solids.is_empty(), "{:?}", mass(&x.assembly.solids[0].body));
}

/// The control points of a B-spline have no limit, unlike all other points. `plane_of`
/// makes a plane of these four, whose normal is then (0, 0, 0).
#[test]
#[ignore = "a control point at 1e300 makes a plane without a normal, and 20 mm3 come out instead of 24, without a warning"]
fn a_control_point_that_overflows() {
    let mut m = Model::new(Pose::HOME);
    m.block([1.0; 3], [3.0, 4.0, 5.0], false);
    // The top, with the normal upwards.
    let top = Frame::WORLD.at(vec3(0.0, 0.0, 5.0));
    let top = NurbsSurface::plane_patch(&top, (0.0, 4.0), (0.0, 5.0)).unwrap();
    let top = b_surface(&mut m, &top);
    m.shells[0].1[1].surface = top;
    let mut d = m.finish();
    has_volume(&d, 24.0, 1e-12);
    d.nodes.iter_mut().find(|n| n.kind == 45).unwrap().values[2] = F(1e300);
    let x = read(&d.text()).unwrap();
    if let Some(s) = x.assembly.solids.first() {
        assert!((mass(&s.body).volume / 24.0 - 1.0).abs() < 1e-9, "{:?}", mass(&s.body));
    }
}

#[test]
#[ignore = "one point of a hollow decides that it lies in its solid, so a ball that sticks out passes"]
fn a_hollow_that_sticks_out() {
    let mut m = Model::new(Pose::HOME);
    m.block([0.0; 3], [9.0; 3], false);
    m.shells.push((0, Vec::new()));
    let s = m.shape(53, vec![V([4.5e-3, 4.5e-3, 1e-3]), F(2e-3), V(Z), V(X)]);
    m.face(s, false, vec![]);
    let x = read(&m.finish().text()).unwrap();
    assert!(x.assembly.solids.is_empty(), "{:?}", audit_body(&x.assembly.solids[0].body));
}

/// The chart of a rim lists its points twice, so the curve goes round twice.
#[test]
#[ignore = "a rim that goes round twice is taken: 228.2 mm3 instead of 234.5, without a warning, and check and audit pass"]
fn a_chart_that_goes_round_twice() {
    let f = Frame::from_z(vec3(0.3, 0.2, 0.1), vec3(0.1, 0.2, 1.0));
    let side = Frame::from_z(vec3(-8.0, 0.0, 3.0), vec3(1.0, 0.1, 0.3));
    let b =
        boolean(&p::cylinder(&f, 3.0, 9.0), &p::cylinder(&side, 1.0, 20.0), Op::Subtract).unwrap();
    let mut d = export(&b, &PLAIN, &mut Rng::new(1));
    let chart = d.nodes.iter_mut().find(|n| n.kind == 40).unwrap();
    // The points come behind seven numbers, and the last one is the first.
    let again = chart.values[8..].to_vec();
    chart.values.extend(again);
    chart.count = Some(chart.values.len() - 7);
    let x = read(&d.text()).unwrap();
    if let Some(s) = x.assembly.solids.first() {
        let (v, want) = (mass(&s.body).volume, mass(&b).volume);
        let audit = audit_body(&s.body);
        assert!((v / want - 1.0).abs() < 1e-9, "{v} instead of {want}, {:?} {audit:?}", x.warnings);
    }
}

/// A ball of radius 5 without a smaller one of radius 3 whose centre lies 4 mm to the side,
/// both as splines. The poles of the smaller ball, 3 mm above and below its centre, lie on
/// the rim between the two. This is a fault of the kernel, and STEP files have it too.
#[test]
#[ignore = "a face whose rim runs through the pole of its spline has an area of zero, and the volume is 4% off"]
fn a_rim_through_the_poles_of_a_spline() {
    let (big, small) =
        (p::sphere(&Frame::WORLD, 5.0), p::sphere(&Frame::WORLD.at(vec3(4.0, 0.0, 0.0)), 3.0));
    let b = boolean(&big, &small, Op::Subtract).unwrap();
    // The rim lies at x = 4, so half of the smaller ball and a cap of height 1 are gone.
    let want = 500.0 / 3.0 * PI - 18.0 * PI - PI * 14.0 / 3.0;
    assert!((mass(&b).volume / want - 1.0).abs() < 1e-12);
    has_volume(&export(&as_splines(&b, 1.0), &PLAIN, &mut Rng::new(1)), want, 1e-9);
}

/// What a ball and a can have in common, 100 times larger than most parts here, with the
/// ball and the side of the can as splines. In small sizes the audit agrees. This is a
/// fault of the kernel, and the sewing of files asks the audit when it is in doubt.
#[test]
#[ignore = "the audit finds a winding of 2 inside of a sound solid"]
fn the_audit_passes_a_large_ball_as_a_spline() {
    let can = Frame::from_z(vec3(-30.0, 20.0, -40.0), vec3(-0.7, 0.3, 0.6));
    let (ball, can) = (p::sphere(&Frame::WORLD, 520.0), p::cylinder(&can, 360.0, 620.0));
    let b = boolean(&ball, &can, Op::Intersect).unwrap();
    audit_body(&b).unwrap();
    let c = as_splines(&b, 0.0);
    assert!((mass(&c).volume / mass(&b).volume - 1.0).abs() < 1e-9);
    audit_body(&c).unwrap();
}

/// A ring of radii 10 and 3, of which a plane at x = d takes away all that is below it.
/// Slices at each height are parts of an annulus, and these have a formula.
fn cut_ring(d: f64) -> f64 {
    let part =
        |r: f64| if r > d { r * r * (d / r).acos() - d * (r * r - d * d).sqrt() } else { 0.0 };
    let n = 200_000;
    let slice = |i: usize| {
        let c = (PI * ((i as f64 + 0.5) / n as f64 - 0.5)).cos();
        (part(10.0 + 3.0 * c) - part(10.0 - 3.0 * c)) * 3.0 * c
    };
    (0..n).map(slice).sum::<f64>() * PI / n as f64
}

/// The plane passes the saddle of the ring at 3e-5 mm, where two branches of the curve
/// almost meet. The 45 points in the file lie on the right one, to the last digit.
#[test]
#[ignore = "between the points the curve strays: 440.739 mm3 instead of 441.112, no warning, and the audit fails"]
fn a_plane_close_to_the_saddle_of_a_ring() {
    let d = 7.0 + 3e-5;
    let ring = p::torus(&Frame::WORLD, 10.0, 3.0);
    let half = p::block(&Frame::WORLD.at(vec3(d, -30.0, -30.0)), vec3(60.0, 60.0, 60.0));
    let b = boolean(&ring, &half, Op::Intersect).unwrap();
    assert!((mass(&b).volume / cut_ring(d) - 1.0).abs() < 1e-6);
    let x = read(&export(&b, &PLAIN, &mut Rng::new(1)).text()).unwrap();
    assert!((volume(&x) / cut_ring(d) - 1.0).abs() < 1e-6, "{} {:?}", volume(&x), x.warnings);
}

/// Half of a can, cut along its axis, whose round side is a closed spline with its seam in
/// the middle of the face. The two arcs are curves in that surface and run over the seam,
/// from three quarters of a turn to five quarters. Real files have the same. `end` is where
/// they end, and the seam lies where that puts it.
fn half_a_can(end: f64) -> Doc {
    let (r, h) = (3.0, 4.0);
    let mut m = Model::new(Pose::HOME);
    let turn = Transform::rotate(Vec3::ZERO, Vec3::Z, 2.5 * PI - end);
    let (o, x) = (Vec3::ZERO, turn.dir(Vec3::X));
    let seam = Frame::from_zx(o, Vec3::Z, x);
    let side = NurbsSurface::cylinder_patch(&seam, r, (0.0, TAU), (0.0, h)).unwrap();
    let side = b_surface(&mut m, &side);
    for z in [0.0, h] {
        m.points.extend([[0.0, -r, z], [0.0, r, z]]);
    }
    let on = |m: &mut Model, v: f64, ends: [usize; 2]| {
        let (from, to) = (end - PI, end);
        let net = m.doc.list(45, 4, [from, v, to, v].map(F).to_vec());
        let mult = m.doc.list(127, 2, vec![N(2), N(2)]);
        let set = m.doc.list(128, 2, vec![F(from), F(to)]);
        let (no, one) = (L(false), U(1));
        let v = vec![
            N(1),
            D(2),
            N(2),
            D(2),
            one.clone(),
            no.clone(),
            no.clone(),
            no,
            one,
            P(net),
            P(mult),
            P(set),
        ];
        let c = m.doc.add(136, v);
        let c = m.shape(134, vec![P(c), P(0)]);
        let c = m.shape(137, vec![P(side), P(c), P(0), NoF]);
        let [a, b] = ends.map(|i| V(m.pose.at(m.points[i])));
        let c = m.shape(133, vec![P(c), a, b, F(from), F(to)]);
        m.edges.push(Edge { curve: c, ends: Some(ends) });
        m.edges.len() - 1
    };
    let (low, high) = (on(&mut m, 0.0, [0, 1]), on(&mut m, h, [2, 3]));
    let (across, over) = (m.straight(1, 0), m.straight(3, 2));
    let (left, right) = (m.straight(0, 2), m.straight(1, 3));
    let (bottom, top) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, h], Z, X));
    let wall = m.plane([0.0; 3], [-1.0, 0.0, 0.0], Y);
    m.face(side, true, vec![vec![(low, true), (right, true), (high, false), (left, false)]]);
    m.face(wall, true, vec![vec![(across, true), (left, true), (over, false), (right, false)]]);
    m.face(top, true, vec![vec![(high, true), (over, true)]]);
    m.face(bottom, false, vec![vec![(across, false), (low, false)]]);
    m.finish()
}

#[test]
#[ignore = "a curve that runs over the seam of a closed spline stops there, because its parameter is cut off"]
fn a_curve_in_a_surface_runs_over_the_seam() {
    // Without the seam between its ends it is right.
    has_volume(&half_a_can(1.5 * PI), 18.0 * PI, 1e-6);
    has_volume(&half_a_can(2.5 * PI), 18.0 * PI, 1e-6);
}

// Refusals of ordinary files.

/// Writes a file with one user field of a whole number behind every node.
fn with_user_fields(d: &Doc) -> Vec<u8> {
    let about = ": TRANSMIT FILE created by modeller version 1300000";
    let mut out = format!("T{} {about}17 SCH_1300000_130061 ", about.len());
    for n in &d.nodes {
        out += &format!("{} ", n.kind);
        if let Some(c) = n.count {
            out += &format!("{c} ");
        }
        out += &format!("{} ", n.index);
        for v in &n.values {
            out += &word(v);
        }
        out += "0 ";
    }
    (out + "1 0 ").into_bytes()
}

/// All 12 real files with user fields have one behind every node, also behind charts,
/// limits and the values of attributes. Before commit 8c2837a they were read.
#[test]
#[ignore = "user fields behind charts, limits and values are not expected, so the file is refused"]
fn user_fields_stand_behind_every_node() {
    let mut r = Rng::new(1);
    let f = Frame::WORLD;
    let side = Frame::from_z(vec3(-9.0, 0.0, 4.0), vec3(1.0, 0.0, 0.0));
    let b =
        boolean(&p::cylinder(&f, 3.0, 8.0), &p::cylinder(&side, 1.0, 18.0), Op::Subtract).unwrap();
    let d = export(&b, &PLAIN, &mut r);
    assert!(d.nodes.iter().any(|n| n.kind == 40));
    let x = read(&with_user_fields(&d)).unwrap();
    assert!((volume(&x) / mass(&b).volume - 1.0).abs() < 1e-9);
}

/// Altium writes version 12006 and 12103. There a `LIST` is as in 9008, and the fields
/// of an `ATTRIB_DEF` got their names between these two.
#[test]
#[ignore = "of 1,232 real files 268 are refused because the reader has no layout for 11004 to 12103"]
fn the_lists_of_version_12() {
    let head = "T51 : TRANSMIT FILE created by modeller version 120000017 SCH_1200000_";
    let list = "70 2 0 0 0 0 4 1 20 0 0 0 1 T";
    let defs = [
        ("11004", "80 1 3 0 0 8001 0 0 0 0 3 5 0 0 FFFFTFTFFFFFFF2 "),
        ("12006", "80 1 3 0 0 8001 0 0 0 0 3 5 0 0 FFFFTFTFFFFFFF2 "),
        ("12103", "80 1 3 0 0 8001 0 0 0 0 3 5 0 0 0 FFFFTFTFFFFFFF2 "),
    ];
    for (version, def) in defs {
        let text = format!("{head}{version}0 {list}{def}1 0 ");
        let f = File::parse(text.as_bytes()).unwrap_or_else(|e| panic!("{version}: {e}"));
        assert_eq!(f.nodes().count(), 2);
    }
}

/// A can that a slanted plane cuts, with its side as another kind of surface. The rim is
/// an intersection curve whose points lie 0.35 rad apart, as in real files.
fn slanted(r: f64, side: impl Fn(&mut Model) -> (u32, bool)) -> Doc {
    let (h, k) = (2.0 * r, 0.5);
    let mut m = Model::new(Pose::HOME);
    let (side, same) = side(&mut m);
    let n = unit([-k, 0.0, 1.0]);
    let (low, top) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, h], n, Y));
    let points: Vec<V3> = (0..=18)
        .map(|i| {
            let (s, c) = (TAU * (i % 18) as f64 / 18.0).sin_cos();
            [r * c, r * s, h + k * r * c]
        })
        .collect();
    let rim = m.ring_between(top, side, &points);
    let foot = m.circle([0.0; 3], Z, X, r);
    let (rim, foot) = (m.ring(rim), m.ring(foot));
    m.face(side, same, vec![vec![(foot, true)], vec![(rim, false)]]);
    m.face(low, false, vec![vec![(foot, false)]]);
    m.face(top, true, vec![vec![(rim, true)]]);
    m.finish()
}

#[test]
fn a_slanted_cut_through_a_cylinder() {
    let d = slanted(1000.0, |m| (m.cylinder([0.0; 3], Z, X, 1000.0), true));
    let x = has_volume(&d, 2.0 * PI * 1e9, 1e-9);
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
}

#[test]
#[ignore = "intersection curves on swept, spun and offset surfaces are not refined between their points"]
fn a_slanted_cut_through_a_spun_line() {
    // Turning a line that runs up gives a normal towards the axis.
    let d = slanted(1000.0, |m| {
        let l = m.line([1000.0, 0.0, 0.0], [1000.0, 0.0, 1.0]);
        (m.shape(68, vec![P(l), V([0.0; 3]), V(Z), NoV, NoV, NoF, NoF, V(X), F(1.0)]), false)
    });
    let x = has_volume(&d, 2.0 * PI * 1e9, 1e-9);
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
}

#[test]
#[ignore = "the same for a circle that is swept upwards"]
fn a_slanted_cut_through_a_swept_circle() {
    let d = slanted(1000.0, |m| {
        let c = m.circle([0.0; 3], Z, X, 1000.0);
        (m.shape(67, vec![P(c), V(Z), F(1.0)]), true)
    });
    let x = has_volume(&d, 2.0 * PI * 1e9, 1e-9);
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
}

/// A circle that touches the axis about which it turns. A real file has it as an
/// `ELLIPSE` with equal radii.
#[test]
#[ignore = "a ring without a hole is refused when it is a spun circle: the loops of its faces run the wrong way round"]
fn a_spun_circle_that_touches_the_axis() {
    let r = 4.25;
    let mut m = Model::new(Pose::HOME);
    let c = m.circle([r, 0.0, 0.0], [0.0, -1.0, 0.0], X, r);
    let s = m.shape(68, vec![P(c), V([0.0; 3]), V(Z), NoV, NoV, NoF, NoF, V(X), F(1.0)]);
    // The circle runs up on the outer side, and up times the motion points inwards.
    m.face(s, false, vec![]);
    has_volume(&m.finish(), 2.0 * PI * PI * r * r * r, 1e-9);
}

/// The ball that rounds the edge between a cylinder and a slanted plane moves on an
/// ellipse. Real files have 21 of these.
#[test]
#[ignore = "a blend whose path is an ELLIPSE is refused"]
fn a_rolling_ball_on_an_ellipse() {
    let (big, h, r) = (10.0, 20.0, 1.0);
    let v = volume(&read(&rolled(big, h, 0.5, r).text()).unwrap());
    // The ball takes less than its corner of a square around the rim.
    let whole = PI * big * big * h;
    assert!(v < whole && v > whole - r * r * round_ellipse(big * 1.12, big), "{v}");
}

/// A wall whose front is a wave with 40 crests, and whose rims are curves in that
/// surface: straight lines in its parameters. The reader puts at most 65 points on such
/// a line. Threads of real screws fail like this.
#[test]
#[ignore = "a curve in a surface gets 64 points for each of its own pieces, however wavy the surface is"]
fn a_curve_in_a_wavy_surface() {
    let (len, h, w) = (40.0, 3.0, 5.0);
    let mut m = Model::new(Pose::HOME);
    // Control points up and down in turn. The wave is the same above and below y = 0.
    let n = 163;
    let y = |i: usize| match i {
        0 | 1 | 161 | 162 => 0.0,
        i => [0.0, 0.3, 0.0, -0.3][(i - 1) % 4],
    };
    let place = |i: usize| [len * i as f64 / 162.0, y(i)];
    let net: Vec<Val> = (0..n)
        .flat_map(|i| [0.0, h].map(|z| [place(i)[0], place(i)[1], z]))
        .flat_map(|q| q.map(|x| F(x * 1e-3)))
        .collect();
    let net = m.doc.list(45, net.len(), net);
    let inner = n - 3;
    let mut mult = vec![N(1); inner + 1];
    (mult[0], mult[inner]) = (N(4), N(4));
    let um = m.doc.list(127, mult.len(), mult);
    let us = m.doc.list(128, inner + 1, (0..=inner).map(|i| F(i as f64)).collect());
    let vm = m.doc.list(127, 2, vec![N(2), N(2)]);
    let vs = m.doc.list(128, 2, vec![F(0.0), F(1.0)]);
    let v = vec![
        L(false),
        L(false),
        N(3),
        N(1),
        D(n as i64),
        D(2),
        U(1),
        U(1),
        D(inner as i64 + 1),
        D(2),
        L(false),
        L(false),
        L(false),
        U(1),
        N(3),
        P(net),
        P(um),
        P(vm),
        P(us),
        P(vs),
    ];
    let s = m.doc.add(126, v);
    let front = m.shape(124, vec![P(s), P(0)]);
    let on = |m: &mut Model, v: f64| {
        let net = [0.0, v, inner as f64, v].map(F).to_vec();
        let net = m.doc.list(45, 4, net);
        let mult = m.doc.list(127, 2, vec![N(2), N(2)]);
        let set = m.doc.list(128, 2, vec![F(0.0), F(1.0)]);
        let v = vec![
            N(1),
            D(2),
            N(2),
            D(2),
            U(1),
            L(false),
            L(false),
            L(false),
            U(1),
            P(net),
            P(mult),
            P(set),
        ];
        let c = m.doc.add(136, v);
        let c = m.shape(134, vec![P(c), P(0)]);
        m.shape(137, vec![P(front), P(c), P(0), NoF])
    };
    let (low, high) = (on(&mut m, 0.0), on(&mut m, 1.0));
    for z in [0.0, h] {
        m.points.extend([[0.0, 0.0, z], [len, 0.0, z], [len, w, z], [0.0, w, z]]);
    }
    let mut row = |a: usize, c: u32| {
        m.edges.push(Edge { curve: c, ends: Some([a, a + 1]) });
        let e = m.edges.len() - 1;
        [e, m.straight(a + 1, a + 2), m.straight(a + 2, a + 3), m.straight(a + 3, a)]
    };
    let (l, u) = (row(0, low), row(4, high));
    let up = [0, 1, 2, 3].map(|i| m.straight(i, i + 4));
    let sides = [
        front,
        m.plane([len, 0.0, 0.0], X, Y),
        m.plane([0.0, w, 0.0], Y, X),
        m.plane([0.0; 3], [-1.0, 0.0, 0.0], Y),
    ];
    for i in 0..4 {
        // Along the wave times up points to the front, which is outside.
        let j = (i + 1) % 4;
        let l = vec![(l[i], true), (up[j], true), (u[i], false), (up[i], false)];
        m.face(sides[i], true, vec![l]);
    }
    let (bottom, top) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, h], Z, X));
    m.face(top, true, vec![u.iter().map(|&e| (e, true)).collect()]);
    m.face(bottom, false, vec![l.iter().rev().map(|&e| (e, false)).collect()]);
    let v = volume(&read(&m.finish().text()).unwrap());
    assert!((v / (len * h * w) - 1.0).abs() < 1e-3, "{v}");
}

/// An edge of a file has a tolerance of its own. The reader does not look at it, but since
/// commit 415c9bb it measures the gap itself and says it. Before that it refused the body.
#[test]
fn the_tolerance_of_an_edge_counts() {
    let mut m = Model::new(Pose::HOME);
    m.block([0.0; 3], [2.0, 3.0, 5.0], false);
    let line = m.edges[0].curve;
    m.body();
    let mut d = m.doc;
    let V(at) = d.node(line).values[7] else { panic!() };
    d.node(line).values[7] = V(add(at, [0.0, 2.1e-7, 2.1e-7]));
    let e = d.nodes.iter_mut().find(|n| n.kind == 16 && matches!(n.values[6], P(c) if c == line));
    e.unwrap().values[2] = F(1e-6);
    let x = read(&d.text()).unwrap();
    assert!((volume(&x) / 30.0 - 1.0).abs() < 1e-3);
    // It lies 2.1e-4 mm off each of its two faces.
    assert!(x.assembly.solids[0].tolerance >= 2.09e-4, "{}", x.assembly.solids[0].tolerance);
    assert!(!x.warnings.is_empty());
}

// Silence and damage.

#[test]
#[ignore = "half of the copies are missing, and no warning says so"]
fn copies_beyond_the_limit_are_not_dropped_silently() {
    let d = nested(19);
    let x = read(&d.text()).unwrap();
    assert_eq!(x.assembly.count(), 1 << 19);
    assert!(x.assembly.placed().len() as u64 == x.assembly.count() || !x.warnings.is_empty());
}

/// A circle that turns about its own axis sweeps no area. As a surface it has a place
/// for each point nowhere and everywhere, and the search for it does not end. This is the
/// only cause of a hang that the fuzzer found in 1.2 million files.
#[test]
#[ignore = "a file of a few kB runs for more than 29 minutes, and nobody has waited for the end"]
fn a_circle_that_turns_about_its_own_axis() {
    let f = Frame::from_z(vec3(0.3, 0.2, 0.1), vec3(0.1, 0.2, 1.0));
    let side = Frame::from_z(vec3(-8.0, 0.0, 3.0), vec3(1.0, 0.1, 0.3));
    let b =
        boolean(&p::cylinder(&f, 3.0, 9.0), &p::cylinder(&side, 1.0, 20.0), Op::Subtract).unwrap();
    let mut d = export(&b, &PLAIN, &mut Rng::new(1));
    // The round side becomes the circle at its foot, turned about its own axis.
    let of = |v: heartwood::math::Vec3, k: f64| V([v.x * k, v.y * k, v.z * k]);
    let c = d.add(
        31,
        vec![
            D(0),
            P(0),
            P(0),
            P(0),
            P(0),
            P(0),
            C(b'-'),
            of(f.o, 1e-3),
            of(f.z, 1.0),
            of(f.x, 1.0),
            F(3e-3),
        ],
    );
    let old = d.nodes.iter().find(|n| n.kind == 51 && matches!(n.values[9], F(r) if r == 3e-3));
    let i = old.unwrap().index;
    let mut v =
        vec![D(0), P(0), P(0), P(0), P(0), P(0), C(b'+'), P(c), of(f.o, 1e-3), of(f.z, 1.0)];
    v.extend([NoV, NoV, NoF, NoF, of(f.x, 1.0), F(1.0)]);
    *d.node(i) = common::Node { kind: 68, index: i, count: None, values: v };
    let data = d.text();
    let (send, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(read(&data).map(|x| x.warnings)));
    let x = done.recv_timeout(std::time::Duration::from_secs(10));
    println!("{:?}", x.expect("the reader is still at it after 10 s"));
}

/// A ball as a B-spline, and an offset of an offset of it. Each offset is a spline of its
/// own, and the second one has poles that are not exact, so nothing can follow it. The
/// search ends only when it has very many patches, and each body tries again.
#[test]
#[ignore = "a file of 3 kB takes seconds and hundreds of megabytes, and as much time again for each further body"]
fn an_offset_that_cannot_be_followed_ends_soon() {
    let mut m = Model::new(Pose::HOME);
    let ball = NurbsSurface::sphere_patch(&Frame::WORLD, 2.0, (0.0, TAU), (-PI / 2.0, PI / 2.0));
    let ball = b_surface(&mut m, &ball.unwrap());
    let s = m.shape(60, vec![C(b'V'), L(true), P(ball), F(-1.8e-4), F(1.0)]);
    let s = m.shape(60, vec![C(b'V'), L(true), P(s), F(4.2e-4), F(1.0)]);
    m.face(s, true, vec![]);
    let d = m.finish();
    let clock = Instant::now();
    let x = read(&d.binary()).unwrap();
    println!("{:?}", x.warnings);
    assert!(
        clock.elapsed().as_secs_f64() < 0.5,
        "{:?} for {} bytes",
        clock.elapsed(),
        d.binary().len()
    );
}
