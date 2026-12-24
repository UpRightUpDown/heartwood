//! Memory for JavaScript, which has no `malloc` of its own to give arguments a
//! place.

use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::ptr;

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
