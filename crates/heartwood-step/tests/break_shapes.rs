//! Curves and surfaces of a file. Each test is here because a fault in the reader went
//! unnoticed without it. The report is docs/research/break-step.md.

mod by_hand;

use by_hand::*;
use heartwood::geom::{Curve as Geom, Surface};
use heartwood::mass::mass;
use heartwood::math::{Frame, vec::vec3};
use heartwood::primitives::{block, cone, cylinder, sphere, torus};
use heartwood::topo::Body;
use heartwood_step::{WriteOptions, read, write};
use std::f64::consts::PI;

type P2 = [f64; 2];

/// An arc about a point from an angle of 0, as a circle about `z` or `-z`.
fn circle(centre: P2, r: f64, up: bool) -> impl Fn(&mut Hand, f64) -> usize {
    move |h, z| {
        let f = h.frame([centre[0], centre[1], z], if up { Z } else { DOWN }, X);
        h.add(&format!("CIRCLE('',#{f},{r:?})"))
    }
}

/// The same curve against its basis.
fn against<'a>(c: &'a dyn Fn(&mut Hand, f64) -> usize) -> impl Fn(&mut Hand, f64) -> usize + 'a {
    move |h, z| {
        let c = c(h, z);
        h.add(&format!(
            "TRIMMED_CURVE('',#{c},(PARAMETER_VALUE(1.)),(PARAMETER_VALUE(0.)),.F.,.PARAMETER.)"
        ))
    }
}

fn planes(b: &Body) -> usize {
    b.faces().filter(|f| matches!(f.1.surface, Surface::Plane(_))).count()
}

/// Half a disc of radius 2, whose arc is a trimmed curve against a circle that turns the
/// other way, and whose straight side runs against its line.
#[test]
fn a_trimmed_curve_may_run_against_its_basis() {
    let (a, b) = ([-2.0, 0.0], [2.0, 0.0]);
    let (arc, line) = (circle([0.0; 2], 2.0, false), straight(b, a));
    let got = with_volume(
        &prism(3.0, &[(a, &against(&line), None), (b, &against(&arc), None)]),
        6.0 * PI,
    );
    assert_eq!(planes(&got), 3);
    // A spline: the area under y = 4 x (1 - x) from 0 to 1 is 2/3.
    let (a, b) = ([1.0, 0.0], [0.0, 0.0]);
    let arch = |h: &mut Hand, z: f64| {
        h.spline("BEZIER_CURVE", 2, &[[0.0, 0.0, z], [0.5, 2.0, z], [1.0, 0.0, z]], "")
    };
    with_volume(&prism(3.0, &[(b, &straight(b, a), None), (a, &against(&arch), None)]), 2.0);
}

/// The normal of an extruded curve is along the curve times the way it moves.
#[test]
fn a_circle_that_moves_against_its_axis_has_its_normal_inside() {
    let (a, b) = ([-2.0, 0.0], [2.0, 0.0]);
    let arc = circle([0.0; 2], 2.0, true);
    let wall = |h: &mut Hand| {
        let (c, v) = (circle([0.0; 2], 2.0, false)(h, 0.0), h.vector(Z, 1.0));
        (h.add(&format!("SURFACE_OF_LINEAR_EXTRUSION('',#{c},#{v})")), false)
    };
    let half = |wall: Wall| prism(3.0, &[(a, &straight(a, b), None), (b, &arc, Some(wall))]);
    with_volume(&half(&wall), 6.0 * PI);
    // A vector of negative length points the other way.
    let wall = |h: &mut Hand| {
        let (c, v) = (circle([0.0; 2], 2.0, true)(h, 0.0), h.vector(DOWN, -1.0));
        (h.add(&format!("SURFACE_OF_LINEAR_EXTRUSION('',#{c},#{v})")), true)
    };
    with_volume(&half(&wall), 6.0 * PI);
}

