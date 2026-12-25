//! What a review of the C interface tried: many threads, stale handles, wrong sizes, and
//! results that go to the same place. A test that is ignored fails today.

use heartwood_capi::args::*;
use heartwood_capi::object::*;
use heartwood_capi::types::*;
use heartwood_capi::{body::*, file::*, measure::*, mesh::*, relate::*, topology::*};
use heartwood_capi::{hw_free, hw_last_error, hw_live_objects};
use std::ffi::{CStr, CString, c_char};
use std::ptr::null;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The tests count live objects, so they run one after the other.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn last_error() -> String {
    // SAFETY: the text stays until the next failure on this thread.
    unsafe { CStr::from_ptr(hw_last_error()) }.to_str().unwrap().to_owned()
}

fn made<T: Object>(make: impl FnOnce(OutHandle<T>) -> HwStatus) -> Result<Handle<T>, HwStatus> {
    let mut out = Handle::NULL;
    // SAFETY: a place that lives until the call is over.
    match make(unsafe { OutHandle::new(&mut out) }) {
        HW_OK => Ok(out),
        e => {
            assert_eq!(out.number(), 0, "a failed call left an object");
            Err(e)
        }
    }
}

fn got<T: Copy>(ask: impl FnOnce(Out<T>) -> HwStatus) -> T {
    let mut out = std::mem::MaybeUninit::uninit();
    // SAFETY: a place that lives until the call is over, and is filled when it is well.
    unsafe {
        assert_eq!(ask(Out::new(out.as_mut_ptr())), HW_OK, "{}", last_error());
        out.assume_init()
    }
}

/// The same object as another kind, as a C program does it with a cast.
fn cast<T: Object, U: Object>(h: Handle<T>) -> Handle<U> {
    Handle::from_number(h.number())
}

fn free<T: Object>(h: Handle<T>) -> HwStatus {
    hw_free(cast(h))
}

fn world() -> In<HwFrame> {
    // SAFETY: null stands for the world.
    unsafe { In::new(null()) }
}
fn no_options() -> In<HwMeshOptions> {
    // SAFETY: null stands for the usual options.
    unsafe { In::new(null()) }
}

fn block(x: f64, y: f64, z: f64) -> Handle<HwBody> {
    made(|out| hw_block(world(), x, y, z, out)).unwrap()
}

fn volume(b: Handle<HwBody>) -> f64 {
    got(|out| hw_mass(b, out)).volume
}

/// A STEP file of a body, read again.
fn there_and_back(b: Handle<HwBody>) -> Result<Handle<HwBody>, HwStatus> {
    // SAFETY: the lists and places live until each call is over, and the bytes until
    // they are freed.
    unsafe {
        let step = In::new(null());
        let bytes = made(|out| hw_step_bytes(List::new(&b), 1, step, out, OutHandle::NULL))?;
        let (mut data, mut size) = (null(), 0);
        assert_eq!(hw_bytes_view(bytes, Out::new(&mut data), Out::new(&mut size)), HW_OK);
        let import = made(|out| hw_import_read(List::new(data), size, out));
        assert_eq!(free(bytes), HW_OK);
        let import = import?;
        let body = made(|out| hw_import_body(import, 0, out, Out::new(std::ptr::null_mut())));
        assert_eq!(free(import), HW_OK);
        body
    }
}

