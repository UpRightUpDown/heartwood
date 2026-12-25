//! Booleans on bodies whose edges are a little off their faces.

#[path = "common/loose.rs"]
mod loose;

use heartwood::audit::Rng;
use heartwood::boolean::{Op, boolean, subtract, union};
use heartwood::mass::mass;
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::topo::{Body, check};
use loose::*;

const OPS: [Op; 3] = [Op::Subtract, Op::Union, Op::Intersect];

/// The random numbers of a case, and a tool for it.
fn case(i: u64) -> (Op, Body, Rng) {
    let mut rng = Rng::new(i);
    let tool = tool(i as usize / 3 % 4, &mut rng);
    (OPS[i as usize % 3], tool, rng)
}

#[test]
fn a_part_with_loose_edges_cuts_like_the_exact_one() {
    let exact = rounded_block();
    for off in [5e-8, 5e-7, 5e-6, 5e-5, 5e-4] {
        for i in 0..150 {
            let (op, tool, mut rng) = case(i);
            let part = honest(&shifted(&exact, off, &mut rng));
            let got = boolean(&part, &tool, op)
                .unwrap_or_else(|e| panic!("{op:?} {i} with a gap of {off:e}: {e}"));
            let d = excess(&exact, &part, &got, &tool, op, off);
            assert!(d < 1e-3, "{op:?} {i} with a gap of {off:e} is {d} mm³ off");
            check(&got, 1e-6f64.max(4.0 * off)).unwrap();
        }
    }
}

/// The kernel cannot do well with a body that is worse than it says, but it must
/// notice.
#[test]
fn edges_that_are_off_in_secret_give_no_wrong_solid() {
    let exact = rounded_block();
    let mut refused = 0;
    for off in [5e-7, 5e-6, 5e-5] {
        for i in 0..250 {
            let (op, tool, mut rng) = case(i);
            let part = shifted(&exact, off, &mut rng);
            match boolean(&part, &tool, op) {
                Ok(got) => {
                    // The volume can only be right when the gaps are known.
                    let d = excess(&exact, &honest(&part), &honest(&got), &tool, op, off);
                    assert!(d < 1e-3, "{op:?} {i} with a gap of {off:e} is {d} mm³ off");
                }
                Err(_) => refused += 1,
            }
        }
    }
    println!("{refused} refused");
}

#[test]
fn both_bodies_can_have_loose_edges() {
    let exact = rounded_block();
    for off in [5e-7, 5e-6, 5e-5] {
        for i in 0..100 {
            let (op, tool, mut rng) = case(i);
            let part = honest(&shifted(&exact, off, &mut rng));
            let loose = honest(&shifted(&tool, off, &mut rng));
            let got = boolean(&part, &loose, op)
                .unwrap_or_else(|e| panic!("{op:?} {i} with a gap of {off:e}: {e}"));
            let want = mass(&boolean(&exact, &tool, op).unwrap());
            let d = (mass(&got).volume - want.volume).abs();
            let room = 2.0 * off * (mass(&exact).area + mass(&tool).area);
            assert!(d < room, "{op:?} {i} with a gap of {off:e} is {d} mm³ off, more than {room}");
        }
    }
}

/// What comes out of a boolean goes into the next one.
#[test]
fn a_loose_part_can_be_cut_again_and_again() {
    let exact = rounded_block();
    for off in [5e-7, 5e-6, 5e-5] {
        for i in 0..6 {
            let mut rng = Rng::new(i);
            let mut part = honest(&shifted(&exact, off, &mut rng));
            let mut twin = exact.clone();
            for k in 0..12 {
                let kind = [0, 1, 2, 3][k % 4];
                let mut tool = tool(kind, &mut rng);
                if kind == 1 {
                    // Boxes would take too much.
                    tool = tool.transformed(&Transform::scale(mass(&tool).centroid, 0.4));
                }
                let op = if k % 3 == 2 { Op::Union } else { Op::Subtract };
                part = boolean(&part, &tool, op)
                    .unwrap_or_else(|e| panic!("{i}, cut {k} with a gap of {off:e}: {e}"));
                twin = boolean(&twin, &tool, op).unwrap();
                let (got, want) = (mass(&part), mass(&twin));
                let d = (got.volume - want.volume).abs();
                assert!(d < 2.0 * off * want.area + 1e-6, "{i}, cut {k} at {off:e}: {d} mm³ off");
                assert!(part.gap() < 20.0 * off, "{i}, cut {k}: {off:e} grew to {:e}", part.gap());
            }
        }
    }
}

