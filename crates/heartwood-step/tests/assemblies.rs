//! Parts that are placed in other parts, and the units they are drawn in.

mod common;

use common::*;
use heartwood::Body;
use heartwood::mass::{mass, volume};
use heartwood::math::Vec3;
use heartwood::math::vec::vec3;
use heartwood::primitives::*;
use heartwood_step::{Import, WriteOptions, read, write};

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
    // With the name and description of the transformation.
    let long = "CARTESIAN_TRANSFORMATION_OPERATOR_3D('','',$,#9005,#9006,#9009,2.,#9007)";
    near(at(long), 48.0, vec3(101.0, 2.0, 3.0));
}

#[test]
fn a_placement_that_cannot_be_read_says_what_became_of_the_part() {
    for target in [
        "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9005,#9006,#9009,0.,#9007)",
        "CARTESIAN_TRANSFORMATION_OPERATOR_3D('',#9005,#9006,#9009,-2.,#9007)",
        "OFFSET_BLOB('')",
    ] {
        let import = get(&mapped(target));
        assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
        let m = &import.warnings[0].message;
        assert!(m.ends_with("the parts under it are left where they were drawn"), "{m}");
        assert!((volume(&import.bodies[0]) - 6.0).abs() < 1e-9);
    }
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
    assert_eq!(alone.warnings.len(), 1, "{:?}", alone.warnings);
    assert_eq!(alone.warnings[0].message, none);

    // One solid is in a representation in inches, and the other in none.
    let two = [&b, &sphere(&heartwood::math::Frame::WORLD, 1.0)];
    let mut out = Vec::new();
    write(&two, &WriteOptions::default(), &mut out).unwrap();
    let t = String::from_utf8(out).unwrap();
    let shape = number(&t, "ADVANCED_BREP_SHAPE_REPRESENTATION");
    let line = t.lines().find(|l| l.starts_with(&format!("#{shape}="))).unwrap();
    let last = line.split("),#").next().unwrap().rsplit(',').next().unwrap();
    let metres = t.replace(line, &line.replace(&format!(",{last})"), ")"));
    let metres = metres.replace("SI_UNIT(.MILLI.,.METRE.)", "SI_UNIT(.CENTI.,.METRE.)");
    let import = get(&metres);
    assert_eq!(import.bodies.len(), 2);
    assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    let m = &import.warnings[0].message;
    assert!(m.contains("1 solid is in no representation"), "{m}");
    assert!((volume(&import.bodies[0]) - 6000.0).abs() < 1e-6);
}
