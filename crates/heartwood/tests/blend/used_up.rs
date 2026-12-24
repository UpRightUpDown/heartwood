use super::*;

const K: f64 = 1.0 - PI / 4.0;

/// Runs a case where it stands, and again moved and turned.
#[track_caller]
fn all_around(
    b: &Body,
    edges: &[EdgeId],
    run: impl Fn(&Body, &[EdgeId]) -> Result<Body, BlendError>,
    volume: f64,
    counts: (usize, usize, usize),
) {
    expect(&run(b, edges).unwrap(), volume, counts);
    let turn = Transform::rotate(vec3(3.0, -7.0, 2.0), vec3(1.0, 0.4, -0.7).unit(), 1.1);
    let there = b.transformed(&turn);
    // The handles of a moved body are packed, so look the edges up again.
    let mids: Vec<Point> = edges.iter().map(|&e| turn.point(b.edge(e).geom.mid())).collect();
    let edges = edges_where(&there, |p| mids.iter().any(|m| m.dist(p) < 1e-9));
    assert_eq!(edges.len(), mids.len());
    expect(&run(&there, &edges).unwrap(), volume, counts);
}

fn top(b: &Body) -> Vec<EdgeId> {
    let z = b.bbox().max.z;
    edges_where(b, |p| (p.z - z).abs() < 1e-9)
}

#[test]
fn full_round_on_a_rib() {
    let b = block(&Frame::WORLD, vec3(10.0, 6.0, 20.0));
    let long = edges_where(&b, |p| p.z == 20.0 && (p.y == 0.0 || p.y == 6.0));
    all_around(&b, &long, |b, e| round(b, e, 3.0), 1200.0 - 180.0 * K, (7, 15, 10));
    let c = Chamfer::Equal(3.0);
    all_around(&b, &long, |b, e| cut(b, e, c), 1200.0 - 90.0, (7, 15, 10));
}

#[test]
fn round_as_high_as_the_plate() {
    let b = block(&Frame::WORLD, vec3(10.0, 6.0, 3.0));
    let one = edges_where(&b, |p| p.z == 3.0 && p.y == 0.0);
    all_around(&b, &one, |b, e| round(b, e, 3.0), 180.0 - 90.0 * K, (6, 12, 8));
    // Two of them, on both sides and around a corner.
    let two = edges_where(&b, |p| p.z == 3.0 && (p.y == 0.0 || p.x == 0.0));
    let corner = 27.0 * (5.0 / 3.0 - PI / 2.0);
    let v = 180.0 - 9.0 * K * 16.0 + corner;
    all_around(&b, &two, |b, e| round(b, e, 3.0), v, (6, 12, 8));
}

#[test]
fn inner_round_as_long_as_the_legs() {
    let b = bracket();
    let e = edges_where(&b, |p| p.x == 8.0 && p.z == 8.0);
    let v = 30.0 * (576.0 + 1024.0 * K);
    all_around(&b, &e, |b, e| round(b, e, 32.0), v, (7, 15, 10));
    assert!(matches!(round(&b, &e, 32.1), Err(BlendError::TooLarge { .. })));
}

#[test]
fn a_cube_becomes_a_ball() {
    let b = block(&Frame::WORLD, vec3(6.0, 6.0, 6.0));
    all_around(&b, &all_edges(&b), |b, e| round(b, e, 3.0), 36.0 * PI, (8, 12, 6));
    assert!(matches!(round(&b, &all_edges(&b), 3.01), Err(BlendError::TooLarge { .. })));
}

#[test]
fn a_slab_with_a_round_rim() {
    let b = block(&Frame::WORLD, vec3(20.0, 10.0, 4.0));
    let v = 4.0 * 96.0 + 4.0 * PI * 22.0 + 32.0 / 3.0 * PI;
    all_around(&b, &all_edges(&b), |b, e| round(b, e, 2.0), v, (18, 32, 16));
}

