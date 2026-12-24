//! Booleans that went wrong at some point, here or in other kernels.

use heartwood::audit::{audit_body, audit_boolean};
use heartwood::boolean::{Op, boolean};
use heartwood::mass::volume;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::*;
use heartwood::topo::{Body, check};

/// Volumes of the union, the common part and the difference. Each result has
/// to be a sound body that holds the right points, and the volumes have to add
/// up.
#[track_caller]
fn all(a: &Body, b: &Body) -> [f64; 3] {
    let v = [Op::Union, Op::Intersect, Op::Subtract].map(|op| {
        let c = boolean(a, b, op).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        check(&c, 1e-6).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        audit_body(&c).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        audit_boolean(a, b, &c, |a, b| op.keeps(a, b), 200, 5)
            .unwrap_or_else(|e| panic!("{op:?}: {e}"));
        volume(&c)
    });
    let (x, y) = (volume(a), volume(b));
    assert!((x + y - v[0] - v[1]).abs() < 1e-7 * (x + y), "{x} and {y} give {v:?}");
    assert!((x - v[1] - v[2]).abs() < 1e-7 * x, "{x} and {y} give {v:?}");
    v
}

/// The thinner rod touches the other from the inside, so their walls meet in a
/// curve like an eight.
#[test]
fn rods_that_touch_from_the_inside() {
    let rod = |o: Vec3, z: Vec3, r: f64| cylinder(&Frame::from_z(o, z), r, 10.0);
    let a = rod(vec3(-5.0, 0.0, 0.0), Vec3::X, 1.0);
    for y in [0.25 - 1e-9, 0.25, 0.25 + 1e-9] {
        let [_, common, _] = all(&a, &rod(vec3(0.0, y, -5.0), Vec3::Z, 0.75));
        assert!((common - 3.10443888617926).abs() < 1e-8, "{y}: {common}");
    }
}
