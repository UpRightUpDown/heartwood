//! Heartwood's own file format.

mod common;

use common::{any_move, parts};
use heartwood::audit::Rng;
use heartwood::boolean::{subtract, union};
use heartwood::convert::to_nurbs;
use heartwood::geom::{Curve, Surface};
use heartwood::mass::mass;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::save::{SaveError, Writer, read};
use heartwood::topo::{Body, EdgeGeom, Face, Fin, VertId, check::check};
use std::f64::consts::TAU;
use std::sync::Arc;

fn file(b: &Body) -> Vec<u8> {
    Writer::new().add(b, "part")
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

/// The reader takes any arc for an edge without vertices, and `check` finds the one that
/// is not a whole circle.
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
        let b = load(&file(&b));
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
