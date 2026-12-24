//! Times edits of faces. Run with
//! `cargo run --release -p heartwood --example bench_direct`. Words after `--`
//! pick the cases whose name contains one of them.
//!
//! Prints the median and the fastest run in microseconds, and the number of
//! faces of the result.

use heartwood::Body;
use heartwood::boolean::{subtract_all, union};
use heartwood::direct::*;
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Point, Transform, Vec3};
use heartwood::primitives::{block_between, cylinder};
use heartwood::topo::{FaceId, Loc};
use std::hint::black_box;
use std::time::{Duration, Instant};

fn boxed(x: [f64; 3], s: [f64; 3]) -> Body {
    block_between(vec3(x[0], x[1], x[2]), vec3(x[0] + s[0], x[1] + s[1], x[2] + s[2]))
}

fn at(b: &Body, x: f64, y: f64, z: f64) -> FaceId {
    let p: Point = vec3(x, y, z);
    b.faces()
        .find(|(id, f)| f.surface.dist(p).abs() < 1e-6 && b.chart(*id).locate(p, 1e-6) != Loc::Out)
        .expect("a face at the point")
        .0
}

/// A plate with `n` by `n` round holes, 10 apart.
fn holes(n: usize) -> Body {
    let w = 10.0 * n as f64;
    let spot = |i: usize| vec3((i % n) as f64 * 10.0 + 5.0, (i / n) as f64 * 10.0 + 5.0, -1.0);
    let tools: Vec<Body> =
        (0..n * n).map(|i| cylinder(&Frame::WORLD.at(spot(i)), 3.0, 7.0)).collect();
    subtract_all(&boxed([0.0; 3], [w, w, 5.0]), &tools).unwrap()
}

/// A plate with `n` by `n` square bosses, 10 apart.
fn bosses(n: usize) -> Body {
    let w = 10.0 * n as f64;
    let mut b = boxed([0.0; 3], [w, w, 5.0]);
    for i in 0..n * n {
        let (x, y) = ((i % n) as f64 * 10.0 + 2.0, (i / n) as f64 * 10.0 + 2.0);
        b = union(&b, &boxed([x, y, 4.0], [6.0, 5.0, 4.0])).unwrap();
    }
    b
}

fn time(name: &str, mut f: impl FnMut() -> Body) {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if !words.is_empty() && !words.iter().any(|w| name.contains(w.as_str())) {
        return;
    }
    let mut t = Vec::new();
    let end = Instant::now() + Duration::from_millis(300);
    let mut faces = 0;
    while t.len() < 15 || (Instant::now() < end && t.len() < 50_000) {
        let s = Instant::now();
        let b = black_box(f());
        t.push(s.elapsed().as_secs_f64() * 1e6);
        faces = b.face_count();
    }
    t.sort_by(f64::total_cmp);
    println!("{name:38} {:9.2} {:9.2} {faces:6}", t[t.len() / 2], t[0]);
}

fn main() {
    println!("{:38} {:>9} {:>9} {:>6}", "", "median us", "best us", "faces");
    let b = boxed([0.0; 3], [40.0, 30.0, 20.0]);
    let (top, left) = (at(&b, 9.0, 9.0, 20.0), at(&b, 0.0, 9.0, 9.0));
    time("C12 box, shell, top open", || shell(&b, 2.0, &[top]).unwrap());
    time("box, shell, closed", || shell(&b, 2.0, &[]).unwrap());
    time("box, shell, two faces open", || shell(&b, 2.0, &[top, left]).unwrap());
    time("box, offset all", || offset_body(&b, 1.0).unwrap());
    time("box, offset one", || offset_faces(&b, &[(top, 1.0)]).unwrap());
    let sides = [left, at(&b, 40.0, 9.0, 9.0), at(&b, 9.0, 0.0, 9.0), at(&b, 9.0, 30.0, 9.0)];
    time("box, draft four sides", || draft(&b, &sides, &Frame::WORLD, Vec3::Z, 0.05).unwrap());

    let rod = cylinder(&Frame::WORLD, 10.0, 20.0);
    let end = at(&rod, 0.0, 0.0, 20.0);
    time("cylinder, shell, top open", || shell(&rod, 2.0, &[end]).unwrap());

    let small = holes(3);
    let hole = at(&small, 2.0, 5.0, 2.0);
    let top = at(&small, 0.5, 0.5, 5.0);
    time("9 holes, delete one", || delete_faces(&small, &[hole]).unwrap());
    time("9 holes, shell, top open", || shell(&small, 0.5, &[top]).unwrap());

    let many = holes(31);
    let hole = at(&many, 152.0, 155.0, 2.0);
    let wall = at(&many, 0.0, 9.0, 2.0);
    time("961 holes, widen one", || offset_faces(&many, &[(hole, -0.5)]).unwrap());
    time("961 holes, move one", || {
        move_faces(&many, &[hole], &Transform::translate(vec3(0.5, 0.25, 0.0))).unwrap()
    });
    time("961 holes, delete one", || delete_faces(&many, &[hole]).unwrap());
    time("961 holes, move an outer wall", || offset_faces(&many, &[(wall, 1.0)]).unwrap());
    time("961 holes, offset all", || offset_body(&many, 0.25).unwrap());

    let many = bosses(15);
    let top = at(&many, 74.0, 74.0, 8.0);
    let side = at(&many, 72.0, 74.0, 6.0);
    time("225 bosses, raise one", || offset_faces(&many, &[(top, 1.0)]).unwrap());
    time("225 bosses, widen one", || offset_faces(&many, &[(side, 1.0)]).unwrap());
    time("225 bosses, offset all", || offset_body(&many, 0.25).unwrap());
    time("225 bosses, shell, closed", || shell(&many, 0.5, &[]).unwrap());
}
