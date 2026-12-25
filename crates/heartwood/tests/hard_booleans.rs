//! Booleans that went wrong at some point, here or in other kernels.

use heartwood::TOL;
use heartwood::audit::{Rng, audit_body, audit_boolean};
use heartwood::boolean::{Op, boolean, intersect, subtract, union, union_all};
use heartwood::geom::{Curve, Surface};
use heartwood::mass::{face_mass, volume};
use heartwood::math::{Frame, Transform, Vec3, vec::vec2, vec::vec3};
use heartwood::primitives::*;
use heartwood::query::{Side, contains};
use heartwood::sweep::{Profile, extrude, revolve};
use heartwood::topo::chart::Loc;
use heartwood::topo::{Body, EdgeGeom, Face, Fin, check};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::sync::Arc;

/// Volumes of the union, the common part and the difference. Each result has
/// to be a sound body that holds the right points, and the volumes have to add
/// up.
#[track_caller]
fn all(a: &Body, b: &Body) -> [f64; 3] {
    let v = [Op::Union, Op::Intersect, Op::Subtract].map(|op| {
        let c = boolean(a, b, op).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        check(&c, 1e-6).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        audit_body(&c).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        audit_boolean(a, b, &c, |a, b| op.keeps(a, b), 200, 5)
            .unwrap_or_else(|e| panic!("{op:?}: {e}"));
        volume(&c)
    });
    let (x, y) = (volume(a), volume(b));
    assert!((x + y - v[0] - v[1]).abs() < 1e-7 * (x + y), "{x} and {y} give {v:?}");
    assert!((x - v[1] - v[2]).abs() < 1e-7 * x, "{x} and {y} give {v:?}");
    v
}

/// The thinner rod touches the other from the inside, so their walls meet in a
/// curve like an eight.
#[test]
fn rods_that_touch_from_the_inside() {
    let rod = |o: Vec3, z: Vec3, r: f64| cylinder(&Frame::from_z(o, z), r, 10.0);
    let a = rod(vec3(-5.0, 0.0, 0.0), Vec3::X, 1.0);
    for y in [0.25 - 1e-9, 0.25, 0.25 + 1e-9] {
        let [_, common, _] = all(&a, &rod(vec3(0.0, y, -5.0), Vec3::Z, 0.75));
        assert!((common - 3.10443888617926).abs() < 1e-8, "{y}: {common}");
    }
}

/// Checks a pair in both orders, with the parts turned about their own axes,
/// and far from the origin. `want` holds the volumes of the union, the common
/// part, the first without the second and the second without the first.
#[track_caller]
fn every_way(pair: impl Fn(f64) -> (Body, Body), want: [f64; 4], tol: f64) {
    for (turn, far) in [(0.0, 0.0), (FRAC_PI_4, 0.0), (FRAC_PI_2, 5000.0), (1.234, 5000.0)] {
        let (a, b) = pair(turn);
        let t = Transform::translate(vec3(far, far, far));
        let (a, b) = (a.transformed(&t), b.transformed(&t));
        let (v, w) = (all(&a, &b), all(&b, &a));
        for (k, got) in [v[0], v[1], v[2], w[2]].into_iter().enumerate() {
            assert!(
                (got - want[k]).abs() < tol,
                "turn {turn}, {far} away: {v:?} {w:?}, not {want:?}"
            );
        }
        assert!((v[0] - w[0]).abs() < tol && (v[1] - w[1]).abs() < tol);
    }
}

/// A frame at `o` along `z`, turned about it.
fn turned(o: Vec3, z: Vec3, turn: f64) -> Frame {
    let f = Frame::from_z(o, z);
    Frame::from_zx(o, z, f.x * turn.cos() + f.y * turn.sin())
}

