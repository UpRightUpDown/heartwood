//! A reference to an instance of the wrong type is an error that names both types and
//! the line. Nothing may come out changed without a word.

mod common;

use common::*;
use heartwood::boolean::{subtract, union};
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::primitives::*;
use heartwood::{Body, Placed};
use heartwood_step::{
    Assembly, Import, ReadOptions, Unit, Warning, WriteOptions, read, read_assembly, write,
    write_assembly,
};
use std::collections::BTreeMap;

/// From where to where a reference goes in its line.
type Reference = (usize, usize);

/// The parts of a line such as `#7=LINE('',#5,#6);`: its number, its type and where its
/// references are. The type of a complex instance is a bracket and the first of its types.
fn parts(line: &str) -> Option<(&str, &str, Vec<Reference>)> {
    let (id, rest) = line.strip_prefix('#')?.split_once('=')?;
    let from = line.len() - rest.len();
    let bracket = usize::from(rest.starts_with('('));
    let name = &rest[..bracket + rest[bracket..].find('(')?];
    let bytes = line.as_bytes();
    let mut refs = Vec::new();
    for (i, _) in line.match_indices('#').filter(|(i, _)| *i > from) {
        let digits = bytes[i + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
        refs.push((i, i + 1 + digits));
    }
    Some((id, name, refs))
}

/// The file with another line in one place.
fn with(lines: &[&str], at: usize, new: &str) -> String {
    let mut file = lines.to_vec();
    file[at] = new;
    file.join("\n")
}

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &WriteOptions::default(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

/// The names of the parts, and the name, the volume and the centre of each body. `None`
/// when there is a word about something wrong.
type Seen = (Vec<String>, Vec<(String, [f64; 4])>);
fn seen(t: &str) -> Option<Seen> {
    let (a, warnings) = read_assembly(t.as_bytes(), &ReadOptions::default()).ok()?;
    if !warnings.is_empty() {
        return None;
    }
    let one = |p| {
        let m = a.body(&p).mass();
        (a.name(&p).to_string(), [m.volume, m.centroid.x, m.centroid.y, m.centroid.z])
    };
    let bodies = a.placed().into_iter().map(one).collect();
    Some((a.parts.iter().map(|p| p.name.clone()).collect(), bodies))
}

fn same(a: &Seen, b: &Seen) -> bool {
    let near = |x: &[f64; 4], y: &[f64; 4]| x.iter().zip(y).all(|(x, y)| (x - y).abs() < 1e-6);
    a.0 == b.0
        && a.1.len() == b.1.len()
        && a.1.iter().zip(&b.1).all(|(x, y)| x.0 == y.0 && near(&x.1, &y.1))
}

/// Whether the new type is as good as the old one in this place. A sphere instead of a
/// plane makes another solid, but no wrong file.
fn fits(holder: &str, old: &str, new: &str) -> bool {
    let kind = |name: &str| match name.trim_start_matches('(') {
        "SHAPE_REPRESENTATION" | "ADVANCED_BREP_SHAPE_REPRESENTATION" => 1,
        "MANIFOLD_SOLID_BREP" | "BREP_WITH_VOIDS" => 2,
        // One of the items of a representation, which may be anything.
        "AXIS2_PLACEMENT_3D" if holder.ends_with("SHAPE_REPRESENTATION") => 2,
        "PLANE" => 3,
        n if n.ends_with("_SURFACE") || n.starts_with("B_SPLINE_SURFACE") => 3,
        "LINE" | "CIRCLE" | "BOUNDED_CURVE" => 4,
        n if n.starts_with("B_SPLINE_CURVE") => 4,
        _ => 0,
    };
    // A shape may belong to many kinds of things, and the reader knows only some of them.
    holder == "PRODUCT_DEFINITION_SHAPE" || kind(old) > 0 && kind(old) == kind(new)
}

/// A small assembly with every kind of surface and curve, a hollow and a scale.
fn everything() -> String {
    let f = Frame::WORLD;
    let mut hollow = block_between(Vec3::ZERO, vec3(9.0, 9.0, 9.0));
    let inner = block_between(vec3(3.0, 3.0, 3.0), vec3(4.0, 5.0, 6.0));
    hollow.append(&inside_out(&inner));
    let parts: Vec<(&str, Placed)> = vec![
        ("Hollow", hollow.into()),
        ("Cone", cone(&f.at(vec3(20.0, 0.0, 0.0)), 3.0, 1.0, 4.0).into()),
        ("Ring", torus(&f.at(vec3(40.0, 0.0, 0.0)), 4.0, 1.0).into()),
        ("Bars", crossed_bars(0.3).into()),
        ("Free", free::nurbs_parts().swap_remove(0).1.into()),
    ];
    let ball = Placed::from(sphere(&f, 2.0));
    let at = |x: f64| ball.moved(&Transform::translate(vec3(x, 50.0, 0.0)));
    let (one, two) = (at(0.0), at(9.0).moved(&Transform::scale(Vec3::ZERO, 2.0)));
    let list = parts.iter().map(|(n, p)| (*n, p)).chain([("Ball", &one), ("Ball", &two)]);
    let mut out = Vec::new();
    let opts = WriteOptions { unit: Unit::Inch, ..Default::default() };
    write_assembly(&Assembly::of_copies("Kit", list), &opts, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn a_reference_to_the_wrong_type_is_never_silent() {
    let t = everything();
    let good = seen(&t).expect("a file without warnings");
    assert_eq!(good.1.len(), 7);
    let lines: Vec<&str> = t.lines().collect();
    let type_of: BTreeMap<&str, &str> =
        lines.iter().filter_map(|l| parts(l)).map(|(id, name, _)| (id, name)).collect();
    let mut kinds: BTreeMap<&str, &str> = BTreeMap::new();
    for (id, name) in &type_of {
        kinds.entry(name).or_insert(id);
    }
    let mut rng = Rng(4);
    let mut silent: BTreeMap<String, usize> = BTreeMap::new();
    let mut tried = 0;
    // Each kind of reference a few times is enough.
    let mut often: BTreeMap<(&str, usize, &str), usize> = BTreeMap::new();
    for (k, line) in lines.iter().enumerate() {
        let Some((_, name, refs)) = parts(line) else { continue };
        for (n, &(from, to)) in refs.iter().enumerate() {
            let old = type_of[&line[from + 1..to]];
            for (kind, id) in kinds.iter().filter(|(kind, _)| **kind != old) {
                let count = often.entry((name, n.min(4), kind)).or_default();
                if *count > 2 || !rng.next().is_multiple_of(4) || fits(name, old, kind) {
                    continue;
                }
                *count += 1;
                tried += 1;
                let new = format!("{}#{id}{}", &line[..from], &line[to..]);
                if seen(&with(&lines, k, &new)).is_some_and(|s| !same(&good, &s)) {
                    *silent.entry(format!("{name} {n}: {old} -> {kind}")).or_default() += 1;
                }
            }
        }
    }
    println!("{tried} files");
    assert!(tried > 4000 && silent.is_empty(), "{} kinds: {silent:#?}", silent.len());
}

/// The one warning that has these words, for a file from which no body comes.
fn refused(t: &str, words: &str) -> Warning {
    let Import { bodies, warnings, .. } = read(t.as_bytes()).unwrap();
    assert!(bodies.is_empty(), "{words}: {warnings:?}");
    let found = warnings.iter().find(|w| w.message.contains(words));
    found.unwrap_or_else(|| panic!("{words}: {warnings:?}")).clone()
}

/// An edge, a face or a shell where a vertex belongs, and so on, along the whole way from
/// a solid down to its points.
#[test]
fn an_error_names_both_types_and_the_line() {
    let t = text(&block(&Frame::WORLD, vec3(1.0, 2.0, 3.0)));
    let lines: Vec<&str> = t.lines().collect();
    // The last one, because the first placement is the one of the whole part.
    let last = |name: &str| {
        let found = lines.iter().enumerate().rfind(|(_, l)| parts(l).is_some_and(|p| p.1 == name));
        let (i, l) = found.unwrap_or_else(|| panic!("no {name}"));
        (i, parts(l).unwrap())
    };
    let mut tried = 0;
    for (holder, wanted, right) in [
        ("EDGE_CURVE", "VERTEX_POINT", ""),
        ("VERTEX_POINT", "CARTESIAN_POINT", ""),
        ("ORIENTED_EDGE", "an edge", "EDGE_CURVE"),
        ("EDGE_LOOP", "ORIENTED_EDGE", ""),
        ("FACE_OUTER_BOUND", "a loop", ""),
        ("ADVANCED_FACE", "a bound of a face", ""),
        ("CLOSED_SHELL", "a face", "ADVANCED_FACE"),
        ("MANIFOLD_SOLID_BREP", "a shell", "CLOSED_SHELL"),
        ("LINE", "CARTESIAN_POINT", ""),
        ("PLANE", "AXIS2_PLACEMENT_3D", ""),
        ("AXIS2_PLACEMENT_3D", "CARTESIAN_POINT", ""),
    ] {
        let (i, (_, _, refs)) = last(holder);
        let (from, to) = refs[0];
        for other in ["EDGE_CURVE", "ADVANCED_FACE", "CLOSED_SHELL", "DIRECTION", "PRODUCT"] {
            if other == right {
                continue;
            }
            tried += 1;
            let (at, (id, ..)) = last(other);
            let new = format!("{}#{id}{}", &lines[i][..from], &lines[i][to..]);
            let w =
                refused(&with(&lines, i, &new), &format!("expected {wanted} but found {other}"));
            assert_eq!(w.line, at + 1, "{holder}: {w}");
        }
    }
    assert_eq!(tried, 52);
}

/// Vertices and edges are numbered from 0, so an edge that has been read could pass for
/// the vertex with its number.
#[test]
fn an_edge_is_not_a_vertex() {
    let t = text(&block(&Frame::WORLD, vec3(1.0, 2.0, 3.0)));
    let lines: Vec<&str> = t.lines().collect();
    let edges: Vec<(usize, &str, Vec<Reference>)> = (0..lines.len())
        .filter_map(|i| parts(lines[i]).filter(|p| p.1 == "EDGE_CURVE").map(|p| (i, p.0, p.2)))
        .collect();
    assert_eq!(edges.len(), 12);
    for (i, _, refs) in &edges {
        for &(from, to) in &refs[..2] {
            for (_, other, _) in edges.iter().filter(|e| e.0 != *i) {
                let new = format!("{}#{other}{}", &lines[*i][..from], &lines[*i][to..]);
                refused(&with(&lines, *i, &new), "expected VERTEX_POINT but found EDGE_CURVE");
            }
        }
    }
}

/// A line does not come back to where it starts. An edge that says so once vanished with
/// its loop, and a hole lost its end or a cone went on to its tip.
#[test]
fn a_closed_edge_on_a_line_is_refused() {
    let f = Frame::WORLD;
    let up = |z: f64| f.at(vec3(0.0, 0.0, z));
    let mut tried = 0;
    for b in [
        union(&cone(&f, 3.0, 1.0, 4.0), &cone(&up(4.0), 1.0, 3.0, 4.0)).unwrap(),
        subtract(&sphere(&f, 3.0), &cylinder(&up(-9.0), 1.0, 20.0)).unwrap(),
        crossed_bars(0.3),
    ] {
        let t = text(&b);
        let lines: Vec<&str> = t.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let Some((id, "EDGE_CURVE", refs)) = parts(line) else { continue };
            let [a, b] = [refs[0], refs[1]].map(|(from, to)| &line[from..to]);
            if a != b {
                continue;
            }
            let vertex = lines.iter().find(|l| l.starts_with(&format!("{a}="))).unwrap();
            let (from, to) = parts(vertex).unwrap().2[0];
            let point = &vertex[from..to];
            let new = format!(
                "#{id}=EDGE_CURVE('',{a},{a},#900000,.T.);\n#900000=LINE('',{point},#900001);\n\
                 #900001=VECTOR('',#900002,1.);\n#900002=DIRECTION('',(0.,0.,1.));"
            );
            let w = refused(&with(&lines, i, &new), "its curve does not close");
            assert_eq!(w.line, i + 1);
            tried += 1;
        }
    }
    assert_eq!(tried, 11);
}
