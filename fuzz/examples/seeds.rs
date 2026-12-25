//! Writes the inputs to start from into `corpus/<target>`.
//!
//! The STEP files and the files in Heartwood's own format come from our own writers,
//! so nothing here belongs to anybody else.

use heartwood::boolean::{subtract, union};
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::sweep::{Path, Profile, extrude, pipe, revolve};
use heartwood::{Body, convert, primitives::*, save};
use heartwood_step::{Assembly, Schema, Unit, WriteOptions, write, write_assembly};
use std::fs;

fn bodies() -> Vec<(&'static str, Body)> {
    let f = Frame::WORLD;
    let at = |x: f64, y: f64, z: f64| f.at(vec3(x, y, z));
    let block_ = block(&f, vec3(4.0, 3.0, 2.0));
    let drill = cylinder(&at(2.0, 1.5, -1.0), 0.5, 4.0);
    let side = cylinder(&Frame::from_zx(vec3(-3.0, 0.0, 0.0), Vec3::X, Vec3::Y), 0.7, 6.0);
    let mut l = Profile::on(f);
    l.polygon(&[
        vec2(1.0, 0.0),
        vec2(3.0, 0.0),
        vec2(3.0, 1.0),
        vec2(2.0, 1.0),
        vec2(2.0, 2.0),
        vec2(1.0, 2.0),
    ]);
    let l = l.build().unwrap();
    let mut slot = Profile::on(f);
    slot.slot(vec2(0.0, 0.0), vec2(2.0, 0.0), 0.5);
    let slot = slot.build().unwrap();
    let mut oval = Profile::on(f);
    oval.ellipse(vec2(0.0, 0.0), (2.0, 1.0), 0.3);
    let oval = oval.build().unwrap();
    let path = Path::rounded(&[Vec3::ZERO, vec3(0.0, 0.0, 5.0), vec3(5.0, 0.0, 5.0)], 4.0);
    let mut all = vec![
        ("block", block_.clone()),
        ("cylinder", cylinder(&f, 1.0, 2.0)),
        ("cone", cone(&f, 2.0, 0.0, 3.0)),
        ("frustum", cone(&f, 2.0, 1.0, 3.0)),
        ("sphere", sphere(&f, 2.0)),
        ("torus", torus(&f, 3.0, 1.0)),
        ("drilled", subtract(&block_, &drill).unwrap()),
        ("rods", union(&cylinder(&at(0.0, 0.0, -2.0), 1.0, 4.0), &side).unwrap()),
        ("dent", subtract(&block_, &sphere(&at(1.0, 1.0, 2.0), 0.7)).unwrap()),
        ("hollow", subtract(&block_, &sphere(&at(2.0, 1.5, 1.0), 0.6)).unwrap()),
        ("turned", revolve(&l, Vec3::ZERO, Vec3::Y, 2.0).unwrap()),
        ("ring", revolve(&l, Vec3::ZERO, Vec3::Y, std::f64::consts::TAU).unwrap()),
        ("slot", extrude(&slot, Vec3::Z).unwrap()),
        ("pipe", pipe(&slot, &path).unwrap()),
    ];
    if let Ok(b) = extrude(&oval, vec3(0.5, 0.0, 2.0)) {
        all.push(("oval", b));
    }
    for i in [0, 1, 6] {
        if let Ok(b) = convert::to_nurbs(&all[i].1) {
            all.push((["free-block", "free-cylinder", "", "", "", "", "free-drilled"][i], b));
        }
    }
    all
}

fn main() {
    let put = |target: &str, name: &str, bytes: &[u8]| {
        let folder = format!("{}/corpus/{target}", env!("CARGO_MANIFEST_DIR"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(format!("{folder}/{name}"), bytes).unwrap();
    };
    let all = bodies();
    let time = Some("2026-01-01T00:00:00".to_string());
    for (i, (name, b)) in all.iter().enumerate() {
        let options = WriteOptions {
            time: time.clone(),
            schema: if i % 2 == 0 { Schema::Ap214 } else { Schema::Ap242 },
            unit: if i % 3 == 0 { Unit::Inch } else { Unit::Millimetre },
            tolerance: 1e-4,
            ..Default::default()
        };
        let mut out = Vec::new();
        write(&[b], &options, &mut out).unwrap();
        if out.len() < 30_000 {
            put("step", name, &out);
        }
        put("native", name, &save::Writer::new().add(b, name));
    }
    let mut out = Vec::new();
    let two = Assembly::of("two", [("a", &all[0].1), ("b", &all[4].1)]);
    write_assembly(&two, &WriteOptions { time, ..Default::default() }, &mut out).unwrap();
    put("step", "assembly", &out);
    // Our writer never writes swept surfaces, but the reader takes them. The files for the
    // tests of the reader have them, and what other systems write besides.
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/heartwood-step/tests/data");
    for e in fs::read_dir(data).unwrap() {
        let path = e.unwrap().path();
        let bytes = fs::read(&path).unwrap();
        if path.extension().is_some_and(|x| x == "step") && bytes.len() < 24_000 {
            put("step", path.file_stem().unwrap().to_str().unwrap(), &bytes);
        }
    }
    let round =
        fs::read_to_string(format!("{}/corpus/step/cylinder", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let id = |name: &str| {
        round
            .split('#')
            .find(|l| l.contains(&format!("={name}(")))
            .unwrap()
            .split('=')
            .next()
            .unwrap()
    };
    let (circle, up) = (id("CIRCLE"), id("VECTOR"));
    let wall = round.lines().find(|l| l.contains("CYLINDRICAL_SURFACE")).unwrap();
    let swept =
        format!("#{}=SURFACE_OF_LINEAR_EXTRUSION('',#{circle},#{up});", id("CYLINDRICAL_SURFACE"));
    put("step", "swept", round.replace(wall, &swept).as_bytes());
    // Two versions that share memory, and then a moved copy.
    let mut w = save::Writer::new();
    let mut file = w.add(&all[0].1, "before");
    file.extend(w.add(&all[6].1, "after"));
    file.extend(w.add(&all[6].1.transformed(&Transform::translate(Vec3::X)), "moved"));
    put("native", "versions", &file);
    for (name, bytes) in heartwood_fuzz::script::seeds() {
        put("script", &name, &bytes);
    }
    for (name, bytes) in heartwood_fuzz::capi::seeds() {
        put("capi", &name, &bytes);
    }
}
