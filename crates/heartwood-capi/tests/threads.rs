//! The header promises that several threads may use the same objects at once. Some answers
//! are worked out when somebody first asks for them and kept, so all threads here ask for
//! them at the same moment. The thread sanitizer sees every access that has no order:
//!
//! ```sh
//! RUSTFLAGS=-Zsanitizer=thread cargo +nightly test -Zbuild-std -p heartwood-capi \
//!     --profile quick --target x86_64-unknown-linux-gnu --test threads
//! ```

use heartwood_capi::args::*;
use heartwood_capi::object::*;
use heartwood_capi::types::*;
use heartwood_capi::{body::*, file::*, measure::*, mesh::*, relate::*, topology::*};
use std::ffi::CString;
use std::mem::MaybeUninit;
use std::path::Path;
use std::ptr::null;
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};

const THREADS: usize = 6;

fn made<T: Object>(make: impl FnOnce(OutHandle<T>) -> HwStatus) -> Handle<T> {
    let mut slot = Handle::<T>::NULL;
    // SAFETY: the place outlives the call.
    assert_eq!(make(unsafe { OutHandle::new(&mut slot) }), HW_OK);
    slot
}

fn got<T: Copy>(ask: impl FnOnce(Out<T>) -> HwStatus) -> T {
    let mut out = MaybeUninit::<T>::uninit();
    // SAFETY: a place on the stack, which a call that succeeds has filled.
    unsafe {
        assert_eq!(ask(Out::new(out.as_mut_ptr())), HW_OK);
        out.assume_init()
    }
}

/// The numbers of some objects. A number may go to any thread.
#[derive(Clone, Copy)]
struct Objects([usize; 4]);

fn number<T>(h: Handle<T>) -> usize {
    // SAFETY: a handle is one number, as the header says.
    unsafe { std::mem::transmute_copy(&h) }
}

/// A plate with holes, a turned copy of it, a group of both and a mesh.
fn objects() -> Objects {
    let world = || unsafe { In::<HwFrame>::new(null()) };
    let mut plate = made(|out| hw_block(world(), 40.0, 40.0, 5.0, out));
    for i in 0..9 {
        let hole = made(|out| hw_cylinder(world(), 2.0, 5.0, out));
        let (x, y) = (8.0 + 12.0 * (i % 3) as f64, 8.0 + 12.0 * (i / 3) as f64);
        let there = made(|out| hw_translate(hole, x, y, 0.0, out));
        let next = made(|out| hw_subtract(plate, there, out));
        for old in [hole, there, plate] {
            assert_eq!(hw_free(old), HW_OK);
        }
        plate = next;
    }
    let copy = made(|out| hw_translate(plate, 0.0, 3.0, 7.0, out));
    let both = [plate, copy];
    // SAFETY: the arrays and null pointers are what the header asks for.
    unsafe {
        let group = made(|out| hw_group(List::new(both.as_ptr()), 2, out));
        let mesh = made(|out| hw_mesh(copy, In::new(null()), out));
        Objects([number(plate), number(copy), number(group), number(mesh)])
    }
}