/// The area that two circles share, with their centres `d` apart.
fn lens(r: f64, q: f64, d: f64) -> f64 {
    if d <= (r - q).abs() {
        return PI * r.min(q).powi(2);
    }
    let x = (d * d + r * r - q * q) / (2.0 * d);
    let part = |r: f64, x: f64| r * r * (x / r).acos() - x * (r * r - x * x).sqrt();
    part(r, x) + part(q, d - x)
}

/// The integral of `f` over -1 to 1, for an `f` with square roots at the ends.
fn integral(f: impl Fn(f64) -> f64) -> f64 {
    let n = 2000;
    let h = PI / n as f64;
    (0..n).map(|i| (i as f64 + 0.5) * h).map(|t| f(t.cos()) * t.sin() * h).sum()
}

/// OCCT issue 1766: the difference came out empty.
#[test]
fn spheres_a_micrometre_apart() {
    let (r, d) = (100.0, 1e-3);
    let ball = 4.0 / 3.0 * PI * r * r * r;
    let less = PI * r * r * d - PI * d.powi(3) / 12.0;
    let at = |x: f64, t: f64| sphere(&turned(vec3(x, 0.0, 0.0), Vec3::Z, t), r);
    every_way(|t| (at(0.0, t), at(d, -t)), [ball + less, ball - less, less, less], 1e-5);
}

/// OCCT issue 1921: the difference of the rings moved sideways came out empty.
#[test]
fn rings_a_little_apart() {
    let (r, w) = (80.0, 20.0);
    let ring = 2.0 * PI * PI * r * w * w;
    let at = |o: Vec3, t: f64| torus(&turned(o, Vec3::Z, t), r, w);
    // Slices across the axis are flat rings, and so are all their overlaps
    // lenses.
    let common = w * integral(|z| {
        let h = w * (1.0 - z * z).sqrt();
        let (o, i) = (r + h, r - h);
        lens(o, o, 1.0) - 2.0 * lens(o, i, 1.0) + lens(i, i, 1.0)
    });
    let less = ring - common;
    assert!((less / 12800.0 - 1.0).abs() < 0.01, "{less}");
    every_way(|t| (at(Vec3::ZERO, t), at(Vec3::X, -t)), [ring + less, common, less, less], 1e-2);
    // Moved along the axis, the ring turns the overlap of two discs.
    let less = 2.0 * PI * r * (PI * w * w - lens(w, w, 1.0));
    assert!((less - 20104.0984).abs() < 1e-3, "{less}");
    every_way(
        |t| (at(Vec3::ZERO, t), at(Vec3::Z, -t)),
        [ring + less, ring - less, less, less],
        1e-5,
    );
}

/// OCCT issue 1925: two equal cylinders had nothing in common.
#[test]
fn a_rod_and_its_copy() {
    let v = PI * 13.0 * 13.0 * 10.0;
    let rod = |t: f64| cylinder(&turned(Vec3::ZERO, Vec3::Z, t), 13.0, 10.0);
    every_way(|t| (rod(0.25 + t), rod(0.25)), [v, v, 0.0, 0.0], 1e-9);
}

/// OCCT issue 1767: the union of nearly equal crossing rods was not valid.
#[test]
fn nearly_equal_rods_that_cross() {
    let (r, q) = (1.0, 1.00001);
    let (a, b) = (PI * r * r * 2.0, PI * q * q * 2.0);
    // Slices across both axes are rectangles, cut short by the caps.
    let common = r * integral(|z| {
        let (x, y) = ((r * r - r * r * z * z).sqrt(), (q * q - r * r * z * z).sqrt());
        4.0 * x.min(1.0) * y.min(1.0)
    });
    assert!((common - 5.33341).abs() < 1e-5, "{common}");
    every_way(
        |t| {
            let f = turned(vec3(0.0, 0.0, -1.0), Vec3::Z, t);
            (cylinder(&f, r, 2.0), cylinder(&turned(vec3(-1.0, 0.0, 0.0), Vec3::X, t), q, 2.0))
        },
        [a + b - common, common, a - common, b - common],
        2e-7,
    );
}

