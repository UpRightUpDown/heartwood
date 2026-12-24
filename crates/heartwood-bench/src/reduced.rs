//! Small inputs of our own for the faults that `bench/real` finds in the files of others.
//!
//! `heartwood-bench reduced` runs all of them and says which still fail, and
//! `heartwood-bench reduced TEXT` those with this text in their name. Each has the few
//! numbers that matter from a real part, built again with the functions of the kernel.

use heartwood::boolean::{intersect, subtract, union};
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::sweep::{Profile, revolve};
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

/// A disc of radius 6.5 and height 8 whose upper rim is rounded with radius `r`: the head
/// of a screw M8 without its socket. The plane x = 0 goes through its axis.
fn head(r: f64) -> Body {
    // The x axis of the profile is the radius, and its y axis is the axis of the screw.
    let f = Frame::from_zx(Vec3::ZERO, vec3(0.0, -1.0, 0.0), Vec3::X);
    let s = r * std::f64::consts::FRAC_1_SQRT_2;
    let mut p = Profile::on(f);
    p.move_to((0.0, 0.0)).line_to((6.5, 0.0)).line_to((6.5, 8.0 - r));
    p.arc_through((6.5 - r + s, 8.0 - r + s), (6.5 - r, 8.0)).line_to((0.0, 8.0)).close();
    let p = p.build().expect("a profile");
    revolve(&p, Vec3::ZERO, Vec3::Z, std::f64::consts::TAU).expect("a turned profile")
}

/// Takes a copy of the body, moved a little, away from it.
fn shifted(b: &Body, by: Vec3) -> Outcome {
    cut_and_join(b, &b.transformed(&Transform::translate(by)))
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
    ("a disc with a rim rounded by 0.02771 mm, cut along its axis", || {
        cut_and_join(&head(0.02771), &half())
    }),
    ("a disc with a rim rounded by 0.5 mm, cut along its axis", || {
        cut_and_join(&head(0.5), &half())
    }),
    ("a disc with a rim rounded by 0.02771 mm, and a copy beside it", || {
        shifted(&head(0.02771), vec3(1.575, 0.864, 2.184))
    }),
    ("a disc with a rim rounded by 0.5 mm, and a copy beside it", || {
        shifted(&head(0.5), vec3(1.575, 0.864, 2.184))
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
