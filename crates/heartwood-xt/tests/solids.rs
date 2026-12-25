//! Solids with a volume from a closed form, at the origin, turned and far away, in
//! text and binary, and with the nodes of the file in another order.

mod common;

use common::Val::*;
use common::*;
use heartwood::Body;
use heartwood::audit::audit_body;
use heartwood::mass::mass;
use heartwood::topo::check;
use heartwood_xt::{ErrorKind, Import, read};
use std::f64::consts::{PI, TAU};

const X: V3 = [1.0, 0.0, 0.0];
const Y: V3 = [0.0, 1.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];

fn one(doc: &Doc) -> Import {
    let text = read(&doc.text()).unwrap();
    let binary = read(&doc.binary()).unwrap();
    let mut other = doc.clone();
    other.nodes.reverse();
    let other = read(&other.text()).unwrap();
    for x in [&text, &binary, &other] {
        assert_eq!(x.assembly.solids.len(), 1, "{:?}", x.warnings);
        assert!(x.is_well(), "{:?}", x.warnings);
    }
    let bits = |x: &Import| {
        let m = mass(&x.assembly.solids[0].body);
        (m.volume.to_bits(), m.area.to_bits(), m.centroid.x.to_bits())
    };
    assert_eq!(bits(&text), bits(&binary));
    assert_eq!(bits(&text), bits(&other));
    text
}

fn is_solid(b: &Body, off: f64, volume: f64, close: f64) {
    check(b, 1e-6).unwrap();
    assert!(b.gap() <= 1.01 * off.max(1e-7), "{:e} and {off:e}", b.gap());
    let v = mass(b).volume;
    assert!((v / volume - 1.0).abs() < close, "{v} instead of {volume}");
}

/// Builds a model in three places and compares its volume and number of faces.
fn all(make: impl Fn(&mut Model), volume: f64, faces: usize, close: f64) {
    for (i, pose) in Pose::some().into_iter().enumerate() {
        let mut m = Model::new(pose);
        make(&mut m);
        let x = one(&m.finish());
        let s = &x.assembly.solids[0];
        assert_eq!(s.body.face_count(), faces);
        // Far away, numbers have fewer digits behind the point.
        is_solid(&s.body, s.tolerance, volume, if i == 2 { close.max(1e-7) } else { close });
        // The audit takes seconds for a surface with many patches.
        let free = s.body.faces().any(|f| f.1.surface.free().is_some());
        if i < if free { 1 } else { 2 } {
            audit_body(&s.body).unwrap();
        }
    }
}

#[test]
fn a_block() {
    all(|m| m.block([0.0; 3], [2.0, 3.0, 5.0], false), 30.0, 6, 1e-12);
}

#[test]
fn a_block_with_a_hollow() {
    let make = |m: &mut Model| {
        // The hollow comes first, so the file does not tell which one is outside.
        m.block([1.0; 3], [2.0; 3], true);
        m.shells.push((0, Vec::new()));
        m.block([0.0; 3], [4.0; 3], false);
    };
    all(make, 63.0, 12, 1e-12);
}

#[test]
fn two_lumps() {
    let make = |m: &mut Model| {
        m.block([0.0; 3], [1.0; 3], false);
        m.shells.push((1, Vec::new()));
        m.block([5.0; 3], [7.0; 3], false);
    };
    all(make, 9.0, 12, 1e-12);
}

#[test]
fn round_solids_without_seams() {
    let can = |m: &mut Model| {
        let side = m.cylinder([0.0; 3], Z, X, 2.0);
        let (low, high) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, 5.0], Z, X));
        let a = m.circle([0.0; 3], Z, X, 2.0);
        let b = m.circle([0.0, 0.0, 5.0], [0.0, 0.0, -1.0], X, 2.0);
        let (a, b) = (m.ring(a), m.ring(b));
        m.face(side, true, vec![vec![(a, true)], vec![(b, true)]]);
        m.face(low, false, vec![vec![(a, false)]]);
        m.face(high, true, vec![vec![(b, false)]]);
    };
    all(can, 20.0 * PI, 3, 1e-12);
    // The radius of a cone grows along its axis.
    let cone = |m: &mut Model| {
        let p = m.pose;
        let (s, c) = (0.6, 0.8);
        let rest = vec![V(p.at([0.0; 3])), V(p.dir(Z)), F(2e-3), F(s), F(c), V(p.dir(X))];
        let side = m.shape(52, rest);
        let (low, high) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, 4.0], Z, X));
        let a = m.circle([0.0; 3], Z, X, 2.0);
        let b = m.circle([0.0, 0.0, 4.0], Z, X, 5.0);
        let (a, b) = (m.ring(a), m.ring(b));
        m.face(side, true, vec![vec![(a, true)], vec![(b, false)]]);
        m.face(low, false, vec![vec![(a, false)]]);
        m.face(high, true, vec![vec![(b, true)]]);
    };
    all(cone, PI * 4.0 / 3.0 * (4.0 + 10.0 + 25.0), 3, 1e-12);
    let ball = |m: &mut Model| {
        let p = m.pose;
        let s = m.shape(53, vec![V(p.at([1.0; 3])), F(3e-3), V(p.dir(Z)), V(p.dir(X))]);
        m.face(s, true, vec![]);
    };
    all(ball, 36.0 * PI, 1, 1e-12);
}

