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
use heartwood::query::{
    Closest, Side, closest_many, closest_point, contains, contains_many, first_hit, ray, rays_many,
};
use heartwood::topo::check;
use std::hint::black_box;

const COUNT: usize = 100_000;

fn line(body: &str, what: &str, unit: &str, k: f64, t: (f64, f64), note: String) {
    println!("{body:<10}{what:<28}{:>10.4}{:>10.4} {unit:<6}{note}", t.0 * k, t.1 * k);
}

fn main() {
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    let pick: Vec<String> = std::env::args().skip(1).collect();
    println!("{:<10}{:<28}{:>10}{:>10}", "body", "work", "median", "fastest");
    type Make = fn() -> Body;
    let plates = [("plate10", (|| common::plate(10)) as Make), ("plate32", || common::plate(32))];
    for (name, make) in plates.into_iter().chain([("bracket2", common::bracket as Make)]) {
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
        let count = |sides: Vec<Side>| sides.iter().filter(|s| **s == Side::In).count();
        let t = common::time(|| n = one.install(|| count(contains_many(&b, &points, 1e-7))));
        line(name, "points, one thread", "us", per, t, format!("{n} inside"));
        let t = common::time(|| n = count(contains_many(&b, &points, 1e-7)));
        line(name, "points, all threads", "us", per, t, format!("{n} inside"));
        let t = common::time_with(make, |b| {
            n = one.install(|| count(contains_many(&b, &points, 1e-7)));
        });
        line(name, "points, body seen first", "us", per, t, format!("{n} inside"));

        let t = common::time(|| n = all().map(|(p, d)| ray(&b, *p, *d).len()).sum());
        line(name, "ray, one by one", "us", per, t, format!("{n} hits"));
        let rays: Vec<_> = points.iter().copied().zip(dirs.iter().copied()).collect();
        let t = common::time(|| n = one.install(|| rays_many(&b, &rays).all().len()));
        line(name, "rays, one thread", "us", per, t, format!("{n} hits"));
        let t = common::time(|| n = rays_many(&b, &rays).all().len());
        line(name, "rays, all threads", "us", per, t, format!("{n} hits"));
        let t = common::time(|| n = all().filter(|q| first_hit(&b, *q.0, *q.1).is_some()).count());
        line(name, "first hit, one by one", "us", per, t, format!("{n} hits"));
        let few = &points;
        let mut sum = 0.0;
        let t = common::time(|| {
            sum = few.iter().filter_map(|p| closest_point(&b, *p)).map(|c| c.dist).sum()
        });
        line(name, "closest, one by one", "us", per, t, format!("mean {:.6}", sum * 1e-5));

        let total = |all: Vec<Option<Closest>>| all.iter().flatten().map(|c| c.dist).sum::<f64>();
        let t = common::time(|| sum = one.install(|| total(closest_many(&b, &points))));
        line(name, "closest, many, one thread", "us", per, t, format!("mean {:.6}", sum * 1e-5));

        let m = mass(&b);
        let t = common::time(|| (0..100).for_each(|_| _ = black_box(mass(black_box(&b)))));
        line(name, "mass, same body", "us", 0.01, t, format!("volume {:.6}", m.volume));
        let t = common::time_with(make, |b| _ = black_box(mass(&b)));
        line(name, "mass, body seen first", "us", 1.0, t, format!("area {:.6}", m.area));
        let m = mass(&common::drilled(&b));
        let t = common::time_with(|| common::drilled(&b), |b| _ = black_box(mass(&b)));
        line(name, "mass, after drilling a hole", "us", 1.0, t, format!("volume {:.6}", m.volume));
    }
}