/// OCCT issue 1852: a rod that ends on the axis of another was not cut.
#[test]
fn a_rod_that_ends_on_the_axis_of_another() {
    let (sin, common) = (72.0 / 74.8615f64, 74.8615);
    let d = vec3((1.0 - sin * sin).sqrt(), sin, 0.0);
    let (a, b) = (PI * 9.0 * 75.9013, PI * 9.0 * 42.0);
    every_way(
        |t| {
            (
                cylinder(&turned(Vec3::ZERO, d, t), 3.0, 75.9013),
                cylinder(&turned(vec3(-21.0, 0.0, 0.0), Vec3::X, -t), 3.0, 42.0),
            )
        },
        [a + b - common, common, a - common, b - common],
        1e-6,
    );
}

/// OCCT issue 1687: the union of a part with its copy came out empty.
#[test]
fn a_part_and_its_copy() {
    let mut d = Profile::on(Frame::WORLD);
    d.move_to((0.0, 0.0)).line_to((20.0, 0.0)).line_to((20.0, 10.0)).line_to((12.0, 14.0));
    d.line_to((3.0, 14.0))
        .arc_through((3.0 - 3.0 * 0.5f64.sqrt(), 11.0 + 3.0 * 0.5f64.sqrt()), (0.0, 11.0))
        .close();
    let a = extrude(&d.build().unwrap(), Vec3::Z * 7.0).unwrap();
    assert_eq!(a.face_count(), 8);
    let v = volume(&a);
    every_way(|_| (a.clone(), a.clone()), [v, v, 0.0, 0.0], 1e-9);
    assert_eq!(union(&a, &a).unwrap().face_count(), 8);
}

/// OCCT issue 1725: the result depended on the order of the faces of the tool.
#[test]
fn the_order_of_the_faces_makes_no_difference() {
    let s = FRAC_PI_4.sin();
    let mut d = Profile::on(Frame::from_zx(Vec3::ZERO, vec3(s, -s, 0.0), vec3(s, s, 0.0)));
    d.polygon(&[(0.0, 10.0), (4.0, 10.0), (4.0, 14.0), (0.0, 14.0)]);
    let tool = revolve(&d.build().unwrap(), Vec3::ZERO, Vec3::Z, FRAC_PI_2).unwrap();
    assert_eq!(tool.face_count(), 5);
    let part = cylinder(&Frame::WORLD, 10.0, 30.0);
    let faces: Vec<_> = tool.faces().map(|f| f.0).collect();
    for start in 0..5 {
        let mut b = Body::new();
        let vs: Vec<_> =
            tool.vertices().map(|(id, v)| (id, b.add_vertex_tol(v.p, v.tol))).collect();
        let vertex = |id| vs.iter().find(|v| v.0 == id).unwrap().1;
        let es: Vec<_> =
            tool.edges().map(|(id, e)| (id, b.add_edge(e.geom.clone(), e.v.map(vertex)))).collect();
        let edge = |id| es.iter().find(|e| e.0 == id).unwrap().1;
        for k in 0..5 {
            let f = tool.face(faces[(start + k) % 5]);
            let loops = f
                .loops
                .iter()
                .map(|l| l.iter().map(|x| Fin { edge: edge(x.edge), ..*x }).collect());
            b.add_face(Face::new(f.surface.clone(), f.sense, loops.collect::<Vec<Vec<_>>>()));
        }
        let [_, common, less] = all(&part, &b);
        assert!(
            (common - 16.0 * PI).abs() < 1e-9 && (less - 2984.0 * PI).abs() < 1e-7,
            "{start}: {common} {less}"
        );
    }
}

