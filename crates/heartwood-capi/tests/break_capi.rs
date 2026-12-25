//! The C interface, called the way a C program does. Each test is here because a fault
//! went unnoticed without it. The report is docs/research/break-step.md.

use heartwood::boolean::subtract;
use heartwood::math::{Frame, Vec3, vec::vec3};
use heartwood::primitives;
use heartwood::topo::{Body, FaceId};
use heartwood_capi::args::*;
use heartwood_capi::object::*;
use heartwood_capi::types::*;
use heartwood_capi::{
    body::*, file::*, hw_free, hw_last_error, measure::*, mesh::*, relate::*, report::*, sweep::*,
    topology::*,
};
use std::ffi::{CStr, c_char};
use std::mem::MaybeUninit;
use std::sync::Arc;

fn last() -> String {
    // SAFETY: the text stays until the next failure on this thread.
    unsafe { CStr::from_ptr(hw_last_error()) }.to_str().unwrap().to_owned()
}

/// An object that a call makes, or the status of its failure.
fn object<T: Object>(make: impl FnOnce(OutHandle<T>) -> HwStatus) -> Result<Handle<T>, HwStatus> {
    let mut slot = Handle::<T>::NULL;
    // SAFETY: the place outlives the call.
    let status = make(unsafe { OutHandle::new(&mut slot) });
    assert_eq!(status == HW_OK, slot.number() != 0);
    if status == HW_OK { Ok(slot) } else { Err(status) }
}

/// A result that a call writes.
fn value<T: Copy>(get: impl FnOnce(Out<T>) -> HwStatus) -> T {
    let mut slot = MaybeUninit::uninit();
    // SAFETY: the place outlives the call.
    let status = get(unsafe { Out::new(slot.as_mut_ptr()) });
    assert_eq!(status, HW_OK, "{}", last());
    // SAFETY: the call says that it has written a value.
    unsafe { slot.assume_init() }
}

/// A list that a call writes, with room for `n` entries behind which nothing may change.
fn list<T: Copy>(
    n: usize,
    fill: T,
    get: impl FnOnce(OutList<T>, usize, Out<usize>) -> HwStatus,
) -> (HwStatus, Vec<T>, usize) {
    let mut room = vec![fill; n + 3];
    let mut count = usize::MAX;
    // SAFETY: both places outlive the call.
    let status = unsafe { get(OutList::new(room.as_mut_ptr()), n, Out::new(&mut count)) };
    // SAFETY: three entries that were filled above, as bytes. No type here has gaps.
    let raw = |x: &[T]| unsafe {
        std::slice::from_raw_parts(x.as_ptr().cast::<u8>(), 3 * size_of::<T>()).to_vec()
    };
    assert!(raw(&room[n..]) == raw(&[fill; 3]), "something was written behind the end");
    room.truncate(n);
    (status, room, count)
}

fn body(b: &Body) -> Handle<HwBody> {
    add::<HwBody>(Arc::new(b.clone().into()))
}
fn real(b: Handle<HwBody>) -> Body {
    b.get("it").unwrap().body().clone()
}
fn free<T: Object>(h: Handle<T>) {
    assert_eq!(hw_free(Handle::from_number(h.number())), HW_OK);
}
fn v(x: f64, y: f64, z: f64) -> HwVec3 {
    HwVec3 { x, y, z }
}
fn at(p: HwVec3) -> Vec3 {
    vec3(p.x, p.y, p.z)
}
/// One value to read.
fn give<T: Plain>(x: &T) -> In<T> {
    // SAFETY: a reference, which every caller here keeps until the call is over.
    unsafe { In::new(x) }
}
fn none<T: Plain>() -> In<T> {
    // SAFETY: null.
    unsafe { In::new(std::ptr::null()) }
}
fn slice<T: Plain>(x: &[T]) -> List<T> {
    // SAFETY: as for `give`.
    unsafe { List::new(x.as_ptr()) }
}
fn no_list<T: Plain>() -> List<T> {
    // SAFETY: null.
    unsafe { List::new(std::ptr::null()) }
}
fn cube() -> Body {
    primitives::block(&Frame::WORLD, vec3(2.0, 2.0, 2.0))
}

#[test]
fn arrays_are_filled_to_their_end_and_no_further() {
    let b = body(&cube());
    for n in 0..9 {
        let (status, got, count) = list(n, 77, |ids, room, count| hw_faces(b, ids, room, count));
        assert_eq!(count, 6);
        assert_eq!(status, if n == 0 || n >= 6 { HW_OK } else { HW_ERROR_ROOM }, "{n}");
        let want: Vec<u32> = (0..n as u32).map(|i| if i < 6 { i } else { 77 }).collect();
        assert_eq!(got, want);
    }
    free(b);
}

