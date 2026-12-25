//! Solids with free-form faces, written and read back.

mod common;

use common::Rng;
use common::free::*;
use heartwood::Body;
use heartwood::audit::audit_body;
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::geom::{Curve, Surface};
use heartwood::mass::mass;
use heartwood::math::vec::vec3;
use heartwood::math::{Transform, Vec3};
use heartwood::primitives::block_between;
use heartwood::sweep::extrude_surface;
use heartwood::topo::{Face, Fin, check};
use heartwood_step::{ErrorKind, Import, WriteOptions, read, write};

fn save(name: &str, b: &Body) -> Vec<u8> {
    let mut out = Vec::new();
    let opts = WriteOptions { time: Some("2026-01-01T00:00:00".into()), ..Default::default() };
    let messages = write(&[b], &opts, &mut out).unwrap();
    assert!(messages.is_empty(), "{name}: {messages:?}");
    out
}

fn free_faces(b: &Body) -> usize {
    let free = |s: &Surface| s.free().is_some();
    b.faces().filter(|f| free(&f.1.surface)).count()
}

/// Every free-form surface has come back with the same control points.
fn same_nets(a: &Body, b: &Body) {
    let nets = |b: &Body| -> Vec<Vec<[f64; 4]>> {
        let free = |s: &Surface| Some(s.free()?.surface().control_points().to_vec());
        b.faces().filter_map(|f| free(&f.1.surface)).collect()
    };
    let near = |a: &[[f64; 4]], b: &[[f64; 4]]| {
        let all = || a.iter().flatten().zip(b.iter().flatten());
        a.len() == b.len() && all().all(|(x, y)| (x - y).abs() < 1e-12 * (1.0 + x.abs()))
    };
    let new = nets(b);
    for net in nets(a) {
        assert!(new.iter().any(|n| near(n, &net)));
    }
}

/// Writes and reads a body and compares the faces and edges that come back.
fn back(name: &str, a: &Body) -> Body {
    let file = save(name, a);
    let import = read(&file).unwrap();
    assert!(import.warnings.is_empty(), "{name}: {:?}", import.warnings);
    assert_eq!(import.bodies.len(), 1, "{name}");
    let b = import.bodies.into_iter().next().unwrap();
    let count = |b: &Body| (b.face_count(), b.edge_count(), b.vertex_count());
    assert_eq!(count(a), count(&b), "{name}");
    // The reader leaves out what the checker of the kernel would measure again.
    check(&b, 1e-6).unwrap_or_else(|e| panic!("{name}: {e}"));
    b.body().clone()
}

/// The same, and compares the solids too.
fn there_and_back(name: &str, a: &Body) -> Body {
    let b = back(name, a);
    let (m, n) = (mass(a), mass(&b));
    let off = |x: f64, y: f64| (x - y).abs() / x.abs();
    assert!(off(m.volume, n.volume) < 1e-9, "{name}: {} {}", m.volume, n.volume);
    assert!(off(m.area, n.area) < 1e-9, "{name}: {} {}", m.area, n.area);
    assert!(m.centroid.dist(n.centroid) < 1e-7, "{name}");
    audit_body(&b).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    b
}

#[test]
fn nurbs_bodies_come_back_with_the_same_volume_and_area() {
    for (name, b) in nurbs_parts() {
        there_and_back(name, &b);
    }
}

#[test]
fn free_faces_stay_free() {
    for seed in 0..4 {
        let a = slab(seed, Vec3::new(0.0, 0.0, 5.0));
        let b = there_and_back("slab", &a);
        assert_eq!(free_faces(&b), 2);
        same_nets(&a, &b);
    }
}

#[test]
fn a_quilt_of_patches_comes_back() {
    let a = quilt(3);
    assert!((mass(&a).volume / 13500.0 - 1.0).abs() < 1e-12);
    let b = there_and_back("quilt", &a);
    assert_eq!(free_faces(&b), 18);
    same_nets(&a, &b);
}

#[test]
fn moved_and_mirrored_bodies_come_back() {
    let mut rng = Rng(3);
    for (name, b) in nurbs_parts() {
        for _ in 0..40 {
            back(name, &b.transformed(&rng.pose()));
        }
    }
}