/// OCCT issue 1935: the third rod was counted twice.
#[test]
fn rods_half_a_degree_apart() {
    let at = |o: [f64; 3], d: [f64; 2], t: f64| {
        cylinder(&turned(vec3(o[0], o[1], o[2]), vec3(d[0], d[1], 0.0), t), 2.0, 20.0)
    };
    for t in [0.0, 0.5, FRAC_PI_2] {
        let rods = [
            at(
                [-1.5672800503261566, 14.911673600635213, 24.08999114127576],
                [-0.9945218953682732, -0.10452846326765454],
                t,
            ),
            at(
                [-1.697515297432162, 14.89890055212538, 24.08999359852679],
                [-0.9935718556765872, -0.11320321376790901],
                t,
            ),
            at(
                [-1.8276134211632598, 14.884716838369858, 24.089995486012096],
                [-0.9925461516413224, -0.12186934340514395],
                t,
            ),
        ];
        let two = union(&rods[0], &rods[1]).unwrap();
        assert!((volume(&two) - 259.784425171).abs() < 1e-6, "{}", volume(&two));
        let [three, common, _] = all(&two, &rods[2]);
        assert!((three - 268.263178241).abs() < 1e-6, "{three}");
        assert!((common - 242.848659218).abs() < 1e-6, "{common}");
        assert!((volume(&union_all(&rods).unwrap()) - three).abs() < 1e-9);
    }
}

/// build123d issue 1428: a cap got lost where faces were joined.
#[test]
fn a_ball_that_looks_out_of_a_cube() {
    let cap = PI * (15.0 - 1.0) / 3.0;
    let (ball, cube) = (500.0 / 3.0 * PI, 512.0);
    let common = ball - 6.0 * cap;
    let make = |t: f64| {
        (
            block_between(vec3(-4.0, -4.0, -4.0), vec3(4.0, 4.0, 4.0)),
            sphere(&turned(Vec3::ZERO, vec3(0.3, t, 1.0), t), 5.0),
        )
    };
    every_way(make, [cube + 6.0 * cap, common, cube - common, 6.0 * cap], 1e-8);
    let (a, b) = make(0.0);
    assert_eq!(union(&a, &b).unwrap().face_count(), 12);
    assert_eq!(subtract(&b, &a).unwrap().face_count(), 12);
}

/// build123d issue 1215: joining the flush faces broke the body.
#[test]
fn a_wedge_flush_with_a_plate() {
    let plate = || block_between(vec3(-30.0, -20.0, 0.0), vec3(30.0, 20.0, 10.0));
    let wedge = || {
        let f = Frame::from_zx(vec3(-30.0, 0.0, 0.0), Vec3::X, Vec3::Y);
        prism(&f, &[vec2(-7.5, -11.0), vec2(7.5, -11.0), vec2(10.0, 1.0), vec2(-10.0, 1.0)], 30.0)
    };
    every_way(|_| (plate(), wedge()), [29706.25, 593.75, 23406.25, 5706.25], 1e-8);
    assert_eq!(union(&plate(), &wedge()).unwrap().face_count(), 10);
}

/// build123d issue 1597: a ring on the side of a cone did not cut its face.
#[test]
fn a_ring_on_the_side_of_a_cone() {
    // Along the side of the cone, and out of it.
    let (n, o) = (vec3(6.0, 0.0, 7.0).unit(), vec3(8.5, 0.0, 3.0));
    for t in [0.0, 0.7, PI] {
        let hill = cone(&turned(Vec3::ZERO, Vec3::Z, t), 12.0, 5.0, 6.0);
        let post = |r: f64| cylinder(&turned(o - n * 2.0, n, t), r, 10.0);
        let ring = subtract(&post(3.0), &post(2.0)).unwrap();
        let [_, common, _] = all(&hill, &ring);
        let one = all(&hill, &post(3.0))[1] - all(&hill, &post(2.0))[1];
        assert!((common - one).abs() < 1e-9, "{common} {one}");
        let c = intersect(&hill, &ring).unwrap();
        let side: f64 = c
            .faces()
            .filter(|f| matches!(f.1.surface, Surface::Cone { .. }))
            .map(|f| face_mass(&c, f.0).area)
            .sum();
        assert!((side - 15.8627).abs() < 1e-4, "{side}");
    }
}

