//! Times fillets and chamfers on the C11 cases of `bench/baselines/cases.md`,
//! and one edge of a large body.
//!
//! Run with `cargo run --release --example bench_blend`.

use heartwood::blend::{Chamfer, chamfer, fillet};
use heartwood::boolean::subtract_all;
use heartwood::mass::volume;
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Point, Transform, Vec3};
use heartwood::primitives::{block, block_between, cylinder, prism};
use heartwood::topo::{Body, EdgeId, check};
use std::hint::black_box;
use std::time::{Duration, Instant};

/// Best and median time of one call.
fn time(mut f: impl FnMut() -> Body) -> (f64, f64) {
    black_box(f());
    let mut t: Vec<f64> = Vec::new();
    let start = Instant::now();
    while t.len() < 50 || start.elapsed() < Duration::from_millis(400) {
        let s = Instant::now();
        let b = f();
        t.push(s.elapsed().as_secs_f64() * 1e6);
        drop(black_box(b));
    }
    t.sort_by(f64::total_cmp);
    (t[0], t[t.len() / 2])
}

fn show(name: &str, f: impl FnMut() -> Body) {
    let mut f = f;
    let b = f();
    check(&b, 1e-7).unwrap();
    let (best, median) = time(f);
    println!(
        "{name:34} {best:9.2} us best {median:9.2} us median  {:5} faces {:5} edges {:5} vertices  volume {:.6}",
        b.face_count(),
        b.edge_count(),
        b.vertex_count(),
        volume(&b)
    );
}

fn at(b: &Body, f: impl Fn(Point) -> bool) -> Vec<EdgeId> {
    b.edges().filter(|(_, e)| f(e.geom.mid())).map(|e| e.0).collect()
}

fn with<T: Copy>(edges: &[EdgeId], t: T) -> Vec<(EdgeId, T)> {
    edges.iter().map(|&e| (e, t)).collect()
}

fn main() {
    let turn = Transform::rotate(vec3(3.0, 1.0, 2.0), vec3(1.0, 2.0, -0.7), 1.234);
    for (kind, t) in [("", Transform::IDENTITY), (", turned", turn)] {
        let b = block(&Frame::WORLD, vec3(40.0, 30.0, 20.0)).transformed(&t);
        let all: Vec<EdgeId> = b.edges().map(|e| e.0).collect();
        let list = with(&all, 3.0);
        show(&format!("fillet-box12{kind}"), || fillet(&b, &list).unwrap());
        let list = with(&all, Chamfer::Equal(3.0));
        show(&format!("chamfer-box12{kind}"), || chamfer(&b, &list).unwrap());

        let f = Frame { o: vec3(0.0, 30.0, 0.0), x: Vec3::X, y: Vec3::Z, z: -Vec3::Y };
        let p = [(0.0, 0.0), (40.0, 0.0), (40.0, 8.0), (8.0, 8.0), (8.0, 40.0), (0.0, 40.0)];
        let bracket = prism(&f, &p.map(|(x, y)| vec2(x, y)), 30.0).transformed(&t);
        let back = t.inverse();
        let line = |x: f64, z: f64| {
            let e = at(&bracket, |p| {
                let p = back.point(p);
                (p.x - x).abs() < 1e-9 && (p.z - z).abs() < 1e-9
            });
            e[0]
        };
        let list = [(line(8.0, 8.0), 6.0), (line(0.0, 0.0), 14.0)];
        show(&format!("bracket-fillet1{kind}"), || fillet(&bracket, &list).unwrap());
        let one = fillet(&bracket, &list).unwrap();
        let rim = with(&at(&one, |p| back.point(p).y.abs() < 1e-9), 2.0);
        show(&format!("bracket-fillet2{kind}"), || fillet(&one, &rim).unwrap());

        // One edge, on its own and on a plate with a thousand holes.
        let edge = |b: &Body| {
            at(b, |p| {
                let p = back.point(p);
                p.y.abs() < 1e-9 && p.z.abs() < 1e-9
            })
        };
        let list = with(&edge(&b), 3.0);
        show(&format!("one edge of a block{kind}"), || fillet(&b, &list).unwrap());
        let n = 32;
        let plate = block_between(Vec3::ZERO, vec3(10.0 * n as f64, 10.0 * n as f64, 5.0));
        let tools: Vec<Body> = (0..n * n)
            .map(|k| {
                let o = vec3((k / n) as f64 * 10.0 + 5.0, (k % n) as f64 * 10.0 + 5.0, -1.0);
                cylinder(&Frame::WORLD.at(o), 3.0, 7.0)
            })
            .collect();
        let plate = subtract_all(&plate, &tools).unwrap().transformed(&t);
        // A moved body has no box tree yet. The first change makes one.
        let far = at(&plate, |p| back.point(p).dist(vec3(320.0, 320.0, 2.5)) < 1.0);
        let plate = fillet(&plate, &with(&far, 1.0)).unwrap();
        let list = with(&edge(&plate), 1.5);
        show(&format!("one edge, 1024 holes{kind}"), || fillet(&plate, &list).unwrap());
        let hole = at(&plate, |p| {
            let p = back.point(p);
            p.z.abs() < 1e-9 && p.dist(vec3(155.0, 155.0, 0.0)) < 4.0
        });
        let list = with(&hole, 1.0);
        show(&format!("one hole of 1024{kind}"), || fillet(&plate, &list).unwrap());
        let rims = at(&plate, |p| {
            let p = back.point(p);
            p.z.abs() < 1e-9 && p.x > 0.1 && p.x < 318.5 && p.y > 0.1 && p.y < 318.5
        });
        let list = with(&rims, 1.0);
        show(&format!("1024 holes{kind}"), || fillet(&plate, &list).unwrap());

        // All rims and all upright edges of many pockets, to see that the time
        // for each edge stays the same.
        for n in [8, 16, 32] {
            let l = 10.0 * n as f64;
            let plate = block_between(Vec3::ZERO, vec3(l, l, 5.0));
            let tools: Vec<Body> = (0..n * n)
                .map(|k| {
                    let o = vec3((k / n) as f64 * 10.0 + 2.0, (k % n) as f64 * 10.0 + 2.0, 1.0);
                    block_between(o, o + vec3(6.0, 6.0, 7.0))
                })
                .collect();
            let plate = subtract_all(&plate, &tools).unwrap().transformed(&t);
            let inner = |p: Point| p.x > 0.1 && p.x < l - 0.1 && p.y > 0.1 && p.y < l - 0.1;
            let rims = at(&plate, |p| {
                let p = back.point(p);
                (p.z - 5.0).abs() < 1e-9 && inner(p)
            });
            let list = with(&rims, 1.0);
            show(&format!("{} edges of pockets{kind}", rims.len()), || {
                fillet(&plate, &list).unwrap()
            });
            let list = with(&rims, Chamfer::Equal(1.0));
            show(&format!("{} chamfers of pockets{kind}", rims.len()), || {
                chamfer(&plate, &list).unwrap()
            });
            let sides = at(&plate, |p| {
                let p = back.point(p);
                p.z > 1.0 + 1e-9 && p.z < 5.0 - 1e-9 && inner(p)
            });
            let list = with(&sides, 1.0);
            show(&format!("{} upright edges{kind}", sides.len()), || {
                fillet(&plate, &list).unwrap()
            });
        }
    }
}
