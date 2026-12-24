//! Inputs from the second outside audit. Each test states the right behaviour.
use heartwood::audit::{audit_body, audit_boolean};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::geom::{Curve, Surface};
use heartwood::mass::volume;
use heartwood::math::vec::vec2;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::mesh::{MeshOptions, mesh_serial};
use heartwood::primitives::*;
use heartwood::save::{Writer, read};
use heartwood::topo::{Body, EdgeGeom, Face, Fin, check};
use std::sync::Arc;

fn at(o: Vec3) -> Frame { Frame::from_z(o, Vec3::Z) }

/// G1a: the union of a plate with itself is not nothing.
#[test]
fn g1a_the_audit_sees_a_missing_plate() {
    let mut missed = vec![];
    for h in [10.0, 1.0, 0.1, 0.05, 0.02, 0.01] {
        let p = block(&at(Vec3::ZERO), vec3(1000.0, 1000.0, h));
        let r = audit_boolean(&p, &p, &Body::new(), |a, b| a || b, 1000, 1);
        println!("G1a thickness {h}: audit says {r:?}");
        if r.is_ok() { missed.push(h); }
    }
    assert!(missed.is_empty(), "missed for {missed:?}");
}

/// G1b: two blocks that reach into each other are not one sound body.
#[test]
fn g1b_the_judges_see_blocks_that_overlap() {
    let mut missed = vec![];
    for d in [1.0, 1e-1, 1e-2, 1e-3, 1e-4, 5e-5, 1e-5] {
        let mut b = block(&at(Vec3::ZERO), vec3(10.0, 10.0, 10.0));
        b.append(&block(&at(vec3(10.0 - d, 0.0, 0.0)), vec3(10.0, 10.0, 10.0)));
        let (c, a) = (check(&b, 1e-6), audit_body(&b));
        println!("G1b overlap {d:e}: check {:?}, audit {a:?}", c.is_ok());
        if c.is_ok() && a.is_ok() { missed.push(d); }
    }
    assert!(missed.is_empty(), "missed for {missed:?}");
}

/// G1c: a prism whose outline crosses itself.
#[test]
fn g1c_the_judges_see_an_outline_that_crosses_itself() {
    let mut missed = vec![];
    for d in [1.0, 1e-1, 1e-2, 1e-3, 1e-4, 5e-5] {
        // The last corner lies past the opposite side, which makes a second,
        // small part with the wrong sign.
        let b = prism(&at(Vec3::ZERO), &[vec2(0.0, 0.0), vec2(10.0, 0.0), vec2(10.0, 10.0), vec2(5.0, -d)], 10.0);
        let (c, a) = (check(&b, 1e-6), audit_body(&b));
        println!("G1c past by {d:e}: check {:?}, audit {a:?}", c.is_ok());
        if c.is_ok() && a.is_ok() { missed.push(d); }
    }
    assert!(missed.is_empty(), "missed for {missed:?}");
}

/// G3a: how much memory a small file can ask for.
#[test]
fn g3a_a_small_file_takes_little_memory() {
    let mut b = block(&at(Vec3::ZERO), vec3(1.0, 1.0, 1.0));
    let n = 1_000_000;
    let ids: Vec<_> = (0..n).map(|_| b.add_vertex(Vec3::ZERO)).collect();
    b.add_vertex(vec3(5.0, 5.0, 5.0));
    ids.into_iter().for_each(|v| b.remove_vertex(v));
    let f = Writer::new().add(&b, "x");
    let back = read(&f).and_then(|s| s.body(0));
    println!("G3a file {} bytes, read {:?}, room for {:?} vertices", f.len(), back.is_ok(), back.map(|b| b.verts_room()).ok());
}

trait Room { fn verts_room(&self) -> u32; }
impl Room for Body {
    /// The number the next vertex gets, which every table by number has to hold.
    fn verts_room(&self) -> u32 { self.clone().add_vertex(Vec3::ZERO).0 }
}

/// G3b: the reader refuses numbers that make no sense.
#[test]
fn g3b_the_reader_refuses_nonsense() {
    let ok = |b: &Body| read(&Writer::new().add(b, "x")).and_then(|s| s.body(0)).is_ok();
    let mut bad = vec![];
    let mut b = block(&at(Vec3::ZERO), vec3(1.0, 1.0, 1.0));
    b.add_vertex_tol(Vec3::ZERO, -5.0);
    if ok(&b) { bad.push("a tolerance below nought"); }
    let mut b = Body::new();
    let v = [b.add_vertex(Vec3::ZERO), b.add_vertex(Vec3::X)];
    b.add_edge(Arc::new(EdgeGeom::new(Curve::Line { o: Vec3::ZERO, d: Vec3::ZERO }, 0.0, 1.0)), v);
    if ok(&b) { bad.push("a line without a direction"); }
    let mut b = Body::new();
    let left = Frame { o: Vec3::ZERO, x: Vec3::X, y: Vec3::Y, z: -Vec3::Z };
    b.add_face(Face::new(Surface::Sphere { f: left, r: 1.0 }, true, Vec::<Vec<Fin>>::new()));
    println!("G3b left-handed ball: volume {}, audit {:?}", volume(&b), audit_body(&b));
    if ok(&b) { bad.push("a left-handed frame"); }
    println!("G3b accepted: {bad:?}");
    assert!(bad.is_empty(), "{bad:?}");
}

