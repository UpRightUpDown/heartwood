//! Small files that ask for much time or memory.

mod memory;

use heartwood::boolean::subtract;
use heartwood::convert::to_nurbs;
use heartwood::math::vec::{vec2, vec3};
use heartwood::math::{Frame, Transform, Vec3};
use heartwood::primitives::{block_between, cylinder, prism, torus};
use heartwood::{Body, Placed};
use heartwood_step::{Assembly, Import, Warning, read, read_assembly, write, write_assembly};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &Default::default(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn more(t: &str, lines: &str) -> String {
    t.replace("ENDSEC;\nEND-ISO", &format!("{lines}ENDSEC;\nEND-ISO"))
}

/// Lets one test at a time run, so that each sees its own memory. A test asks for this
/// before it writes its file, because the files count as well.
struct Alone {
    _guard: MutexGuard<'static, ()>,
}

fn alone() -> Alone {
    static ONE: Mutex<()> = Mutex::new(());
    Alone { _guard: ONE.lock().unwrap_or_else(PoisonError::into_inner) }
}

/// Reads a file, which must take neither long nor more than `megabytes`.
fn quick(alone: &Alone, t: &str, megabytes: usize) -> Import {
    limited(alone, t, megabytes, || read(t.as_bytes()).unwrap())
}

/// The same, with every solid once.
fn quick_tree(alone: &Alone, t: &str, megabytes: usize) -> (Assembly, Vec<Warning>) {
    limited(alone, t, megabytes, || read_assembly(t.as_bytes(), &Default::default()).unwrap())
}

fn limited<T>(_: &Alone, t: &str, megabytes: usize, f: impl FnOnce() -> T) -> T {
    let clock = Instant::now();
    let (import, used) = memory::peak(f);
    let (took, used) = (clock.elapsed(), used >> 20);
    // Time that grows with the square of the file is far above this, and a busy machine
    // is not.
    assert!(took < Duration::from_secs(20), "{took:?}");
    assert!(used < megabytes, "{used} MB for a file of {} kB", t.len() >> 10);
    import
}

#[test]
fn many_warnings_take_no_longer_than_the_file() {
    let alone = alone();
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
    let import = quick(&alone, &more(&t, &lines), 100);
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

#[test]
fn slits_take_no_more_memory_than_their_edges() {
    let alone = alone();
    // Lines from the middle of the top face of a block towards its rim. Each is
    // an edge that the face uses twice, one after the other around the middle.
    let n = 8000;
    let t = text(&block_between(vec3(-9.0, -9.0, 0.0), vec3(9.0, 9.0, 1.0)));
    let mut lines =
        String::from("#5000=CARTESIAN_POINT('',(0.,0.,1.));\n#5001=VERTEX_POINT('',#5000);\n");
    let mut uses = Vec::new();
    for i in 0..n {
        let k = 10_000 + 10 * i;
        let (s, c) = (i as f64 / n as f64 * 6.2).sin_cos();
        lines += &format!(
            "#{}=CARTESIAN_POINT('',({c:?},{s:?},1.));\n#{}=VERTEX_POINT('',#{k});\n\
             #{}=DIRECTION('',({c:?},{s:?},0.));\n#{}=VECTOR('',#{},1.);\n\
             #{}=LINE('',#5000,#{});\n#{}=EDGE_CURVE('',#5001,#{},#{},.T.);\n\
             #{}=ORIENTED_EDGE('',*,*,#{},.T.);\n#{}=ORIENTED_EDGE('',*,*,#{},.F.);\n",
            k,
            k + 1,
            k + 2,
            k + 3,
            k + 2,
            k + 4,
            k + 3,
            k + 5,
            k + 1,
            k + 4,
            k + 6,
            k + 5,
            k + 7,
            k + 5,
        );
        uses.push(format!("#{},#{}", k + 6, k + 7));
    }
    lines += &format!("#6000=EDGE_LOOP('',({}));\n", uses.join(","));
    lines += "#6001=FACE_BOUND('',#6000,.T.);\n";
    // The top is the face whose plane has the origin (.., .., 1.).
    let face =
        t.lines().find(|l| l.contains("ADVANCED_FACE") && is_top(&t, l)).expect("a top face");
    let with = face.replacen("),#", ",#6001),#", 1);
    let t = more(&t.replace(face, &with), &lines);
    let import = quick(&alone, &t, 60);
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    assert_eq!(import.bodies[0].edge_count(), 12);
}

/// Whether the plane of a face written on this line is `z = 1`.
fn is_top(t: &str, line: &str) -> bool {
    let line_of = |id: &str| t.lines().find(|l| l.starts_with(&format!("{id}="))).unwrap();
    let after = |l: &str, n: usize| l.split(',').nth(n).unwrap().trim_end_matches(");").to_string();
    let plane = after(line.split_once("),").unwrap().1, 0);
    let frame = after(line_of(&plane), 1);
    let l = line_of(&frame);
    line_of(&after(l, 1)).ends_with(",1.));") && line_of(&after(l, 2)).ends_with("(0.,0.,1.));")
}

/// The number of the instance with this text.
fn find(t: &str, text: &str) -> usize {
    let line = t.lines().find(|l| l.split_once('=').is_some_and(|x| x.1.starts_with(text)));
    let line = line.unwrap_or_else(|| panic!("{text}"));
    line[1..].split_once('=').unwrap().0.parse().unwrap()
}

/// Puts other text into an instance.
fn put(t: &str, id: usize, text: &str) -> String {
    let start = format!("\n#{id}=");
    let at = t.find(&start).unwrap() + start.len();
    let end = at + t[at..].find('\n').unwrap();
    format!("{}{text}{}", &t[..at], &t[end..])
}

/// A plate of `n` x 5 x 1 whose far side goes up and down along a polyline of
/// `n` pieces. The wall there is one face.
fn zigzag(n: usize) -> String {
    let mut t = text(&block_between(Vec3::ZERO, vec3(n as f64, 5.0, 1.0)));
    let mut lines = String::from("#900=DIRECTION('',(0.,0.,-1.));\n#901=VECTOR('',#900,1.);\n");
    for z in [0, 1] {
        let vertex = |x: usize| {
            let p = find(&t, &format!("CARTESIAN_POINT('',({x}.,5.,{z}.)"));
            find(&t, &format!("VERTEX_POINT('',#{p})"))
        };
        let (a, b) = (vertex(0), vertex(n));
        let all = [(a, b), (b, a)];
        let (from, edge) = all
            .iter()
            .find_map(|(a, b)| {
                let e = format!("EDGE_CURVE('',#{a},#{b},#");
                t.contains(&e).then(|| (*a, find(&t, &e)))
            })
            .unwrap();
        let first = 10_000 * (z + 1);
        for i in 0..=n {
            let y = 5.0 + if i % 2 == 1 && i < n { 0.7 } else { 0.0 };
            lines += &format!("#{}=CARTESIAN_POINT('',({i}.,{y:?},{z}.));\n", first + i);
        }
        let mut points: Vec<String> = (0..=n).map(|i| format!("#{}", first + i)).collect();
        lines += &format!("#{}=POLYLINE('',({}));\n", 902 + z, points.join(","));
        if from == b {
            points.reverse();
        }
        let line = t.split(&format!("\n#{edge}=")).nth(1).unwrap().split(',').nth(3).unwrap();
        t = put(&t, line[1..].parse().unwrap(), &format!("POLYLINE('',({}));", points.join(",")));
    }
    let y = find(&t, "DIRECTION('',(0.,1.,0.)");
    let frame = t.lines().find(|l| l.contains("AXIS2") && l.contains(&format!(",#{y},#"))).unwrap();
    let plane = find(&t, &format!("PLANE('',{})", frame.split('=').next().unwrap()));
    more(&put(&t, plane, "SURFACE_OF_LINEAR_EXTRUSION('',#902,#901);"), &lines)
}

#[test]
fn a_long_polyline_takes_time_with_its_length() {
    let alone = alone();
    let import = quick(&alone, &zigzag(4000), 100);
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    assert_eq!(import.bodies[0].face_count(), 5 + 4000);
}

/// The part that the file already has, as something to show.
const PART: usize = usize::MAX;

/// Adds representations that show others, all moved by one. `link` says which
/// ones each of them shows.
fn shown(t: &str, levels: usize, link: impl Fn(usize) -> Vec<usize>) -> String {
    let part = find(t, "ADVANCED_BREP_SHAPE_REPRESENTATION(");
    let units = t.split(&format!("#{part}=")).nth(1).unwrap();
    let units = units.split(");").next().unwrap().rsplit(',').next().unwrap();
    let mut lines = String::from(
        "#90000=AXIS2_PLACEMENT_3D('',#90001,$,$);\n#90001=CARTESIAN_POINT('',(1.,0.,0.));\n",
    );
    for i in 0..levels {
        let mut items = Vec::new();
        for (k, to) in link(i).into_iter().enumerate() {
            let id = 100_000 + 10 * i + 2 * k;
            let to = if to == PART { part } else { 100_009 + 10 * to };
            lines += &format!("#{id}=REPRESENTATION_MAP(#90000,#{to});\n");
            lines += &format!("#{}=MAPPED_ITEM('',#{id},#90000);\n", id + 1);
            items.push(format!("#{}", id + 1));
        }
        let (id, items) = (100_009 + 10 * i, items.join(","));
        lines += &format!("#{id}=SHAPE_REPRESENTATION('',({items}),{units});\n");
    }
    more(t, &lines)
}

/// A disc with `n` sides.
fn disc(n: usize) -> String {
    let ring = (0..n).map(|i| std::f64::consts::TAU * i as f64 / n as f64);
    let ring: Vec<_> = ring.map(|a| vec2(50.0 * a.cos(), 50.0 * a.sin())).collect();
    text(&prism(&Frame::WORLD, &ring, 1.0))
}

#[test]
fn many_places_of_a_solid_take_no_memory_until_somebody_asks() {
    let alone = alone();
    // 18 levels that each show the one below twice.
    let t = shown(&disc(598), 18, |i| vec![if i == 0 { PART } else { i - 1 }; 2]);
    let (a, warnings) = quick_tree(&alone, &t, 100);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!((a.solids.len(), a.count(), a.placed().len()), (1, 1 << 18, 1 << 18));
}

/// A thousand copies of a plate with 100 holes: neither the file nor the bodies that are
/// read from it are much larger than one plate and a thousand places.
#[test]
fn a_thousand_copies_take_little_more_than_one() {
    let alone = alone();
    let mut plate = block_between(Vec3::ZERO, vec3(100.0, 100.0, 5.0));
    for i in 0..100 {
        let at = vec3(5.0 + 10.0 * (i % 10) as f64, 5.0 + 10.0 * (i / 10) as f64, 0.0);
        plate = subtract(&plate, &cylinder(&Frame::WORLD.at(at), 2.0, 5.0)).unwrap();
    }
    let one = Placed::from(plate);
    let turn = |i: usize| Transform::rotate(Vec3::ZERO, vec3(1.0, 2.0, 3.0), 0.01 * i as f64);
    let copies: Vec<Placed> = (0..1000).map(|i| one.moved(&turn(i))).collect();
    // The place and two pointers.
    assert!(size_of::<Placed>() <= 128);
    let mut file = Vec::new();
    let a = Assembly::of_copies("Rack", copies.iter().map(|p| ("Plate", p)));
    write_assembly(&a, &Default::default(), &mut file).unwrap();
    let mut single = Vec::new();
    write(&[&one], &Default::default(), &mut single).unwrap();
    assert!(file.len() < single.len() + 1_300_000, "{} and {}", file.len(), single.len());
    let import = quick(&alone, std::str::from_utf8(&file).unwrap(), 12);
    let volume = one.mass().volume;
    for b in &import.bodies {
        assert!((b.mass().volume - volume).abs() < 1e-9 * volume);
        assert!(std::sync::Arc::ptr_eq(b.original(), import.bodies[0].original()));
    }
    assert_eq!(import.bodies.len(), 1000);
}

#[test]
fn places_beyond_all_reason_are_left_out() {
    let alone = alone();
    let t = text(&block_between(Vec3::ZERO, vec3(1.0, 1.0, 1.0)));
    let level = |i: usize| vec![if i == 0 { PART } else { i - 1 }; 4];
    let (a, warnings) = quick_tree(&alone, &shown(&t, 64, level), 30);
    assert_eq!((a.count(), a.placed().len()), (u64::MAX, 1 << 18));
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].message.contains("only the first 262144 are used"), "{}", warnings[0]);
    // Nothing is in any of the levels, so there is nothing to place.
    let empty = |i: usize| if i == 0 { vec![] } else { vec![i - 1; 4] };
    let (a, warnings) = quick_tree(&alone, &shown(&t, 64, empty), 30);
    assert_eq!((a.parts.len(), a.count(), warnings.len()), (1, 1, 0));
}