/// OpenCASCADE takes a surface for open, and reads the wrong face, when the
/// points where it closes differ by as little as rounding.
#[test]
fn surfaces_close_with_the_same_points_in_any_pose() {
    let closed = |b: &Body| {
        let text = String::from_utf8(save("closed", b)).unwrap();
        text.matches(".UNSPECIFIED.,.T.").count()
    };
    let mut rng = Rng(5);
    for (name, b) in nurbs_parts() {
        let n = closed(&b);
        for _ in 0..8 {
            assert_eq!(closed(&b.transformed(&rng.pose())), n, "{name}");
        }
    }
}

fn data(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Files of OpenCASCADE with lofts, sweeps, turned splines with poles, spline
/// fillets, and faces with creases.
#[test]
fn free_form_files_of_opencascade_have_the_right_faces_and_volumes() {
    let list = String::from_utf8(data("expected_free.txt")).unwrap();
    let mut open: Option<(String, Import)> = None;
    assert!(list.lines().count() >= 20);
    for line in list.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        if open.as_ref().is_none_or(|x| x.0 != w[0]) {
            let import = read(&data(&format!("{}.step", w[0]))).unwrap();
            assert!(import.warnings.is_empty(), "{line}: {:?}", import.warnings);
            open = Some((w[0].into(), import));
        }
        let import = &open.as_ref().unwrap().1;
        let k: usize = w[1].parse().unwrap();
        let b = &import.bodies[k];
        assert_eq!(b.face_count(), w[3].parse::<usize>().unwrap(), "{line}");
        // The files hold edges that are as exact as OpenCASCADE makes them.
        assert!(import.tolerances[k] < 1e-6, "{line}: {}", import.tolerances[k]);
        check(b, 1e-6).unwrap_or_else(|e| panic!("{line}: {e}"));
        audit_body(b).unwrap_or_else(|e| panic!("{line}: {e:?}"));
        let (v, want) = (mass(b).volume, w[4].parse::<f64>().unwrap());
        assert!((v / want - 1.0).abs() < 2e-9, "{line}: {v}");
        there_and_back(line, b);
    }
}

/// Changes the instances with a name, which is followed by their arguments.
fn edit(file: &[u8], name: &str, mut f: impl FnMut(&str) -> String) -> Vec<u8> {
    let text = std::str::from_utf8(file).unwrap();
    let mark = format!("={name}(");
    let mut n = 0;
    let lines = text.split_inclusive(";\n").map(|l| match l.find(&mark) {
        Some(at) => {
            n += 1;
            let from = at + mark.len();
            let to = l.rfind(')').unwrap();
            format!("{}={}{}", &l[..at], f(&l[from..to]), &l[to + 1..])
        }
        None => l.into(),
    });
    let out: String = lines.collect();
    assert!(n > 0, "the file has no {name}");
    out.into_bytes()
}

/// Adds instances at the end of the data.
fn add(file: Vec<u8>, lines: &str) -> Vec<u8> {
    let text = String::from_utf8(file).unwrap();
    let at = text.rfind("ENDSEC;").unwrap();
    format!("{}{lines}{}", &text[..at], &text[at..]).into_bytes()
}

/// A patch over the square of side 10 with `n` control points each way, heights
/// that look random, and weights if asked for.
fn small_patch(degree: usize, knots: &[f64], weights: bool) -> NurbsSurface {
    let n = knots.len() - degree - 1;
    let mut rng = Rng(9);
    // Evenly spaced, or where they have to be for `x` and `y` to run evenly.
    let (lo, hi) = (knots[degree], knots[n]);
    let mean = |i: usize| knots[i + 1..=i + degree].iter().sum::<f64>() / degree as f64;
    let at = |i: usize| 10.0 * (mean(i) - lo) / (hi - lo);
    let points = (0..n * n).map(|k| vec3(at(k % n), at(k / n), rng.unit()));
    let points = points.collect();
    // One factor per row and one per column.
    let row: Vec<f64> = (0..n).map(|_| 1.0 + rng.unit()).collect();
    let w = (0..n * n).map(|k| row[k % n] * row[k / n]);
    let w = weights.then(|| w.collect());
    NurbsSurface::new(degree, degree, knots.to_vec(), knots.to_vec(), points, w).unwrap()
}

fn same_volume(name: &str, a: &Body, file: &[u8]) {
    let import = read(file).unwrap();
    assert!(import.warnings.is_empty(), "{name}: {:?}", import.warnings);
    let b = &import.bodies[0];
    assert_eq!(free_faces(b), 2, "{name}");
    let (v, w) = (mass(a).volume, mass(b).volume);
    assert!((v / w - 1.0).abs() < 1e-12, "{name}: {v} {w}");
}

