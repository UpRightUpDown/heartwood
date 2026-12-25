//! Rows of calls to the C interface.
//!
//! Every array has exactly as many entries as the call says, in memory of its own,
//! so AddressSanitizer notices a read or write of one entry too many. Handles are
//! often wrong: null, freed, of another kind, or a number that was never given out.
//! The header says that all of these are answered with an error.

use crate::bytes::Source;
use crate::findings::{report, show, watch};
use heartwood_capi::args::*;
use heartwood_capi::object::*;
use heartwood_capi::types::*;
use heartwood_capi::{
    body::*, file::*, measure::*, mesh::*, relate::*, report::*, sweep::*, topology::*,
};
use heartwood_capi::{hw_free, hw_last_error, hw_live_objects};
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};

const CALLS: usize = 24;
const MOST_FACES: usize = 40;

/// Memory for the arguments of one call. Freed after it.
struct Memory {
    at: *mut u8,
    layout: std::alloc::Layout,
}
impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: from `alloc` with this layout.
        unsafe { std::alloc::dealloc(self.at, self.layout) }
    }
}

struct Caller<'a> {
    s: Source<'a>,
    live: BTreeMap<&'static str, Vec<usize>>,
    dead: Vec<usize>,
    memory: Vec<Memory>,
    texts: Vec<CString>,
    /// The number that every count and capacity of this call has.
    count: usize,
    /// New objects by kind, in the memory of this call.
    slots: Vec<(&'static str, *mut usize)>,
    bad_slot: bool,
}

impl Caller<'_> {
    fn wrong(&mut self) -> bool {
        self.s.byte() >= 240
    }
    fn memory(&mut self, bytes: usize, align: usize) -> *mut u8 {
        let layout = std::alloc::Layout::from_size_align(bytes, align).unwrap();
        // SAFETY: the size is never zero.
        let at = unsafe { std::alloc::alloc(layout) };
        assert!(!at.is_null());
        // SAFETY: just made with this size.
        unsafe { at.write_bytes(0xAB, bytes) };
        self.memory.push(Memory { at, layout });
        at
    }
    /// Room for `n` values, or now and then a pointer that is wrong in a way that the
    /// library has to notice.
    fn place<T>(&mut self, n: usize) -> *mut T {
        if self.wrong() {
            if align_of::<T>() == 1 || self.s.flag() {
                return std::ptr::null_mut();
            }
            return self.memory(size_of::<T>() * (n + 1), align_of::<T>()).wrapping_add(1).cast();
        }
        if n == 0 || size_of::<T>() == 0 {
            // No entry may be touched, so the pointer leads nowhere.
            return std::ptr::without_provenance_mut(align_of::<T>());
        }
        self.memory(size_of::<T>() * n, align_of::<T>()).cast()
    }
    fn filled<T: Value>(&mut self, n: usize) -> *const T {
        let to = self.place::<T>(n);
        if !to.is_null() && to.is_aligned() {
            for i in 0..n {
                let x = T::value(self);
                // SAFETY: `place` made room for `n` values.
                unsafe { to.add(i).write(x) };
            }
        }
        to
    }
    fn number(&mut self) -> f64 {
        self.s.any()
    }
}

/// Something that an array can hold.
trait Value {
    fn value(c: &mut Caller) -> Self;
}
/// Something that a function takes.
trait Argument {
    fn make(c: &mut Caller) -> Self;
}

