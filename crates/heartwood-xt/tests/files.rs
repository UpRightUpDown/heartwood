//! What is around the solids: the schema, parts and their places, names, colours,
//! and files that are damaged or lie.

mod common;

use common::Val::*;
use common::*;
use heartwood::mass::mass;
use heartwood::math::vec::vec3;
use heartwood_xt::file::File;
use heartwood_xt::{ErrorKind, Place, XtError, is_xt, read};

fn block(pose: Pose) -> Model {
    let mut m = Model::new(pose);
    m.block([0.0; 3], [2.0, 3.0, 5.0], false);
    m
}

fn volume(data: &[u8]) -> f64 {
    let x = read(data).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    mass(&x.assembly.solids[0].body).volume
}

fn close(a: f64, b: f64) {
    assert!((a / b - 1.0).abs() < 1e-12, "{a} instead of {b}");
}

/// The first complaint about a file from which no solid comes.
fn complaint(data: &[u8]) -> XtError {
    match read(data) {
        Err(e) => e,
        Ok(x) => {
            assert!(x.assembly.solids.is_empty());
            x.warnings[0].clone()
        }
    }
}

#[test]
fn a_file_can_describe_its_schema() {
    let mut d = block(Pose::HOME).finish();
    d.carried = true;
    let body = d.nodes.iter().find(|n| n.kind == 12).unwrap().index;
    // A node of a type that no table has, in front of all others.
    let i = d.list(999, 3, vec![P(body), F(1.0), NoF, F(3.0)]);
    d.nodes.rotate_right(1);
    // One without a list, whose description is shorter by a truth value.
    d.add(998, vec![P(body)]);
    d.nodes.rotate_right(1);
    for data in [d.text(), d.binary()] {
        close(volume(&data), 30.0);
        let f = File::parse(&data).unwrap();
        let n = f.get(i).unwrap();
        assert_eq!((n.name(), n.pointer("where"), n.list("what").len()), ("NEWS", body, 3));
        assert!(n.list("what")[1].is_nan());
        let line = f.nodes().find(|n| n.kind() == 30).unwrap();
        assert_eq!(line.real("more"), Some(0.5));
    }
}

#[test]
fn nodes_can_have_user_fields() {
    let mut m = block(Pose::HOME);
    // Texts and definitions of attributes have none.
    let name = text(&mut m.doc, "block");
    m.attributes = attribute(&mut m.doc, "SDL/TYSA_NAME", name, 0);
    let mut d = m.finish();
    d.user = 2;
    close(volume(&d.text()), 30.0);
    close(volume(&d.binary()), 30.0);
    // Whether a type of a later version has them is not known.
    d.carried = true;
    d.list(999, 1, vec![P(2), F(1.0)]);
    d.nodes.rotate_right(1);
    assert_eq!(complaint(&d.text()).kind, ErrorKind::Unsupported);
}

#[test]
fn large_numbers_of_nodes_take_two_numbers_in_a_binary_file() {
    let mut d = block(Pose::HOME).finish();
    let shift = |i: &mut u32| {
        if *i > 0 {
            *i = *i * 1000 + 32_700;
        }
    };
    for n in &mut d.nodes {
        shift(&mut n.index);
        for v in &mut n.values {
            if let P(i) = v {
                shift(i);
            }
        }
    }
    close(volume(&d.text()), 30.0);
    close(volume(&d.binary()), 30.0);
}

fn text(d: &mut Doc, s: &str) -> u32 {
    d.list(84, s.len(), s.bytes().map(C).collect())
}

fn attribute(d: &mut Doc, name: &str, value: u32, next: u32) -> u32 {
    let id = d.list(79, name.len(), name.bytes().map(C).collect());
    let mut v = vec![P(0), P(id), D(8001)];
    v.extend((0..8).map(|_| U(0)));
    v.push(P(0));
    v.extend((0..14).map(|_| L(true)));
    v.push(U(3));
    let def = d.list(80, 1, v);
    d.list(81, 1, vec![D(0), P(def), P(0), P(next), P(0), P(0), P(0), P(value)])
}

