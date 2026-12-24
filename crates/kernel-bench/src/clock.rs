//! Processor time of all threads of this process.

#[cfg(windows)]
mod system {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn QueryProcessCycleTime(process: *mut c_void, cycles: *mut u64) -> i32;
    }

    /// Cycles of all threads, which count at a constant rate.
    pub fn now() -> u64 {
        let mut n = 0;
        // SAFETY: the handle stands for this process, and `n` outlives the call.
        unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n) };
        n
    }

    /// Cycles in a millisecond, measured once against the clock.
    pub fn rate() -> f64 {
        static RATE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
        *RATE.get_or_init(|| {
            // A pause of the thread makes the count look slow, so the best of many
            // counts. They are short, as a busy machine leaves no long stretch
            // without a pause.
            let once = |_| {
                let (t, c) = (std::time::Instant::now(), now());
                while t.elapsed().as_micros() < 200 {}
                (now() - c) as f64 / (t.elapsed().as_secs_f64() * 1e3)
            };
            (0..300).map(once).fold(0.0, f64::max)
        })
    }
}

#[cfg(unix)]
mod system {
    #[repr(C)]
    struct Time {
        seconds: i64,
        nanos: i64,
    }

    unsafe extern "C" {
        fn clock_gettime(clock: i32, time: *mut Time) -> i32;
    }

    /// Nanoseconds of all threads.
    pub fn now() -> u64 {
        // CLOCK_PROCESS_CPUTIME_ID
        const PROCESS: i32 = if cfg!(target_os = "macos") { 12 } else { 2 };
        let mut t = Time { seconds: 0, nanos: 0 };
        // SAFETY: `t` has the layout of `timespec` on 64-bit systems.
        unsafe { clock_gettime(PROCESS, &mut t) };
        t.seconds as u64 * 1_000_000_000 + t.nanos as u64
    }
    pub fn rate() -> f64 {
        1e6
    }
}

/// WebAssembly has one thread and no clock for the processor, so this is the time
/// on the wall.
#[cfg(target_family = "wasm")]
mod system {
    use std::sync::OnceLock;
    use std::time::Instant;

    /// Nanoseconds since the first call.
    pub fn now() -> u64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_nanos() as u64
    }
    pub fn rate() -> f64 {
        1e6
    }
}

pub fn now() -> u64 {
    system::now()
}

/// Milliseconds since `start`.
pub fn since(start: u64) -> f64 {
    (system::now() - start) as f64 / system::rate()
}

/// Lets one thread and then three compute, and says how much of their time the
/// clock saw while they were still running.
pub fn test() -> String {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    system::rate();
    let seen = |threads: usize, ms: u64| {
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    while !stop.load(Relaxed) {
                        std::hint::spin_loop();
                    }
                });
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            let start = (std::time::Instant::now(), now());
            std::thread::sleep(std::time::Duration::from_millis(ms));
            let out = since(start.1) / (start.0.elapsed().as_secs_f64() * 1e3);
            stop.store(true, Relaxed);
            out
        })
    };
    let [a, b, c] = [(1, 1), (1, 50), (3, 50)].map(|(n, ms)| seen(n, ms));
    format!(
        r#"{{"one_thread_1_ms": {a:.3}, "one_thread_50_ms": {b:.3}, "three_threads_50_ms": {c:.3}}}"#
    )
}