#[test]
fn directions_of_nearly_unit_length_become_unit_vectors() {
    let c = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]];
    let lines = [0, 1, 2, 3].map(|i| straight(c[i], c[(i + 1) % 4]));
    let pieces = [0, 1, 2, 3].map(|i| (c[i], &lines[i] as Curve, None));
    let t = prism(3.0, &pieces);
    let long = t.replace("DIRECTION('',(0.0,0.0,1.0))", "DIRECTION('',(0.0,0.0,1.0005))");
    assert_ne!(t, long);
    for (_, e) in with_volume(&long, 6.0).edges() {
        let Geom::Line { d, .. } = &e.geom.curve else { panic!() };
        assert!((d.norm() - 1.0).abs() < 1e-15, "{d:?}");
    }
}

#[test]
fn an_ellipse_with_equal_axes_is_a_circle() {
    let (a, b) = ([-2.0, 0.0], [2.0, 0.0]);
    let arc = |h: &mut Hand, z: f64| {
        let f = h.frame([0.0, 0.0, z], Z, X);
        h.add(&format!("ELLIPSE('',#{f},2.,2.)"))
    };
    let got = with_volume(&prism(3.0, &[(a, &straight(a, b), None), (b, &arc, None)]), 6.0 * PI);
    assert!(got.faces().any(|f| matches!(f.1.surface, Surface::Cylinder { .. })));
}

/// The side of this block has a bend of 1e-4 mm in its middle, far more than the
/// rounding of a file. The third point is written twice.
#[test]
fn a_polyline_keeps_its_bends() {
    let c = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]];
    for (bend, faces) in [(1e-4, 7), (0.0, 6)] {
        let side = move |h: &mut Hand, z: f64| {
            let points = [[2.0, 1.0, z], [1.0, 1.0 + bend, z], [1.0, 1.0 + bend, z], [0.0, 1.0, z]];
            let ids = points.map(|p| h.point(p)).map(|i| format!("#{i}"));
            h.add(&format!("POLYLINE('',({}))", ids.join(",")))
        };
        let lines = [straight(c[0], c[1]), straight(c[1], c[2]), straight(c[3], c[0])];
        let t = prism(
            3.0,
            &[
                (c[0], &lines[0], None),
                (c[1], &lines[1], None),
                (c[2], &side, None),
                (c[3], &lines[2], None),
            ],
        );
        let got = with_volume(&t, 3.0 * (2.0 + bend));
        assert_eq!(got.face_count(), faces, "{bend}");
    }
}

/// Two arches in one Bezier curve of two pieces. Each is y = 4 x (1 - x) beside its own
/// start, and the corner between them gives the wall an edge.
#[test]
fn a_bezier_curve_may_have_many_pieces() {
    let points = [[2.0, 0.0], [1.5, 2.0], [1.0, 0.0], [0.5, 2.0], [0.0, 0.0]];
    let arches =
        |h: &mut Hand, z: f64| h.spline("BEZIER_CURVE", 2, &points.map(|p| [p[0], p[1], z]), "");
    let (a, b) = ([0.0, 0.0], [2.0, 0.0]);
    // The arches would touch the line in the middle, so the solid reaches below.
    let c = [[0.0, -1.0], [2.0, -1.0]];
    let lines = [straight(a, c[0]), straight(c[0], c[1]), straight(c[1], b)];
    let t = prism(
        1.0,
        &[
            (a, &lines[0], None),
            (c[0], &lines[1], None),
            (c[1], &lines[2], None),
            (b, &arches, None),
        ],
    );
    assert_eq!(with_volume(&t, 2.0 + 4.0 / 3.0).face_count(), 7);
}