#[test]
fn an_assembly_with_names_and_colours() {
    let mut m = block(Pose::HOME);
    let red = m.doc.list(83, 3, vec![F(1.0), F(0.25), F(0.0)]);
    let colour = attribute(&mut m.doc, "SDL/TYSA_COLOUR", red, 0);
    let name = text(&mut m.doc, "Klotz \u{e4}");
    m.attributes = attribute(&mut m.doc, "SDL/TYSA_NAME", name, colour);
    let body = m.body();
    let mut d = m.doc;
    // Colour the third face.
    let blue = d.list(83, 3, vec![F(0.0), F(0.0), F(1.0)]);
    let blue = attribute(&mut d, "SDL/TYSA_COLOUR", blue, 0);
    d.nodes.iter_mut().filter(|n| n.kind == 14).nth(2).unwrap().values[1] = P(blue);
    let (top, one, two) = (d.later(), d.later(), d.later());
    // A quarter turn about z, row by row, and a shift by 10 mm along x.
    let mut turn = vec![D(0), P(0), P(0), P(0)];
    turn.extend([0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0].map(F));
    turn.extend([V([0.01, 0.0, 0.0]), F(1.0), D(3), NoV]);
    let turn = d.add(100, turn);
    let instance = |t: u32, next: u32| {
        vec![D(0), P(0), U(1), P(body), P(t), P(top), P(next), P(0), P(0), P(0)]
    };
    d.fill(one, 11, instance(0, two));
    d.fill(two, 11, instance(turn, 0));
    let v = vec![
        D(1),
        P(0),
        P(0),
        P(0),
        P(0),
        P(0),
        P(0),
        P(0),
        F(1e3),
        F(1e-8),
        P(0),
        P(0),
        P(0),
        U(1),
        P(0),
        U(1),
        P(one),
    ];
    d.fill(top, 10, v);
    let x = read(&d.text()).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    let a = &x.assembly;
    assert_eq!((a.solids.len(), a.parts.len(), a.roots.len()), (1, 2, 1));
    assert_eq!(a.solids[0].name, "Klotz \u{e4}");
    let at: Vec<_> = a.placed().iter().map(|p| mass(&a.body(p)).centroid).collect();
    assert_eq!(at.len(), 2);
    assert!(at[0].dist(vec3(1.0, 1.5, 2.5)) < 1e-12);
    assert!(at[1].dist(vec3(10.0 - 1.5, 1.0, 2.5)) < 1e-12);
    // The scale of a motion is the last step, after the shift.
    let mut twice = d.clone();
    twice.node(turn).values[14] = F(2.0);
    twice.node(turn).values[15] = D(7);
    let x2 = read(&twice.text()).unwrap();
    let big = mass(&x2.assembly.body(&x2.assembly.placed()[1]));
    assert!(big.centroid.dist(vec3(20.0 - 3.0, 2.0, 5.0)) < 1e-12, "{:?}", big.centroid);
    close(big.volume, 240.0);
    assert_eq!(x.colours[0].body, Some([1.0, 0.25, 0.0]));
    let blue: Vec<_> = x.colours[0].faces.iter().flatten().collect();
    assert_eq!(blue, [&[0.0, 0.0, 1.0]]);

    // An assembly that lies in itself.
    let mut round = d.clone();
    round.node(two).values[3] = P(top);
    let x = read(&round.text()).unwrap();
    assert!(x.warnings.iter().any(|w| w.message.contains("lies in itself")));
    assert_eq!(x.assembly.placed().len(), 1);
}

#[test]
fn sheets_and_wires_are_refused() {
    for (kind, word) in [(2, "wire"), (3, "sheet"), (6, "mixes")] {
        let mut m = block(Pose::HOME);
        m.body_type = kind;
        let e = complaint(&m.finish().text());
        assert_eq!(e.kind, ErrorKind::Unsupported);
        assert!(e.message.contains(word), "{e}");
    }
}

#[test]
fn an_open_body_is_refused() {
    let mut m = block(Pose::HOME);
    m.shells[0].1.pop();
    let e = complaint(&m.finish().text());
    assert_eq!(e.kind, ErrorKind::Topology);
    assert!(e.message.contains("4 edges"), "{e}");
}

/// Changes one value in the first node of a type and returns the complaint.
fn spoiled(kind: u16, field: usize, v: Val) -> XtError {
    let mut d = block(Pose::HOME).finish();
    d.nodes.iter_mut().find(|n| n.kind == kind).unwrap().values[field] = v;
    let (a, b) = (complaint(&d.text()), complaint(&d.binary()));
    assert_eq!((a.kind, &a.message), (b.kind, &b.message));
    assert!(matches!(a.place, Place::Line(n) if n > 4) && matches!(b.place, Place::Byte(_)));
    a
}

#[test]
fn wrong_pointers_name_the_node() {
    let e = spoiled(16, 6, P(9999));
    assert_eq!((e.kind, e.node.unwrap().kind), (ErrorKind::Missing, "EDGE".to_string()));
    // An edge where the shell should be.
    let edge = block(Pose::HOME).finish().nodes.iter().find(|n| n.kind == 16).unwrap().index;
    assert_eq!(spoiled(13, 4, P(edge)).kind, ErrorKind::Missing);
    // A curve where the surface should be.
    let line = block(Pose::HOME).finish().nodes.iter().find(|n| n.kind == 30).unwrap().index;
    assert_eq!(spoiled(14, 7, P(line)).kind, ErrorKind::Unsupported);
}

