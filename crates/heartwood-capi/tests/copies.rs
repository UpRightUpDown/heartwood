//! Moved bodies are copies that share the body. Nobody may notice more of that than the
//! time and the memory.

#[path = "../../heartwood-step/tests/memory/mod.rs"]
mod memory;

use heartwood::Body;
use heartwood::audit::Rng;
use heartwood::boolean::subtract;
use heartwood::math::{Frame, Transform, Vec3, vec::vec3};
use heartwood::primitives::{block, cylinder};
use heartwood_capi::args::*;
use heartwood_capi::hw_last_error;
use heartwood_capi::object::*;
use heartwood_capi::types::*;
use heartwood_capi::{body::*, file::*, measure::*, mesh::*, topology::*};
use std::ffi::CStr;
use std::mem::MaybeUninit;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Lets one test at a time run, because the memory of all of them is counted together.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn made<T: Object>(make: impl FnOnce(OutHandle<T>) -> HwStatus) -> Result<Handle<T>, String> {
    let mut slot = Handle::<T>::NULL;
    // SAFETY: the place outlives the call.
    match make(unsafe { OutHandle::new(&mut slot) }) {
        HW_OK => Ok(slot),
        // SAFETY: the text stays until the next failure on this thread.
        _ => Err(unsafe { CStr::from_ptr(hw_last_error()) }.to_str().unwrap().to_owned()),
    }
}

fn got<T: Copy>(ask: impl FnOnce(Out<T>) -> HwStatus) -> T {
    let mut out = MaybeUninit::<T>::uninit();
    // SAFETY: a place on the stack, which a call that succeeds has filled.
    unsafe {
        assert_eq!(ask(Out::new(out.as_mut_ptr())), HW_OK);
        out.assume_init()
    }
}

fn object(b: &Body) -> Handle<HwBody> {
    heartwood_capi::object::add::<HwBody>(Arc::new(b.clone().into()))
}

fn matrix(t: &Transform) -> HwTransform {
    let c = t.cols.map(|c| c * t.scale);
    let row = |i: usize| [c[0][i], c[1][i], c[2][i], t.t[i]];
    HwTransform { m: [row(0), row(1), row(2)] }
}

fn moved(b: Handle<HwBody>, t: &Transform) -> Result<Handle<HwBody>, String> {
    let m = matrix(t);
    // SAFETY: the matrix outlives the call.
    made(|out| hw_transform(b, unsafe { In::new(&m) }, out))
}

fn plate() -> Body {
    let mut b = block(&Frame::WORLD, vec3(40.0, 40.0, 5.0));
    for i in 0..16 {
        let at = vec3(5.0 + 10.0 * (i % 4) as f64, 5.0 + 10.0 * (i / 4) as f64, 0.0);
        b = subtract(&b, &cylinder(&Frame::WORLD.at(at), 1.5, 5.0)).unwrap();
    }
    b
}

#[test]
fn a_thousand_moves_take_hardly_any_memory() {
    let _alone = alone();
    let one = object(&plate());
    let (copies, bytes) = memory::peak(|| -> Vec<_> {
        (0..1000).map(|i| made(|out| hw_translate(one, i as f64, 0.0, 0.0, out)).unwrap()).collect()
    });
    // A copy of the plate itself takes about 16,000. A move takes its place and its
    // number, and the table of numbers doubles when it is full.
    assert!(bytes < 1000 * 400, "{bytes}");
    let (sum, bytes) = memory::peak(|| {
        copies.iter().map(|&c| got::<HwMass>(|out| hw_mass(c, out)).volume).sum::<f64>()
    });
    assert!(bytes < 100_000, "{bytes}");
    let volume = got::<HwMass>(|out| hw_mass(one, out)).volume;
    assert!((sum - 1000.0 * volume).abs() < 1e-6);
}