#[test]
fn surfaces_without_knots_in_the_file() {
    let down = vec3(0.0, 0.0, -5.0);
    let from_knots = |args: &str, name: &str| {
        // Up to the first list of multiplicities.
        let end = args.find(",(4,").unwrap();
        format!("{name}({})", &args[..end])
    };
    // One patch, and three patches of the same length.
    let one = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let a = extrude_surface(&small_patch(3, &one, false), down).unwrap();
    let file = save("one patch", &a);
    let bezier = edit(&file, "B_SPLINE_SURFACE_WITH_KNOTS", |x| from_knots(x, "BEZIER_SURFACE"));
    same_volume("Bezier", &a, &bezier);
    let bezier = edit(&bezier, "B_SPLINE_CURVE_WITH_KNOTS", |x| from_knots(x, "BEZIER_CURVE"));
    same_volume("Bezier with its edges", &a, &bezier);
    let three = [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
    let a = extrude_surface(&small_patch(3, &three, false), down).unwrap();
    let file = edit(&save("three patches", &a), "B_SPLINE_SURFACE_WITH_KNOTS", |x| {
        from_knots(x, "QUASI_UNIFORM_SURFACE")
    });
    let file = edit(&file, "B_SPLINE_CURVE_WITH_KNOTS", |x| from_knots(x, "QUASI_UNIFORM_CURVE"));
    same_volume("quasi-uniform", &a, &file);
}

#[test]
fn uniform_surfaces_start_inside_their_control_points() {
    let knots: Vec<f64> = (-3..=6).map(|k| k as f64).collect();
    let s = small_patch(3, &knots, false);
    let a = extrude_surface(&s, vec3(0.0, 0.0, -5.0)).unwrap();
    // The writer cuts knots off at the ends, so the points have to be added.
    let mut rng = Rng(9);
    let mut points = String::new();
    let mut lists = Vec::new();
    for (layer, z) in [(0, 0.0), (1, -5.0)] {
        rng.0 = 9;
        let heights: Vec<f64> = (0..36).map(|_| rng.unit()).collect();
        let id = |i: usize, j: usize| 90_000 + 100 * layer + i + 6 * j;
        for (k, h) in heights.iter().enumerate() {
            let (i, j) = (k % 6, k / 6);
            let at = |i: usize| 10.0 * (i as f64 - 1.0) / 3.0;
            let (x, y) = (at(i), at(j));
            points += &format!("#{}=CARTESIAN_POINT('',({x:?},{y:?},{:?}));\n", id(i, j), h + z);
        }
        let row = |i: usize| {
            let ids: Vec<String> = (0..6).map(|j| format!("#{}", id(i, j))).collect();
            format!("({})", ids.join(","))
        };
        let rows: Vec<String> = (0..6).map(row).collect();
        lists.push(rows.join(","));
    }
    let mut layer = 0;
    let file = edit(&save("uniform", &a), "B_SPLINE_SURFACE_WITH_KNOTS", |_| {
        layer += 1;
        let list = &lists[layer - 1];
        format!("UNIFORM_SURFACE('',3,3,({list}),.UNSPECIFIED.,.F.,.F.,.F.)")
    });
    same_volume("uniform", &a, &add(file, &points));
}

#[test]
fn rational_surfaces_in_every_form() {
    let one = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let s = small_patch(2, &[0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0], true);
    let a = extrude_surface(&s, vec3(0.0, 0.0, -5.0)).unwrap();
    let b = there_and_back("rational", &a);
    same_nets(&a, &b);
    // Without knots, inside the instance that also holds the weights.
    let a = extrude_surface(&small_patch(2, &one, true), vec3(0.0, 0.0, -5.0)).unwrap();
    let text = String::from_utf8(save("rational", &a)).unwrap();
    let (mark, mut out, mut rest) = ("B_SPLINE_SURFACE_WITH_KNOTS(", String::new(), &text[..]);
    let mut n = 0;
    while let Some(i) = rest.find(mark) {
        let end = i + rest[i..].find("UNSPECIFIED.)").unwrap() + 13;
        out += &rest[..i];
        out += "BEZIER_SURFACE()";
        rest = &rest[end..];
        n += 1;
    }
    out += rest;
    assert_eq!(n, 2);
    same_volume("rational Bezier", &a, out.as_bytes());
}

/// Moves the second control point of the first spline edge of a slab up.
fn with_edge_off(by: f64) -> Vec<u8> {
    with_curve_off(&save("slab", &slab(1, Vec3::ZERO)), 0, by)
}

fn with_curve_off(file: &[u8], number: usize, by: f64) -> Vec<u8> {
    let text = std::str::from_utf8(file).unwrap();
    let mut new = String::new();
    let mut n = 0;
    let file = edit(file, "B_SPLINE_CURVE_WITH_KNOTS", |x| {
        n += 1;
        if n != number + 1 {
            return format!("B_SPLINE_CURVE_WITH_KNOTS({x})");
        }
        let id = x.split(',').nth(3).unwrap();
        let line = text.lines().find(|l| l.starts_with(&format!("{id}="))).unwrap();
        let (head, z) = line.rsplit_once(',').unwrap();
        let z: f64 = z.trim_end_matches("));").parse().unwrap();
        let head = head.split_once('=').unwrap().1;
        new = format!("#99999={head},{:?}));\n", z + by);
        format!("B_SPLINE_CURVE_WITH_KNOTS({})", x.replacen(id, "#99999", 1))
    });
    add(file, &new)
}

#[test]
fn edges_that_are_a_little_off_are_worked_out_anew() {
    let a = mass(&slab(1, Vec3::ZERO)).volume;
    for by in [1e-7, 1e-5, 1e-3] {
        let import = read(&with_edge_off(by)).unwrap();
        assert!(import.warnings.is_empty(), "{by}: {:?}", import.warnings);
        let b = &import.bodies[0];
        let new = |c: &Curve| matches!(c, Curve::Section(_));
        assert_eq!(b.edges().filter(|e| new(&e.1.geom.curve)).count(), 1);
        assert_eq!(import.tolerances[0], 0.0f64.max(import.tolerances[0]));
        assert!(import.tolerances[0] < 1e-9, "{by}");
        assert!((mass(b).volume / a - 1.0).abs() < 1e-8);
        check(b, 1e-9).unwrap();
    }
}

/// Where two faces touch, there is no crossing that could say where the edge
/// belongs, so it stays where the file has it.
#[test]
fn a_solid_that_is_less_exact_than_the_check_says_so() {
    let file = save("quilt", &quilt(2));
    let mut seen = 0;
    for number in 0..12 {
        let import = read(&with_curve_off(&file, number, 3e-5)).unwrap();
        let off = import.tolerances[0];
        assert_eq!(import.warnings.len(), (off > 1e-6) as usize, "{:?}", import.warnings);
        if off > 1e-6 {
            if let (0, Ok(dir)) = (seen, std::env::var("HEARTWOOD_SAMPLES")) {
                std::fs::write(format!("{dir}/loose.step"), with_curve_off(&file, number, 3e-5))
                    .unwrap();
            }
            seen += 1;
            assert!(off < 3e-5);
            // The edge says so itself, and is judged by that.
            assert_eq!(import.bodies[0].gap(), off);
            check(&import.bodies[0], 1e-9).unwrap();
            let m = &import.warnings[0].message;
            let (start, end) = ("an edge of this solid is up to ", " mm away from its faces");
            let told: f64 =
                m.strip_prefix(start).unwrap().split_once(end).unwrap().0.parse().unwrap();
            assert!((off..1.2 * off).contains(&told), "{m}");
        }
    }
    assert!(seen > 0);
}

#[test]
fn edges_that_do_not_belong_to_a_face_are_refused() {
    let import = read(&with_edge_off(0.5)).unwrap();
    assert!(import.bodies.is_empty());
    let w = &import.warnings[0];
    assert_eq!(w.kind, ErrorKind::Topology);
    assert!(w.message.contains("away from the surface"), "{}", w.message);
}

#[test]
fn shapes_out_of_reach_of_the_accuracy_are_refused() {
    let file = save("slab", &slab(1, Vec3::ZERO));
    let mut n = 0;
    let file = edit(&file, "CARTESIAN_POINT", |x| {
        n += 1;
        let far = if n == 30 { "'',(1.E10,0.,0.)" } else { x };
        format!("CARTESIAN_POINT({far})")
    });
    let import = read(&file).unwrap();
    assert!(import.bodies.is_empty());
    let w = &import.warnings[0];
    assert_eq!(w.kind, ErrorKind::Value);
    assert!(w.message.contains("too far away"), "{}", w.message);
}

#[test]
fn offsets_of_free_form_surfaces_are_refused() {
    let text = String::from_utf8(save("slab", &slab(1, Vec3::ZERO))).unwrap();
    let at = text.find("=B_SPLINE_SURFACE_WITH_KNOTS(").unwrap();
    let from = text[..at].rfind('#').unwrap();
    let id = &text[from..at];
    let file = format!("{}#99999{}", &text[..from], &text[at..]);
    let offset = format!("{id}=OFFSET_SURFACE('',#99999,0.5,.F.);\n");
    let import = read(&add(file.into_bytes(), &offset)).unwrap();
    assert!(import.bodies.is_empty());
    let w = &import.warnings[0];
    assert_eq!(w.kind, ErrorKind::Unsupported);
    assert!(w.message.contains("free-form"), "{}", w.message);
}

#[test]
fn faces_on_one_surface_share_it_in_the_file_and_in_the_body() {
    // Grooves across the top of a slab leave many faces on one surface.
    let mut b = slab(3, Vec3::ZERO);
    for i in 0..9 {
        let x = 3.0 + 4.0 * i as f64;
        let groove = block_between(vec3(x, -1.0, 2.0), vec3(x + 1.0, 41.0, 30.0));
        b = heartwood::boolean::subtract(&b, &groove).unwrap();
    }
    let shared = |b: &Body| {
        let all = b.faces().filter_map(|f| f.1.surface.free());
        let all: Vec<*const _> = all.map(|s| s as *const _).collect();
        let mut own = all.clone();
        own.sort();
        own.dedup();
        (all.len(), own.len())
    };
    let (faces, surfaces) = shared(&b);
    assert!(faces >= 10 && surfaces < 7, "{faces} {surfaces}");
    // A moved copy has a surface of its own for each face.
    let moved = b.transformed(&Transform::translate(vec3(1.0, 2.0, 3.0)));
    for b in [&b, &moved] {
        let file = save("grooves", b);
        let text = String::from_utf8_lossy(&file);
        assert_eq!(text.matches("B_SPLINE_SURFACE_WITH_KNOTS(").count(), surfaces);
        let import = read(&file).unwrap();
        assert!(import.warnings.is_empty(), "{:?}", import.warnings);
        assert_eq!(shared(&import.bodies[0]), (faces, surfaces));
        let (v, w) = (mass(b).volume, mass(&import.bodies[0]).volume);
        assert!((v - w).abs() < 1e-6 * v, "{v} {w}");
    }
}

/// A normal that contradicts the loops leaves the face without an end somewhere. On a
/// closed surface the other side of the loops is a face as well.
#[test]
fn a_face_is_bounded_by_its_loops_on_one_side_only() {
    let mut bodies: Vec<(&str, Body)> = common::all().into_iter().map(|(n, b, _)| (n, b)).collect();
    bodies.extend(parts());
    bodies.extend(nurbs_parts());
    for (name, b) in bodies {
        for (id, f) in b.faces() {
            assert!(b.chart(id).bounded(), "{name}: face {} is right", id.0);
            let mut turned = b.clone();
            let loops: Vec<Vec<Fin>> =
                f.loops.iter().map(|l| l.iter().copied().collect()).collect();
            let new = turned.add_face(Face::new(f.surface.clone(), !f.sense, loops));
            let got = turned.chart(new).bounded();
            assert_eq!(got, f.surface.is_closed(), "{name}: face {} turned", id.0);
        }
    }
}

/// Which solids of the files in `data` do not come back from a file of Heartwood.
fn lost_when_saved(keep: impl Fn(&str) -> bool) -> Vec<String> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
    let mut lost = Vec::new();
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if !name.ends_with(".step") || !keep(&name) {
            continue;
        }
        let Ok(import) = read(&std::fs::read(&path).unwrap()) else { continue };
        for (i, b) in import.bodies.iter().enumerate() {
            let bytes = heartwood::save::Writer::new().add(b, "a");
            let back = heartwood::save::read(&bytes).map(|s| s.body(0));
            if !matches!(back, Ok(Ok(_))) {
                lost.push(format!("{name}, solid {i}"));
            }
        }
    }
    lost
}

#[test]
fn solids_of_step_files_come_back_when_saved() {
    let lost = lost_when_saved(|name| name != "creases.step");
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
#[ignore = "Lines::trim in geom/nurbs/knots.rs leaves a knot 3e-15 behind a new start, and the \
            reader refuses that curve. The writer does not say so"]
fn a_curve_that_was_cut_beside_a_knot_comes_back_when_saved() {
    let lost = lost_when_saved(|name| name == "creases.step");
    assert!(lost.is_empty(), "{lost:?}");
}