/// SolidCraft issue 37600.
#[test]
fn a_rod_through_the_wall_of_a_ring() {
    let (a, b) = (2.0 * PI * PI * 10.0 * 6.25, PI * 16.0 * 11.0);
    let common = 107.1994;
    every_way(
        |t| {
            (
                torus(&turned(Vec3::ZERO, Vec3::Z, t), 10.0, 2.5),
                cylinder(&turned(vec3(8.500001, 0.0, -1.0), Vec3::Z, -t), 4.0, 11.0),
            )
        },
        [a + b - common, common, a - common, b - common],
        1e-4,
    );
}

/// SolidCraft issue 38848: a strip 63 nm thick joins the halves.
#[test]
fn a_rod_cut_by_one_a_hair_thinner() {
    let (r, q, d) = (7.006f64, 7.00597f64, 0.000033);
    let sin = 70f64.to_radians().sin();
    // Slices along both axes are parallelograms.
    let common = integral(|z| {
        let h = q * z;
        let (x, y) = ((r * r - (h + d) * (h + d)).max(0.0).sqrt(), q * (1.0 - z * z).sqrt());
        4.0 * x * y / sin * q
    });
    let v = [PI * r * r * 60.0, PI * q * q * 60.0];
    assert!((v[0] - common - 7300.389).abs() < 1e-3, "{}", v[0] - common);
    every_way(
        |t| {
            let e = vec3(70f64.to_radians().cos(), sin, 0.0);
            (
                cylinder(&turned(vec3(-30.0, 0.0, 0.0), Vec3::X, t), r, 60.0),
                cylinder(&turned(e * -30.0 + Vec3::Z * d, e, -t), q, 60.0),
            )
        },
        [v[0] + v[1] - common, common, v[0] - common, v[1] - common],
        1e-3,
    );
}

/// SolidCraft issue 37969: half of the volume was missing. The overlap is ten
/// times the tolerance deep.
#[test]
fn large_rods_that_overlap_by_a_nanometre() {
    let v = PI * 450.0 * 450.0 * 1390.0;
    let rod = |x: f64, t: f64| cylinder(&turned(vec3(x, 0.0, 0.0), Vec3::Z, t), 450.0, 1390.0);
    every_way(|t| (rod(0.0, t), rod(900.0 - 1e-6, -t)), [2.0 * v, 0.0, v, v], 1e-1);
}

/// usd-brep issue 50: a plug that fills its hole gave nothing in one order.
#[test]
fn a_plug_that_fills_its_hole() {
    let cube = |h: f64| block_between(vec3(-h, -h, -h), vec3(h, h, h));
    let hollow = subtract(&cube(5.0), &cube(3.0)).unwrap();
    every_way(|_| (hollow.clone(), cube(3.0)), [1000.0, 0.0, 784.0, 216.0], 1e-9);
    assert_eq!(union(&hollow, &cube(3.0)).unwrap().face_count(), 6);
    assert_eq!(union(&cube(3.0), &hollow).unwrap().face_count(), 6);
}

