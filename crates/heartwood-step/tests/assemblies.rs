//! Parts that are placed in other parts, and the units they are drawn in.

mod common;

use common::*;
use heartwood::mass::{mass, volume};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::primitives::*;
use heartwood::{Body, Placed};
use heartwood_step::{
    Assembly, Child, ErrorKind, Import, Part, ReadOptions, Solid, Unit, WriteOptions, read,
    read_assembly, write, write_assembly,
};
use std::collections::HashSet;
use std::f64::consts::PI;
use std::sync::Arc;

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &WriteOptions::default(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn get(t: &str) -> Import {
    read(t.as_bytes()).unwrap()
}

/// The number of the first instance of a kind.
fn number(t: &str, name: &str) -> usize {
    let line = t.lines().find(|l| l.contains(&format!("={name}("))).unwrap();
    line[1..].split_once('=').unwrap().0.parse().unwrap()
}

fn more(t: &str, lines: &str) -> String {
    t.replace("ENDSEC;\nEND-ISO", &format!("{lines}ENDSEC;\nEND-ISO"))
}

/// A block of 1 x 2 x 3 that another representation shows once more, moved by
/// `target`, which is instance 9010.
fn mapped(target: &str) -> String {
    let t = text(&block_between(Vec3::ZERO, vec3(1.0, 2.0, 3.0)));
    let shape = number(&t, "ADVANCED_BREP_SHAPE_REPRESENTATION");
    let context = t.split(&format!("#{shape}=")).nth(1).unwrap();
    let context = context.split(");").next().unwrap().rsplit(',').next().unwrap();
    more(
        &t,
        &format!(
            "#9000=REPRESENTATION_MAP(#9001,#{shape});\n\
             #9001=AXIS2_PLACEMENT_3D('',#9002,$,$);\n\
             #9002=CARTESIAN_POINT('',(0.,0.,0.));\n\
             #9003=MAPPED_ITEM('',#9000,#9010);\n\
             #9004=SHAPE_REPRESENTATION('',(#9003),{context});\n\
             #9005=DIRECTION('',(1.,0.,0.));\n\
             #9006=DIRECTION('',(0.,1.,0.));\n\
             #9007=DIRECTION('',(0.,0.,1.));\n\
             #9008=DIRECTION('',(0.,0.,-1.));\n\
             #9009=CARTESIAN_POINT('',(100.,0.,0.));\n\
             #9010={target};\n"
        ),
    )
}

#[test]
fn a_part_placed_with_a_scale_has_its_place_and_size() {
    let at = |target: &str| {
        let import = get(&mapped(target));
        assert!(import.warnings.is_empty(), "{target}: {:?}", import.warnings);
        assert_eq!(import.bodies.len(), 1, "{target}");
        let m = mass(&import.bodies[0]);
        (m.volume, m.centroid)
    };
    let near = |got: (f64, Vec3), v: f64, c: Vec3| {
        assert!((got.0 - v).abs() < 1e-9 && got.1.dist(c) < 1e-9, "{got:?}");
    };
    let whole = "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9005,#9006,#9009,2.,#9007)";
    near(at(whole), 48.0, vec3(101.0, 2.0, 3.0));
    // A shape may list the operator, as OpenCASCADE does.
    let listed = get(&mapped(whole).replace("(#9003)", "(#9003,#9010)"));
    assert!(listed.warnings.is_empty(), "{:?}", listed.warnings);
    // Everything but the origin may be left out.
    let bare = "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',$,$,#9009,$,$)";
    near(at(bare), 6.0, vec3(100.5, 1.0, 1.5));
    // x to y, y to z and z to x.
    let turned = "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9006,#9007,#9009,1.,#9005)";
    near(at(turned), 6.0, vec3(101.5, 0.5, 1.0));
    // The third axis may be left out where the other two say what it is.
    let cross = "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9006,#9007,#9009,1.,$)";
    near(at(cross), 6.0, vec3(101.5, 0.5, 1.0));
    // A mirror image.
    let mirror = "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9005,#9006,#9009,1.,#9008)";
    near(at(mirror), 6.0, vec3(100.5, 1.0, -1.5));
    // OpenCASCADE writes a mirror image as a scale of -1, which turns every axis around.
    let around = "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9005,#9006,#9009,-2.,#9007)";
    near(at(around), 48.0, vec3(99.0, -2.0, -3.0));
    // With the name and description of the transformation.
    let long = "CARTESIAN_TRANSFORMATION_OPERATOR_3D('','',$,#9005,#9006,#9009,2.,#9007)";
    near(at(long), 48.0, vec3(101.0, 2.0, 3.0));
}

/// Features of a part and representations that belong to nothing repeat what the part has.
#[test]
fn a_solid_that_several_representations_list_belongs_to_the_part() {
    let t = text(&block_between(Vec3::ZERO, vec3(1.0, 2.0, 3.0)));
    let shape = number(&t, "ADVANCED_BREP_SHAPE_REPRESENTATION");
    let whole = t.lines().find(|l| l.starts_with(&format!("#{shape}="))).unwrap();
    let (solid, face) = (number(&t, "MANIFOLD_SOLID_BREP"), number(&t, "ADVANCED_FACE"));
    let context = whole.trim_end_matches(");").rsplit(',').next().unwrap();
    let part = number(&t, "PRODUCT_DEFINITION_SHAPE");
    let list = |more: &str| format!("#9000=SHAPE_REPRESENTATION('',(#{solid}{more}),{context});\n");
    let feature = format!(
        "#9001=SHAPE_ASPECT('','',#{part},.T.);\n#9002=PROPERTY_DEFINITION('','',#9001);\n\
         #9003=SHAPE_DEFINITION_REPRESENTATION(#9002,#9000);\n"
    );
    for lines in [list(""), list(&format!(",#{face}")) + &feature] {
        let import = get(&more(&t, &lines));
        assert_eq!(import.bodies.len(), 1, "{lines}");
        assert!(import.warnings.is_empty(), "{:?}", import.warnings);
        // The first list that has it counts when no part does.
        let alone = more(&t.replace(&format!("#{solid})"), ")").replace(",)", ")"), &lines);
        let import = get(&alone);
        assert_eq!(import.bodies.len(), 1, "{lines}");
        assert_eq!(import.warnings.len(), lines.contains("ASPECT") as usize, "{alone}");
    }
    // Two products may have the same solid.
    let b = Assembly::of("", [("A", &sphere(&Frame::WORLD, 1.0))]);
    let two = Assembly {
        parts: vec![b.parts[0].clone(), Part { name: "B".into(), ..b.parts[0].clone() }],
        roots: vec![0, 1],
        ..b
    };
    assert_eq!(get(&write_tree(&two, Unit::Millimetre)).bodies.len(), 2);
}

/// Files with dimensions have many surfaces and lists of numbers that belong to a feature.
/// They take nothing away from the parts, so nobody has to hear of them.
#[test]
fn what_a_feature_has_besides_solids_is_no_lost_part() {
    let t = text(&block_between(Vec3::ZERO, vec3(1.0, 2.0, 3.0)));
    let shape = number(&t, "ADVANCED_BREP_SHAPE_REPRESENTATION");
    let whole = t.lines().find(|l| l.starts_with(&format!("#{shape}="))).unwrap();
    let context = whole.trim_end_matches(");").rsplit(',').next().unwrap();
    let (part, face) = (number(&t, "PRODUCT_DEFINITION_SHAPE"), number(&t, "ADVANCED_FACE"));
    let lines = format!(
        "#9001=SHAPE_ASPECT('','',#{part},.T.);\n#9002=PROPERTY_DEFINITION('','',#9001);\n\
         #9003=SHAPE_DEFINITION_REPRESENTATION(#9002,#9004);\n\
         #9004=SHAPE_REPRESENTATION('',(#9005),{context});\n\
         #9005=SHELL_BASED_SURFACE_MODEL('',(#9006));\n#9006=OPEN_SHELL('',(#{face}));\n\
         #9007=SHAPE_DEFINITION_REPRESENTATION(#9002,#9008);\n\
         #9008=SHAPE_REPRESENTATION_WITH_PARAMETERS('',(),{context});\n"
    );
    let import = get(&more(&t, &lines));
    assert_eq!(import.bodies.len(), 1);
    let words: Vec<&str> = import.warnings.iter().map(|w| &w.message[..]).collect();
    let open = "solid #9005 was left out: the faces do not close: 4 edges belong to one face only";
    assert_eq!(words, [open]);
}

/// A product can have a representation that places another one of the same product.
#[test]
fn representations_of_one_product_stay_apart_where_one_places_the_other() {
    let turned = "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9006,#9007,#9009,1.,#9005)";
    let t = mapped(turned);
    let part = number(&t, "PRODUCT_DEFINITION_SHAPE");
    let import =
        get(&more(&t, &format!("#9020=SHAPE_DEFINITION_REPRESENTATION(#{part},#9004);\n")));
    assert_eq!((import.bodies.len(), import.warnings.len()), (1, 0));
    assert!(mass(&import.bodies[0]).centroid.dist(vec3(101.5, 0.5, 1.0)) < 1e-9);
}

#[test]
fn a_copy_that_has_no_place_is_named_and_the_others_stay() {
    let b = block_between(Vec3::ZERO, vec3(1.0, 2.0, 3.0));
    let mut kit = Assembly::of("Kit", [("A", &b), ("B", &sphere(&Frame::WORLD, 1.0))]);
    for i in 1..4 {
        let to = Transform::translate(vec3(10.0 * i as f64, 0.0, 0.0));
        kit.parts[2].children.push(child(0, "", to));
    }
    let t = write_tree(&kit, Unit::Millimetre);
    let last = t.rfind("=CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(").unwrap();
    let start = t[..last].rfind('\n').unwrap() + 1;
    // The relationship with the motion is the line before.
    let start = t[..start - 1].rfind('\n').unwrap() + 1;
    let end = last + t[last..].find('\n').unwrap() + 1;
    let import = get(&format!("{}{}", &t[..start], &t[end..]));
    assert_eq!(import.bodies.len(), 4);
    assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    let m =
        "the file does not say where the assembly has this part; this copy of the part is left out";
    assert_eq!(import.warnings[0].message, m);
}

#[test]
fn a_placement_that_cannot_be_read_says_what_became_of_the_part() {
    for target in [
        "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9005,#9006,#9009,0.,#9007)",
        "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9005,#9006,#9009,-1.E9,#9007)",
        "OFFSET_BLOB('')",
    ] {
        let import = get(&mapped(target));
        assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
        let m = &import.warnings[0].message;
        assert!(m.ends_with("the parts under it are left where they were drawn"), "{m}");
        assert!((volume(&import.bodies[0]) - 6.0).abs() < 1e-9);
    }
}

/// Copies of one body are written and read as that: the solid is there once, and all
/// places share it. A mirror image or another size has a solid of its own.
#[test]
fn copies_share_their_solid_in_the_file_and_after_it() {
    let mut rng = Rng(3);
    let plate = Placed::from(plate(3));
    let pin = Placed::from(cylinder(&Frame::WORLD, 2.0, 9.0));
    let mirror = Transform::mirror(vec3(1.0, 2.0, 3.0), vec3(1.0, 0.3, 0.2));
    let mut copies = vec![("Plate", plate.clone()), ("Pin", pin.moved(&rng.turn()))];
    for i in 0..60 {
        let mut t = rng.turn();
        if i % 3 == 1 {
            t = t.after(&mirror);
        }
        if i % 5 == 2 {
            t = t.after(&Transform::scale(Vec3::ZERO, 1.7));
        }
        copies.push(("Plate", plate.moved(&t)));
    }
    let list = || copies.iter().map(|(name, p)| (*name, p));
    let a = Assembly::of_copies("Rack", list());
    assert_eq!((a.solids.len(), a.parts.len(), a.count()), (2, 3, 62));
    let t = write_tree(&a, Unit::Inch);
    // The plate as it is, mirrored, larger, and both.
    assert_eq!(t.matches("=MANIFOLD_SOLID_BREP(").count(), 5);
    let import = get(&t);
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    assert_eq!(import.bodies.len(), copies.len());
    for (got, (name, want)) in import.bodies.iter().zip(&copies) {
        let (m, n) = (got.mass(), want.mass());
        assert!((m.volume - n.volume).abs() < 1e-9 * n.volume, "{name}");
        assert!(m.centroid.dist(n.centroid) < 1e-7, "{name}: {:?} {:?}", m.centroid, n.centroid);
        assert!(got.bbox().min.dist(want.bbox().min) < 1e-6, "{name}");
    }
    assert_eq!(import.names.iter().filter(|n| *n == "Plate").count(), 61);
    let solids: HashSet<_> = import.bodies.iter().map(|b| Arc::as_ptr(b.original())).collect();
    assert_eq!(solids.len(), 5);

    // Bodies that nobody shares stay parts where they are, as before.
    let alone = [("A", plate.moved(&mirror)), ("B", pin.clone())];
    let a = Assembly::of_copies("Two", alone.iter().map(|(n, p)| (*n, p)));
    assert!(a.placed().iter().all(|p| p.motion == Transform::IDENTITY));
    let one = Assembly::of_copies("One", [("", &pin.moved(&mirror))]);
    assert_eq!((one.parts.len(), &one.parts[0].name[..]), (1, "One"));
}

#[test]
fn a_part_that_the_file_does_not_have_is_named() {
    let b = block_between(Vec3::ZERO, vec3(1.0, 2.0, 3.0));
    let kit = Assembly::of("Kit", [("A", &b), ("B", &b)]);
    let t = write_tree(&kit, Unit::Millimetre);
    let at = t.rfind("=NEXT_ASSEMBLY_USAGE_OCCURRENCE(").unwrap();
    let end = at + t[at..].find(";\n").unwrap();
    let line = &t[at..end];
    let last = line.rsplit(',').nth(1).unwrap();
    let broken = t.replace(line, &line.replace(&format!(",{last},"), ",#99999,"));
    assert_ne!(t, broken);
    let import = get(&broken);
    assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    let w = &import.warnings[0];
    assert!(w.message.contains("#99999, which is not in the file"), "{w}");
    assert_eq!(w.kind, ErrorKind::Missing);
}

#[test]
fn a_file_without_units_says_that_millimetres_are_assumed() {
    let b = block_between(Vec3::ZERO, vec3(1.0, 2.0, 3.0));
    let t = text(&b);
    let context = "GLOBAL_UNIT_ASSIGNED_CONTEXT((";
    let at = t.find(context).unwrap() + context.len();
    // The unit of length is the first of three.
    let comma = at + t[at..].find(',').unwrap() + 1;
    let two = format!("{}{}{}", &t[..at], &t[comma..], "");
    let none = "the file names no unit of length; millimetres are assumed";
    let first = get(&two);
    assert_eq!(first.warnings.len(), 1, "{:?}", first.warnings);
    assert_eq!(first.warnings[0].message, none);
    same(&b, &first.bodies[0], 1e-7).unwrap();
    // Without any context, and without any representation.
    let shape = number(&t, "ADVANCED_BREP_SHAPE_REPRESENTATION");
    let line = t.lines().find(|l| l.starts_with(&format!("#{shape}="))).unwrap();
    let alone = get(&t.replace(line, ""));
    let words: Vec<&str> = alone.warnings.iter().map(|w| &w.message[..]).collect();
    assert_eq!(words, [&format!("#{shape} does not exist")[..], none]);

    // One solid is in a representation in centimetres, and the other in none.
    let two = [&b, &sphere(&Frame::WORLD, 1.0)];
    let mut out = Vec::new();
    write(&two, &WriteOptions::default(), &mut out).unwrap();
    let t = String::from_utf8(out).unwrap();
    let shape = number(&t, "ADVANCED_BREP_SHAPE_REPRESENTATION");
    let line = t.lines().find(|l| l.starts_with(&format!("#{shape}="))).unwrap();
    let last = line.split("),#").next().unwrap().rsplit(',').next().unwrap();
    let metres = t.replace(line, &line.replace(&format!(",{last})"), ")"));
    let metres = metres.replace("SI_UNIT(.MILLI.,.METRE.)", "SI_UNIT(.CENTI.,.METRE.)");
    let own = line.trim_end_matches(");").rsplit(',').next().unwrap();
    let context = metres.lines().find(|l| l.starts_with(&format!("{own}="))).unwrap();
    let context = context.split_once('=').unwrap().1;
    let and = |unit: &str| {
        let second = "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.DECI.,.METRE.))";
        let other = format!(
            "#9001={second};\n#9002={}\n#9003=SHAPE_REPRESENTATION('',(),#9002);\n",
            context.replacen("GLOBAL_UNIT_ASSIGNED_CONTEXT((#", unit, 1)
        );
        get(&more(&metres, &other))
    };
    // As long as all shapes of the file have the same units, nothing is assumed.
    let same = "GLOBAL_UNIT_ASSIGNED_CONTEXT((#";
    for import in [get(&metres), and(same)] {
        assert_eq!(import.bodies.len(), 2);
        assert!(import.warnings.is_empty(), "{:?}", import.warnings);
        assert!((volume(&import.bodies[0]) - 6000.0).abs() < 1e-6);
        assert!((volume(&import.bodies[1]) - 4000.0 * PI / 3.0).abs() < 1e-6);
    }
    let import = and("GLOBAL_UNIT_ASSIGNED_CONTEXT((#9001),(#");
    assert_eq!(import.bodies.len(), 2);
    assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    let m = &import.warnings[0].message;
    assert!(m.contains("1 solid is in no representation"), "{m}");
}

fn write_tree(a: &Assembly, unit: Unit) -> String {
    let opts = WriteOptions { unit, ..Default::default() };
    let mut out = Vec::new();
    assert!(write_assembly(a, &opts, &mut out).unwrap().is_empty());
    // For a look at it with other programs.
    if let Ok(dir) = std::env::var("HEARTWOOD_SAMPLES") {
        let name = std::thread::current().name().unwrap().to_string();
        std::fs::write(format!("{dir}/{name}_{unit:?}.step"), &out).unwrap();
    }
    String::from_utf8(out).unwrap()
}

fn read_tree(t: &str) -> Assembly {
    let (a, warnings) = read_assembly(t.as_bytes(), &ReadOptions::default()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    a
}

fn solid(name: &str, body: Body) -> Solid {
    Solid { body: body.into(), name: name.into(), tolerance: 0.0 }
}

fn child(part: usize, name: &str, motion: Transform) -> Child {
    Child { part, name: name.into(), motion }
}

fn close(a: &Transform, b: &Transform) -> bool {
    let cols = a.cols.iter().zip(&b.cols).all(|(a, b)| a.dist(*b) < 1e-12);
    cols && a.t.dist(b.t) < 1e-9 && (a.scale - b.scale).abs() < 1e-12
}

/// A bolt that is used in two sizes of group, and a plate under them.
fn machine() -> Assembly {
    let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(1.0, 1.0, 0.3), 0.7);
    let bolts = (0..100).map(|i| {
        let to = Transform::translate(vec3(10.0 * i as f64, 0.0, 0.1));
        child(0, &format!("Bolt {i}"), to.after(&turn))
    });
    Assembly {
        solids: vec![
            solid("Shaft", cylinder(&Frame::WORLD, 2.0, 9.0)),
            solid("Head", block_between(vec3(-3.0, -3.0, 9.0), vec3(3.0, 3.0, 12.0))),
            solid("", block_between(Vec3::ZERO, vec3(80.0, 50.0, 5.0))),
        ],
        parts: vec![
            Part { name: "Bolt".into(), solids: vec![0, 1], children: vec![] },
            Part { name: "Row's \\ Größe".into(), solids: vec![], children: bolts.collect() },
            Part { name: "Plate".into(), solids: vec![2], children: vec![] },
            Part {
                name: "Machine".into(),
                solids: vec![],
                children: vec![
                    child(2, "", Transform::IDENTITY),
                    child(1, "Left", Transform::translate(vec3(0.0, 9.0, 5.0))),
                    child(1, "Right", turn),
                    child(0, "Spare", Transform::translate(vec3(0.0, 0.0, 99.0))),
                ],
            },
        ],
        roots: vec![3],
    }
}

#[test]
fn a_nested_assembly_keeps_its_names_its_tree_and_its_places() {
    let a = machine();
    for unit in [Unit::Millimetre, Unit::Centimetre, Unit::Metre, Unit::Inch] {
        let t = write_tree(&a, unit);
        assert_eq!(t.matches("=MANIFOLD_SOLID_BREP(").count(), 3, "each solid is there once");
        assert_eq!(t.matches("=PRODUCT(").count(), 4);
        let b = read_tree(&t);
        assert_eq!((b.solids.len(), b.parts.len(), b.roots.len()), (3, 4, 1));
        let mut todo = vec![(3, b.roots[0])];
        while let Some((i, j)) = todo.pop() {
            let (p, q) = (&a.parts[i], &b.parts[j]);
            assert_eq!((&p.name, p.children.len()), (&q.name, q.children.len()));
            for (&s, &t) in p.solids.iter().zip(&q.solids) {
                assert_eq!(a.solids[s].name, b.solids[t].name);
                same(&a.solids[s].body, &b.solids[t].body, 1e-7).unwrap();
            }
            for (c, d) in p.children.iter().zip(&q.children) {
                assert_eq!(c.name, d.name);
                assert!(close(&c.motion, &d.motion), "{:?} {:?}", c.motion, d.motion);
                todo.push((c.part, d.part));
            }
        }
        assert_eq!((a.count(), a.placed().len()), (403, 403));
        assert_eq!((b.count(), b.placed().len()), (403, 403));
        let import = get(&t);
        assert_eq!(import.bodies.len(), 403);
        assert_eq!(import.names[..3], ["Plate", "Shaft", "Head"]);
    }
}

/// A STEP placement cannot change the size, so these need copies of the part.
#[test]
fn parts_in_other_sizes_and_mirrored_parts_keep_their_places() {
    let corners = [vec2(1.0, 0.0), vec2(5.0, 1.0), vec2(1.0, 3.0)];
    let bevel = prism(&Frame::from_z(vec3(1.0, 2.0, 3.0), vec3(0.3, 0.1, 1.0)), &corners, 7.0);
    let turn = Transform::rotate(Vec3::ZERO, vec3(0.2, 1.0, 0.3), 1.1);
    let mirror = Transform::mirror(vec3(3.0, 0.0, 0.0), vec3(1.0, 2.0, 0.5));
    let twice = Transform::scale(vec3(1.0, 1.0, 1.0), 2.0);
    let part = |name: &str, solids, children| Part { name: name.into(), solids, children };
    let a = Assembly {
        solids: vec![solid("Bevel", bevel), solid("Ball", sphere(&Frame::WORLD, 1.5))],
        parts: vec![
            part("Bevel", vec![0], vec![]),
            // A part with a solid of its own and another part in it.
            part("Pair", vec![1], vec![child(0, "a", turn), child(0, "b", mirror)]),
            part(
                "All",
                vec![],
                vec![
                    child(1, "1", Transform::IDENTITY),
                    child(1, "2", twice),
                    child(1, "3", mirror.after(&turn)),
                    child(1, "4", twice.after(&mirror)),
                    child(1, "5", turn.after(&twice)),
                ],
            ),
        ],
        roots: vec![2],
    };
    let t = write_tree(&a, Unit::Millimetre);
    // Four forms of each: in two sizes, and as a mirror image or not.
    assert_eq!(t.matches("=MANIFOLD_SOLID_BREP(").count(), 8);
    let b = read_tree(&t);
    let (p, q) = (a.placed(), b.placed());
    assert_eq!((p.len(), q.len()), (15, 15));
    for (p, q) in p.iter().zip(&q) {
        same(&a.body(p), &b.body(q), 1e-7).unwrap();
        assert_eq!(a.name(p), b.name(q));
    }
}

#[test]
fn bodies_with_names_become_an_assembly() {
    let (one, two) = (sphere(&Frame::WORLD, 1.0), block_between(Vec3::ZERO, vec3(1.0, 2.0, 3.0)));
    let names = ["Ball", "Block", "Ball"];
    let bodies = [&one, &two, &one];
    let a = Assembly::of("Toys", names.into_iter().zip(bodies));
    let t = write_tree(&a, Unit::Millimetre);
    let b = read_tree(&t);
    assert_eq!(b.parts[b.roots[0]].name, "Toys");
    let import = get(&t);
    assert_eq!(import.names, names);
    // Two parts have the same name, but no two have the same id.
    for id in ["'Ball','Ball'", "'Ball (2)','Ball'", "'Block','Block'", "'Toys','Toys'"] {
        assert_eq!(t.matches(&format!("=PRODUCT({id},")).count(), 1, "{id}");
    }
    let alone = read_tree(&write_tree(&Assembly::of("Toys", [("Ball", &one)]), Unit::Inch));
    assert_eq!((alone.parts.len(), alone.parts[0].name.as_str()), (1, "Ball"));
    same(&one, &alone.solids[0].body, 1e-7).unwrap();
    // Nothing at all is a file as well.
    write_tree(&Assembly::of("Toys", []), Unit::Millimetre);
}

#[test]
fn an_assembly_that_makes_no_sense_is_not_written() {
    let ball = || vec![solid("", sphere(&Frame::WORLD, 1.0))];
    let part = |solids, children| Part { name: String::new(), solids, children };
    let still = Transform::IDENTITY;
    let flat = Transform { scale: 0.0, ..still };
    let gone = Transform { t: vec3(f64::NAN, 0.0, 0.0), ..still };
    let wrong = [
        (vec![part(vec![1], vec![])], vec![0]),
        (vec![part(vec![0], vec![])], vec![1]),
        (vec![part(vec![0], vec![child(0, "", still)])], vec![0]),
        (vec![part(vec![], vec![child(1, "", still)]), part(vec![0], vec![])], vec![0]),
        (vec![part(vec![0], vec![]), part(vec![], vec![child(0, "", flat)])], vec![1]),
        (vec![part(vec![0], vec![]), part(vec![], vec![child(0, "", gone)])], vec![1]),
    ];
    for (parts, roots) in wrong {
        let a = Assembly { solids: ball(), parts, roots };
        write_assembly(&a, &WriteOptions::default(), std::io::sink()).unwrap_err();
    }
    // Each level places the one below in two sizes, and no two products of
    // the sizes are the same.
    let mut parts = vec![part(vec![0], vec![])];
    for i in 0..40 {
        let size = |s: f64| child(i, "", Transform::scale(Vec3::ZERO, s));
        parts.push(part(
            vec![],
            vec![size(1.0 + 0.01 / (i + 1) as f64), size(0.99 - 1e-4 * i as f64)],
        ));
    }
    let a = Assembly { solids: ball(), roots: vec![parts.len() - 1], parts };
    let e = write_assembly(&a, &WriteOptions::default(), std::io::sink()).unwrap_err();
    assert!(e.to_string().contains("too many sizes"), "{e}");
}

/// The names and the tree that OpenCASCADE wrote.
#[test]
fn an_assembly_of_opencascade_comes_with_its_tree() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/assembly.step");
    let text = String::from_utf8(std::fs::read(path).unwrap()).unwrap();
    let a = read_tree(&text);
    assert_eq!((a.solids.len(), a.parts.len(), a.roots.len(), a.count()), (2, 5, 1, 3));
    let top = &a.parts[a.roots[0]];
    assert_eq!(top.name, "Open CASCADE STEP translator 8.0 8");
    assert_eq!(top.children.len(), 2);
    let b = read_tree(&write_tree(&a, Unit::Millimetre));
    for (p, q) in a.placed().iter().zip(&b.placed()) {
        same(&a.body(p), &b.body(q), 1e-7).unwrap();
        assert_eq!(a.name(p), b.name(q));
    }
}
