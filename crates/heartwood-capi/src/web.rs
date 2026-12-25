//! Memory for JavaScript, which has no `malloc` of its own to give arguments a
//! place.

use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

fn layout(size: usize) -> Option<Layout> {
    Layout::from_size_align(size.max(1), 16).ok()
}

/// `size` zero bytes, aligned for every structure, or null when there is no more
/// memory.
#[unsafe(no_mangle)]
pub extern "C" fn hw_alloc(size: usize) -> *mut u8 {
    // SAFETY: the layout has at least one byte.
    layout(size).map_or(ptr::null_mut(), |l| unsafe { alloc_zeroed(l) })
}

/// Gives back what `hw_alloc` returned for the same size.
///
/// # Safety
///
/// `p` is null, or comes from `hw_alloc(size)` and was not given back before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hw_dealloc(p: *mut u8, size: usize) {
    if let (false, Some(layout)) = (p.is_null(), layout(size)) {
        // SAFETY: allocated with the same layout, by the promise of the caller.
        unsafe { dealloc(p, layout) };
    }
}

/// Whether there was no more memory for something since this was last asked.
static FULL: AtomicU32 = AtomicU32::new(0);

pub fn note_full() {
    FULL.store(1, Relaxed);
}

/// 1 when there was no more memory for something since the last call of this, and otherwise
/// 0. A trap says nothing about its reason, so JavaScript asks this after one.
#[unsafe(no_mangle)]
pub extern "C" fn hw_memory_full() -> u32 {
    FULL.swap(0, Relaxed)
}

/// Lets the kernel use no more than this many bytes. Only in the module without threads.
#[cfg(not(feature = "parallel"))]
#[unsafe(no_mangle)]
pub extern "C" fn hw_memory_limit(bytes: usize) {
    crate::limit::set(bytes);
}
