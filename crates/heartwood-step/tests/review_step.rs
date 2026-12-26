//! What a review of the reader and the writer found, each reduced to a few numbers.
//!
//! A test that is ignored fails today and says in its mark what is wrong. The others
//! are the random tests of the review, which pass.

mod common;
use common::free::nurbs_parts;
use common::*;
use heartwood::audit::audit_body;
use heartwood::boolean::{Op, boolean};
use heartwood::geom::Surface;
use heartwood::mass::{mass, volume};
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::primitives::*;
use heartwood::topo::check;
use heartwood::{Body, Placed};
use heartwood_step::nurbs::BsplineCurve;
use heartwood_step::part21::File;
use heartwood_step::{Assembly, Import, Unit, WriteOptions, read, write, write_assembly};
use std::f64::consts::PI;

// ------------------------------------------------------------------- helpers

fn options() -> WriteOptions {
    WriteOptions { time: Some("2026-01-01T00:00:00".into()), ..Default::default() }
}

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &options(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

/// The numbers of the instances whose line holds `=name(`.
fn numbers(t: &str, name: &str) -> Vec<usize> {
    let of = |l: &str| {
        let (id, rest) = l.strip_prefix('#')?.split_once('=')?;
        rest.starts_with(&format!("{name}(")).then(|| id.parse().unwrap())
    };
    t.lines().filter_map(of).collect()
}

/// What an instance says, without its number and the semicolon.
fn line(t: &str, id: usize) -> &str {
    let start = format!("#{id}=");
    let l = t.lines().find(|l| l.starts_with(&start)).unwrap();
    l[start.len()..].trim_end_matches(';')
}

fn set(t: &str, id: usize, new: &str) -> String {
    t.replace(&format!("\n#{id}={};", line(t, id)), &format!("\n#{id}={new};"))
}

/// The file with more instances, numbered from 9001 on.
fn more(t: &str, lines: &[&str]) -> String {
    let mut all = String::new();
    for (i, l) in lines.iter().enumerate() {
        all += &format!("#{}={l};\n", 9001 + i);
    }
    t.replace("ENDSEC;\nEND-ISO", &format!("{all}ENDSEC;\nEND-ISO"))
}

/// Exchanges the last flag of an instance.
fn flip(t: &str, id: usize) -> String {
    let old = line(t, id);
    let new = match old.strip_suffix(".T.)") {
        Some(head) => format!("{head}.F.)"),
        None => old.replace(".F.)", ".T.)"),
    };
    set(t, id, &new)
}

fn get(t: &str) -> Import {
    read(t.as_bytes()).unwrap()
}

/// A reader may leave a solid out or warn, but what comes without a word has to be right.
fn right_or_said(t: &str, want: f64) {
    let import = get(t);
    if !import.warnings.is_empty() {
        return;
    }
    let got: f64 = import.bodies.iter().map(|b| volume(b)).sum();
    assert!((got - want).abs() < 1e-9 * want, "no warning, and the volume is {got}, not {want}");
    for b in &import.bodies {
        check(b, 1e-6).unwrap();
        audit_body(b).unwrap_or_else(|e| panic!("no warning, but {e}"));
    }
}

/// Whether the file is read as solids of this volume in all.
fn right_volume(t: &str, want: f64) -> bool {
    let got: f64 = get(t).bodies.iter().map(|b| volume(b)).sum();
    (got - want).abs() < 1e-6 * want
}

fn cube(x: f64, y: f64, z: f64) -> Body {
    block(&Frame::WORLD, vec3(x, y, z))
}

fn ball(o: Vec3, r: f64) -> Body {
    sphere(&Frame::WORLD.at(o), r)
}

/// Two parts in an assembly, the first of which is moved by 100 along x.
fn moved_pair() -> String {
    let (a, b) = (cube(1.0, 2.0, 3.0), cube(1.0, 1.0, 1.0));
    let mut tree = Assembly::of("Top", [("A", &a), ("B", &b)]);
    let top = tree.roots[0];
    tree.parts[top].children[0].motion = Transform::translate(vec3(100.0, 0.0, 0.0));
    let mut out = Vec::new();
    write_assembly(&tree, &options(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn lowest_x(import: &Import, want: f64) -> f64 {
    let b = import.bodies.iter().find(|b| (volume(b) - want).abs() < 1e-9).unwrap();
    b.bbox().min.x
}

// ------------------------------------------------------ parts and their places

/// Creo and CATIA list a solid a second time in the representation of a `SHAPE_ASPECT`,
/// such as the face that a dimension belongs to. 18 of 332 public files do it.
#[test]
fn a_solid_listed_for_a_feature_of_its_part_is_there_once() {
    let t = text(&cube(1.0, 2.0, 3.0));
    let solid = numbers(&t, "MANIFOLD_SOLID_BREP")[0];
    let shape = numbers(&t, "PRODUCT_DEFINITION_SHAPE")[0];
    let whole = line(&t, numbers(&t, "ADVANCED_BREP_SHAPE_REPRESENTATION")[0]);
    let units = whole.rsplit_once('#').unwrap().1;
    let t = more(
        &t,
        &[
            &format!("SHAPE_ASPECT('','',#{shape},.T.)"),
            "PROPERTY_DEFINITION('','',#9001)",
            &format!("SHAPE_REPRESENTATION('',(#{solid}),#{units}"),
            "SHAPE_DEFINITION_REPRESENTATION(#9002,#9003)",
        ],
    );
    assert_eq!(get(&t).bodies.len(), 1);
}

#[test]
fn all_representations_of_a_part_go_where_the_part_goes() {
    let t = moved_pair();
    assert_eq!(lowest_x(&get(&t), 6.0), 100.0);
    // The solid moves into a representation of its own for the same part.
    let own = numbers(&t, "ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
    let whole = line(&t, own).to_owned();
    let (head, solid) = whole.split_once(',').unwrap().1.split_once(',').unwrap();
    let origin = head.trim_start_matches('(');
    let (solid, units) = solid.split_once("),").unwrap();
    let shape = numbers(&t, "PRODUCT_DEFINITION_SHAPE")[0];
    let t = set(&t, own, &format!("SHAPE_REPRESENTATION('',({origin}),{units}"));
    let second = format!("ADVANCED_BREP_SHAPE_REPRESENTATION('',({origin},{solid}),{units}");
    let t = more(&t, &[&second, &format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#9001)")]);
    let import = get(&t);
    assert_eq!(import.bodies.len(), 2, "{:?}", import.warnings);
    assert!(lowest_x(&import, 6.0) == 100.0 || !import.warnings.is_empty());
}

#[test]
fn a_part_without_a_place_is_named() {
    let t = moved_pair();
    let use_ = numbers(&t, "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION")[0];
    let gone = t.replace(&format!("\n#{use_}={};", line(&t, use_)), "");
    // The relationship with the motion is the line before.
    let link = format!("\n#{}={};", use_ - 1, line(&gone, use_ - 1));
    let import = get(&gone.replace(&link, ""));
    assert!(!import.warnings.is_empty());
}

#[test]
fn copies_of_one_body_keep_their_names() {
    let one = Placed::from(cube(1.0, 1.0, 1.0));
    let two = one.moved(&Transform::translate(vec3(5.0, 0.0, 0.0)));
    let tree = Assembly::of_copies("Top", [("left", &one), ("right", &two)]);
    let mut out = Vec::new();
    write_assembly(&tree, &options(), &mut out).unwrap();
    assert_eq!(read(&out).unwrap().names, ["left", "right"]);
}

// ------------------------------------------------- solids that are wrong in silence

/// In the public file `TO-253AA.stp` 18 of 87 faces are like this.
#[test]
fn a_normal_that_contradicts_the_loops_is_noticed() {
    let t = text(&cube(10.0, 20.0, 30.0));
    for id in numbers(&t, "ADVANCED_FACE") {
        right_or_said(&flip(&t, id), 6000.0);
    }
}

#[test]
fn a_ring_against_its_circle_is_noticed() {
    let at = |z: f64| Frame::WORLD.at(vec3(0.0, 0.0, z));
    let snowman =
        boolean(&cone(&at(0.0), 3.0, 1.0, 4.0), &ball(vec3(0.0, 0.0, 4.0), 1.5), Op::Union);
    for b in [cone(&at(0.0), 2.0, 1.0, 3.0), snowman.unwrap()] {
        let t = text(&b);
        let circles = numbers(&t, "CIRCLE");
        for id in numbers(&t, "EDGE_CURVE") {
            let on = line(&t, id).rsplit('#').next().unwrap().split(',').next().unwrap();
            if circles.contains(&on.parse().unwrap()) {
                right_or_said(&flip(&t, id), volume(&b));
            }
        }
    }
}

#[test]
fn what_is_listed_twice_counts_once() {
    let hollow = boolean(&cube(4.0, 4.0, 4.0), &ball(vec3(2.0, 2.0, 2.0), 1.0), Op::Subtract);
    let t = text(&hollow.unwrap());
    let solid = numbers(&t, "BREP_WITH_VOIDS")[0];
    let old = line(&t, solid).to_owned();
    let (head, void) = old.rsplit_once('(').unwrap();
    let void = void.trim_end_matches(')');
    right_or_said(&set(&t, solid, &format!("{head}({void},{void}))")), 64.0 - 4.0 / 3.0 * PI);
    let t = text(&ball(Vec3::ZERO, 1.0));
    let shell = numbers(&t, "CLOSED_SHELL")[0];
    let face = numbers(&t, "ADVANCED_FACE")[0];
    let twice = set(&t, shell, &format!("CLOSED_SHELL('',(#{face},#{face}))"));
    right_or_said(&twice, 4.0 / 3.0 * PI);
}

/// Only one point behind the shell of the hollow is looked at.
#[test]
fn a_hollow_that_sticks_out_is_noticed() {
    let hollow = boolean(&cube(4.0, 4.0, 4.0), &ball(vec3(2.0, 2.0, 2.0), 1.0), Op::Subtract);
    let t = text(&hollow.unwrap());
    let round = line(&t, numbers(&t, "SPHERICAL_SURFACE")[0]);
    let place: usize = round.split('#').nth(1).unwrap().split(',').next().unwrap().parse().unwrap();
    let centre = line(&t, place).split('#').nth(1).unwrap().split(',').next().unwrap();
    let centre: usize = centre.parse().unwrap();
    for z in [0.5, 0.9, 3.5] {
        // The seam is taken away again, so only the surface says where the hollow is.
        let t = set(&t, centre, &format!("CARTESIAN_POINT('',(2.,2.,{z:?}))"));
        let import = get(&t);
        let sound = import.bodies.iter().all(|b| audit_body(b).is_ok());
        assert!(sound || !import.warnings.is_empty(), "at the height {z}");
    }
}

/// The inner shell adds its volume instead of taking it away: 1113 and not 887.
#[test]
fn nested_shells_of_a_surface_model_are_noticed() {
    let hollow = boolean(&cube(10.0, 10.0, 10.0), &ball(vec3(5.0, 5.0, 5.0), 3.0), Op::Subtract);
    let t = text(&hollow.unwrap());
    let solid = numbers(&t, "BREP_WITH_VOIDS")[0];
    let shells = numbers(&t, "CLOSED_SHELL");
    let model = format!("SHELL_BASED_SURFACE_MODEL('',(#{},#{}))", shells[0], shells[1]);
    right_or_said(&set(&t, solid, &model), 1000.0 - 36.0 * PI);
}

/// A cube, a ball in it, a smaller ball in that one, and a second cube that crosses the
/// first one, listed in all kinds of ways.
#[test]
fn shells_are_what_their_place_in_each_other_makes_them() {
    let (o, n) = (vec3(5.0, 5.0, 5.0), vec3(0.3, -0.5, 0.7));
    let mut all = cube(10.0, 10.0, 10.0);
    for b in [ball(o, 3.0), ball(o, 1.0), cube(6.0, 6.0, 11.0)] {
        all.append(&b);
    }
    let turned = Transform::rotate(vec3(1.0, 2.0, 3.0), n, 1.1);
    let far = Transform::translate(vec3(4e4, -7e4, 5e4)).after(&turned);
    let want = 1000.0 - 36.0 * PI + 4.0 / 3.0 * PI;
    // Each shell points away from what is inside it, and `-` turns it over.
    let cases = [
        ("SHELL_BASED_SURFACE_MODEL('',(a,-b,c))", "", 1),
        ("SHELL_BASED_SURFACE_MODEL('',(c,-b,a))", "", 1),
        ("SHELL_BASED_SURFACE_MODEL('',(-a,b,-c))", "has been turned over", 1),
        ("SHELL_BASED_SURFACE_MODEL('',(a,b,c))", "do not say that it is a hollow", 0),
        ("SHELL_BASED_SURFACE_MODEL('',(a,-b,-c))", "do not say that it is a hollow", 0),
        ("SHELL_BASED_SURFACE_MODEL('',(a,d))", "cross each other", 0),
        ("BREP_WITH_VOIDS('',a,(-b,-c))", "a hollow of this solid lies inside another one", 0),
        ("BREP_WITH_VOIDS('',c,(-a))", "a hollow and the shell around it", 1),
        ("BREP_WITH_VOIDS('',c,(-a,-b))", "lies inside another one", 0),
        ("BREP_WITH_VOIDS('',a,(-d))", "cross each other", 0),
    ];
    for t in [Transform::IDENTITY, turned, far] {
        let mut t = text(&all.transformed(&t));
        let (solids, shells) = (numbers(&t, "MANIFOLD_SOLID_BREP"), numbers(&t, "CLOSED_SHELL"));
        let rest: String = solids[1..].iter().map(|s| format!(",#{s}")).collect();
        let turns: Vec<String> =
            shells.iter().map(|s| format!("ORIENTED_CLOSED_SHELL('',*,#{s},.F.)")).collect();
        for s in &solids[1..] {
            t = set(&t, *s, "CARTESIAN_POINT('',(0.,0.,0.))");
        }
        let t = more(&t.replace(&rest, ""), &turns.iter().map(|x| &x[..]).collect::<Vec<_>>());
        for (case, says, count) in cases {
            let (name, list) = case.split_once("'',").unwrap();
            let mut list = list.to_owned();
            for (i, x) in ["a", "b", "c", "d"].into_iter().enumerate() {
                list = list.replace(&format!("-{x}"), &format!("#{}", 9001 + i));
                list = list.replace(x, &format!("#{}", shells[i]));
            }
            let import = get(&set(&t, solids[0], &format!("{name}'',{list}")));
            assert_eq!(import.bodies.len(), count, "{case}: {:?}", import.warnings);
            let text: Vec<String> = import.warnings.iter().map(|w| w.to_string()).collect();
            let text = text.join("\n");
            assert!(text.contains(says) && text.is_empty() == says.is_empty(), "{case}: {text}");
            for b in &import.bodies {
                let want = if case.contains("c,(-a)") { 1000.0 - 4.0 / 3.0 * PI } else { want };
                let got = volume(b);
                assert!((got - want).abs() < 1e-9 * want, "{case}: {got} and not {want}");
                check(b, 1e-6).unwrap();
                audit_body(b).unwrap();
            }
        }
    }
}

/// `judge` leaves the volume out as soon as one face is free-form. The public file
/// `pipe.STEP` comes back with a volume of -2.4e6 mm3 instead of 8705 mm3.
#[test]
fn a_free_form_solid_with_a_negative_volume_is_noticed() {
    let mut wrong = Vec::new();
    for (name, b) in nurbs_parts() {
        let t = text(&b);
        let faces = numbers(&t, "ADVANCED_FACE");
        // All pairs of the first faces, and each face alone.
        for (i, a) in faces.iter().enumerate().take(6) {
            for b in faces[i..].iter().take(6) {
                let one = flip(&t, *a);
                let import = get(&if a == b { one } else { flip(&one, *b) });
                let bad = import.bodies.iter().any(|b| volume(b) < 0.0);
                if import.warnings.is_empty() && bad {
                    wrong.push(format!("{name}: faces #{a} and #{b}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} solids are wrong: {wrong:?}", wrong.len());
}

/// The documentation says that a solid with an edge further off than a hundredth of a
/// millimetre is left out. Here the edges are 3 mm from their face, and the command
/// line converts the file without a word.
#[test]
fn edges_far_from_a_plane_are_refused() {
    let t = text(&cube(5.0, 5.0, 5.0));
    let plane = line(&t, numbers(&t, "PLANE")[0]);
    let place: usize = plane.split('#').nth(1).unwrap().trim_end_matches(')').parse().unwrap();
    let old = line(&t, place).to_owned();
    let axes = old.split_once(",#").unwrap().1.split_once(',').unwrap().1;
    let t = set(&t, place, &format!("AXIS2_PLACEMENT_3D('',#9001,{axes}"));
    let t = more(&t, &["CARTESIAN_POINT('',(3.,3.,3.))"]);
    let import = get(&t);
    assert!(import.bodies.is_empty(), "{:?}", import.warnings);
}

/// How far an edge may be off its face follows the size of the part. The curve of a
/// wing of 1.2 m is 0.013 mm off in a public file.
#[test]
fn a_large_part_may_be_less_exact() {
    for (size, count) in [(5.0, 0), (300.0, 0), (800.0, 1)] {
        let t = text(&cube(size, size, size));
        let plane = line(&t, numbers(&t, "PLANE")[0]);
        let place: usize = plane.split('#').nth(1).unwrap().trim_end_matches(')').parse().unwrap();
        let axes = line(&t, place).split_once(",#").unwrap().1.split_once(',').unwrap().1;
        let t = set(&t, place, &format!("AXIS2_PLACEMENT_3D('',#9001,{axes}"));
        // One of the faces with x, y or z = 0, whichever comes first.
        let import = get(&more(&t, &["CARTESIAN_POINT('',(0.013,0.013,0.013))"]));
        assert_eq!(import.bodies.len(), count, "{size}: {:?}", import.warnings);
        assert_eq!(import.warnings.len(), 1);
        assert!(import.tolerances.iter().all(|t| (t - 0.013).abs() < 2e-4));
    }
}

/// A vertex of a cube is 0.005 mm beside its three edges. The body gets it with a
/// tolerance, and nobody hears of it.
#[test]
fn a_vertex_beside_its_edges_counts_for_the_tolerance() {
    let t = text(&cube(5.0, 5.0, 5.0));
    let corner = numbers(&t, "VERTEX_POINT")[0];
    let t =
        more(&set(&t, corner, "VERTEX_POINT('',#9001)"), &["CARTESIAN_POINT('',(0.005,0.,0.))"]);
    let import = get(&t);
    assert_eq!(import.bodies.len(), 1);
    assert!(import.tolerances[0] >= 0.004 || !import.warnings.is_empty());
}

/// OpenCASCADE writes such files when it has joined neighbouring faces into one.
#[test]
fn two_vertices_for_one_corner_become_one() {
    for (off, volume_off) in [(0.0, 1e-9), (2e-3, 0.1), (0.5, 0.0)] {
        let t = text(&cube(10.0, 10.0, 10.0));
        // The first edge gets a vertex of its own at its start.
        let edge = numbers(&t, "EDGE_CURVE")[0];
        let vertex = line(&t, edge).split_once("'',").unwrap().1.split_once(',').unwrap().0;
        let point = line(&t, vertex[1..].parse().unwrap()).split_once(",#").unwrap().1;
        let at = line(&t, point.trim_end_matches(')').parse().unwrap()).to_string();
        let (x, rest) = at.split_once(",(").unwrap().1.split_once(',').unwrap();
        let moved = format!("CARTESIAN_POINT('',({:?},{rest}", x.parse::<f64>().unwrap() + off);
        let new = line(&t, edge).replacen(vertex, "#9002", 1);
        let t = more(&set(&t, edge, &new), &[&moved, "VERTEX_POINT('',#9001)"]);
        let import = get(&t);
        if off > 0.1 {
            assert!(import.bodies.is_empty());
            let said = import.warnings[0].to_string();
            assert!(said.contains("do not follow each other"), "{said}");
            continue;
        }
        let [b] = &import.bodies[..] else { panic!("{:?}", import.warnings) };
        assert_eq!((b.vertex_count(), b.edge_count(), import.warnings.len()), (8, 12, 0));
        assert!((volume(b) - 1000.0).abs() <= volume_off, "{}", volume(b));
        check(b, 1.1 * off + 1e-9).unwrap();
        assert!((import.tolerances[0] - off).abs() < 1e-9, "{:?}", import.tolerances);
    }
}

#[test]
fn a_face_without_an_end_is_no_solid() {
    let t = text(&cylinder(&Frame::WORLD, 5.0, 10.0));
    let round = numbers(&t, "CYLINDRICAL_SURFACE")[0];
    let on = |id: &usize| line(&t, *id).contains(&format!("),#{round},"));
    let face = numbers(&t, "ADVANCED_FACE").into_iter().find(on).unwrap();
    let shell = numbers(&t, "CLOSED_SHELL")[0];
    let corner = numbers(&t, "VERTEX_POINT")[0];
    let new = set(&t, face, &format!("ADVANCED_FACE('',(#9002),#{round},.T.)"));
    let new = set(&new, shell, &format!("CLOSED_SHELL('',(#{face}))"));
    let bounds = [&*format!("VERTEX_LOOP('',#{corner})"), "FACE_BOUND('',#9001,.T.)"];
    assert!(get(&more(&new, &bounds)).bodies.is_empty());
}

// ------------------------------------------------- tubes that are wider than their ring

/// The standard wants two radii above zero, and a flag for the outer or the inner of the
/// two surfaces that such a tube makes. On the inner one the numbers start on the far side
/// of the axis, and the normal points towards the axis.
#[test]
fn a_tube_wider_than_its_ring_is_written_as_the_standard_says() {
    for (major, flag, sense, side) in [(3.0, ".T.", ".T.", 1.0), (-3.0, ".F.", ".F.", -1.0)] {
        let b = bulge(major, 5.0);
        let t = text(&b);
        assert!(numbers(&t, "TOROIDAL_SURFACE").is_empty());
        let round = numbers(&t, "DEGENERATE_TOROIDAL_SURFACE")[0];
        let (name, rest) = line(&t, round).split_once(",#").unwrap();
        let (place, sizes) = rest.split_once(',').unwrap();
        assert_eq!((name, sizes), ("DEGENERATE_TOROIDAL_SURFACE(''", &*format!("3.,5.,{flag})")));
        let on = |id: &usize| line(&t, *id).contains(&format!("),#{round},"));
        let face = numbers(&t, "ADVANCED_FACE").into_iter().find(on).unwrap();
        assert!(line(&t, face).ends_with(&format!("#{round},{sense})")));
        // The seam of the surface is the one of the face.
        let point = |id: &str| {
            let list = line(&t, id.parse().unwrap()).split_once(",(").unwrap().1;
            let mut x = list.trim_end_matches("))").split(',').map(|x| x.parse().unwrap());
            vec3(x.next().unwrap(), x.next().unwrap(), x.next().unwrap())
        };
        let axes: Vec<&str> = line(&t, place.parse().unwrap()).split(['#', ',', ')']).collect();
        let start = point(axes.iter().rfind(|x| x.parse::<usize>().is_ok()).unwrap()) * side;
        let ends = numbers(&t, "VERTEX_POINT");
        assert_eq!(ends.len(), 2);
        for v in ends {
            let p = point(line(&t, v).split(['#', ')']).nth(1).unwrap());
            let out = vec3(p.x, p.y, 0.0);
            assert!((out.dot(start) - out.norm()).abs() < 1e-9, "{p:?} {start:?}");
        }
        right_or_said(&t, bulge_volume(major, 5.0));
        assert_eq!(get(&t).warnings.len(), 0);
        // SolidWorks writes the inner one with a negative radius and the normal of the outer.
        if major < 0.0 {
            let t = set(&t, round, &format!("TOROIDAL_SURFACE('',#{place},-3.,5.)"));
            let new = line(&t, face).replace(",.F.)", ",.T.)");
            let t = set(&t, face, &new);
            assert!(right_volume(&t, bulge_volume(major, 5.0)));
            assert_eq!(get(&t).warnings.len(), 0);
        }
    }
}

/// A dome up to the point where the tube meets the axis, over a plane at the height `h`.
/// `form` is a flag, or `None` for a negative radius.
fn dome(major: f64, minor: f64, h: f64, form: Option<bool>) -> (String, f64) {
    let ring = if form == Some(true) { major } else { -major };
    let end = ring + (minor * minor - h * h).sqrt();
    let tip = (minor * minor - major * major).sqrt();
    let (surface, sense) = match form {
        Some(true) => (format!("DEGENERATE_TOROIDAL_SURFACE('',#4,{major:?},{minor:?},.T.)"), "T"),
        Some(false) => (format!("DEGENERATE_TOROIDAL_SURFACE('',#4,{major:?},{minor:?},.F.)"), "F"),
        None => (format!("TOROIDAL_SURFACE('',#4,{:?},{minor:?})", -major), "T"),
    };
    let lines = [
        "CARTESIAN_POINT('',(0.,0.,0.))".into(),
        "DIRECTION('',(0.,0.,1.))".into(),
        "DIRECTION('',(1.,0.,0.))".into(),
        "AXIS2_PLACEMENT_3D('',#1,#2,#3)".into(),
        surface,
        format!("CARTESIAN_POINT('',(0.,0.,{h:?}))"),
        "AXIS2_PLACEMENT_3D('',#6,#2,#3)".into(),
        "PLANE('',#7)".into(),
        format!("CIRCLE('',#7,{end:?})"),
        format!("CARTESIAN_POINT('',({end:?},0.,{h:?}))"),
        "VERTEX_POINT('',#10)".into(),
        "EDGE_CURVE('',#11,#11,#9,.T.)".into(),
        format!("CARTESIAN_POINT('',(0.,0.,{tip:?}))"),
        "VERTEX_POINT('',#13)".into(),
        "VERTEX_LOOP('',#14)".into(),
        "ORIENTED_EDGE('',*,*,#12,.T.)".into(),
        "EDGE_LOOP('',(#16))".into(),
        "FACE_OUTER_BOUND('',#17,.T.)".into(),
        "FACE_BOUND('',#15,.T.)".into(),
        format!("ADVANCED_FACE('',(#18,#19),#5,.{sense}.)"),
        "ORIENTED_EDGE('',*,*,#12,.F.)".into(),
        "EDGE_LOOP('',(#21))".into(),
        "FACE_OUTER_BOUND('',#22,.T.)".into(),
        "ADVANCED_FACE('',(#23),#8,.F.)".into(),
        "CLOSED_SHELL('',(#20,#24))".into(),
        "MANIFOLD_SOLID_BREP('',#25)".into(),
        "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into(),
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#27))\
         REPRESENTATION_CONTEXT('',''))"
            .into(),
        "ADVANCED_BREP_SHAPE_REPRESENTATION('',(#26),#28)".into(),
    ];
    let mut t = String::from("ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n");
    for (i, l) in lines.iter().enumerate() {
        let l: &String = l;
        t += &format!("#{}={l};\n", i + 1);
    }
    t += "ENDSEC;\nEND-ISO-10303-21;\n";
    // The integral of the area of the slices over the angle in the tube.
    let sum = |a: f64| {
        let (s, c) = heartwood::math::sin_cos(a);
        ring * ring * s + ring * minor * (a + s * c) + minor * minor * (s - s * s * s / 3.0)
    };
    let from = heartwood::math::atan2(h, (minor * minor - h * h).sqrt());
    let to = heartwood::math::atan2(tip, -ring);
    (t, PI * minor * (sum(to) - sum(from)))
}

/// The kernel knows such a point only on free-form surfaces.
#[test]
fn a_tube_up_to_the_point_on_its_axis_is_read() {
    for (major, minor, h) in [(0.05, 1.0, 0.2), (3.0, 5.0, 1.0), (4.9, 5.0, 0.3), (0.01, 0.5, 0.0)] {
        for form in [Some(true), Some(false), None] {
            let (t, want) = dome(major, minor, h, form);
            let import = get(&t);
            let [b] = &import.bodies[..] else { panic!("{:?}", import.warnings) };
            let got = volume(b);
            assert!((got - want).abs() < 1e-9 * want, "{major} {minor} {form:?}: {got} {want}");
            assert!(import.warnings.is_empty(), "{:?}", import.warnings);
        }
    }
}

// ------------------------------------------------------------------ the writer

/// The least angle about the axis of a ball between its seam and the places of a
/// hole, which has to be more than rounding.
fn seam_to_hole(ball: &Body, centre: Vec3) -> f64 {
    let t = text(ball);
    let file = File::parse(t.as_bytes()).unwrap();
    let place = |id: u64| {
        let (_, mut c) = file.record(file.get(id).unwrap()).unwrap();
        c.skip().unwrap();
        c.open().unwrap();
        vec3(c.real().unwrap(), c.real().unwrap(), c.real().unwrap())
    };
    // The surface of the ball starts at its seam.
    let round = file.entities().iter().find_map(|e| {
        let (name, mut c) = file.record(*e).unwrap();
        c.skip().ok()?;
        (name == b"SPHERICAL_SURFACE").then(|| c.reference().unwrap())
    });
    let (_, mut c) = file.record(file.get(round.unwrap()).unwrap()).unwrap();
    c.skip().unwrap();
    c.reference().unwrap();
    let (z, x) = (place(c.reference().unwrap()), place(c.reference().unwrap()));
    assert!(z.cross(Vec3::Z).norm() < 1e-9, "the axis has been changed");
    let hole = ball.edges().next().unwrap().1;
    let g = &hole.geom;
    let off = |i: usize| {
        let p = g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / 4000.0) - centre;
        x.cross(Vec3::new(p.x, p.y, 0.0).unit()).z
    };
    // The hole does not go round, so a hole beside the seam has one sign.
    let all: Vec<f64> = (0..=4000).map(off).collect();
    let (lo, hi) = all.iter().fold((1.0f64, -1.0f64), |r, &x| (r.0.min(x), r.1.max(x)));
    if lo * hi < 0.0 { hi.min(-lo) } else { lo.abs().min(hi.abs()) }
}

/// OpenCASCADE calls 103 of 2124 balls with a notch of a cylinder invalid, because the
/// hole touches the seam. `Plan::stops` promises `None` only for a line along an edge.
#[test]
fn a_seam_keeps_away_from_holes() {
    for (r, x, y) in [(5.0, 14.0, 0.0), (20.0, 23.0, 0.0), (90.0, 94.0, 0.0), (50.0, 59.0, 0.0)] {
        let rod = cylinder(&Frame::WORLD.at(vec3(x, y, -30.0)), r, 60.0);
        let b = boolean(&ball(Vec3::ZERO, 10.0), &rod, Op::Subtract).unwrap();
        let gap = seam_to_hole(&b, Vec3::ZERO);
        assert!(gap > 1e-6, "a rod of radius {r} at {x}: the seam is {gap:e} rad from the hole");
    }
}

/// How far the splines in a file are from the ball and the rod that they lie on.
fn worst_spline(t: &str, on: [&Surface; 2]) -> f64 {
    let file = File::parse(t.as_bytes()).unwrap();
    let mut worst = 0.0f64;
    for e in file.entities() {
        let mut point = |id: u64| {
            let (_, mut c) = file.record(file.get(id).unwrap())?;
            c.skip()?;
            c.open()?;
            Ok(vec3(c.real()?, c.real()?, c.real()?))
        };
        let Some(c) = BsplineCurve::read(&file, *e, &mut point).unwrap() else { continue };
        let c = c.to_nurbs().unwrap();
        let (lo, hi) = c.domain();
        for i in 0..=20_000 {
            let p = c.eval(lo + (hi - lo) * i as f64 / 20_000.0);
            worst = on.iter().fold(worst, |w, s| w.max(s.dist(p).abs()));
        }
    }
    worst
}

/// `span` measures three places of each piece against half of the tolerance.
#[test]
fn splines_stay_within_the_tolerance_that_was_asked_for() {
    let mut rng = Rng(77);
    for tolerance in [1e-2, 1e-3, 1e-5, 1e-7] {
        for _ in 0..40 {
            let r = 10.0f64.powf(3.0 * rng.unit() - 1.0);
            let away = r * (0.02 + 0.9 * rng.unit());
            let thin = (r - away) * (0.1 + 1.6 * rng.unit());
            let f = Frame::WORLD.at(vec3(away, 0.0, -3.0 * r));
            let rod = cylinder(&f, thin, 6.0 * r);
            let Ok(b) = boolean(&ball(Vec3::ZERO, r), &rod, Op::Subtract) else { continue };
            let mut out = Vec::new();
            write(&[&b], &WriteOptions { tolerance, ..options() }, &mut out).unwrap();
            let on = [&Surface::Sphere { f: Frame::WORLD, r }, &Surface::Cylinder { f, r: thin }];
            let off = worst_spline(std::str::from_utf8(&out).unwrap(), on);
            assert!(off <= tolerance, "{off:e} mm off with {tolerance:e} for {r} {away} {thin}");
        }
    }
}

// ----------------------------------------------------------------- random bodies

/// Bodies of every size, turned and far away, against formulas: a block with a round
/// hole, a ball with a cap cut off, a cone and a ring, and pairs of them side by side.
#[test]
fn random_bodies_of_every_size_come_back() {
    let mut rng = Rng(20261224);
    let units = [Unit::Millimetre, Unit::Centimetre, Unit::Metre, Unit::Inch];
    for i in 0..400 {
        let s = 10.0f64.powf(8.0 * rng.unit() - 3.0);
        let far = if i % 3 == 0 { 1e6 } else { s };
        let mut any = || 2.0 * rng.unit() - 1.0;
        let z = vec3(any(), any(), any());
        let f = Frame::from_z(vec3(any(), any(), any()) * far, z);
        let mut part = || 0.05 + 0.9 * rng.unit();
        let (a, b, c) = (s * part(), s * part(), s * part());
        let k = part();
        let (body, want) = match i % 4 {
            0 => {
                let r = 0.45 * k * a.min(b);
                let o = f.to_world(vec3(0.5 * a, 0.5 * b, -c));
                let hole = cylinder(&f.at(o), r, 3.0 * c);
                let cut = boolean(&block(&f, vec3(a, b, c)), &hole, Op::Subtract);
                (cut, a * b * c - PI * r * r * c)
            }
            1 => {
                let h = a * (1.0 + k);
                let o = f.to_world(vec3(-3.0 * a, -3.0 * a, h - a));
                let cut = boolean(
                    &sphere(&f, a),
                    &block(&f.at(o), vec3(6.0 * a, 6.0 * a, 3.0 * a)),
                    Op::Subtract,
                );
                (cut, PI * h * h * (a - h / 3.0))
            }
            2 => (Ok(cone(&f, a, k * a, c)), PI * c / 3.0 * a * a * (1.0 + k + k * k)),
            _ => (Ok(torus(&f, a, k * a)), 2.0 * PI * PI * a * (k * a) * (k * a)),
        };
        let Ok(body) = body else { continue };
        // Far away the coordinates have no more digits than this.
        let slack = 1e-9 * want + 1e-9 * mass(&body).area * (1.0 + far * 1e-6);
        let mut out = Vec::new();
        let unit = units[i / 4 % 4];
        let notes = write(&[&body], &WriteOptions { unit, ..options() }, &mut out).unwrap();
        assert!(notes.is_empty(), "{i}: {notes:?}");
        let import = read(&out).unwrap();
        assert!(import.warnings.is_empty(), "{i}: {:?}", import.warnings);
        assert_eq!(import.bodies.len(), 1, "{i}");
        let got = volume(&import.bodies[0]);
        assert!((got - want).abs() <= slack, "{i}: {got} and not {want}");
        assert_eq!(import.bodies[0].face_count(), body.face_count(), "{i}");
    }
}

// ----------------------------------------------------------------------- words

/// Part 21 allows the short names of ISO 10303, such as MNSLBR and ADVFC. Two of the
/// 332 public files have them.
#[test]
fn short_names_are_understood() {
    let mut t = text(&cube(1.0, 2.0, 3.0));
    let short = [
        ("MANIFOLD_SOLID_BREP", "MNSLBR"),
        ("CLOSED_SHELL", "CLSSHL"),
        ("ADVANCED_FACE", "ADVFC"),
        ("ADVANCED_BREP_SHAPE_REPRESENTATION", "ABSR"),
    ];
    for (long, name) in short {
        t = t.replace(&format!("={long}("), &format!("={name}("));
    }
    let import = get(&t);
    assert_eq!(import.bodies.len(), 1, "{:?}", import.warnings);
    assert!((volume(&import.bodies[0]) - 6.0).abs() < 1e-12);

    // Units and free-form curves are instances of several types at once.
    let mut body = block(&Frame::WORLD, vec3(4.0, 4.0, 2.0));
    let ring = torus(&Frame::from_z(vec3(0.0, 0.0, 1.0), vec3(0.0, 0.3, 1.0)), 2.0, 0.5);
    body = boolean(&body, &ring, Op::Subtract).unwrap();
    let mut out = Vec::new();
    write(&[&body], &WriteOptions { unit: Unit::Inch, ..options() }, &mut out).unwrap();
    let mut t = String::from_utf8(out).unwrap();
    let want = volume(&get(&t).bodies[0]);
    let short = [
        ("B_SPLINE_CURVE_WITH_KNOTS", "BSCWK"),
        ("CARTESIAN_POINT", "CRTPNT"),
        ("AXIS2_PLACEMENT_3D", "A2PL3D"),
        ("TOROIDAL_SURFACE", "TRDSRF"),
        ("EDGE_CURVE", "EDGCRV"),
        ("CONVERSION_BASED_UNIT", "CNBSUN"),
        ("LENGTH_UNIT", "LNGUNT"),
        ("PLANE_ANGLE_UNIT", "PLANUN"),
        ("SI_UNIT", "SUNT"),
        ("NAMED_UNIT", "NMDUNT"),
        ("GLOBAL_UNIT_ASSIGNED_CONTEXT", "GUAC"),
    ];
    for (long, name) in short {
        assert!(t.contains(&format!("{long}(")), "{long}");
        for before in ["=", "(", ")", " "] {
            t = t.replace(&format!("{before}{long}("), &format!("{before}{name}("));
        }
    }
    let import = get(&t);
    assert_eq!(import.warnings.len(), 0, "{:?}", import.warnings);
    assert_eq!(volume(&import.bodies[0]), want);
}

/// Colours and layers are gone after reading, and nobody should have to find that out.
#[test]
fn colours_and_layers_that_are_left_out_are_named() {
    let t = text(&cube(1.0, 2.0, 3.0));
    let colour = "#9001=STYLED_ITEM('',(),#1);\n#9002=STYLED_ITEM('',(),#1);\n";
    let layer = "#9003=PRESENTATION_LAYER_ASSIGNMENT('walls','',(#1));\n";
    for (more, want) in [
        (String::new(), None),
        (colour.into(), Some("the colours of this file")),
        (layer.into(), Some("the layers of this file")),
        (format!("{layer}{colour}"), Some("the colours and layers of this file")),
    ] {
        let import = get(&t.replacen("ENDSEC;\nEND-ISO", &format!("{more}ENDSEC;\nEND-ISO"), 1));
        assert_eq!(import.bodies.len(), 1);
        assert_eq!(import.warnings.len(), want.iter().len(), "{:?}", import.warnings);
        for (w, want) in import.warnings.iter().zip(want) {
            assert!(w.message.starts_with(want), "{}", w.message);
            assert!(w.message.contains("left out") && w.instance.is_some_and(|i| i > 9000));
        }
    }
}
