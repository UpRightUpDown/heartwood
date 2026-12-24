//! A search for the input on which a function does worst.
//!
//! An input is a list of numbers. Random draws start many climbs, and a climb
//! changes a number or two and keeps what makes the error larger.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn upto(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
    pub fn sign(&mut self) -> f64 {
        if self.next() & 1 == 0 { 1.0 } else { -1.0 }
    }
    /// A size between two powers of ten, even on a logarithmic scale.
    pub fn size(&mut self, lo: f64, hi: f64) -> f64 {
        10f64.powf(self.range(lo, hi))
    }
    /// A number with a sign, sometimes zero or whole.
    pub fn any(&mut self, lo: f64, hi: f64) -> f64 {
        let x = self.size(lo, hi) * self.sign();
        match self.upto(12) {
            0 => 0.0,
            1 => x.round(),
            _ => x,
        }
    }
    /// A direction, sometimes along an axis or nearly so.
    pub fn dir(&mut self) -> [f64; 3] {
        let mut d = [0; 3].map(|_| self.range(-1.0, 1.0));
        match self.upto(6) {
            0 => {
                let k = self.upto(3);
                d = [0.0; 3];
                d[k] = self.sign();
            }
            1 => {
                let k = self.upto(3);
                let e = self.size(-17.0, -1.0);
                d = d.map(|x| x * e);
                d[k] = 1.0;
            }
            _ => {}
        }
        d
    }
}

/// What was measured on one input.
#[derive(Clone, Debug, Default)]
pub struct Got {
    /// What the search makes larger.
    pub score: f64,
    /// Error as a length, an angle, or whatever the function returns.
    pub abs: f64,
    /// Relative error.
    pub rel: f64,
    /// Whether the promise is broken here.
    pub bad: bool,
    /// How loose a bound is, 1 when it is as tight as can be.
    pub loose: f64,
    pub note: String,
}

#[derive(Default)]
struct Best {
    tried: u64,
    drawn: u64,
    bad_drawn: u64,
    bad: u64,
    top: Option<(Got, Vec<f64>)>,
    abs: Option<(Got, Vec<f64>)>,
    rel: Option<(Got, Vec<f64>)>,
    broken: Option<(Got, Vec<f64>)>,
    loose: Vec<f64>,
}

pub fn hex(x: f64) -> String {
    if x == 0.0 {
        return if x.is_sign_negative() { "-0x0p+0".into() } else { "0x0p+0".into() };
    }
    if !x.is_finite() {
        return format!("{x}");
    }
    let b = x.to_bits();
    let (e, m) = (((b >> 52) & 0x7ff) as i64, b & ((1 << 52) - 1));
    let s = if x < 0.0 { "-" } else { "" };
    let (lead, e) = if e == 0 { (0, -1022) } else { (1, e - 1023) };
    let digits = format!("{m:013x}");
    let digits = digits.trim_end_matches('0');
    let dot = if digits.is_empty() { "" } else { "." };
    format!("{s}0x{lead}{dot}{digits}p{e:+}")
}

pub fn list(g: &[f64]) -> String {
    format!("[{}]", g.iter().map(|&x| hex(x)).collect::<Vec<_>>().join(", "))
}

fn change(r: &mut Rng, g: &mut [f64]) {
    for _ in 0..1 + r.upto(2) {
        let i = r.upto(g.len());
        let x = g[i];
        g[i] = match r.upto(14) {
            0..=4 => x * (1.0 + r.sign() * r.size(-16.0, 0.0)),
            5 => x + r.sign() * r.size(-16.0, 1.0),
            6 => f64::from_bits(x.to_bits().wrapping_add(1 + r.upto(4) as u64)),
            7 => f64::from_bits(x.to_bits().wrapping_sub(1 + r.upto(4) as u64)),
            8 => g[r.upto(g.len())],
            9 => -x,
            10 => [0.0, 1.0, 0.5][r.upto(3)],
            11 => x * 2f64.powi(r.upto(9) as i32 - 4),
            12 => (x * 1024.0).round() / 1024.0,
            _ => x * r.size(-2.0, 2.0),
        };
        if !g[i].is_finite() {
            g[i] = x;
        }
    }
}

/// Seconds for one search, from the command line.
pub static SECONDS: Mutex<f64> = Mutex::new(8.0);
/// Only names that hold this text are run.
pub static ONLY: Mutex<String> = Mutex::new(String::new());

/// Whether inputs are kept to the sizes of ordinary parts: from 0.01 to 1000 mm,
/// within 10 m of the origin, and angles above 1e-3.
pub static PARTS: AtomicBool = AtomicBool::new(false);

