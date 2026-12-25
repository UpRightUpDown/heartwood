//! What the writer puts into a file, apart from seams. Each test is here because a fault
//! went unnoticed without it. The report is docs/research/break-step.md.

mod by_hand;
mod common;

use by_hand::sound;
use common::{Rng, free, inside_out};
use heartwood::Body;
use heartwood::boolean::{subtract_all, union};
use heartwood::geom::nurbs::NurbsSurface;
use heartwood::mass::volume;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::sweep::extrude_surface;
use heartwood_step::{Unit, WriteOptions, read, write};
use std::collections::HashMap;

fn text(bodies: &[&Body], opts: &WriteOptions) -> String {
    let mut out = Vec::new();
    assert!(write(bodies, opts, &mut out).unwrap().is_empty());
    String::from_utf8(out).unwrap()
}

/// The instances of a file by number, without their semicolons.
fn instances(t: &str) -> HashMap<&str, &str> {
    let all = t.lines().filter(|l| l.starts_with('#')).map(|l| l.trim_end_matches(';'));
    all.map(|l| l.split_once('=').unwrap()).collect()
}

/// The parts of a text between brackets and commas that start like this.
fn parts(l: &str, start: char) -> Vec<&str> {
    l.split(['(', ')', ',']).filter(|x| x.starts_with(start)).collect()
}

fn point(all: &HashMap<&str, &str>, id: &str) -> Vec3 {
    let l = all[id].split_once(",(").unwrap().1.trim_end_matches("))");
    let x: Vec<f64> = l.split(',').map(|x| x.parse().unwrap()).collect();
    vec3(x[0], x[1], x[2])
}

/// A place on a cubic spline by de Boor's algorithm.
fn de_boor(points: &[Vec3], knots: &[f64], t: f64) -> Vec3 {
    let mut k = 3;
    while k + 1 < points.len() && knots[k + 1] <= t {
        k += 1;
    }
    let mut d: Vec<Vec3> = points[k - 3..=k].to_vec();
    for r in 1..=3 {
        for j in (r..=3).rev() {
            let i = j + k - 3;
            let a = (t - knots[i]) / (knots[i + 4 - r] - knots[i]);
            d[j] = d[j - 1] * (1.0 - a) + d[j] * a;
        }
    }
    d[3]
}

/// Two rods of radius 2 and 1 that cross, a little beside each other. Their common edges
/// are splines, which stay within the tolerance of both rods. The file says how exact it
/// is, in its own unit.
#[test]
fn splines_for_common_edges_keep_the_tolerance() {
    let (one, two) = (Frame::WORLD, Frame::from_z(vec3(-6.0, 0.3, 4.0), vec3(1.0, 0.1, 0.2)));
    let b = union(&cylinder(&one, 2.0, 9.0), &cylinder(&two, 1.0, 12.0)).unwrap();
    for (unit, size) in [(Unit::Millimetre, 1.0), (Unit::Inch, 25.4)] {
        for tolerance in [1e-2, 1e-4, 1e-6] {
            let t = text(&[&b], &WriteOptions { tolerance, unit, ..Default::default() });
            let all = instances(&t);
            let mut n = 0;
            let mut worst = 0.0f64;
            for l in all.values().filter(|l| l.starts_with("B_SPLINE_CURVE_WITH_KNOTS('',3,")) {
                let points: Vec<Vec3> =
                    parts(l, '#').iter().map(|id| point(&all, id) * size).collect();
                let lists: Vec<&str> = l.split('(').collect();
                let numbers = |s: &str| -> Vec<f64> {
                    s.split(')').next().unwrap().split(',').map(|x| x.parse().unwrap()).collect()
                };
                let (counts, values) = (numbers(lists[3]), numbers(lists[4]));
                let knots: Vec<f64> =
                    counts.iter().zip(&values).flat_map(|(&n, &k)| vec![k; n as usize]).collect();
                assert_eq!(knots.len(), points.len() + 4);
                for w in values.windows(2) {
                    for i in 0..8 {
                        let p = de_boor(&points, &knots, w[0] + (w[1] - w[0]) * i as f64 / 8.0);
                        for (f, r) in [(&one, 2.0), (&two, 1.0)] {
                            worst = worst.max(((p - f.o).reject(f.z).norm() - r).abs());
                        }
                    }
                }
                n += 1;
            }
            assert!(n >= 2 && worst < tolerance, "{n} {worst:e} {tolerance:e}");
            // A spline that is far better than it has to be makes the file large.
            assert!(t.len() < 60_000, "{}", t.len());
            let told = t.split("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(").nth(1).unwrap();
            let told: f64 = told.split(')').next().unwrap().parse().unwrap();
            assert!((told * size / tolerance - 1.0).abs() < 1e-12, "{told}");
        }
    }
    let t = text(&[&cylinder(&one, 2.0, 9.0)], &WriteOptions::default());
    assert!(t.contains("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7)"));
}

