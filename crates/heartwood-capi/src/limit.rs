//! Memory for the WebAssembly module without threads, with a limit that the page can set.
//!
//! The memory of a module only grows, up to 4 GB, and then the kernel stops. A page that
//! opens files of strangers wants that to happen earlier. The module with threads gets its
//! memory from JavaScript, which sets the limit there.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Limited;

#[global_allocator]
static HEAP: Limited = Limited;

// There is one thread, so these are plain numbers in the module.
static USED: AtomicUsize = AtomicUsize::new(0);
static LIMIT: AtomicUsize = AtomicUsize::new(usize::MAX);

/// From now on there is no more memory than this many bytes. What is in use stays.
pub fn set(bytes: usize) {
    LIMIT.store(bytes, Relaxed);
}

/// Counts `more` bytes in place of `less`, if that is allowed and `make` finds room.
fn take(less: usize, more: usize, make: impl FnOnce() -> *mut u8) -> *mut u8 {
    let rest = USED.load(Relaxed) - less;
    // Less than before is always allowed.
    let fits = more <= less || rest.saturating_add(more) <= LIMIT.load(Relaxed);
    let p = if fits { make() } else { std::ptr::null_mut() };
    if p.is_null() {
        crate::web::note_full();
    } else {
        USED.store(rest + more, Relaxed);
    }
    p
}

// SAFETY: every block comes from `System` with the layout that the caller gave, and goes
// back to it with the same one.
unsafe impl GlobalAlloc for Limited {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        // SAFETY: the promise of the caller.
        take(0, l.size(), || unsafe { System.alloc(l) })
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        // SAFETY: the promise of the caller.
        take(0, l.size(), || unsafe { System.alloc_zeroed(l) })
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        USED.store(USED.load(Relaxed) - l.size(), Relaxed);
        // SAFETY: the promise of the caller.
        unsafe { System.dealloc(p, l) };
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        // SAFETY: the promise of the caller.
        take(l.size(), size, || unsafe { System.realloc(p, l, size) })
    }
}
