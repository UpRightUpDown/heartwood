//! Many threads use the same bodies at once.
//!
//! Copies and versions of a body share memory, and much is worked out on first use and
//! kept beside the body. So every round starts with new bodies on which nothing is worked
//! out yet, lets all threads go at the same moment, and compares with what one thread gets.
//! ThreadSanitizer sees more than the comparison; `fuzz/README.md` says how to run it.

use heartwood::boolean::{subtract, subtract_all, union};
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::mesh::{MeshOptions, mesh, mesh_serial};
use heartwood::primitives::{block, cylinder, sphere, torus};
use heartwood::relate::{distance, section};
use heartwood::topo::{Body, check};
use heartwood::{Placed, audit, convert, mass, query, save};
use std::sync::Barrier;
use std::thread;

const THREADS: usize = 8;

/// A plate with holes, enough faces for several chunks, and nothing worked out.
fn plate() -> Body {
    let tools: Vec<Body> = (0..36)
        .map(|i| {
            let at = vec3((i % 6) as f64 * 5.0 + 3.0, (i / 6) as f64 * 5.0 + 3.0, -1.0);
            cylinder(&Frame::WORLD.at(at), 1.2 + 0.01 * i as f64, 4.0)
        })
        .collect();
    let plate = subtract_all(&block(&Frame::WORLD, vec3(31.0, 31.0, 2.0)), &tools).unwrap();
    // A saved body comes back without what was worked out about it.
    let bytes = save::Writer::new().add(&plate, "plate");
    save::read(&bytes).unwrap().body(0).unwrap()
}

/// Something round and something with free-form faces.
fn others() -> Vec<Body> {
    let ring = torus(&Frame::WORLD, 3.0, 1.0);
    let ball = sphere(&Frame::WORLD.at(vec3(3.0, 0.0, 0.0)), 1.5);
    let rod = convert::to_nurbs(&cylinder(&Frame::WORLD, 1.0, 3.0)).unwrap();
    vec![subtract(&ring, &ball).unwrap(), rod]
}

fn bits(list: impl IntoIterator<Item = f64>) -> Vec<u64> {
    list.into_iter().map(f64::to_bits).collect()
}

/// One use of a body, by number. Gives bits that must not depend on the threads.
fn work(kind: usize, b: &Body) -> Vec<u64> {
    let centre = b.bbox().center();
    let opt = MeshOptions { chord: 0.05, angle: 0.5 };
    match kind % 10 {
        0 => {
            let m = mass::mass(b);
            bits([m.volume, m.area, m.centroid.x, m.centroid.y, m.centroid.z])
        }
        1 => {
            let m = mesh(b, &opt);
            assert!(m.is_closed());
            bits(m.positions.into_iter().flatten())
        }
        2 => bits(mesh_serial(b, &opt).positions.into_iter().flatten()),
        3 => {
            let tool = cylinder(&Frame::WORLD.at(centre - Vec3::Z * 9.0), 0.4, 18.0);
            let c = subtract(b, &tool).unwrap();
            check(&c, 1e-6).unwrap();
            bits([mass::volume(&c)])
        }
        4 => {
            // The copy shares all chunks until it is changed.
            let copy = b.clone();
            let moved = copy.transformed(&Transform::translate(vec3(0.3, 0.2, 0.1)));
            let c = union(&copy, &moved).unwrap();
            check(&c, 1e-6).unwrap();
            bits([mass::volume(&copy), mass::volume(&moved), mass::volume(&c)])
        }
        5 => {
            let mut out = Vec::new();
            for i in 0..40 {
                let p = centre + vec3(i as f64 * 0.7 - 14.0, i as f64 * 0.3 - 6.0, 0.1);
                let c = query::closest_point(b, p).unwrap();
                out.extend([c.dist, query::ray(b, p, Vec3::X).len() as f64]);
                out.push((query::contains(b, p, 1e-7) == query::Side::In) as u8 as f64);
            }
            bits(out)
        }
        6 => {
            let s = section(b, centre, vec3(0.1, 0.2, 1.0)).unwrap();
            bits([s.area()])
        }
        7 => {
            check(b, 1e-6).unwrap();
            audit::audit_body(b).unwrap();
            Vec::new()
        }
        8 => {
            let ball = sphere(&Frame::WORLD.at(centre + Vec3::Z * 9.0), 1.0);
            bits([distance(b, &ball).unwrap().dist])
        }
        _ => {
            let p = Placed::new(b.clone(), Transform::rotate(Vec3::ZERO, Vec3::X, 0.4));
            let bytes = save::Writer::new().add(b, "x");
            bits([p.mass().volume, mass::volume(p.body())])
                .into_iter()
                .chain(bytes.iter().map(|&b| b as u64))
                .collect()
        }
    }
}

fn many_threads(make: impl Fn() -> Body, rounds: usize) {
    let one = make();
    let kinds = 10;
    let want: Vec<Vec<u64>> = (0..kinds).map(|k| work(k, &one)).collect();
    for round in 0..rounds {
        let fresh = make();
        let start = Barrier::new(THREADS);
        thread::scope(|s| {
            for t in 0..THREADS {
                let (fresh, start, want) = (&fresh, &start, &want);
                s.spawn(move || {
                    // Half of the threads have a copy of their own, which shares memory.
                    let copy = fresh.clone();
                    let b = if t % 2 == 0 { fresh } else { &copy };
                    start.wait();
                    for i in 0..kinds {
                        // In some rounds all threads do the same thing at the same time.
                        let k = if round % 2 == 0 { i } else { i + t };
                        assert_eq!(work(k, b), want[k % kinds], "use {} in thread {t}", k % kinds);
                    }
                });
            }
        });
    }
}

#[test]
fn a_plate_is_the_same_for_many_threads() {
    many_threads(plate, 4);
}

#[test]
fn round_and_free_form_bodies_are_the_same_for_many_threads() {
    for i in 0..2 {
        many_threads(|| others().swap_remove(i), 2);
    }
}

#[test]
fn versions_can_be_made_and_dropped_while_others_read() {
    let first = plate();
    let want = mass::volume(&first);
    thread::scope(|s| {
        for t in 0..THREADS {
            let first = &first;
            s.spawn(move || {
                let mut b = first.clone();
                for i in 0..6 {
                    let at = vec3(5.5 + 5.0 * i as f64, 5.5 + 2.5 * t as f64, -1.0);
                    let next = subtract(&b, &cylinder(&Frame::WORLD.at(at), 0.3, 4.0)).unwrap();
                    assert!(mass::volume(&next) < mass::volume(&b));
                    // The old version goes away here.
                    b = next;
                }
                check(&b, 1e-6).unwrap();
                assert_eq!(mass::volume(first).to_bits(), want.to_bits());
            });
        }
    });
}