#[test]
fn discs_and_washers() {
    let b = cylinder(&Frame::WORLD, 5.0, 4.0);
    let pill = 36.0 * PI + 4.0 * PI * PI * (3.0 + 8.0 / (3.0 * PI));
    expect(&round(&b, &all_edges(&b), 2.0).unwrap(), pill, (4, 3, 0));
    let b = cylinder(&Frame::WORLD, 2.0, 4.0);
    expect(&round(&b, &all_edges(&b), 2.0).unwrap(), 32.0 / 3.0 * PI, (2, 1, 0));
    let ring = subtract(
        &cylinder(&Frame::WORLD, 6.0, 10.0),
        &cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -1.0)), 2.0, 12.0),
    )
    .unwrap();
    let v = 320.0 * PI - 64.0 * PI * K;
    expect(&round(&ring, &top(&ring), 2.0).unwrap(), v, (5, 5, 0));
    let v = 320.0 * PI - 32.0 * PI;
    expect(&cut(&ring, &top(&ring), Chamfer::Equal(2.0)).unwrap(), v, (5, 5, 0));
    // The rim of the bore reaches the outer wall.
    let one = edges_where(&ring, |p| p.z > 9.9 && p.x * p.x + p.y * p.y < 4.1);
    let v = 320.0 * PI - 2.0 * PI * (2.0 * 16.0 * K + 64.0 * (5.0 / 6.0 - PI / 4.0));
    expect(&round(&ring, &one, 4.0).unwrap(), v, (4, 4, 0));
}

#[test]
fn an_edge_with_a_slot_in_it() {
    // Both pieces of the edge get a strip on the same cylinder.
    let b = block(&Frame::WORLD, vec3(20.0, 10.0, 10.0));
    let slot = block(&Frame::WORLD.at(vec3(8.0, -1.0, 6.0)), vec3(4.0, 12.0, 5.0));
    let b = subtract(&b, &slot).unwrap();
    let e = edges_where(&b, |p| p.y == 0.0 && p.z == 10.0);
    assert_eq!(e.len(), 2);
    all_around(&b, &e, |b, e| round(b, e, 3.0), 1840.0 - 144.0 * K, (12, 30, 20));
    // One after the other.
    let one = round(&b, &e[..1], 3.0).unwrap();
    expect(&round(&one, &e[1..], 3.0).unwrap(), 1840.0 - 144.0 * K, (12, 30, 20));
}

#[test]
fn roofs() {
    let c = Chamfer::Equal(3.0);
    let b = block(&Frame::WORLD, vec3(10.0, 6.0, 20.0));
    all_around(&b, &top(&b), |b, e| cut(b, e, c), 1092.0, (9, 17, 10));
    let v = 1200.0 - 32.0 * 9.0 * K + 4.0 * 27.0 * (5.0 / 3.0 - PI / 2.0);
    all_around(&b, &top(&b), |b, e| round(b, e, 3.0), v, (9, 17, 10));
    let b = block(&Frame::WORLD, vec3(6.0, 6.0, 20.0));
    all_around(&b, &top(&b), |b, e| cut(b, e, c), 36.0 * 18.0, (9, 16, 9));
    let v = 720.0 - 24.0 * 9.0 * K + 4.0 * 27.0 * (5.0 / 3.0 - PI / 2.0);
    all_around(&b, &top(&b), |b, e| round(b, e, 3.0), v, (9, 16, 9));
}

/// The chamfer around the floor of a round pocket is a cone. The chamfer of the
/// straight edge in front of it touches that cone along a line, and nothing is
/// left of the cone but the line.
#[test]
fn a_cone_that_shrinks_to_a_line() {
    let b = block(&Frame::WORLD, vec3(24.0, 10.0, 17.0));
    let pocket = cylinder(&Frame::WORLD.at(vec3(14.0, 1.0, 12.0)), 3.0, 6.0);
    let b = subtract(&b, &pocket).unwrap();
    let floor = edges_where(&b, |p| p.z == 12.0);
    let mut upright = edges_where(&b, |p| p.z > 12.0 && p.z < 17.0 && p.y == 0.0 && p.x > 9.0);
    upright.retain(|&e| b.edge(e).geom.mid().x < 20.0);
    let list: Vec<EdgeId> = floor.into_iter().chain(upright).collect();
    assert_eq!(list.len(), 4);
    match cut(&b, &list, Chamfer::Angle(2.0, 0.6)) {
        Ok(c) => sound(&c),
        Err(e) => assert!(matches!(e, BlendError::TooLarge { .. }), "{e}"),
    }
    sound(&cut(&b, &list, Chamfer::Angle(1.0, 0.6)).unwrap());
}
