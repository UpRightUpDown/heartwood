//! Units, placements and names of a file. Each test is here because a fault in the reader
//! or writer went unnoticed without it. The report is docs/research/break-step.md.

mod by_hand;

use by_hand::*;
use heartwood::mass::mass;
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::{block, cone};
use heartwood_step::{
    Assembly, Child, Import, Part, ReadOptions, Solid, WriteOptions, read, read_assembly, write,
    write_assembly,
};

const MM: &str = "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))";

/// A block whose sides are these times 1, 2 and 3 long, in the units of the file.
fn brick(h: &mut Hand, s: f64) -> usize {
    let c = [[0.0, 0.0], [s, 0.0], [s, 2.0 * s], [0.0, 2.0 * s]];
    let mut faces = Vec::new();
    let mut layers = Vec::new();
    for z in [0.0, 3.0 * s] {
        let p = c.map(|p| [p[0], p[1], z]);
        let v = p.map(|p| h.vertex(p));
        let e = [0, 1, 2, 3].map(|i| {
            let l = h.line(p[i], p[(i + 1) % 4]);
            h.edge(v[i], v[(i + 1) % 4], l)
        });
        layers.push((v, e));
    }
    let ((v, low), (w, high)) = (layers[0], layers[1]);
    let posts = [0, 1, 2, 3].map(|i| {
        let l = h.line([c[i][0], c[i][1], 0.0], [c[i][0], c[i][1], 3.0 * s]);
        h.edge(v[i], w[i], l)
    });
    let out = [[0.0, -1.0, 0.0], X, Y, [-1.0, 0.0, 0.0]];
    for i in 0..4 {
        let b = h.bound(&[
            (low[i], true),
            (posts[(i + 1) % 4], true),
            (high[i], false),
            (posts[i], false),
        ]);
        let p = h.plane([c[i][0], c[i][1], 0.0], out[i], Z);
        faces.push(h.face(&[b], p, true));
    }
    let b = h.bound(&[3, 2, 1, 0].map(|i| (low[i], false)));
    let p = h.plane([0.0; 3], DOWN, X);
    faces.push(h.face(&[b], p, true));
    let b = h.bound(&high.map(|e| (e, true)));
    let p = h.plane([0.0, 0.0, 3.0 * s], Z, X);
    faces.push(h.face(&[b], p, true));
    h.solid(&faces)
}

/// The context of a shape with this unit of length.
fn units(h: &mut Hand, unit: &str) -> usize {
    let u = h.add(unit);
    h.add(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#{u}))REPRESENTATION_CONTEXT('',''))"
    ))
}

fn shape(h: &mut Hand, items: &[usize], units: usize) -> usize {
    let ids: Vec<_> = items.iter().map(|i| format!("#{i}")).collect();
    h.add(&format!("SHAPE_REPRESENTATION('',({}),#{units})", ids.join(",")))
}

fn all(h: &Hand) -> Import {
    read(h.file().as_bytes()).unwrap()
}

/// Volume and centre of every body, which have to be without any warning.
fn sizes(h: &Hand) -> Vec<(f64, Vec3)> {
    let import = all(h);
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    import.bodies.iter().map(|b| (mass(b).volume, mass(b).centroid)).collect()
}

fn near(got: (f64, Vec3), volume: f64, centre: Vec3) {
    let off = (got.0 / volume - 1.0).abs().max(got.1.dist(centre));
    assert!(off < 1e-9, "{got:?}, not {volume} at {centre:?}");
}

/// ISO 1000 gives the prefixes. In each unit the block is 1 mm x 2 mm x 3 mm.
#[test]
fn every_prefix_of_a_metre_has_its_size() {
    let list = [
        ("$", 0),
        (".EXA.", 18),
        (".PETA.", 15),
        (".TERA.", 12),
        (".GIGA.", 9),
        (".MEGA.", 6),
        (".KILO.", 3),
        (".HECTO.", 2),
        (".DECA.", 1),
        (".DECI.", -1),
        (".CENTI.", -2),
        (".MILLI.", -3),
        (".MICRO.", -6),
        (".NANO.", -9),
        (".PICO.", -12),
        (".FEMTO.", -15),
        (".ATTO.", -18),
    ];
    for (prefix, power) in list {
        let mut h = Hand::default();
        let one: f64 = format!("1e{}", -3 - power).parse().unwrap();
        let b = brick(&mut h, one);
        let u = units(&mut h, &format!("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT({prefix},.METRE.))"));
        shape(&mut h, &[b], u);
        let import = all(&h);
        assert_eq!(import.bodies.len(), 1, "{prefix}: {:?}", import.warnings);
        near((mass(&import.bodies[0]).volume, Vec3::ZERO), 6.0, Vec3::ZERO);
    }
}

