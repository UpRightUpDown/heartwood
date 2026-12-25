//! Files from OpenCASCADE (made by `tools/make_data.py`), and variants of
//! files that only a text editor can make.

mod common;

use common::*;
use heartwood::Body;
use heartwood::geom::{Curve, Surface};
use heartwood::math::{Aabb, Frame};
use heartwood::math::vec::vec3;
use heartwood::primitives::*;
use heartwood_step::{ErrorKind, Import, WriteOptions, read, write};

fn data(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/{name}.step", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn load(name: &str) -> Import {
    let import = read(&data(name)).unwrap();
    assert!(import.warnings.is_empty(), "{name}: {:?}", import.warnings);
    import
}

/// Faces, edges, vertices, rings.
fn counts(b: &Body) -> [usize; 4] {
    let rings = b.edges().filter(|e| e.1.is_ring()).count();
    [b.face_count(), b.edge_count(), b.vertex_count(), rings]
}

/// Box from the vertices, points along the edges and extreme points of faces.
fn tight_box(b: &Body) -> Aabb {
    let mut out = Aabb::EMPTY;
    for (_, e) in b.edges() {
        let n = 2000;
        for i in 0..=n {
            let t = e.geom.t0 + (e.geom.t1 - e.geom.t0) * i as f64 / n as f64;
            out.add(e.geom.curve.eval(t));
        }
    }
    for (id, f) in b.faces() {
        f.surface.extreme_points(|p| {
            if b.chart(id).contains(p) {
                out.add(p);
            }
        });
    }
    out
}

#[test]
fn solids_have_the_faces_and_the_size_that_opencascade_measures() {
    let list = String::from_utf8(data_text("expected.txt")).unwrap();
    assert!(list.lines().count() >= 7);
    for line in list.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        let import = load(w[0]);
        let solids: usize = w[1].parse().unwrap();
        assert_eq!(import.bodies.len(), solids.max(1), "{line}");
        let faces: usize = import.bodies.iter().map(|b| b.face_count()).sum();
        assert_eq!(faces, w[2].parse::<usize>().unwrap(), "{line}");
        let n: Vec<f64> = w[4..].iter().map(|x| x.parse().unwrap()).collect();
        let bb = import
            .bodies
            .iter()
            .fold(Aabb::EMPTY, |a, b| a.union(tight_box(b)));
        let off = bb
            .min
            .dist(vec3(n[0], n[1], n[2]))
            .max(bb.max.dist(vec3(n[3], n[4], n[5])));
        assert!(off < 2e-5 * bb.diagonal(), "{line}: {bb:?}");
    }
}

