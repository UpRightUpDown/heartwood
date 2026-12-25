//! Time and memory of one case.

use crate::case::{Case, Out, guard, off, off_lines};
use crate::kernel::{Error, Frame, Kernel, Res, Shape, Vec3};
use crate::{clock, memory};
use serde_json::{Value, json};
use std::cell::Cell;
use std::time::{Duration, Instant};

/// Milliseconds of several runs: by the clock on the wall, and of the processor
/// in all threads.
#[derive(Default)]
pub struct Times {
    pub wall: Vec<f64>,
    pub cpu: Vec<f64>,
}

thread_local! {
    /// What [`aside`] took since the last start of a clock.
    static ASIDE: Cell<(Duration, f64)> = const { Cell::new((Duration::ZERO, 0.0)) };
}

/// Runs something in the middle of a kernel's function that must not count,
/// since only this program needs it: finding an edge by a point, or copying
/// solids that the kernel wants to have for itself.
pub fn aside<T>(work: impl FnOnce() -> T) -> T {
    let (t, c) = (Instant::now(), clock::now());
    let out = work();
    let (wall, cpu) = ASIDE.get();
    ASIDE.set((wall + t.elapsed(), cpu + clock::since(c)));
    out
}

impl Times {
    pub fn add<T>(&mut self, op: impl FnOnce() -> T) -> T {
        ASIDE.set((Duration::ZERO, 0.0));
        let (t, c) = (Instant::now(), clock::now());
        let out = op();
        let (cpu, wall) = (clock::since(c), t.elapsed());
        let (not_wall, not_cpu) = ASIDE.get();
        self.cpu.push(cpu - not_cpu);
        self.wall.push((wall - not_wall).as_secs_f64() * 1e3);
        out
    }

    /// The least and the median of both.
    pub fn row(&self) -> Value {
        let both = |v: &[f64]| {
            let mut v = v.to_vec();
            v.sort_by(f64::total_cmp);
            let mid = v.len() / 2;
            [v[0], if v.len() % 2 == 1 { v[mid] } else { (v[mid - 1] + v[mid]) / 2.0 }]
        };
        json!({"n": self.wall.len(), "wall_ms": both(&self.wall), "cpu_ms": both(&self.cpu)})
    }
}

fn setting(name: &str, or: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or)
}

/// Runs a case again and again on new solids. The first run is dropped, unless
/// it takes more than 20 s. Then it stays the only one. Calls `ready` once the
/// first solids are made.
fn repeat<K: Kernel>(k: &mut K, c: &Case, ready: impl Fn()) -> Res<(Times, Value)> {
    let budget = setting("BENCH_SECONDS", 1.5);
    let mut facts = None;
    let mut times = Times::default();
    let mut least = 5;
    let mut start = Instant::now();
    loop {
        let on = c.prepare(k)?;
        if facts.is_none() {
            ready();
        }
        let (between, out) = times.add(|| c.perform(k, &on))?;
        let last = times.wall[times.wall.len() - 1];
        if facts.is_none() {
            facts = Some(describe(k, c, &out)?);
            if last <= 20e3 {
                times = Times::default();
                least = match last {
                    // One long run is enough for a quick look.
                    _ if budget < 1.0 && last > 500.0 => 1,
                    _ if last > 3e3 => 3,
                    _ => 5,
                };
            }
            start = Instant::now();
        }
        drop((out, between, on));
        k.reset();
        let (n, spent) = (times.wall.len(), start.elapsed().as_secs_f64());
        let single = n == 1 && last > 20e3;
        if single || n >= 200 || (n >= least && spent > budget) || (n >= 1 && spent > 60.0) {
            return Ok((times, facts.unwrap()));
        }
    }
}

fn optional<T>(r: Res<T>) -> Res<Option<T>> {
    match r {
        Err(Error::Unsupported) => Ok(None),
        r => r.map(Some),
    }
}

