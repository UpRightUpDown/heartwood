//! Memory of this process, as the system counts it.
//!
//! No kernel has to help with this, so it is the same for all of them.

#[cfg(windows)]
mod system {
    use std::ffi::c_void;

    /// `PROCESS_MEMORY_COUNTERS_EX`
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        size: u32,
        faults: u32,
        peak_working: usize,
        working: usize,
        pools: [usize; 4],
        pagefile: usize,
        peak_pagefile: usize,
        private: usize,
    }

    /// `HEAP_SUMMARY`
    #[repr(C)]
    #[derive(Default)]
    struct Summary {
        size: u32,
        allocated: usize,
        committed: usize,
        reserved: usize,
        most: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(process: *mut c_void, out: *mut Counters, size: u32) -> i32;
        fn GetProcessHeap() -> *mut c_void;
        fn HeapCompact(heap: *mut c_void, flags: u32) -> usize;
        fn HeapAlloc(heap: *mut c_void, flags: u32, size: usize) -> *mut c_void;
        fn HeapSummary(heap: *mut c_void, flags: u32, out: *mut Summary) -> i32;
        fn VirtualAlloc(at: *mut c_void, size: usize, kind: u32, access: u32) -> *mut c_void;
    }

    fn read() -> Counters {
        let mut c = Counters { size: size_of::<Counters>() as u32, ..Counters::default() };
        // SAFETY: the structure has the size that it names.
        unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.size) };
        c
    }

    pub fn held() -> usize {
        let mut s = Summary { size: size_of::<Summary>() as u32, ..Summary::default() };
        // SAFETY: the heap of the process always exists, and the structure has the
        // size that it names.
        unsafe { HeapSummary(GetProcessHeap(), 0, &mut s) };
        s.allocated
    }

    pub fn watch() -> usize {
        // What was freed before stays with the heap and would hide what comes next.
        // So fill the gaps.
        // SAFETY: the heap of the process always exists, and the blocks are kept.
        unsafe { HeapCompact(GetProcessHeap(), 0) };
        for size in [1 << 18, 1 << 16, 1 << 14, 1 << 12, 1 << 10, 512, 256, 128, 64] {
            for _ in 0..200_000 {
                let before = read().private;
                // SAFETY: as above.
                unsafe { HeapAlloc(GetProcessHeap(), 0, size) };
                if read().private > before {
                    break;
                }
            }
        }
        // Windows cannot forget a peak. So take memory up to the old peak and keep
        // it: from then on the peak only moves when something else grows.
        let now = read();
        let gap = now.peak_pagefile.saturating_sub(now.private);
        if gap > 0 {
            // SAFETY: a new range of its own: MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE.
            unsafe { VirtualAlloc(std::ptr::null_mut(), gap, 0x3000, 4) };
        }
        read().peak_pagefile
    }

    pub fn peak() -> usize {
        read().peak_pagefile
    }
}

#[cfg(not(windows))]
mod system {
    /// A line of `/proc/self/status`, in bytes. Zero on other systems than Linux.
    fn status(name: &str) -> usize {
        let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let line = text.lines().find_map(|l| l.strip_prefix(name)).unwrap_or("0");
        line.split_whitespace().next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0) * 1024
    }

    /// What `mallinfo2` of glibc 2.33 and newer returns.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    pub fn held() -> usize {
        #[repr(C)]
        struct Info([usize; 10]);
        unsafe extern "C" {
            fn mallinfo2() -> Info;
        }
        // SAFETY: it takes nothing and returns ten numbers. The eighth is what the
        // program holds, the fifth what it holds in blocks of their own.
        let i = unsafe { mallinfo2() }.0;
        i[7] + i[4]
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    pub fn held() -> usize {
        status("RssAnon:")
    }

    /// Gives what was freed back to the system. It would hide what comes next.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    fn trim() {
        unsafe extern "C" {
            fn malloc_trim(keep: usize) -> i32;
        }
        // SAFETY: it only looks at free memory.
        unsafe { malloc_trim(0) };
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    fn trim() {}

    /// Linux forgets the peak when asked.
    pub fn watch() -> usize {
        trim();
        std::fs::write("/proc/self/clear_refs", "5").ok();
        status("VmHWM:")
    }

    pub fn peak() -> usize {
        status("VmHWM:")
    }
}

/// Bytes that the program holds.
pub fn held() -> usize {
    system::held()
}

/// Bytes by which the process grows at the most while `op` runs.
pub fn peak<T>(op: impl FnOnce() -> T) -> (usize, T) {
    let before = system::watch();
    let out = op();
    (system::peak().saturating_sub(before), out)
}