fn data_text(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn seams_and_poles_are_gone() {
    for file in ["primitives", "primitives_pcurves"] {
        let got: Vec<_> = load(file).bodies.iter().map(|b| counts(b)).collect();
        // Cylinder, frustum, cone up, cone down, sphere, torus.
        let want = [
            [3, 2, 0, 2],
            [3, 2, 0, 2],
            [2, 1, 0, 1],
            [2, 1, 0, 1],
            [1, 0, 0, 0],
            [1, 0, 0, 0],
        ];
        assert_eq!(got, want, "{file}");
    }
    // Six flats, twelve quarter tubes, eight corners and a round hole.
    assert_eq!(counts(&load("rounded_block").bodies[0]), [27, 50, 24, 2]);
    assert_eq!(counts(&load("hollow_block").bodies[0]), [7, 12, 8, 0]);
    // The ball touches no edge of the box: six flat circles.
    assert_eq!(counts(&load("ball_in_a_box").bodies[0]), [7, 6, 0, 6]);
}

#[test]
fn approximated_edges_become_exact_intersections() {
    let import = load("crossed_cylinders");
    let b = &import.bodies[0];
    let sections = b
        .edges()
        .filter(|e| matches!(e.1.geom.curve, Curve::Section(_)))
        .count();
    assert!(sections >= 2);
    for (_, e) in b.edges() {
        for u in &e.uses {
            for k in 0..50 {
                let t = e.geom.t0 + (e.geom.t1 - e.geom.t0) * k as f64 / 50.0;
                assert!(b.face(u.face).surface.dist(e.geom.curve.eval(t)).abs() < 1e-11);
            }
        }
    }
}

#[test]
fn an_imported_file_can_be_written_and_read_again() {
    for name in [
        "primitives",
        "rounded_block",
        "crossed_cylinders",
        "hollow_block",
        "ball_in_a_box",
        "assembly",
    ] {
        let first = load(name);
        let bodies: Vec<&Body> = first.bodies.iter().map(|b| &**b).collect();
        let mut file = Vec::new();
        assert!(
            write(&bodies, &WriteOptions::default(), &mut file)
                .unwrap()
                .is_empty()
        );
        let second = read(&file).unwrap();
        assert!(second.warnings.is_empty(), "{name}: {:?}", second.warnings);
        for (a, b) in first.bodies.iter().zip(&second.bodies) {
            same(a, b, 1e-7).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}

#[test]
fn an_assembly_places_every_copy() {
    let import = load("assembly");
    assert_eq!(import.bodies.len(), 3);
    let boxes: Vec<Aabb> = import.bodies.iter().map(|b| tight_box(b)).collect();
    let at = |lo, hi| {
        boxes
            .iter()
            .any(|b| b.min.dist(lo) < 1e-3 && b.max.dist(hi) < 1e-3)
    };
    assert!(at(vec3(0.0, 0.0, 0.0), vec3(30.0, 20.0, 10.0)));
    assert!(at(vec3(-1.0, 0.0, 10.0), vec3(7.0, 8.0, 21.0)));
}

// Files made by changing the text of others.

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &WriteOptions::default(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn one(text: &str) -> Body {
    let mut import = read(text.as_bytes()).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    assert_eq!(import.bodies.len(), 1);
    import.bodies.remove(0).body().clone()
}

const MM: &str = "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))";

#[test]
fn units_of_length_and_angle() {
    let b = cone(&heartwood::math::Frame::WORLD, 3.0, 1.0, 4.0);
    let t = text(&b);
    let half = (0.5f64).atan();
    let degrees = t
        .replace("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))",
            "(CONVERSION_BASED_UNIT('DEGREE',#9001)NAMED_UNIT(#9003)PLANE_ANGLE_UNIT())")
        .replace("ENDSEC;\nEND-ISO", "#9001=PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE(0.017453292519943295),#9002);\n#9002=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));\nENDSEC;\nEND-ISO");
    // The half angle is the only number written with all its digits.
    let digits = t
        .split("CONICAL_SURFACE(")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap();
    let digits = digits.rsplit(',').next().unwrap();
    assert!((digits.parse::<f64>().unwrap() - half).abs() < 1e-12);
    let degrees = degrees.replace(digits, &format!("{:?}", half.to_degrees()));
    same(&b, &one(&degrees), 1e-7).unwrap();

    let grown = |s: f64| b.transformed(&heartwood::math::Transform::scale(vec3(0.0, 0.0, 0.0), s));
    same(
        &grown(1000.0),
        &one(&t.replace(".MILLI.,.METRE.", "$,.METRE.")),
        1e-6,
    )
    .unwrap();
    let inch = t.replace(MM, "(CONVERSION_BASED_UNIT('INCH',#9001)LENGTH_UNIT()NAMED_UNIT(*))").replace(
        "ENDSEC;\nEND-ISO",
        &format!("#9001=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#9002);\n#9002={MM};\nENDSEC;\nEND-ISO"),
    );
    same(&grown(25.4), &one(&inch), 1e-6).unwrap();
}

/// Replaces the instance that starts with `name` by other text.
fn swap(t: &str, name: &str, with: impl Fn(&[&str]) -> String) -> String {
    let at = t.find(name).unwrap() + name.len();
    let end = at + t[at..].find(");").unwrap();
    let args: Vec<&str> = t[at..end].split(',').collect();
    format!("{}{}{}", &t[..at - name.len()], with(&args), &t[end + 1..])
}

#[test]
fn swept_surfaces_become_analytic() {
    let f = heartwood::math::Frame::from_z(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.2, 1.0));
    let more =
        |t: String, s: &str| t.replace("ENDSEC;\nEND-ISO", &format!("{s}\nENDSEC;\nEND-ISO"));
    let b = cylinder(&f, 2.0, 5.0);
    let t = swap(&text(&b), "CYLINDRICAL_SURFACE(", |a| {
        format!(
            "SURFACE_OF_LINEAR_EXTRUSION('',#{},#9002)",
            if a[2] == "2." { "9001" } else { "0" }
        )
    });
    let frame = t
        .split("CIRCLE('',")
        .nth(1)
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .to_string();
    let z = t
        .split(&format!("{frame}=AXIS2_PLACEMENT_3D('',"))
        .nth(1)
        .unwrap()
        .split(',')
        .nth(1)
        .unwrap()
        .to_string();
    let t = more(
        t,
        &format!("#9001=CIRCLE('',{frame},2.);\n#9002=VECTOR('',{z},1.);"),
    );
    let got = one(&t);
    same(&b, &got, 1e-7).unwrap();
    assert!(
        got.faces()
            .any(|f| matches!(f.1.surface, Surface::Cylinder { .. }))
    );

    // A torus from a circle that turns about an axis.
    let b = torus(&heartwood::math::Frame::WORLD, 4.0, 1.0);
    let t = swap(&text(&b), "TOROIDAL_SURFACE(", |_| {
        "SURFACE_OF_REVOLUTION('',#9001,#9005)".into()
    });
    let t = more(
        t,
        "#9001=CIRCLE('',#9002,1.);\n#9002=AXIS2_PLACEMENT_3D('',#9003,#9004,#9006);\n#9003=CARTESIAN_POINT('',(4.,0.,0.));\n#9004=DIRECTION('',(0.,-1.,0.));\n#9005=AXIS1_PLACEMENT('',#9007,#9008);\n#9006=DIRECTION('',(1.,0.,0.));\n#9007=CARTESIAN_POINT('',(0.,0.,7.));\n#9008=DIRECTION('',(0.,0.,1.));",
    );
    same(&b, &one(&t), 1e-7).unwrap();
}

#[test]
fn a_faceted_solid_made_of_poly_loops() {
    let p = [(0, 0, 0), (2, 0, 0), (0, 3, 0), (0, 0, 4)];
    let mut t = String::from("ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n");
    for (i, p) in p.iter().enumerate() {
        t += &format!(
            "#{}=CARTESIAN_POINT('',({}.,{}.,{}.));\n",
            i + 1,
            p.0,
            p.1,
            p.2
        );
    }
    t += "#5=DIRECTION('',(0.,0.,1.));\n#6=DIRECTION('',(0.,1.,0.));\n#7=DIRECTION('',(1.,0.,0.));\n#8=DIRECTION('',(6.,4.,3.));\n";
    // Corners anticlockwise from outside, axis, a point, and the sense.
    let faces = [
        ([1, 3, 2], 5, 1, 'F'),
        ([1, 2, 4], 6, 1, 'F'),
        ([1, 4, 3], 7, 1, 'F'),
        ([2, 3, 4], 8, 2, 'T'),
    ];
    for (i, (l, d, o, s)) in faces.iter().enumerate() {
        let n = 10 * (i + 1);
        t += &format!(
            "#{}=POLY_LOOP('',(#{},#{},#{}));\n#{}=FACE_OUTER_BOUND('',#{n},.T.);\n#{}=AXIS2_PLACEMENT_3D('',#{o},#{d},$);\n#{}=PLANE('',#{});\n#{}=FACE_SURFACE('',(#{}),#{},.{s}.);\n",
            n,
            l[0],
            l[1],
            l[2],
            n + 1,
            n + 2,
            n + 3,
            n + 2,
            n + 4,
            n + 1,
            n + 3
        );
    }
    t += "#50=CLOSED_SHELL('',(#14,#24,#34,#44));\n#51=FACETED_BREP('wedge',#50);\nENDSEC;\nEND-ISO-10303-21;\n";
    let import = read(t.as_bytes()).unwrap();
    // The file has no units.
    assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    assert!(import.warnings[0].message.contains("millimetres are assumed"));
    assert_eq!(counts(&import.bodies[0]), [4, 6, 4, 0]);
    assert_eq!(import.names, ["wedge"]);
}

#[test]
fn a_shell_that_is_inside_out_is_turned_over() {
    let b = &all()[0].1;
    let t = text(b);
    let turned = t.replace(
        "MANIFOLD_SOLID_BREP('',",
        "MANIFOLD_SOLID_BREP('',#9001);\n#9001=ORIENTED_CLOSED_SHELL('',*,",
    );
    let at = turned.find("ORIENTED_CLOSED_SHELL('',*,").unwrap();
    let end = at + turned[at..].find(");").unwrap();
    let turned = format!("{},.F.{}", &turned[..end], &turned[end..]);
    let import = read(turned.as_bytes()).unwrap();
    assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    assert!(import.warnings[0].message.contains("inside out"));
    same(b, &import.bodies[0], 1e-7).unwrap();
}

#[test]
fn problems_become_warnings_that_name_the_place() {
    let t = text(&all()[1].1);
    // A face is missing.
    let at = t.find("=CLOSED_SHELL('',(").unwrap() + 18;
    let cut = at + t[at..].find(',').unwrap() + 1;
    let import = read(format!("{}{}", &t[..at], &t[cut..]).as_bytes()).unwrap();
    assert!(import.bodies.is_empty());
    assert!(
        import.warnings[0].message.contains("do not close"),
        "{:?}",
        import.warnings
    );
    // A reference to nothing.
    let import = read(
        swap(&t, "CYLINDRICAL_SURFACE(", |_| {
            "CYLINDRICAL_SURFACE('',#77777,2.)".into()
        })
        .as_bytes(),
    )
    .unwrap();
    assert!(
        import.warnings[0].message.contains("#77777 does not exist"),
        "{:?}",
        import.warnings
    );
    assert!(import.warnings[0].line > 1);
    // A surface of another kind.
    let import = read(
        swap(&t, "CYLINDRICAL_SURFACE(", |a| {
            format!("OFFSET_BLOB({})", a.join(","))
        })
        .as_bytes(),
    )
    .unwrap();
    assert!(
        import.warnings[0].message.contains("OFFSET_BLOB"),
        "{:?}",
        import.warnings
    );
    // Broken syntax is an error.
    let e = read(t.replacen("ADVANCED_FACE", "=", 1).as_bytes()).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Syntax);
    assert!(e.line() > 5);
}

/// Lines of a file as pairs of instance number and text.
fn instances(t: &str) -> Vec<(usize, String)> {
    let data = t
        .split("DATA;\n")
        .nth(1)
        .unwrap()
        .split("ENDSEC;")
        .next()
        .unwrap();
    data.lines()
        .map(|l| {
            let (id, rest) = l[1..].split_once('=').unwrap();
            (id.parse().unwrap(), rest.to_string())
        })
        .collect()
}

#[test]
fn an_edge_with_four_faces_becomes_two_edges() {
    // Two blocks that touch along one upright edge, in a file that writes the
    // edge once.
    let mut b = block_between(vec3(0.0, 0.0, 0.0), vec3(1.0, 1.0, 1.0));
    b.append(&block_between(vec3(1.0, 1.0, 0.0), vec3(2.0, 2.0, 1.0)));
    let t = text(&b);
    let all = instances(&t);
    let find = |text: &str| {
        all.iter()
            .filter(|x| x.1 == text)
            .map(|x| x.0)
            .collect::<Vec<_>>()
    };
    let mut t = t.clone();
    let mut same_as = |two: &[usize]| {
        let [keep, gone] = two else { panic!("{two:?}") };
        for end in [",", ")"] {
            t = t.replace(&format!("#{gone}{end}"), &format!("#{keep}{end}"));
        }
        (*keep, *gone)
    };
    let mut ends = Vec::new();
    for z in ["0.", "1."] {
        let p = find(&format!("CARTESIAN_POINT('',(1.,1.,{z}));"));
        let v: Vec<usize> = p
            .iter()
            .flat_map(|p| find(&format!("VERTEX_POINT('',#{p});")))
            .collect();
        ends.push(same_as(&v));
    }
    let edge = |lo: usize, hi: usize| {
        let start = format!("EDGE_CURVE('',#{lo},#{hi},");
        all.iter().find(|x| x.1.starts_with(&start)).unwrap().0
    };
    same_as(&[edge(ends[0].0, ends[1].0), edge(ends[0].1, ends[1].1)]);
    // Both blocks in one shell.
    let (one_shell, two) = {
        let s: Vec<_> = all
            .iter()
            .filter(|x| x.1.starts_with("CLOSED_SHELL"))
            .collect();
        (s[0].1.clone(), s[1].1.clone())
    };
    let more = two
        .trim_start_matches("CLOSED_SHELL('',(")
        .trim_end_matches("));");
    let joined = one_shell.replace("));", &format!(",{more}));"));
    let t = t.replacen(&one_shell, &joined, 1);
    let solid = all
        .iter()
        .filter(|x| x.1.starts_with("MANIFOLD_SOLID_BREP"))
        .nth(1)
        .unwrap();
    let t = t
        .replacen(&format!("#{}={}\n", solid.0, solid.1), "", 1)
        .replace(&format!(",#{})", solid.0), ")");
    let got = one(&t);
    assert_eq!(counts(&got), [12, 24, 14, 0]);
    // Each copy of the edge joins two faces of the same block.
    for (_, e) in got.edges() {
        let mid = |i: usize| got.face_bbox(e.uses[i].face).center();
        let block = |i: usize| mid(i).x + mid(i).y > 2.0;
        assert_eq!(block(0), block(1));
    }
}

#[test]
fn loops_that_run_the_wrong_way_are_turned() {
    // OpenCASCADE writes such files for a part in a mirrored place: the normals
    // are right, and the loops run clockwise around them.
    for (name, b, _) in all() {
        let t = text(&b);
        let mut turned = String::new();
        for line in t.lines() {
            let bound = line.contains("=FACE_BOUND(") || line.contains("=FACE_OUTER_BOUND(");
            let line = match line.rsplit_once(".T.") {
                Some((a, b)) if bound => format!("{a}.F.{b}"),
                None if bound => line.replace(".F.", ".T."),
                _ => line.into(),
            };
            turned += &(line + "\n");
        }
        let import = read(turned.as_bytes()).unwrap();
        // The other side of a circle on a ball is a ball with another cap.
        let round = |f: &Surface| matches!(f, Surface::Sphere { .. } | Surface::Torus { .. });
        if b.faces().all(|f| round(&f.1.surface)) {
            continue;
        }
        let w = &import.warnings;
        assert!(!w.is_empty(), "{name}");
        assert!(w.iter().all(|w| w.message.contains("the wrong way round")), "{name}: {w:?}");
        let mut all = Body::new();
        import.bodies.iter().for_each(|b| all.append(b));
        same(&b, &all, 1e-7).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// Some systems write faces whose normal points the other way than their loops say, and
/// closed edges that run against their curves. The solid comes back as it was or not at
/// all, also with a warning.
#[test]
fn normals_and_rings_against_the_loops_never_give_a_wrong_solid() {
    use heartwood::mass::volume;
    let mut rng = Rng(612);
    let mut bodies: Vec<(&str, Body)> = all().into_iter().map(|(n, b, _)| (n, b)).collect();
    bodies.extend(common::free::parts());
    bodies.extend(common::free::nurbs_parts());
    let (mut normals, mut rings) = ([0, 0], [0, 0]);
    for (name, b) in bodies {
        let t = text(&b);
        let lines: Vec<&str> = t.lines().collect();
        let last = |l: &str| l.rsplit(",#").next().unwrap().split(',').next().unwrap().to_owned();
        let on = |l: &str| {
            let start = format!("#{}=", last(l));
            lines.iter().find(|l| l.starts_with(&start)).unwrap().to_owned()
        };
        // The other side of a loop on a closed surface is a face as well.
        let open = |f: &heartwood::topo::Face| !f.surface.is_closed();
        let flat = |l: &str| ["=PLANE(", "=CYLINDRICAL", "=CONICAL"].iter().any(|k| on(l).contains(k));
        let whole = b.faces().all(|f| open(f.1));
        let faces: Vec<usize> = (0..lines.len())
            .filter(|&i| lines[i].contains("=ADVANCED_FACE(") && (whole || flat(lines[i])))
            .collect();
        let closed = |l: &str| {
            let mut ends = l.split(",#").skip(1);
            l.contains("=EDGE_CURVE(") && ends.next() == ends.next()
        };
        let round: Vec<usize> = (0..lines.len()).filter(|&i| closed(lines[i])).collect();
        let shells = b.shells();
        let least = shells.iter().map(|s| s.iter().filter(|&&f| open(b.face(f))).count()).min();
        let most = least.unwrap().saturating_sub(1) / 2;
        let go = |wrong: &[usize], count: &mut [usize; 2], rounds: &str| {
            let turn = |(i, l): (usize, &&str)| match l.strip_suffix(".T.);") {
                _ if !wrong.contains(&i) => l.to_string(),
                Some(head) => format!("{head}.F.);"),
                None => l.replace(".F.);", ".T.);"),
            };
            let new: Vec<String> = lines.iter().enumerate().map(turn).collect();
            let import = read(new.join("\n").as_bytes()).unwrap();
            let got: f64 = import.bodies.iter().map(|b| volume(b)).sum();
            let all = import.bodies.len() == shells.len() || import.warnings.len() == 1;
            let same = (got - volume(&b)).abs() < 1e-7 * volume(&b);
            count[same as usize] += 1;
            // A seam that is turned over is no contradiction.
            if same {
                for b in &import.bodies {
                    heartwood::audit::audit_body(b).unwrap_or_else(|e| panic!("{name}: {e}"));
                }
            } else {
                let left = import.warnings.iter().any(|w| w.message.contains("was left out"));
                assert!(all && left, "{name}: {rounds} {wrong:?} gives {got}, {:?}", import.warnings);
            }
        };
        for k in 0..6 {
            let mut some = faces.clone();
            while some.len() > (1 + k % 4).min(most) {
                some.swap_remove((rng.unit() * some.len() as f64) as usize);
            }
            if !some.is_empty() {
                go(&some, &mut normals, "normals");
            }
        }
        for &i in &round {
            go(&[i], &mut rings, "ring");
        }
    }
    // Left out and right. A proof has been found for each of them.
    assert_eq!((normals[0], rings[0]), (0, 0), "{normals:?} {rings:?}");
    assert!(normals[1] > 100 && rings[1] > 100, "{normals:?} {rings:?}");
}

/// The circles of this hole are written as two edges between vertices that lie 1e-6 mm
/// beside each other at the same angle, so each of them looks like a whole turn.
#[test]
fn a_circle_does_not_go_around_twice() {
    let import = read(&data("twice_around")).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    let got = heartwood::mass::volume(&import.bodies[0]);
    assert!((got - (4000.0 - 250.0 * std::f64::consts::PI)).abs() < 1e-6, "{got}");
}

/// A hollow needs material around it. One that lies outside of the solid makes no sense,
/// whatever its size.
#[test]
fn a_hollow_outside_of_its_solid_is_refused() {
    let at = |x: f64, size: f64| {
        let f = Frame::WORLD.at(vec3(x, 1.0, 1.0));
        heartwood::primitives::block(&f, vec3(size, size, size))
    };
    let whole = heartwood::primitives::block(&Frame::WORLD, vec3(10.0, 10.0, 10.0));
    // The second and third block become hollows of the first one.
    let hollow = |a: &Body, b: &Body| {
        let mut out = Vec::new();
        write(&[&whole, a, b], &WriteOptions::default(), &mut out).unwrap();
        let t = String::from_utf8(out).unwrap();
        let shells: Vec<&str> = t.split("=MANIFOLD_SOLID_BREP('',#").skip(1).collect();
        let shells: Vec<&str> = shells.iter().map(|s| s.split(')').next().unwrap()).collect();
        let t = t.replace(
            &format!("=MANIFOLD_SOLID_BREP('',#{})", shells[0]),
            &format!("=BREP_WITH_VOIDS('',#{},(#9001,#9002))", shells[0]),
        );
        let t = t.replace(
            "ENDSEC;\nEND-ISO",
            &format!(
                "#9001=ORIENTED_CLOSED_SHELL('',*,#{},.F.);\n\
                 #9002=ORIENTED_CLOSED_SHELL('',*,#{},.F.);\nENDSEC;\nEND-ISO",
                shells[1], shells[2]
            ),
        );
        let t = t.lines().filter(|l| !l.contains("=MANIFOLD_SOLID_BREP("));
        read(t.collect::<Vec<_>>().join("\n").as_bytes()).unwrap()
    };
    let good = hollow(&at(1.0, 2.0), &at(4.0, 3.0));
    assert_eq!(good.bodies.len(), 1, "{:?}", good.warnings);
    let volume = heartwood::mass::volume(&good.bodies[0]);
    assert!((volume - (1000.0 - 8.0 - 27.0)).abs() < 1e-9, "{volume}");
    for (a, b) in [
        // Beside it, larger than it, and as the second one.
        (at(20.0, 1.0), at(4.0, 3.0)),
        (at(20.0, 30.0), at(4.0, 3.0)),
        (at(4.0, 3.0), at(20.0, 1.0)),
    ] {
        let import = hollow(&a, &b);
        assert!(import.bodies.is_empty());
        let text = format!("{:?}", import.warnings);
        assert!(text.contains("a hollow of this solid lies outside of it"), "{text}");
    }
}

/// An edge between two vertices in the same place, as some systems leave behind.
#[test]
fn an_edge_without_length_is_left_out() {
    let b = heartwood::primitives::block(&Frame::WORLD, vec3(1.0, 2.0, 3.0));
    let t = text(&b);
    // The first edge gets one more behind it in both of its loops.
    let edge = t.split("=EDGE_CURVE('',#").next().unwrap().rsplit('#').next().unwrap();
    let args = t.split("=EDGE_CURVE('',#").nth(1).unwrap();
    let end: &str = args.split(",#").nth(1).unwrap();
    let point = t.split(&format!("#{end}=VERTEX_POINT('',#")).nth(1).unwrap();
    let point = point.split(')').next().unwrap();
    for length in ["0.", "1."] {
        let mut file = t.replace(
            "ENDSEC;\nEND-ISO",
            &format!(
                "#9001=VERTEX_POINT('',#{point});\n#9002=DIRECTION('',(0.,0.,1.));\n\
                 #9003=VECTOR('',#9002,{length});\n#9004=LINE('',#{point},#9003);\n\
                 #9005=EDGE_CURVE('',#{end},#9001,#9004,.T.);\n\
                 #9006=ORIENTED_EDGE('',*,*,#9005,.T.);\n\
                 #9007=ORIENTED_EDGE('',*,*,#9005,.F.);\nENDSEC;\nEND-ISO"
            ),
        );
        // The edges that start or end there use the new vertex on one side.
        let uses: Vec<(String, bool)> = t
            .lines()
            .filter_map(|l| {
                let (id, rest) = l.split_once(&format!("=ORIENTED_EDGE('',*,*,#{edge},."))?;
                Some((id.to_owned(), rest.starts_with('T')))
            })
            .collect();
        assert_eq!(uses.len(), 2);
        for (id, fwd) in uses {
            let line = file.lines().find(|l| l.contains("=EDGE_LOOP(") && in_list(l, &id));
            let line = line.unwrap().to_owned();
            let new = if fwd { format!("{id},#9006") } else { format!("#9007,{id}") };
            let longer = line.replacen(&id, &new, 1);
            file = file.replace(&line, &longer);
        }
        let import = read(file.as_bytes()).unwrap();
        assert!(import.warnings.is_empty(), "{:?}", import.warnings);
        assert_eq!(counts(&import.bodies[0]), counts(&b));
        assert!((heartwood::mass::volume(&import.bodies[0]) - 6.0).abs() < 1e-12);
    }
}

/// Whether a list of references has this one.
fn in_list(line: &str, id: &str) -> bool {
    line.split(['(', ')', ',']).any(|x| x == id)
}

/// OpenCASCADE writes every second rounding of a round rim with a loop that runs
/// against those of its neighbours.
#[test]
fn a_face_that_runs_against_all_its_neighbours_is_turned() {
    let import = read(&data("rims")).unwrap();
    // As OpenCASCADE measures them.
    let want = [793.88300905, 546.04431300, 662.31775438];
    assert_eq!(import.bodies.len(), want.len(), "{:?}", import.warnings);
    for (b, want) in import.bodies.iter().zip(want) {
        let got = heartwood::mass::volume(b);
        assert!((got - want).abs() < 1e-4 * want, "{got} {want}");
        heartwood::topo::check(b, 1e-6).unwrap();
        heartwood::audit::audit_body(b).unwrap();
    }
    assert_eq!(import.warnings.len(), want.len(), "{:?}", import.warnings);
    for w in &import.warnings {
        assert!(w.message.contains("ran against those of their neighbours"), "{w}");
    }
}

/// The same file with the loops of some faces the other way round.
fn with_turned_faces(t: &str, turned: impl Fn(usize) -> bool) -> String {
    let faces = t.lines().filter(|l| l.contains("=ADVANCED_FACE("));
    let mut bounds = Vec::new();
    for (_, l) in faces.enumerate().filter(|(i, _)| turned(*i)) {
        let list = l.split_once(",(").unwrap().1.split_once(')').unwrap().0;
        bounds.extend(list.split(',').map(|id| format!("{id}=")));
    }
    let turn = |l: &str| match l.rsplit_once(".T.") {
        Some((a, b)) if bounds.iter().any(|id| l.starts_with(id)) => format!("{a}.F.{b}\n"),
        _ => format!("{l}\n"),
    };
    t.lines().map(turn).collect()
}

/// The right solid comes back, or none where nothing proves which face is wrong.
#[test]
fn faces_that_run_against_others_never_give_a_wrong_solid() {
    let (mut right, mut left_out) = (0, 0);
    for (name, b, _) in all() {
        let t = text(&b);
        let faces = t.matches("=ADVANCED_FACE(").count();
        for i in 0..2 * faces.min(12) {
            // One face, and then all but one.
            let file = with_turned_faces(&t, |k| (k == i / 2) != (i % 2 == 1));
            let import = read(file.as_bytes()).unwrap();
            let mut all = Body::new();
            import.bodies.iter().for_each(|b| all.append(b));
            if import.bodies.is_empty() {
                left_out += 1;
            } else {
                same(&b, &all, 1e-7).unwrap_or_else(|e| panic!("{name}, face {i}: {e}"));
                right += 1;
            }
        }
    }
    println!("{right} right, {left_out} left out");
    assert!(right > 7 * left_out && left_out > 0);
}

/// OpenCASCADE writes this for a circle that turns about an axis on one of its sides. A
/// face on a ring says nothing about itself, but its two flat ends do.
#[test]
fn a_bend_that_runs_against_both_its_ends_is_turned() {
    let with_turned = |b: &Body, surface: &str| {
        let t = text(b);
        let l = t.lines().find(|l| l.contains(surface)).unwrap();
        let on = format!("),{},", l.split_once('=').unwrap().0);
        let mut faces = t.lines().filter(|l| l.contains("=ADVANCED_FACE("));
        let face = faces.position(|l| l.contains(&on)).unwrap();
        read(with_turned_faces(&t, |k| k == face).as_bytes()).unwrap()
    };
    let b = elbow(1.3);
    let import = with_turned(&b, "=TOROIDAL_SURFACE(");
    let [w] = &import.warnings[..] else { panic!("{:?}", import.warnings) };
    assert!(w.to_string().contains("the loops of 1 of its faces ran against"), "{w}");
    same(&b, &import.bodies[0], 1e-7).unwrap();
    // With one face against one it could be either.
    assert!(with_turned(&cut_ball(1), "=SPHERICAL_SURFACE(").bodies.is_empty());
}

#[test]
fn mirrored_parts_of_opencascade_have_a_positive_volume() {
    let import = read(&data("mirrored")).unwrap();
    let got: Vec<f64> = import.bodies.iter().map(|b| b.mass().volume).collect();
    // As OpenCASCADE measures them before it writes them, up to the sign.
    let want = [22.42920367, 23.93132741, 22.42920367, 33.51032164, 21.99114858, 966.48967836];
    assert_eq!(got.len(), want.len(), "{:?}", import.warnings);
    for (got, want) in got.iter().zip(want) {
        assert!((got - want).abs() < 1e-4 * want, "{got} {want}");
    }
    for b in &import.bodies {
        heartwood::topo::check(b, 1e-6).unwrap();
    }
}