#[test]
fn numbers_out_of_range_are_refused_on_both_sides() {
    let sphere = |r: f64| object(|o| hw_sphere(none(), r, o));
    for r in [0.0, -1.0, 1e-7, 0.9e-7, 1.1e7, -1.1e7, f64::NAN] {
        assert_eq!(sphere(r).err(), Some(HW_ERROR_ARGUMENT), "{r}");
    }
    free(sphere(1.1e-7).unwrap());
    let b = body(&cube());
    for x in [1.1e7, -1.1e7, 0.99e7, -0.99e7] {
        for axis in 0..3 {
            let s = [0, 1, 2].map(|i| if i == axis { x } else { 0.0 });
            let got = object(|o| hw_translate(b, s[0], s[1], s[2], o));
            assert_eq!(got.is_ok(), x.abs() < 1e7, "{s:?}");
            got.into_iter().for_each(free);
        }
    }
    // Each shift is allowed, but not the place where the body gets to.
    for x in [9e6, -9e6] {
        let near = object(|o| hw_translate(b, x, 0.0, 0.0, o)).unwrap();
        assert_eq!(object(|o| hw_translate(near, x, 0.0, 0.0, o)).err(), Some(HW_ERROR_ARGUMENT));
        free(near);
    }
    // Only one end of a long body gets out of reach.
    for side in [1.0, -1.0] {
        let long = Frame::WORLD.at(vec3(if side > 0.0 { 0.0 } else { -9e6 }, 0.0, 0.0));
        let long = body(&primitives::block(&long, vec3(9e6, 1.0, 1.0)));
        free(object(|o| hw_translate(long, side * 0.9e6, 0.0, 0.0, o)).unwrap());
        assert_eq!(
            object(|o| hw_translate(long, side * 1.1e6, 0.0, 0.0, o)).err(),
            Some(HW_ERROR_ARGUMENT)
        );
        free(long);
    }
    // A body smaller than the tolerance.
    assert_eq!(object(|o| hw_scale(b, none(), 1.1e-7, o)).map(free), Ok(()));
    let small = object(|o| hw_scale(b, none(), 1e-4, o)).unwrap();
    assert_eq!(object(|o| hw_scale(small, none(), 1e-4, o)).err(), Some(HW_ERROR_ARGUMENT));
    assert!(last().contains("the size of the moved body"), "{}", last());
    free(small);
    free(b);
}

#[test]
fn shapes_that_make_no_sense_are_refused() {
    let bad = |r: Result<Handle<HwBody>, HwStatus>, why: &str| {
        assert_eq!(r.err(), Some(HW_ERROR_ARGUMENT));
        assert!(last().contains(why), "{}", last());
    };
    bad(object(|o| hw_cone(none(), 0.0, 0.0, 1.0, o)), "one of the radii of a cone");
    bad(object(|o| hw_torus(none(), 1.0, 1.0, o)), "the hole of the torus");
    bad(object(|o| hw_torus(none(), 1.0, 2.0, o)), "the hole of the torus");
    let f = HwFrame { origin: v(0.0, 0.0, 0.0), z: v(0.0, 1.0, 1.0), x: v(0.0, -2.0, -2.0) };
    bad(object(|o| hw_sphere(give(&f), 1.0, o)), "are parallel");
    // Directions may have any length but none.
    for s in [1e-300, 1e300, 1.0] {
        let f = HwFrame { origin: v(1.0, 0.0, 0.0), z: v(0.0, s, 0.0), x: v(0.0, 0.0, s) };
        let b = object(|o| hw_cylinder(give(&f), 1.0, 5.0, o)).unwrap();
        assert!((real(b).bbox().max.y - 5.0).abs() < 1e-12, "{s}");
        free(b);
    }
    let f = HwFrame { origin: v(1.0, 0.0, 0.0), z: v(0.0, 0.0, 0.0), x: v(1.0, 0.0, 0.0) };
    bad(object(|o| hw_sphere(give(&f), 1.0, o)), "the z axis of the frame has no direction");
}

#[test]
fn pointers_and_texts_are_checked() {
    let b = body(&cube());
    let mut room = [0.0f64; 4];
    // SAFETY: inside of the array, but off by a byte.
    let odd = unsafe { Out::<f64>::new(room.as_mut_ptr().cast::<u8>().add(1).cast()) };
    assert_eq!(hw_face_area(b, 0, odd), HW_ERROR_ARGUMENT);
    assert!(last().contains("is not aligned"), "{}", last());
    assert_eq!(room, [0.0; 4]);
    // A length that no array can have.
    let one = v(1.0, 1.0, 1.0);
    // SAFETY: the array ends after one entry, and the call may not touch it.
    let (points, places) =
        unsafe { (List::new(&one), OutList::new(std::ptr::null_mut::<HwPlace>())) };
    assert_eq!(hw_locate(b, points, usize::MAX / 8, 0.0, places), HW_ERROR_ARGUMENT);
    assert!(last().contains("cannot have"), "{}", last());
    // SAFETY: a string that ends in a zero.
    let text = unsafe { Text::new(c"caf\xE9.step".as_ptr()) };
    assert_eq!(object(|o| hw_import_load(text, o)).err(), Some(HW_ERROR_ARGUMENT));
    assert!(last().contains("is not UTF-8"), "{}", last());
    free(b);
    // An object is gone once and not twice.
    assert_eq!(hw_free(Handle::from_number(b.number())), HW_ERROR_HANDLE);
    assert_eq!(real_status(b), HW_ERROR_HANDLE);
}

