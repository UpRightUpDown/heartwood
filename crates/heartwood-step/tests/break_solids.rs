//! Faces, loops and shells of a file. Each test is here because a fault in the reader went
//! unnoticed without it. The report is docs/research/break-step.md.

mod by_hand;
mod common;

use by_hand::*;
use heartwood::Body;
use heartwood::geom::Curve as Geom;
use heartwood::mass::volume;
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::{block, sphere};
use heartwood_step::{Import, WriteOptions, read, write};
use std::f64::consts::PI;

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &WriteOptions::default(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn more(t: &str, lines: &str) -> String {
    t.replace("ENDSEC;\nEND-ISO", &format!("{lines}ENDSEC;\nEND-ISO"))
}

fn go(t: &str) -> Import {
    read(t.as_bytes()).unwrap()
}

/// The lines with an instance of this kind.
fn lines<'a>(t: &'a str, name: &str) -> Vec<&'a str> {
    let mark = format!("={name}(");
    t.lines().filter(|l| l.contains(&mark)).collect()
}

/// A block of 10 x 2 x 1 whose long side at y = 0 has edges that are straight up to a bump
/// towards y at `middle`. The bump is 3/4 wide and stays in the planes at the bottom and
/// at the top, so it leaves the plane of the side.
fn bumpy(by: f64, middle: f64) -> String {
    with_long_edges(&move |h, z| {
        // Forty pieces of length 1/4. The points are where x runs evenly.
        let n = 40;
        let knot = |i: usize| (i.clamp(2, n + 2) - 2) as f64;
        let points: Vec<[f64; 3]> = (0..n + 2)
            .map(|i| {
                let x = 0.25 * 0.5 * (knot(i + 1) + knot(i + 2));
                let y = if (x - middle).abs() < 1e-9 { by / 0.75 } else { 0.0 };
                [x, y, z]
            })
            .collect();
        let inner = ",1".repeat(n - 1);
        let knots: Vec<String> = (0..=n).map(|i| format!("{i}.")).collect();
        let rest = format!(",(3{inner},3),({}),.UNSPECIFIED.", knots.join(","));
        h.spline("B_SPLINE_CURVE_WITH_KNOTS", 2, &points, &rest)
    })
}

/// A block of 10 x 2 x 1 with these edges on the long side at y = 0.
fn with_long_edges(edge: Curve) -> String {
    let c = [[0.0, 0.0], [10.0, 0.0], [10.0, 2.0], [0.0, 2.0]];
    let wall = |h: &mut Hand| (h.plane([0.0; 3], [0.0, -1.0, 0.0], X), true);
    let l = [1, 2, 3].map(|i| straight(c[i], c[(i + 1) % 4]));
    prism(
        1.0,
        &[
            (c[0], edge, Some(&wall)),
            (c[1], &l[0], None),
            (c[2], &l[1], None),
            (c[3], &l[2], None),
        ],
    )
}

/// An edge may be 0.01 mm beside its faces, and then the exact edge takes its place.
/// Farther away it does not belong to them, wherever along the edge that is.
#[test]
fn an_edge_beside_its_faces_is_refused_wherever_it_leaves_them() {
    for k in 1..39 {
        let middle = 0.125 + 0.25 * k as f64;
        if k % 6 == 0 {
            with_volume(&bumpy(8e-3, middle), 20.0);
        }
        for by in [0.02, 0.5] {
            refused(&bumpy(by, middle), "away from the surface of its face");
        }
    }
}

/// A capsule of 5 x 60. The rims are splines that run up to 0.04 mm beside the circles in
/// which the ends touch the side. These touch there, so nothing crosses, but the circles
/// are the only place where they do.
#[test]
fn an_edge_along_which_two_faces_touch_is_worked_out() {
    let arc = |z: f64, from: [f64; 3]| {
        move |h: &mut Hand| {
            let f = h.frame([0.0, 0.0, z], [0.0, -1.0, 0.0], from);
            h.add(&format!("CIRCLE('',#{f},5.)"))
        }
    };
    let (low, rim, edge) = ([0.0, 0.0, -5.0], [5.0, 0.0, 0.0], [5.0, 0.0, 50.0]);
    let side = |h: &mut Hand| h.line(rim, edge);
    let (from, to) = (arc(0.0, DOWN), arc(50.0, X));
    let pieces: [Turned; 3] = [(low, &from, true), (rim, &side, true), (edge, &to, true)];
    for by in [0.0, 1e-3, 4e-2] {
        // Four cubic pieces, whose inner points are too far out by 4/3 of this.
        let t = turned_with(&pieces, &|h, r, z| {
            let (out, c) = (r + by / 0.75, r * 0.5522847498);
            let mut points = vec![[r, 0.0, z]];
            for (x, y) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
                let at = |a: f64, b: f64| [x * a - y * b, y * a + x * b, z];
                points.extend([at(out, c), at(c, out), at(0.0, r)]);
            }
            let rest = ",(4,3,3,3,4),(0.,1.,2.,3.,4.),.UNSPECIFIED.";
            h.spline("B_SPLINE_CURVE_WITH_KNOTS", 3, &points, rest)
        });
        with_volume(&t, PI * 25.0 * 50.0 + 4.0 / 3.0 * PI * 125.0);
    }
}