/// A gap at one edge must not blur what is exact elsewhere.
#[test]
fn small_features_survive_beside_a_large_gap() {
    let plate = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 10.0));
    let off = 1e-2;
    // Only the face at the low end of x moves.
    let mut part = plate.clone();
    let side = plate
        .faces()
        .find(|(_, f)| {
            f.surface.dist(Vec3::ZERO).abs() < 1e-9
                && f.surface.dist(vec3(0.0, 30.0, 10.0)).abs() < 1e-9
        })
        .unwrap()
        .0;
    let f = part.remove_face(side).unwrap();
    let s = f.surface.transformed(&Transform::translate(vec3(off, 0.0, 0.0))).0;
    let loops: Vec<Vec<_>> = f.loops.iter().map(|l| l.iter().copied().collect()).collect();
    part.add_face(heartwood::topo::Face::new(s, f.sense, loops));
    let part = honest(&part);
    assert!((part.gap() - off).abs() < 2e-2 * off);

    // A hole with a radius of 2 microns and a step of 1 micron at the far end.
    let hole = cylinder(&Frame::from_z(vec3(35.0, 15.0, -1.0), Vec3::Z), 2e-3, 12.0);
    let step = block_between(vec3(39.999, -1.0, 9.0), vec3(41.0, 31.0, 11.0));
    let part = subtract(&subtract(&part, &hole).unwrap(), &step).unwrap();
    assert_eq!(part.face_count(), 9);
    // A cut that runs through the loose edges and through both of them.
    let slot = block_between(vec3(-1.0, 14.0, 5.0), vec3(41.0, 16.0, 11.0));
    let got = subtract(&part, &slot).unwrap();
    assert_eq!(got.face_count(), 9 + 3 + 3);
    let want = subtract(&subtract(&subtract(&plate, &hole).unwrap(), &step).unwrap(), &slot);
    let d = (mass(&got).volume - mass(&want.unwrap()).volume).abs();
    assert!(d < off * 300.0 + 1e-6, "{d} mm³ off");
}

/// Tools whose faces lie in the faces of the part, as far as the part knows.
#[test]
fn tools_can_be_flush_with_loose_faces() {
    let part = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 20.0));
    let tools = [
        block_between(vec3(10.0, 10.0, 20.0), vec3(20.0, 20.0, 25.0)),
        block_between(vec3(10.0, 0.0, 15.0), vec3(20.0, 20.0, 20.0)),
        block_between(vec3(0.0, 0.0, 10.0), vec3(40.0, 30.0, 20.0)),
        block_between(vec3(0.0, 0.0, 20.0), vec3(40.0, 30.0, 25.0)),
        cylinder(&Frame::from_z(vec3(20.0, 15.0, 20.0), Vec3::Z), 5.0, 10.0),
        cylinder(&Frame::from_z(vec3(20.0, 5.0, 0.0), Vec3::Z), 5.0, 20.0),
    ];
    for off in [5e-7, 5e-6, 5e-5] {
        for seed in 0..10 {
            let mut rng = Rng::new(seed);
            let loose = honest(&shifted(&part, off, &mut rng));
            for (i, tool) in tools.iter().enumerate() {
                for op in OPS {
                    let got = boolean(&loose, tool, op)
                        .unwrap_or_else(|e| panic!("{op:?} {i} {seed} with a gap of {off:e}: {e}"));
                    let want = boolean(&part, tool, op).unwrap();
                    let d = (mass(&got).volume - mass(&want).volume).abs();
                    let room = 4.0 * off * (mass(&part).area + mass(tool).area);
                    assert!(d < room, "{op:?} {i} {seed} at {off:e}: {d} mm³ off");
                }
            }
        }
    }
}

/// The same with random boxes between the sides of a rounded block, and rods and
/// balls that fit into its rounded edges and corners. A few of them end so close
/// to an edge that the kernel refuses.
#[test]
fn random_flush_tools_give_no_wrong_solid() {
    let exact = rounded_block();
    for off in [5e-8, 5e-7, 5e-6, 5e-5] {
        let mut refused = 0;
        for i in 0..400 {
            let mut rng = Rng::new(i);
            let op = OPS[i as usize / 3 % 3];
            let tool = flush_tool(i as usize % 3, &mut rng);
            let part = honest(&shifted(&exact, off, &mut rng));
            let Ok(got) = boolean(&part, &tool, op) else {
                refused += 1;
                continue;
            };
            // What lies between two flush faces goes either way.
            let layer = 2.0 * off * mass(&tool).area;
            let d = excess(&exact, &part, &got, &tool, op, off) - layer;
            assert!(d < 1e-3, "{op:?} {i} with a gap of {off:e} is {d} mm³ off");
            check(&got, 1e-6f64.max(4.0 * off)).unwrap();
        }
        assert!(refused <= 4, "{refused} refused with a gap of {off:e}");
    }
}