/// Faces along the axes that are almost flush, off by less than the tolerance to
/// either side. The solids share a volume, stand on each other, or lie side by side.
#[test]
fn faces_along_the_axes_that_are_almost_flush() {
    let cube = block(&Frame::WORLD, vec3(2.0, 2.0, 2.0));
    for off in [0.0, 1e-9, 1e-8, 4e-8, 9e-8, -1e-9, -1e-8, -4e-8, -9e-8] {
        let at = |x: f64, y: f64, z: f64| Frame::WORLD.at(vec3(x, y, z));
        // One that holds the cube, one on top of it, and one that sticks out below.
        let holds = block(&at(-2.0, -2.0, -2.0), vec3(6.0, 6.0, 4.0 + off));
        let above = block(&at(-1.0, 0.5, 2.0 + off), vec3(4.0, 1.0, 1.0));
        let through = block(&at(0.5, 0.5, -1.0), vec3(1.0, 1.0, 3.0 + off));
        for (other, shared) in [(&holds, 8.0), (&above, 0.0), (&through, 2.0)] {
            let v = volume(other);
            for (got, want) in
                all(&cube, other).into_iter().zip([8.0 + v - shared, shared, 8.0 - shared])
            {
                assert!((got - want).abs() < 1e-5, "{off:e}: {got} and not {want}");
            }
        }
    }
}

/// The ring touches the end of the rod along the middle of its rim, so all of
/// that end stays.
#[test]
fn a_ring_on_the_rim_of_a_rod() {
    let ring = 4.0 * PI * PI;
    let on = |t: f64| torus(&turned(vec3(0.0, 0.0, 4.0), Vec3::Z, t), 2.0, 1.0);
    let rod = |r: f64, t: f64| cylinder(&turned(Vec3::ZERO, Vec3::Z, -t), r, 3.0);
    let v = 12.0 * PI;
    every_way(|t| (rod(2.0, t), on(t)), [v + ring, 0.0, v, ring], 1e-7);
    let tube = |t: f64| {
        let hole = cylinder(&Frame::from_z(vec3(0.0, 0.0, -1.0), Vec3::Z), 2.0, 5.0);
        subtract(&rod(3.0, t), &hole).unwrap()
    };
    let v = 15.0 * PI;
    every_way(|t| (tube(t), on(t)), [v + ring, 0.0, v, ring], 1e-7);
}

/// Two parts of the ring's wall end at the same place of the ring.
#[test]
fn a_rod_that_ends_in_a_ring() {
    let ring = torus(&Frame::from_zx(vec3(2.0, 2.0, 1.0), Vec3::Y, Vec3::Z), 3.0, 1.0);
    let rod = cylinder(&Frame::from_zx(vec3(-1.0, 2.0, 0.0), -Vec3::Z, Vec3::X), 2.0, 1.0);
    let [_, common, rest] = all(&ring, &rod);
    assert!(common < 4.0 * PI && rest > 0.0, "{common} and {rest}");
}

#[test]
fn a_cone_whose_wall_only_grazes_a_frustum() {
    let a = cone(&Frame::from_z(vec3(2.0, -1.0, 0.0), -Vec3::Y), 0.0, 1.0, 2.0);
    all(&a, &cone(&Frame::from_z(vec3(2.0, 0.0, 0.0), Vec3::Z), 1.0, 2.0, 3.0));
}

/// The black cells of a chess board of three layers. Every cell touches others
/// along edges, and nothing else.
#[test]
fn shells_that_touch_along_their_edges() {
    let t = Transform::rotate(vec3(1.0, 2.0, 0.5), vec3(0.3, -0.5, 0.8).unit(), 0.777);
    let black =
        (0..27).map(|k| [k % 3, k / 3 % 3, k / 9]).filter(|c| (c[0] + c[1] + c[2]) % 2 == 0);
    let cube = |[x, y, z]: [i32; 3]| {
        let p = vec3(x as f64, y as f64, z as f64);
        block_between(p, p + vec3(1.0, 1.0, 1.0)).transformed(&t)
    };
    let c = union_all(&black.map(cube).collect::<Vec<_>>()).unwrap();
    check(&c, 1e-7).unwrap();
    audit_body(&c).unwrap();
    assert!((volume(&c) - 14.0).abs() < 1e-9);
    assert_eq!((c.face_count(), c.edge_count()), (84, 168));
}

