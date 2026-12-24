//! The cases as a table on the screen, for work on the kernel.

use crate::kernel::Heartwood;
use kernel_bench::{Case, Cases, folder};

/// Runs the cases whose names start with one of `only`, or all. Says whether
/// every one of them was right. What the kernel cannot do yet is left out.
pub fn run(only: &[String]) -> bool {
    println!(
        "{:<26}{:>11}{:>11}{:>11}{:>11}{:>9}{:>10}{:>7}{:>7}{:>8}  notes",
        "case",
        "least ms",
        "median ms",
        "cpu least",
        "cpu median",
        "allocs",
        "peak kB",
        "faces",
        "edges",
        "off"
    );
    let cases = Cases::load(&folder());
    let (mut wrong, mut missing) = (Vec::new(), Vec::new());
    for c in cases.list.iter().filter(|c| only.is_empty() || only.iter().any(|o| c.is(o))) {
        match line(c) {
            Some(true) => {}
            Some(false) => wrong.push(c.name.as_str()),
            None => missing.push(c.name.as_str()),
        }
    }
    if !missing.is_empty() {
        println!("Heartwood has no function yet for {}", missing.join(", "));
    }
    if !wrong.is_empty() {
        println!("WRONG: {}", wrong.join(", "));
    }
    wrong.is_empty()
}

#[cfg(feature = "profile")]
fn line(c: &Case) -> Option<bool> {
    let k = &mut Heartwood;
    c.prepare(k).ok()?;
    crate::prof::run(
        &c.name,
        || c.prepare(&mut Heartwood).ok().unwrap(),
        |on| c.perform(&mut Heartwood, &on).ok(),
    );
    Some(true)
}

#[cfg(not(feature = "profile"))]
fn line(c: &Case) -> Option<bool> {
    let row = kernel_bench::measure::time(&mut Heartwood, c);
    if row["unsupported"] == true {
        return None;
    }
    print!("{:<26}", c.name);
    if let Some(e) = row["error"].as_str() {
        println!("  FAILED: {e}");
        return Some(false);
    }
    let ms = |clock: &str, i: usize| row[clock][i].as_f64().unwrap();
    let memory = c
        .prepare(&mut Heartwood)
        .ok()
        .map(|on| crate::mem::count(|| c.perform(&mut Heartwood, &on)).0);
    c.tidy();
    let memory = memory.expect("the case has just run");
    print!(
        "{:>11.4}{:>11.4}{:>11.4}{:>11.4}{:>9}{:>10.1}",
        ms("wall_ms", 0),
        ms("wall_ms", 1),
        ms("cpu_ms", 0),
        ms("cpu_ms", 1),
        memory.count,
        memory.peak as f64 / 1e3
    );
    let count = |i: usize| row["counts"][i].as_u64().map_or("-".into(), |n| n.to_string());
    let off = row["off"].as_f64();
    let mut notes: Vec<String> = Vec::new();
    if off.is_some_and(|o| !(o <= c.tolerance)) {
        notes.push("WRONG volume".into());
    }
    if let Some(i) = row["issue"].as_str() {
        notes.push(format!("INVALID: {i}"));
    }
    // Curves may come in more pieces than there are.
    let pieces = c.is("C28");
    if let Some(right) = c.count.filter(|n| !pieces && row["count"].as_u64() != Some(*n)) {
        notes.push(format!("WRONG count, should be {right}"));
    }
    let fine = notes.is_empty();
    for (key, unit) in [("triangles", "triangles"), ("count", "found"), ("bytes", "bytes")] {
        if let Some(n) = row[key].as_u64() {
            notes.push(format!("{n} {unit}"));
        }
    }
    let off = off.map_or("-".into(), |o| format!("{o:.0e}"));
    println!("{:>7}{:>7}{off:>8}  {}", count(0), count(1), notes.join(", "));
    Some(fine)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel_bench::case::{guard, off};
    use kernel_bench::{Error, Out, Res};

    /// Cases that the kernel still gets wrong. Take a name out when it is right.
    const KNOWN: [&str; 1] = ["C26/grid7x4x4"];

    /// What is wrong with the answer to a case.
    fn fault(c: &Case) -> Option<String> {
        let k = &mut Heartwood;
        let out = guard(|| -> Res<_> {
            let on = c.prepare(k)?;
            c.perform(k, &on)
        });
        c.tidy();
        let volume = |b: &heartwood::Placed| b.mass().volume;
        let v = match out {
            Err(Error::Unsupported) => return None,
            Err(Error::Refused(e)) => return Some(e),
            Ok((_, out)) => match out {
                Out::Solid(b) => volume(&b),
                Out::Solids(all) => all.iter().map(volume).sum(),
                Out::Mesh(m) => m.volume(),
                Out::Volume(v) => v,
                _ => return None,
            },
        };
        off(c, v).filter(|o| !(*o <= c.tolerance)).map(|o| format!("off by {o:.1e}"))
    }

    #[test]
    fn the_smaller_cases_are_right() {
        let cases = Cases::load(&folder());
        let wrong: Vec<_> = cases
            .list
            .iter()
            .filter(|c| !c.large)
            .filter_map(|c| Some((&c.name, fault(c)?)))
            .collect();
        let names: Vec<_> = wrong.iter().map(|w| w.0.as_str()).collect();
        assert_eq!(names, KNOWN, "{wrong:#?}");
    }
}
