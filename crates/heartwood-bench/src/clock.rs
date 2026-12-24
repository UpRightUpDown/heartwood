//! Processor time of the calling thread.

#[cfg(windows)]
mod system {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn QueryThreadCycleTime(thread: *mut c_void, cycles: *mut u64) -> i32;
    }

    /// Cycles of the calling thread, which count at a constant rate.
    pub fn now() -> u64 {
        let mut n = 0;
        // SAFETY: the handle stands for this thread, and `n` outlives the call.
        unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n) };
        n
    }

    /// Cycles per millisecond, measured once against the clock.
    pub fn rate() -> f64 {
        static RATE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
        *RATE.get_or_init(|| {
            // The best of a few, since a pause of the thread makes it look slow.
            let once = |_| {
                let (t, c) = (std::time::Instant::now(), now());
                while t.elapsed().as_micros() < 3000 {}
                (now() - c) as f64 / (t.elapsed().as_secs_f64() * 1e3)
            };
            (0..20).map(once).fold(0.0, f64::max)
        })
    }
}

#[cfg(not(windows))]
mod system {
    /// Wall-clock time stands in for processor time on other systems.
    pub fn now() -> u64 {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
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
