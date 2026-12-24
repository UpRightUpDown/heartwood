//! Small inputs of our own for the faults that `bench/real` finds in the files of others.
//!
//! `heartwood-bench reduced` runs all of them and says which still fail, and
//! `heartwood-bench reduced TEXT` those with this text in their name. Each has the few
//! numbers that matter from a real part, built again with the functions of the kernel.

use heartwood::boolean::{intersect, subtract, union};
use heartwood::math::Frame;
use heartwood::math::vec::vec3;
use heartwood::{Body, audit, mass, primitives, topo};

type Outcome = Result<(), String>;

fn judge(what: &str, b: &Body, volume: f64) -> Outcome {
    topo::check(b, 1e-6).map_err(|e| format!("{what}: check: {e}"))?;
    audit::audit_body(b).map_err(|e| format!("{what}: audit: {e}"))?;
    let v = mass::volume(b);
    let room = 1e-9 * volume.abs() + 1e-6 * mass::mass(b).area;
    if (v - volume).abs() > room {
        return Err(format!("{what}: the volume is {v} and should be {volume}"));
    }
    Ok(())
}

/// Cuts a body with a tool, looks at both parts, and joins them again.
fn cut_and_join(b: &Body, tool: &Body) -> Outcome {
    let whole = mass::volume(b);
    let one = intersect(b, tool).map_err(|e| format!("intersect: {e}"))?;
    let two = subtract(b, tool).map_err(|e| format!("subtract: {e}"))?;
    let part = mass::volume(&one);
    judge("the part inside", &one, part)?;
    judge("the part outside", &two, whole - part)?;
    let back = union(&one, &two).map_err(|e| format!("union: {e}"))?;
    judge("the union", &back, whole)
}

/// Everything on one side of the plane y = 0.
fn half() -> Body {
    primitives::block_between(vec3(-100.0, -100.0, -100.0), vec3(100.0, 0.0, 100.0))
}

const CASES: &[(&str, fn() -> Outcome)] = &[
    ("a cone that is nearly a cylinder, cut along its axis", || {
        cut_and_join(&primitives::cone(&Frame::WORLD, 4.0, 3.999, 12.0), &half())
    }),
    ("a cone, cut along its axis", || {
        cut_and_join(&primitives::cone(&Frame::WORLD, 4.0, 3.0, 12.0), &half())
    }),
    ("a cylinder, cut along its axis", || {
        cut_and_join(&primitives::cylinder(&Frame::WORLD, 4.0, 12.0), &half())
    }),
    ("a ring with a thin tube, cut along its axis", || {
        cut_and_join(&primitives::torus(&Frame::WORLD, 6.47229, 0.02771), &half())
    }),
];

/// Whether all cases passed.
pub fn run(only: Option<&str>) -> bool {
    let mut fine = true;
    for (name, case) in CASES.iter().filter(|c| only.is_none_or(|o| c.0.contains(o))) {
        let got = std::panic::catch_unwind(case).unwrap_or_else(|_| Err("it panics".into()));
        match got {
            Ok(()) => println!("right  {name}"),
            Err(e) => {
                fine = false;
                println!("WRONG  {name}\n       {e}");
            }
        }
    }
    fine
}