fn real_status(b: Handle<HwBody>) -> HwStatus {
    b.get("it").err().unwrap().status
}

/// The columns of the matrix are where the axes go.
#[test]
fn a_matrix_moves_a_body_as_it_moves_points() {
    let b = primitives::block(&Frame::WORLD, vec3(1.0, 2.0, 3.0));
    let h = body(&b);
    let (c, s) = (0.6, 0.8);
    let turn = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]];
    let tilt = [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]];
    let mirror = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];
    let swap = [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    let by = |a: [[f64; 3]; 3], b: [[f64; 3]; 3]| {
        [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum::<f64>()))
    };
    let both = by(turn, tilt);
    for m in [turn, tilt, both, by(both, mirror), mirror, swap, by(swap, both)] {
        for scale in [1.0, 2.0, 1.0005, 0.9] {
            for shift in [[0.0; 3], [5.0, -6.0, 7.0]] {
                let t = HwTransform {
                    m: [0, 1, 2]
                        .map(|i| [m[i][0] * scale, m[i][1] * scale, m[i][2] * scale, shift[i]]),
                };
                let got = object(|o| hw_transform(h, give(&t), o)).unwrap();
                let new = real(got);
                assert!(
                    (heartwood::mass::volume(&new) / (6.0 * scale.powi(3)) - 1.0).abs() < 1e-12
                );
                // Every corner is where the matrix puts it.
                for (_, p) in b.vertices() {
                    let p = [p.p.x, p.p.y, p.p.z];
                    let q = t.m.map(|r| (0..3).map(|j| r[j] * p[j]).sum::<f64>() + r[3]);
                    let q = vec3(q[0], q[1], q[2]);
                    assert!(new.vertices().any(|(_, w)| w.p.dist(q) < 1e-9), "{q:?}");
                }
                free(got);
            }
        }
    }
    // Digits that are missing are no reason to refuse it, and a shear is.
    for (by, ok) in [(3e-7, true), (1e-5, false), (1e-3, false)] {
        let mut t =
            HwTransform { m: [[1.0, by, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]] };
        for _ in 0..2 {
            let got = object(|o| hw_transform(h, give(&t), o));
            assert_eq!(got.is_ok(), ok, "{by}");
            got.into_iter().for_each(free);
            // And one direction that is longer.
            t.m[0][1] = 0.0;
            t.m[1][1] = 1.0 + by;
        }
    }
    free(h);
}

#[test]
fn every_kind_of_failure_has_its_status() {
    let steps = [HwDraw { kind: HW_DRAW_CIRCLE, turn: 0, v: [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0] }];
    let p = object(|o| hw_profile(none(), slice(&steps), 1, o)).unwrap();
    // A circle that turns about its own middle.
    let axis = HwAxis { origin: v(0.0, 0.0, 0.0), direction: v(0.0, 1.0, 0.0) };
    assert_eq!(object(|o| hw_revolve(p, give(&axis), 1.0, o)).err(), Some(HW_ERROR_SWEEP));
    for angle in [6.4, -6.4, 360.0, -360.0] {
        assert_eq!(object(|o| hw_revolve(p, give(&axis), angle, o)).err(), Some(HW_ERROR_SWEEP));
        assert!(last().contains("a full turn is 6.28"), "{}", last());
    }
    for draft in [5.0, -5.0, 1.6, -1.6] {
        assert_eq!(object(|o| hw_extrude_drafted(p, 1.0, draft, o)).err(), Some(HW_ERROR_SWEEP));
        assert!(last().contains("a wall stands upright"), "{}", last());
    }
    free(p);
    // SAFETY: a string that ends in a zero.
    let missing = unsafe { Text::new(c"no/such/file.hw".as_ptr()) };
    assert_eq!(object(|o| hw_import_load(missing, o)).err(), Some(HW_ERROR_FILE));
    // A file of Heartwood without any version.
    let empty = b"HWOOD\r\n\x1a\x01\x00";
    assert_eq!(object(|o| hw_import_read(slice(empty), 10, o)).err(), Some(HW_ERROR_NOT_FOUND));
    let far = body(&primitives::block(&Frame::WORLD.at(vec3(3e7, 0.0, 0.0)), vec3(9.0, 9.0, 9.0)));
    assert_eq!(hw_audit(far), HW_ERROR_ARGUMENT);
    assert!(last().contains("from the origin"), "{}", last());
    free(far);
    let b = body(&cube());
    assert_eq!(hw_audit_boolean(b, b, b, HW_UNION, 10_000_001, 1), HW_ERROR_ARGUMENT);
    assert!(last().contains("too many"), "{}", last());
    free(b);
}

