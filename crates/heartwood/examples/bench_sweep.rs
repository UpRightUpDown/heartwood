//! Times sweeps of flat profiles. Run with
//! `cargo run --release -p heartwood --example bench_sweep`. Words after `--`
//! pick the lines whose name contains one of them.
//!
//! Prints the median and the fastest run in microseconds.

use heartwood::math::Frame;
use heartwood::math::vec::vec3;
use heartwood::sweep::{Draw, Path, Profile, Turn, extrude, extrude_drafted, pipe, revolve};
use std::f64::consts::TAU;
use std::hint::black_box;
use std::time::{Duration, Instant};

fn time<T>(names: &[String], name: &str, mut run: impl FnMut() -> T) {
    if !names.is_empty() && !names.iter().any(|n| name.contains(n.as_str())) {
        return;
    }
    // Short runs are timed in groups, since the clock is coarse.
    let start = Instant::now();
    black_box(run());
    let one = start.elapsed().max(Duration::from_nanos(200));
    let group = (Duration::from_micros(50).as_nanos() / one.as_nanos()).max(1) as u32;
    let mut times = Vec::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(400) || times.len() < 5 {
        let from = Instant::now();
        for _ in 0..group {
            black_box(run());
        }
        times.push(from.elapsed().as_secs_f64() * 1e6 / group as f64);
    }
    times.sort_by(f64::total_cmp);
    println!("{name:34} {:10.2} {:10.2}", times[times.len() / 2], times[0]);
}

fn el() -> Draw {
    let mut d = Profile::on(Frame::WORLD);
    d.polygon(&[(0.0, 0.0), (60.0, 0.0), (60.0, 5.0), (5.0, 5.0), (5.0, 40.0), (0.0, 40.0)]);
    d
}

fn plate(n: usize) -> Draw {
    let mut d = Profile::on(Frame::WORLD);
    let s = 10.0 * n as f64;
    d.rectangle((0.0, 0.0), (s, s));
    for i in 0..n * n {
        d.circle((10.0 * (i % n) as f64 + 5.0, 10.0 * (i / n) as f64 + 5.0), 3.0);
    }
    d
}

/// Half the section of a stepped shaft with a round groove.
fn shaft() -> Draw {
    let mut d = Profile::on(Frame::WORLD);
    d.move_to((0.0, 0.0)).line_to((10.0, 0.0)).line_to((10.0, 20.0)).line_to((14.0, 22.0));
    d.line_to((14.0, 30.0)).arc_to((14.0, 32.0), (14.0, 34.0), Turn::Right);
    d.line_to((14.0, 50.0)).line_to((0.0, 50.0)).close();
    d
}

fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    println!("{:34} {:>10} {:>10}", "microseconds", "median", "fastest");
    let z = |h: f64| vec3(0.0, 0.0, h);

    let d = el();
    let p = d.build().unwrap();
    time(&names, "L bracket: draw and check", || el().build().unwrap());
    time(&names, "L bracket: extrude", || extrude(&p, z(100.0)).unwrap());
    time(&names, "L bracket: draw, check, extrude", || {
        extrude(&el().build().unwrap(), z(100.0)).unwrap()
    });
    time(&names, "L bracket: extrude with draft", || extrude_drafted(&p, 30.0, 0.02).unwrap());

    for n in [8, 32, 100] {
        let d = plate(n);
        let p = d.build().unwrap();
        time(&names, &format!("plate {n} x {n}: draw and check"), || plate(n).build().unwrap());
        time(&names, &format!("plate {n} x {n}: extrude"), || extrude(&p, z(5.0)).unwrap());
    }

    let p = shaft().build().unwrap();
    let (o, y) = (vec3(0.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0));
    time(&names, "shaft: draw and check", || shaft().build().unwrap());
    time(&names, "shaft: whole turn", || revolve(&p, o, y, TAU).unwrap());
    time(&names, "shaft: part of a turn", || revolve(&p, o, y, 2.0).unwrap());

    let c = [z(0.0), vec3(50.0, 0.0, 0.0), vec3(50.0, 40.0, 0.0), vec3(50.0, 40.0, 60.0)];
    let path = Path::rounded(&c, 10.0);
    let f = path.start_frame();
    let hose = Profile::on(f).circle((0.0, 0.0), 4.0).circle((0.0, 0.0), 3.0).build().unwrap();
    let bar = Profile::on(f).rectangle((-3.0, -2.0), (3.0, 2.0)).build().unwrap();
    time(&names, "hose with two bends", || pipe(&hose, &path).unwrap());
    time(&names, "square bar with two bends", || pipe(&bar, &path).unwrap());
}
