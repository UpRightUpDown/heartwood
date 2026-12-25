//! A small sampling profiler for Windows: where one case spends its time.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn OpenThread(access: u32, inherit: i32, id: u32) -> *mut c_void;
    fn SuspendThread(h: *mut c_void) -> u32;
    fn ResumeThread(h: *mut c_void) -> u32;
    fn GetThreadContext(h: *mut c_void, c: *mut Context) -> i32;
}

/// `CONTEXT` of x86-64, of which only the flags and `Rip` matter here.
#[repr(C, align(16))]
struct Context {
    bytes: [u8; 1232],
}

/// Runs `op` over and over for a while and prints the lines it was seen at.
pub fn run<I, O>(name: &str, mut setup: impl FnMut() -> I, mut op: impl FnMut(I) -> O) {
    static IN: AtomicBool = AtomicBool::new(false);
    static DONE: AtomicBool = AtomicBool::new(false);
    DONE.store(false, Relaxed);
    let id = unsafe { GetCurrentThreadId() };
    let sampler = std::thread::spawn(move || {
        let h = unsafe { OpenThread(0x0002 | 0x0008 | 0x0040, 0, id) };
        assert!(!h.is_null());
        let mut hits: HashMap<u64, u32> = HashMap::new();
        let mut x = 7u32;
        while !DONE.load(Relaxed) {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            let wait = Duration::from_nanos(20_000 + (x >> 18) as u64);
            let t = Instant::now();
            while t.elapsed() < wait {
                std::hint::spin_loop();
            }
            if !IN.load(Relaxed) {
                continue;
            }
            let mut c = Context { bytes: [0; 1232] };
            // CONTEXT_AMD64 | CONTEXT_CONTROL
            c.bytes[48..52].copy_from_slice(&0x0010_0001u32.to_le_bytes());
            unsafe {
                SuspendThread(h);
                let ok = GetThreadContext(h, &mut c);
                ResumeThread(h);
                if ok != 0 && IN.load(Relaxed) {
                    let rip = u64::from_le_bytes(c.bytes[0xF8..0x100].try_into().unwrap());
                    *hits.entry(rip).or_default() += 1;
                }
            }
        }
        hits
    });
    let start = Instant::now();
    let (mut n, mut spent) = (0, Duration::ZERO);
    while start.elapsed().as_secs_f64() < 6.0 {
        let input = setup();
        IN.store(true, Relaxed);
        let t = Instant::now();
        let out = op(input);
        spent += t.elapsed();
        IN.store(false, Relaxed);
        drop(out);
        n += 1;
    }
    DONE.store(true, Relaxed);
    let hits = sampler.join().unwrap();
    let total: u32 = hits.values().sum();
    println!(
        "{name}: {n} runs, {:.2} us each, {total} samples",
        spent.as_secs_f64() * 1e6 / n as f64
    );
    let (mut lines, mut funs): (HashMap<String, u32>, HashMap<String, u32>) = Default::default();
    for (ip, k) in hits {
        let mut frames: Vec<(String, String)> = Vec::new();
        backtrace::resolve(ip as *mut c_void, |s| {
            let f = s.name().map_or("?".into(), |n| format!("{n:#}"));
            let l = s.filename().map_or("?".into(), |p| {
                let p = p.to_string_lossy().replace('\\', "/");
                let p = p.rsplit("src/").next().unwrap().to_string();
                format!("{p}:{}", s.lineno().unwrap_or(0))
            });
            frames.push((f, l));
        });
        let outer = frames.last().map_or("?".into(), |f| f.0.clone());
        *funs.entry(outer).or_default() += k;
        let l = frames.iter().map(|f| f.1.as_str()).take(4).collect::<Vec<_>>().join(" < ");
        *lines.entry(l).or_default() += k;
    }
    for (title, map, m) in [("functions", funs, 45), ("lines", lines, 40)] {
        println!("-- {title}");
        let mut v: Vec<_> = map.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        for (k, c) in v.iter().take(m) {
            println!("{:>6.1}%  {k}", 100.0 * *c as f64 / total as f64);
        }
    }
}
