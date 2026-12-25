//! Heartwood's own file format.

mod common;
#[path = "common/loose.rs"]
mod loose;

use common::{any_move, parts};
use heartwood::audit::Rng;
use heartwood::boolean::{subtract, union};
use heartwood::convert::to_nurbs;
use heartwood::direct::replace_surfaces;
use heartwood::geom::{Curve, Surface, nurbs::NurbsSurface};
use heartwood::mass::mass;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::save::{SaveError, Writer, read};
use heartwood::sweep::{Profile, revolve};
use heartwood::topo::{Body, EdgeGeom, Face, Fin, VertId, check::check};
use std::f64::consts::TAU;
use std::sync::Arc;

fn file(b: &Body) -> Vec<u8> {
    Writer::new().add(b, "part")
}

/// The parameters of this arch stand still along its middle line. There is no normal
/// there, and the frame of the surface stands beside it.
#[test]
fn an_arch_that_stands_still_in_the_middle_comes_back() {
    let choose = |n: i32, k: i32| (0..k).fold(1.0, |c, i| c * f64::from(n - i) / f64::from(i + 1));
    let sign = |k: i32| if k % 2 == 0 { 1.0 } else { -1.0 };
    // `(2t - 1)^3` and `(2t - 1)^6` as polynomials of degree 6.
    let third = |i: i32| {
        let part = |j: i32| -sign(j) * choose(3, j) * choose(3, i - j);
        ((i - 3).max(0)..=i.min(3)).map(part).sum::<f64>() / choose(6, i)
    };
    // De Casteljau's method cuts it in two pieces at 0.3. The still line is then at no half,
    // quarter or smaller part of a piece.
    let mut row: Vec<Vec3> =
        (0..=6).map(|i| vec3(5.0 * third(i), 0.0, 5.0 + 0.078125 * (1.0 - sign(i)))).collect();
    let (mut low, mut high) = (vec![row[0]], vec![row[6]]);
    while row.len() > 1 {
        row = row.windows(2).map(|w| w[0] * 0.7 + w[1] * 0.3).collect();
        low.push(row[0]);
        high.push(row[row.len() - 1]);
    }
    low.extend(high.iter().rev().skip(1));
    let points = [-5.0, 5.0].iter().flat_map(|&y| low.iter().map(move |p| vec3(p.x, y, p.z)));
    let knots = [vec![0.0; 7], vec![0.3; 6], vec![1.0; 7]].concat();
    let line = vec![0.0, 0.0, 1.0, 1.0];
    let arch = NurbsSurface::new(6, 1, knots, line, points.collect(), None).unwrap();
    let block = block_between(Vec3::splat(-5.0), Vec3::splat(5.0));
    let top = block.faces().find(|f| f.1.surface.dist(vec3(1.0, 2.0, 5.0)).abs() < 1e-9).unwrap().0;
    let b = replace_surfaces(&block, &[(top, Surface::nurbs(&arch).unwrap())]).unwrap();
    // A parabola fills two thirds of the box around it.
    let want = 1000.0 + 100.0 * 0.078125 * 2.0 / 3.0;
    assert!((mass(&b).volume - want).abs() < 1e-8 * want, "{}", mass(&b).volume);
    check(&b, 1e-6).unwrap();
    let c = load(&file(&b));
    assert_eq!(mass(&c).volume, mass(&b).volume);
}

fn load(bytes: &[u8]) -> Body {
    let s = read(bytes).unwrap();
    assert_eq!((s.len(), s.end()), (1, bytes.len()));
    s.body(0).unwrap()
}

/// All kinds of bodies: exact and free-form, turned, and with curves between any
/// two kinds of surfaces.
fn bodies() -> Vec<(String, Body)> {
    let mut rng = Rng::new(11);
    let mut out: Vec<(String, Body)> = Vec::new();
    for (name, a) in parts() {
        let turned = a.transformed(&any_move(&mut rng));
        let free = to_nurbs(&a).unwrap();
        let far = free.transformed(&any_move(&mut rng));
        out.push((format!("{name} turned"), turned));
        out.push((format!("{name} free"), free));
        out.push((format!("{name} free, turned"), far));
        out.push((name.to_string(), a));
    }
    out
}

