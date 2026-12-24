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

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(process: *mut c_void, out: *mut Counters, size: u32) -> i32;
        fn GetProcessHeap() -> *mut c_void;
        fn HeapCompact(heap: *mut c_void, flags: u32) -> usize;
        fn VirtualAlloc(at: *mut c_void, size: usize, kind: u32, access: u32) -> *mut c_void;
    }

    fn read() -> Counters {
        let mut c = Counters { size: size_of::<Counters>() as u32, ..Counters::default() };
        // SAFETY: the structure has the size that it names.
        unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.size) };
        c
    }

    pub fn held() -> usize {
        // SAFETY: the heap of the process always exists.
        unsafe { HeapCompact(GetProcessHeap(), 0) };
        read().private
    }

    /// Windows cannot forget a peak. So take memory up to the old peak and keep
    /// it: from then on the peak only moves when something else grows.
    pub fn watch() -> usize {
        let gap = read().peak_pagefile.saturating_sub(held());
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

    pub fn held() -> usize {
        status("RssAnon:")
    }

    /// Linux forgets the peak when asked.
    pub fn watch() -> usize {
        std::fs::write("/proc/self/clear_refs", "5").ok();
        status("VmHWM:")
    }

    pub fn peak() -> usize {
        status("VmHWM:")
    }
}

/// Bytes that belong to this process alone.
pub fn held() -> usize {
    system::held()
}

/// Bytes by which the process grows at the most while `op` runs.
pub fn peak<T>(op: impl FnOnce() -> T) -> (usize, T) {
    let before = system::watch();
    let out = op();
    (system::peak().saturating_sub(before), out)
}