/// Turned, mirrored and scaled copies answer as bodies do that were really moved.
#[test]
fn a_copy_answers_as_its_own_body() {
    let _alone = alone();
    let b = plate();
    let one = object(&b);
    let mut rng = Rng::new(9);
    let mut r = move || rng.unit() - 0.5;
    for i in 0..40 {
        let mut t = Transform::translate(vec3(90.0 * r(), 90.0 * r(), 90.0 * r()));
        if i % 2 == 0 {
            t = t.after(&Transform::rotate(Vec3::ZERO, vec3(r(), r(), r()), 6.0 * r()));
        }
        if i % 3 == 0 {
            t = t.after(&Transform::mirror(vec3(r(), r(), r()), vec3(r(), r(), r())));
        }
        if i % 5 == 0 {
            t = t.after(&Transform::scale(Vec3::ZERO, 1.5 + r()));
        }
        let (copy, own) = (moved(one, &t).unwrap(), object(&b.transformed(&t)));
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9 * (1.0 + b.abs()), "{i}: {a} {b}");
        let [m, n] = [copy, own].map(|b| got::<HwMass>(|out| hw_mass(b, out)));
        near(m.volume, n.volume);
        near(m.area, n.area);
        near(m.centroid.y, n.centroid.y);
        let all = n.inertia[0][0] + n.inertia[1][1] + n.inertia[2][2];
        near(m.inertia[0][1] / all, n.inertia[0][1] / all);
        let [m, n] = [copy, own].map(|b| got::<HwBox>(|out| hw_bounds(b, out)));
        near(m.min.x, n.min.x);
        near(m.max.z, n.max.z);
        // SAFETY: a null pointer.
        let mesh = |b| made::<HwMesh>(|out| hw_mesh(b, unsafe { In::new(std::ptr::null()) }, out));
        let [m, n] =
            [copy, own].map(|b| got::<HwMeshMeasure>(|out| hw_mesh_measure(mesh(b).unwrap(), out)));
        assert_eq!((m.closed, n.closed), (1, 1));
        assert!((m.volume - n.volume).abs() < 1e-3 * n.volume);
        // The numbers of faces stay, and a face is where it should be.
        let up = got::<HwFace>(|out| hw_face(copy, 3, out));
        let want = got::<HwFace>(|out| hw_face(own, 3, out));
        near(up.surface.frame.origin.x, want.surface.frame.origin.x);
        near(up.surface.frame.z.y, want.surface.frame.z.y);
        assert_eq!((up.outward, up.loops), (want.outward, want.loops));
    }
}

/// A place out of reach is refused by the move itself, and a place near the edge is not.
#[test]
fn a_move_is_refused_when_it_leaves_the_reach() {
    let _alone = alone();
    let one = object(&block(&Frame::WORLD, vec3(10.0, 10.0, 10.0)));
    let far = |x: f64| made(|out| hw_translate(one, x, 0.0, 0.0, out));
    assert!(far(9.99e6).is_ok());
    let e = far(1e7 - 5.0).err().unwrap();
    assert!(e.contains("beyond the largest size"), "{e}");
    let shrunk = |b, k: f64| moved(b, &Transform::scale(Vec3::ZERO, k));
    let small = shrunk(one, 1e-3).unwrap();
    assert!(shrunk(small, 1e-3).is_ok());
    let e = shrunk(small, 1e-6).err().unwrap();
    assert!(e.contains("the size of the moved body"), "{e}");

    // The corners of the box around a disc stick out when it is turned, and the disc
    // does not. Only the disc itself counts.
    let disc = object(&cylinder(&Frame::WORLD, 3e6, 10.0));
    let turned = moved(disc, &Transform::rotate(Vec3::ZERO, Vec3::Z, 0.7)).unwrap();
    let at = |x: f64| moved(turned, &Transform::translate(vec3(x, 0.0, 0.0)));
    assert!(at(6.9e6).is_ok());
    assert!(at(7.1e6).is_err());
}

/// STEP files and tags keep what copies share.
#[test]
fn copies_stay_copies_in_a_file_and_after_a_tag() {
    let _alone = alone();
    let one = object(&plate());
    let tagged = {
        // SAFETY: null stands for all faces.
        let all = unsafe { List::new(std::ptr::null()) };
        made(|out| hw_tag_faces(one, all, 0, 5, out)).unwrap()
    };
    let list: Vec<Handle<HwBody>> = (0..200)
        .map(|i| made(|out| hw_translate(tagged, 50.0 * i as f64, 0.0, 0.0, out)).unwrap())
        .collect();
    assert_eq!(got::<HwFace>(|out| hw_face(list[7], 2, out)).tag, 5);
    let size = |n: usize| {
        // SAFETY: `n` bodies, and null pointers.
        let (list, options) = unsafe { (List::new(list.as_ptr()), In::new(std::ptr::null())) };
        let bytes = made(|out| hw_step_bytes(list, n, options, out, OutHandle::NULL)).unwrap();
        (
            bytes,
            got::<usize>(|out| {
                let mut data = std::ptr::null();
                // SAFETY: a place on the stack.
                hw_bytes_view(bytes, unsafe { Out::new(&mut data) }, out)
            }),
        )
    };
    let ((_, one), (bytes, many)) = (size(1), size(200));
    assert!(many < one + 200 * 1200, "{one} {many}");
    let mut data = std::ptr::null();
    // SAFETY: the bytes stay until the object is freed.
    let import = unsafe {
        assert_eq!(hw_bytes_view(bytes, Out::new(&mut data), Out::new(&mut 0)), HW_OK);
        made(|out| hw_import_read(List::new(data), many, out)).unwrap()
    };
    // SAFETY: a null pointer.
    let no_name = || unsafe { Out::new(std::ptr::null_mut()) };
    let x = |i: usize| {
        let b = made(|out| hw_import_body(import, i, out, no_name())).unwrap();
        got::<HwBox>(|out| hw_bounds(b, out)).min.x
    };
    assert!((x(0) - 0.0).abs() < 1e-9 && (x(199) - 199.0 * 50.0).abs() < 1e-9);
}