#[test]
fn a_body_comes_back_to_the_last_bit() {
    for (name, a) in bodies() {
        let bytes = file(&a);
        let b = load(&bytes);
        check(&b, 1e-7).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(file(&b) == bytes, "{name} is another file the second time");
        let (m, n) = (mass(&a), mass(&b));
        assert_eq!((m.volume, m.area, m.centroid), (n.volume, n.area, n.centroid), "{name}");
        // What is done to it gives the same bits, too.
        let size = a.bbox().size();
        let f = Frame::from_z(a.bbox().center(), vec3(0.3, 0.5, 1.0));
        let tool = cylinder(&f, 0.23 * size.x.min(size.y).min(size.z), 2.0 * size.norm());
        match (subtract(&a, &tool), subtract(&b, &tool)) {
            (Ok(a), Ok(b)) => assert!(file(&a) == file(&b), "{name} is cut in another way"),
            (a, b) => assert_eq!(a.err(), b.err(), "{name}"),
        }
    }
}

/// Bodies with edges off their faces: as they come from a file, cut, and grown by a
/// pad whose foot is a little below the face that it stands on.
fn loose_bodies() -> Vec<(&'static str, Body)> {
    let mut rng = Rng::new(5);
    let block = loose::honest(&loose::shifted(&loose::rounded_block(), 5e-5, &mut rng));
    let cut = subtract(&block, &loose::tool(1, &mut rng)).unwrap();
    let moved = cut.transformed(&any_move(&mut rng));
    let mut plate = Body::new();
    plate.append(&block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 30.0, 10.0)));
    let top = plate.faces().find(|f| f.1.normal(vec3(20.0, 15.0, 10.0)).z > 0.9).unwrap().0;
    let old = plate.remove_face(top).unwrap();
    let up = heartwood::math::Transform::translate(vec3(0.0, 0.0, 5e-5));
    let loops = old.loops.iter().map(|l| l.to_vec());
    plate.add_face(heartwood::topo::Face::new(old.surface.transformed(&up).0, old.sense, loops));
    let plate = loose::honest(&plate);
    // The layouts of all faces are there before the edges get wider.
    check(&plate, 1e-7).unwrap();
    let pad = union(&plate, &block_between(vec3(5.0, 0.0, 10.0), vec3(35.0, 20.0, 15.0))).unwrap();
    assert!(pad.gap() > 4e-5, "{:e}", pad.gap());
    // This one has more faces than the plate, so its sides stay in the result as they
    // were, and only the edges at its foot get wider.
    let foot = block_between(vec3(5.0, 0.0, 10.0), vec3(35.0, 25.0, 15.0));
    let foot = [12.0, 20.0, 28.0].iter().fold(foot, |b, &x| {
        subtract(&b, &cylinder(&Frame::WORLD.at(vec3(x, 15.0, 9.0)), 2.0, 9.0)).unwrap()
    });
    check(&foot, 1e-7).unwrap();
    let foot = union(&plate, &foot).unwrap();
    assert!(foot.gap() > 4e-5, "{:e}", foot.gap());
    vec![("block", block), ("cut block", cut), ("moved block", moved), ("pad", pad), ("foot", foot)]
}

#[test]
fn a_loose_body_comes_back_with_its_gaps() {
    for (name, a) in loose_bodies() {
        let bytes = file(&a);
        let b = load(&bytes);
        assert!(file(&b) == bytes, "{name} is another file the second time");
        check(&b, 1e-7).unwrap_or_else(|e| panic!("{name}: {e}"));
        let gaps =
            |b: &Body| b.edges().map(|(id, e)| (id, e.geom.gap.to_bits())).collect::<Vec<_>>();
        let radii =
            |b: &Body| b.vertices().map(|(id, v)| (id, v.tol.to_bits())).collect::<Vec<_>>();
        assert!(a.edges().any(|(_, e)| e.geom.gap > 1e-6), "{name} is exact");
        assert_eq!((gaps(&a), radii(&a), a.gap()), (gaps(&b), radii(&b), b.gap()), "{name}");
        // So does a block beside the pad, as close to its side as the edges there say.
        let beside = block_between(vec3(1.0, 8.0, 10.0), vec3(5.0 - 4e-5, 20.0, 14.0));
        match (union(&a, &beside), union(&b, &beside)) {
            (Ok(a), Ok(b)) => assert!(file(&a) == file(&b), "{name}, beside"),
            (a, b) => assert_eq!(a.err(), b.err(), "{name}, beside"),
        }
        // Cuts along its loose edges give the same bits, too.
        for (i, e) in a.edges().map(|x| x.1.geom.clone()).enumerate() {
            let tool = sphere(&Frame::WORLD.at(e.mid()), 0.7);
            match (subtract(&a, &tool), subtract(&b, &tool)) {
                (Ok(a), Ok(b)) => assert!(file(&a) == file(&b), "{name}, edge {i}"),
                (a, b) => assert_eq!(a.err(), b.err(), "{name}, edge {i}"),
            }
        }
    }
}

