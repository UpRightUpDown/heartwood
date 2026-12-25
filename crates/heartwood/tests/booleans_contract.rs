//! What a boolean owes its caller beyond the right solid: tags and numbers of faces,
//! lists of tools, refusals, rays through special places, and cuts by a plane.
//!
//! Each test notices a fault that somebody put into the code on purpose and that no
//! other test saw. `docs/research/break-booleans.md` lists them.

use heartwood::boolean::{
    BooleanError, Op, boolean, intersect, point_in_body, subtract, subtract_all, union, union_all,
};
use heartwood::mass::volume;
use heartwood::math::{Frame, Point, Transform, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use heartwood::relate::{section, split};
use heartwood::topo::{Body, Face, FaceId, check};
use heartwood::{REACH, TOL};
use std::f64::consts::PI;

fn boxed(x: f64, y: f64, z: f64, a: f64, b: f64, c: f64) -> Body {
    block_between(vec3(x, y, z), vec3(x + a, y + b, z + c))
}
fn rod(x: f64, y: f64, z: f64, r: f64, h: f64) -> Body {
    cylinder(&Frame::WORLD.at(vec3(x, y, z)), r, h)
}
#[track_caller]
fn is(b: &Body, want: f64) {
    check(b, TOL).unwrap();
    assert!((volume(b) - want).abs() < 1e-9 * (1.0 + want), "{} and not {want}", volume(b));
}
fn turned() -> Transform {
    Transform::rotate(vec3(1.0, 2.0, 0.5), vec3(0.3, -0.5, 0.8).unit(), 0.777)
}

/// The same solid with a tag on every face, counted from `first`.
fn tagged(b: &Body, first: u64) -> Body {
    let mut b = b.clone();
    let faces: Vec<(FaceId, Face)> = b.faces().map(|(id, f)| (id, f.clone())).collect();
    for (k, (id, f)) in faces.into_iter().enumerate() {
        b.remove_face(id);
        b.add_face(f.with_tag(first + k as u64));
    }
    b
}

/// The tag of a face goes to every face that comes from it.
#[test]
fn every_face_keeps_its_tag() {
    let a = tagged(&boxed(0.0, 0.0, 0.0, 4.0, 4.0, 4.0), 10);
    // Reaches out of the block, so some of its faces are cut and others are copied.
    let b = tagged(&boxed(1.0, 1.0, 2.0, 2.0, 2.0, 5.0), 20);
    for op in [Op::Union, Op::Subtract, Op::Intersect] {
        for (p, q) in [(&a, &b), (&b, &a)] {
            let c = boolean(p, q, op).unwrap();
            for (id, f) in c.faces() {
                let at = c.chart(id).interior_point().unwrap();
                let from = p.faces().chain(q.faces());
                let on = |(_, g): &(FaceId, &Face)| {
                    g.surface.dist(at).abs() < TOL
                        && g.surface.coincides(&f.surface, &c.bbox(), TOL).is_some()
                };
                let want: Vec<u64> = from.filter(on).map(|(_, g)| g.tag).collect();
                assert_eq!(want, [f.tag], "{op:?}: the face at {at:?}");
            }
        }
    }
}

/// Where a cut divides a face, the part with the most holes keeps its number.
#[test]
fn the_part_with_the_holes_keeps_the_number() {
    for mirror in [false, true] {
        // Three holes on one side of the slot and one on the other.
        let x = |x: f64| if mirror { 10.0 - x } else { x };
        let mut plate = boxed(0.0, 0.0, 0.0, 10.0, 4.0, 1.0);
        for (u, v) in [(1.5, 1.0), (1.5, 3.0), (4.0, 2.0), (8.5, 2.0)] {
            plate = subtract(&plate, &rod(x(u), v, -1.0, 0.5, 3.0)).unwrap();
        }
        let top = |b: &Body, at: Point| {
            let on =
                |id: &FaceId| b.face(*id).surface.dist(at).abs() < TOL && b.chart(*id).contains(at);
            b.faces().map(|f| f.0).find(on).unwrap()
        };
        let many = vec3(x(3.0), 1.0, 1.0);
        let old = top(&plate, many);
        let slot = boxed(x(6.5) - 0.5, -1.0, -1.0, 1.0, 6.0, 3.0);
        let cut = subtract(&plate, &slot).unwrap();
        is(&cut, 36.0 - PI);
        assert_eq!(top(&cut, many), old);
        assert_ne!(top(&cut, vec3(x(9.5), 0.5, 1.0)), old);
    }
}

/// What is cut out and put back leaves no trace: edges that were rings are rings again,
/// and edges that nothing divides any more have the numbers they had.
#[test]
fn a_part_made_whole_again_has_its_old_edges() {
    let edges = |b: &Body| {
        let mut list: Vec<_> = b.edges().map(|(id, e)| (id, e.is_ring())).collect();
        list.sort();
        list
    };
    let slab = boxed(-3.0, -0.3, 1.0, 6.0, 0.7, 1.0);
    let end = boxed(-3.0, 0.4, -1.0, 6.0, 3.0, 6.0);
    let ring = Frame::from_zx(vec3(0.0, 0.0, 1.5), Vec3::X, Vec3::Y);
    for (what, b) in [
        ("a rod", rod(0.0, 0.0, 0.0, 2.0, 3.0)),
        ("a frustum", cone(&Frame::WORLD, 2.0, 1.0, 3.0)),
        (
            "a pipe",
            subtract(&rod(0.0, 0.0, 0.0, 2.0, 3.0), &rod(0.0, 0.0, -1.0, 1.0, 5.0)).unwrap(),
        ),
        ("a block", boxed(-2.0, -2.0, 0.0, 4.0, 4.0, 3.0)),
        (
            "a half ring",
            subtract(&torus(&ring, 2.0, 0.5), &boxed(-1.0, -4.0, -4.0, 2.0, 4.0, 9.0)).unwrap(),
        ),
    ] {
        for tool in [&slab, &end] {
            for t in [Transform::IDENTITY, turned()] {
                let (b, tool) = (b.transformed(&t), tool.transformed(&t));
                let rest = subtract(&b, &tool).unwrap();
                let piece = intersect(&b, &tool).unwrap();
                let whole = union(&rest, &piece).unwrap();
                is(&whole, volume(&b));
                let counts = |b: &Body| (b.face_count(), b.edge_count(), b.vertex_count());
                assert_eq!(counts(&whole), counts(&b), "{what}");
                let rings = |b: &Body| b.edges().filter(|e| e.1.is_ring()).count();
                assert_eq!(rings(&whole), rings(&b), "{what}");
                // The result is built on the solid with more faces, and that one keeps the
                // numbers of its edges when the other lies inside it.
                if b.face_count() >= piece.face_count() {
                    assert_eq!(edges(&union(&b, &piece).unwrap()), edges(&b), "{what}");
                }
            }
        }
    }
}

/// Many holes in a plate that falls into many strips: every hole stays in its strip.
#[test]
fn a_plate_with_many_holes_cut_into_strips() {
    let holes: Vec<Body> = (0..40)
        .map(|i| rod(1.0 + 2.0 * (i % 10) as f64, 1.0 + (i / 10) as f64, -1.0, 0.25, 3.0))
        .collect();
    let plate = subtract_all(&boxed(0.0, 0.0, 0.0, 20.0, 5.0, 1.0), &holes).unwrap();
    let mut comb = Body::new();
    (0..9).for_each(|i| comb.append(&boxed(1.9 + 2.0 * i as f64, -1.0, -1.0, 0.2, 7.0, 3.0)));
    for t in [Transform::IDENTITY, turned()] {
        let strips = subtract(&plate.transformed(&t), &comb.transformed(&t)).unwrap();
        is(&strips, 100.0 - 9.0 - 40.0 * PI / 16.0);
        assert_eq!(strips.shells().len(), 10);
        assert_eq!(strips.faces().filter(|f| f.1.loops.len() == 5).count(), 20);
    }
}

/// A face that has grown is found where it did not reach before.
#[test]
fn a_face_that_grew_is_cut_where_it_is_new() {
    // Many faces, so that the body has a tree of them.
    let mut plate = boxed(0.0, 0.0, 0.0, 40.0, 4.0, 1.0);
    let holes: Vec<Body> = (0..36).map(|i| rod(1.0 + i as f64, 2.0, -1.0, 0.25, 3.0)).collect();
    plate = subtract_all(&plate, &holes).unwrap();
    let long = union(&plate, &boxed(40.0, 0.0, 0.0, 40.0, 4.0, 1.0)).unwrap();
    is(&long, 320.0 - 36.0 * PI / 16.0);
    let cut = subtract(&long, &rod(70.0, 2.0, 0.5, 1.0, 3.0)).unwrap();
    is(&cut, 320.0 - 36.0 * PI / 16.0 - 0.5 * PI);
}

/// Tools that overlap, touch, or are clear of each other, in one call.
#[test]
fn a_list_of_tools_takes_out_what_the_tools_hold() {
    let block = boxed(0.0, 0.0, 0.0, 10.0, 10.0, 10.0);
    let tools = [
        boxed(1.0, 1.0, 1.0, 2.0, 2.0, 2.0),
        // Overlaps the first, and the next only touches it.
        boxed(2.0, 2.0, 2.0, 2.0, 2.0, 2.0),
        boxed(4.0, 2.0, 2.0, 1.0, 2.0, 2.0),
        // Clear of all others.
        boxed(7.0, 7.0, 7.0, 1.0, 1.0, 1.0),
        boxed(7.0, 1.0, 7.0, 1.0, 1.0, 5.0),
    ];
    for t in [Transform::IDENTITY, turned()] {
        let tools = tools.clone().map(|b| b.transformed(&t));
        let cut = subtract_all(&block.transformed(&t), &tools).unwrap();
        is(&cut, 1000.0 - (8.0 + 8.0 - 1.0 + 4.0 + 1.0 + 3.0));
        assert_eq!(cut.shells().len(), 3);
        let all = union_all(&tools).unwrap();
        is(&all, 8.0 + 8.0 - 1.0 + 4.0 + 1.0 + 5.0);
        assert_eq!(all.shells().len(), 3);
    }
}

/// Two tools that overlap by next to nothing still do.
#[test]
fn tools_that_overlap_by_a_hair() {
    let block = boxed(0.0, 0.0, 0.0, 10.0, 10.0, 10.0);
    for over in [5e-4, 1e-5, 1e-6] {
        let tools =
            [boxed(1.0, 1.0, 5.0, 2.0, 2.0, 9.0), boxed(3.0 - over, 2.0, 5.0, 2.0, 2.0, 9.0)];
        let cut = subtract_all(&block, &tools).unwrap();
        is(&cut, 1000.0 - 40.0 + 5.0 * over);
        assert_eq!(cut.shells().len(), 1);
    }
}

/// Nothing is worked out beyond the reach of the kernel, whichever solid is there.
#[test]
fn solids_out_of_reach_are_refused() {
    let near = boxed(0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
    let far = boxed(REACH, 0.0, 0.0, 1.0, 1.0, 1.0);
    let last = boxed(REACH - 1.0, 0.0, 0.0, 1.0, 1.0, 1.0);
    for op in [Op::Union, Op::Subtract, Op::Intersect] {
        assert_eq!(boolean(&near, &far, op).unwrap_err(), BooleanError::TooFar);
        assert_eq!(boolean(&far, &near, op).unwrap_err(), BooleanError::TooFar);
        boolean(&near, &last, op).unwrap();
    }
    assert_eq!(union_all(std::slice::from_ref(&far)).unwrap_err(), BooleanError::TooFar);
    assert_eq!(union_all(&[near, far]).unwrap_err(), BooleanError::TooFar);
}

/// Rays that leave a point run along slightly tilted axes. These points look along
/// each of them at an edge, at a corner, at the tip of a cone, and along a wall.
#[test]
fn points_in_line_with_edges_are_told_apart() {
    // The directions that `point_in_body` takes.
    let ways = [
        vec3(1.0, 0.0371, 0.0213),
        vec3(-1.0, 0.0297, -0.0411),
        vec3(0.0193, 1.0, 0.0353),
        vec3(-0.0317, -1.0, 0.0271),
        vec3(0.0239, 0.0419, 1.0),
        vec3(0.0383, -0.0229, -1.0),
        vec3(0.5773, 0.6191, 0.5311),
        vec3(-0.6421, 0.5237, -0.5619),
        vec3(0.5437, -0.5981, 0.5903),
        vec3(-0.5153, -0.6317, 0.5789),
    ];
    let cube = boxed(0.0, 0.0, 0.0, 4.0, 4.0, 4.0);
    let spike = cone(&Frame::WORLD, 2.0, 0.0, 4.0);
    let drum = rod(0.0, 0.0, 0.0, 2.0, 4.0);
    let ball = sphere(&Frame::WORLD, 2.0);
    let inside = |k: usize, p: Point| match k {
        0 => (0..3).map(|i| p[i].min(4.0 - p[i])).fold(f64::INFINITY, f64::min),
        1 => p.z.min(2.0 - 0.5 * p.z - p.x.hypot(p.y)),
        2 => p.z.min(4.0 - p.z).min(2.0 - p.x.hypot(p.y)),
        _ => 2.0 - p.norm(),
    };
    let round =
        |r: f64, z: f64| (0..7).map(move |i| vec3(r * (i as f64).cos(), r * (i as f64).sin(), z));
    let mut seen = [0; 2];
    for (k, body) in [&cube, &spike, &drum, &ball].into_iter().enumerate() {
        let mut marks: Vec<Point> = match k {
            0 => vec![
                vec3(4.0, 4.0, 4.0),
                vec3(0.0, 0.0, 4.0),
                vec3(4.0, 0.0, 1.7),
                vec3(1.3, 4.0, 0.0),
            ],
            1 => round(2.0, 0.0).chain([vec3(0.0, 0.0, 4.0)]).collect(),
            2 => round(2.0, 0.0).chain(round(2.0, 4.0)).collect(),
            _ => Vec::new(),
        };
        // Where a way only grazes the ball or the drum.
        if k >= 2 {
            let z = if k == 2 { 2.0 } else { 0.0 };
            marks.extend(ways.map(|d| vec3(-d.y, d.x, 0.0).unit() * 2.0 + Vec3::Z * z));
        }
        for q in marks {
            for d in ways {
                // The way out that is shortest is tried first, so some are close.
                for s in [0.01, 0.1, 0.4, 1.1, 1.9, 2.7, 5.0] {
                    let p = q - d.unit() * s;
                    let deep = inside(k, p);
                    if deep.abs() < 1e-3 {
                        continue;
                    }
                    let got = point_in_body(body, p, TOL);
                    assert_eq!(got, Some(deep > 0.0), "solid {k}: {p:?}, {deep} deep");
                    seen[(deep > 0.0) as usize] += 1;
                }
            }
        }
    }
    assert!(seen[0] > 200 && seen[1] > 200, "{seen:?}");
}

/// The area of a section and the volumes on both sides of the plane, as it stands and
/// turned, with the names of the faces that the plane cuts.
#[track_caller]
fn cut(b: &Body, o: Vec3, n: Vec3, area: f64, below: f64, outlines: usize) {
    for t in [Transform::IDENTITY, turned()] {
        let b = b.transformed(&t);
        let (o, n) = (t.point(o), t.dir(n));
        let s = section(&b, o, n).unwrap();
        assert!((s.area() - area).abs() < 1e-8, "{} and not {area}", s.area());
        assert_eq!(s.outlines.len(), outlines);
        for c in s.outlines.iter().flat_map(|l| &l.curves) {
            // The face goes down from the curve.
            let m = c.geom.mid();
            let face = b.face(c.face);
            assert!(face.surface.dist(m).abs() < 2.0 * TOL);
            assert!(face.normal(m).cross(n).norm() > 1e-6, "the face lies in the plane");
            let mut into = face.normal(m).cross(n.unit());
            into = into.cross(face.normal(m)).unit();
            let near =
                face.surface.closest(m + into * 1e-3 * if into.dot(n) > 0.0 { -1.0 } else { 1.0 });
            assert!(b.chart(c.face).contains(near), "the face is not below the plane at {m:?}");
        }
        let p = split(&b, o, n).unwrap();
        check(&p.below, TOL).unwrap();
        check(&p.above, TOL).unwrap();
        let all = volume(&b);
        assert!((volume(&p.below) - below).abs() < 1e-8, "{} below", volume(&p.below));
        assert!((volume(&p.above) - (all - below)).abs() < 1e-8, "{} above", volume(&p.above));
    }
}

/// A section names the wall below each curve, also where the plane runs through an
/// edge between two walls, and takes the top of a step that ends in the plane.
#[test]
fn sections_through_edges_and_steps() {
    let step =
        union(&boxed(0.0, 0.0, 0.0, 4.0, 2.0, 1.0), &boxed(0.0, 0.0, 0.0, 1.0, 2.0, 3.0)).unwrap();
    cut(&step, vec3(0.0, 0.0, 1.0), Vec3::Z, 8.0, 8.0, 1);
    cut(&step, vec3(0.0, 0.0, 1.0), -Vec3::Z, 2.0, 4.0, 1);
    // A roof on a house: the plane runs through the edges below the roof.
    let roof = prism(&Frame::WORLD, &[vec2(0.0, 0.0), vec2(4.0, 0.0), vec2(2.0, 2.0)], 3.0);
    let house = union(&roof, &boxed(0.0, -2.0, 0.0, 4.0, 2.0, 3.0)).unwrap();
    cut(&house, Vec3::ZERO, Vec3::Y, 12.0, 24.0, 1);
    cut(&house, Vec3::ZERO, -Vec3::Y, 12.0, 12.0, 1);
    // Eaves: right above the plane the solid is wider than right below it.
    let hat = union(&roof, &boxed(1.0, -2.0, 0.0, 2.0, 2.0, 3.0)).unwrap();
    cut(&hat, Vec3::ZERO, Vec3::Y, 6.0, 12.0, 1);
    cut(&hat, Vec3::ZERO, -Vec3::Y, 12.0, 12.0, 1);
    // A pit whose floor lies in the plane, with and without a hole in the floor.
    let pit =
        subtract(&boxed(0.0, 0.0, 0.0, 4.0, 4.0, 4.0), &rod(2.0, 2.0, 2.0, 1.0, 5.0)).unwrap();
    cut(&pit, vec3(0.0, 0.0, 2.0), Vec3::Z, 16.0, 32.0, 1);
    cut(&pit, vec3(0.0, 0.0, 2.0), -Vec3::Z, 16.0 - PI, 32.0 - 2.0 * PI, 2);
    let deep = subtract(&pit, &rod(2.0, 2.0, -1.0, 0.5, 5.0)).unwrap();
    cut(&deep, vec3(0.0, 0.0, 2.0), Vec3::Z, 16.0 - 0.25 * PI, 32.0 - 0.5 * PI, 2);
    cut(&deep, vec3(0.0, 0.0, 2.0), -Vec3::Z, 16.0 - PI, 32.0 - 2.0 * PI, 2);
}

/// A solid that is far to one side of the plane, or a thin one along it.
#[test]
fn planes_near_the_border_of_a_solid() {
    let post = boxed(0.0, 0.0, 0.0, 1.0, 1.0, 100.0);
    cut(&post, vec3(0.0, 0.0, 99.0), Vec3::Z, 1.0, 99.0, 1);
    cut(&post, vec3(0.0, 0.0, 1.0), Vec3::Z, 1.0, 1.0, 1);
    cut(&post, vec3(0.0, 0.0, 99.0), -Vec3::Z, 1.0, 1.0, 1);
    cut(&post, vec3(0.5, 0.0, 0.0), Vec3::X, 100.0, 50.0, 1);
    cut(&post, vec3(0.0, 0.0, 50.0), vec3(1.0, 0.0, 1.0), 2f64.sqrt(), 49.5, 1);
}

/// The plane goes through the middle of the top at an angle so small that the two stay
/// within a few tolerances of each other. The faces around the line where they cross do
/// not say then what is inside, and the whole parts have to.
#[test]
fn a_plane_that_leans_against_a_face() {
    for lean in [3e-6, 1e-6, 5e-7] {
        for size in [1.0, 2.0] {
            let b = boxed(0.0, 0.0, 0.0, size, size, size);
            let n = vec3(-lean, 0.0, 1.0);
            let o = vec3(0.5 * size, 0.0, size);
            // The wedge above the plane is thinner than a hair, and still there.
            let thin = 0.125 * lean * size.powi(3);
            for (n, below) in [(n, size.powi(3) - thin), (-n, thin)] {
                for t in [Transform::IDENTITY, turned()] {
                    let (b, o, n) = (b.transformed(&t), t.point(o), t.dir(n));
                    let s = section(&b, o, n).unwrap();
                    assert!((s.area() - 0.5 * size * size).abs() < 1e-3, "{lean:e}: {}", s.area());
                    assert_eq!(s.outlines.len(), 1);
                    // On the turned block the plane is only known to within rounding.
                    let p = split(&b, o, n).unwrap();
                    assert!(
                        (volume(&p.below) - below).abs() < 1e-9,
                        "{lean:e}: {}",
                        volume(&p.below)
                    );
                }
            }
        }
    }
}

/// Pieces of one solid that only touch along a line in the plane.
#[test]
fn a_plane_through_a_line_where_a_solid_touches_itself() {
    let two =
        union(&boxed(0.0, 0.0, 0.0, 2.0, 3.0, 2.0), &boxed(2.0, 0.0, 2.0, 2.0, 3.0, 2.0)).unwrap();
    cut(&two, vec3(0.0, 0.0, 2.0), Vec3::Z, 6.0, 12.0, 1);
    cut(&two, vec3(0.0, 0.0, 2.0), -Vec3::Z, 6.0, 12.0, 1);
    cut(&two, vec3(2.0, 0.0, 0.0), Vec3::X, 6.0, 12.0, 1);
    // Between the two, and along the diagonals of both.
    cut(&two, vec3(2.0, 0.0, 2.0), vec3(1.0, 0.0, 1.0), 0.0, 12.0, 0);
    cut(&two, vec3(2.0, 0.0, 2.0), vec3(1.0, 0.0, -1.0), 12.0 * 2f64.sqrt(), 12.0, 1);
}

/// The first part goes and what is left is empty, or the two have nothing in common.
#[test]
fn empty_solids_take_part() {
    let (a, none) = (boxed(0.0, 0.0, 0.0, 1.0, 2.0, 3.0), Body::new());
    for (x, y, want) in [(&a, &none, [6.0, 6.0]), (&none, &a, [6.0, 0.0])] {
        is(&union(x, y).unwrap(), want[0]);
        assert!(intersect(x, y).unwrap().is_empty());
        assert!((volume(&subtract(x, y).unwrap()) - want[1]).abs() < 1e-12);
    }
}

/// The plane goes through the axis of a rod whose lower part a ball has taken away.
/// `relate::split` refuses to give the parts on both sides.
#[test]
#[ignore = "the result does not close along an edge"]
fn a_cut_through_the_axis_of_a_hollowed_rod() {
    let ball = sphere(&Frame::WORLD.at(vec3(1.0, 2.0, 3.0)), 2.0);
    for t in [Transform::IDENTITY, turned()] {
        let b = subtract(&rod(0.0, 2.0, 3.0, 1.0, 4.0), &ball).unwrap().transformed(&t);
        let p = split(&b, t.point(Vec3::ZERO), t.dir(Vec3::X)).unwrap_or_else(|e| panic!("{e}"));
        let all = volume(&p.below) + volume(&p.above);
        assert!((all - volume(&b)).abs() < 1e-7, "{all} and not {}", volume(&b));
    }
}
