//! Writes the test bodies to a directory, for `tools/occ_check.py` to read
//! with OpenCASCADE. Each file name carries the expected volume.

#[path = "../tests/common/mod.rs"]
mod common;

use heartwood::math::Transform;

fn main() -> std::io::Result<()> {
    let dir = std::env::args().nth(1).expect("usage: export_samples <directory>");
    let mut rng = common::Rng(11);
    for (name, body, volume) in common::all() {
        for pose in 0..4 {
            let t = if pose == 0 { Transform::IDENTITY } else { rng.pose() };
            let b = body.transformed(&t);
            let v = volume.map_or("unknown".into(), |v| format!("{:.12e}", v * t.scale.powi(3)));
            let file = std::fs::File::create(format!("{dir}/{name}, pose {pose} = {v}.step"))?;
            for m in heartwood_step::write(&[&b], &Default::default(), file)? {
                println!("{name}: {m}");
            }
        }
    }
    Ok(())
}