/// Eight threads share 32 places for handles. Any of them may be freed by another
/// thread at any time, so a call finds a live object or says that it has none.
#[test]
fn threads_that_share_and_free_handles_only_get_errors() {
    let _one = alone();
    let before = hw_live_objects();
    let places: Vec<AtomicUsize> = (0..32).map(|_| AtomicUsize::new(0)).collect();
    let (well, stale) = (AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|scope| {
        for seed in 1..=8u64 {
            let (places, well, stale) = (&places, &well, &stale);
            scope.spawn(move || {
                let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let mut next = |n: usize| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    (x >> 11) as usize % n
                };
                for _ in 0..1500 {
                    let pick =
                        |i: usize| Handle::<HwBody>::from_number(places[i].load(Ordering::Relaxed));
                    let (a, b) = (pick(next(32)), pick(next(32)));
                    let size = 0.5 + next(1000) as f64 / 1000.0;
                    let new = match next(7) {
                        0 | 1 => made(|out| hw_cylinder(world(), size, 1.0 + size, out)),
                        2 => made(|out| hw_translate(a, size, 0.0, 0.0, out)),
                        3 => made(|out| hw_boolean(a, b, next(3) as i32, out, OutHandle::NULL)),
                        4 => there_and_back(a),
                        5 => made::<HwMesh>(|out| hw_mesh(a, no_options(), out)).map(|m| {
                            assert_eq!(free(m), HW_OK);
                            Handle::NULL
                        }),
                        _ => match free(a) {
                            HW_OK => Ok(Handle::NULL),
                            e => Err(e),
                        },
                    };
                    match new {
                        Ok(h) => {
                            well.fetch_add(1, Ordering::Relaxed);
                            // What was there is lost to the threads, and freed here.
                            let old = places[next(32)].swap(h.number(), Ordering::Relaxed);
                            free(Handle::<HwBody>::from_number(old));
                        }
                        // Nothing in the place, a stale handle, a refusal of the kernel,
                        // or an empty body, which has no solid in its file.
                        Err(HW_ERROR_ARGUMENT | HW_ERROR_HANDLE | HW_ERROR_BOOLEAN) => {
                            stale.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(HW_ERROR_NOT_FOUND) => {}
                        Err(e) => panic!("status {e}: {}", last_error()),
                    }
                }
            });
        }
    });
    for p in &places {
        free(Handle::<HwBody>::from_number(p.load(Ordering::Relaxed)));
    }
    assert_eq!(hw_live_objects(), before, "objects are left");
    assert!(well.into_inner() > 3000 && stale.into_inner() > 100);
}

/// One file with versions is the only object that changes.
#[test]
fn versions_that_threads_add_at_once_are_all_there() {
    let _one = alone();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("review_versions");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shared.hw");
    let _ = std::fs::remove_file(&path);
    let text = CString::new(path.to_str().unwrap()).unwrap();
    // SAFETY: the text lives until the end of the test.
    let open = || made(|out| hw_versions_open(unsafe { Text::new(text.as_ptr()) }, out)).unwrap();
    // SAFETY: the list lives until the call is over, and there are no names.
    let add = |file: Handle<HwVersions>, b: Handle<HwBody>| unsafe {
        hw_versions_append(file, List::new(&b), 1, List::new(null()))
    };
    let file = open();
    // A pointer does not go to another thread, but its number does.
    let number = file.number();
    std::thread::scope(|scope| {
        for t in 0..8 {
            scope.spawn(move || {
                for i in 0..10 {
                    let b = block(1.0, 1.0, 1.0 + (10 * t + i) as f64);
                    let file = Handle::from_number(number);
                    assert_eq!(add(file, b), HW_OK, "{}", last_error());
                    assert_eq!(free(b), HW_OK);
                }
            });
        }
    });
    // A second program with the same file is told when it has changed.
    let (late, b) = (open(), block(1.0, 1.0, 81.0));
    assert_eq!(add(file, b), HW_OK);
    assert_eq!(add(late, b), HW_ERROR_FILE);
    let again = open();
    assert_eq!(got(|out| hw_versions_count(again, out)), 81);
    let mut sum = 0.0;
    for i in 0..81 {
        let one = made(|out| hw_versions_get(again, i, out)).unwrap();
        // SAFETY: a null place for the name is allowed.
        let name = unsafe { Out::new(std::ptr::null_mut()) };
        let body = made(|out| hw_import_body(one, 0, out, name)).unwrap();
        sum += volume(body);
        free(body);
        free(one);
    }
    assert!((sum - (1..=81).sum::<i32>() as f64).abs() < 1e-9, "{sum}");
    free(b);
    for f in [file, late, again] {
        free(f);
    }
}

#[test]
fn two_results_in_one_place_are_refused() {
    let _one = alone();
    let b = block(1.0, 1.0, 1.0);
    let before = hw_live_objects();
    let at = |x, y, z| HwVec3 { x, y, z };
    let plane = HwAxis { origin: at(0.5, 0.5, 0.5), direction: at(0.0, 0.0, 1.0) };
    let mut out = Handle::NULL;
    // SAFETY: a place that lives until the call is over.
    let place = unsafe { OutHandle::new(&mut out) };
    // SAFETY: the plane lives as long.
    assert_eq!(hw_split(b, unsafe { In::new(&plane) }, place, place), HW_ERROR_ARGUMENT);
    assert!(last_error().contains("the same place"), "{}", last_error());
    assert_eq!(out.number(), 0);
    free(b);
    let before = before - 1;
    assert_eq!(hw_live_objects(), before);
}

