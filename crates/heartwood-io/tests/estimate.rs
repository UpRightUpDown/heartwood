//! The guess at the size of a mesh, for bodies with free-form faces.

use heartwood::convert::to_nurbs;
use heartwood::mesh::MeshOptions;
use heartwood_io::{MeshError, check, mesh, points};

#[path = "../../heartwood/tests/parts/mod.rs"]
mod parts;

#[test]
fn the_estimate_holds_for_free_form_faces() {
    let mut all: Vec<_> = parts::parts().iter().map(|(n, b)| (*n, to_nurbs(b).unwrap())).collect();
    all.extend((0..3).map(|seed| ("slab", parts::slab(seed))));
    for (name, b) in &all {
        for (chord, angle) in [(0.1, 0.5), (0.01, 0.5), (0.001, 0.5), (0.1, 0.05)] {
            let opt = MeshOptions { chord, angle };
            let (guess, real) = (points(b, &opt), mesh(b, &opt).unwrap().positions.len() as f64);
            let k = guess / real;
            assert!((0.8..3.5).contains(&k), "{name}: {guess} for {real} at {chord}, {angle}");
        }
    }
}

#[test]
fn hopeless_tolerances_are_refused_for_free_form_faces() {
    let b = parts::slab(1);
    for (chord, angle) in [(1e-7, 0.5), (0.1, 2e-4)] {
        let got = check(&b, &MeshOptions { chord, angle });
        assert!(matches!(got, Err(MeshError::TooLarge(_))), "{got:?}");
    }
}