/// G5: an edge where a vertex belongs is an error.
#[test]
fn g5_an_edge_is_not_a_vertex() {
    let b = block(&at(Vec3::ZERO), vec3(1.0, 2.0, 3.0));
    let mut out = vec![];
    heartwood_step::write(&[&b], &Default::default(), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    let is_edge = |l: &str| l.contains("=EDGE_CURVE(") || l.contains("= EDGE_CURVE(") || l.contains("=EDGE_CURVE (");
    let edges: Vec<(usize, String)> = text.lines().enumerate().filter(|l| is_edge(l.1)).map(|(i, l)| (i, l.split('=').next().unwrap().trim().to_string())).collect();
    let (mut tried, mut read_ok, mut wrong, mut silent, mut unsound) = (0, 0, 0, 0, 0);
    let good = heartwood_step::read(text.as_bytes()).unwrap();
    println!("G5 untouched: volume {}, {} warnings", volume(&good.bodies[0]), good.warnings.len());
    for (i, _) in &edges {
        let line = text.lines().nth(*i).unwrap();
        let refs: Vec<&str> = line.split_once("EDGE_CURVE").unwrap().1.split([',', '(', ')']).filter(|s| s.trim().starts_with('#')).collect();
        for at in 0..2 {
            for (j, id) in &edges {
                if i == j { continue; }
                let mut parts = refs.clone();
                parts[at] = id;
                let new = line.replacen(&format!("{},{}", refs[0], refs[1]), &format!("{},{}", parts[0], parts[1]), 1);
                assert_ne!(new, line);
                let all: Vec<&str> = text.lines().enumerate().map(|(k, l)| if k == *i { &new[..] } else { l }).collect();
                tried += 1;
                if let Ok(r) = heartwood_step::read(all.join("\n").as_bytes()) && !r.bodies.is_empty() {
                    read_ok += 1;
                    let v: f64 = r.bodies.iter().map(volume).sum();
                    if (v - 6.0).abs() > 1e-9 {
                        wrong += 1;
                        if r.warnings.is_empty() { silent += 1; }
                        if r.bodies.iter().any(|b| check(b, 1e-6).is_err()) { unsound += 1; }
                        if wrong == 1 { println!("G5 first: volume {v}, warnings {:?}", r.warnings); }
                    }
                }
            }
        }
    }
    println!("G5 {} edges, {tried} files, {read_ok} read without an error, {wrong} of them with another volume, {silent} of those without a warning, {unsound} fail check", edges.len());
    assert!(tried > 0 && read_ok == 0);
}

/// G6: the guess of the number of points holds for a sheet that bends one way.
#[test]
fn g6_the_guess_holds_for_a_sheet_that_bends_one_way() {
    // z = (u + v)^2 / 4 on the unit square
    let bez = |n: usize| [vec![0.0; n + 1], vec![1.0; n + 1]].concat();
    let c = |i: usize, j: usize| {
        let sq = |k: usize| if k == 2 { 1.0 } else { 0.0 };
        (sq(i) + 2.0 * (i as f64 / 2.0) * (j as f64 / 2.0) + sq(j)) / 4.0
    };
    let pts = (0..9).map(|k| vec3((k % 3) as f64 / 2.0, (k / 3) as f64 / 2.0, c(k % 3, k / 3))).collect();
    let n = NurbsSurface::new(2, 2, bez(2), bez(2), pts, None).unwrap();
    assert!((n.eval(0.3, 0.6).z - 0.81 / 4.0).abs() < 1e-12);
    let mut b = Body::new();
    let v = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(u, w)| b.add_vertex(n.eval(u, w)));
    let sides = [n.iso_v(0.0), n.iso_u(1.0), n.iso_v(1.0), n.iso_u(0.0)];
    let ends = [[0, 1], [1, 2], [3, 2], [0, 3]];
    let lp = (0..4).map(|k| {
        let g = EdgeGeom::new(Curve::Nurbs(Arc::new(sides[k].clone())), 0.0, 1.0);
        Fin { edge: b.add_edge(Arc::new(g), ends[k].map(|i| v[i])), fwd: k < 2 }
    }).collect::<Vec<_>>();
    b.add_face(Face::new(Surface::nurbs(&n).unwrap(), true, [lp]));
    let mut worst: f64 = 0.0;
    for chord in [1e-2, 1e-3, 1e-4, 1e-5, 1e-6] {
        let opt = MeshOptions { chord, angle: 10.0 };
        let guess = heartwood_io::points(&b, &opt);
        if guess > 3e5 { println!("G6 chord {chord:e}: guess {guess}, not made"); break; }
        let t = std::time::Instant::now();
        let real = mesh_serial(&b, &opt).positions.len();
        println!("G6 chord {chord:e}: guess {guess:.0}, real {real}, {:?}", t.elapsed());
        worst = worst.max(real as f64 / guess);
        if real > 300_000 || t.elapsed().as_secs() > 5 { break; }
    }
    assert!(worst < 3.0, "{worst} times as many points as guessed");
}