pub fn parts() -> bool {
    PARTS.load(Ordering::Relaxed)
}
/// The least and the largest size, and the largest coordinate.
pub fn limits() -> (f64, f64, f64) {
    if parts() { (1e-2, 1e3, 1e4) } else { (1e-6, 1e7, 1e7) }
}

/// Looks for the worst input and prints what it finds.
pub fn climb(
    name: &str,
    draw: impl Fn(&mut Rng) -> Vec<f64> + Sync,
    judge: impl Fn(&[f64]) -> Option<Got> + Sync,
) {
    if !name.contains(ONLY.lock().unwrap().as_str()) {
        return;
    }
    let end = Instant::now() + Duration::from_secs_f64(*SECONDS.lock().unwrap());
    let all = Mutex::new(Best::default());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let judge = |g: &[f64]| {
        let run = std::panic::AssertUnwindSafe(|| judge(g));
        std::panic::catch_unwind(run).unwrap_or_else(|_| {
            let note = "panic".into();
            Some(Got { score: 1e300, abs: f64::NAN, bad: true, note, ..Got::default() })
        })
    };
    let note = |best: &mut Best, got: &Got, g: &[f64], drawn: bool| {
        best.tried += 1;
        best.bad += got.bad as u64;
        if drawn {
            best.drawn += 1;
            best.bad_drawn += got.bad as u64;
            if got.loose > 0.0 && best.loose.len() < 20000 {
                best.loose.push(got.loose);
            }
        }
        let mut keep = |slot: fn(&mut Best) -> &mut Option<(Got, Vec<f64>)>,
                        by: fn(&Got) -> f64| {
            let s = slot(best);
            if s.as_ref().is_none_or(|o| by(got) > by(&o.0)) {
                *s = Some((got.clone(), g.to_vec()));
            }
        };
        keep(|b| &mut b.top, |g| g.score);
        keep(|b| &mut b.abs, |g| g.abs);
        keep(|b| &mut b.rel, |g| g.rel);
        if got.bad {
            keep(|b| &mut b.broken, |g| g.score);
        }
    };
    std::thread::scope(|s| {
        for t in 0..threads {
            let (draw, judge, all, note) = (&draw, &judge, &all, &note);
            s.spawn(move || {
                let mut r = Rng::new(1 + t as u64);
                while Instant::now() < end {
                    // The best of a few draws starts a climb.
                    let mut from: Option<(Got, Vec<f64>)> = None;
                    for _ in 0..24 {
                        let g = draw(&mut r);
                        let Some(got) = judge(&g) else { continue };
                        note(&mut all.lock().unwrap(), &got, &g, true);
                        if from.as_ref().is_none_or(|f| got.score > f.0.score) {
                            from = Some((got, g));
                        }
                        if Instant::now() > end {
                            break;
                        }
                    }
                    let Some((mut top, mut g)) = from else { continue };
                    let mut idle = 0;
                    while idle < 150 && Instant::now() < end && top.score < 1e299 {
                        let mut h = g.clone();
                        change(&mut r, &mut h);
                        idle += 1;
                        let Some(got) = judge(&h) else { continue };
                        note(&mut all.lock().unwrap(), &got, &h, false);
                        if got.score > top.score {
                            (top, g, idle) = (got, h, 0);
                        }
                    }
                }
            });
        }
    });
    let mut b = all.into_inner().unwrap();
    print!(
        "## {name}\n{} inputs, {} drawn; broken {} ({} of the drawn)",
        b.tried, b.drawn, b.bad, b.bad_drawn
    );
    if !b.loose.is_empty() {
        b.loose.sort_by(f64::total_cmp);
        let at = |k: f64| b.loose[((b.loose.len() - 1) as f64 * k) as usize];
        print!("; looseness median {:.3}, 90% {:.3}, most {:.3e}", at(0.5), at(0.9), at(1.0));
    }
    println!();
    for (what, x) in [("score", &b.top), ("abs", &b.abs), ("rel", &b.rel), ("broken", &b.broken)] {
        if let Some((g, i)) = x {
            println!(
                "  {what}: score {:.3e} abs {:.3e} rel {:.3e} {}\n    {}",
                g.score,
                g.abs,
                g.rel,
                g.note,
                list(i)
            );
        }
    }
}

/// Says in the output that this input is one of a kind that is known to matter.
pub fn show(name: &str, text: String) {
    if name.contains(ONLY.lock().unwrap().as_str()) {
        println!("## {name}\n  {text}");
    }
}