/// The first loop of a face is the one around all others, whichever way they are listed.
#[test]
fn the_outer_loop_is_named() {
    let mut rng = Rng(2);
    let holes: Vec<Body> = (0..5)
        .map(|i| {
            cylinder(&Frame::WORLD.at(vec3(2.0 + 3.0 * i as f64, 2.0 + rng.unit(), 0.0)), 1.0, 1.0)
        })
        .collect();
    let b = subtract_all(&block(&Frame::WORLD, vec3(20.0, 5.0, 1.0)), &holes).unwrap();
    // The same with its loops the other way round.
    let mut c = Body::new();
    let v: Vec<_> = b.vertices().map(|(_, v)| c.add_vertex(v.p)).collect();
    let mut e = HashMap::new();
    for (id, x) in b.edges() {
        let ends = x
            .v
            .map(|x| if x.is_none() { x } else { v[b.vertices().position(|y| y.0 == x).unwrap()] });
        e.insert(id, c.add_edge(x.geom.clone(), ends));
    }
    for (_, f) in b.faces() {
        let turn = |l: &heartwood::topo::Loop| {
            l.iter().map(|x| common::fin(e[&x.edge], x.fwd)).collect::<Vec<_>>()
        };
        let loops: Vec<_> = f.loops.iter().rev().map(turn).collect();
        c.add_face(heartwood::topo::Face::new(f.surface.clone(), f.sense, loops));
    }
    for b in [b, c] {
        let t = text(&[&b], &WriteOptions::default());
        sound(&t);
        let all = instances(&t);
        let mut n = 0;
        for l in all.values().filter(|l| l.starts_with("ADVANCED_FACE(")) {
            let bounds = l.split_once(",(").unwrap().1.split_once(')').unwrap().0;
            for (i, id) in bounds.split(',').enumerate() {
                assert_eq!(all[id].starts_with("FACE_OUTER_BOUND("), i == 0);
                let edges = parts(all[parts(all[id], '#')[0]], '#').len();
                if bounds.contains(',') && l.contains("PLANE") || bounds.matches(',').count() == 5 {
                    assert_eq!(edges, if i == 0 { 4 } else { 1 });
                    n += 1;
                }
            }
        }
        assert_eq!(n, 12);
    }
}

/// The faces around a hollow are written as those of a solid in its place, and their shell
/// is then turned over.
#[test]
fn the_shell_of_a_hollow_is_written_like_a_solid() {
    let mut b = block(&Frame::WORLD, vec3(9.0, 9.0, 9.0));
    let f = Frame::WORLD.at(vec3(4.0, 4.0, 4.0));
    b.append(&inside_out(&cylinder(&f, 2.0, 2.0)));
    let t = text(&[&b], &WriteOptions::default());
    let all = instances(&t);
    let turned: Vec<_> = all.values().filter(|l| l.starts_with("ORIENTED_CLOSED_SHELL(")).collect();
    assert_eq!(turned.len(), 1);
    assert!(turned[0].contains(".F."));
    let mut n = 0;
    for f in parts(all[parts(turned[0], '#')[0]], '#') {
        let l = all[f];
        let surface = parts(l, '#').pop().unwrap();
        assert!(l.ends_with(".T.)"), "{l}");
        // The normal of a cap points away from the middle of the hollow.
        if all[surface].starts_with("PLANE(") {
            let frame = parts(all[parts(all[surface], '#')[0]], '#');
            let (o, z) = (point(&all, frame[0]), point(&all, frame[1]));
            assert_eq!(z.z > 0.0, o.z > 5.0, "{o:?} {z:?}");
            n += 1;
        }
    }
    assert_eq!(n, 2);
}