#[test]
fn units_that_make_no_sense_are_named() {
    for (length, base, why) in
        [("0.", MM, "impossible size of a unit"), ("2.", "", "refers to itself")]
    {
        let mut h = Hand::default();
        let b = brick(&mut h, 1.0);
        let base = if base.is_empty() { h.next() + 1 } else { h.add(base) };
        let m = h.add(&format!("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE({length}),#{base})"));
        let u = units(
            &mut h,
            &format!("(CONVERSION_BASED_UNIT('ELL',#{m})LENGTH_UNIT()NAMED_UNIT(*))"),
        );
        shape(&mut h, &[b], u);
        let import = all(&h);
        assert!(import.warnings.iter().any(|w| w.message.contains(why)), "{:?}", import.warnings);
    }
}

/// Joins a part to an assembly. Both have a list of placements, and `ab` are the two that
/// go onto each other.
fn placed(h: &mut Hand, one: usize, two: usize, ab: [usize; 2]) -> usize {
    let t = h.add(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{},#{})", ab[0], ab[1]));
    join(h, one, two, t)
}

fn join(h: &mut Hand, one: usize, two: usize, motion: usize) -> usize {
    h.add(&format!(
        "(REPRESENTATION_RELATIONSHIP('','',#{one},#{two})REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{motion})SHAPE_REPRESENTATION_RELATIONSHIP())"
    ))
}

/// The placement in the part is at (1, 0, 0) and turned by a quarter, and that in the
/// assembly is at (10, 0, 0). So (x, y, z) goes to (10 + y, 1 - x, z).
#[test]
fn a_placement_carries_the_one_of_the_part_onto_that_of_the_assembly() {
    for swapped in [false, true] {
        let mut h = Hand::default();
        let b = brick(&mut h, 1.0);
        let (a, c) = (h.frame([1.0, 0.0, 0.0], Z, Y), h.frame([10.0, 0.0, 0.0], Z, X));
        let u = units(&mut h, MM);
        let (part, whole) = (shape(&mut h, &[a, b], u), shape(&mut h, &[c], u));
        // Some systems name the two placements the wrong way round.
        placed(&mut h, part, whole, if swapped { [c, a] } else { [a, c] });
        let got = sizes(&h);
        assert_eq!(got.len(), 1);
        near(got[0], 6.0, vec3(11.0, 0.5, 1.5));
    }
}

/// The part is drawn in centimetres and the assembly in millimetres.
#[test]
fn each_placement_is_in_the_units_of_its_own_shape() {
    let cm = MM.replace("MILLI", "CENTI");
    let mut h = Hand::default();
    let b = brick(&mut h, 1.0);
    let (a, c) = (h.frame([1.0, 0.0, 0.0], Z, X), h.frame([7.0, 0.0, 0.0], Z, X));
    let (u, v) = (units(&mut h, &cm), units(&mut h, MM));
    let (part, whole) = (shape(&mut h, &[a, b], u), shape(&mut h, &[c], v));
    placed(&mut h, part, whole, [a, c]);
    near(sizes(&h)[0], 6000.0, vec3(5.0 - 10.0 + 7.0, 10.0, 15.0));

    // The same as a mapped item.
    let mut h = Hand::default();
    let b = brick(&mut h, 1.0);
    let (a, c) = (h.frame([1.0, 0.0, 0.0], Z, X), h.frame([7.0, 0.0, 0.0], Z, X));
    let (u, v) = (units(&mut h, &cm), units(&mut h, MM));
    let part = shape(&mut h, &[b], u);
    let map = h.add(&format!("REPRESENTATION_MAP(#{a},#{part})"));
    let item = h.add(&format!("MAPPED_ITEM('',#{map},#{c})"));
    shape(&mut h, &[item], v);
    near(sizes(&h)[0], 6000.0, vec3(5.0 - 10.0 + 7.0, 10.0, 15.0));
}

/// Twice as large, and moved by (100, 0, 0), after the origin of the map at (1, 0, 0) has
/// gone to zero.
#[test]
fn an_operator_starts_from_the_origin_of_its_map() {
    let mut h = Hand::default();
    let b = brick(&mut h, 1.0);
    let a = h.frame([1.0, 0.0, 0.0], Z, X);
    let u = units(&mut h, MM);
    let part = shape(&mut h, &[b], u);
    let map = h.add(&format!("REPRESENTATION_MAP(#{a},#{part})"));
    let o = h.point([100.0, 0.0, 0.0]);
    let t = h.add(&format!("CARTESIAN_TRANSFORMATION_OPERATOR_3D('',$,$,#{o},2.,$)"));
    let item = h.add(&format!("MAPPED_ITEM('',#{map},#{t})"));
    shape(&mut h, &[item], u);
    near(sizes(&h)[0], 48.0, vec3(100.0 + 2.0 * (0.5 - 1.0), 2.0, 3.0));
}

/// The product structure says which of two shapes is the part. The relationship here has
/// the assembly first and the part second.
fn told(motion: impl Fn(&mut Hand, usize, usize) -> usize) -> Hand {
    let mut h = Hand::default();
    let b = brick(&mut h, 1.0);
    let (a, c) = (h.frame([1.0, 0.0, 0.0], Z, X), h.frame([10.0, 0.0, 0.0], Z, X));
    let u = units(&mut h, MM);
    let (part, whole) = (shape(&mut h, &[a, b], u), shape(&mut h, &[c], u));
    let mut definition = |shape: usize, name: &str| {
        let p = h.add(&format!("PRODUCT('id of {name}','{name}','',())"));
        let f = h.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{p})"));
        let d = h.add(&format!("PRODUCT_DEFINITION('','',#{f},$)"));
        let s = h.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{d})"));
        h.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{s},#{shape})"));
        d
    };
    let (d, e) = (definition(part, "Part"), definition(whole, "Whole"));
    let use_ = h.add(&format!("NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','copy','',#{e},#{d},$)"));
    let s = h.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{use_})"));
    let t = motion(&mut h, a, c);
    let r = join(&mut h, whole, part, t);
    h.add(&format!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{r},#{s})"));
    h
}