/// A block whose curved side has edges up to 0.02 mm beside it. That is more than a part of
/// 23 cm may have, unless the file says itself that it is no more exact.
#[test]
fn a_file_may_say_that_it_is_less_exact() {
    let block = |by: f64, size: f64| {
        let curve = |by: f64| {
            move |h: &mut Hand, z: f64| {
                let points = [[0.0, 0.0, z], [size, by - 0.4 * size, z], [2.0 * size, 0.0, z]];
                h.spline("B_SPLINE_CURVE_WITH_KNOTS", 2, &points, ",(3,3),(0.,1.),.UNSPECIFIED.")
            }
        };
        let c = [[0.0, 0.0], [2.0 * size, 0.0], [2.0 * size, size], [0.0, size]];
        let wall = |h: &mut Hand| up(h, &curve(0.0));
        let l = [1, 2, 3].map(|i| straight(c[i], c[(i + 1) % 4]));
        prism(
            size,
            &[
                (c[0], &curve(by), Some(&wall)),
                (c[1], &l[0], None),
                (c[2], &l[1], None),
                (c[3], &l[2], None),
            ],
        )
    };
    let stating = |t: &str, x: f64| {
        let unit = lines(t, "(LENGTH_UNIT")[0].split('=').next().unwrap();
        let new = format!("#9999=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({x:?}),{unit},'','');\n");
        let c = "GLOBAL_UNIT_ASSIGNED_CONTEXT";
        more(&t.replace(c, &format!("GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#9999)){c}")), &new)
    };
    let why = "away from the surface of its face";
    let (t, want) = (block(0.04, 100.0), 1e6 * (2.0 + 0.8 / 3.0));
    refused(&t, why);
    refused(&stating(&t, 0.01), why);
    with_volume(&stating(&t, 0.03), want);
    // Nothing that a file says makes this small part so inexact.
    let t = block(0.04, 10.0);
    refused(&stating(&t, 0.03), why);
}

/// Edges of ten or five pieces of the third degree that wave about their side. They cross
/// it at the ends and in the middle of each piece, and are up to 0.048 mm away between
/// these places.
#[test]
fn an_edge_may_not_hide_between_two_samples() {
    for n in [5, 10] {
        let wave = |h: &mut Hand, z: f64| {
            let long = 10.0 / n as f64;
            let mut points = vec![[0.0, 0.0, z]];
            for i in 0..n {
                let x = |k: f64| long * (i as f64 + k);
                points.extend([[x(1.0 / 3.0), 1.0 / 6.0, z], [x(2.0 / 3.0), -1.0 / 6.0, z]]);
            }
            points.push([10.0, 0.0, z]);
            let knots: Vec<String> = (0..=n).map(|i| format!("{i}.")).collect();
            let inner = ",2".repeat(n - 1);
            let rest = format!(",(4{inner},4),({}),.UNSPECIFIED.", knots.join(","));
            h.spline("B_SPLINE_CURVE_WITH_KNOTS", 3, &points, &rest)
        };
        refused(&with_long_edges(&wave), "away from the surface of its face");
    }
}

/// A face that is written the wrong way round, and turned by an `ORIENTED_FACE`.
#[test]
fn a_face_may_be_turned_by_the_one_around_it() {
    for b in [block(&Frame::WORLD, vec3(1.0, 2.0, 3.0)), common::all().remove(6).1] {
        let t = text(&b);
        for face in lines(&t, "ADVANCED_FACE") {
            let (id, rest) = face.split_once('=').unwrap();
            let bounds = rest.split_once(",(").unwrap().1.split_once(')').unwrap().0;
            let turn = |l: &str| match l.contains(".T.") {
                true => l.replace(".T.", ".F."),
                false => l.replace(".F.", ".T."),
            };
            let mut new = t.replace(
                face,
                &format!("{id}=ORIENTED_FACE('',*,#9000,.F.);\n#9000={}", turn(rest)),
            );
            for id in bounds.split(',').filter(|id| !id.is_empty()) {
                let line = t.lines().find(|l| l.starts_with(&format!("{id}="))).unwrap();
                new = new.replace(line, &turn(line));
            }
            common::same(&b, &one(&new), 1e-7).unwrap();
            // With .T. nothing is turned.
            let kept =
                t.replace(face, &format!("{id}=ORIENTED_FACE('',*,#9000,.T.);\n#9000={rest}"));
            common::same(&b, &one(&kept), 1e-7).unwrap();
        }
    }
}

/// An `ORIENTED_EDGE` around another one.
#[test]
fn an_oriented_edge_may_turn_another_one() {
    let b = block(&Frame::WORLD, vec3(1.0, 2.0, 3.0));
    let t = text(&b);
    for (inner, outer) in [("T", "T"), ("F", "F"), ("F", "T"), ("T", "F")] {
        let mut new = String::new();
        let mut n = 9000;
        for l in t.lines() {
            match l.split_once("=ORIENTED_EDGE('',*,*,") {
                Some((id, rest)) => {
                    n += 1;
                    let (edge, flag) = rest.split_once(',').unwrap();
                    // Together they say what the one says.
                    if flag.starts_with(if inner == outer { ".T." } else { ".F." }) {
                        new += &format!(
                            "#{n}=ORIENTED_EDGE('',*,*,{edge},.{inner}.);\n{id}=ORIENTED_EDGE('',*,*,#{n},.{outer}.);\n"
                        );
                    } else {
                        new += &format!("{l}\n");
                    }
                }
                None => new += &format!("{l}\n"),
            }
        }
        assert!(n > 9000);
        common::same(&b, &one(&new), 1e-7).unwrap();
    }
}

/// A corner that is rounded by 5e-4 radians of a circle with radius 1000. The piece of
/// the disc beyond the chord has the area r^2 (a - sin a) / 2, about 1e-5.
#[test]
fn a_very_short_arc_is_no_whole_turn() {
    let (r, a) = (1000.0, 5e-4f64);
    let (p, q) = ([r, 0.0], [r * a.cos(), r * a.sin()]);
    let arc = |h: &mut Hand, z: f64| {
        let f = h.frame([0.0, 0.0, z], Z, X);
        h.add(&format!("CIRCLE('',#{f},{r:?})"))
    };
    let o = [0.0, 0.0];
    let t = prism(1.0, &[(o, &straight(o, p), None), (p, &arc, None), (q, &straight(q, o), None)]);
    with_volume(&t, 0.5 * r * r * a);
}

