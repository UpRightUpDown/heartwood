//! Small files that ask for much time or memory.

use heartwood::Body;
use heartwood::math::Vec3;
use heartwood::math::vec::vec3;
use heartwood::primitives::block_between;
use heartwood_step::{Import, read, write};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Counts the memory in use, and the most there was.
struct Counted;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        PEAK.fetch_max(LIVE.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static COUNTED: Counted = Counted;

fn text(b: &Body) -> String {
    let mut out = Vec::new();
    write(&[b], &Default::default(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn more(t: &str, lines: &str) -> String {
    t.replace("ENDSEC;\nEND-ISO", &format!("{lines}ENDSEC;\nEND-ISO"))
}

/// One test at a time, so that each sees its own memory.
static ALONE: Mutex<()> = Mutex::new(());

/// Reads a file, which must take neither long nor more than `megabytes`.
fn quick(t: &str, megabytes: usize) -> Import {
    let _alone = ALONE.lock();
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let clock = Instant::now();
    let import = read(t.as_bytes()).unwrap();
    let took = clock.elapsed();
    let used = (PEAK.load(Relaxed) - before) >> 20;
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert!(used < megabytes, "{used} MB for a file of {} kB", t.len() >> 10);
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
    let import = quick(&more(&t, &lines), 100);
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
    // Lines from the middle of the top face of a block towards its rim. Each is
    // an edge that the face uses twice, one after the other around the middle.
    let n = 8000;
    let t = text(&block_between(vec3(-9.0, -9.0, 0.0), vec3(9.0, 9.0, 1.0)));
    let mut lines = String::from(
        "#5000=CARTESIAN_POINT('',(0.,0.,1.));\n#5001=VERTEX_POINT('',#5000);\n",
    );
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
    let face = t
        .lines()
        .find(|l| l.contains("ADVANCED_FACE") && is_top(&t, l))
        .expect("a top face");
    let with = face.replacen("),#", ",#6001),#", 1);
    let t = more(&t.replace(face, &with), &lines);
    let import = quick(&t, 60);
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
    let import = quick(&zigzag(4000), 100);
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    assert_eq!(import.bodies[0].face_count(), 5 + 4000);
}