/// An offset counts along the normal of its base, turned round when the sense of the
/// base is negative. The offset surface has the same sense.
#[test]
fn an_offset_follows_the_sense_of_its_base() {
    for (sense, d) in [(b'+', 0.5e-3), (b'-', -0.5e-3)] {
        let can = |m: &mut Model| {
            let base = m.cylinder([0.0; 3], Z, X, 1.5);
            m.doc.node(base).values[6] = C(sense);
            let side = m.shape(60, vec![C(b'V'), L(true), P(base), F(d), NoF]);
            m.doc.node(side).values[6] = C(sense);
            let (low, high) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, 5.0], Z, X));
            let a = m.circle([0.0; 3], Z, X, 2.0);
            let b = m.circle([0.0, 0.0, 5.0], [0.0, 0.0, -1.0], X, 2.0);
            let (a, b) = (m.ring(a), m.ring(b));
            // The normal of the face is that of the surface when both senses agree.
            m.face(side, sense == b'+', vec![vec![(a, true)], vec![(b, true)]]);
            m.face(low, false, vec![vec![(a, false)]]);
            m.face(high, true, vec![vec![(b, false)]]);
        };
        all(can, 20.0 * PI, 3, 1e-12);
    }
}

fn torus(m: &mut Model, major: f64, minor: f64) {
    let p = m.pose;
    let rest = vec![V(p.at([0.0; 3])), V(p.dir(Z)), F(major * 1e-3), F(minor * 1e-3), V(p.dir(X))];
    let s = m.shape(54, rest);
    m.face(s, true, vec![]);
}

/// The volume that a circle around a point at `major` sweeps with its part beyond
/// the axis.
fn swept(major: f64, minor: f64) -> f64 {
    let h = (minor * minor - major * major).sqrt();
    let part = minor * minor * (PI / 2.0 + (major / minor).asin()) + major * h;
    TAU * (2.0 / 3.0 * h.powi(3) + major * part)
}

#[test]
fn rings_apples_and_lemons() {
    all(|m| torus(m, 5.0, 2.0), 2.0 * PI * PI * 20.0, 1, 1e-12);
    all(|m| torus(m, 3.0, 5.0), swept(3.0, 5.0), 1, 1e-9);
    all(|m| torus(m, -3.0, 5.0), swept(-3.0, 5.0), 1, 1e-9);
}