/// An ellipse with the axes 3 and 2 as a closed spline of four pieces, which starts on the
/// x axis.
fn ellipse(h: &mut Hand, z: f64) -> usize {
    let p = [
        [3.0, 0.0],
        [3.0, 2.0],
        [0.0, 2.0],
        [-3.0, 2.0],
        [-3.0, 0.0],
        [-3.0, -2.0],
        [0.0, -2.0],
        [3.0, -2.0],
    ];
    let ids: Vec<_> = p.iter().map(|p| format!("#{}", h.point([p[0], p[1], z]))).collect();
    let w = "1.,0.7071067811865476,";
    h.add(&format!(
        "(BOUNDED_CURVE()B_SPLINE_CURVE(2,({},{}),.UNSPECIFIED.,.T.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,2,2,3),(0.,1.,2.,3.,4.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({w}{w}{w}{w}1.))REPRESENTATION_ITEM(''))",
        ids.join(","), ids[0]
    ))
}

/// Edges on it that start and end anywhere, also across its start.
#[test]
fn edges_may_run_over_the_start_of_a_closed_spline() {
    let at = |a: f64| [3.0 * a.cos(), 2.0 * a.sin()];
    for from in [0.0, 0.3, 0.5 * PI, 2.0, 3.0, 4.0, 5.5] {
        let (p, q) = (at(from), at(from + PI));
        let got = with_volume(&prism(2.0, &[(p, &ellipse, None), (q, &ellipse, None)]), 12.0 * PI);
        assert_eq!(got.face_count(), 4, "{from}");
    }
    // The vertex lies 5e-7 beside the start of the spline, outside and before it.
    for p in [[3.0 + 5e-7, 0.0], [3.0, -5e-7], [3.0, 5e-7]] {
        let q = at(PI);
        let import = go(&prism(2.0, &[(p, &ellipse, None), (q, &ellipse, None)]));
        assert_eq!(import.bodies.len(), 1, "{p:?}: {:?}", import.warnings);
        assert!((volume(&import.bodies[0]) - 12.0 * PI).abs() < 1e-5, "{p:?}");
    }
}

/// A closed spline that is smooth at its start and has a corner elsewhere. An edge that
/// runs over the start and then through the corner gets a vertex there.
#[test]
fn a_corner_behind_the_start_of_a_closed_spline_is_found() {
    // The square around the unit circle, with one of its corners and three rounded ones.
    // A parabola takes away 1/6 of the unit square at its corner.
    let p = [
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [-1.0, 1.0],
        [-1.0, 0.0],
        [-1.0, -1.0],
        [0.0, -1.0],
        [1.0, -1.0],
        [1.0, 0.0],
    ];
    let c = move |h: &mut Hand, z: f64| {
        let mut p = p.map(|p| [p[0], p[1], z]).to_vec();
        // The first corner as two straight pieces.
        p.splice(1..2, [[1.0, 0.5, z], [1.0, 1.0, z], [0.5, 1.0, z]]);
        h.spline(
            "B_SPLINE_CURVE_WITH_KNOTS",
            2,
            &p,
            ",(3,2,2,2,2,3),(0.,1.,2.,3.,4.,5.),.UNSPECIFIED.",
        )
    };
    let (a, b) = ([0.0, -1.0], [0.0, 1.0]);
    let got = with_volume(&prism(1.0, &[(a, &c, None), (b, &c, None)]), 3.5);
    let corner = |p: Vec3| got.vertices().any(|(_, v)| v.p.dist(p) < 1e-9);
    assert!(corner(vec3(1.0, 1.0, 0.0)) && corner(vec3(1.0, 1.0, 1.0)));
}

#[test]
fn an_edge_against_its_spline_is_refused() {
    let (a, b) = ([0.0, 0.0], [2.0, 0.0]);
    let arch = |h: &mut Hand, z: f64| {
        h.spline("BEZIER_CURVE", 2, &[[0.0, 0.0, z], [1.0, 2.0, z], [2.0, 0.0, z]], "")
    };
    let t = prism(1.0, &[(a, &straight(a, b), None), (b, &arch, None)]);
    refused(&t, "this edge runs against its curve");
}

/// The ball in a box, whose shell the file writes with normals that point into the
/// material or away from it.
#[test]
fn a_hollow_may_be_inside_out() {
    let mut b = block(&Frame::WORLD, vec3(9.0, 9.0, 9.0));
    let ball = sphere(&Frame::WORLD.at(vec3(4.0, 4.0, 4.0)), 2.0);
    b.append(&common::inside_out(&ball));
    let t = text(&b);
    let want = 729.0 - 32.0 / 3.0 * PI;
    with_volume(&t, want);
    let line = lines(&t, "ORIENTED_CLOSED_SHELL")[0];
    let import = go(&t.replace(line, &line.replace(".F.", ".T.")));
    assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    assert!(import.warnings[0].message.contains("a shell was inside out"));
    assert!((volume(&import.bodies[0]) - want).abs() < 1e-9);
}