/// A slot in the shape of a C and a bar in its opening. Along one line the slot
/// lies below the bar, along another one the bar lies below the slot. Each solid
/// has a wall that is flat, round about one axis or round about a point.
#[test]
fn holes_that_hook_around_each_other() {
    let outline = |f: &Frame, pts: &[[f64; 2]]| {
        prism(f, &pts.iter().map(|p| vec2(p[0] - 5.0, p[1] - 2.5)).collect::<Vec<_>>(), 30.0)
    };
    let inner = [[4.5, 0.0], [4.5, 1.0], [1.0, 1.0], [1.0, 4.0], [10.0, 4.0]];
    let slot = [&[[0.0, 0.0]], &inner[..], &[[10.0, 5.0], [0.0, 5.0]]].concat();
    let bar = [[2.0, 2.0], [6.0, 2.0], [6.0, 3.0], [2.0, 3.0]];
    let solids = [
        block_between(vec3(-6.0, -4.0, 9.0), vec3(6.0, 4.0, 10.0)),
        cylinder(&Frame::from_z(vec3(0.0, -8.0, 0.0), Vec3::Y), 9.0, 16.0),
        cylinder(&Frame::from_z(vec3(-8.0, 0.0, 0.0), Vec3::X), 9.0, 16.0),
        sphere(&Frame::WORLD, 9.0),
    ];
    for turn in [0.0, 0.7, 1.9, 3.3, 5.0] {
        let f = turned(Vec3::ZERO, Vec3::Z, turn);
        let (slot, bar) = (outline(&f, &slot), outline(&f, &bar));
        for solid in &solids {
            let cut = |tool: &Body| volume(&intersect(solid, tool).unwrap());
            let want = volume(solid) - cut(&slot) - cut(&bar);
            let [_, _, rest] = all(solid, &union(&slot, &bar).unwrap());
            assert!((rest - want).abs() < 1e-6, "{rest} and not {want}");
            // One after the other, and a peg that goes back into the bar.
            let c = subtract(&subtract(solid, &slot).unwrap(), &bar).unwrap();
            check(&c, 1e-7).unwrap();
            assert!((volume(&c) - want).abs() < 1e-6);
            let [back, _, _] = all(&c, &intersect(solid, &bar).unwrap());
            assert!((back - want - cut(&bar)).abs() < 1e-6);
        }
    }
}

/// A plane that touches a ring from inside in two places cuts it in two circles that
/// cross there. In every position half of the ring is on each side.
#[test]
#[ignore = "refused in some positions: contradictory evidence about the face of the ring"]
fn a_plane_that_touches_a_ring_twice() {
    let ring = torus(&Frame::WORLD, 5.0, 1.0);
    let f = Frame::from_z(Vec3::ZERO, vec3(-0.2, 0.0, 24f64.sqrt() / 5.0));
    let half = block(&f.at(f.to_world(Vec3::splat(-9.0))), vec3(18.0, 18.0, 9.0));
    for k in 0..12 {
        let axis = vec3(1.0, 0.3 * k as f64, 0.7 - 0.2 * k as f64).unit();
        let t = Transform::rotate(Vec3::ZERO, axis, 0.4 * k as f64);
        let v = all(&ring.transformed(&t), &half.transformed(&t));
        assert!((v[1] - 0.5 * volume(&ring)).abs() < 1e-6, "{k}: {v:?}");
    }
}