macro_rules! values {
    ($($t:ty: |$c:ident| $make:expr;)+) => {$(
        impl Value for $t {
            fn value($c: &mut Caller) -> $t {
                $make
            }
        }
    )+};
}
values! {
    f64: |c| c.number();
    u8: |c| c.s.byte();
    u32: |c| if c.wrong() { u32::MAX - c.s.byte() as u32 } else { c.s.below(14) as u32 };
    usize: |c| c.s.below(4);
    HwVec2: |c| HwVec2 { x: c.number(), y: c.number() };
    HwVec3: |c| {
        let p = c.s.any_point();
        HwVec3 { x: p.x, y: p.y, z: p.z }
    };
    HwFrame: |c| {
        let f = c.s.frame();
        let v = |p: heartwood::math::Vec3| HwVec3 { x: p.x, y: p.y, z: p.z };
        if c.wrong() {
            return HwFrame { origin: Value::value(c), z: Value::value(c), x: Value::value(c) };
        }
        HwFrame { origin: v(f.o), z: v(f.z), x: v(f.x) }
    };
    HwAxis: |c| {
        let origin = Value::value(c);
        let d = c.s.direction();
        let direction = HwVec3 { x: d.x, y: d.y, z: d.z };
        HwAxis { origin, direction: if c.wrong() { Value::value(c) } else { direction } }
    };
    HwTransform: |c| {
        let f = c.s.frame();
        let k = c.s.size();
        let mut m = [[0.0; 4]; 3];
        for (row, i) in m.iter_mut().zip(0..) {
            *row = [k * f.x[i], k * f.y[i], k * f.z[i], f.o[i]];
        }
        if c.wrong() {
            m[c.s.below(3)][c.s.below(4)] = c.number();
        }
        HwTransform { m }
    };
    HwDraw: |c| {
        let kind = if c.wrong() { c.s.byte() as i8 as i32 } else { c.s.below(12) as i32 };
        HwDraw { kind, turn: c.s.below(3) as i32, v: std::array::from_fn(|_| c.number()) }
    };
    HwStep: |c| {
        let kind = if c.wrong() { c.s.byte() as i8 as i32 } else { c.s.below(4) as i32 };
        HwStep { kind, unused: 7, v: std::array::from_fn(|_| c.number()) }
    };
    HwMeshOptions: |c| {
        // Fine meshes are allowed and slow, so a chord is coarse or out of the question.
        let odd = [0.0, -1.0, f64::NAN, 1e-300, 1e-12, 1e300, f64::INFINITY];
        let mut one = |usual: f64| if c.wrong() { odd[c.s.below(7)] } else { usual };
        HwMeshOptions { chord: one(0.3), angle: one(0.6) }
    };
    HwStepOptions: |c| HwStepOptions {
        name: Argument::make(c),
        time: Argument::make(c),
        tolerance: if c.wrong() { c.number() } else { 0.0 },
        schema: c.s.below(3) as i32,
        unit: c.s.below(5) as i32,
        // SAFETY: null, or a list with a name for every body.
        names: if c.s.flag() { Argument::make(c) } else { unsafe { List::new(std::ptr::null()) } },
    };
    Text: |c| Argument::make(c);
}
impl<T: Object> Value for Handle<T> {
    fn value(c: &mut Caller) -> Self {
        Argument::make(c)
    }
}