/// A surface model does not say which of its shells are hollows, but one shell alone can
/// only be the outside.
#[test]
fn a_surface_model_may_be_inside_out() {
    let b = block(&Frame::WORLD, vec3(1.0, 2.0, 3.0));
    for (b, warnings) in [(b.clone(), 0), (common::inside_out(&b), 1)] {
        // The writer calls a lone hollow a solid of its own.
        let t = text(&b);
        let line = lines(&t, "MANIFOLD_SOLID_BREP")[0];
        let shell = line.split(',').nth(1).unwrap().trim_end_matches(");");
        let t = t.replace(
            line,
            &format!(
                "{}=SHELL_BASED_SURFACE_MODEL('',({shell}));",
                line.split('=').next().unwrap()
            ),
        );
        let import = go(&t);
        assert_eq!(import.warnings.len(), warnings, "{:?}", import.warnings);
        assert!((volume(&import.bodies[0]) - 6.0).abs() < 1e-12);
    }
}

/// Solids in hollows of solids: a box, a hollow in it, a box in that, and so on. Then two
/// more hollows beside them.
#[test]
fn every_hollow_goes_to_the_smallest_solid_around_it() {
    let mut rng = common::Rng(3);
    let at = |x: f64, s: f64| {
        block(&Frame::WORLD.at(vec3(x, 1.0 - 0.5 * s, 1.0 - 0.5 * s)), vec3(s, s, s))
    };
    let parts = [
        (at(0.0, 100.0), 1.0),
        (at(1.0, 60.0), -1.0),
        (at(2.0, 40.0), 1.0),
        (at(3.0, 20.0), -1.0),
        (at(4.0, 10.0), 1.0),
        (at(5.0, 5.0), -1.0),
        (at(70.0, 7.0), -1.0),
        (at(30.0, 6.0), -1.0),
    ];
    let sizes: Vec<f64> = parts.iter().map(|p| p.1 * volume(&p.0)).collect();
    // The hollows of the largest, the middle and the smallest solid.
    let want =
        [sizes[0] + sizes[1] + sizes[6], sizes[2] + sizes[3] + sizes[7], sizes[4] + sizes[5]];
    for turn in 0..parts.len() {
        for pose in [Transform::IDENTITY, rng.pose()] {
            let mut b = Body::new();
            for (p, sign) in parts.iter().cycle().skip(turn).take(parts.len()) {
                b.append(&if *sign > 0.0 { p.clone() } else { common::inside_out(p) });
            }
            let import = go(&text(&b.transformed(&pose)));
            assert!(import.warnings.is_empty(), "{:?}", import.warnings);
            let k = pose.scale.powi(3);
            let mut got: Vec<f64> = import.bodies.iter().map(|b| volume(b) / k).collect();
            got.sort_by(|a, b| b.total_cmp(a));
            assert_eq!(got.len(), 3);
            for (g, w) in got.iter().zip(want) {
                assert!((g - w).abs() < 1e-7 * w, "{got:?} {want:?}");
            }
        }
    }
}

/// Every vertex of the file is up to 5e-6 beside its edges. The vertices of the body say
/// so, or the checker would not accept it.
#[test]
fn a_vertex_beside_its_edges_has_a_tolerance() {
    let t = text(&block(&Frame::WORLD, vec3(1.0, 2.0, 3.0)));
    let line = lines(&t, "VERTEX_POINT")[0];
    let id = line.split_once(",").unwrap().1.trim_end_matches(");");
    let place = t.lines().find(|l| l.starts_with(&format!("{id}="))).unwrap();
    let numbers = place.split_once(",(").unwrap().1.trim_end_matches("));");
    let x: Vec<f64> = numbers.split(',').map(|x| x.parse().unwrap()).collect();
    let new = format!("CARTESIAN_POINT('',({:?},{:?},{:?}))", x[0] + 3e-6, x[1] + 4e-6, x[2]);
    let t = more(&t.replace(line, &line.replace(id, "#9001")), &format!("#9001={new};\n"));
    let b = one(&t);
    let most = b.vertices().map(|(_, v)| v.tol).fold(0.0, f64::max);
    assert!((4.9e-6..1e-5).contains(&most), "{most}");
    assert!((volume(&b) - 6.0).abs() < 1e-4);
}

#[test]
fn a_poly_loop_with_two_corners_in_one_place_is_refused() {
    let mut h = Hand::default();
    let p =
        [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].map(|p| h.point(p));
    let l = h.add(&format!("POLY_LOOP('',(#{},#{},#{},#{}))", p[0], p[1], p[2], p[3]));
    let b = h.add(&format!("FACE_OUTER_BOUND('',#{l},.T.)"));
    let s = h.plane([0.0; 3], Z, X);
    let f = h.face(&[b], s, true);
    let solid = h.solid(&[f]);
    refused(&h.text(&[solid]), "two corners lie in the same place");
}

/// Edges on circles are whole turns or arcs, and a box says where they are.
#[test]
fn the_box_of_a_turned_circle_holds_it_closely() {
    let f = Frame::from_zx(vec3(1.0, 2.0, 3.0), vec3(0.3, -0.5, 1.0), vec3(1.0, 0.7, 0.2));
    let b = one(&text(&heartwood::primitives::cylinder(&f, 2.0, 1.0)));
    let mut n = 0;
    for (_, e) in b.edges() {
        let Geom::Circle { f, r } = &e.geom.curve else { panic!() };
        // In each direction a circle reaches as far as the sine of the angle to its axis.
        let reach = [f.z.x, f.z.y, f.z.z].map(|z| r * (1.0 - z * z).sqrt());
        let h = vec3(reach[0], reach[1], reach[2]);
        let (lo, hi): (Vec3, Vec3) = (f.o - h, f.o + h);
        assert!(e.geom.bbox.min.dist(lo) < 1e-12 && e.geom.bbox.max.dist(hi) < 1e-12);
        n += 1;
    }
    assert_eq!(n, 2);
}

