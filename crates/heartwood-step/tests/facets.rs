//! Solids that a file gives as triangles only. They come back with flat faces, and their
//! volume is that of the solid that the triangles were made from.

mod by_hand;
mod common;

use by_hand::Hand;
use heartwood::Body;
use heartwood::audit::audit_body;
use heartwood::boolean::{subtract, union};
use heartwood::mass::volume;
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::mesh::{Mesh, MeshOptions, mesh_serial};
use heartwood::primitives::{block_between, cylinder, sphere};
use heartwood::topo::check;
use heartwood_step::{ErrorKind, Import, read};

const ONLY: &str = "the file has only triangles of this solid";

/// A list of points as a file has it.
fn list(h: &mut Hand, points: &[[f64; 3]], number: impl Fn(f64) -> String) -> usize {
    let row = |p: &[f64; 3]| format!("({})", p.map(&number).join(","));
    let points: Vec<String> = points.iter().map(row).collect();
    h.add(&format!("COORDINATES_LIST('',{},({}))", points.len(), points.join(",")))
}

fn rows(all: &[Vec<usize>]) -> String {
    let row = |r: &Vec<usize>| {
        let r: Vec<String> = r.iter().map(usize::to_string).collect();
        format!("({})", r.join(","))
    };
    all.iter().map(row).collect::<Vec<_>>().join(",")
}

fn solid(h: &mut Hand, faces: &[usize], link: Option<usize>) -> usize {
    let faces: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
    let link = link.map_or("$".into(), |l| format!("#{l}"));
    h.add(&format!("TESSELLATED_SOLID('Net',({}),{link})", faces.join(",")))
}

/// All triangles as one face, which counts the points of the list itself.
fn together(h: &mut Hand, m: &Mesh, number: impl Fn(f64) -> String) -> Vec<usize> {
    let points = list(h, &m.positions, number);
    let t: Vec<_> = m.triangles.iter().map(|t| t.map(|i| i as usize + 1).to_vec()).collect();
    vec![h.add(&format!("TRIANGULATED_FACE('',#{points},0,(),$,(),({}))", rows(&t)))]
}

/// Each face with a list of its own points, of which it picks them in turned order.
fn apart(h: &mut Hand, m: &Mesh, number: impl Fn(f64) -> String) -> Vec<usize> {
    let mut faces = Vec::new();
    for f in 0..=m.face_of_triangle.iter().map(|f| f.0).max().unwrap() {
        let own = m.triangles.iter().zip(&m.face_of_triangle).filter(|x| x.1.0 == f);
        let mut points = Vec::new();
        let mut t = Vec::new();
        for (triangle, _) in own {
            t.push((points.len() + 1..points.len() + 4).collect());
            points.extend(triangle.map(|i| m.positions[i as usize]));
        }
        let n = points.len();
        points.reverse();
        let l = list(h, &points, &number);
        let pick = rows(&[(1..=n).rev().collect()]);
        faces.push(h.add(&format!(
            "TRIANGULATED_FACE('',#{l},{n},((0.,0.,1.)),$,{pick},({}))",
            rows(&t)
        )));
    }
    faces
}

fn exact(x: f64) -> String {
    format!("{x:?}")
}

fn mesh(b: &Body) -> Mesh {
    let m = mesh_serial(b, &MeshOptions { chord: 0.05, angle: 0.5 });
    assert!(m.bad_faces.is_empty());
    m
}

/// The one solid of a file, after the only warning, which says that it had triangles.
fn only(text: &str) -> Body {
    let mut import = read(text.as_bytes()).unwrap();
    let words: Vec<&str> = import.warnings.iter().map(|w| &w.message[..]).collect();
    assert!(words.len() == 1 && words[0].contains(ONLY), "{words:?}");
    assert_eq!(import.names, ["Net"]);
    assert_eq!(import.bodies.len(), 1);
    let b = import.bodies.remove(0).body().clone();
    check(&b, 1e-6).unwrap();
    audit_body(&b).unwrap();
    b
}

fn near(b: &Body, want: f64, tol: f64) {
    let got = volume(b);
    assert!((got - want).abs() <= tol * want, "the volume is {got}, not {want}");
}

fn sizes(b: &Body) -> (usize, usize, usize) {
    (b.faces().count(), b.edges().count(), b.vertices().count())
}

/// Flat solids with their volumes: a block, one with a square hole, two that share a
/// corner of a face, and one with a hollow.
fn flat() -> Vec<(Body, f64)> {
    let at = |p: [f64; 3]| vec3(p[0], p[1], p[2]);
    let brick = |a, b| block_between(at(a), at(b));
    let plain = brick([0.0; 3], [3.0, 4.0, 5.0]);
    let pierced = subtract(&plain, &brick([1.0, 1.0, -1.0], [2.0, 2.0, 6.0])).unwrap();
    let steps = union(&plain, &brick([1.0, 1.0, 5.0], [3.0, 4.0, 7.0])).unwrap();
    let hollow = subtract(&plain, &brick([1.0; 3], [2.0; 3])).unwrap();
    vec![(plain, 60.0), (pierced, 55.0), (steps, 72.0), (hollow, 59.0)]
}