/// Conics that move upwards. The area between y = x^2 / 4 and y = 1 is 8/3. That between
/// the branch x = sqrt(1 + y^2) and the line x = sqrt(2) is sqrt(2) - asinh(1).
#[test]
fn extruded_conics_reach_as_far_as_their_face() {
    let (a, b) = ([-2.0, 1.0], [2.0, 1.0]);
    // A parabola opens along the x axis of its frame.
    let parabola = |h: &mut Hand, z: f64| {
        let f = h.frame([0.0, 0.0, z], DOWN, Y);
        h.add(&format!("PARABOLA('',#{f},1.)"))
    };
    with_volume(&prism(3.0, &[(a, &parabola, None), (b, &straight(b, a), None)]), 8.0);
    let s = 2.0f64.sqrt();
    for (y, k) in [(1.0f64, 1.0f64), (2.0, 0.5)] {
        // The axes are 1 and 1, and then 1 and 2.
        let (a, b) = ([s, y], [s, -y]);
        let branch = move |h: &mut Hand, z: f64| {
            let f = h.frame([0.0, 0.0, z], DOWN, X);
            h.add(&format!("HYPERBOLA('',#{f},1.,{:?})", 1.0 / k))
        };
        let want = 3.0 * (s - 1.0f64.asinh()) / k;
        with_volume(&prism(3.0, &[(a, &branch, None), (b, &straight(b, a), None)]), want);
    }
    // Pieces that do not contain the vertex of the conic. From x = 1 to x = 3 the parabola
    // lies up to 1/4 below its chord, and the area between them is 2^3/24.
    let (a, b) = ([1.0, 0.25], [3.0, 2.25]);
    with_volume(&prism(3.0, &[(a, &parabola, None), (b, &straight(b, a), None)]), 1.0);
    let branch = |h: &mut Hand, z: f64| {
        let f = h.frame([0.0, 0.0, z], DOWN, X);
        h.add(&format!("HYPERBOLA('',#{f},1.,1.)"))
    };
    // Twice the integral of sqrt(1 + y^2).
    let whole = |y: f64| y * (1.0 + y * y).sqrt() + y.asinh();
    let (a, b) = ([5.0f64.sqrt(), 2.0], [s, 1.0]);
    let want = 1.5 * (a[0] + b[0] - whole(2.0) + whole(1.0));
    with_volume(&prism(3.0, &[(a, &branch, None), (b, &straight(b, a), None)]), want);
}

fn line_3(a: [f64; 3], b: [f64; 3]) -> impl Fn(&mut Hand) -> usize {
    move |h| h.line(a, b)
}

/// A line that passes the axis at a distance of 0.005 makes a hyperboloid and no cone.
/// With x = 1 - z / 2 the square of its radius is x^2 + 0.005^2.
#[test]
fn a_line_beside_the_axis_makes_no_cone() {
    let y = 0.005;
    let (a, b) = ([1.0, y, 0.0], [0.5, y, 1.0]);
    let (low, high) = ([0.0; 3], [0.0, 0.0, 1.0]);
    let r = |p: [f64; 3]| [(p[0] * p[0] + y * y).sqrt(), 0.0, p[2]];
    let t = turned(&[
        (low, &line_3(low, r(a)), true),
        (a, &line_3(a, b), true),
        (b, &line_3(r(b), high), true),
    ]);
    with_volume(&t, PI * (7.0 / 12.0 + y * y));
}

/// A circle in the plane y = 1/2 that turns about the z axis. For each height the square
/// of the distance is larger by 1/4 than for the circle in the plane y = 0, outside and
/// inside. So the volume is that of a torus, 2 pi^2 R r^2, but no torus has this shape.
#[test]
fn a_circle_beside_the_plane_of_the_axis_makes_no_torus() {
    let (a, b) = ([4.0, 0.5, 0.0], [2.0, 0.5, 0.0]);
    let arc = |from: f64, to: f64| {
        // Half a circle as a spline of its own, because a face needs all of the profile.
        move |h: &mut Hand| {
            let p = |x: f64, z: f64| [3.0 + x, 0.5, z];
            let (c, s) = (to, from);
            let ids = [p(s, 0.0), p(s, s), p(0.0, s), p(c, s), p(c, 0.0)].map(|q| h.point(q));
            let ids = ids.map(|i| format!("#{i}")).join(",");
            h.add(&format!(
                "(BOUNDED_CURVE()B_SPLINE_CURVE(2,({ids}),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,3),(0.,1.,2.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,0.7071067811865476,1.,0.7071067811865476,1.))REPRESENTATION_ITEM(''))"
            ))
        }
    };
    with_volume(&turned(&[(a, &arc(1.0, -1.0), true), (b, &arc(-1.0, 1.0), true)]), 6.0 * PI * PI);
}