impl Argument for f64 {
    fn make(c: &mut Caller) -> f64 {
        c.number()
    }
}
impl Argument for i32 {
    fn make(c: &mut Caller) -> i32 {
        if c.wrong() { i32::MIN + c.s.byte() as i32 } else { c.s.below(6) as i32 }
    }
}
impl Argument for u32 {
    fn make(c: &mut Caller) -> u32 {
        Value::value(c)
    }
}
impl Argument for u64 {
    fn make(c: &mut Caller) -> u64 {
        c.s.u64()
    }
}
impl Argument for usize {
    fn make(c: &mut Caller) -> usize {
        c.count
    }
}
impl<T: Value + Plain> Argument for In<T> {
    fn make(c: &mut Caller) -> Self {
        // SAFETY: null, not aligned, or memory that lives until the call is over.
        unsafe { In::new(c.filled(1)) }
    }
}
impl<T: Value + Plain> Argument for List<T> {
    fn make(c: &mut Caller) -> Self {
        // SAFETY: as above, with `count` entries.
        unsafe { List::new(c.filled(c.count)) }
    }
}
impl<T: Copy> Argument for Out<T> {
    fn make(c: &mut Caller) -> Self {
        // SAFETY: as above.
        unsafe { Out::new(c.place(1)) }
    }
}
impl<T: Copy> Argument for OutList<T> {
    fn make(c: &mut Caller) -> Self {
        // SAFETY: as above, with `count` entries. Only the starts of hw_ray_hits are a
        // list of `usize`, and they have one entry more.
        let more = std::any::type_name::<T>() == std::any::type_name::<usize>();
        unsafe { OutList::new(c.place(c.count + more as usize)) }
    }
}
impl Argument for Text {
    fn make(c: &mut Caller) -> Self {
        // No text is a path that can be written, so that no input touches the disk.
        let text: &[u8] = match c.s.below(8) {
            0 => return const { unsafe { Text::new(std::ptr::null()) } },
            1 => b"",
            2 => b"caf\xE9",
            3 => b"no/such/it's \\X2\\ caf\xC3\xA9",
            _ => b"no/such/folder/x.step",
        };
        c.texts.push(CString::new(text).unwrap());
        // SAFETY: the string lives until the call is over.
        unsafe { Text::new(c.texts.last().unwrap().as_ptr()) }
    }
}
impl<T: Object> Argument for Handle<T> {
    fn make(c: &mut Caller) -> Self {
        let number = if c.wrong() {
            match c.s.below(5) {
                0 => 0,
                1 => c.dead.last().copied().unwrap_or(0),
                2 => c.s.u64() as usize,
                3 => 2 * c.s.byte() as usize,
                _ => {
                    // Often an object of another kind.
                    let k = c.s.below(c.live.len());
                    c.live.values().nth(k).and_then(|l| l.last().copied()).unwrap_or(7)
                }
            }
        } else {
            let n = c.live.get(T::NAME).map_or(0, Vec::len);
            let i = c.s.below(n);
            if n == 0 { 0 } else { c.live[T::NAME][n - 1 - i] }
        };
        Handle::from_number(number)
    }
}
impl<T: Object> Argument for OutHandle<T> {
    fn make(c: &mut Caller) -> Self {
        let to = c.place::<usize>(1);
        if to.is_null() || !to.is_aligned() {
            c.bad_slot = true;
        } else {
            c.slots.push((T::NAME, to));
        }
        // SAFETY: as above. A handle is as large as a number.
        unsafe { OutHandle::new(to.cast()) }
    }
}

/// Calls a function with arguments that its types ask for.
trait Call<Args> {
    fn call(&self, c: &mut Caller) -> HwStatus;
}
macro_rules! call {
    ($($a:ident)+) => {
        impl<$($a: Argument),+> Call<($($a,)+)> for extern "C" fn($($a),+) -> HwStatus {
            fn call(&self, c: &mut Caller) -> HwStatus {
                self($($a::make(c)),+)
            }
        }
    };
}
call!(A);
call!(A B);
call!(A B C);
call!(A B C D);
call!(A B C D E);
call!(A B C D E F);
call!(A B C D E F G);