/// Two boxes that touch along the edge from (1, 1, 0) to (1, 1, 1), which is in the file
/// once with four faces. Some planes have their normals inside.
#[test]
fn an_edge_with_four_faces_is_divided_whichever_way_the_planes_look() {
    let mut faces = sides([0.0; 3], [1.0; 3]);
    faces.extend(sides([1.0, 1.0, 0.0], [2.0, 2.0, 1.0]));
    for mask in [0u32, 0xFFF, 0x555, 0xAAA, 0x3F, 0xFC0, 0x924, 0x249, 0x492] {
        let mut h = Hand::default();
        let f = flat(&mut h, &faces, |k| mask >> k & 1 == 1);
        let solid = h.solid(&f);
        let b = with_volume(&h.text(&[solid]), 2.0);
        assert_eq!((b.edge_count(), b.shells().len()), (24, 2), "{mask:x}");
        for (_, e) in b.edges() {
            // Both faces of an edge belong to one box.
            let side = |i: usize| b.face_bbox(e.uses[i].face).center();
            let first = |i: usize| side(i).x + side(i).y < 2.0;
            assert_eq!(first(0), first(1), "{mask:x}");
        }
    }
}

/// A vertex in the middle of an edge is there because the file wants it.
#[test]
fn a_vertex_in_the_middle_of_an_edge_stays() {
    let mut faces = sides([0.0; 3], [2.0; 3]);
    let (a, b, m) = ([0.0; 3], [2.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    for f in &mut faces {
        for i in 0..4 {
            let ends = (f[i], f[(i + 1) % 4]);
            if ends == (a, b) || ends == (b, a) {
                f.insert(i + 1, m);
                break;
            }
        }
    }
    let mut h = Hand::default();
    let f = flat(&mut h, &faces, |_| false);
    let solid = h.solid(&f);
    let b = with_volume(&h.text(&[solid]), 8.0);
    assert_eq!((b.edge_count(), b.vertex_count()), (13, 9));
}

/// Two boxes in one surface model, both inside out. None lies in the other one, so neither
/// can be a hollow.
#[test]
fn two_shells_beside_each_other_may_be_inside_out() {
    let mut h = Hand::default();
    let mut shells = Vec::new();
    for x in [0.0, 5.0] {
        let mut faces = sides([x, 0.0, 0.0], [x + 1.0, 1.0, 1.0]);
        faces.iter_mut().for_each(|f| f.reverse());
        let f = flat(&mut h, &faces, |_| false);
        shells.push(format!("#{}", h.shell(&f)));
    }
    let solid = h.add(&format!("SHELL_BASED_SURFACE_MODEL('',({}))", shells.join(",")));
    let import = go(&h.text(&[solid]));
    assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    assert!(import.warnings[0].message.contains("inside out"), "{:?}", import.warnings);
    assert!((import.bodies.iter().map(|b| volume(b)).sum::<f64>() - 2.0).abs() < 1e-12);
}

/// A corner of a box where one edge ends at a vertex of its own, and an edge without
/// length joins that to the vertex of the other two.
#[test]
fn an_edge_without_length_joins_its_two_vertices() {
    let b = block(&Frame::WORLD, vec3(1.0, 2.0, 3.0));
    let t = text(&b);
    let line = lines(&t, "EDGE_CURVE")[0];
    let (id, args) = line.split_once("=EDGE_CURVE('',").unwrap();
    let args: Vec<&str> = args.split(',').collect();
    let vertex = t.lines().find(|l| l.starts_with(&format!("{}=", args[1]))).unwrap();
    let point = vertex.split(',').nth(1).unwrap().trim_end_matches(");");
    let mut new =
        t.replace(line, &format!("{id}=EDGE_CURVE('',{},#9001,{},.T.);", args[0], args[2]));
    let uses: Vec<&str> =
        lines(&t, "ORIENTED_EDGE").into_iter().filter(|l| l.contains(&format!(",{id},"))).collect();
    assert_eq!(uses.len(), 2);
    for u in uses {
        let use_ = u.split('=').next().unwrap();
        let fwd = u.contains(".T.");
        let l = lines(&new, "EDGE_LOOP")
            .into_iter()
            .find(|l| l.split(['(', ')', ',']).any(|x| x == use_))
            .unwrap()
            .to_owned();
        let longer = if fwd { format!("{use_},#9007") } else { format!("#9006,{use_}") };
        new = new.replace(&l, &l.replacen(use_, &longer, 1));
    }
    let new = more(
        &new,
        &format!(
            "#9001=VERTEX_POINT('',{point});\n#9002=DIRECTION('',(0.,0.,1.));\n#9003=VECTOR('',#9002,1.);\n\
         #9004=LINE('',{point},#9003);\n#9005=EDGE_CURVE('',{},#9001,#9004,.T.);\n\
         #9006=ORIENTED_EDGE('',*,*,#9005,.T.);\n#9007=ORIENTED_EDGE('',*,*,#9005,.F.);\n",
            args[1]
        ),
    );
    let got = with_volume(&new, 6.0);
    assert_eq!((got.edge_count(), got.vertex_count()), (12, 8));
}

/// The side of this solid follows two quarter circles of radius 1 that run into each other
/// without a corner, first around (1, 0) and then around (1, 2). It is one face with an
/// upright seam in the middle, whose vertices belong to nothing but the two arcs.
#[test]
fn arcs_around_two_centres_stay_two_arcs() {
    let c = [[2.0, 0.0], [1.0, 1.0], [0.0, 2.0], [-1.0, 2.0], [-1.0, 0.0]];
    let mut h = Hand::default();
    let mut layers = Vec::new();
    for z in [0.0, 1.0] {
        let v = c.map(|p| h.vertex([p[0], p[1], z]));
        let mut curves = Vec::new();
        for (o, up) in [([1.0, 0.0, z], Z), ([1.0, 2.0, z], DOWN)] {
            let f = h.frame(o, up, X);
            curves.push(h.add(&format!("CIRCLE('',#{f},1.)")));
        }
        for i in 2..5 {
            curves.push(straight(c[i], c[(i + 1) % 5])(&mut h, z));
        }
        let e: Vec<usize> = (0..5).map(|i| h.edge(v[i], v[(i + 1) % 5], curves[i])).collect();
        layers.push((v, e));
    }
    let posts: Vec<usize> = (0..5)
        .map(|i| {
            let l = h.line([c[i][0], c[i][1], 0.0], [c[i][0], c[i][1], 1.0]);
            h.edge(layers[0].0[i], layers[1].0[i], l)
        })
        .collect();
    let (low, high) = (layers[0].1.clone(), layers[1].1.clone());
    let s = 0.5f64.sqrt();
    let profile = [[2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [0.0, 1.0], [0.0, 2.0]];
    let ids: Vec<String> =
        profile.iter().map(|p| format!("#{}", h.point([p[0], p[1], 0.0]))).collect();
    let curve = h.add(&format!(
        "(BOUNDED_CURVE()B_SPLINE_CURVE(2,({}),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,3),(0.,1.,2.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,{s:?},1.,{s:?},1.))REPRESENTATION_ITEM(''))",
        ids.join(",")
    ));
    let v = h.vector(Z, 1.0);
    let wall = h.add(&format!("SURFACE_OF_LINEAR_EXTRUSION('',#{curve},#{v})"));
    // Up and down the seam between the two arcs at the bottom.
    let b = h.bound(&[
        (low[0], true),
        (posts[1], true),
        (posts[1], false),
        (low[1], true),
        (posts[2], true),
        (high[1], false),
        (high[0], false),
        (posts[0], false),
    ]);
    let mut faces = vec![h.face(&[b], wall, true)];
    for i in 2..5 {
        let j = (i + 1) % 5;
        let b = h.bound(&[(low[i], true), (posts[j], true), (high[i], false), (posts[i], false)]);
        let d = [c[j][0] - c[i][0], c[j][1] - c[i][1]];
        let p = h.plane([c[i][0], c[i][1], 0.0], [d[1], -d[0], 0.0], Z);
        faces.push(h.face(&[b], p, true));
    }
    let back: Vec<Use> = low.iter().rev().map(|&e| (e, false)).collect();
    let (b, p) = (h.bound(&back), h.plane([0.0; 3], DOWN, X));
    faces.push(h.face(&[b], p, true));
    let on: Vec<Use> = high.iter().map(|&e| (e, true)).collect();
    let (b, p) = (h.bound(&on), h.plane([0.0, 0.0, 1.0], Z, X));
    faces.push(h.face(&[b], p, true));
    let solid = h.solid(&faces);
    // What the first arc has beyond the chord, the second one lacks.
    let got = with_volume(&h.text(&[solid]), 4.0);
    assert_eq!((got.face_count(), got.edge_count(), got.vertex_count()), (6, 14, 10));
}

/// The rims of a cylinder in two arcs each, with the seam at one of the two vertices. The
/// arcs become one closed edge if they are on one circle. With the radii 2 and 2 + 5e-7
/// they are not, although both are close enough to the face.
#[test]
fn arcs_become_one_only_on_one_circle() {
    for (r, edges) in [(2.0, 2), (2.0 + 5e-7, 4)] {
        let mut h = Hand::default();
        let mut rims = Vec::new();
        for z in [0.0, 1.0] {
            let v = [2.0, -2.0].map(|x| h.vertex([x, 0.0, z]));
            let arcs = [2.0, r].map(|r| {
                let f = h.frame([0.0, 0.0, z], Z, X);
                h.add(&format!("CIRCLE('',#{f},{r:?})"))
            });
            rims.push((v, [h.edge(v[0], v[1], arcs[0]), h.edge(v[1], v[0], arcs[1])]));
        }
        let l = h.line([2.0, 0.0, 0.0], [2.0, 0.0, 1.0]);
        let seam = h.edge(rims[0].0[0], rims[1].0[0], l);
        let ([a, b], [c, d]) = (rims[0].1, rims[1].1);
        let wall =
            h.bound(&[(a, true), (b, true), (seam, true), (d, false), (c, false), (seam, false)]);
        let f = h.frame([0.0; 3], Z, X);
        let s = h.add(&format!("CYLINDRICAL_SURFACE('',#{f},2.)"));
        let mut faces = vec![h.face(&[wall], s, true)];
        let (low, p) = (h.bound(&[(b, false), (a, false)]), h.plane([0.0; 3], DOWN, X));
        faces.push(h.face(&[low], p, true));
        let (high, p) = (h.bound(&[(c, true), (d, true)]), h.plane([0.0, 0.0, 1.0], Z, X));
        faces.push(h.face(&[high], p, true));
        let solid = h.solid(&faces);
        let got = one(&h.text(&[solid]));
        assert_eq!(got.edge_count(), edges, "{r}");
        assert!((volume(&got) - 4.0 * PI).abs() < 1e-5);
    }
}

/// The seam of a cylinder, which its face has to use once in each direction.
#[test]
fn an_edge_used_twice_in_one_direction_is_no_seam() {
    let t = text(&heartwood::primitives::cylinder(&Frame::WORLD, 2.0, 1.0));
    let l = lines(&t, "LINE")[0].split('=').next().unwrap();
    let edge = lines(&t, "EDGE_CURVE").into_iter().find(|e| e.contains(&format!(",{l},"))).unwrap();
    let edge = edge.split('=').next().unwrap();
    let uses: Vec<&str> = lines(&t, "ORIENTED_EDGE")
        .into_iter()
        .filter(|u| u.contains(&format!(",{edge},")))
        .collect();
    assert_eq!(uses.len(), 2);
    let back = uses.iter().find(|u| u.contains(".F.")).unwrap();
    refused(
        &t.replace(back, &back.replace(".F.", ".T.")),
        "the edges of a loop of this face do not follow each other",
    );
}

/// A vertex 5e-8 before a corner of its spline. The corner is that vertex.
#[test]
fn a_corner_at_the_end_of_an_edge_is_its_vertex() {
    let c = [[0.0, 0.0], [2.0 - 5e-8, 0.0], [2.0, 1.0], [0.0, 1.0]];
    let bend = |h: &mut Hand, z: f64| {
        let p = [[1.0, 0.0, z], [2.0, 0.0, z], [2.0, 0.6, z], [2.0, 1.0, z]];
        let ids = p.map(|p| format!("#{}", h.point(p)));
        h.add(&format!("B_SPLINE_CURVE_WITH_KNOTS('',1,({}),.UNSPECIFIED.,.F.,.F.,(2,1,1,2),(0.,1.,2.,3.),.UNSPECIFIED.)", ids.join(",")))
    };
    let l = [0, 2, 3].map(|i| straight(c[i], c[(i + 1) % 4]));
    let got = one(&prism(
        1.0,
        &[(c[0], &l[0], None), (c[1], &bend, None), (c[2], &l[1], None), (c[3], &l[2], None)],
    ));
    assert_eq!((got.face_count(), got.vertex_count()), (6, 8));
    assert!((volume(&got) - 2.0).abs() < 1e-6);
}

/// A ball of radius 5 with two flat cuts at a distance of 4. The file says that the second
/// round edge runs against its circle, which is wrong. The disc in it is then everything
/// outside the circle, with an area of -9 pi, and the ball keeps its cap.
#[test]
fn an_edge_against_its_circle_never_gives_a_wrong_solid() {
    let b = common::cut_ball(2);
    let t = text(&b);
    let edge = lines(&t, "EDGE_CURVE")[1];
    let import = go(&t.replace(edge, &edge.replace(".T.", ".F.")));
    let right = |s: &Body| (volume(s) - volume(&b)).abs() < 1e-9 * volume(&b);
    assert!(
        import.bodies.iter().all(|s| right(s)),
        "{} instead of {}",
        volume(&import.bodies[0]),
        volume(&b)
    );
}

/// The file of a body with nothing but free-form surfaces, whose vertices are moved.
fn with_vertices_off(b: &Body, by: impl Fn(Vec3) -> Vec3) -> String {
    let t = text(b);
    let mut out = t.clone();
    for l in lines(&t, "VERTEX_POINT") {
        let id = l.split(',').nth(1).unwrap().trim_end_matches(");");
        let old = t.lines().find(|l| l.starts_with(&format!("{id}="))).unwrap();
        let x = old.split_once(",(").unwrap().1.trim_end_matches("));");
        let x: Vec<f64> = x.split(',').map(|x| x.parse().unwrap()).collect();
        let p = by(vec3(x[0], x[1], x[2]));
        out =
            out.replace(old, &format!("{id}=CARTESIAN_POINT('',({:?},{:?},{:?}));", p.x, p.y, p.z));
    }
    out
}

/// The part of a body where x and y are larger than zero, as free-form faces.
fn quarter(b: &Body) -> Body {
    let corner = block(&Frame::WORLD.at(vec3(0.0, 0.0, -9.0)), vec3(9.0, 9.0, 18.0));
    heartwood::convert::to_nurbs(&heartwood::boolean::intersect(b, &corner).unwrap()).unwrap()
}

/// A quarter of a cone with radius 2 and height 3 has the volume pi. Its tip is at
/// (0.1, 0.2, 3.3), and the vertex there is written as (0.1, 0.2, 3.30000001).
#[test]
fn a_vertex_beside_the_tip_of_a_spline_cone_does_not_change_the_solid() {
    let b = quarter(&heartwood::primitives::cone(&Frame::WORLD, 2.0, 0.0, 3.0));
    let b = b.transformed(&Transform::translate(vec3(0.1, 0.2, 0.3)));
    with_volume(&with_vertices_off(&b, |p| p), PI);
    let t = with_vertices_off(&b, |p| if p.z > 3.0 { p + Vec3::Z * 1e-8 } else { p });
    let got = one(&t);
    assert!((volume(&got) - PI).abs() < 1e-6, "{} instead of {PI}", volume(&got));
}

/// The same file with this many decimals of every point and direction.
fn with_decimals(t: &str, n: usize) -> String {
    let short = |l: &str| {
        let (head, x) = l.split_once(",(")?;
        let x = x.trim_end_matches("));").split(',');
        let x: Vec<String> = x.map(|x| format!("{:.n$}", x.parse::<f64>().unwrap())).collect();
        Some(format!("{head},({}));\n", x.join(",")))
    };
    let point = |l: &str| l.contains("=CARTESIAN_POINT(") || l.contains("=DIRECTION(");
    t.lines().map(|l| if point(l) { short(l).unwrap() } else { format!("{l}\n") }).collect()
}

/// A quarter of a ball with radius 2, turned by 0.3 about x and moved by (0.1, 0.2, 0.5).
/// The file has eight decimals. The volume is 8 pi / 3, about 8.378.
#[test]
fn a_quarter_of_a_spline_ball_with_eight_decimals_keeps_its_volume() {
    let place = Transform::translate(vec3(0.1, 0.2, 0.5));
    let place = place.after(&Transform::rotate(Vec3::ZERO, Vec3::X, 0.3));
    let t = text(&quarter(&sphere(&Frame::WORLD, 2.0)).transformed(&place));
    let want = 8.0 / 3.0 * PI;
    with_volume(&t, want);
    let got = volume(&one(&with_decimals(&t, 8)));
    assert!((got - want).abs() < 1e-5, "{got} instead of {want}");
}

/// Edges that run into the pole of a ball or the tip of a cone, whose vertices are beside
/// it by a millionth of what the test above needs.
#[test]
fn edges_end_in_the_very_pole_of_their_face() {
    let mut rng = common::Rng(15);
    let w = Frame::WORLD;
    let corner = block(&w.at(vec3(0.0, 0.0, -9.0)), vec3(9.0, 9.0, 18.0));
    let ball = sphere(&w, 2.0);
    let cone = heartwood::primitives::cone(&w, 2.0, 0.0, 3.0);
    for b in [&ball, &cone] {
        let part = quarter(b);
        let rest = heartwood::boolean::subtract(b, &corner).unwrap();
        for (b, share) in [(part, 0.25), (heartwood::convert::to_nurbs(&rest).unwrap(), 0.75)] {
            let want = share * volume(if b.face_count() == 3 { &ball } else { &cone });
            for _ in 0..12 {
                let spin = Transform::rotate(Vec3::ZERO, rng.vec(1.0), 6.0 * rng.unit());
                let c = b.transformed(&Transform::translate(rng.vec(5.0)).after(&spin));
                with_volume(&with_vertices_off(&c, |p| p + vec3(2e-10, -1e-10, 2e-10)), want);
            }
        }
    }
}

/// A box of 1 x 2 x 3. The file says of one side that its normal points the other way,
/// which its loop contradicts.
#[test]
fn a_side_with_the_wrong_normal_never_comes_back_inside_out() {
    let t = text(&block(&Frame::WORLD, vec3(1.0, 2.0, 3.0)));
    for l in lines(&t, "ADVANCED_FACE") {
        for b in go(&t.replace(l, &l.replace(".T.);", ".F.);"))).bodies {
            heartwood::audit::audit_body(&b).unwrap();
        }
    }
}

/// A block of 3 x 1 x 2 with a groove. What is left of its top is one face in the file,
/// although it is in two places. The checker of the kernel refuses that, so the solid is
/// left out, unless the caller wants it without a check.
#[test]
fn a_solid_that_does_not_pass_the_check_is_left_out() {
    let mut h = Hand::placed(None);
    let mut f = by_hand::Frame::default();
    let outline = [[0, 0], [3, 0], [3, 2], [2, 2], [2, 1], [1, 1], [1, 2], [0, 2]];
    let at = |[x, z]: [i32; 2], y: f64| [f64::from(x), y, f64::from(z)];
    let front = outline.map(|p| at(p, 0.0));
    let mut back = outline.map(|p| at(p, 1.0));
    back.reverse();
    let mut faces = vec![f.flat(&mut h, &front, false), f.flat(&mut h, &back, false)];
    let side = |i: usize| {
        let (p, q) = (outline[i], outline[(i + 1) % 8]);
        [at(q, 0.0), at(p, 0.0), at(p, 1.0), at(q, 1.0)]
    };
    for i in [0, 1, 3, 4, 5, 7] {
        faces.push(f.flat(&mut h, &side(i), false));
    }
    faces.push(f.with_hole(&mut h, &side(2), &side(6), false));
    let solid = h.solid(&faces);
    let t = h.text(&[solid]);
    let go = |check| {
        let o = heartwood_step::ReadOptions { check };
        heartwood_step::read_with(t.as_bytes(), &o).unwrap()
    };
    let (with, without) = (go(true), go(false));
    let said: Vec<_> = with.warnings.iter().map(|w| &w.message[..]).collect();
    assert!(with.bodies.is_empty());
    assert!(
        matches!(said[..], [m] if m.contains("was left out: the solid does not pass the check")),
        "{said:?}"
    );
    assert_eq!((without.bodies.len(), without.warnings.len()), (1, 0));
}

/// One number of a file is wrong, so that a free-form face reaches ten kilometres through
/// the solid and out on the other side, or a round profile runs there and back again.
/// Either gives a solid whose volume is not positive.
#[test]
fn a_wrong_number_gives_no_solid_with_a_negative_volume() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
    for (name, id, old, new, count, why) in [
        ("rational", 75, "(5.,", "(-1.E7,", 1, "its faces bound a negative volume"),
        ("loose", 673, "-9.994582209033675)", "1.E7)", 0, "its faces bound a negative volume"),
        ("turned", 151, "-1.,0.)", "-1.,1.)", 2, "the profile of this surface runs back on itself"),
    ] {
        let t = std::fs::read_to_string(format!("{folder}/{name}.step")).unwrap();
        let own = |l: &&str| {
            let rest = l.strip_prefix(&format!("#{id}"));
            rest.is_some_and(|l| l.trim_start().starts_with('='))
        };
        let line = t.lines().find(own).unwrap();
        assert_eq!(line.matches(old).count(), 1, "{line}");
        let import = go(&t.replacen(line, &line.replace(old, new), 1));
        assert_eq!(import.bodies.len(), count, "{name}");
        assert!(import.bodies.iter().all(|b| volume(b.body()) > 0.0), "{name}");
        let words: Vec<_> = import.warnings.iter().map(|w| &w.message[..]).collect();
        assert!(words.iter().any(|w| w.contains(why)), "{name}: {words:?}");
        assert_eq!(go(&t).bodies.len(), count + 1);
    }
}
