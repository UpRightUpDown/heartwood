//! Times the cases C16 of `bench/baselines/cases.md`: points, rays, closest
//! points and mass properties. Run with
//! `cargo run --release -p heartwood --example bench_query`. Words after `--`
//! pick the bodies whose name contains one of them.
//!
//! Prints the median and the fastest run. Times of queries are per query, for
//! 100000 queries, or fewer where that takes long.

mod common;

use heartwood::Body;
use heartwood::mass::mass;
use heartwood::query::{Side, closest_point, contains, first_hit, ray};
use heartwood::topo::check;
use std::hint::black_box;

const COUNT: usize = 100_000;

fn line(body: &str, what: &str, unit: &str, k: f64, t: (f64, f64), note: String) {
    println!("{body:<10}{what:<28}{:>10.4}{:>10.4} {unit:<6}{note}", t.0 * k, t.1 * k);
}

fn main() {
    let pick: Vec<String> = std::env::args().skip(1).collect();
    println!("{:<10}{:<28}{:>10}{:>10}", "body", "work", "median", "fastest");
    let bodies: [(&str, fn() -> Body); 3] = [
        ("plate10", || common::plate(10)),
        ("plate32", || common::plate(32)),
        ("bracket2", common::bracket),
    ];
    for (name, make) in bodies {
        if !pick.is_empty() && !pick.iter().any(|p| name.contains(p.as_str())) {
            continue;
        }
        let b = make();
        check(&b, 1e-9).expect("valid body");
        let (points, dirs) = common::queries(&b, COUNT);
        let all = || points.iter().zip(&dirs);
        let per = 1.0 / COUNT as f64;

        let mut n = 0;
        let t = common::time(|| {
            n = points.iter().filter(|p| contains(&b, **p, 1e-7) == Side::In).count()
        });
        line(name, "point, one by one", "us", per, t, format!("{n} inside"));
        let t = common::time(|| n = all().map(|(p, d)| ray(&b, *p, *d).len()).sum());
        line(name, "ray, one by one", "us", per, t, format!("{n} hits"));
        let t = common::time(|| n = all().filter(|q| first_hit(&b, *q.0, *q.1).is_some()).count());
        line(name, "first hit, one by one", "us", per, t, format!("{n} hits"));
        let few = &points[..COUNT / 10];
        let mut sum = 0.0;
        let t = common::time(|| {
            sum = few.iter().filter_map(|p| closest_point(&b, *p)).map(|c| c.dist).sum()
        });
        line(name, "closest, one by one", "us", 10.0 * per, t, format!("mean {:.6}", sum * 1e-4));

        let m = mass(&b);
        let t = common::time(|| _ = black_box(mass(black_box(&b))));
        line(name, "mass, same body", "us", 1.0, t, format!("volume {:.6}", m.volume));
        let fresh: Vec<Body> = (0..200).map(|_| make()).collect();
        let mut i = 0;
        let t = common::time(|| {
            _ = black_box(mass(black_box(&fresh[i % 200])));
            i += 1;
        });
        line(name, "mass, body seen first", "us", 1.0, t, format!("area {:.6}", m.area));
    }
}