#[test]
fn a_rolling_ball_on_a_straight_edge_is_a_cylinder() {
    // A block of 4 by 4 by 6 with one of its upright edges rounded.
    let r = 1.0;
    let make = |m: &mut Model| {
        let corners = [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [3.0, 4.0], [0.0, 4.0]];
        for z in [0.0, 6.0] {
            m.points.extend(corners.map(|c| [c[0], c[1], z]));
        }
        let mut row = |z: usize| -> Vec<usize> {
            let at = 5 * z;
            (0..5)
                .map(|i| {
                    let j = (i + 1) % 5;
                    if i != 2 {
                        return m.straight(at + i, at + j);
                    }
                    let curve = m.circle([3.0, 3.0, 6.0 * z as f64], Z, X, r);
                    m.edges.push(Edge { curve, ends: Some([at + 2, at + 3]) });
                    m.edges.len() - 1
                })
                .collect()
        };
        let (low, high) = (row(0), row(1));
        let up: Vec<usize> = (0..5).map(|i| m.straight(i, i + 5)).collect();
        let planes = [
            m.plane([0.0; 3], [0.0, -1.0, 0.0], X),
            m.plane([4.0, 0.0, 0.0], X, Y),
            0,
            m.plane([0.0, 4.0, 0.0], Y, X),
            m.plane([0.0; 3], [-1.0, 0.0, 0.0], Y),
        ];
        let spine = m.line([3.0, 3.0, 0.0], [3.0, 3.0, 6.0]);
        let range = [F(r * 1e-3), F(r * 1e-3), F(1.0), F(1.0)];
        let mut v = vec![C(b'R'), P(planes[1]), P(planes[3]), P(spine)];
        v.extend(range);
        v.extend([P(0), P(0), P(0), P(0)]);
        let blend = m.shape(56, v);
        for i in 0..5 {
            let j = (i + 1) % 5;
            let l = vec![(low[i], true), (up[j], true), (high[i], false), (up[i], false)];
            m.face(if i == 2 { blend } else { planes[i] }, true, vec![l]);
        }
        let (bottom, top) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, 6.0], Z, X));
        m.face(top, true, vec![high.iter().map(|&e| (e, true)).collect()]);
        m.face(bottom, false, vec![low.iter().rev().map(|&e| (e, false)).collect()]);
    };
    all(make, 6.0 * (16.0 - 1.0 + PI / 4.0), 7, 1e-12);
}

/// An upright prism on an ellipse whose upper rim a ball of radius `r` has rounded.
fn rounded(m: &mut Model, (a, b, h, r): (f64, f64, f64, f64), kind: u8) {
    let p = m.pose;
    let base = m.ellipse([0.0; 3], Z, X, a, b);
    let side = m.shape(67, vec![P(base), V(p.dir(Z)), F(1.0)]);
    let top = m.plane([0.0, 0.0, h], Z, X);
    let bottom = m.plane([0.0; 3], Z, X);
    let inner = |z: f64| -> Vec<V3> {
        let at = |i: usize| {
            let (s, c) = (TAU * (i % 24) as f64 / 24.0).sin_cos();
            let n = unit([c / a, s / b, 0.0]);
            [a * c - r * n[0], b * s - r * n[1], z]
        };
        (0..=24).map(at).collect()
    };
    let lower = m.plane([0.0, 0.0, h - r], Z, X);
    let shifted = m.shape(60, vec![C(b'U'), L(false), P(side), F(-r * 1e-3), NoF]);
    let spine = m.ring_between(lower, shifted, &inner(h - r));
    let mut v = vec![C(kind), P(side), P(top), P(spine)];
    v.extend([F(-r * 1e-3), F(-r * 1e-3), F(1.0), F(1.0), P(0), P(0), P(0), P(0)]);
    let blend = m.shape(56, v);
    let bound = m.shape(59, vec![N(0), P(blend)]);
    let rim = m.ring_between(top, bound, &inner(h));
    let waist = m.ellipse([0.0, 0.0, h - r], Z, X, a, b);
    let (low, waist, rim) = (m.ring(base), m.ring(waist), m.ring(rim));
    m.face(bottom, false, vec![vec![(low, false)]]);
    m.face(side, true, vec![vec![(low, true)], vec![(waist, false)]]);
    m.face(blend, true, vec![vec![(waist, true)], vec![(rim, false)]]);
    m.face(top, true, vec![vec![(rim, true)]]);
}

#[test]
fn a_rolling_ball_around_an_ellipse() {
    let (a, b, h, r) = (10.0, 6.0, 5.0, 1.0);
    // What the ball takes away: the area between the corner and the arc times the
    // length of the rim, less its moment times one full turn.
    let area = r * r * (1.0 - PI / 4.0);
    let moment = r * r * r * (5.0 / 6.0 - PI / 4.0);
    let volume = PI * a * b * h - (area * round_ellipse(a, b) - TAU * moment);
    all(|m| rounded(m, (a, b, h, r), b'R'), volume, 4, 1e-9);
}

#[test]
fn how_far_a_blend_is_off_is_said() {
    let mut m = Model::new(Pose::HOME);
    rounded(&mut m, (10.0, 6.0, 5.0, 1.0), b'R');
    let x = read(&m.finish().text()).unwrap();
    let w = x.warnings.iter().find(|w| w.message.contains("approximated")).unwrap();
    assert_eq!(w.kind, ErrorKind::Accuracy);
    assert_eq!(w.node.as_ref().unwrap().kind, "BLENDED_EDGE");
    assert!(x.assembly.solids[0].tolerance < 1e-4);
}