fn poses() -> [Transform; 3] {
    let turn = Transform::rotate(Vec3::ZERO, vec3(1.0, 2.0, 3.0), 0.7);
    let away = Transform::translate(vec3(4000.0, -7000.0, 2500.0));
    [Transform::IDENTITY, turn, away.after(&turn)]
}

#[test]
fn triangles_in_one_plane_become_one_face() {
    for (pose, (b, want)) in poses().iter().flat_map(|p| flat().into_iter().map(move |b| (p, b))) {
        let b = b.transformed(pose);
        let m = mesh(&b);
        for net in [together, apart] as [fn(&mut Hand, &Mesh, fn(f64) -> String) -> _; 2] {
            let mut h = Hand::default();
            let faces = net(&mut h, &m, exact);
            let s = solid(&mut h, &faces, None);
            let got = only(&h.text(&[s]));
            near(&got, want, 1e-9);
            assert_eq!(sizes(&got), sizes(&b));
        }
    }
}

/// Four triangles meet at the edge where two blocks touch, and nobody says which belong
/// together.
#[test]
fn blocks_that_touch_along_an_edge_or_at_a_corner_stay_two() {
    let cube = |x: f64, y: f64, z: f64| {
        let o = vec3(x, y, z);
        mesh(&block_between(o, o + vec3(2.0, 2.0, 2.0)))
    };
    for (z, vertices) in [(0.0, 14), (1.0, 16), (2.0, 15)] {
        let (mut m, other) = (cube(0.0, 0.0, 0.0), cube(2.0, 2.0, z));
        let first = m.positions.len() as u32;
        m.positions.extend(other.positions);
        m.triangles.extend(other.triangles.iter().map(|t| t.map(|i| i + first)));
        let mut h = Hand::default();
        let faces = together(&mut h, &m, exact);
        let s = solid(&mut h, &faces, None);
        let b = only(&h.text(&[s]));
        near(&b, 16.0, 1e-12);
        assert_eq!(sizes(&b), (12, 24, vertices), "{z}");
    }
}

#[test]
fn round_solids_keep_the_volume_of_their_triangles() {
    let ball = sphere(&Frame::WORLD, 10.0);
    let rod = cylinder(&Frame::from_z(vec3(0.0, 0.0, -20.0), Vec3::Z), 3.0, 40.0);
    for b in [ball.clone(), rod.clone(), subtract(&ball, &rod).unwrap()] {
        for pose in poses() {
            let m = mesh(&b.transformed(&pose));
            let mut h = Hand::default();
            let faces = apart(&mut h, &m, exact);
            let s = solid(&mut h, &faces, None);
            near(&only(&h.text(&[s])), m.volume(), 1e-9);
        }
    }
}

/// A block whose sides have a grid of points. The first number of cells is along x.
fn grid(cells: [usize; 3], size: Vec3, pose: &Transform) -> Mesh {
    let mut m = Mesh::default();
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for end in [0, 1] {
            let first = m.positions.len();
            for i in 0..=cells[u] {
                for j in 0..=cells[v] {
                    let mut p = [0.0; 3];
                    p[axis] = end as f64;
                    p[u] = i as f64 / cells[u] as f64;
                    p[v] = j as f64 / cells[v] as f64;
                    let p = pose.point(vec3(p[0] * size.x, p[1] * size.y, p[2] * size.z));
                    m.positions.push([p.x, p.y, p.z]);
                }
            }
            for i in 0..cells[u] {
                for j in 0..cells[v] {
                    let at = |i, j| (first + i * (cells[v] + 1) + j) as u32;
                    let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                    for t in [[a, b, c], [a, c, d]] {
                        let t = if end == 1 { t } else { [t[0], t[2], t[1]] };
                        m.triangles.push(t);
                    }
                }
            }
        }
    }
    m
}

#[test]
fn points_along_a_straight_edge_go() {
    let size = vec3(30.0, 40.0, 50.0);
    let round = |digits: usize| move |x: f64| format!("{x:.digits$}");
    let single = |x: f64| format!("{:?}", x as f32 as f64);
    for (i, pose) in poses().iter().enumerate() {
        let m = grid([3, 4, 5], size, pose);
        let numbers: [(&dyn Fn(f64) -> String, f64); 3] =
            [(&exact, 1e-9), (&round(6), 1e-6), (&single, 1e-6)];
        for (number, tol) in numbers {
            let mut h = Hand::default();
            let faces = together(&mut h, &m, number);
            let s = solid(&mut h, &faces, None);
            let import = read(h.text(&[s]).as_bytes()).unwrap();
            assert_eq!(import.bodies.len(), 1, "{i}: {:?}", import.warnings);
            let b = import.bodies[0].body();
            assert_eq!(sizes(b), (6, 12, 8), "{i}");
            // Far away single precision is no better than half a thousandth.
            near(b, 60000.0, if i == 2 { 100.0 * tol } else { tol });
        }
    }
}