/// What came out, and whether it is right.
fn describe<K: Kernel>(k: &mut K, c: &Case, out: &Out<K::Solid>) -> Res<Value> {
    let volume = |v: Option<f64>| {
        let v = v.filter(|v| !v.is_nan());
        json!({"volume": v, "off": v.and_then(|v| off(c, v))})
    };
    Ok(match out {
        Out::Solid(s) => {
            let mut row = volume(optional(k.volume(s))?);
            row["issue"] = match optional(guard(|| k.check(s))) {
                Ok(found) => json!(found.flatten()),
                Err(e) => json!(format!("the check gave up: {e:?}")),
            };
            if let Some(n) = k.counts(s) {
                row["counts"] = json!(n);
            }
            row
        }
        Out::Solids(all) => volume(optional(all.iter().map(|s| k.volume(s)).sum::<Res<f64>>())?),
        Out::Mesh(m) => {
            let mut row = volume(Some(m.volume()));
            row["triangles"] = json!(m.triangles.len());
            row
        }
        Out::Volume(v) => volume(Some(*v)),
        Out::Area(v, broken) => {
            let mut row = volume(Some(*v));
            row["issue"] = json!(broken);
            row
        }
        Out::Lines(l) => json!({"volume": l[0], "hidden": l[1], "off": off_lines(c, *l)}),
        Out::Count(n) => json!({"count": n, "count_right": c.count}),
        Out::Bytes(n) => json!({"bytes": n}),
        Out::Curves(all) => {
            let far = |p: &[Vec3]| (0..3).map(|i| (p[1][i] - p[0][i]).powi(2)).sum::<f64>().sqrt();
            let mut row = volume(Some(all.iter().flat_map(|c| c.windows(2)).map(far).sum()));
            row["count"] = json!(all.len());
            row["count_right"] = json!(c.count);
            row
        }
    })
}

fn failure(name: &str, e: Error) -> Value {
    match e {
        Error::Unsupported => json!({"case": name, "unsupported": true}),
        Error::Refused(e) => {
            json!({"case": name, "error": e.chars().take(300).collect::<String>()})
        }
    }
}

/// The time of a case, and whether its answer is right. Calls `ready` when the
/// solids are made and the case itself begins.
pub fn time<K: Kernel>(k: &mut K, c: &Case, ready: impl Fn()) -> Value {
    let row = guard(|| repeat(k, c, ready));
    c.tidy();
    match row {
        Err(e) => failure(&c.name, e),
        Ok((times, facts)) => {
            let mut row = json!({"case": c.name, "tolerance": c.tolerance});
            for more in [times.row(), facts] {
                row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            }
            row
        }
    }
}

/// Seconds in which [`growth`] should be done.
fn patience() -> f64 {
    (4.0 * setting("BENCH_SECONDS", 1.5)).max(2.0)
}

/// Bytes that each call adds to what the program holds, and the number of calls.
/// Kernels that keep all solids in one array take memory in large steps, so a few
/// calls would say little: there are 100, or as many as fit into the time, but 10 as
/// long as that does not take five times as long.
fn growth(mut add: impl FnMut() -> Res<()>) -> Res<(usize, usize)> {
    let (from, start, mut n) = (memory::held(), Instant::now(), 0);
    loop {
        add()?;
        n += 1;
        let spent = start.elapsed().as_secs_f64() / patience();
        if n >= 100 || (n >= 10 && spent > 1.0) || spent > 5.0 {
            return Ok((memory::held().saturating_sub(from) / n, n));
        }
    }
}

/// Three numbers for one case. The first is the growth of the process at its peak
/// during the first run. The second is what each further result adds while the
/// solids that it came from are still there, which is little for a kernel whose
/// results share faces with them. The third is what a result takes on its own,
/// once those solids are gone.
pub fn memory<K: Kernel>(k: &mut K, c: &Case) -> Value {
    let row = guard(|| {
        // What a kernel sets up once does not belong to the case.
        let at = Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] };
        let _ = guard(|| {
            let a = k.make(&Shape::Block { at, size: [3.0, 3.0, 1.0] })?;
            let b = k.make(&Shape::Cylinder { at, r: 1.0, h: 2.0 })?;
            let s = k.cut(&a, &b)?;
            k.volume(&s)
        });
        let begin = Instant::now();
        let on = c.prepare(k)?;
        let (peak, first) = memory::peak(|| c.perform(k, &on));
        let mut all = vec![first?];
        let once = begin.elapsed();
        let (kept, held) = growth(|| {
            all.push(c.perform(k, &on)?);
            Ok(())
        })?;
        drop((all, on));
        // Where one run takes longer than the time for all of them, this is left out.
        let mut all = vec![];
        let alone = if once.as_secs_f64() > patience() {
            None
        } else {
            let (each, _) = growth(|| {
                let on = c.prepare(k)?;
                all.push(c.perform(k, &on)?);
                Ok(())
            })?;
            Some(each)
        };
        Ok(json!({
            "case": c.name, "peak_bytes": peak, "kept_bytes": kept, "held": held, "alone_bytes": alone
        }))
    });
    c.tidy();
    row.unwrap_or_else(|e| failure(&c.name, e))
}