/// The header calls it the smallest box around a body. Here x goes to 9.5, and the box
/// to 13, which is the outside of the whole ring.
#[test]
#[ignore = "hw_bounds is up to a third too wide for a part of a torus"]
fn the_box_around_a_part_of_a_ring_is_tight() {
    let _one = alone();
    let at = |x, y, z| HwVec3 { x, y, z };
    let frame = |x, y, z| HwFrame { origin: at(x, y, z), z: at(0., 0., 1.), x: at(1., 0., 0.) };
    let (low, corner) = (frame(0.0, 0.0, -5.0), frame(-20.0, -20.0, -20.0));
    let cut = |a, b| made(|out| hw_intersect(a, b, out)).unwrap();
    let ring = made(|out| hw_torus(world(), 11.0, 2.0, out)).unwrap();
    // SAFETY: the frames live until the calls are over.
    let (rod, half) = unsafe {
        (
            made(|out| hw_cylinder(In::new(&low), 9.5, 10.0, out)).unwrap(),
            made(|out| hw_block(In::new(&corner), 40.0, 20.0, 40.0, out)).unwrap(),
        )
    };
    let inner = cut(ring, rod);
    let part = cut(inner, half);
    let around = got(|out| hw_bounds(part, out));
    for b in [ring, rod, half, inner, part] {
        free(b);
    }
    assert!(around.max.x < 9.5 + 1e-6, "{}", around.max.x);
}

/// Null pointers, sizes that cannot be, handles of another kind and numbers that are no
/// handles.
#[test]
fn wrong_arguments_say_what_is_wrong() {
    let _one = alone();
    let b = block(1.0, 2.0, 3.0);
    let mesh: Handle<HwMesh> = made(|out| hw_mesh(b, no_options(), out)).unwrap();
    let move_ = |h: Handle<HwBody>| made(|out| hw_translate(h, 1.0, 0.0, 0.0, out)).err();
    assert_eq!(move_(Handle::NULL), Some(HW_ERROR_ARGUMENT));
    assert_eq!(move_(cast(mesh)), Some(HW_ERROR_HANDLE));
    assert!(last_error().contains("a mesh"), "{}", last_error());
    for n in [2, 4096, usize::MAX, usize::MAX - 1, b.number() ^ (1 << 40)] {
        assert_eq!(move_(Handle::from_number(n)), Some(HW_ERROR_HANDLE), "{n}");
    }
    // SAFETY: the calls refuse these sizes before they read anything.
    unsafe {
        for count in [usize::MAX, usize::MAX / 8 + 1, isize::MAX as usize] {
            let union = made(|out| hw_union_all(List::new(&b), count, out, OutHandle::NULL));
            assert_eq!(union.err(), Some(HW_ERROR_ARGUMENT));
            let mut n = 0;
            let out = OutList::new(std::ptr::dangling_mut::<u32>());
            assert_eq!(hw_faces(b, out, count, Out::new(&mut n)), HW_ERROR_ARGUMENT);
        }
        let none = made(|out| hw_union_all(List::new(null()), 2, out, OutHandle::NULL));
        assert_eq!(none.err(), Some(HW_ERROR_ARGUMENT));
        // Too little room: what fits is there, and the entry behind it is as it was.
        let (mut ids, mut n) = ([99u32; 4], 0);
        assert_eq!(hw_faces(b, OutList::new(ids.as_mut_ptr()), 3, Out::new(&mut n)), HW_ERROR_ROOM);
        assert_eq!((ids[3], n), (99, 6));
        // A name that is no text.
        let bad = [0xffu8, 0].as_ptr().cast::<c_char>();
        let import = made(|out| hw_import_load(Text::new(bad), out));
        assert_eq!(import.err(), Some(HW_ERROR_ARGUMENT));
    }
    assert_eq!((free(mesh), free(mesh)), (HW_OK, HW_ERROR_HANDLE));
    assert_eq!((free(b), free(b)), (HW_OK, HW_ERROR_HANDLE));
}