#[test]
fn blends_that_no_ball_leaves_are_refused() {
    let mut m = Model::new(Pose::HOME);
    rounded(&mut m, (10.0, 6.0, 5.0, 1.0), b'E');
    let x = read(&m.finish().text()).unwrap();
    assert!(x.assembly.solids.is_empty());
    assert_eq!(x.warnings[0].kind, ErrorKind::Unsupported);
    assert_eq!(x.warnings[0].node.as_ref().unwrap().kind, "BLENDED_EDGE");
}

/// A quarter of a can whose round side is a rational B-spline.
#[test]
fn a_rational_patch_and_a_rational_curve() {
    let (r, h) = (3.0, 4.0);
    let make = |m: &mut Model| {
        let p = m.pose;
        let w = 0.5f64.sqrt();
        let arc = [([r, 0.0], 1.0), ([r, r], w), ([0.0, r], 1.0)];
        let knots = |m: &mut Model, d: usize| {
            let n = d as i64 + 1;
            let mult = m.doc.list(127, 2, vec![N(n), N(n)]);
            (mult, m.doc.list(128, 2, vec![F(0.0), F(1.0)]))
        };
        let homogeneous = |c: &([f64; 2], f64), z: f64| {
            let q = p.at([c.0[0], c.0[1], z]);
            [F(q[0] * c.1), F(q[1] * c.1), F(q[2] * c.1), F(c.1)]
        };
        let arc_at = |m: &mut Model, z: f64| {
            let net: Vec<_> = arc.iter().flat_map(|c| homogeneous(c, z)).collect();
            let net = m.doc.list(45, net.len(), net);
            let (mult, set) = knots(m, 2);
            let v = vec![
                N(2),
                D(3),
                N(4),
                D(2),
                U(5),
                L(false),
                L(false),
                L(true),
                U(1),
                P(net),
                P(mult),
                P(set),
            ];
            let c = m.doc.add(136, v);
            m.shape(134, vec![P(c), P(0)])
        };
        let (low, high) = (arc_at(m, 0.0), arc_at(m, h));
        // The second index of the control points runs fastest.
        let net: Vec<_> =
            arc.iter().flat_map(|c| [homogeneous(c, 0.0), homogeneous(c, h)]).flatten().collect();
        let net = m.doc.list(45, net.len(), net);
        let ((um, us), (vm, vs)) = (knots(m, 2), knots(m, 1));
        let v = vec![
            L(false),
            L(false),
            N(2),
            N(1),
            D(3),
            D(2),
            U(5),
            U(5),
            D(2),
            D(2),
            L(true),
            L(false),
            L(false),
            U(1),
            N(4),
            P(net),
            P(um),
            P(vm),
            P(us),
            P(vs),
        ];
        let s = m.doc.add(126, v);
        let side = m.shape(124, vec![P(s), P(0)]);
        for z in [0.0, h] {
            m.points.extend([[0.0, 0.0, z], [r, 0.0, z], [0.0, r, z]]);
        }
        let mut row = |i: usize, curve: u32| {
            let a = m.straight(i, i + 1);
            m.edges.push(Edge { curve, ends: Some([i + 1, i + 2]) });
            let b = m.edges.len() - 1;
            [a, b, m.straight(i + 2, i)]
        };
        let (l, u) = (row(0, low), row(3, high));
        let up = [0, 1, 2].map(|i| m.straight(i, i + 3));
        let planes =
            [m.plane([0.0; 3], [0.0, -1.0, 0.0], X), side, m.plane([0.0; 3], [-1.0, 0.0, 0.0], Y)];
        for i in 0..3 {
            let j = (i + 1) % 3;
            m.face(
                planes[i],
                true,
                vec![vec![(l[i], true), (up[j], true), (u[i], false), (up[i], false)]],
            );
        }
        let (bottom, top) = (m.plane([0.0; 3], Z, X), m.plane([0.0, 0.0, h], Z, X));
        m.face(top, true, vec![u.iter().map(|&e| (e, true)).collect()]);
        m.face(bottom, false, vec![l.iter().rev().map(|&e| (e, false)).collect()]);
    };
    all(make, PI * r * r * h / 4.0, 5, 1e-10);
}