/// A panic outside of the library is none of its business.
#[test]
fn panics_of_the_program_are_still_reported() {
    let program = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_panic_after_a_call", "--ignored", "--nocapture"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&program.stderr).into_owned();
    assert!(!program.status.success() && text.contains("the program itself"), "{text}");
}

/// Not a test of its own. The one before this runs it in a program that has to say why it
/// ended.
#[test]
#[ignore = "it panics on purpose, for panics_of_the_program_are_still_reported"]
fn a_panic_after_a_call() {
    free(object(|o| hw_sphere(none(), 1.0, o)).unwrap());
    panic!("the program itself");
}

fn bytes(b: Handle<HwBytes>) -> Vec<u8> {
    let (mut data, mut size) = (std::ptr::null(), 0);
    // SAFETY: places on the stack, and then the bytes of a live buffer.
    unsafe {
        assert_eq!(hw_bytes_view(b, Out::new(&mut data), Out::new(&mut size)), HW_OK);
        std::slice::from_raw_parts(data, size).to_vec()
    }
}

#[test]
fn step_files_follow_their_options() {
    let rod = Frame::from_z(vec3(-4.0, 0.1, 1.0), vec3(1.0, 0.1, 0.1));
    let b = subtract(
        &primitives::cylinder(&Frame::WORLD, 2.0, 3.0),
        &primitives::cylinder(&rod, 0.5, 9.0),
    )
    .unwrap();
    let h = body(&b);
    let null = std::ptr::null();
    // SAFETY: null.
    let no_text = || unsafe { Text::new(null) };
    let go = |schema, unit, tolerance| {
        let opt = HwStepOptions {
            name: no_text(),
            time: no_text(),
            tolerance,
            schema,
            unit,
            names: no_list(),
        };
        let out =
            object(|o| hw_step_bytes(slice(&[h]), 1, give(&opt), o, OutHandle::NULL)).unwrap();
        let t = String::from_utf8(bytes(out)).unwrap();
        free(out);
        assert!(t.ends_with("END-ISO-10303-21;\n"));
        t
    };
    for (unit, mark) in [
        (HW_MILLIMETRES, "SI_UNIT(.MILLI.,.METRE.))"),
        (HW_CENTIMETRES, "SI_UNIT(.CENTI.,.METRE.))"),
        (HW_METRES, "SI_UNIT($,.METRE.))"),
        (HW_INCHES, "'INCH'"),
    ] {
        assert!(go(HW_AP214, unit, 0.0).contains(mark), "{unit}");
    }
    assert!(go(HW_AP214, 0, 0.0).contains("AUTOMOTIVE_DESIGN"));
    assert!(go(HW_AP242, 0, 0.0).contains("AP242_MANAGED"));
    let accuracy = |t: &str| {
        t.split("LENGTH_MEASURE(")
            .nth(1)
            .unwrap()
            .split(')')
            .next()
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    assert_eq!(accuracy(&go(HW_AP214, 0, 1e-3)), 1e-3);
    assert_eq!(accuracy(&go(HW_AP214, 0, 0.0)), 1e-6);
    free(h);
}

/// The second solid has no name, so it gets that of its part, and not that of the first.
/// A solid that is shared under two names has none of its own, so each copy has the name of
/// its part.
#[test]
#[ignore = "both parts share one solid since equal solids are stored once, and it has one name"]
fn a_solid_without_a_name_has_that_of_its_part() {
    let (b, c) = (body(&cube()), body(&primitives::cylinder(&Frame::WORLD, 1.0, 2.0)));
    let names = [c"One", c"Two"].map(|n| n.as_ptr());
    // SAFETY: strings that end in a zero.
    let names = names.map(|n| unsafe { Text::new(n) });
    // SAFETY: null.
    let no = || unsafe { Text::new(std::ptr::null()) };
    let opt = HwStepOptions {
        name: no(),
        time: no(),
        tolerance: 0.0,
        schema: 0,
        unit: 0,
        names: slice(&names),
    };
    for (list, want) in [([b, c], ["First", "Two"]), ([b, b], ["One", "Two"])] {
        let file =
            object(|o| hw_step_bytes(slice(&list), 2, give(&opt), o, OutHandle::NULL)).unwrap();
        let t = String::from_utf8(bytes(file)).unwrap();
        let t = t.replace("BREP('One'", "BREP('First'").replace("BREP('Two'", "BREP(''");
        let import = object(|o| hw_import_read(slice(t.as_bytes()), t.len(), o)).unwrap();
        let name = |i: usize| {
            let p: *const c_char = value(|o| hw_import_body(import, i, OutHandle::NULL, o));
            // SAFETY: the text stays as long as the import.
            unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned()
        };
        assert_eq!([name(0), name(1)], want);
        free(import);
        free(file);
    }
    free(b);
    free(c);
}

#[test]
fn every_mesh_format_is_the_one_that_was_asked_for() {
    let b = body(&cube());
    let m = object(|o| hw_mesh(b, none(), o)).unwrap();
    let start = |format: i32| {
        let f = object(|o| hw_mesh_bytes(slice(&[m]), 1, format, o)).unwrap();
        let all = bytes(f);
        free(f);
        all
    };
    let text = |format: i32| String::from_utf8(start(format)).unwrap();
    assert_eq!(start(HW_FORMAT_STL).len(), 84 + 50 * 12);
    assert_eq!(text(HW_FORMAT_STL_TEXT).matches("endfacet").count(), 12);
    assert_eq!(text(HW_FORMAT_OBJ).lines().filter(|l| l.starts_with("f ")).count(), 12);
    assert!(start(HW_FORMAT_PLY).starts_with(b"ply\n"));
    assert!(start(HW_FORMAT_GLB).starts_with(b"glTF"));
    free(m);
    free(b);
}

#[test]
fn points_and_rays_name_what_they_meet() {
    let b = body(&cube());
    let faces: Vec<HwFace> = (0..6).map(|f| value(|o| hw_face(b, f, o))).collect();
    let middle = |i: usize| {
        let b = &faces[i].bounds;
        (at(b.min) + at(b.max)) * 0.5
    };
    let points: Vec<HwVec3> = (0..6).map(|i| middle(i).into()).collect();
    let mut places = vec![HwPlace { side: -1, face: 0 }; 6];
    // SAFETY: room for six.
    let out = unsafe { OutList::new(places.as_mut_ptr()) };
    assert_eq!(hw_locate(b, slice(&points), 6, 1e-9, out), HW_OK);
    for (i, p) in places.iter().enumerate() {
        assert_eq!((p.side, p.face), (HW_ON_BOUNDARY, i as u32));
    }
    // Beside a corner, an edge and a face.
    let points = [v(3.0, 3.0, 3.0), v(3.0, 3.0, 1.0), v(3.0, 1.0, 1.0)];
    let mut near = vec![MaybeUninit::<HwClosest>::uninit(); 3];
    // SAFETY: room for three.
    let out = unsafe { OutList::new(near.as_mut_ptr().cast()) };
    assert_eq!(hw_closest(b, slice(&points), 3, out), HW_OK);
    // SAFETY: written by the call.
    let near: Vec<HwClosest> = near.iter().map(|x| unsafe { x.assume_init() }).collect();
    assert_eq!([near[0].kind, near[1].kind, near[2].kind], [HW_VERTEX, HW_EDGE, HW_FACE]);
    let corner = value(|o| hw_vertex(b, near[0].id, o));
    assert_eq!(at(corner.point), vec3(2.0, 2.0, 2.0));
    let edge = value(|o| hw_edge(b, near[1].id, o));
    assert_eq!(
        (at(edge.bounds.min), at(edge.bounds.max)),
        (vec3(2.0, 2.0, 0.0), vec3(2.0, 2.0, 2.0))
    );
    // In at x = 0 and out at x = 2.
    let ray = [HwAxis { origin: v(-1.0, 1.0, 1.0), direction: v(1.0, 0.0, 0.0) }];
    let mut hits = [HwHit { t: 0.0, point: v(0.0, 0.0, 0.0), face: 0, enters: 9 }; 2];
    // SAFETY: places on the stack, and a null pointer.
    let (out, starts) =
        unsafe { (OutList::new(hits.as_mut_ptr()), OutList::new(std::ptr::null_mut())) };
    assert_eq!(value(|n| hw_ray_hits(b, slice(&ray), 1, starts, out, 2, n)), 2);
    assert_eq!([hits[0].enters, hits[1].enters], [1, 0]);
    assert_eq!([middle(hits[0].face as usize).x, middle(hits[1].face as usize).x], [0.0, 2.0]);
    free(b);
}

#[test]
fn the_error_of_a_mass_is_handed_on() {
    let b = heartwood::convert::to_nurbs(&primitives::torus(&Frame::WORLD, 3.0, 1.0)).unwrap();
    let h = body(&b);
    let m = value(|o| hw_mass(h, o));
    assert_eq!(m.error, heartwood::mass::mass(&b).error);
    assert!(m.error > 0.0);
    free(h);
}

/// Surfaces and curves with all of their sizes.
#[test]
fn shapes_have_all_of_their_sizes() {
    let w = Frame::WORLD;
    let kinds = |b: &Body| -> (Vec<HwSurface>, Vec<HwCurve>) {
        let h = body(b);
        let f = b.faces().map(|f| value(|o| hw_face(h, f.0.0, o)).surface).collect();
        let e = b.edges().map(|e| value(|o| hw_edge(h, e.0.0, o)).curve).collect();
        free(h);
        (f, e)
    };
    let s = kinds(&primitives::torus(&w, 5.0, 2.0)).0[0];
    assert_eq!((s.kind, s.radius, s.minor_radius), (HW_TORUS, 5.0, 2.0));
    // From radius 1 to 4 over the height 4: the tangent of the half angle is 3/4.
    let all = kinds(&primitives::cone(&w, 1.0, 4.0, 4.0)).0;
    let s = all.iter().find(|s| s.kind == HW_CONE).unwrap();
    assert!((s.half_angle - 0.75f64.atan()).abs() < 1e-15, "{}", s.half_angle);
    // A plane across a cylinder of radius 2 at 45 degrees gives an ellipse with the axes
    // 2 sqrt(2) and 2.
    let half = |b: &Body, o: Vec3, z: Vec3| {
        let f = Frame::from_z(o, z);
        let far = f.at(f.o - f.x * 50.0 - f.y * 50.0);
        subtract(b, &primitives::block(&far, vec3(100.0, 100.0, 100.0))).unwrap()
    };
    let e = kinds(&half(
        &primitives::cylinder(&w, 2.0, 20.0),
        vec3(0.0, 0.0, 10.0),
        vec3(1.0, 0.0, 1.0),
    ))
    .1;
    let e = e.iter().find(|e| e.kind == HW_ELLIPSE).unwrap();
    assert!((e.radius - 8.0f64.sqrt()).abs() < 1e-9 && (e.minor_radius - 2.0).abs() < 1e-9);
    // Across a cone of 45 degrees. Parallel to its side at the height 10 - x: a parabola
    // with the focal length 10 / (2 sqrt 2). Upright at x = 1: a hyperbola with both axes 1.
    let tip = primitives::cone(&w, 0.0, 30.0, 30.0);
    let e = kinds(&half(&tip, vec3(0.0, 0.0, 10.0), vec3(-1.0, 0.0, 1.0))).1;
    let e = e.iter().find(|e| e.kind == HW_PARABOLA).unwrap();
    assert!((e.focal - 10.0 / 8.0f64.sqrt()).abs() < 1e-9 && e.radius == 0.0, "{}", e.focal);
    let e = kinds(&half(&tip, vec3(1.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0))).1;
    let e = e.iter().find(|e| e.kind == HW_HYPERBOLA).unwrap();
    assert!((e.radius - 1.0).abs() < 1e-9 && (e.minor_radius - 1.0).abs() < 1e-9);
}

#[test]
fn the_mesh_of_one_face_has_its_number() {
    let b = body(&cube());
    let mid = HwMeshOptions { chord: 0.5, angle: 0.1 };
    for face in 0..6 {
        let m = object(|o| hw_mesh_face(b, face, none(), o)).unwrap();
        assert!(m.get("it").unwrap().mesh.face_of_triangle.iter().all(|f| *f == FaceId(face)));
        for other in 0..8 {
            let (mut first, mut count) = (99, 99);
            // SAFETY: places on the stack.
            let status =
                unsafe { hw_mesh_range(m, other, Out::new(&mut first), Out::new(&mut count)) };
            assert_eq!(
                (status, count),
                (HW_OK, if other == face { 2 } else { 0 }),
                "{face} {other}"
            );
        }
        free(m);
    }
    // The chord allows a square, and the angle asks for 63 steps.
    let rod = body(&primitives::cylinder(&Frame::WORLD, 1.0, 1.0));
    let ring = real(rod).edges().next().unwrap().0.0;
    let (status, _, n) =
        list(500, v(0.0, 0.0, 0.0), |p, room, n| hw_edge_line(rod, ring, give(&mid), p, room, n));
    assert!(status == HW_OK && (63..130).contains(&n), "{n}");
    free(rod);
    free(b);
}

#[test]
fn a_group_answers_for_the_clearance_that_is_asked() {
    let at =
        |x: f64| body(&primitives::block(&Frame::WORLD.at(vec3(x, 0.0, 0.0)), vec3(1.0, 1.0, 1.0)));
    let all = [at(0.0), at(2.0), at(5.0), at(6.0)];
    let g = object(|o| hw_group(slice(&all), 4, o)).unwrap();
    for (clearance, pairs) in [(0.0, 1), (1.5, 2), (2.5, 3), (0.5, 1), (3.5, 4), (9.0, 6), (0.0, 1)]
    {
        // SAFETY: a null pointer without room.
        let none = unsafe { OutList::new(std::ptr::null_mut()) };
        assert_eq!(value(|n| hw_group_clashes(g, clearance, none, 0, n)), pairs, "{clearance}");
    }
    let clash = |a, b| value(|o| hw_clash(a, b, o));
    assert_eq!(
        [clash(all[2], all[3]), clash(all[0], all[1]), clash(all[0], all[0])],
        [HW_TOUCH, HW_APART, HW_OVERLAP]
    );
    free(g);
    all.into_iter().for_each(free);
}

/// A curve of a section runs from its start to its end, and its line does the same.
#[test]
fn the_line_of_a_section_runs_the_way_of_its_outline() {
    let hole = primitives::cylinder(&Frame::WORLD.at(vec3(0.5, 0.2, -1.0)), 0.7, 9.0);
    let b = body(&subtract(&cube(), &hole).unwrap());
    let plane = HwAxis { origin: v(0.0, 0.0, 1.0), direction: v(0.0, 0.0, 1.0) };
    for up in [1.0, -1.0] {
        let plane = HwAxis { direction: v(0.0, 0.0, up), ..plane };
        let s = object(|o| hw_section(b, give(&plane), o)).unwrap();
        let room = 16;
        let mut curves = vec![MaybeUninit::<HwSectionCurve>::uninit(); room];
        // SAFETY: room for sixteen.
        let out = unsafe { OutList::new(curves.as_mut_ptr().cast()) };
        let n = value(|n| hw_section_curves(s, out, room, n));
        assert!((4..=room).contains(&n));
        for (i, c) in curves[..n].iter().enumerate() {
            // SAFETY: written by the call.
            let c = unsafe { c.assume_init() };
            let (status, line, n) =
                list(300, v(0.0, 0.0, 0.0), |p, room, n| hw_section_line(s, i, none(), p, room, n));
            assert_eq!(status, HW_OK);
            assert!(
                at(line[0]).dist(at(c.start)) < 1e-12 && at(line[n - 1]).dist(at(c.end)) < 1e-12
            );
        }
        free(s);
    }
    free(b);
}

#[test]
fn a_report_knows_its_inputs_and_both_numbers() {
    // A body whose numbers do not start at 0.
    let mut b = cube();
    let first = b.faces().next().unwrap().1.clone();
    b.remove_face(FaceId(0)).unwrap();
    b.add_face(first);
    let (one, two) = (body(&cube()), body(&b));
    for h in [one, two] {
        let r = object(|o| hw_report_same(h, o)).unwrap();
        let ids: Vec<u32> = real(h).faces().map(|f| f.0.0).collect();
        for &id in &ids {
            let (status, got, n) =
                list(3, 99, |o, room, n| hw_report_after(r, HW_FACE, 0, id, o, room, n));
            assert_eq!((status, n, got[0]), (HW_OK, 1, id));
            // The input with this number is not input 0.
            #[cfg(target_pointer_width = "64")]
            for input in [1usize, 1 << 32] {
                let (status, _, n) =
                    list(3, 99, |o, room, n| hw_report_after(r, HW_FACE, input, id, o, room, n));
                assert_eq!((status, n), (HW_OK, 0));
            }
        }
        free(r);
    }
    // Both numbers of a run come from different places. The kernel gives no report with
    // different ones yet, so the object is made here.
    let mut made = heartwood::report::Report::same(&cube());
    made.faces = heartwood::report::Links::new(vec![heartwood::report::Run {
        input: 0,
        old: 2,
        new: 7,
        len: 3,
    }]);
    let r = add::<HwReport>(Arc::new(made));
    let mut run = [MaybeUninit::<HwRun>::uninit()];
    // SAFETY: room for one.
    let out = unsafe { OutList::new(run.as_mut_ptr().cast()) };
    assert_eq!(value(|n| hw_report_runs(r, HW_FACE, out, 1, n)), 1);
    // SAFETY: written by the call.
    let run = unsafe { run[0].assume_init() };
    assert_eq!((run.input, run.before, run.after, run.count), (0, 2, 7, 3));
    free(r);
    free(one);
    free(two);
}

/// Three quarters of a turn one way are one quarter the other way.
#[test]
fn arcs_run_the_way_that_is_asked() {
    let area = |turn: i32| {
        let step = |kind, v: &[f64]| {
            let mut all = [0.0; 7];
            all[..v.len()].copy_from_slice(v);
            HwDraw { kind, turn, v: all }
        };
        let steps = [
            step(HW_DRAW_MOVE_TO, &[2.0, 0.0]),
            step(HW_DRAW_ARC_TO, &[0.0, 0.0, 0.0, 2.0]),
            step(HW_DRAW_LINE_TO, &[0.0, 0.0]),
            step(HW_DRAW_CLOSE, &[]),
        ];
        let p = object(|o| hw_profile(none(), slice(&steps), 4, o));
        let p = p.unwrap_or_else(|_| panic!("{}", last()));
        let a = value(|o| hw_profile_area(p, o));
        free(p);
        a
    };
    assert!((area(HW_COUNTERCLOCKWISE) - std::f64::consts::PI).abs() < 1e-12);
    assert!((area(HW_CLOCKWISE) - 3.0 * std::f64::consts::PI).abs() < 1e-12);
}

/// Each edge has the face on its left first, seen from outside with the edge upwards.
#[test]
fn an_edge_knows_its_left_from_its_right() {
    let b = body(&cube());
    for e in 0..12 {
        let edge = value(|o| hw_edge(b, e, o));
        let middle = (at(edge.start) + at(edge.end)) * 0.5;
        let along = at(edge.end) - at(edge.start);
        for (i, side) in [1.0, -1.0].into_iter().enumerate() {
            let f = value(|o| hw_face(b, edge.faces[i], o));
            let inside = (at(f.bounds.min) + at(f.bounds.max)) * 0.5;
            let n = value(|o| hw_face_normal(b, edge.faces[i], give(&HwVec3::from(middle)), o));
            // From the edge into the face is the normal times the edge on its left.
            assert!((inside - middle).dot(at(n).cross(along)) * side > 0.0, "{e} {i}");
        }
    }
    free(b);
}

#[test]
fn a_face_or_edge_is_found_by_where_it_looks() {
    let b = body(&cube());
    let find = |p: Option<HwVec3>, d: Option<HwVec3>| {
        let (p, d) = (p.as_ref(), d.as_ref());
        let mut face = u32::MAX;
        // SAFETY: a place on the stack.
        let out = unsafe { Out::new(&mut face) };
        let status = hw_find_face(b, p.map_or(none(), give), d.map_or(none(), give), out);
        (status == HW_OK)
            .then(|| at(value(|o| hw_face_normal(b, face, give(&v(1.0, 1.0, 1.0)), o))))
    };
    let corner = Some(v(2.0, 2.0, 2.0));
    // Three faces are at the corner. The one that looks the way that is asked is taken.
    for (d, n) in
        [((1.0, 0.1, 0.2), Vec3::X), ((0.2, 1.0, 0.1), Vec3::Y), ((0.3, 0.1, 1.0), Vec3::Z)]
    {
        assert_eq!(find(corner, Some(v(d.0, d.1, d.2))), Some(n));
    }
    // Two of them look half the way each, which is not enough for either.
    assert_eq!(find(corner, Some(v(1.0, 1.0, 0.0))), None);
    assert_eq!(find(None, Some(v(1.0, 1.0, 1.0))), None);
    assert_eq!(find(None, Some(v(0.6, 0.5, 0.0))), Some(Vec3::X));
    let edge = |d: HwVec3| {
        let e = value(|o| hw_find_edge(b, give(&v(2.0, 2.0, 2.0)), give(&d), o));
        let e = value(|o| hw_edge(b, e, o));
        (at(e.end) - at(e.start)).abs().unit()
    };
    assert_eq!(
        [edge(v(-1.0, 0.1, 0.2)), edge(v(0.2, 1.0, 0.0)), edge(v(0.1, 0.2, -1.0))],
        [Vec3::X, Vec3::Y, Vec3::Z]
    );
    free(b);
}

/// A body with gaps in its numbers, tags and a vertex with a tolerance.
#[test]
fn tags_change_nothing_else() {
    let mut b =
        subtract(&cube(), &primitives::cylinder(&Frame::WORLD.at(vec3(1.0, 1.0, 0.0)), 0.5, 2.0))
            .unwrap();
    let id = b.faces().nth(2).unwrap().0;
    let f = b.face(id).clone().with_tag(5);
    b.remove_face(id).unwrap();
    let id = b.add_face(f);
    b.add_vertex_tol(vec3(9.0, 9.0, 9.0), 3e-6);
    let h = body(&b);
    let other = b.faces().nth(1).unwrap().0;
    let got = object(|o| hw_tag_faces(h, slice(&[other.0]), 1, 8, o)).unwrap();
    let c = real(got);
    let faces = |b: &Body| b.faces().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(faces(&b), faces(&c));
    let want: Vec<u64> = b
        .faces()
        .map(|f| {
            if f.0 == other {
                8
            } else if f.0 == id {
                5
            } else {
                0
            }
        })
        .collect();
    assert_eq!(c.faces().map(|f| f.1.tag).collect::<Vec<_>>(), want);
    let vertices = |b: &Body| b.vertices().map(|(i, v)| (i, v.p, v.tol)).collect::<Vec<_>>();
    assert_eq!(vertices(&b), vertices(&c));
    let last = c.vertices().last().unwrap().0;
    assert_eq!(value(|o| hw_vertex(got, last.0, o)).tolerance, 3e-6);
    free(got);
    free(h);
}

/// A face on its own keeps the tolerance of its vertices, as `alone` promises.
#[test]
fn a_face_alone_keeps_the_tolerance_of_its_vertices() {
    let b = primitives::block(&Frame::WORLD, vec3(1.0, 1.0, 1.0));
    let mut c = Body::new();
    let ids: Vec<_> = b.vertices().map(|(_, v)| c.add_vertex_tol(v.p, 2e-6)).collect();
    let edges: Vec<_> = b
        .edges()
        .map(|(_, e)| c.add_edge(e.geom.clone(), e.v.map(|v| ids[v.0 as usize])))
        .collect();
    for (_, f) in b.faces() {
        let turn = |l: &heartwood::topo::Loop| {
            l.iter()
                .map(|x| heartwood::topo::Fin { edge: edges[x.edge.0 as usize], fwd: x.fwd })
                .collect::<Vec<_>>()
        };
        let loops: Vec<_> = f.loops.iter().map(turn).collect();
        c.add_face(heartwood::topo::Face::new(f.surface.clone(), f.sense, loops));
    }
    let one = alone(&c, 3).unwrap_or_else(|_| panic!());
    assert_eq!((one.face_count(), one.edge_count(), one.vertex_count()), (1, 4, 4));
    assert!(one.vertices().all(|(_, v)| v.tol == 2e-6));
}
