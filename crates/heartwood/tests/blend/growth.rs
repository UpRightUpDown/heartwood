//! The time for each edge must not depend on how many edges there are.
//!
//! All strips of a plate with many pockets end on one face. A step that walks
//! over that face for every strip does not show on small bodies, and takes
//! seconds on large ones.

use super::*;
use heartwood::boolean::subtract_all;
use std::time::Instant;

/// A plate with `n * n` square pockets.
fn pockets(n: usize, t: &Transform) -> Body {
    let l = 10.0 * n as f64;
    let pocket = |k: usize| {
        let o = vec3((k / n) as f64 * 10.0 + 2.0, (k % n) as f64 * 10.0 + 2.0, 1.0);
        block_between(o, o + vec3(6.0, 6.0, 7.0))
    };
    let tools: Vec<Body> = (0..n * n).map(pocket).collect();
    subtract_all(&block_between(Vec3::ZERO, vec3(l, l, 5.0)), &tools).unwrap().transformed(t)
}

/// The shortest of some runs, in seconds.
fn time(f: impl Fn() -> Body) -> f64 {
    let run = |_| {
        let start = Instant::now();
        std::hint::black_box(f());
        start.elapsed().as_secs_f64()
    };
    (0..5).map(run).fold(f64::INFINITY, f64::min)
}

#[test]
fn four_times_the_edges_take_about_four_times_as_long() {
    let turn = Transform::rotate(vec3(3.0, 1.0, 2.0), vec3(1.0, 2.0, -0.7), 1.234);
    for t in [Transform::IDENTITY, turn] {
        let back = t.inverse();
        let bodies = [8, 16].map(|n| (10.0 * n as f64, pockets(n, &t)));
        for upright in [false, true] {
            let [few, many] = [0, 1].map(|i| {
                let (l, b) = &bodies[i];
                let edges = edges_where(b, |p| {
                    let p = back.point(p);
                    let inner = [p.x, p.y].iter().all(|x| *x > 0.1 && *x < l - 0.1);
                    inner && if upright { p.z > 1.1 && p.z < 4.9 } else { p.z > 4.9 }
                });
                assert_eq!(edges.len() as f64, 0.04 * l * l);
                time(|| round(b, &edges, 1.0).unwrap())
            });
            // A step that is quadratic makes this 16.
            let ratio = many / few;
            assert!(ratio < 10.0, "upright {upright}: {few} s, then {many} s, {ratio} times");
        }
    }
}