/// What is exact is written as before, so files from before edges had gaps are read
/// right. A program from then refuses the new ones by their version.
#[test]
fn a_file_of_the_first_version_is_read() {
    let plate = plate(2);
    let mut bytes = file(&plate);
    assert_eq!(bytes[8..10], [2, 0]);
    bytes[8] = 1;
    let old = load(&bytes);
    assert_eq!(old.gap(), 0.0);
    assert!(file(&old) == file(&plate));
}

#[test]
fn numbers_and_tags_stay() {
    let mut b = block_between(vec3(0.0, 0.0, 0.0), vec3(40.0, 40.0, 5.0));
    for i in 0..5 {
        let at = Frame::WORLD.at(vec3(5.0 + 7.0 * i as f64, 20.0, 0.0));
        b = subtract(&b, &cylinder(&at, 2.0, 5.0)).unwrap();
    }
    let mut tagged = Body::new();
    tagged.append(&b);
    let id = tagged.faces().next().unwrap().0;
    let face = tagged.face(id).clone().with_tag(u64::MAX);
    tagged.remove_face(id).unwrap();
    let id = tagged.add_face(face);
    let c = load(&file(&tagged));
    assert_eq!(c.face(id).tag, u64::MAX);
    let ids = |b: &Body| b.faces().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(ids(&c), ids(&tagged));
    // The next face gets the same number in both.
    let tool = cylinder(&Frame::WORLD.at(vec3(20.0, 32.0, 0.0)), 2.0, 5.0);
    assert_eq!(ids(&subtract(&c, &tool).unwrap()), ids(&subtract(&tagged, &tool).unwrap()));
}

fn plate(n: usize) -> Body {
    let mut b = block_between(vec3(0.0, 0.0, 0.0), vec3(10.0 * n as f64, 10.0 * n as f64, 5.0));
    let tools: Vec<Body> = (0..n * n)
        .map(|i| {
            let at = vec3(5.0 + 10.0 * (i % n) as f64, 5.0 + 10.0 * (i / n) as f64, 0.0);
            cylinder(&Frame::WORLD.at(at), 3.0, 5.0)
        })
        .collect();
    b = heartwood::boolean::subtract_all(&b, &tools).unwrap();
    b
}

#[test]
fn the_next_version_adds_only_what_is_new() {
    let mut versions = vec![plate(24)];
    let mut writer = Writer::new();
    let mut bytes = writer.add(&versions[0], "0");
    let first = bytes.len();
    for i in 0..20 {
        let at = vec3(3.0 + 10.0 * i as f64, 0.5, 4.0);
        let next = union(&versions[i], &block_between(at, at + vec3(1.0, -2.0, 3.0))).unwrap();
        let more = writer.add(&next, &format!("{}", i + 1));
        // Most of it is the list of the 576 outlines of the top, which is written anew.
        assert!(more.len() < first / 8, "version {i} takes {} of {first} bytes", more.len());
        bytes.extend(more);
        versions.push(next);
    }
    // The same body again costs next to nothing.
    assert!(writer.add(&versions[20], "").len() < 100);

    let saved = read(&bytes).unwrap();
    assert_eq!(saved.len(), versions.len());
    for (i, v) in versions.iter().enumerate() {
        assert_eq!(saved.name(i), format!("{i}"));
        assert!(file(&saved.body(i).unwrap()) == file(v));
    }
    let shared = |a: &Body, b: &Body| a.shared_chunks(b);
    let (a, b) = (saved.body(4).unwrap(), saved.body(5).unwrap());
    assert_eq!(shared(&a, &b), shared(&versions[4], &versions[5]));

    // A program can go on with the file after it was closed.
    let mut again = saved.writer();
    let last = saved.body(20).unwrap();
    let tool = cylinder(&Frame::WORLD.at(vec3(10.0, 10.0, 0.0)), 1.0, 5.0);
    let next = subtract(&last, &tool).unwrap();
    let more = again.add(&next, "after");
    assert!(more.len() < first / 8, "{} bytes", more.len());
    bytes.extend(more);
    let saved = read(&bytes).unwrap();
    assert_eq!(saved.len(), 22);
    assert!(file(&saved.body(21).unwrap()) == file(&next));
    assert_eq!(shared(&saved.body(21).unwrap(), &saved.body(20).unwrap()), shared(&next, &last));
}