/// Every bit of many answers about the objects.
fn answers(o: Objects, first: usize) -> Vec<String> {
    let [plate, copy] = [o.0[0], o.0[1]].map(Handle::<HwBody>::from_number);
    let (group, mesh) = (Handle::<HwGroup>::from_number(o.0[2]), Handle::from_number(o.0[3]));
    let p = HwVec3 { x: 20.0, y: 21.0, z: 30.0 };
    // Points and rays use a tree that the body makes when it is asked often.
    let ask = |i: usize| match i {
        0 => format!("{:?}", got::<HwMass>(|out| hw_mass(copy, out)).volume.to_bits()),
        1 => {
            let list: Vec<HwVec3> = (0..60).map(|k| HwVec3 { x: k as f64 * 0.7, ..p }).collect();
            let mut found = Vec::<HwClosest>::with_capacity(60);
            // SAFETY: 60 points, and room for 60 answers.
            let found = unsafe {
                let room = OutList::new(found.as_mut_ptr());
                assert_eq!(hw_closest(copy, List::new(list.as_ptr()), 60, room), HW_OK);
                found.set_len(60);
                found
            };
            found.iter().map(|c| format!("{:x} ", c.distance.to_bits())).collect()
        }
        2 => format!(
            "{:x}",
            got::<HwDistance>(|out| hw_distance(plate, copy, out)).distance.to_bits()
        ),
        3 => {
            let mut index = 9;
            // SAFETY: places on the stack.
            let c = got::<HwClosest>(|out| unsafe {
                hw_group_closest(group, In::new(&p), Out::new(&mut index), out)
            });
            format!("{index} {:x}", c.distance.to_bits())
        }
        4 => {
            // SAFETY: no room for pairs is asked for.
            let none = unsafe { OutList::<HwPair>::new(std::ptr::null_mut()) };
            format!("{}", got::<usize>(|out| hw_group_clashes(group, 2.5, none, 0, out)))
        }
        5 => {
            let m = got::<HwMeshMeasure>(|out| hw_mesh_measure(mesh, out));
            format!("{} {:x}", m.closed, m.volume.to_bits())
        }
        6 => {
            let _ = got::<HwMeshView>(|out| hw_mesh_view(mesh, out));
            let _ = got::<HwDrawing>(|out| hw_mesh_drawing(mesh, out));
            String::new()
        }
        _ => {
            let cut = made(|out| hw_subtract(plate, copy, out));
            let volume = got::<HwMass>(|out| hw_mass(cut, out)).volume;
            let n = got::<HwCounts>(|out| hw_counts(cut, out)).faces;
            assert_eq!((hw_check(cut, 1e-7), hw_free(cut)), (HW_OK, HW_OK));
            format!("{n} {:x}", volume.to_bits())
        }
    };
    let mut all = vec![String::new(); 8];
    for i in 0..8 {
        let i = (i + first) % 8;
        all[i] = ask(i);
    }
    all
}

#[test]
fn threads_share_objects() {
    let want = answers(objects(), 0);
    for round in 0..5 {
        let shared = objects();
        let (start, freed) = (Barrier::new(THREADS), AtomicUsize::new(0));
        std::thread::scope(|s| {
            for k in 0..THREADS {
                let (want, start, freed) = (&want, &start, &freed);
                s.spawn(move || {
                    start.wait();
                    // Half of the threads begin with the same question.
                    let first = if k % 2 == 0 { round } else { k };
                    assert_eq!(&answers(shared, first), want);
                    start.wait();
                    // All of them release the same objects, and each works once.
                    for n in shared.0 {
                        if hw_free(Handle::from_number(n)) == HW_OK {
                            freed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        assert_eq!(freed.into_inner(), shared.0.len());
    }
}

#[test]
fn threads_add_versions_to_one_file() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("threads.hw");
    let _ = std::fs::remove_file(&path);
    let text = CString::new(path.to_str().unwrap()).unwrap();
    // SAFETY: the text outlives the call, and no names are given.
    let file = number(made::<HwVersions>(|out| {
        hw_versions_open(unsafe { Text::new(text.as_ptr()) }, out)
    }));
    std::thread::scope(|s| {
        for k in 0..THREADS {
            s.spawn(move || {
                for i in 0..4 {
                    let size = (1 + 4 * k + i) as f64;
                    // SAFETY: as above.
                    unsafe {
                        let b = made(|out| hw_block(In::new(null()), size, 1.0, 1.0, out));
                        let file = Handle::from_number(file);
                        let status = hw_versions_append(file, List::new(&b), 1, List::new(null()));
                        assert_eq!((status, hw_free(b)), (HW_OK, HW_OK));
                    }
                }
            });
        }
    });
    let file = Handle::<HwVersions>::from_number(file);
    let count = got::<usize>(|out| hw_versions_count(file, out));
    assert_eq!(count, 4 * THREADS);
    let sizes = (0..count).map(|i| {
        let import = made(|out| hw_versions_get(file, i, out));
        // SAFETY: a null pointer, because the name is not wanted.
        let no_name = || unsafe { Out::new(std::ptr::null_mut()) };
        let body = made(|out| hw_import_body(import, 0, out, no_name()));
        got::<HwMass>(|out| hw_mass(body, out)).volume.round() as usize
    });
    let mut sizes: Vec<usize> = sizes.collect();
    sizes.sort();
    assert_eq!(sizes, (1..=count).collect::<Vec<_>>());
}
