//! Small files that ask for much time or memory.

mod common;

use common::*;
use heartwood::Body;
use heartwood::math::Vec3;
use heartwood::math::vec::vec3;
use heartwood::primitives::block_between;
use heartwood_step::{Import, read, write};
use std::time::{Duration, Instant};

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &Default::default(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn more(t: &str, lines: &str) -> String {
    t.replace("ENDSEC;\nEND-ISO", &format!("{lines}ENDSEC;\nEND-ISO"))
}

/// Reads a file, which must not take long.
fn quick(t: &str) -> Import {
    let clock = Instant::now();
    let import = read(t.as_bytes()).unwrap();
    let took = clock.elapsed();
    assert!(took < Duration::from_secs(3), "{took:?}");
    import
}

#[test]
fn many_warnings_take_no_longer_than_the_file() {
    // A representation with a reference to nothing in every place.
    let t = text(&block_between(Vec3::ZERO, vec3(1.0, 1.0, 1.0)));
    let mut lines = String::new();
    for i in 0..30_000 {
        lines += &format!("#{}=MAPPED_ITEM('',$,#6);\n", 10_000 + i);
    }
    let all: Vec<String> = (0..30_000).map(|i| format!("#{}", 10_000 + i)).collect();
    let context = t.split("ADVANCED_BREP_SHAPE_REPRESENTATION").nth(1).unwrap();
    let context = context.split(");").next().unwrap().rsplit(',').next().unwrap();
    lines += &format!("#90000=SHAPE_REPRESENTATION('',({}),{context});\n", all.join(","));
    let import = quick(&more(&t, &lines));
    assert_eq!(import.bodies.len(), 1);
    assert_eq!(import.warnings.len(), 1001);
    // Each names its own line.
    let first = import.warnings[0].line;
    assert!(first > 100);
    for (i, w) in import.warnings[..1000].iter().enumerate() {
        assert_eq!(w.line, first + i, "{w}");
    }
    assert_eq!(import.warnings[1000].message, "29000 more warnings were left out");
}