/// The block on the ring ends on the inner equator, and the rod runs into the
/// other side of the ring.
#[test]
fn a_cut_far_from_a_block_on_a_ring() {
    let ring = torus(&Frame::WORLD, 3.0, 1.0);
    let block = block_between(vec3(-1.0, 0.0, -2.0), vec3(1.0, 3.0, 0.0));
    let rod = cylinder(&Frame::from_z(vec3(-3.0, -3.0, 0.0), Vec3::Y), 1.0, 3.0);
    let want = volume(&subtract(&rod, &ring).unwrap());
    let mut r = Rng::new(5);
    for _ in 0..40 {
        let axis = vec3(r.unit() - 0.5, r.unit() - 0.5, r.unit() - 0.5).unit();
        let t = Transform::rotate(Vec3::ZERO, axis, 3.0 * r.unit());
        let [ring, block, rod] = [&ring, &block, &rod].map(|b| b.transformed(&t));
        let whole = union(&ring, &block).unwrap();
        let rest = subtract(&rod, &whole).unwrap();
        assert!((volume(&rest) - want).abs() < 1e-7, "{} and not {want}", volume(&rest));
        // The box holds the whole ring.
        let bb = whole.bbox();
        assert!((bb.union(ring.bbox()).diagonal() - bb.diagonal()).abs() < 1e-9);
    }
}

/// All edges run along the axes, so many points have a corner of the ring's face
/// exactly above them or beside them on the ring.
#[test]
fn a_block_along_the_axes_of_a_ring() {
    let ring = torus(&Frame::from_z(vec3(3.0, 2.0, 4.0), Vec3::X), 2.0, 1.0);
    let whole = union(&ring, &block_between(vec3(2.0, 1.0, 2.0), vec3(3.0, 4.0, 5.0))).unwrap();
    // The block lies within the box of the ring.
    let (all, own) = (whole.bbox(), ring.bbox());
    assert!((all.union(own).diagonal() - all.diagonal()).abs() < 1e-9, "{all:?} and {own:?}");
    for i in 0..12 * 28 * 28 {
        let k = [i % 12, i / 12 % 28, i / 336].map(|k| 0.25 * k as f64 + 0.125);
        let p = vec3(1.5 + k[0], k[1] - 1.5, k[2] + 0.5);
        let block = p.x > 2.0 && p.x < 3.0 && p.y > 1.0 && p.y < 4.0 && p.z > 2.0 && p.z < 5.0;
        let out = (p.y - 2.0).hypot(p.z - 4.0) - 2.0;
        let want = block || out.hypot(p.x - 3.0) < 1.0;
        assert_eq!(contains(&whole, p, 0.0) == Side::In, want, "{p:?}");
    }
}

/// A face that goes round the whole ring but for a belt as narrow as a few
/// tolerances holds every point outside of the belt.
#[test]
fn a_ring_without_a_narrow_belt() {
    let ring = Surface::Torus { f: Frame::WORLD, major: 300.0, minor: 100.0 };
    for half in [1e-2, 1e-4, 1e-5, 1e-6, 2e-7] {
        let mut b = Body::new();
        let sides = [(-half, false), (half, true)].map(|(v, fwd)| {
            let at = Frame::from_z(vec3(0.0, 0.0, 100.0 * f64::sin(v)), Vec3::Z);
            let circle = Curve::circle(at, 300.0 + 100.0 * f64::cos(v));
            let g = EdgeGeom::new(circle, 0.0, 2.0 * PI);
            let x = b.add_vertex(g.start());
            vec![Fin { edge: b.add_edge(Arc::new(g), [x, x]), fwd }]
        });
        let f = b.add_face(Face::new(ring.clone(), true, sides));
        for v in [0.25, 1.5, -1.5, 3.0] {
            let p = ring.eval(vec2(0.7, v));
            assert_eq!(b.chart(f).locate(p, TOL), Loc::In, "half a belt of {half} at {v}");
        }
    }
}

/// The tip of the cone lies on the wall of the rod.
#[test]
#[ignore = "the volume is wrong until mass.rs is repaired"]
fn a_cone_whose_tip_lies_on_a_rod() {
    let a = cylinder(&Frame::from_z(Vec3::ZERO, Vec3::Z), 1.0, 5.0);
    let [_, common, _] =
        all(&a, &cone(&Frame::from_z(vec3(0.0, 1.0, 1.0), Vec3::Z), 0.0, 1.0, 3.0));
    assert!((common - 1.31635).abs() < 1e-3, "{common}");
}