#[test]
fn the_product_structure_says_which_shape_is_the_part() {
    let h = told(|h, a, c| h.add(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{c},#{a})")));
    near(sizes(&h)[0], 6.0, vec3(9.5, 1.0, 1.5));
    let (tree, _) = read_assembly(h.file().as_bytes(), &ReadOptions::default()).unwrap();
    let top = &tree.parts[tree.roots[0]];
    // A product has an id and a name.
    assert_eq!((&top.name[..], &top.children[0].name[..]), ("Whole", "copy"));
    assert_eq!(tree.parts[top.children[0].part].name, "Part");
    // An operator leads from the first shape to the second, here from the assembly to the
    // part. It halves and then moves by 3, so the part is moved by -3 and doubled.
    let h = told(|h, _, _| {
        let o = h.point([3.0, 0.0, 0.0]);
        h.add(&format!("CARTESIAN_TRANSFORMATION_OPERATOR_3D('',$,$,#{o},0.5,$)"))
    });
    near(sizes(&h)[0], 48.0, vec3(2.0 * (0.5 - 3.0), 2.0, 3.0));
}

/// Some systems put the placements of a product into one shape and its solids into
/// another one, and join them without a motion.
#[test]
fn shapes_that_are_joined_without_a_motion_are_one_part() {
    let mut h = Hand::default();
    let b = brick(&mut h, 1.0);
    let (a, c) = (h.frame([0.0; 3], Z, X), h.frame([10.0, 0.0, 0.0], Z, X));
    let u = units(&mut h, MM);
    // Both list the solid.
    let (part, solids) = (shape(&mut h, &[a, b], u), shape(&mut h, &[b], u));
    h.add(&format!("SHAPE_REPRESENTATION_RELATIONSHIP('','',#{solids},#{part})"));
    let whole = shape(&mut h, &[c], u);
    placed(&mut h, part, whole, [a, c]);
    let got = sizes(&h);
    assert_eq!(got.len(), 1, "{got:?}");
    near(got[0], 6.0, vec3(10.5, 1.0, 1.5));
}

/// Two shapes list one solid, and each has a unit of its own.
#[test]
#[ignore = "the solid comes once, since equal solids are stored once"]
fn a_solid_in_two_units_has_two_sizes() {
    let mut h = Hand::default();
    let b = brick(&mut h, 1.0);
    let (u, v) = (units(&mut h, MM), units(&mut h, &MM.replace("MILLI", "CENTI")));
    shape(&mut h, &[b], u);
    shape(&mut h, &[b], v);
    let mut got: Vec<f64> = sizes(&h).iter().map(|x| x.0).collect();
    got.sort_by(f64::total_cmp);
    assert!((got[0] - 6.0).abs() < 1e-9 && (got[1] - 6000.0).abs() < 1e-6, "{got:?}");
}

#[test]
fn numbers_that_appear_twice_are_mentioned() {
    let mut h = Hand::default();
    let b = brick(&mut h, 1.0);
    let u = units(&mut h, MM);
    shape(&mut h, &[b], u);
    let t = h.file().replace("ENDSEC;\nEND-ISO", "#1=PLANE('',#1);\nENDSEC;\nEND-ISO");
    let import = read(t.as_bytes()).unwrap();
    assert_eq!(import.bodies.len(), 1);
    assert_eq!(import.warnings.len(), 1);
    assert_eq!(import.warnings[0].message, "1 instance numbers appear twice; the first one counts");
}

/// The tolerance of a solid is a length and grows with it.
#[test]
fn a_solid_that_is_placed_larger_is_less_exact() {
    let mut a = Assembly::of("", [("Block", &block(&Frame::WORLD, vec3(1.0, 1.0, 1.0)))]);
    a.solids[0].tolerance = 1e-5;
    let motion = Transform::scale(Vec3::ZERO, 3.0);
    a.parts.push(Part {
        children: vec![Child { part: 0, name: String::new(), motion }],
        ..Default::default()
    });
    a.roots = vec![1];
    let got: Vec<f64> = a.placed().iter().map(|p| a.tolerance(p)).collect();
    assert!((got[0] - 3e-5).abs() < 1e-18, "{got:?}");
    // The file says so too, in its own unit.
    let accuracy = |a: &Assembly, unit| {
        let mut out = Vec::new();
        write_assembly(a, &WriteOptions { unit, ..Default::default() }, &mut out).unwrap();
        let t = String::from_utf8(out).unwrap();
        let x = t.split("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(").nth(1).unwrap();
        x.split(')').next().unwrap().parse::<f64>().unwrap()
    };
    assert!((accuracy(&a, heartwood_step::Unit::Millimetre) - 3e-5).abs() < 1e-15);
    assert!((accuracy(&a, heartwood_step::Unit::Metre) - 3e-8).abs() < 1e-18);
}

/// A part that is not like its mirror image, once as it is and once mirrored.
#[test]
fn a_mirror_image_is_a_product_of_its_own() {
    // Its tip is above one corner, so that no turn makes the mirror image of it.
    let f = Frame::from_zx(vec3(1.0, 2.0, 0.0), vec3(0.5, 0.2, 1.0), Vec3::X);
    let mut body = block(&Frame::WORLD, vec3(1.0, 2.0, 3.0));
    body.append(&cone(&f.at(vec3(5.0, 1.0, 0.0)), 1.0, 0.0, 2.0));
    let child = |motion| Child { part: 0, name: String::new(), motion };
    let mirror = Transform::mirror(Vec3::ZERO, vec3(1.0, 2.0, 0.5));
    let a = Assembly {
        solids: vec![Solid { body: body.into(), name: "One".into(), tolerance: 0.0 }],
        parts: vec![
            Part { name: "One".into(), solids: vec![0], children: vec![] },
            Part {
                name: "Two".into(),
                solids: vec![],
                children: vec![child(Transform::IDENTITY), child(mirror)],
            },
        ],
        roots: vec![1],
    };
    let mut out = Vec::new();
    write_assembly(&a, &WriteOptions::default(), &mut out).unwrap();
    let import = read(&out).unwrap();
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    // The one of the two lumps that is the cone.
    let centres: Vec<Vec3> = import
        .bodies
        .iter()
        .map(|b| mass(b).centroid)
        .filter(|c| c.dist(vec3(0.5, 1.0, 1.5)) > 1e-9)
        .collect();
    let tip = f.z * 0.5 + vec3(5.0, 1.0, 0.0);
    for want in [tip, mirror.point(tip), mirror.point(vec3(0.5, 1.0, 1.5))] {
        assert!(centres.iter().any(|c| c.dist(want) < 1e-9), "{want:?} is not in {centres:?}");
    }
}

/// Seconds since 1970 of a time such as 2026-01-31T12:00:00, by adding up years.
fn seconds(t: &str) -> u64 {
    let n: Vec<u64> = t.split(['-', 'T', ':']).map(|x| x.parse().unwrap()).collect();
    let leap = |y: u64| y.is_multiple_of(4) && !y.is_multiple_of(100) || y.is_multiple_of(400);
    let long = [31, if leap(n[0]) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    assert!((1..=12).contains(&n[1]) && (1..=long[n[1] as usize - 1]).contains(&n[2]), "{t}");
    assert!(n[3] < 24 && n[4] < 60 && n[5] < 60, "{t}");
    let years: u64 = (1970..n[0]).map(|y| if leap(y) { 366 } else { 365 }).sum();
    let days = years + long[..n[1] as usize - 1].iter().sum::<u64>() + n[2] - 1;
    ((days * 24 + n[3]) * 60 + n[4]) * 60 + n[5]
}

/// This sees a fault only on the days on which it matters. The next test has other days.
#[test]
fn the_time_in_a_file_is_now() {
    let now =
        || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert_eq!(seconds("2000-03-01T00:00:01"), 951_868_801);
    let from = now();
    let mut out = Vec::new();
    write(&[], &WriteOptions::default(), &mut out).unwrap();
    let t = String::from_utf8(out).unwrap();
    let time = t.split("FILE_NAME('Part','").nth(1).unwrap().split('\'').next().unwrap();
    assert!((from..=now()).contains(&seconds(time)), "{time}");
}

/// The same with a clock that stands at days around the ends of months, years and
/// centuries. A small library takes the place of the clock, and the test runs itself once
/// more for each day.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn the_time_in_a_file_is_right_on_every_day() {
    use std::process::Command;
    const NAME: &str = "the_time_in_a_file_is_right_on_every_day";
    if std::env::var_os("BREAK_PLACES_CLOCK").is_some() {
        let mut out = Vec::new();
        write(&[], &WriteOptions::default(), &mut out).unwrap();
        println!("{}", String::from_utf8(out).unwrap());
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let (code, clock) = (dir.join("clock.c"), dir.join("clock.so"));
    let text = "#define _GNU_SOURCE\n#include <stdlib.h>\n#include <sys/syscall.h>\n\
        #include <time.h>\n#include <unistd.h>\n\
        int clock_gettime(clockid_t id, struct timespec *t) {\n\
        if (id != CLOCK_REALTIME) return syscall(SYS_clock_gettime, id, t);\n\
        t->tv_sec = atoll(getenv(\"BREAK_PLACES_CLOCK\"));\n\
        t->tv_nsec = 0;\n return 0;\n}\n";
    std::fs::write(&code, text).unwrap();
    let cc = Command::new("cc").args(["-shared", "-fPIC", "-o"]).arg(&clock).arg(&code).status();
    assert!(cc.unwrap().success());
    for time in [
        "2000-02-29T01:02:03",
        "2001-01-01T00:00:00",
        "2023-12-31T23:00:59",
        "2024-01-31T10:59:00",
        "2024-02-29T23:59:59",
        "2027-05-31T00:01:00",
        "2100-02-28T12:34:56",
        "2100-03-01T00:00:00",
    ] {
        let done = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", NAME, "--nocapture"])
            .env("LD_PRELOAD", &clock)
            .env("BREAK_PLACES_CLOCK", seconds(time).to_string())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&done.stdout).into_owned();
        assert!(said.contains(&format!("FILE_NAME('Part','{time}'")), "{time}: {said}");
    }
}

/// A chain of parts, each of which holds the one before it, moved by 1.
#[test]
fn parts_may_lie_in_each_other_sixty_four_times() {
    for (levels, deep) in [(10, false), (64, false), (65, true), (100, true)] {
        let mut h = Hand::default();
        let b = brick(&mut h, 1.0);
        let u = units(&mut h, MM);
        let (o, x) = (h.frame([0.0; 3], Z, X), h.frame([1.0, 0.0, 0.0], Z, X));
        let mut last = shape(&mut h, &[b], u);
        for _ in 0..levels {
            let map = h.add(&format!("REPRESENTATION_MAP(#{o},#{last})"));
            let item = h.add(&format!("MAPPED_ITEM('',#{map},#{x})"));
            last = shape(&mut h, &[item], u);
        }
        let import = all(&h);
        let warned = import.warnings.iter().any(|w| w.message.contains("more than 64 times"));
        assert_eq!(
            (warned, import.warnings.len()),
            (deep, deep as usize),
            "{levels}: {:?}",
            import.warnings
        );
        if !deep {
            near(
                (mass(&import.bodies[0]).volume, mass(&import.bodies[0]).centroid),
                6.0,
                vec3(levels as f64 + 0.5, 1.0, 1.5),
            );
        }
    }
}