/// Whether a tool is flush with a loose face depends on the edges that it meets,
/// and not on how the part is turned.
#[test]
fn flush_tools_do_not_depend_on_a_turn() {
    let part = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 20.0));
    for seed in 0..12 {
        let mut rng = Rng::new(seed);
        let part = honest(&shifted(&part, 2e-5, &mut rng));
        for i in 0..6 {
            let mut r = |a: f64, b: f64| a + (b - a) * rng.unit();
            // Some reach over the rim, others stay inside.
            let (x, y) = (r(-5.0, 30.0), r(-5.0, 20.0));
            let tool =
                block_between(vec3(x, y, 20.0), vec3(x + r(2.0, 15.0), y + r(2.0, 15.0), 25.0));
            for op in OPS {
                let count = |t: &Transform| {
                    boolean(&part.transformed(t), &tool.transformed(t), op)
                        .map(|b| (b.face_count(), b.shells().len()))
                };
                let want = count(&Transform::IDENTITY);
                for k in 1..5 {
                    let axis = vec3(0.3, 0.1 * k as f64, 0.8).unit();
                    let t = Transform::rotate(vec3(1.0, 2.0, 3.0), axis, 0.7 * k as f64);
                    assert_eq!(count(&t), want, "{op:?} {seed} {i}, turn {k}");
                }
            }
        }
    }
}

#[test]
fn a_body_tells_its_largest_gap() {
    let exact = rounded_block();
    assert!(exact.gap() < 1e-9);
    let part = honest(&shifted(&exact, 5e-5, &mut Rng::new(1)));
    let gap = part.gap();
    assert!((2e-5..1e-4).contains(&gap), "{gap:e}");
    // It scales with the body, and a copy keeps it.
    let big = part.transformed(&Transform::scale(Vec3::ZERO, 10.0));
    assert!((big.gap() - 10.0 * gap).abs() < 1e-12);
    let mut two = exact.transformed(&Transform::translate(vec3(100.0, 0.0, 0.0)));
    two.append(&part);
    assert_eq!(two.gap(), gap);
    // A boolean hands it on where the edge is still there, and only there.
    let end = |x: f64| {
        block(&Frame::WORLD, vec3(200.0, 200.0, 200.0))
            .transformed(&Transform::translate(vec3(x, -100.0, -100.0)))
    };
    let cut = subtract(&part, &end(15.0)).unwrap();
    assert!(cut.gap() > 0.5 * gap);
    let ball = sphere(&Frame::from_z(mass(&part).centroid, Vec3::Z), 5.0);
    let inner = boolean(&part, &ball, Op::Intersect).unwrap();
    assert_eq!(inner.gap(), ball.gap());
    assert_eq!(union(&ball, &inner).unwrap().face_count(), ball.face_count());
}

/// The faces of a loose body do not quite close. The volume must not depend on
/// where it is measured from.
#[test]
fn the_volume_of_a_loose_part_does_not_depend_on_where_it_is() {
    let exact = rounded_block();
    let off = 5e-4;
    let part = honest(&shifted(&exact, off, &mut Rng::new(3)));
    let volume = mass(&part).volume;
    for d in [vec3(1e3, 0.0, 0.0), vec3(0.0, -2e3, 5e2), vec3(3e3, 3e3, 3e3)] {
        let moved = part.transformed(&Transform::translate(d));
        assert!((mass(&moved).volume - volume).abs() < 1e-5);
        let cut = |b: &Body, d: Vec3| {
            let f = Frame::from_z(vec3(10.0, 10.0, -50.0) + d, vec3(0.1, 0.2, 1.0).unit());
            mass(&subtract(b, &cylinder(&f, 2.0, 200.0)).unwrap()).volume
        };
        assert!((cut(&moved, d) - cut(&part, Vec3::ZERO)).abs() < 1e-5);
    }
}