/// A model can have many bodies, or none, and each version has its own.
#[test]
fn a_version_can_have_many_bodies() {
    let (a, b) = (plate(2), cylinder(&Frame::WORLD, 2.0, 9.0));
    let mut w = Writer::new();
    let mut bytes = w.add_all([(&a, "plate"), (&b, "pin"), (&b, "pin")]);
    let first = bytes.len();
    bytes.extend(w.add_all([]));
    bytes.extend(w.add_all([(&b, "pin"), (&a, "plate")]));
    // The last version is only a list of what is there already.
    assert!(bytes.len() - first < 200, "{first} {}", bytes.len());
    let s = read(&bytes).unwrap();
    let ranges: Vec<_> = (0..s.versions()).map(|v| s.version(v)).collect();
    assert_eq!(ranges, [0..3, 3..3, 3..5]);
    assert_eq!((s.name(1), s.name(4), s.len()), ("pin", "plate", 5));
    assert_eq!(s.body(4).unwrap().face_count(), a.face_count());
    // What was cut off in the middle of a version is not there at all.
    let s = read(&bytes[..first - 1]).unwrap();
    assert_eq!((s.versions(), s.len()), (0, 0));
}

#[test]
fn a_file_that_was_cut_off_keeps_the_versions_before() {
    let a = block_between(vec3(0.0, 0.0, 0.0), vec3(4.0, 4.0, 5.0));
    let b = subtract(&a, &cylinder(&Frame::WORLD.at(vec3(2.0, 2.0, 0.0)), 1.0, 5.0)).unwrap();
    let mut w = Writer::new();
    let mut bytes = w.add(&a, "a");
    let first = bytes.len();
    bytes.extend(w.add(&b, "b"));
    for n in first..bytes.len() {
        let s = read(&bytes[..n]).unwrap();
        assert_eq!((s.len(), s.end()), (1, first));
    }
    // A sector that was never written holds zeros, or something older.
    for fill in [0, 0xFF, b'x'] {
        let mut torn = bytes.clone();
        torn[first + 40..].fill(fill);
        assert_eq!(read(&torn).unwrap().end(), first);
        torn[first..].fill(fill);
        assert_eq!(read(&torn).unwrap().end(), first);
    }
    for n in 0..10 {
        assert_eq!(read(&bytes[..n]).err(), Some(SaveError::NotHeartwood));
    }
    let mut newer = bytes.clone();
    newer[8] = 200;
    assert_eq!(read(&newer).err(), Some(SaveError::Newer(200)));
    let text: Vec<u8> = bytes.iter().filter(|&&c| c != b'\r').copied().collect();
    assert_eq!(read(&text).err(), Some(SaveError::NotHeartwood));
}

/// The check value of a part, as the documentation of the format gives it.
fn seal(bytes: &mut [u8]) {
    let check = bytes[26..]
        .iter()
        .fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
    bytes[18..26].copy_from_slice(&check.to_le_bytes());
}

#[test]
fn a_file_made_to_do_harm_gives_an_error() {
    let list = bodies();
    let mut rng = Rng::new(7);
    let (mut refused, mut sound, mut faulty) = (0, 0, 0);
    for round in 0..6_000 {
        let mut bytes = file(&list[round % list.len()].1);
        for _ in 0..1 + rng.next_u64() % 3 {
            let at = 26 + rng.next_u64() as usize % (bytes.len() - 26);
            match rng.next_u64() % 5 {
                0 => bytes[at] = rng.next_u64() as u8,
                1 => bytes[at] ^= 1 << (rng.next_u64() % 8),
                2 => bytes[at] = 0xFF,
                3 => drop(bytes.remove(at)),
                _ => bytes.insert(at, rng.next_u64() as u8),
            }
        }
        let len = (bytes.len() - 26) as u64;
        bytes[10..18].copy_from_slice(&len.to_le_bytes());
        seal(&mut bytes);
        let Ok(b) =
            read(&bytes).and_then(|s| if s.is_empty() { Ok(Body::new()) } else { s.body(0) })
        else {
            refused += 1;
            continue;
        };
        match check(&b, 1e-7) {
            Ok(()) => sound += 1,
            Err(_) => faulty += 1,
        }
    }
    assert!(refused > 100 && sound > 100 && faulty > 100, "{refused} {sound} {faulty}");
}

/// Every byte of a small file in turn, with every small number in its place. A table
/// can then hold more things than the file says there are.
#[test]
fn a_wrong_byte_anywhere_gives_an_error_or_a_body() {
    let good = file(&block(&Frame::WORLD, vec3(1.0, 2.0, 3.0)));
    let mut refused = 0;
    for at in 26..good.len() {
        for x in 0..40 {
            let mut bytes = good.clone();
            bytes[at] = x;
            seal(&mut bytes);
            let read = read(&bytes);
            refused += read.is_err() as usize;
            let Ok(s) = read else { continue };
            for i in 0..s.len() {
                match s.body(i) {
                    Ok(b) => drop(check(&b, 1e-7)),
                    Err(_) => refused += 1,
                }
            }
        }
    }
    assert!(refused > 1000, "{refused}");
}