/// A patch over the square of side 1 whose heights are these.
fn patch(n: usize, z: impl Fn(usize) -> f64) -> NurbsSurface {
    let mut knots = vec![0.0; 3];
    knots.extend((0..=n - 3).map(|i| i as f64));
    knots.extend([(n - 3) as f64; 3]);
    let at = |i: usize| (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0 / (n - 3) as f64;
    let points = (0..n * n).map(|k| vec3(at(k % n), at(k / n), z(k))).collect();
    NurbsSurface::new(3, 3, knots.clone(), knots.clone(), points, None).unwrap()
}

/// Control points that are 1e-5 apart on a surface of size 1 are no rounding.
#[test]
fn control_points_next_to_each_other_stay_apart() {
    let mut rng = Rng(4);
    let heights: Vec<f64> = (0..16).map(|_| 0.1 * rng.unit()).collect();
    let mut s = patch(4, |k| heights[k]);
    let mut net = s.control_points().to_vec();
    // The second row lies next to the first one.
    for j in 0..4 {
        net[4 + j] = net[j];
        net[4 + j][1] += 1e-5;
    }
    s = NurbsSurface::from_homogeneous(3, 3, s.knots().0.to_vec(), s.knots().1.to_vec(), net)
        .unwrap();
    let b = extrude_surface(&s, vec3(0.0, 0.0, -1.0)).unwrap();
    let t = text(&[&b], &WriteOptions::default());
    let import = read(t.as_bytes()).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    let near = |a: &[[f64; 4]], b: &[[f64; 4]]| {
        a.len() == b.len()
            && a.iter().flatten().zip(b.iter().flatten()).all(|(x, y)| (x - y).abs() < 1e-12)
    };
    let nets = |b: &Body| -> Vec<Vec<[f64; 4]>> {
        let free = b.faces().filter_map(|f| f.1.surface.free());
        free.map(|s| s.surface().control_points().to_vec()).collect()
    };
    let new = nets(&import.bodies[0]);
    assert_eq!(new.len(), 2);
    for old in nets(&b) {
        assert!(new.iter().any(|n| near(n, &old)));
    }
}

/// Many bodies in one file, each with a surface that differs from the others in its
/// heights, only in its knots, or not at all.
#[test]
fn every_body_gets_its_own_surfaces() {
    let mut rng = Rng(6);
    let heights: Vec<f64> = (0..36).map(|_| 0.3 * rng.unit()).collect();
    let mut bodies = Vec::new();
    for i in 0..12 {
        let s = patch(6, |k| heights[k] * (1.0 + (i / 3) as f64));
        // Other knots inside of the same surface.
        let mut k = s.knots().0.to_vec();
        k[4] += 0.2 * (i % 3) as f64;
        let s = NurbsSurface::from_homogeneous(
            3,
            3,
            k,
            s.knots().1.to_vec(),
            s.control_points().to_vec(),
        )
        .unwrap();
        bodies.push(extrude_surface(&s, vec3(0.0, 0.0, -2.0)).unwrap());
    }
    bodies.push(bodies[0].clone());
    // Cut through the surface, so that the writer has to cut parts out of it.
    let part = |b: &Body| {
        heartwood::boolean::intersect(
            b,
            &block(&Frame::WORLD.at(vec3(0.2, 0.2, -5.0)), vec3(0.5, 0.5, 9.0)),
        )
        .unwrap()
    };
    bodies.extend(bodies.clone().iter().map(part));
    let list: Vec<&Body> = bodies.iter().collect();
    let t = text(&list, &WriteOptions::default());
    let import = read(t.as_bytes()).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    assert_eq!(import.bodies.len(), bodies.len());
    for (i, (a, b)) in bodies.iter().zip(&import.bodies).enumerate() {
        let (v, w) = (volume(a), volume(b));
        assert!((v - w).abs() < 1e-9 * v, "{i}: {v} {w}");
        let at = |b: &Body| heartwood::mass::mass(b).centroid;
        assert!(at(a).dist(at(b)) < 1e-9, "{i}");
    }
}

/// A shell that bounds the space around it, beside a solid. No solid is around it, so it
/// is one of its own.
#[test]
fn a_hollow_without_a_solid_is_not_lost() {
    let mut b = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
    b.append(&inside_out(&block(&Frame::WORLD.at(vec3(5.0, 0.0, 0.0)), vec3(2.0, 1.0, 1.0))));
    let t = text(&[&b], &WriteOptions::default());
    assert_eq!(t.matches("=MANIFOLD_SOLID_BREP(").count(), 2);
    let import = read(t.as_bytes()).unwrap();
    let got: Vec<f64> = import.bodies.iter().map(|b| volume(b)).collect();
    assert!((got[0] - 1.0).abs() < 1e-12 && (got[1] - 2.0).abs() < 1e-12, "{got:?}");
    assert_eq!(import.warnings.len(), 1);
}

/// A hollow whose first question is a line from the middle of its first face. The line
/// touches the side of a hole in the solid without going through it.
#[test]
fn a_line_that_only_touches_a_hole_proves_nothing() {
    let hollow = inside_out(&block(&Frame::WORLD.at(vec3(9.0, 9.0, 9.0)), vec3(2.0, 2.0, 2.0)));
    for (id, f) in hollow.faces() {
        let p = hollow.chart(id).interior_point().unwrap();
        // Both ways, because it does not matter to the test which one is asked.
        for n in [f.normal(p), -f.normal(p)] {
            let across = n.any_perp();
            let r = 0.75;
            let way = p + n * 6.0 + n.cross(across) * r;
            let hole = cylinder(&Frame::from_z(way - across * 30.0, across), r, 60.0);
            let mut b =
                heartwood::boolean::subtract(&block(&Frame::WORLD, vec3(20.0, 20.0, 20.0)), &hole)
                    .unwrap();
            let want = volume(&b) - 8.0;
            b.append(&hollow);
            let import = read(text(&[&b], &WriteOptions::default()).as_bytes()).unwrap();
            assert_eq!(
                (import.bodies.len(), import.warnings.len()),
                (1, 0),
                "{:?}",
                import.warnings
            );
            assert!((volume(&import.bodies[0]) - want).abs() < 1e-6);
        }
    }
}

/// Free-form parts in one file are the same as each of them in a file of its own.
#[test]
fn a_file_with_many_bodies_has_each_of_them() {
    let list = free::nurbs_parts();
    let bodies: Vec<&Body> = list.iter().map(|b| &b.1).collect();
    let import = read(text(&bodies, &WriteOptions::default()).as_bytes()).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    for (a, b) in list.iter().zip(&import.bodies) {
        let (v, w) = (volume(&a.1), volume(b));
        assert!((v - w).abs() < 1e-9 * v, "{}: {v} {w}", a.0);
    }
}

/// The whole of a ring has two closed seams. Its loop goes round the axis, round the tube,
/// and back along both, so that the face is on its left. That holds for a ring and for a
/// hollow in the shape of one.
#[test]
fn the_seams_of_a_ring_have_the_face_on_their_left() {
    let ring = torus(&Frame::from_z(vec3(9.0, 9.0, 9.0), vec3(0.1, 0.2, 1.0)), 5.0, 1.0);
    let mut hollow = block(&Frame::WORLD, vec3(18.0, 18.0, 18.0));
    hollow.append(&inside_out(&ring));
    for b in [&ring, &inside_out(&ring), &hollow] {
        let t = text(&[b], &WriteOptions::default());
        let all = instances(&t);
        let surface = *all.iter().find(|x| x.1.starts_with("TOROIDAL_SURFACE(")).unwrap().0;
        let face = all
            .values()
            .find(|l| l.starts_with("ADVANCED_FACE(") && l.contains(&format!(",{surface},")))
            .unwrap();
        let axis = point(&all, parts(all[parts(all[surface], '#')[0]], '#')[1]);
        let bound = all[parts(face, '#')[0]];
        // Anticlockwise seen against the normal of the surface, or the other way.
        let same = face.contains(".T.") == bound.contains(".T.");
        let mut way: Vec<(bool, bool)> = parts(all[parts(bound, '#')[0]], '#')
            .iter()
            .map(|u| {
                let e = parts(all[u], '#')[0];
                let curve = all[parts(all[e], '#')[2]];
                let frame = parts(all[parts(curve, '#')[0]], '#');
                let (o, z, x) =
                    (point(&all, frame[0]), point(&all, frame[1]), point(&all, frame[2]));
                let fwd = all[u].contains(".T.");
                // Round the axis, or round the tube from its outside upwards.
                let around = z.cross(axis).norm() < 1e-9;
                let up = if around {
                    z.dot(axis) > 0.0
                } else {
                    let out = (o - vec3(9.0, 9.0, 9.0)).unit();
                    assert!(x.dist(out) < 1e-9);
                    z.cross(x).dot(axis) > 0.0
                };
                (around, up == fwd)
            })
            .collect();
        if !same {
            way.reverse();
            way.iter_mut().for_each(|w| w.1 = !w.1);
        }
        let start = way.iter().position(|w| *w == (true, true)).unwrap();
        way.rotate_left(start);
        assert_eq!(way, [(true, true), (false, true), (true, false), (false, false)]);
    }
}

/// A part has a name that another one would get as its id.
#[test]
fn every_product_has_an_id_of_its_own() {
    let b = sphere(&Frame::WORLD, 1.0);
    let names = ["Ball (2)", "Ball", "Ball", "Ball", "Ball (2)", "Ball (2) (2)"];
    let a = heartwood_step::Assembly::of("Ball", names.map(|n| (n, &b)));
    let mut out = Vec::new();
    heartwood_step::write_assembly(&a, &WriteOptions::default(), &mut out).unwrap();
    let t = String::from_utf8(out).unwrap();
    let mut ids: Vec<&str> =
        t.split("=PRODUCT('").skip(1).map(|l| l.split('\'').next().unwrap()).collect();
    assert_eq!(ids.len(), 7);
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 7);
}

