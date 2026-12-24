//! Reads a small sketch, lists its regions, and extrudes the ones around some
//! points.
//!
//! ```sh
//! cargo run --release -p heartwood --example sketch
//! cargo run --release -p heartwood --example sketch -- my.sketch 5 9 9 55 20
//! ```
//!
//! The arguments are the file, the height, and one or more points as pairs of
//! numbers. `plate.sketch` beside this file explains the format.

use heartwood::mass::volume;
use heartwood::math::{Frame, Vec2, Vec3, vec::vec2};
use heartwood::sketch::{Options, Place, Sketch, offset};
use heartwood::sweep::extrude;
use heartwood::topo::check;
use std::error::Error;

fn read(text: &str) -> Result<Sketch, Box<dyn Error>> {
    let mut sketch = Sketch::on(Frame::WORLD);
    for (i, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("");
        let mut words = line.split_whitespace();
        let Some(kind) = words.next() else { continue };
        let numbers = words.map(str::parse).collect::<Result<Vec<f64>, _>>();
        let numbers = numbers.map_err(|e| format!("line {}: {e}", i + 1))?;
        let points: Vec<Vec2> = numbers.chunks_exact(2).map(|p| vec2(p[0], p[1])).collect();
        match (kind, numbers.len()) {
            ("line", 4) => sketch.line(points[0], points[1]),
            ("arc", 6) => sketch.arc_through(points[0], points[1], points[2]),
            ("circle", 3) => sketch.circle(points[0], numbers[2]),
            ("spline", 4..) if numbers.len() % 2 == 0 => sketch.spline(&points),
            _ => return Err(format!("line {}: \"{}\" is no curve", i + 1, line.trim()).into()),
        };
    }
    Ok(sketch)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let text = match args.next() {
        Some(path) => std::fs::read_to_string(path)?,
        None => include_str!("plate.sketch").to_owned(),
    };
    let mut numbers = args.map(|x| x.parse()).collect::<Result<Vec<f64>, _>>()?;
    if numbers.is_empty() {
        // Both halves of the plate, without the slot and the holes.
        numbers = vec![4.0, 5.0, 25.0, 55.0, 25.0];
    }
    let height = numbers.remove(0);

    let sketch = read(&text)?;
    // Ends that miss by up to a hundredth of a millimetre are meant to meet.
    let regions = sketch.regions_with(&Options { report: 0.1, close: 0.01 })?;
    for g in regions.gaps() {
        let what = if g.closed { "closed" } else { "left open" };
        println!("gap of {:.4} between curves {} and {}, {what}", g.size, g.curve, g.other);
    }
    for i in 0..regions.len() {
        println!("region {i} has the area {:.3}", regions.area(i));
    }
    println!("{} pieces bound nothing", regions.loose().count());

    let mut chosen = Vec::new();
    for p in numbers.chunks_exact(2) {
        match regions.at((p[0], p[1])) {
            Place::Region(i) => chosen.push(i),
            _ => return Err(format!("no region is around ({}, {})", p[0], p[1]).into()),
        }
    }
    let profile = regions.join(&chosen)?;
    let body = extrude(&profile, Vec3::Z * height)?;
    check(&body, heartwood::TOL)?;
    println!("regions {chosen:?} make a body with {} faces", body.face_count());
    println!("its volume is {:.3}", volume(&body));
    if let Some(p) = offset(&profile, -1.0)? {
        println!("moved in by 1 the profile has the area {:.3}", p.area());
    }
    Ok(())
}