/// The solid under the turned parabola z = 4 - r^2 / 4 has half the volume of the
/// cylinder around it. Between the turned hyperbola z = sqrt(1 + r^2 / b^2) and the plane
/// z = 2 lie b^2 pi times the integral of z^2 - 1, which is 4/3.
#[test]
fn turned_conics_reach_as_far_as_their_face() {
    let parabola = |h: &mut Hand| {
        let f = h.frame([0.0, 0.0, 4.0], Y, DOWN);
        h.add(&format!("PARABOLA('',#{f},1.)"))
    };
    let (rim, low) = ([4.0, 0.0, 0.0], [0.0; 3]);
    // It covers its surface twice. The reader takes the half behind the tip, which runs
    // away from the tip.
    with_volume(&turned(&[(rim, &parabola, false), (low, &line_3(low, rim), true)]), 32.0 * PI);
    for b in [1.0, 2.0] {
        let hyperbola = move |h: &mut Hand| {
            let f = h.frame([0.0; 3], [0.0, -1.0, 0.0], Z);
            h.add(&format!("HYPERBOLA('',#{f},1.,{b:?})"))
        };
        let (tip, rim, top) = ([0.0, 0.0, 1.0], [b * 3.0f64.sqrt(), 0.0, 2.0], [0.0, 0.0, 2.0]);
        let t = turned(&[(tip, &hyperbola, true), (rim, &line_3(rim, top), true)]);
        with_volume(&t, 4.0 / 3.0 * PI * b * b);
    }
}

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &WriteOptions::default(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

/// Puts new instances in place of the first one with a name. `new` gets the placement
/// and the other arguments of the old one, and gives the text of the surface and of
/// instances that it needs.
fn swap(t: &str, name: &str, new: impl Fn(&str, &[&str]) -> (String, String)) -> String {
    let line = t.lines().find(|l| l.contains(&format!("={name}("))).unwrap();
    let (id, rest) = line.split_once('=').unwrap();
    let args: Vec<&str> =
        rest.split_once('(').unwrap().1.trim_end_matches(");").split(',').collect();
    let (surface, more) = new(args[1], &args[2..]);
    t.replace(line, &format!("{id}={surface};"))
        .replace("ENDSEC;\nEND-ISO", &format!("{more}ENDSEC;\nEND-ISO"))
}

/// Every exact surface as the offset by 1/2 of a smaller one, and then of one whose
/// normal points the other way.
#[test]
fn offsets_of_exact_surfaces_are_as_large_as_they_say() {
    // Along the normal by 1/2.
    let offset =
        |base: String| ("OFFSET_SURFACE('',#9000,0.5,.F.)".to_string(), format!("#9000={base};\n"));
    let w = Frame::WORLD;
    let same = |name: &str, b: &Body, t: String| {
        let got = with_volume(&t, mass(b).volume);
        assert_eq!(got.face_count(), b.face_count(), "{name}");
    };
    let b = cylinder(&w, 2.0, 5.0);
    same(
        "cylinder",
        &b,
        swap(&text(&b), "CYLINDRICAL_SURFACE", |f, _| {
            offset(format!("CYLINDRICAL_SURFACE('',{f},1.5)"))
        }),
    );
    let b = sphere(&w, 2.0);
    same(
        "sphere",
        &b,
        swap(&text(&b), "SPHERICAL_SURFACE", |f, _| {
            offset(format!("SPHERICAL_SURFACE('',{f},1.5)"))
        }),
    );
    let b = torus(&w, 5.0, 2.0);
    same(
        "torus",
        &b,
        swap(&text(&b), "TOROIDAL_SURFACE", |f, _| {
            offset(format!("TOROIDAL_SURFACE('',{f},5.,1.5)"))
        }),
    );
    // A cone of slope 3 to 4: the sine of its half angle is 0.6 and the cosine 0.8. The
    // smaller one is 0.5 * 0.6 higher and 0.5 * 0.8 thinner.
    let b = cone(&w, 2.0, 5.0, 4.0);
    let t = swap(&text(&b), "CONICAL_SURFACE", |_, a| {
        let (s, more) = offset(format!("CONICAL_SURFACE('',#9001,1.6,{})", a[1]));
        (
            s,
            more + "#9001=AXIS2_PLACEMENT_3D('',#9002,$,$);\n#9002=CARTESIAN_POINT('',(0.,0.,0.3));\n",
        )
    });
    same("cone", &b, t);
    // Each side of a block in turn.
    let b = block(&w, vec3(1.0, 2.0, 3.0));
    let t = text(&b);
    let mut n = 0;
    for line in t.lines().filter(|l| l.contains("=PLANE(")) {
        let (id, rest) = line.split_once('=').unwrap();
        let frame = rest.trim_start_matches("PLANE('',").trim_end_matches(");");
        let place = t.lines().find(|l| l.starts_with(&format!("{frame}="))).unwrap();
        let args: Vec<&str> = place.trim_end_matches(");").split(',').collect();
        let numbers = |id: &str| -> Vec<f64> {
            let l = t.lines().find(|l| l.starts_with(&format!("{id}="))).unwrap();
            let l = l.split_once(",(").unwrap().1.trim_end_matches("));");
            l.split(',').map(|x| x.parse().unwrap()).collect()
        };
        let (o, z) = (numbers(args[1]), numbers(args[2]));
        let p: Vec<String> = (0..3).map(|i| format!("{:?}", o[i] - 0.5 * z[i])).collect();
        let new = format!(
            "{id}=OFFSET_SURFACE('',#9000,0.5,.F.);\n#9000=PLANE('',#9001);\n#9001=AXIS2_PLACEMENT_3D('',#9002,{},{});\n#9002=CARTESIAN_POINT('',({}));",
            args[2],
            args[3],
            p.join(",")
        );
        same("plane", &b, t.replace(line, &new));
        n += 1;
    }
    assert_eq!(n, 6);
}

/// The base is a circle of radius 3/2 that moves against its axis, so its normal points
/// inwards and an offset by -1/2 makes it larger.
#[test]
fn an_offset_goes_along_the_normal_that_the_file_means() {
    let (a, b) = ([-2.0, 0.0], [2.0, 0.0]);
    let arc = circle([0.0; 2], 2.0, true);
    let half = |by: f64| {
        let wall = move |h: &mut Hand| {
            let (c, v) = (circle([0.0; 2], 1.5, false)(h, 0.0), h.vector(Z, 1.0));
            let s = h.add(&format!("SURFACE_OF_LINEAR_EXTRUSION('',#{c},#{v})"));
            (h.add(&format!("OFFSET_SURFACE('',#{s},{by:?},.F.)")), false)
        };
        prism(3.0, &[(a, &straight(a, b), None), (b, &arc, Some(&wall))])
    };
    with_volume(&half(-0.5), 6.0 * PI);
    // More than the radius.
    refused(&half(1.5), "turns the surface inside out");
}

#[test]
fn surfaces_that_make_no_sense_are_refused_by_name() {
    let w = Frame::WORLD;
    let none = String::new;
    let (ring, rod, tip) =
        (text(&torus(&w, 2.0, 1.0)), text(&cylinder(&w, 2.0, 5.0)), text(&cone(&w, 2.0, 1.0, 1.0)));
    let torus = |r: &str| {
        swap(&ring, "TOROIDAL_SURFACE", |f, _| (format!("TOROIDAL_SURFACE('',{f},2.,{r})"), none()))
    };
    refused(&torus("0."), "a size of 0 mm is out of range");
    // The tube may be wider than the ring. What it bounds is an apple.
    let (big, r) = (2.0f64, 2.5f64);
    let half = (r * r - big * big).sqrt();
    let turned = PI * big * r * r * (PI + 2.0 * (big / half).atan());
    with_volume(&torus("2.5"), turned + 2.0 / 3.0 * PI * (2.0 * r * r + big * big) * half);
    let cylinder = |r: &str| {
        swap(&rod, "CYLINDRICAL_SURFACE", |f, _| {
            (format!("CYLINDRICAL_SURFACE('',{f},{r})"), none())
        })
    };
    refused(&cylinder("0."), "a size of 0 mm is out of range");
    refused(&cylinder("-2."), "a size of -2 mm is out of range");
    for angle in ["0.", "1.5707963267948966", "3."] {
        let t = swap(&tip, "CONICAL_SURFACE", |f, _| {
            (format!("CONICAL_SURFACE('',{f},2.,{angle})"), none())
        });
        refused(&t, "impossible size of a cone");
    }
    let swept = |s: &str| {
        let more = "#9001=CARTESIAN_POINT('',(0.,0.,0.));\n#9002=DIRECTION('',(0.,0.,1.));\n#9003=DIRECTION('',(1.,0.,0.));\n\
                    #9004=AXIS2_PLACEMENT_3D('',#9001,#9002,#9003);\n#9005=CIRCLE('',#9004,2.);\n#9006=VECTOR('',#9003,1.);\n\
                    #9007=VECTOR('',#9002,1.);\n#9008=LINE('',#9001,#9007);\n#9009=AXIS1_PLACEMENT('',#9001,#9002);\n";
        swap(&rod, "CYLINDRICAL_SURFACE", |_, _| (s.to_string(), more.to_string()))
    };
    refused(
        &swept("SURFACE_OF_LINEAR_EXTRUSION('',#9005,#9006)"),
        "a flat curve extruded within its own plane",
    );
    refused(&swept("SURFACE_OF_LINEAR_EXTRUSION('',#9008,#9007)"), "a line extruded along itself");
    refused(&swept("SURFACE_OF_REVOLUTION('',#9008,#9009)"), "a line turned about itself");
}

/// The tube of this ring ends 0.0005 before the axis.
#[test]
fn a_ring_with_a_narrow_hole_keeps_it() {
    let t = text(&torus(&Frame::WORLD, 2.0, 1.0));
    let t = swap(&t, "TOROIDAL_SURFACE", |f, _| {
        (format!("TOROIDAL_SURFACE('',{f},2.,1.9995)"), String::new())
    });
    let got = &read(t.as_bytes()).unwrap().bodies[0];
    let Some(Surface::Torus { minor, .. }) = got.faces().next().map(|f| f.1.surface.clone()) else {
        panic!()
    };
    assert_eq!(minor, 1.9995);
}

/// Curves that refer to each other in a circle.
#[test]
fn a_curve_that_refers_to_itself_is_named() {
    let mut h = Hand::default();
    let v = h.vertex([0.0; 3]);
    let s = h.next();
    h.add(&format!("SURFACE_CURVE('',#{s},(),.CURVE_3D.)"));
    let e = h.edge(v, v, s);
    let (b, p) = (h.bound(&[(e, true)]), h.plane([0.0; 3], Z, X));
    let f = h.face(&[b], p, true);
    let solid = h.solid(&[f]);
    refused(&h.text(&[solid]), "this curve refers to itself");
}

/// An ellipse with the axes 3 along x and 2 along z around (1/2, 0, 0), as a closed
/// spline. It starts on the right or on the left and runs upwards there.
fn beside_the_axis(right: bool) -> impl Fn(&mut Hand) -> usize {
    move |h| {
        let e = if right { 3.0 } else { -3.0 };
        let p = [
            (e, 0.0),
            (e, 2.0),
            (0.0, 2.0),
            (-e, 2.0),
            (-e, 0.0),
            (-e, -2.0),
            (0.0, -2.0),
            (e, -2.0),
        ];
        let ids = p.map(|(x, z)| format!("#{}", h.point([0.5 + x, 0.0, z])));
        let w = "1.,0.7071067811865476,".repeat(4);
        h.add(&format!(
            "(BOUNDED_CURVE()B_SPLINE_CURVE(2,({},{}),.UNSPECIFIED.,.T.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,2,2,3),(0.,1.,2.,3.,4.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({w}1.))REPRESENTATION_ITEM(''))",
            ids.join(","), ids[0]
        ))
    }
}

/// The volume of what such an ellipse sweeps out between the angles -t and t, when it
/// turns about the z axis: pi times the integral of x^2 dz.
fn swept(t: f64) -> f64 {
    let (s, c) = t.sin_cos();
    let (one, two, three) = (2.0 * s, t + s * c, 2.0 * (s - s * s * s / 3.0));
    2.0 * PI * (0.25 * one + 3.0 * two + 9.0 * three)
}

/// The ellipse meets the axis where the cosine is -1/6, and turning it makes a round
/// solid with a smaller one inside. The face is the one where the ellipse starts.
#[test]
fn a_profile_across_the_axis_gives_the_part_where_it_starts() {
    let meets = (-1.0f64 / 6.0).acos();
    let top = 2.0 * meets.sin();
    let outer = swept(meets);
    let inner = outer - swept(PI);
    let axis = [0.0, 0.0, -top];
    with_volume(&turned(&[(axis, &beside_the_axis(true), true)]), outer);
    with_volume(&turned(&[(axis, &beside_the_axis(false), true)]), inner);
    // With a flat cut at z = 0 an edge says which part it is, wherever the ellipse starts.
    // The rims are at 3.5 and 2.5.
    for right in [true, false] {
        let low = [0.0; 3];
        for (r, half) in [(3.5, 0.5 * outer), (2.5, 0.5 * inner)] {
            let rim = [r, 0.0, 0.0];
            let c = beside_the_axis(right);
            // Where the normal points depends on the way in which the ellipse passes. The
            // reader turns the shell if it has to, and says so.
            let t = turned(&[(low, &line_3(low, rim), true), (rim, &c, true)]);
            let import = read(t.as_bytes()).unwrap();
            assert_eq!(import.bodies.len(), 1, "{:?}", import.warnings);
            let got = mass(&import.bodies[0]).volume;
            assert!((got - half).abs() < 1e-8 * half, "{right} {r}: {got} instead of {half}");
        }
    }
}

/// A round dome with radius and height 2, or `size` times that, whose profile ends beside the axis by `by`.
/// Under x = 2 (1 - t^2) and z = 4 t - 2 t^2 lies pi times the integral of x^2 dz, which
/// is 16 pi (1 - 1/2 - 2/3 + 1/2 + 1/5 - 1/6).
fn dome(by: f64, size: f64) -> (Body, f64) {
    let r = 2.0 * size;
    let c = move |h: &mut Hand| {
        h.spline("BEZIER_CURVE", 2, &[[r, 0.0, 0.0], [r, 0.0, r], [by, 0.0, r]], "")
    };
    let (low, rim) = ([0.0; 3], [r, 0.0, 0.0]);
    let t = turned(&[(rim, &c, true), (low, &line_3(low, rim), true)]);
    let mut import = read(t.as_bytes()).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    (
        import.bodies.remove(0).body().clone(),
        size.powi(3) * 16.0 * PI * (1.0 - 0.5 - 2.0 / 3.0 + 0.5 + 0.2 - 1.0 / 6.0),
    )
}

/// 4e-8 mm is rounding, and so are 2e-5 mm on a dome that is 40 m wide.
#[test]
fn a_dome_closes_although_its_profile_ends_beside_the_axis() {
    for (by, size) in [(0.0, 1.0), (4e-8, 1.0), (-4e-8, 1.0), (2e-5, 1e4), (-2e-5, 1e4)] {
        let (b, want) = dome(by, size);
        let got = mass(&b).volume;
        assert!((got / want - 1.0).abs() < 1e-7, "{by}: {got} instead of {want}");
    }
}

/// The place (0.6, 0.8, 0.001) is inside of the dome, a little above its flat side.
#[test]
#[ignore = "the audit calls a sound body wrong: the winding here is 0.954 and not 1. The \
            integral of the solid angle in audit.rs:135 (fan) or 153 (solid_angle) misses a \
            narrow peak where the rim of the dome passes close to the plane of the point"]
fn the_audit_accepts_a_dome() {
    let (b, _) = dome(0.0, 1.0);
    let w = heartwood::audit::winding(&b, vec3(0.6, 0.8, 0.001));
    assert!((w - 1.0).abs() < 1e-6, "{w}");
    heartwood::audit::audit_body(&b).unwrap();
}