#[test]
fn circles_of_pointers_end() {
    let d = block(Pose::HOME).finish();
    let of = |kind: u16| d.nodes.iter().find(|n| n.kind == kind).unwrap().index;
    // Faces, loops and regions that lead back to the first one.
    for (kind, field) in [(14, 3), (15, 4), (13, 3)] {
        assert_eq!(spoiled(kind, field, P(of(kind))).kind, ErrorKind::Value);
    }
    // A trimmed curve on itself.
    let mut d = d.clone();
    let line = d.node(of(30));
    line.kind = 133;
    let i = line.index;
    line.values.truncate(7);
    line.values.extend([P(i), NoV, NoV, NoF, NoF]);
    let e = complaint(&d.text());
    assert!(e.message.contains("refers to itself"), "{e}");
}

#[test]
fn numbers_that_make_no_sense() {
    assert_eq!(spoiled(29, 5, NoV).kind, ErrorKind::Missing);
    assert_eq!(spoiled(29, 5, V([1e300, 0.0, 0.0])).kind, ErrorKind::Value);
    assert_eq!(spoiled(30, 8, V([0.0; 3])).kind, ErrorKind::Value);
    assert_eq!(spoiled(30, 6, C(b'x')).kind, ErrorKind::Value);
}

#[test]
fn a_moved_vertex_is_no_solid() {
    assert_eq!(spoiled(29, 5, V([0.001, 0.0, 0.0])).kind, ErrorKind::Topology);
}

#[test]
fn a_file_that_is_cut_off_anywhere() {
    let d = block(Pose::HOME).finish();
    for data in [d.text(), d.binary()] {
        let from = data.windows(8).position(|w| w == b"TRANSMIT").unwrap() + 60;
        // Of the last node nothing but line breaks may be missing.
        for n in from..data.len() - 4 {
            let e = read(&data[..n]).unwrap_err();
            // The rest of a number can look like a type that does not exist.
            assert!(matches!(e.kind, ErrorKind::Syntax | ErrorKind::Unsupported), "{n}: {e}");
        }
    }
}

#[test]
fn huge_counts_take_no_memory() {
    let mut d = Doc::default();
    d.list(84, 2_000_000_000, vec![C(b'x')]);
    for data in [d.text(), d.binary()] {
        let e = read(&data).unwrap_err();
        assert!(e.message.contains("longer than the file"), "{e}");
    }
}

#[test]
fn other_files_are_no_parasolid_files() {
    for data in [&b""[..], b"ISO-10303-21;", b"T", b"PS", b"T5 : TRA", b"**\n**END_OF_HEADER\n"] {
        assert_eq!(read(data).unwrap_err().kind, ErrorKind::Syntax);
    }
    assert!(is_xt(&block(Pose::HOME).finish().text()));
    assert!(is_xt(&block(Pose::HOME).finish().binary()));
    assert!(!is_xt(b"ISO-10303-21;\nHEADER;"));
    let e =
        read(b"T51 : TRANSMIT FILE created by modeller version 220000017 SCH_2200000_220000 12 1 ")
            .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Unsupported);
    assert!(e.message.contains("BODY"), "{e}");
}

/// Flips, swaps and doubles parts of a file with every kind of node that the tests
/// have. Whatever comes out has passed the check of the kernel.
#[test]
fn random_damage() {
    let mut state = 7u64;
    let mut below = |n: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize % n
    };
    let d = block(Pose::HOME).finish();
    for data in [d.text(), d.binary()] {
        let from = data.windows(8).position(|w| w == b"TRANSMIT").unwrap() + 40;
        for _ in 0..3000 {
            let mut bad = data.clone();
            for _ in 0..1 + below(3) {
                let i = from + below(bad.len() - from);
                let end = bad.len();
                match below(4) {
                    0 => bad[i] = below(256) as u8,
                    1 => bad[i] = b"0123456789?-+. "[below(15)],
                    2 => drop(bad.drain(i..(i + below(30)).min(end))),
                    _ => {
                        let j = from + below(bad.len() - from);
                        bad.swap(i, j);
                    }
                }
            }
            if let Ok(x) = read(&bad) {
                for s in &x.assembly.solids {
                    heartwood::topo::check(&s.body, s.tolerance.max(1e-6)).unwrap();
                }
            }
        }
    }
}
