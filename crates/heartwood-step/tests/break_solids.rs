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
    let c = [[0.0, 0.0], [10.0, 0.0], [10.0, 2.0], [0.0, 2.0]];
    let edge = move |h: &mut Hand, z: f64| {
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
    };
    let wall = |h: &mut Hand| (h.plane([0.0; 3], [0.0, -1.0, 0.0], X), true);
    let l = [1, 2, 3].map(|i| straight(c[i], c[(i + 1) % 4]));
    prism(
        1.0,
        &[
            (c[0], &edge, Some(&wall)),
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
    for middle in [5.125, 5.375, 4.875, 1.125, 2.375] {
        with_volume(&bumpy(8e-3, middle), 20.0);
        for by in [0.02, 0.5] {
            refused(&bumpy(by, middle), "away from the surface of its face");
        }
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
