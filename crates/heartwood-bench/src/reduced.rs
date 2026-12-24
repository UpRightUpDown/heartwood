//! Small inputs of our own for the faults that `bench/real` finds in the files of others.
//!
//! `heartwood-bench reduced` runs all of them and says which still fail, and
//! `heartwood-bench reduced TEXT` those with this text in their name. Each has the few
//! numbers that matter from a real part, built again with the functions of the kernel.

use heartwood::boolean::{intersect, subtract, union};
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::mesh::{MeshOptions, mesh};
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

/// A flange with a flat side that just touches the pin on it: the foot of an LED. The flat
/// side and the circle of the pin meet in one point, so the ring around the pin has no width
/// there.
fn flange_that_touches_its_pin() -> Outcome {
    let w = Frame::WORLD;
    let flat = primitives::block_between(vec3(-5.0, -5.0, -5.0), vec3(-1.5, 5.0, 5.0));
    let foot = subtract(&primitives::cylinder(&w, 1.9, 1.0), &flat);
    let foot = foot.map_err(|e| format!("subtract: {e}"))?;
    let pin = primitives::cylinder(&Frame::from_z(vec3(0.0, 0.0, 1.0), Vec3::Z), 1.5, 2.8);
    let whole = mass::volume(&foot) + mass::volume(&pin);
    let both = union(&foot, &pin).map_err(|e| format!("union: {e}"))?;
    judge("the union", &both, whole)?;
    let m = mesh(&both, &MeshOptions { chord: 1e-3, angle: 0.3 });
    if !m.is_closed() {
        return Err(format!("the mesh is open, with the volume {} of {whole}", m.volume()));
    }
    Ok(())
}

/// Two blocks that touch along one edge. They stay two lumps, and both are right side out.
fn blocks_that_touch_along_an_edge() -> Outcome {
    let one = primitives::block_between(Vec3::ZERO, vec3(1.0, 1.0, 1.0));
    let two = primitives::block_between(vec3(1.0, 1.0, 0.0), vec3(2.0, 2.0, 1.0));
    judge("the union", &union(&one, &two).map_err(|e| format!("union: {e}"))?, 2.0)
}

/// A bar with `n` square holes and a channel below them, and its copy moved along the bar
/// by a fifth of its length: the housing of a pin socket.
fn socket(n: usize) -> Outcome {
    let length = 2.54 * n as f64;
    let mut bar = primitives::block_between(vec3(-1.27, 0.0, 0.0), vec3(1.27, length, 8.0));
    let channel = primitives::block_between(vec3(-0.85, -1.0, -1.0), vec3(0.85, length + 1.0, 0.5));
    let mut cut = |tool: &Body| -> Outcome {
        bar = subtract(&bar, tool).map_err(|e| format!("subtract: {e}"))?;
        Ok(())
    };
    cut(&channel)?;
    for i in 0..n {
        let y = 2.54 * i as f64 + 1.27;
        cut(&primitives::block_between(vec3(-0.3, y - 0.3, -1.0), vec3(0.3, y + 0.3, 9.0)))?;
    }
    let moved = bar.transformed(&Transform::translate(vec3(0.0, 0.2 * length, 0.0)));
    let whole = mass::volume(&bar);
    let both = intersect(&bar, &moved).map_err(|e| format!("intersect: {e}"))?;
    let rest = subtract(&bar, &moved).map_err(|e| format!("subtract: {e}"))?;
    let part = mass::volume(&both);
    judge("the common part", &both, part)?;
    judge("the rest", &rest, whole - part)
}

type Case = (String, Box<dyn Fn() -> Outcome + std::panic::UnwindSafe>);

fn cases() -> Vec<Case> {
    let mut all: Vec<Case> = Vec::new();
    let mut add = |name: String, b: Body, tool: Body| {
        all.push((name, Box::new(move || cut_and_join(&b, &tool))));
    };
    // The shapes that make up the parts whose own copy could not be cut from them.
    let w = Frame::WORLD;
    let shapes = [
        ("block", primitives::block_between(Vec3::ZERO, vec3(13.0, 9.0, 8.0))),
        ("cylinder", primitives::cylinder(&w, 4.0, 12.0)),
        ("cone", primitives::cone(&w, 4.0, 3.0, 12.0)),
        ("cone that is nearly a cylinder", primitives::cone(&w, 4.0, 3.999, 12.0)),
        ("ball", primitives::sphere(&w, 6.0)),
        ("ring", primitives::torus(&w, 5.5, 0.5)),
        ("ring with a thin tube", primitives::torus(&w, 6.47229, 0.02771)),
        ("disc with a rim rounded by 0.5 mm", head(0.5)),
        ("disc with a rim rounded by 0.02771 mm", head(0.02771)),
    ];
    for (name, b) in shapes {
        add(format!("a {name}, cut along its axis"), b.clone(), half());
        let ways = [
            ("across its axis", vec3(1.3, 0.0, 0.0)),
            ("along its axis", vec3(0.0, 0.0, 0.8)),
            ("askew", vec3(0.775, 0.425, 1.075)),
        ];
        for (way, by) in ways {
            let copy = b.transformed(&Transform::translate(by));
            add(format!("a {name}, and its copy moved {way}"), b.clone(), copy);
        }
    }
    let mut one = |name: &str, case: fn() -> Outcome| all.push((name.into(), Box::new(case)));
    one("a flange whose flat side touches its pin", flange_that_touches_its_pin);
    one("two blocks that touch along an edge", blocks_that_touch_along_an_edge);
    one("a pin socket with 7 holes, moved along itself", || socket(7));
    one("a pin socket with 11 holes, moved along itself", || socket(11));
    all
}

/// Whether all cases passed.
pub fn run(only: Option<&str>) -> bool {
    let mut fine = true;
    for (name, case) in cases().into_iter().filter(|c| only.is_none_or(|o| c.0.contains(o))) {
        let clock = std::time::Instant::now();
        let got = std::panic::catch_unwind(case).unwrap_or_else(|_| Err("it panics".into()));
        let ms = clock.elapsed().as_secs_f64() * 1e3;
        match got {
            Ok(()) => println!("right  {name} ({ms:.1} ms)"),
            Err(e) => {
                fine = false;
                println!("WRONG  {name} ({ms:.1} ms)\n       {e}");
            }
        }
    }
    fine
}
