//! Memory for the WebAssembly module with threads.
//!
//! The C library there has one lock around all memory, and threads that make many small
//! things spend their time waiting for it. So each thread keeps some of the small blocks
//! that it has freed, and takes from these first.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::UnsafeCell;
use std::ptr;

/// Blocks have sizes in steps of this many bytes, which is also their alignment.
const STEP: usize = 16;
/// Blocks up to `STEP * CLASSES` bytes are kept.
const CLASSES: usize = 64;
/// How many bytes of each size a thread keeps. The rest goes back to the others, so that a
/// thread that only frees what others made does not hoard it.
const KEEP: usize = 1 << 16;

/// The free blocks of one size. Each one starts with the address of the next.
#[derive(Clone, Copy)]
struct Shelf {
    first: *mut u8,
    count: usize,
}

struct Shelves(UnsafeCell<[Shelf; CLASSES]>);

thread_local! {
    // Without a destructor, so that it works from the first to the last moment of a
    // thread. The threads of the module never end.
    static SHELVES: Shelves =
        const { Shelves(UnsafeCell::new([Shelf { first: ptr::null_mut(), count: 0 }; CLASSES])) };
}

struct Heap;

#[global_allocator]
static HEAP: Heap = Heap;

/// The size class of a layout, and none for large blocks.
fn class(l: Layout) -> Option<usize> {
    (l.size() > 0 && l.size() <= STEP * CLASSES && l.align() <= STEP).then(|| (l.size() - 1) / STEP)
}

/// Every block of a class comes from the C library with this layout, whatever was asked.
fn whole(class: usize) -> Layout {
    // SAFETY: the alignment is a power of two, and the size is far from overflow.
    unsafe { Layout::from_size_align_unchecked((class + 1) * STEP, STEP) }
}

/// Runs `work` on the shelf of a class of this thread.
fn shelf<R>(class: usize, work: impl FnOnce(&mut Shelf) -> R) -> R {
    // SAFETY: only this thread sees its shelves, and `work` below never allocates, so
    // there is no second reference.
    SHELVES.with(|s| work(unsafe { &mut (*s.0.get())[class] }))
}

/// Remembers when there was no block, because a trap says nothing about its reason.
fn found(p: *mut u8) -> *mut u8 {
    if p.is_null() {
        crate::web::note_full();
    }
    p
}

// SAFETY: a block is either on one shelf or in use. It was made by `System` with the layout
// that `whole` gives for its class, or, if it has no class, with its own.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let Some(c) = class(l) else {
            // SAFETY: the promise of the caller.
            return found(unsafe { System.alloc(l) });
        };
        let kept = shelf(c, |s| {
            let block = s.first;
            if !block.is_null() {
                // SAFETY: a free block of at least 16 bytes that starts with an address.
                s.first = unsafe { block.cast::<*mut u8>().read() };
                s.count -= 1;
            }
            block
        });
        // SAFETY: the layout has at least 16 bytes.
        if kept.is_null() { found(unsafe { System.alloc(whole(c)) }) } else { kept }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let Some(c) = class(l) else {
            // SAFETY: the promise of the caller.
            return unsafe { System.dealloc(p, l) };
        };
        let kept = shelf(c, |s| {
            let room = s.count * (c + 1) * STEP < KEEP;
            if room {
                // SAFETY: nobody uses the block any more, and it has at least 16 bytes.
                unsafe { p.cast::<*mut u8>().write(s.first) };
                s.first = p;
                s.count += 1;
            }
            room
        });
        if !kept {
            // SAFETY: made by `alloc` with this layout.
            unsafe { System.dealloc(p, whole(c)) };
        }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller promises that the size is valid for the alignment.
        let new = unsafe { Layout::from_size_align_unchecked(size, l.align()) };
        match (class(l), class(new)) {
            // SAFETY: the promise of the caller.
            (None, None) => found(unsafe { System.realloc(p, l, size) }),
            (a, b) if a == b => p,
            // SAFETY: a new block, which does not overlap the old one, and both have at
            // least the smaller size.
            _ => unsafe {
                let q = self.alloc(new);
                if !q.is_null() {
                    ptr::copy_nonoverlapping(p, q, l.size().min(size));
                    self.dealloc(p, l);
                }
                q
            },
        }
    }
}
