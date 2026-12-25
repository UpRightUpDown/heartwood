//! Small inputs of our own for the faults that `bench/real` finds in the files of others.
//!
//! `heartwood-bench reduced` runs all of them and says which still fail, and
//! `heartwood-bench reduced TEXT` those with this text in their name. Each has the few
//! numbers that matter from a real part, built again with the functions of the kernel.

use heartwood::boolean::{intersect, subtract, union};
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::sweep::{Draw, Profile, revolve};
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
    let s = r * std::f64::consts::FRAC_1_SQRT_2;
    turned(|p| {
        p.move_to((0.0, 0.0)).line_to((6.5, 0.0)).line_to((6.5, 8.0 - r));
        p.arc_through((6.5 - r + s, 8.0 - r + s), (6.5 - r, 8.0)).line_to((0.0, 8.0)).close();
    })
}

/// The file of a rod whose end is half a ring that closes in the middle: both radii of the
/// ring are `r`, so its surface touches itself in one point of the axis. The kernel does not
/// make such a ring itself, but files have it. It starts as a rod with a round end, and then
/// the ball in the file becomes a ring.
fn rod_with_a_dimple(r: f64) -> Outcome {
    let (h, s) = (10.0, 2.0 * r * std::f64::consts::FRAC_1_SQRT_2);
    let text = file_of(&turned(|p| {
        p.move_to((0.0, 0.0)).line_to((2.0 * r, 0.0)).line_to((2.0 * r, h));
        p.arc_through((s, h + s), (0.0, h + 2.0 * r)).close();
    }))?;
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

/// The file of an egg: a ball of radius 4, pulled to a half height of 6. Its only face is a
/// spline curve turned about the axis, as other programs write it, and the kernel keeps it as
/// a free-form surface with two poles. The cut goes through both, `turn` radians beside the seam.
fn egg(turn: f64) -> Outcome {
    let (r, h, s) = (4.0, 6.0, std::f64::consts::FRAC_1_SQRT_2);
    let text = file_of(&primitives::sphere(&Frame::WORLD, r))?;
    let ball = text.lines().find(|l| l.contains("=SPHERICAL_SURFACE(")).ok_or("no ball")?;
    let name = ball.split_once('=').ok_or("no name")?.0;
    let mut surface = String::new();
    for (k, (x, z)) in [(0.0, -h), (r, -h), (r, 0.0), (r, h), (0.0, h)].iter().enumerate() {
        surface += &format!("#{}=CARTESIAN_POINT('',({x:?},0.,{z:?}));\n", 90001 + k);
    }
    surface += &format!(
        "#90006=(BOUNDED_CURVE()B_SPLINE_CURVE(2,(#90001,#90002,#90003,#90004,#90005),\
.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,3),(0.,1.,2.),.UNSPECIFIED.)CURVE()\
GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,{s:?},1.,{s:?},1.))\
REPRESENTATION_ITEM(''));
#90007=CARTESIAN_POINT('',(0.,0.,0.));
#90008=DIRECTION('',(0.,0.,1.));
#90009=AXIS1_PLACEMENT('',#90007,#90008);
{name}=SURFACE_OF_REVOLUTION('',#90006,#90009);"
    );
    let import = heartwood_step::read(text.replace(ball, &surface).as_bytes());
    let import = import.map_err(|e| format!("read: {e}"))?;
    let b = import.bodies.first().ok_or("read: the solid was left out")?;
    let b = b.transformed(&Transform::rotate(Vec3::ZERO, Vec3::Z, turn));
    judge("the egg", &b, std::f64::consts::PI * 4.0 / 3.0 * r * r * h)?;
    let beside = half().transformed(&Transform::translate(vec3(0.0, 0.5, 0.0)));
    cut_and_join(&b, &beside).map_err(|e| format!("beside the axis: {e}"))?;
    cut_and_join(&b, &half()).map_err(|e| format!("through the axis: {e}"))
}

/// A plate with a blind slot and a narrower pin in the middle of it, and its copy moved so
/// that the slot of the copy ends inside the pin.
fn pin_in_a_blind_slot() -> Outcome {
    let block = primitives::block_between;
    let slot = block(vec3(-0.1, -0.375, -1.0), vec3(0.1, 0.375, 0.7));
    let pin = block(vec3(-0.05, -0.25, -1.0), vec3(0.05, 0.25, 2.0));
    let part = subtract(&block(vec3(-1.0, -2.0, 0.0), vec3(1.0, 2.0, 1.0)), &slot);
    let part = union(&part.map_err(|e| format!("subtract: {e}"))?, &pin);
    let part = part.map_err(|e| format!("union: {e}"))?;
    cut_and_join(&part, &part.transformed(&Transform::translate(vec3(0.0, 0.625, 0.0))))
}

/// The shaft of a screw M36, which is a cone that gets thinner by 0.001 mm, and a hole
/// across it.
fn shaft_with_a_hole_across() -> Outcome {
    let shaft = primitives::cone(&Frame::WORLD, 18.0, 17.999, 216.0);
    let across = Frame::from_z(vec3(-50.0, 0.0, 108.0), Vec3::X);
    cut_and_join(&shaft, &primitives::cylinder(&across, 8.1, 100.0))
}

/// The file of a block in which one face lies 0.001 mm beside its edges. The reader has
/// to say how far, or refuse the solid.
fn plane_beside_its_edges() -> Outcome {
    let b = primitives::block_between(Vec3::ZERO, vec3(10.0, 20.0, 30.0));
    let text = file_of(&b)?;
    // The place of the first plane gets a point of its own.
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

/// The numbers of the other lines that a line of a STEP file names.
fn refs(line: &str) -> Vec<usize> {
    let inside = line.split_once('(').map_or("", |x| x.1);
    inside.split('#').skip(1).filter_map(number).collect()
}

/// The number at the start of a text.
fn number(text: &str) -> Option<usize> {
    text.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// A turned profile. The first number is the distance from the axis.
fn turned(draw: impl Fn(&mut Draw)) -> Body {
    let mut p = Profile::on(Frame::from_zx(Vec3::ZERO, vec3(0.0, -1.0, 0.0), Vec3::X));
    draw(&mut p);
    let p = p.build().expect("a profile");
    revolve(&p, Vec3::ZERO, Vec3::Z, std::f64::consts::TAU).expect("a turned profile")
}

/// A disc of height 2 whose rim is a quarter circle over its whole height: 00012585.
fn disc_rounded_over_its_height() -> Body {
    let s = 2.0 * std::f64::consts::FRAC_1_SQRT_2;
    turned(|p| {
        p.move_to((0.0, 0.0)).line_to((6.649088, 0.0));
        p.arc_through((4.649088 + s, s), (4.649088, 2.0)).line_to((0.0, 2.0)).close();
    })
}

/// A tube whose outer edge is rounded at one end: 00021092.
fn tube_with_a_round_edge() -> Body {
    let s = 2.5 * std::f64::consts::FRAC_1_SQRT_2;
    turned(|p| {
        p.move_to((21.5, 0.0)).line_to((22.5, 0.0)).arc_through((22.5 + s, 2.5 - s), (25.0, 2.5));
        p.line_to((25.0, 60.0)).line_to((21.5, 60.0)).close();
    })
}

/// A disc whose rim is a full half circle, so that its surface is two planes and a ring.
fn disc_with_a_round_rim() -> Body {
    turned(|p| {
        p.move_to((0.0, 0.0)).line_to((6.0, 0.0)).arc_through((7.0, 1.0), (6.0, 2.0));
        p.line_to((0.0, 2.0)).close();
    })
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
        ("disc rounded over its whole height", disc_rounded_over_its_height()),
        ("tube with a round edge", tube_with_a_round_edge()),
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
    one("a file of a rod whose end is half a ring without a hole", || rod_with_a_dimple(2.54));
    one("a pin in a blind slot, and its copy moved along the slot", pin_in_a_blind_slot);
    one("a shaft that gets thinner by 0.001 mm, with a hole across", shaft_with_a_hole_across);
    one("a file of an egg with a free-form face, cut through its axis and its seam", || egg(0.0));
    one("a file of an egg with a free-form face, cut through its axis beside the seam", || {
        egg(0.5)
    });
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