#[test]
fn parts_in_circles_and_in_long_chains_come_to_an_end() {
    let alone = alone();
    let t = text(&block_between(Vec3::ZERO, vec3(1.0, 1.0, 1.0)));
    let n = 30_000;
    let deep = "parts lie in each other more than 64 times; the parts under it are left where they were drawn";
    let (a, warnings) = quick_tree(&alone, &shown(&t, n, |i| vec![i.wrapping_sub(1)]), 200);
    assert_eq!(a.placed().len(), 1);
    assert_eq!(warnings.len(), 1, "{:?}", &warnings[..2]);
    assert_eq!(warnings[0].message, deep);
    // The same with its ends joined.
    let ring = |i: usize| if i == 0 { vec![PART, n - 1] } else { vec![i - 1] };
    let (a, warnings) = quick_tree(&alone, &shown(&t, n, ring), 200);
    assert_eq!(a.placed().len(), 1);
    let circle = "a part lies in itself; this copy of the part is left out";
    let all: Vec<_> = warnings.iter().map(|w| w.message.as_str()).collect();
    assert_eq!(all, [circle]);
    // A circle of three, and a part that shows itself.
    let ring = |i: usize| if i == 0 { vec![PART, 2] } else { vec![i - 1] };
    let (a, warnings) = quick_tree(&alone, &shown(&t, 3, ring), 10);
    assert_eq!((a.roots.len(), a.placed().len(), warnings.len()), (1, 1, 1), "{warnings:?}");
    let (a, _) = quick_tree(&alone, &shown(&t, 1, |_| vec![PART, 0]), 10);
    assert_eq!((a.roots.len(), a.placed().len()), (1, 1));
}

