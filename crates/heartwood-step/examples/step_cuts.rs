//! Cuts the part in a file with tools from the standard input, one in each line,
//! and prints the volume of the part, and for each tool the area of what the two
//! have in common and the volume of the result. `tools/loose_parts.py` compares
//! them with those of OpenCASCADE.
//!
//! `step_cuts FILE`, with lines of `KIND OP X Y Z DX DY DZ A B C`.

use heartwood::Body;
use heartwood::boolean::{Op, boolean};
use heartwood::mass::mass;
use heartwood::math::{Frame, vec::vec3};
use heartwood::primitives::*;
use heartwood::topo::check;
use std::io::Read;

fn main() {
    let path = std::env::args().nth(1).expect("a file");
    let import =
        heartwood_step::read(&std::fs::read(&path).expect("the file")).expect("a STEP file");
    import.warnings.iter().for_each(|w| eprintln!("{path}: {w}"));
    let part = &import.bodies[0];
    if std::env::var("SHOW").is_ok() {
        eprintln!("{path}: {} faces, gap {:.1e}", part.face_count(), part.gap());
    }
    println!("{:?}", mass(part).volume);
    let mut lines = String::new();
    std::io::stdin().read_to_string(&mut lines).expect("tools");
    for l in lines.lines() {
        let w: Vec<&str> = l.split(' ').collect();
        let v: Vec<f64> = w[2..].iter().map(|x| x.parse().expect("a number")).collect();
        let f = Frame::from_z(vec3(v[0], v[1], v[2]), vec3(v[3], v[4], v[5]));
        let tool: Body = match w[0] {
            "rod" => cylinder(&f, v[6], v[7]),
            "box" => block(&f, vec3(v[6], v[7], v[8])),
            "ball" => sphere(&f, v[6]),
            _ => cone(&f, v[6], v[7], v[8]),
        };
        let op = match w[1] {
            "cut" => Op::Subtract,
            "fuse" => Op::Union,
            _ => Op::Intersect,
        };
        let common = boolean(part, &tool, Op::Intersect).map_or(0.0, |b| mass(&b).area);
        match boolean(part, &tool, op) {
            Err(e) => println!("{common} refused {e}"),
            Ok(b) => match check(&b, 1e-6) {
                Err(e) => println!("{common} refused by the check: {e}"),
                Ok(()) => println!("{common} {:?}", mass(&b).volume),
            },
        }
    }
}