#[test]
fn strips_and_fans_are_read() {
    let mut h = Hand::default();
    let c = [[0.0, 0.0], [2.0, 0.0], [2.0, 3.0], [0.0, 3.0]];
    let points: Vec<[f64; 3]> =
        [0.0, 4.0].iter().flat_map(|&z| c.map(|p| [p[0], p[1], z])).collect();
    let l = list(&mut h, &points, exact);
    // The sides are one strip, with a point named twice to turn a corner. The bottom is a
    // fan, and the top two strips that hold one triangle each.
    let sides = h.add(&format!(
        "COMPLEX_TRIANGULATED_FACE('',#{l},8,(),$,(),((5,1,6,2,7,3,8,4,5,1)),())"
    ));
    let caps = h.add(&format!(
        "COMPLEX_TRIANGULATED_FACE('',#{l},8,(),$,(4,3,2,1,5,6,7,8),((5,6,7),(5,5,5,7,8)),((1,2,3,4)))"
    ));
    let line = h.add(&format!("TESSELLATED_EDGE('',#{l},2,$,(1,2))"));
    let s = solid(&mut h, &[sides, caps, line], None);
    let b = only(&h.text(&[s]));
    near(&b, 24.0, 1e-12);
    assert_eq!(sizes(&b), (6, 12, 8));
}

/// A block of triangles in a file, after a change of the numbers of one of them.
fn changed(change: impl Fn(&mut Mesh)) -> Import {
    let mut m = mesh(&flat()[0].0);
    change(&mut m);
    let mut h = Hand::default();
    let faces = together(&mut h, &m, exact);
    let s = solid(&mut h, &faces, None);
    read(h.text(&[s]).as_bytes()).unwrap()
}

#[test]
fn triangles_that_bound_nothing_are_refused() {
    let refused = |why: &str, change: &dyn Fn(&mut Mesh)| {
        let import = changed(change);
        assert!(import.bodies.is_empty(), "{why}");
        let words: Vec<&str> = import.warnings.iter().map(|w| &w.message[..]).collect();
        assert!(words.iter().any(|w| w.contains(why)), "{words:?}");
    };
    refused("the faces do not close", &|m| m.triangles.truncate(11));
    refused("do not agree about which side is outside", &|m| m.triangles[0].swap(0, 1));
    refused("a point that its list does not have", &|m| m.triangles[0][0] = 8);
    refused("a point that its list does not have", &|m| m.triangles[0][0] = u32::MAX);
    refused("was left out", &|m| m.triangles.clear());
}

#[test]
fn triangles_that_are_all_inside_out_are_turned() {
    let import = changed(|m| m.triangles.iter_mut().for_each(|t| t.swap(0, 1)));
    let words: Vec<&str> = import.warnings.iter().map(|w| &w.message[..]).collect();
    assert_eq!(import.bodies.len(), 1, "{words:?}");
    assert!(words.contains(&"a shell was inside out and has been turned over"), "{words:?}");
    near(import.bodies[0].body(), 60.0, 1e-12);
}

/// Many files have the triangles of a solid for a quick view, and the solid itself.
#[test]
fn an_exact_solid_comes_without_its_triangles() {
    let far = Transform::translate(vec3(50.0, 0.0, 0.0));
    let (plain, _) = &flat()[0];
    for (linked, moved) in [(true, false), (true, true), (false, false)] {
        let mut h = Hand::default();
        let sides = by_hand::sides([0.0; 3], [3.0, 4.0, 5.0]);
        let faces = by_hand::flat(&mut h, &sides, |_| false);
        let own = h.solid(&faces);
        let m = mesh(&if moved { plain.transformed(&far) } else { plain.clone() });
        let faces = together(&mut h, &m, exact);
        let net = solid(&mut h, &faces, linked.then_some(own));
        let import = read(h.text(&[own, net]).as_bytes()).unwrap();
        assert_eq!(import.bodies.len(), 1);
        near(import.bodies[0].body(), 60.0, 1e-12);
        let words: Vec<_> = import.warnings.iter().map(|w| (w.kind, &w.message[..])).collect();
        if linked {
            assert!(words.is_empty(), "{words:?}");
        } else {
            let m = "this part has an exact solid, so these triangles were left out";
            assert_eq!(words, [(ErrorKind::Unsupported, m)]);
        }
    }
}

#[test]
fn triangles_have_the_units_of_their_shape() {
    let mut h = Hand::default();
    let faces = together(&mut h, &mesh(&flat()[0].0), exact);
    let s = solid(&mut h, &faces, None);
    let t = h.text(&[s]).replace("SI_UNIT(.MILLI.,.METRE.)", "SI_UNIT(.CENTI.,.METRE.)");
    near(&only(&t), 60000.0, 1e-12);
}
