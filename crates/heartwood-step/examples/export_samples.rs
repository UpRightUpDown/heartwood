//! Writes the test bodies to a directory, for `tools/occ_check.py` to read
//! with OpenCASCADE, and with them the files of `tests/data` after a trip
//! through Heartwood. Each file name carries the expected volume.

#[path = "../tests/common/mod.rs"]
mod common;

use heartwood::Body;
use heartwood::mass::mass;
use heartwood::math::{Transform, Vec3};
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
        let bodies: Vec<&Body> = import.bodies.iter().map(|b| &**b).collect();
        let file = std::fs::File::create(format!("{dir}/imported {} = {}.step", w[0], w[3]))?;
        for m in heartwood_step::write(&bodies, &opts, file)? {
            println!("{}: {m}", w[0]);
        }
    }
    // Solids with free-form faces: splines instead of analytic surfaces, slabs
    // and quilts of patches, and what OpenCASCADE made itself.
    let mut free = common::free::nurbs_parts();
    free.push(("slab", common::free::slab(1, Vec3::ZERO)));
    free.push(("quilt", common::free::quilt(3)));
    let mut free: Vec<(String, Body)> = free.into_iter().map(|(n, b)| (n.into(), b)).collect();
    let list = std::fs::read_to_string(format!("{data}/expected_free.txt"))?;
    for line in list.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        let text = std::fs::read(format!("{data}/{}.step", w[0]))?;
        let mut import = heartwood_step::read(&text).expect("a readable file");
        let b = import.bodies.swap_remove(w[1].parse().expect("a number"));
        free.push((format!("{} {}", w[0], w[2]), b.body().clone()));
    }
    for (name, body) in free {
        // The same solid with analytic faces has a volume that is known better.
        let known = common::free::parts().into_iter().find(|p| p.0 == name);
        let v = mass(known.as_ref().map_or(&body, |p| &p.1)).volume;
        for pose in 0..2 {
            let t = if pose == 0 {
                Transform::IDENTITY
            } else {
                rng.pose()
            };
            let v = v * t.scale.powi(3);
            let path = format!("{dir}/free {name}, pose {pose} = {v:.12e}.step");
            let b = body.transformed(&t);
            for m in heartwood_step::write(&[&b], &opts, std::fs::File::create(path)?)? {
                println!("{name}: {m}");
            }
        }
    }
    Ok(())
}
