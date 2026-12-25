//! Times edits of faces. Run with
//! `cargo run --release -p heartwood --example bench_direct`. Words after `--`
//! pick the cases whose name contains one of them.
//!
//! Prints the median and the fastest run in microseconds, and the number of
//! faces of the result. The cases of `growth` run the same edit on parts of
//! different sizes. Their time should grow as the size does.

use heartwood::Body;
use heartwood::boolean::{subtract_all, union};
use heartwood::direct::*;
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Point, Transform, Vec3};
use heartwood::primitives::{block_between, cylinder, prism, torus};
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
    while t.len() < 5 || (Instant::now() < end && t.len() < 50_000) {
        let s = Instant::now();
        let b = black_box(f());
        t.push(s.elapsed().as_secs_f64() * 1e6);
        faces = b.face_count();
    }
    t.sort_by(f64::total_cmp);
    println!("{name:38} {:9.2} {:9.2} {faces:6}", t[t.len() / 2], t[0]);
}

/// A bar with `n` teeth of different widths, 2.5 apart.
fn comb(n: usize) -> Body {
    let mut p = vec![vec2(2.5 * n as f64, 0.0), vec2(2.5 * n as f64, 5.0)];
    for i in (0..n).rev() {
        let (x, w) = (2.5 * i as f64 + 0.25, 1.0 + 0.5 * (i * 7 % n) as f64 / n as f64);
        p.extend([vec2(x + w, 5.0), vec2(x + w, 8.0), vec2(x, 8.0), vec2(x, 5.0)]);
    }
    p.extend([vec2(0.0, 5.0), vec2(0.0, 0.0)]);
    prism(&Frame::WORLD, &p, 6.0)
}

/// A prism over a regular polygon with `n` sides.
fn drum(n: usize) -> Body {
    let corner = |i: usize| {
        let a = std::f64::consts::TAU * i as f64 / n as f64;
        let r = n as f64;
        vec2(r * libm::cos(a), r * libm::sin(a))
    };
    prism(&Frame::WORLD, &(0..n).map(corner).collect::<Vec<_>>(), 10.0)
}

fn growth() {
    for n in [8, 16, 32] {
        let b = holes(n);
        let is_round = |f: &(FaceId, &heartwood::topo::Face)| !f.1.surface.is_plane();
        let walls: Vec<FaceId> = b.faces().filter(is_round).map(|f| f.0).collect();
        let n = n * n;
        time(&format!("growth, {n} holes, offset"), || offset_body(&b, 0.1).unwrap());
        time(&format!("growth, {n} holes, close at once"), || {
            offset_faces(&b, &walls.iter().map(|&f| (f, 3.5)).collect::<Vec<_>>()).unwrap()
        });
        let far = |i: usize| 3.5 + 3.0 * (i * 7 % n) as f64 / n as f64;
        let list: Vec<(FaceId, f64)> = walls.iter().zip(0..).map(|(&f, i)| (f, far(i))).collect();
        time(&format!("growth, {n} holes, close one by one"), || offset_faces(&b, &list).unwrap());
        time(&format!("growth, {n} holes, delete all"), || delete_faces(&b, &walls).unwrap());
        time(&format!("growth, {n} holes, shell, closed"), || shell(&b, 0.5, &[]).unwrap());
    }
    for n in [8, 16, 24] {
        let b = bosses(n);
        let above = |f: &(FaceId, &heartwood::topo::Face)| b.face_bbox(f.0).max.z > 5.5;
        let all: Vec<FaceId> = b.faces().filter(above).map(|f| f.0).collect();
        time(&format!("growth, {} bosses, delete all", n * n), || delete_faces(&b, &all).unwrap());
    }
    for n in [64, 128, 256] {
        let b = comb(n);
        time(&format!("growth, {n} teeth vanish"), || offset_body(&b, -0.9).unwrap());
    }
    for n in [128, 512, 1024] {
        let b = drum(n);
        let top = at(&b, 0.0, 0.0, 10.0);
        time(&format!("growth, {n} sides, offset"), || offset_body(&b, 0.5).unwrap());
        time(&format!("growth, {n} sides, shell, top open"), || shell(&b, 0.5, &[top]).unwrap());
    }
    // Rings are slow to intersect with other round faces.
    let hole = |x: f64, z: f64| cylinder(&Frame::WORLD.at(vec3(x, 0.0, z)), 1.0, 9.0);
    let b = subtract_all(&torus(&Frame::WORLD, 10.0, 3.0), &[hole(10.0, 0.0), hole(-10.0, 1.0)]);
    let b = b.unwrap();
    for d in [-0.5, -0.9, -1.0, -1.83] {
        time(&format!("ring with two pockets, {d}"), || {
            offset_body(&b, d).unwrap_or_else(|_| Body::new())
        });
    }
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
    growth();
}
