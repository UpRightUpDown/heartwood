//! What the header promises about threads: "Objects never change once made, except that
//! hw_versions_append adds to a HwVersions. [...] All functions may be called from several
//! threads at once, also with the same objects."
//!
//! `fuzz/README.md` says how to run this under ThreadSanitizer.

use heartwood_capi::args::*;
use heartwood_capi::object::*;
use heartwood_capi::types::*;
use heartwood_capi::{body::*, file::*, measure::*, mesh::*, relate::*, report::*, topology::*};
use heartwood_capi::{hw_free, hw_last_error, hw_live_objects};
use std::ffi::{CStr, CString};
use std::ptr::null;
use std::sync::Barrier;
use std::thread;

const THREADS: usize = 8;

fn last_error() -> String {
    // SAFETY: the text stays until the next failure on this thread.
    unsafe { CStr::from_ptr(hw_last_error()) }.to_str().unwrap().to_owned()
}
fn ok(status: HwStatus) {
    assert_eq!(status, HW_OK, "{}", last_error());
}
fn new<T: Object>(make: impl FnOnce(OutHandle<T>) -> HwStatus) -> usize {
    let mut slot = Handle::<T>::NULL;
    // SAFETY: the place outlives the call.
    ok(make(unsafe { OutHandle::new(&mut slot) }));
    slot.number()
}
fn get<T: Copy + Default>(f: impl FnOnce(Out<T>) -> HwStatus) -> T {
    let mut value = T::default();
    // SAFETY: as above.
    ok(f(unsafe { Out::new(&mut value) }));
    value
}
fn of<T: Object>(n: usize) -> Handle<T> {
    Handle::from_number(n)
}

struct Shared {
    body: usize,
    tool: usize,
    group: usize,
    mesh: usize,
    versions: usize,
}

fn shared(path: &CStr) -> Shared {
    // SAFETY: null pointers, and places on the stack that outlive the calls.
    unsafe {
        let world = In::new(null());
        let body = new::<HwBody>(|o| hw_block(world, 9.0, 8.0, 7.0, o));
        let tool = new::<HwBody>(|o| hw_cylinder(world, 3.0, 9.0, o));
        let both = [of::<HwBody>(body), of(tool)];
        let group = new::<HwGroup>(|o| hw_group(List::new(both.as_ptr()), 2, o));
        let mesh = new::<HwMesh>(|o| hw_mesh(of(tool), In::new(null()), o));
        let versions = new::<HwVersions>(|o| hw_versions_open(Text::new(path.as_ptr()), o));
        Shared { body, tool, group, mesh, versions }
    }
}

/// Uses all shared objects and gives what came out.
fn use_all(s: &Shared) -> Vec<u64> {
    let mut out = Vec::new();
    // SAFETY: null pointers, and places on the stack that outlive the calls.
    unsafe {
        let cut = new::<HwBody>(|o| hw_subtract(of(s.body), of(s.tool), o));
        let report = new::<HwReport>(|o| hw_report_same(of(s.body), o));
        out.push(get::<HwMassBits>(|o| mass_bits(cut, o)).0);
        out.push(get::<HwMassBits>(|o| mass_bits(s.body, o)).0);
        ok(hw_check(of(cut), 1e-6));
        let mut n = 0;
        let count = Out::new(&mut n);
        ok(hw_report_changed(of(report), OutList::new(std::ptr::null_mut()), 0, count));
        out.push(n as u64);
        ok(hw_faces(of(s.body), OutList::new(std::ptr::null_mut()), 0, Out::new(&mut n)));
        out.push(n as u64);
        // The group remembers its last answer, and the threads ask with different ones.
        for clearance in [0.0, 1.0] {
            let mut pairs = Vec::<HwPair>::with_capacity(4);
            let list = OutList::new(pairs.as_mut_ptr());
            ok(hw_group_clashes(of(s.group), clearance, list, 4, Out::new(&mut n)));
            out.push(n as u64);
        }
        // Both are made on first use and belong to the mesh.
        let mut view = std::mem::MaybeUninit::<HwMeshView>::uninit();
        ok(hw_mesh_view(of(s.mesh), Out::new(view.as_mut_ptr())));
        let mut drawing = std::mem::MaybeUninit::<HwDrawing>::uninit();
        ok(hw_mesh_drawing(of(s.mesh), Out::new(drawing.as_mut_ptr())));
        let (view, drawing) = (view.assume_init(), drawing.assume_init());
        let faces = std::slice::from_raw_parts(view.triangle_faces, view.triangle_count);
        out.push(faces.iter().map(|&f| f as u64).sum());
        let indices = std::slice::from_raw_parts(drawing.indices, drawing.index_count);
        out.push(indices.iter().map(|&i| i as u64).sum());
        let copy = new::<HwBody>(|o| hw_copy(of(s.body), o));
        for n in [copy, cut, report] {
            ok(hw_free(of(n)));
            // The name is never given out twice, whatever the other threads make.
            assert_eq!(hw_free(of(n)), HW_ERROR_HANDLE);
            assert!(last_error().contains("not a live object"));
        }
    }
    out
}