type Function = (&'static str, fn(&mut Caller) -> HwStatus);
macro_rules! functions {
    ($($args:tt: $($f:ident)+;)+) => {
        &[$($(functions!(@one $args $f)),+),+]
    };
    (@one ($($a:tt)+) $f:ident) => {
        (stringify!($f), |c: &mut Caller| Call::call(&($f as extern "C" fn($($a),+) -> HwStatus), c))
    };
}
/// The functions by how many arguments they have. New ones go to the end of the
/// whole list, so that the numbers of the others stay.
static FUNCTIONS: &[Function] = functions! {
    (_): hw_empty hw_audit;
    (_ _):
        hw_copy hw_profile_area hw_path_start_frame hw_path_length hw_mass hw_bounds hw_check hw_counts
        hw_mesh_view hw_mesh_drawing hw_mesh_measure hw_import_load hw_section_area hw_section_frame
        hw_section_profile hw_report_same hw_report_tolerance hw_versions_open hw_versions_count;
    (_ _ _):
        hw_sphere hw_union hw_subtract hw_intersect hw_mirror hw_place hw_transform hw_profile_place
        hw_extrude hw_pipe hw_vertex hw_face hw_face_area hw_edge hw_mesh hw_bytes_view hw_import_read
        hw_import_counts hw_import_warning hw_import_tolerance hw_edge_length hw_distance hw_clash hw_group
        hw_section hw_versions_get;
    (_ _ _ _):
        hw_cylinder hw_torus hw_union_all hw_rotate hw_scale hw_profile hw_path hw_path_rounded
        hw_extrude_between hw_extrude_drafted hw_revolve hw_closest hw_first_hits hw_faces hw_edges
        hw_vertices hw_shells hw_face_point hw_face_normal hw_mesh_face hw_mesh_range hw_mesh_bytes
        hw_mesh_save hw_import_body hw_import_bytes hw_import_save hw_find_face hw_find_edge hw_closer_than
        hw_group_nearest hw_group_closest hw_section_curves hw_split hw_report_changed hw_report_then
        hw_native_bytes hw_native_save hw_versions_append;
    (_ _ _ _ _):
        hw_block hw_cone hw_prism hw_translate hw_locate hw_face_edges hw_edge_point hw_tag_faces
        hw_step_bytes hw_step_save hw_boolean hw_subtract_all hw_group_clashes hw_report_runs;
    (_ _ _ _ _ _):
        hw_audit_boolean hw_edge_line hw_section_line hw_report_before;
    (_ _ _ _ _ _ _):
        hw_ray_hits hw_report_after;
};

fn last_error() -> String {
    // SAFETY: the text stays until the next failure on this thread.
    unsafe { CStr::from_ptr(hw_last_error()) }.to_string_lossy().into_owned()
}

/// A few objects, so that most functions have something to work on.
fn stock(c: &mut Caller) {
    fn add<T: Object>(c: &mut Caller, make: impl FnOnce(OutHandle<T>) -> HwStatus) {
        let mut slot = Handle::<T>::NULL;
        // SAFETY: the place outlives the call.
        assert_eq!(make(unsafe { OutHandle::new(&mut slot) }), HW_OK, "{}", last_error());
        c.live.entry(T::NAME).or_default().push(slot.number());
    }
    // SAFETY: null pointers.
    let world = unsafe { In::new(std::ptr::null()) };
    add::<HwBody>(c, |o| hw_cylinder(world, 1.0, 3.0, o));
    add::<HwBody>(c, |o| hw_block(world, 3.0, 2.0, 4.0, o));
    let circle = HwDraw { kind: HW_DRAW_CIRCLE, turn: 0, v: [3.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0] };
    // SAFETY: one step, two points, one body and null.
    unsafe {
        add::<HwProfile>(c, |o| hw_profile(world, List::new(&circle), 1, o));
        let points = [[0.0, 0.0, 0.0], [0.0, 0.0, 9.0]].map(|[x, y, z]| HwVec3 { x, y, z });
        add::<HwPath>(c, |o| hw_path_rounded(List::new(points.as_ptr()), 2, 0.0, o));
        let body = Handle::<HwBody>::from_number(c.live[HwBody::NAME][1]);
        add::<HwGroup>(c, |o| hw_group(List::new(&body), 1, o));
        add::<HwMesh>(c, |o| hw_mesh(body, In::new(std::ptr::null()), o));
        let up = HwAxis {
            origin: HwVec3 { x: 0.0, y: 0.0, z: 1.0 },
            direction: HwVec3 { x: 0.0, y: 0.0, z: 1.0 },
        };
        add::<HwSection>(c, |o| hw_section(body, In::new(&up), o));
        add::<HwReport>(c, |o| hw_report_same(body, o));
        add::<HwBytes>(c, |o| hw_native_bytes(List::new(&body), 1, List::new(std::ptr::null()), o));
        let bytes = Handle::<HwBytes>::from_number(c.live[HwBytes::NAME][0]);
        let (mut data, mut size) = (std::ptr::null(), 0);
        assert_eq!(hw_bytes_view(bytes, Out::new(&mut data), Out::new(&mut size)), HW_OK);
        add::<HwImport>(c, |o| hw_import_read(List::new(data), size, o));
    }
}

fn faces(body: usize) -> usize {
    let mut n = 0;
    // SAFETY: a null pointer without room, and a place on the stack.
    let (none, out) = unsafe { (OutList::new(std::ptr::null_mut()), Out::new(&mut n)) };
    hw_faces(Handle::from_number(body), none, 0, out);
    n
}

pub fn run(data: &[u8]) {
    let mut c = Caller {
        s: Source::new(data),
        live: BTreeMap::new(),
        dead: Vec::new(),
        memory: Vec::new(),
        texts: Vec::new(),
        count: 0,
        slots: Vec::new(),
        bad_slot: false,
    };
    stock(&mut c);
    for _ in 0..CALLS {
        if c.s.is_empty() {
            break;
        }
        let b = c.s.byte();
        if b >= 250 {
            free(data, &mut c);
            continue;
        }
        one(data, &mut c, &FUNCTIONS[b as usize % FUNCTIONS.len()]);
    }
    for n in std::mem::take(&mut c.live).into_values().flatten() {
        if hw_free(Handle::from_number(n)) != HW_OK {
            report(data, "capi a live object cannot be freed", &last_error());
        }
    }
    if hw_live_objects() != 0 {
        report(data, "capi an object leaks", &format!("{} left", hw_live_objects()));
    }
}

fn free(data: &[u8], c: &mut Caller) {
    let k = c.s.below(c.live.len());
    let Some(n) = c.live.values_mut().nth(k).and_then(Vec::pop) else { return };
    let (first, again) = (hw_free(Handle::from_number(n)), hw_free(Handle::from_number(n)));
    if (first, again) != (HW_OK, HW_ERROR_HANDLE) {
        report(data, "capi hw_free answers wrongly", &format!("{first} {again}"));
    }
    c.dead.push(n);
}

fn one(data: &[u8], c: &mut Caller, (name, f): &Function) {
    c.count = match c.s.byte() {
        b @ 0..=199 => [1, 0, 2, 3, 4, 6, 12][b as usize % 7],
        b => (b - 200) as usize,
    };
    let Some(status) = watch(data, name, || f(c)) else { return };
    if show() {
        let text = if status == HW_OK { String::new() } else { last_error() };
        eprintln!("{name} with {} entries gave {status} {text}", c.count);
    }
    if !(HW_OK..=HW_ERROR_RELATE).contains(&status) {
        report(data, "capi unknown status", &format!("{name} gave {status}"));
    }
    if status == HW_ERROR_INTERNAL {
        let text = last_error();
        let at = text.rsplit_once(" at ").map_or(&text[..], |x| x.1);
        let at = at.rsplit_once("crates/").map_or(at, |x| x.1);
        let line = at.rsplit_once(':').map_or(at, |x| x.0);
        report(data, &format!("panic {line}"), &format!("{name}: {text}"));
    } else if status != HW_OK && last_error().is_empty() {
        report(data, "capi an error without a text", name);
    }
    for (kind, slot) in std::mem::take(&mut c.slots) {
        // SAFETY: a number in memory of this call.
        let n = unsafe { slot.read() };
        if status != HW_OK {
            if n != 0 && !c.bad_slot {
                report(
                    data,
                    "capi a failed call left an object",
                    &format!("{name} gave {status}, left {n:#x}"),
                );
            }
        } else if n != 0 {
            let list = c.live.entry(kind).or_default();
            list.push(n);
            // Large bodies and long lists take most of the time.
            let large = kind == HwBody::NAME && faces(n) > MOST_FACES;
            if large || list.len() > 5 {
                let old = if large { list.pop().unwrap() } else { list.remove(0) };
                hw_free(Handle::from_number(old));
                c.dead.push(old);
            }
        }
    }
    c.bad_slot = false;
    c.memory.clear();
    c.texts.clear();
}

/// One call of every function, and a few rows.
pub fn seeds() -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = FUNCTIONS
        .iter()
        .enumerate()
        .map(|(i, f)| {
            (
                f.0.to_string(),
                [&[i as u8, 0][..], &[1, 24, 22, 23, 0, 1, 26, 0, 2, 30, 0, 0]].concat(),
            )
        })
        .collect();
    let number = |name: &str| FUNCTIONS.iter().position(|f| f.0 == name).unwrap() as u8;
    // Handles: 0 is the block and 1 the cylinder.
    for op in ["hw_union", "hw_subtract", "hw_intersect"] {
        for then in
            ["hw_mass", "hw_audit", "hw_faces", "hw_step_bytes", "hw_native_bytes", "hw_mesh"]
        {
            let row =
                vec![number(op), 0, 0, 0, 0, 1, 0, number(then), 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            out.push((format!("{op}-{then}"), row));
        }
    }
    out
}