#[test]
fn solids_that_share_a_shell_are_not_read_without_end() {
    let alone = alone();
    let t = disc(500);
    let shell = find(&t, "CLOSED_SHELL(");
    let line = |i| format!("#{}=MANIFOLD_SOLID_BREP('',#{shell});\n", 100_000 + i);
    let lines: String = (0..20_000).map(line).collect();
    let (a, warnings) = quick_tree(&alone, &more(&t, &lines), 200);
    assert!((2..200).contains(&a.solids.len()), "{}", a.solids.len());
    let last = &warnings.last().unwrap().message;
    let n = 20_001 - a.solids.len();
    assert!(last.starts_with(&format!("{n} solids were left out")), "{last}");
    assert!(warnings.len() < 4, "{:?}", &warnings[..4]);
}

#[test]
fn a_free_form_rod_as_thin_as_the_tolerance_takes_no_time() {
    let alone = alone();
    // The place of a point on its wall is little more than rounding, so an edge seems to
    // jump from one side of the rod to the other at every step.
    let f = Frame::from_zx(Vec3::ZERO, Vec3::Y, Vec3::X);
    let rod = to_nurbs(&cylinder(&f, 1.000001e-7, 7.5)).unwrap();
    let t = text(&rod);
    let clock = Instant::now();
    let import = quick(&alone, &t, 10);
    assert!(import.bodies.len() + import.warnings.len() > 0);
    // Without a limit it was a quarter of a minute.
    assert!(clock.elapsed() < Duration::from_secs(3), "{:?}", clock.elapsed());
}

#[test]
fn a_face_that_has_the_same_seams_twice_is_left_out() {
    // The boundary of a whole ring is its two seams, once in each direction.
    let t = text(&torus(&Frame::WORLD, 3.0, 1.0));
    assert_eq!(read(t.as_bytes()).unwrap().bodies.len(), 1);
    let face = t.lines().find(|l| l.contains("ADVANCED_FACE")).unwrap();
    let bound =
        face.split_once('(').unwrap().1.split_once('(').unwrap().1.split_once(')').unwrap().0;
    let twice = face.replacen(bound, &format!("{bound},{bound}"), 1);
    let import = read(t.replace(face, &twice).as_bytes()).unwrap();
    assert!(import.bodies.is_empty());
    let text = import.warnings[0].to_string();
    assert!(text.contains("uses its seams more than twice"), "{text}");
}
