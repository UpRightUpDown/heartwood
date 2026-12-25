//! Fillets and chamfers, with volumes known from formulas.

use heartwood::audit::audit_body;
use heartwood::blend::{BlendError, Chamfer, chamfer, edge_faces, fillet, smooth_chain};
use heartwood::boolean::{subtract, union};
use heartwood::mass::mass;
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Point, Transform, Vec3};
use heartwood::primitives::*;
use heartwood::topo::{Body, EdgeId, check};
use std::f64::consts::PI;

/// Checks a result in every way there is, and its volume and counts.
#[track_caller]
fn expect(b: &Body, volume: f64, counts: (usize, usize, usize)) {
    sound(b);
    let m = mass(b);
    assert!(
        (m.volume - volume).abs() <= 1e-12 * volume.abs() + 4.0 * m.error,
        "volume {} expected {volume}, off by {:e}",
        m.volume,
        m.volume - volume
    );
    assert_eq!(
        (b.face_count(), b.edge_count(), b.vertex_count()),
        counts,
        "faces, edges, vertices"
    );
}

#[track_caller]
fn sound(b: &Body) {
    if let Err(e) = check(b, 1e-9) {
        panic!("invalid result: {e}");
    }
    if let Err(e) = audit_body(b) {
        panic!("audit: {e}");
    }
}

fn all_edges(b: &Body) -> Vec<EdgeId> {
    b.edges().map(|e| e.0).collect()
}

/// Edges with their middle at a place where `f` holds.
fn edges_where(b: &Body, f: impl Fn(Point) -> bool) -> Vec<EdgeId> {
    b.edges().filter(|(_, e)| f(e.geom.mid())).map(|e| e.0).collect()
}

fn round(b: &Body, edges: &[EdgeId], r: f64) -> Result<Body, BlendError> {
    fillet(b, &edges.iter().map(|&e| (e, r)).collect::<Vec<_>>())
}

fn cut(b: &Body, edges: &[EdgeId], c: Chamfer) -> Result<Body, BlendError> {
    chamfer(b, &edges.iter().map(|&e| (e, c)).collect::<Vec<_>>())
}

fn test_block() -> Body {
    block(&Frame::WORLD, vec3(40.0, 30.0, 20.0))
}

fn bracket() -> Body {
    // An L profile in x and z, extruded along y.
    let f = Frame { o: vec3(0.0, 30.0, 0.0), x: Vec3::X, y: Vec3::Z, z: -Vec3::Y };
    let p = [(0.0, 0.0), (40.0, 0.0), (40.0, 8.0), (8.0, 8.0), (8.0, 40.0), (0.0, 40.0)];
    prism(&f, &p.map(|(x, y)| vec2(x, y)), 30.0)
}

fn bracket_fillet1() -> Body {
    let b = bracket();
    let at =
        |x: f64, z: f64| edges_where(&b, |p| (p.x - x).abs() < 1e-9 && (p.z - z).abs() < 1e-9)[0];
    fillet(&b, &[(at(8.0, 8.0), 6.0), (at(0.0, 0.0), 14.0)]).unwrap()
}

#[test]
fn one_edge_of_a_block() {
    let b = test_block();
    let e = edges_where(&b, |p| p.y == 0.0 && p.z == 0.0)[0];
    let r = 3.0;
    expect(&round(&b, &[e], r).unwrap(), 24000.0 - 40.0 * r * r * (1.0 - PI / 4.0), (7, 15, 10));
    expect(&cut(&b, &[e], Chamfer::Equal(r)).unwrap(), 24000.0 - 40.0 * 4.5, (7, 15, 10));
}

#[test]
fn all_edges_of_a_block() {
    let b = test_block();
    let (x, y, z) = (34.0, 24.0, 14.0);
    let sum: f64 = x + y + z;
    let round_block = x * y * z + 6.0 * (x * y + y * z + z * x) + 9.0 * PI * sum + 36.0 * PI;
    expect(&round(&b, &all_edges(&b), 3.0).unwrap(), round_block, (26, 48, 24));
    expect(&cut(&b, &all_edges(&b), Chamfer::Equal(3.0)).unwrap(), 22542.0, (18, 48, 32));
}

#[test]
fn the_bracket() {
    let one = bracket_fillet1();
    let k = 1.0 - PI / 4.0;
    expect(&one, 30.0 * (576.0 + 36.0 * k - 196.0 * k), (10, 24, 16));
    let rim = edges_where(&one, |p| p.y.abs() < 1e-9);
    assert_eq!(rim.len(), 8);
    let two = round(&one, &rim, 2.0).unwrap();
    sound(&two);
    assert_eq!((two.face_count(), two.edge_count(), two.vertex_count()), (18, 40, 24));
    // The same edges come from one of them by following the outline.
    let mut chain = smooth_chain(&one, &rim[..1]);
    chain.sort();
    assert!(chain.len() < rim.len() && chain.iter().all(|e| rim.contains(e)));
}

#[test]
fn faces_of_an_edge() {
    let b = test_block();
    let e = all_edges(&b)[0];
    let [f, g] = edge_faces(&b, e).unwrap();
    assert!(b.face(f).fins().any(|x| x.edge == e && x.fwd));
    assert!(b.face(g).fins().any(|x| x.edge == e && !x.fwd));
}

// ---------------------------------------------------------------------------
// Every pair of faces with an analytic blend, in all cases of the signs.

mod table;

// ---------------------------------------------------------------------------
// What holds for every blend: balls that still fit, order, volumes and sizes.

mod theory;

// ---------------------------------------------------------------------------
// Blends that use up a face completely.

mod used_up;

// ---------------------------------------------------------------------------
// Corners of every angle, against one formula.

mod prisms;

// ---------------------------------------------------------------------------
// Steps that are lower than the blend beside them.

mod steps;

// ---------------------------------------------------------------------------
// Errors, handles and order.

mod growth;
mod interface;

// ---------------------------------------------------------------------------
// A ball between surfaces of any kind

mod rolling;
