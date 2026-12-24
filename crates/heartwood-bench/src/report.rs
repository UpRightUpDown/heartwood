//! Timing and results.

use crate::mem::{Memory, count};
use heartwood::boolean::BooleanError;
use heartwood::mass::volume;
use heartwood::topo::{Body, check};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Instant;

/// Times of repeated runs in milliseconds.
pub struct Times {
    pub min: f64,
    pub median: f64,
    pub n: usize,
    pub mem: Memory,
}

/// Times `op` on fresh input. The first run is a warm-up and is dropped.
pub fn measure<I, O>(mut setup: impl FnMut() -> I, mut op: impl FnMut(I) -> O) -> (Times, O) {
    let input = setup();
    let (mem, mut out) = count(|| op(input));
    let mut times: Vec<f64> = Vec::new();
    let start = Instant::now();
    while times.len() < 5 || (start.elapsed().as_secs_f64() < 0.4 && times.len() < 2000) {
        if start.elapsed().as_secs_f64() > 20.0 && !times.is_empty() {
            break;
        }
        let input = setup();
        let t = Instant::now();
        let next = op(input);
        times.push(t.elapsed().as_secs_f64() * 1e3);
        out = next;
    }
    times.sort_by(f64::total_cmp);
    (Times { min: times[0], median: times[times.len() / 2], n: times.len(), mem }, out)
}

pub struct Report {
    pub rows: Vec<Value>,
    filter: Vec<String>,
}

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../bench/baselines")
}

impl Report {
    pub fn new(filter: &[String]) -> Report {
        println!(
            "{:<30}{:>12}{:>12}{:>9}{:>9}{:>7}{:>7}{:>11}  notes",
            "case", "min ms", "median ms", "allocs", "peak kB", "faces", "edges", "volume off"
        );
        Report { rows: Vec::new(), filter: filter.to_vec() }
    }

    /// Whether a case was asked for: `C4` selects `C4/N10/seq`, too.
    pub fn wants(&self, case: &str) -> bool {
        self.filter.is_empty()
            || self.filter.iter().any(|f| case == f || case.starts_with(&format!("{f}/")))
    }

    pub fn body<I>(
        &mut self,
        case: &str,
        exact: Option<f64>,
        setup: impl FnMut() -> I,
        op: impl FnMut(I) -> Result<Body, BooleanError>,
    ) -> Option<Body> {
        if !self.wants(case) {
            return None;
        }
        #[cfg(feature = "profile")]
        {
            crate::prof::run(case, setup, op);
            None
        }
        #[cfg(not(feature = "profile"))]
        {
            let (t, out) = measure(setup, op);
            let mut row = json!({"case": case, "kernel": "heartwood", "mode": "default",
            "ms_min": t.min, "ms_median": t.median, "n": t.n, "allocations": t.mem.count, "peak_bytes": t.mem.peak, "kept_bytes": t.mem.kept, "error": null});
            let line = format!(
                "{case:<30}{:>12.4}{:>12.4}{:>9}{:>9.1}",
                t.min,
                t.median,
                t.mem.count,
                t.mem.peak as f64 / 1e3
            );
            match &out {
                Err(e) => {
                    println!("{line}  FAILED: {e}");
                    row["error"] = json!(e.to_string());
                }
                Ok(b) => {
                    let v = volume(b);
                    let off = exact.map(|x| (v / x - 1.0).abs());
                    let bad = check(b, 1e-6).err().map(|e| e.to_string());
                    println!(
                        "{line}{:>7}{:>7}{:>11}  {}",
                        b.face_count(),
                        b.edge_count(),
                        off.map_or("-".into(), |o| format!("{o:.0e}")),
                        bad.as_deref().unwrap_or(if off.is_some_and(|o| o > 1e-6) {
                            "WRONG"
                        } else {
                            ""
                        })
                    );
                    row["volume"] = json!(v);
                    row["faces"] = json!(b.face_count());
                    row["edges"] = json!(b.edge_count());
                    row["vertices"] = json!(b.vertex_count());
                    row["valid"] = json!(bad.is_none());
                    row["rel_volume_error"] = json!(off);
                }
            }
            self.rows.push(row);
            out.ok()
        }
    }

    pub fn save(&self) {
        if !self.filter.is_empty() {
            return;
        }
        let path = root().join("results/heartwood.json");
        let text = serde_json::to_string_pretty(&self.rows).unwrap();
        if let Err(e) = std::fs::write(&path, text) {
            eprintln!("could not write {}: {e}", path.display());
        }
    }
}
