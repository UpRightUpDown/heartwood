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

/// The same foot with a step in its flat side and a pin of which a quarter is missing, so
/// that both have a corner where they touch.
fn flange_that_touches_a_corner_of_its_pin() -> Outcome {
    let w = Frame::WORLD;
    let block = primitives::block_between;
    let text = |e: heartwood::boolean::BooleanError| e.to_string();
    let flat = block(vec3(-5.0, -5.0, -5.0), vec3(-1.5, 0.0, 5.0));
    let step = block(vec3(-5.0, -5.0, -5.0), vec3(-1.6, 5.0, 5.0));
    let foot = subtract(&primitives::cylinder(&w, 1.9, 1.0), &flat).map_err(text)?;
    let foot = subtract(&foot, &step).map_err(text)?;
    let pin = primitives::cylinder(&Frame::from_z(vec3(0.0, 0.0, 1.0), Vec3::Z), 1.5, 2.8);
    let pin = subtract(&pin, &block(vec3(-5.0, -5.0, 0.0), vec3(0.0, 0.0, 5.0))).map_err(text)?;
    let whole = mass::volume(&foot) + mass::volume(&pin);
    let both = union(&foot, &pin).map_err(text)?;
    judge("the union", &both, whole)?;
    let m = mesh(&both, &MeshOptions { chord: 1e-3, angle: 0.3 });
    if m.is_closed() { Ok(()) } else { Err("the mesh is open".into()) }
}

/// The file of a rod whose end is half a ring that closes in the middle: both radii of the
/// ring are `r`, so its surface touches itself in one point of the axis. The kernel does not
/// make such a ring itself, but files have it. It starts as a rod with a round end, and then
/// the ball in the file becomes a ring.
fn rod_with_a_dimple(r: f64) -> Outcome {
    let f = Frame::from_zx(Vec3::ZERO, vec3(0.0, -1.0, 0.0), Vec3::X);
    let (h, s) = (10.0, 2.0 * r * std::f64::consts::FRAC_1_SQRT_2);
    let mut p = Profile::on(f);
    p.move_to((0.0, 0.0)).line_to((2.0 * r, 0.0)).line_to((2.0 * r, h));
    p.arc_through((s, h + s), (0.0, h + 2.0 * r)).close();
    let p = p.build().map_err(|e| format!("profile: {e}"))?;
    let b = revolve(&p, Vec3::ZERO, Vec3::Z, std::f64::consts::TAU);
    let text = file_of(&b.map_err(|e| format!("revolve: {e}"))?)?;
    let ball = text.lines().find(|l| l.contains("=SPHERICAL_SURFACE(")).ok_or("no ball")?;
    let place = ball.split('#').nth(2).and_then(number).ok_or("no place")?;
    let name = ball.split_once('=').ok_or("no name")?.0;
    let text = text.replace(ball, &format!("{name}=TOROIDAL_SURFACE('',#{place},{r:?},{r:?});"));
    let import = heartwood_step::read(text.as_bytes()).map_err(|e| format!("read: {e}"))?;
    let b = import.bodies.first().ok_or("read: the solid was left out")?;
    let pi = std::f64::consts::PI;
    let volume = pi * 4.0 * r * r * h + pi * pi * r * r * r;
    judge("the rod", b, volume)?;
    let turn = Transform::rotate(vec3(1.0, 2.0, 3.0), vec3(3.0, 2.0, 1.0), 1.0);
    judge("the rod, turned", &b.transformed(&turn), volume)
}

/// A disc with holes through its rim from one side to the other, as in the knob 00010618
/// (three holes) and the ring 00025775 (one hole).
fn disc_with_cross_holes(r: f64, h: f64, hole: f64, count: usize) -> Result<Body, String> {
    let mut b = primitives::cylinder(&Frame::WORLD, r, h);
    for i in 0..count {
        let turn = Transform::rotate(Vec3::ZERO, Vec3::Z, i as f64 * std::f64::consts::PI / 3.0);
        let z = h * (i as f64 + 0.5) / count as f64;
        let bore = Frame::from_z(vec3(-2.0 * r, 0.0, z), Vec3::X);
        let bore = primitives::cylinder(&bore, hole, 4.0 * r).transformed(&turn);
        b = subtract(&b, &bore).map_err(|e| format!("subtract: {e}"))?;
    }
    Ok(b)
}

/// Drills such a disc along its axis, as `bench/real` drills every solid.
fn disc_with_cross_holes_drilled() -> Outcome {
    let (r, h) = (22.927924, 25.4);
    let b = disc_with_cross_holes(r, h, 4.040254, 3)?;
    let rod = Frame::from_z(vec3(0.0, 0.0, -5.0), Vec3::Z);
    cut_and_join(&b, &primitives::cylinder(&rod, 0.3 * r, h + 10.0))
}

/// Cuts such a disc with its own copy.
fn disc_with_a_cross_hole_and_its_copy() -> Outcome {
    let (r, h) = (36.405483, 38.1);
    let b = disc_with_cross_holes(r, h, 17.4625, 1)?;
    let by = vec3(0.031, 0.017, 0.043) * b.bbox().diagonal();
    cut_and_join(&b, &b.transformed(&Transform::translate(by)))
}