/// An ellipse of four arcs, each of which runs through its curve at a speed that doubles.
/// It closes, and its last weight is 256 times the first one. One face goes all the way round.
#[test]
fn weights_of_a_closed_surface_may_differ_at_its_ends() {
    let c = |h: &mut by_hand::Hand, z: f64| {
        let p = [
            [3.0, 0.0],
            [3.0, 2.0],
            [0.0, 2.0],
            [-3.0, 2.0],
            [-3.0, 0.0],
            [-3.0, -2.0],
            [0.0, -2.0],
            [3.0, -2.0],
        ];
        let ids: Vec<_> = p.iter().map(|p| format!("#{}", h.point([p[0], p[1], z]))).collect();
        let w: Vec<String> = (0..9)
            .map(|i| 2.0f64.powi(i) * if i % 2 == 0 { 1.0 } else { 0.5f64.sqrt() })
            .map(|w| format!("{w:?}"))
            .collect();
        h.add(&format!(
            "(BOUNDED_CURVE()B_SPLINE_CURVE(2,({},{}),.UNSPECIFIED.,.T.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,2,2,3),(0.,1.,2.,3.,4.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({}))REPRESENTATION_ITEM(''))",
            ids.join(","), ids[0], w.join(",")
        ))
    };
    let want = 12.0 * std::f64::consts::PI;
    let b = by_hand::with_volume(&by_hand::prism(2.0, &[([3.0, 0.0], &c, None)]), want);
    by_hand::with_volume(&text(&[&b], &WriteOptions::default()), want);
}

/// The spline of an edge starts and ends at its vertices, also where a seam cuts a closed
/// edge into two.
#[test]
fn splines_are_no_longer_than_their_edges() {
    let mut seen = 0;
    for (name, b) in common::free::nurbs_parts() {
        let t = text(&[&b], &WriteOptions::default());
        let all = instances(&t);
        for l in t.lines().filter_map(|l| l.split_once("=EDGE_CURVE('',")) {
            let args: Vec<&str> = l.1.split(',').collect();
            let curve = all[args[2]];
            let Some((_, points)) = curve.split_once(",(#").filter(|_| curve.contains("SPLINE"))
            else {
                continue;
            };
            let points: Vec<&str> = points.split(')').next().unwrap().split(',').collect();
            let ends = [format!("#{}", points[0]), points[points.len() - 1].to_owned()];
            for (v, p) in args.iter().zip(&ends) {
                let at = all[v].trim_start_matches("VERTEX_POINT('',").trim_end_matches(')');
                let (p, q) = (point(&all, at), point(&all, p));
                assert!(p.dist(q) < 1e-9, "{name}: {} ends at {p:?} and {q:?}", l.0);
            }
            seen += 1;
        }
    }
    assert!(seen > 20, "{seen}");
}