/// An arc of a million turns is cut into as many pieces when its face is laid out.
/// The file would take a few bytes, and the pieces gigabytes.
#[test]
fn an_arc_of_many_turns_is_refused() {
    let mut b = Body::new();
    for (_, e) in cylinder(&Frame::WORLD, 1.0, 1.0).edges() {
        b.add_edge(Arc::new(EdgeGeom::new(e.geom.curve.clone(), 0.0, 1e6)), e.v);
    }
    let first = 10;
    assert_eq!(read(&file(&b)).err(), Some(SaveError::Part(first)));
}

/// `check` finds an edge without vertices that is not a whole circle.
#[test]
fn a_rim_that_does_not_close_is_found() {
    for (turn, sound) in [(TAU, true), (0.5 * TAU, false), (TAU - 1e-5, false)] {
        // Two sides of a disc.
        let mut b = Body::new();
        let f = Frame::WORLD;
        let rim = EdgeGeom::new(Curve::circle(f, 2.0), 0.0, turn);
        let rim = b.add_edge(Arc::new(rim), [VertId::NONE; 2]);
        for up in [true, false] {
            b.add_face(Face::new(Surface::Plane(f), up, [vec![Fin { edge: rim, fwd: up }]]));
        }
        assert_eq!(check(&b, 1e-7).is_ok(), sound, "{turn}");
    }
}

/// What the reader refuses by itself, and what it leaves to `check`.
#[test]
fn the_reader_refuses_numbers_that_make_no_sense() {
    let refused = |b: &Body| read(&file(b)).and_then(|s| s.body(0)).is_err();
    let cube = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
    assert!(!refused(&cube));
    let mut b = cube.clone();
    b.add_vertex_tol(Vec3::ZERO, -5.0);
    assert!(refused(&b), "a tolerance below nought");
    let mut b = Body::new();
    let v = [Vec3::ZERO, Vec3::X].map(|p| b.add_vertex(p));
    let line = Curve::Line { o: Vec3::ZERO, d: Vec3::ZERO };
    b.add_edge(Arc::new(EdgeGeom::new(line, 0.0, 1.0)), v);
    assert!(refused(&b), "a line without a direction");
    // This ball would have a volume below nought.
    let mut b = Body::new();
    let f = Frame { z: -Vec3::Z, ..Frame::WORLD };
    b.add_face(Face::new(Surface::Sphere { f, r: 1.0 }, true, Vec::<Vec<Fin>>::new()));
    assert!(refused(&b), "a left-handed frame");

    // A corner that is off its edges makes sense by itself. The parts do not fit, and
    // that is for `check` to find.
    let mut b = Body::new();
    let v = [Vec3::ZERO, vec3(1.0, 0.5, 0.0)].map(|p| b.add_vertex(p));
    let line = Curve::Line { o: Vec3::ZERO, d: Vec3::X };
    b.add_edge(Arc::new(EdgeGeom::new(line, 0.0, 1.0)), v);
    assert!(!refused(&b) && check(&load(&file(&b)), 1e-7).is_err());
}

/// The side of a barrel is a ring whose tube has its centre beyond the axis, so
/// its major radius is negative. In a flare it is positive but less than the
/// minor one.
#[test]
fn barrels_and_flares_come_back() {
    for (c, major) in [(-0.5, -0.5), (0.5, 0.5)] {
        let r = 2.0 - c;
        let end = c + (r * r - 1.0f64).sqrt();
        let mut d = Profile::on(Frame::from_zx(Vec3::ZERO, -Vec3::Y, Vec3::X));
        d.move_to((0.0, -1.0)).line_to((end, -1.0)).arc_through((2.0, 0.0), (end, 1.0));
        d.line_to((0.0, 1.0)).close();
        let a = revolve(&d.build().unwrap(), Vec3::ZERO, Vec3::Z, TAU).unwrap();
        let ring = a.faces().find_map(|(_, f)| match f.surface {
            Surface::Torus { major, .. } => Some(major),
            _ => None,
        });
        assert!((ring.unwrap() - major).abs() < 1e-12, "{ring:?}");
        let bytes = file(&a);
        let b = load(&bytes);
        check(&b, 1e-7).unwrap();
        assert_eq!(mass(&a).volume.to_bits(), mass(&b).volume.to_bits());
        assert_eq!(file(&b), bytes);
    }
}
