//! Writes the test bodies to a directory, for `tools/occ_check.py` to read
//! with OpenCASCADE, and with them the files of `tests/data` after a trip
//! through Heartwood. Each file name carries the expected volume.

#[path = "../tests/common/mod.rs"]
mod common;

use heartwood::math::Transform;
use heartwood_step::{Schema, WriteOptions};

fn main() -> std::io::Result<()> {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: export_samples <directory> [ap242]");
    let schema = match std::env::args().nth(2).as_deref() {
        Some("ap242") => Schema::Ap242,
        _ => Schema::Ap214,
    };
    let opts = WriteOptions {
        schema,
        ..Default::default()
    };
    let mut rng = common::Rng(11);
    for (name, body, volume) in common::all() {
        for pose in 0..4 {
            let t = if pose == 0 {
                Transform::IDENTITY
            } else {
                rng.pose()
            };
            let b = body.transformed(&t);
            let v = volume.map_or("unknown".into(), |v| {
                format!("{:.12e}", v * t.scale.powi(3))
            });
            let file = std::fs::File::create(format!("{dir}/{name}, pose {pose} = {v}.step"))?;
            for m in heartwood_step::write(&[&b], &opts, file)? {
                println!("{name}: {m}");
            }
        }
    }
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
    for line in std::fs::read_to_string(format!("{data}/expected.txt"))?.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        let text = std::fs::read(format!("{data}/{}.step", w[0]))?;
        let import = heartwood_step::read(&text).expect("a readable file");
        let bodies: Vec<_> = import.bodies.iter().collect();
        let file = std::fs::File::create(format!("{dir}/imported {} = {}.step", w[0], w[3]))?;
        for m in heartwood_step::write(&bodies, &opts, file)? {
            println!("{}: {m}", w[0]);
        }
    }
    Ok(())
}
