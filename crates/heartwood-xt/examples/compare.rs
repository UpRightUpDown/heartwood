//! Reads many Parasolid files and says how many solids come out, which bodies were
//! left out and why, and how the solids compare with those of a STEP file of the
//! same model.
//!
//! `cargo run --release -p heartwood-xt --example compare [-v] list.txt`
//!
//! Each line of the list is the path of a Parasolid file, and after a tab that of
//! its STEP file if there is one.

use heartwood::Body;
use heartwood::mass::mass;
use heartwood::math::Point;
use heartwood::topo::check;
use heartwood_step::Assembly;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// The number of faces when neighbours on one surface count as one. SolidWorks
/// cuts every closed face in two when it writes STEP, but not for Parasolid.
fn faces(b: &Body) -> usize {
    let mut up: Vec<usize> = (0..b.face_count()).collect();
    fn find(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut sides: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    let list: Vec<_> = b.faces().collect();
    for (i, (_, f)) in list.iter().enumerate() {
        for fin in f.fins() {
            sides.entry(fin.edge.0).or_default().push(i);
        }
    }
    let mut count = list.len();
    for s in sides.values() {
        let [i, j] = s[..] else { continue };
        if s.iter().any(|&i| list[i].1.surface.free().is_some()) {
            continue;
        }
        let region = b.face_bbox(list[i].0).union(b.face_bbox(list[j].0));
        let one = list[i].1.surface.coincides(&list[j].1.surface, &region, 1e-6);
        let (i, j) = (find(&mut up, i), find(&mut up, j));
        if one.is_some() && i != j {
            up[i] = j;
            count -= 1;
        }
    }
    count
}

/// One solid in its place.
#[derive(Clone, Copy, Debug)]
struct Seen {
    volume: f64,
    area: f64,
    centre: Point,
    faces: usize,
}

fn seen(a: &Assembly) -> Vec<Seen> {
    let whole = a.solids.iter().map(|s| (mass(&s.body), faces(&s.body)));
    let whole: Vec<_> = whole.collect();
    let place = |p: heartwood_step::Placed| {
        let (m, faces) = whole[p.solid];
        let k = p.motion.scale;
        let centre = p.motion.point(m.centroid);
        Seen { volume: m.volume * k * k * k, area: m.area * k * k, centre, faces }
    };
    a.placed().into_iter().map(place).collect()
}

impl Seen {
    /// The largest difference in size and place, relative to the size.
    fn off(&self, o: &Seen) -> f64 {
        let far = |a: f64, b: f64| (a - b).abs() / b.abs().max(1e-9);
        let centre = self.centre.dist(o.centre) / o.area.max(1e-9).sqrt();
        far(self.volume, o.volume).max(far(self.area, o.area)).max(centre)
    }
}

/// How many solids are in both lists, and what is odd about the others.
fn pair(ours: &[Seen], theirs: &[Seen]) -> (usize, Vec<String>) {
    let mut left: Vec<&Seen> = theirs.iter().collect();
    let (mut same, mut odd) = (0, Vec::new());
    for a in ours {
        let near = |b: &&&Seen| a.off(b) + if a.faces == b.faces { 0.0 } else { 1e-7 };
        let best = left.iter().enumerate().min_by(|x, y| near(&x.1).total_cmp(&near(&y.1)));
        let Some((i, b)) = best.map(|(i, b)| (i, *b)) else { break };
        let off = a.off(b);
        if off < 1e-6 && a.faces == b.faces {
            same += 1;
            left.remove(i);
        } else if off < 1e-2 {
            odd.push(format!(
                "a solid is off by {off:.1e}, with {} and {} faces",
                a.faces, b.faces
            ));
            left.remove(i);
        } else {
            odd.push(format!("a solid of {:.6e} mm3 has no partner", a.volume));
        }
    }
    if !left.is_empty() {
        odd.push(format!("{} solids are only in the STEP file", left.len()));
    }
    (same, odd)
}

#[derive(Default)]
struct Total {
    files: usize,
    parsed: usize,
    whole: usize,
    bodies: usize,
    solids: usize,
    valid: usize,
    twins: usize,
    same: usize,
    /// Solids that are equal to one of the STEP file, of all in such files.
    pairs: usize,
    placed: usize,
    bytes: usize,
    times: Vec<(f64, String)>,
    why: BTreeMap<String, usize>,
    lines: Vec<(usize, String)>,
}

/// A message without its numbers, so that equal ones count together.
fn general(m: &str) -> String {
    let mut out = String::new();
    for c in m.chars() {
        match c {
            '0'..='9' if out.ends_with('#') => {}
            '0'..='9' => out.push('#'),
            c => out.push(c),
        }
    }
    out
}

fn one(i: usize, line: &str, total: &Mutex<Total>) {
    let (path, twin) = match line.split_once('\t') {
        Some((a, b)) => (a, Some(b)),
        None => (line, None),
    };
    let Ok(data) = std::fs::read(path) else {
        println!("cannot open {path}");
        return;
    };
    let clock = Instant::now();
    let got = heartwood_xt::read(&data);
    let time = clock.elapsed().as_secs_f64() * 1e3;
    let mut t = Total { files: 1, bytes: data.len(), ..Total::default() };
    t.times.push((time, path.into()));
    let mut say = |m: String| t.lines.push((i, format!("{path}: {m}")));
    match got {
        Err(e) => {
            say(format!("REFUSED {e}"));
            *t.why.entry(format!("file: {}", general(&e.message))).or_default() += 1;
        }
        Ok(x) => {
            t.parsed = 1;
            t.bodies = x.bodies;
            t.solids = x.assembly.solids.len();
            t.whole = (x.bodies == x.assembly.solids.len() && x.is_well()) as usize;
            for s in &x.assembly.solids {
                t.valid += check(&s.body, s.tolerance.max(1e-6)).is_ok() as usize;
            }
            for w in &x.warnings {
                say(format!("{w}"));
                let node = w.node.as_ref().map_or("", |n| &n.kind[..]);
                *t.why
                    .entry(format!("{:?} {node}: {}", w.kind, general(&w.message)))
                    .or_default() += 1;
            }
            if let Some(twin) = twin {
                t.twins = 1;
                let step = std::fs::read(twin).unwrap_or_default();
                match heartwood_step::read_assembly(&step, &Default::default()) {
                    Err(e) => say(format!("TWIN cannot be read: {e}")),
                    Ok((a, warnings)) => {
                        let (ours, theirs) = (seen(&x.assembly), seen(&a));
                        let (same, odd) = pair(&ours, &theirs);
                        (t.pairs, t.placed) = (same, ours.len());
                        t.same = (odd.is_empty() && same > 0) as usize;
                        for m in odd {
                            say(format!("TWIN {m}"));
                        }
                        for w in warnings {
                            say(format!("TWIN STEP file: {w}"));
                        }
                    }
                }
            }
        }
    }
    let mut all = total.lock().unwrap();
    all.files += t.files;
    all.bytes += t.bytes;
    all.parsed += t.parsed;
    all.whole += t.whole;
    all.bodies += t.bodies;
    all.solids += t.solids;
    all.valid += t.valid;
    all.twins += t.twins;
    all.same += t.same;
    all.pairs += t.pairs;
    all.placed += t.placed;
    all.times.extend(t.times);
    all.lines.extend(t.lines);
    for (k, n) in t.why {
        *all.why.entry(k).or_default() += n;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let verbose = args.iter().any(|a| a == "-v");
    let list = args.iter().find(|a| *a != "-v").expect("the path of a list");
    let list = std::fs::read_to_string(list).expect("a list of paths");
    let lines: Vec<&str> = list.lines().filter(|l| !l.is_empty()).collect();
    let total = Mutex::new(Total::default());
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            s.spawn(|| {
                while let Some(line) = lines.get(next.fetch_add(1, Ordering::Relaxed)) {
                    one(next.load(Ordering::Relaxed), line, &total);
                }
            });
        }
    });
    let mut t = total.into_inner().unwrap();
    if verbose {
        t.lines.sort();
        t.lines.iter().for_each(|l| println!("{}", l.1));
    }
    t.times.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("files {}, parsed {}, read whole {}", t.files, t.parsed, t.whole);
    println!("bodies {}, solids {}, valid {}", t.bodies, t.solids, t.valid);
    println!("with a STEP file {}, equal to it {}", t.twins, t.same);
    println!(
        "solids in places of files with a STEP file {}, equal to one there {}",
        t.placed, t.pairs
    );
    let sum: f64 = t.times.iter().map(|x| x.0).sum();
    let middle = t.times.get(t.times.len() / 2).map_or(0.0, |x| x.0);
    println!("time: {sum:.0} ms for {} kB, median {middle:.2} ms", t.bytes / 1024);
    for (ms, path) in t.times.iter().take(4) {
        println!("  {ms:8.1} ms {path}");
    }
    let mut why: Vec<_> = t.why.into_iter().collect();
    why.sort_by_key(|w| std::cmp::Reverse(w.1));
    for (m, n) in why.iter().take(40) {
        println!("{n:6}  {m}");
    }
}
