//! How much memory a file of the own format can ask for. This is a program of its own
//! with one test, because it counts what is allocated.

use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::block;
use heartwood::save::{Writer, read};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Counting;

static HELD: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call goes to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        MOST.fetch_max(HELD.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        // SAFETY: as the caller promises.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        HELD.fetch_sub(l.size(), Relaxed);
        // SAFETY: as the caller promises.
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// What `f` returns, and the most memory it held at one time.
fn most<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.load(Relaxed);
    MOST.store(before, Relaxed);
    let out = f();
    (out, MOST.load(Relaxed) - before)
}

/// A file with this content, as the documentation of the format gives it.
fn file(content: &[u8]) -> Vec<u8> {
    let check = content
        .iter()
        .fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
    let mut out = heartwood::save::MAGIC.to_vec();
    out.extend(1u16.to_le_bytes());
    out.extend((content.len() as u64).to_le_bytes());
    out.extend(check.to_le_bytes());
    out.extend(content);
    out
}

fn whole(mut n: u64, out: &mut Vec<u8>) {
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

/// A body that is no more than a table of vertices with these places.
fn body(next: u64, places: &[u8], out: &mut Vec<u8>) {
    out.extend([10, 0]);
    whole(next, out);
    out.extend(places);
    out.extend([0, 0]);
}

#[test]
fn a_small_file_takes_little_memory() {
    // A cube after a million changes. The next vertex gets the same number as before.
    let mut b = block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
    let used: Vec<_> = (0..1_000_000).map(|_| b.add_vertex(Vec3::ZERO)).collect();
    b.add_vertex(vec3(5.0, 5.0, 5.0));
    used.into_iter().for_each(|v| b.remove_vertex(v));
    let bytes = Writer::new().add(&b, "old");
    let (again, held) = most(|| read(&bytes).unwrap().body(0).unwrap());
    assert!(held < 200 * bytes.len() + 100_000, "{held} bytes for a file of {}", bytes.len());
    let (add, held) = most(|| {
        let mut two = again.clone();
        two.append(&again);
        two
    });
    assert_eq!(add.vertex_count(), 2 * b.vertex_count());
    assert!(held < 2_000_000, "{held} bytes to put two together");
    assert_eq!(again.clone().add_vertex(Vec3::X), b.add_vertex(Vec3::X));

    // A hundred million numbers, all free.
    let runs = 200_000;
    let mut content = Vec::new();
    body(runs * 512, &vec![0x0F; runs as usize], &mut content);
    let bytes = file(&content);
    let (saved, held) = most(|| read(&bytes).unwrap());
    assert!(held < 1_000_000, "{held} bytes for the tables");
    let (body_, held) = most(|| saved.body(0).unwrap());
    assert!(body_.is_empty() && held < 200 * bytes.len(), "{held} bytes for {}", bytes.len());

    // Sixteen groups of vertices, which a body lists again and again.
    let mut content = Vec::new();
    for _ in 0..16 {
        // One vertex at the origin, at which one edge is said to end.
        content.extend([9, 1, 0, 0, 0, 1, 1, 1, 1, 1]);
    }
    let runs = 50_000;
    body(runs * 512, &[0x2F, 0].repeat(runs as usize), &mut content);
    let bytes = file(&content);
    let (saved, held) = most(|| read(&bytes));
    assert!(saved.is_err() && held < 50 * bytes.len(), "{held} bytes for {}", bytes.len());
}