/// Two blocks that touch along one edge. They stay two lumps, and both are right side out.
fn blocks_that_touch_along_an_edge() -> Outcome {
    let one = primitives::block_between(Vec3::ZERO, vec3(1.0, 1.0, 1.0));
    let two = primitives::block_between(vec3(1.0, 1.0, 0.0), vec3(2.0, 2.0, 1.0));
    judge("the union", &union(&one, &two).map_err(|e| format!("union: {e}"))?, 2.0)
}

/// A plate with a pin through it and a slot on both sides of the pin, and its copy moved
/// so that a slot of the copy ends inside the pin: the contacts of a pin socket.
fn pin_between_slots() -> Outcome {
    let plate = primitives::block_between(vec3(-1.0, -2.0, 0.0), vec3(1.0, 2.0, 1.0));
    let slots = primitives::block_between(vec3(-0.1, -0.375, -1.0), vec3(0.1, 0.375, 2.0));
    let pin = primitives::block_between(vec3(-0.1, -0.25, -1.0), vec3(0.1, 0.25, 2.0));
    let part = subtract(&plate, &slots).map_err(|e| format!("subtract: {e}"))?;
    let part = union(&part, &pin).map_err(|e| format!("union: {e}"))?;
    let whole = mass::volume(&part);
    judge("the plate", &part, 8.0 - 0.15 + 0.3)?;
    let moved = part.transformed(&Transform::translate(vec3(0.0, 0.54, 0.0)));
    let both = intersect(&part, &moved).map_err(|e| format!("intersect: {e}"))?;
    let rest = subtract(&part, &moved).map_err(|e| format!("subtract: {e}"))?;
    let common = mass::volume(&both);
    judge("the common part", &both, common)?;
    judge("the rest", &rest, whole - common)
}

/// The file of a block in which one face lies 0.001 mm beside its edges. The reader has
/// to say how far, or refuse the solid.
fn plane_beside_its_edges() -> Outcome {
    let b = primitives::block_between(Vec3::ZERO, vec3(10.0, 20.0, 30.0));
    let text = file_of(&b)?;
    // The place of the first plane gets a point of its own.
    let refs = |line: &str| -> Vec<usize> {
        let inside = line.split_once('(').map_or("", |x| x.1);
        inside.split('#').skip(1).filter_map(number).collect()
    };
    let line = |n: usize| text.lines().find(|l| l.starts_with(&format!("#{n}="))).unwrap_or("");
    let plane = text.lines().find(|l| l.contains("=PLANE(")).ok_or("no plane")?;
    let place = line(refs(plane)[0]);
    let point = line(refs(place)[0]);
    let list = point.rsplit_once('(').ok_or("no point")?.1.trim_end_matches([')', ';']);
    let moved: Vec<String> = list
        .split(',')
        .map(|x| format!("{:?}", x.trim().parse::<f64>().unwrap_or(0.0) + 0.001))
        .collect();
    let new = place.replace(&format!("#{},", refs(place)[0]), "#99999,");
    let extra = format!("{new}\n#99999=CARTESIAN_POINT('',({}));", moved.join(","));
    let text = text.replace(place, &extra);
    let import = heartwood_step::read(text.as_bytes()).map_err(|e| e.to_string())?;
    let off = import.tolerances.first().copied().unwrap_or(f64::INFINITY);
    if off < 0.9e-3 {
        let said: Vec<_> = import.warnings.iter().map(|w| w.to_string()).collect();
        return Err(format!(
            "read: the edges are said to be {off:e} off, with the warnings {said:?}"
        ));
    }
    Ok(())
}

/// The text of a STEP file with one solid.
fn file_of(b: &Body) -> Result<String, String> {
    let mut file = Vec::new();
    heartwood_step::write(&[b], &Default::default(), &mut file).map_err(|e| e.to_string())?;
    String::from_utf8(file).map_err(|e| e.to_string())
}

/// The number at the start of a text.
fn number(text: &str) -> Option<usize> {
    text.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// A disc whose rim is a full half circle, so that its surface is two planes and a ring.
fn disc_with_a_round_rim() -> Body {
    let f = Frame::from_zx(Vec3::ZERO, vec3(0.0, -1.0, 0.0), Vec3::X);
    let mut p = Profile::on(f);
    p.move_to((0.0, 0.0)).line_to((6.0, 0.0)).arc_through((7.0, 1.0), (6.0, 2.0));
    p.line_to((0.0, 2.0)).close();
    let p = p.build().expect("a profile");
    revolve(&p, Vec3::ZERO, Vec3::Z, std::f64::consts::TAU).expect("a turned profile")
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
        ("disc with a rim that is a half circle", disc_with_a_round_rim()),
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
    one(
        "a flange with a step that touches a corner of its pin",
        flange_that_touches_a_corner_of_its_pin,
    );
    one("a rod whose end is half a ring without a hole", || rod_with_a_dimple(2.54));
    one("a disc with three holes across it, drilled", disc_with_cross_holes_drilled);
    one("a disc with a hole across it, and its copy", disc_with_a_cross_hole_and_its_copy);
    one("two blocks that touch along an edge", blocks_that_touch_along_an_edge);
    one("a pin between two slots, and its copy moved along the slots", pin_between_slots);
    one("a file in which a plane lies beside its edges", plane_beside_its_edges);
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