/// The bits of a volume.
#[derive(Clone, Copy, Default)]
struct HwMassBits(u64);
fn mass_bits(body: usize, out: Out<HwMassBits>) -> HwStatus {
    let mut mass = std::mem::MaybeUninit::<HwMass>::uninit();
    // SAFETY: a place on the stack, which a call that works has filled.
    let volume = unsafe {
        ok(hw_mass(of(body), Out::new(mass.as_mut_ptr())));
        mass.assume_init().volume
    };
    out.set(HwMassBits(volume.to_bits()), "the volume").map_or(HW_ERROR_INTERNAL, |()| HW_OK)
}

#[test]
fn all_functions_may_be_called_from_several_threads_with_the_same_objects() {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("threads.hw");
    let _ = std::fs::remove_file(&path);
    let path = CString::new(path.to_str().unwrap()).unwrap();
    let one = shared(&path);
    let want = use_all(&one);
    let rounds = if cfg!(miri) { 1 } else { 20 };
    for round in 0..rounds {
        // Nothing is worked out about these yet.
        let s = shared(&path);
        let start = Barrier::new(THREADS);
        thread::scope(|scope| {
            for t in 0..THREADS {
                let (s, start, want) = (&s, &start, &want);
                scope.spawn(move || {
                    start.wait();
                    assert_eq!(&use_all(s), want, "thread {t} in round {round}");
                    let body = of::<HwBody>(s.body);
                    // SAFETY: one body, and null for no names.
                    let (list, names) = unsafe { (List::new(&body), List::new(null())) };
                    ok(hw_versions_append(of(s.versions), list, 1, names));
                    // Some of the versions of the other threads are there as well.
                    let count = get::<usize>(|o| hw_versions_count(of(s.versions), o));
                    assert!(count > round * THREADS);
                    let last = new::<HwImport>(|o| hw_versions_get(of(s.versions), count - 1, o));
                    ok(hw_free(of(last)));
                });
            }
        });
        let count = get::<usize>(|o| hw_versions_count(of(s.versions), o));
        assert_eq!(count, (round + 1) * THREADS);
        for n in [s.body, s.tool, s.group, s.mesh, s.versions] {
            ok(hw_free(of(n)));
        }
    }
    // One thread frees what others are using. They get an answer or an error.
    for _ in 0..rounds {
        let s = shared(&path);
        thread::scope(|scope| {
            for t in 0..THREADS {
                let s = &s;
                scope.spawn(move || {
                    if t == 0 {
                        ok(hw_free(of(s.body)));
                    }
                    let mut slot = Handle::<HwBody>::NULL;
                    // SAFETY: a place on the stack.
                    let out = unsafe { OutHandle::new(&mut slot) };
                    match hw_union(of(s.body), of(s.tool), out) {
                        HW_OK => ok(hw_free(of(slot.number()))),
                        status => assert_eq!((status, slot.number()), (HW_ERROR_HANDLE, 0)),
                    }
                });
            }
        });
        for n in [s.tool, s.group, s.mesh, s.versions] {
            ok(hw_free(of(n)));
        }
    }
    for n in [one.body, one.tool, one.group, one.mesh, one.versions] {
        ok(hw_free(of(n)));
    }
    assert_eq!(hw_live_objects(), 0);
}
