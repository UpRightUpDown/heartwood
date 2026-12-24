//! Files of Heartwood that somebody made to do harm. They have the right check values.

use heartwood::save::{MAGIC, read};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Counts the memory in use and the most there was.
struct Counting;
static NOW: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);
// SAFETY: hands everything on to the system.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        MOST.fetch_max(NOW.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        // SAFETY: the promise of the caller.
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        MOST.fetch_max(NOW.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        // SAFETY: the promise of the caller.
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW.fetch_sub(l.size(), Relaxed);
        // SAFETY: the promise of the caller.
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// A file with one part that has this content.
fn file(content: &[u8]) -> Vec<u8> {
    let check = content
        .iter()
        .fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
    let len = (content.len() as u64).to_le_bytes();
    [&MAGIC[..], &[1, 0], &len, &check.to_le_bytes(), content].concat()
}

/// A whole number the way the format writes it.
fn whole(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

/// A body whose tables are empty, but as long as `runs` bytes can say.
fn empty_tables(runs: usize) -> Vec<u8> {
    // The record of a body, and an empty name.
    let mut content = vec![10, 0];
    for _ in 0..3 {
        // One byte leaves out sixteen chunks of 32 entries.
        content.extend(whole(runs as u64 * 16 * 32));
        content.extend(std::iter::repeat_n(0x0F, runs));
    }
    file(&content)
}

#[test]
fn a_file_cannot_ask_for_much_more_memory_than_its_size() {
    let bytes = empty_tables(20_000);
    let before = NOW.load(Relaxed);
    MOST.store(before, Relaxed);
    let saved = read(&bytes).unwrap();
    let body = saved.body(0).unwrap();
    assert!(body.is_empty());
    let times = (MOST.load(Relaxed) - before) / bytes.len();
    assert!(times < 400, "{times} bytes of memory for each byte of the file");
}
