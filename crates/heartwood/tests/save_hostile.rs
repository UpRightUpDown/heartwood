//! Files of Heartwood that somebody made to do harm. They have the right check values.

use heartwood::boolean::union;
use heartwood::convert::to_nurbs;
use heartwood::geom::Curve;
use heartwood::geom::nurbs::NurbsCurve;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives::{block, cylinder};
use heartwood::save::{MAGIC, SaveError, Writer, read};
use heartwood::topo::{Body, EdgeGeom, VertId};
use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::TAU;
use std::sync::Arc;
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

/// The same file with other bytes in place of the last `from`, which must be there.
fn with(file: &[u8], from: f64, to: f64) -> Vec<u8> {
    let mut content = file[26..].to_vec();
    let at = content.windows(8).rposition(|w| w == from.to_le_bytes()).unwrap();
    content[at..at + 8].copy_from_slice(&to.to_le_bytes());
    self::file(&content)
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

#[test]
fn a_curve_whose_guide_jumps_is_refused() {
    let rod = cylinder(&Frame::from_zx(vec3(-3.0, 0.0, 0.0), Vec3::X, Vec3::Y), 0.7, 6.0);
    let cross = union(&cylinder(&Frame::WORLD.at(vec3(0.0, 0.0, -2.0)), 1.0, 4.0), &rod).unwrap();
    let file = Writer::new().add(&cross, "rods");
    assert!(read(&file).unwrap().body(0).is_ok());
    let curve = cross.edges().find_map(|(_, e)| match &e.geom.curve {
        Curve::Section(c) => Some(c.clone()),
        _ => None,
    });
    let node = curve.unwrap().nodes[5];
    // A place off the surfaces, a direction that is too long, and one that goes back.
    for (from, to) in [
        (node.p.x, node.p.x + 1.0),
        (node.t, node.t + 0.05),
        (node.d.y, node.d.y * 1e6),
        (node.d.z, -node.d.z),
    ] {
        let error = read(&with(&file, from, to)).err();
        assert_eq!(error, Some(SaveError::Part(10)), "{from} became {to}");
    }
}

#[test]
fn an_edge_beyond_the_ends_of_its_curve_is_refused() {
    let line = NurbsCurve::line(Vec3::ZERO, Vec3::X, 0.0, 1.0).unwrap();
    let mut body = Body::new();
    let edge = Arc::new(EdgeGeom::new(Curve::Nurbs(Arc::new(line)), 0.25, 0.75));
    let ends = [edge.start(), edge.end()].map(|p| body.add_vertex(p));
    body.add_edge(edge, ends);
    let file = Writer::new().add(&body, "");
    assert!(read(&file).unwrap().body(0).is_ok());
    for (from, to) in [(0.75, 1.125), (0.75, 9.0)] {
        assert_eq!(read(&with(&file, from, to)).err(), Some(SaveError::Part(10)), "{to}");
    }
}

#[test]
fn a_surface_with_endless_parameters_is_refused() {
    let free = to_nurbs(&block(&Frame::WORLD, vec3(4.0, 3.0, 2.0))).unwrap();
    let file = Writer::new().add(&free, "");
    assert!(read(&file).unwrap().body(0).is_ok());
    let surface = free.faces().next().unwrap().1.surface.clone();
    let end = surface.free().unwrap().surface().domain().0.1;
    for to in [1e300, 1e15] {
        assert_eq!(read(&with(&file, end, to)).err(), Some(SaveError::Part(10)), "{to}");
    }
}

#[test]
fn a_ring_that_does_not_close_is_refused() {
    let mut body = Body::new();
    let edge = EdgeGeom::new(Curve::circle(Frame::WORLD, 1.0), 0.0, TAU);
    body.add_edge(Arc::new(edge), [VertId::NONE; 2]);
    let file = Writer::new().add(&body, "");
    assert!(read(&file).unwrap().body(0).is_ok());
    assert_eq!(read(&with(&file, TAU, 3.0)).err(), Some(SaveError::Part(10)));
    // The ends of the second one meet at an angle, and the kernel does not take it for closed.
    let round = NurbsCurve::arc(&Frame::WORLD, 1.0, 0.0, TAU).unwrap();
    let corners = vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::ZERO];
    let bent = NurbsCurve::new(1, vec![0.0, 0.0, 1.0, 2.0, 3.0, 3.0], corners, None).unwrap();
    for (curve, fine) in [(round, true), (bent, false)] {
        assert_eq!(curve.is_closed(), fine);
        let (t0, t1) = curve.domain();
        let mut body = Body::new();
        let edge = EdgeGeom::new(Curve::Nurbs(Arc::new(curve)), t0, t1);
        body.add_edge(Arc::new(edge), [VertId::NONE; 2]);
        assert_eq!(read(&Writer::new().add(&body, "")).is_ok(), fine);
    }
}
