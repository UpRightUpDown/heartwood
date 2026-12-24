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
use heartwood::math::{Point, Vec3};
use heartwood::topo::check;
use heartwood_step::Assembly;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// Volume, area, centre of mass and faces of all placed solids together.
#[derive(Clone, Copy, Default, Debug)]
struct Sum {
    volume: f64,
    area: f64,
    moment: Vec3,
    faces: usize,
    solids: usize,
}

fn sum(a: &Assembly) -> Sum {
    let mut s = Sum::default();
    for p in a.placed() {
        let body: Body = a.body(&p);
        let m = mass(&body);
        s.volume += m.volume;
        s.area += m.area;
        s.moment = s.moment + m.centroid * m.volume;
        s.faces += body.face_count();
        s.solids += 1;
    }
    s
}

impl Sum {
    fn centre(&self) -> Point {
        self.moment / self.volume
    }
    fn differs(&self, o: &Sum) -> Option<String> {
        let far = |a: f64, b: f64| (a - b).abs() / b.abs().max(1e-9);
        let size = self.area.sqrt();
        let mut out = Vec::new();
        if self.solids != o.solids {
            out.push(format!("solids {} and {}", self.solids, o.solids));
        }
        if self.faces != o.faces {
            out.push(format!("faces {} and {}", self.faces, o.faces));
        }
        for (name, d) in [
            ("volume", far(self.volume, o.volume)),
            ("area", far(self.area, o.area)),
            ("centre", self.centre().dist(o.centre()) / size),
        ] {
            if !(d < 1e-6) {
                out.push(format!("{name} by {d:.1e}"));
            }
        }
        (!out.is_empty()).then(|| out.join(", "))
    }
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
                        let (ours, theirs) = (sum(&x.assembly), sum(&a));
                        match ours.differs(&theirs) {
                            None => t.same = 1,
                            Some(d) => say(format!(
                                "TWIN differs: {d} ({} warnings about the STEP file{})",
                                warnings.len(),
                                warnings.first().map_or(String::new(), |w| format!(", first: {w}"))
                            )),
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
    let sum: f64 = t.times.iter().map(|x| x.0).sum();
    let middle = t.times.get(t.times.len() / 2).map_or(0.0, |x| x.0);
    println!("time: {sum:.0} ms for {} kB, median {middle:.2} ms", t.bytes / 1024);
    for (ms, path) in t.times.iter().take(4) {
        println!("  {ms:8.1} ms {path}");
    }
    let mut why: Vec<_> = t.why.into_iter().collect();
    why.sort_by(|a, b| b.1.cmp(&a.1));
    for (m, n) in why.iter().take(40) {
        println!("{n:6}  {m}");
    }
}
