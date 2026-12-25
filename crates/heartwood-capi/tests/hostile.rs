//! Calls every function with random arguments, many of them wrong. Nothing may
//! crash or panic, and what a failed call leaves behind is checked.
//!
//! `HEARTWOOD_FUZZ=1000000 cargo test -p heartwood-capi --test hostile` runs
//! longer, and `HEARTWOOD_SEED` chooses other arguments. A call that takes very
//! long is named with its number. `HEARTWOOD_SHOW` with that number prints the
//! bodies that the call gets, and saves them as files. A panic is a mistake wherever it happens, also when
//! the caller only gets an error for it, so the test fails and names each call.

// `Fn` has an unstable method `call`, too. The one here is meant.
#![allow(unstable_name_collisions)]

use heartwood::audit::Rng;
use heartwood_capi::args::*;
use heartwood_capi::object::*;
use heartwood_capi::types::*;
use heartwood_capi::{
    blend::*, body::*, choose::*, direct::*, file::*, hole::*, image::*, measure::*, mesh::*,
    relate::*, report::*, sweep::*, topology::*, view::*,
};
use heartwood_capi::{hw_free, hw_last_error, hw_live_objects};
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// Entries of every array. Counts stay below it.
const ENTRIES: usize = 40;

struct Hostility {
    rng: Rng,
    /// How often an argument is wrong on purpose, from 0 to 1.
    level: f64,
    /// Live objects by kind, and some that were freed.
    live: BTreeMap<&'static str, Vec<usize>>,
    dead: Vec<usize>,
    /// Memory of the arguments of one call.
    memory: Vec<Vec<u64>>,
    texts: Vec<CString>,
    /// Kinds and places of the objects that the call makes.
    slots: Vec<(&'static str, *mut usize)>,
    /// Whether one of these places was wrong on purpose.
    bad_slot: bool,
    /// Whether to print bodies.
    show: bool,
}

/// No call may take longer than this many seconds. A build that watches every access to
/// memory needs more of them, and Miri is about a thousand times slower than the processor.
const PATIENCE: u64 = if cfg!(miri) { 3600 } else { 20 };

const WRONG: [f64; 16] = [
    f64::NAN,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::MAX,
    f64::MIN_POSITIVE,
    0.0,
    -0.0,
    -1.0,
    1e-300,
    1e-9,
    1.1e-7,
    1e6,
    1e7,
    -1e7,
    1.000001e7,
    5e-324,
];

impl Hostility {
    fn below(&mut self, n: usize) -> usize {
        (self.rng.next_u64() % n as u64) as usize
    }
    fn wrong(&mut self) -> bool {
        self.rng.unit() < self.level
    }
    fn number(&mut self) -> f64 {
        if self.wrong() {
            WRONG[self.below(WRONG.len())]
        } else if self.below(3) == 0 {
            // Round numbers make faces and edges coincide.
            self.below(7) as f64 - 1.0
        } else {
            0.1 + 5.0 * self.rng.unit()
        }
    }
    /// Memory for an array, or a wrong pointer that can be told from a right one.
    fn place<T>(&mut self) -> *mut T {
        match self.below(8) {
            0 if self.wrong() => return std::ptr::null_mut(),
            1 if self.wrong() && align_of::<T>() > 1 => {
                // Off by one byte, inside of memory that lives long enough.
                return self.memory(1).cast::<u8>().wrapping_add(1).cast();
            }
            _ => {}
        }
        self.memory(size_of::<T>() * ENTRIES).cast()
    }
    fn memory(&mut self, bytes: usize) -> *mut u64 {
        self.memory.push(vec![0x7FF8_0000_DEAD_BEEF; bytes / 8 + 2]);
        self.memory.last_mut().unwrap().as_mut_ptr()
    }
    fn filled<T: Value>(&mut self) -> *const T {
        let to = self.place::<T>();
        if !to.is_null() && to.is_aligned() {
            for i in 0..ENTRIES {
                let x = T::value(self);
                // SAFETY: `place` made room for this many.
                unsafe { to.add(i).write(x) };
            }
        }
        to
    }
}

/// Something that an array can hold.
trait Value {
    fn value(h: &mut Hostility) -> Self;
}
/// Something that a function takes.
trait Argument {
    fn make(h: &mut Hostility) -> Self;
}

macro_rules! value {
    ($($t:ty: |$h:ident| $make:expr;)+) => {$(
        impl Value for $t {
            fn value($h: &mut Hostility) -> $t {
                $make
            }
        }
    )+};
}
value! {
    f64: |h| h.number();
    u8: |h| h.below(256) as u8;
    u32: |h| h.below(12) as u32;
    HwVec2: |h| HwVec2 { x: h.number(), y: h.number() };
    HwVec3: |h| match h.below(3) {
        // Often along an axis, which more functions accept.
        0 => HwVec3 { x: 0.0, y: 0.0, z: h.number() },
        1 => HwVec3 { x: 0.0, y: h.number(), z: 0.0 },
        _ => HwVec3 { x: h.number(), y: h.number(), z: h.number() },
    };
    HwFrame: |h| HwFrame { origin: Value::value(h), z: Value::value(h), x: Value::value(h) };
    HwAxis: |h| HwAxis { origin: Value::value(h), direction: Value::value(h) };
    HwTransform: |h| {
        let mut m = [[0.0; 4]; 3];
        // Faces can be moved, but not scaled.
        let s = if h.below(2) == 0 { 1.0 } else { h.number() };
        for i in 0..3 {
            m[i][i] = if h.wrong() { h.number() } else { s };
            m[i][3] = h.number();
        }
        HwTransform { m }
    };
    HwDraw: |h| {
        // Steps at random rarely make a wire, so half of them are a whole one.
        let whole = [HW_DRAW_CIRCLE, HW_DRAW_RECTANGLE, HW_DRAW_SLOT, HW_DRAW_REGULAR_POLYGON];
        let kind = if h.below(2) == 0 { whole[h.below(4)] } else { h.below(17) as i32 - 1 };
        let mut v = std::array::from_fn(|_| h.number());
        if kind == HW_DRAW_REGULAR_POLYGON && !h.wrong() {
            (v[2], v[3], v[6]) = (3.0 + h.below(5) as f64, 0.0, 0.0);
        }
        HwDraw { kind, turn: h.below(3) as i32, v }
    };
    HwStep: |h| {
        let kind = h.below(6) as i32 - 1;
        HwStep { kind, unused: 7, v: std::array::from_fn(|_| h.number()) }
    };
    HwMeshOptions: |h| {
        // Fine meshes that are not quite refused would take most of the time.
        let mut one = || if h.wrong() { [0.0, -1.0, f64::NAN, 1e-300, 1e-9, 1e300][h.below(6)] } else { 0.3 };
        HwMeshOptions { chord: one(), angle: one() }
    };
    HwViewOptions: |h| HwViewOptions {
        direction: Value::value(h),
        up: Value::value(h),
        tolerance: h.number(),
        no_hidden: h.below(2) as i32,
        no_smooth: h.below(2) as i32,
    };
    HwStepOptions: |h| HwStepOptions {
        name: Argument::make(h),
        time: Argument::make(h),
        tolerance: h.number(),
        schema: if h.wrong() { h.below(9) as i32 - 3 } else { h.below(2) as i32 },
        unit: if h.wrong() { h.below(9) as i32 - 3 } else { h.below(4) as i32 },
        names: match h.below(2) {
            // SAFETY: null.
            0 => unsafe { List::new(std::ptr::null()) },
            _ => Argument::make(h),
        },
    };
    u64: |h| h.below(3) as u64;
    HwHole: |h| {
        let mut one = |often: usize| if h.below(often) == 0 { h.number() } else { 0.0 };
        let (depth, head) = (one(2), [one(4), one(4), one(4), one(4)]);
        HwHole {
            diameter: h.number(),
            depth,
            counterbore_diameter: head[0],
            counterbore_depth: head[1],
            countersink_diameter: head[2],
            countersink_angle: head[3],
        }
    };
    HwFaceFilter: |h| {
        let none = HwVec3 { x: 0.0, y: 0.0, z: 0.0 };
        let one = |h: &mut Hostility| if h.below(3) == 0 { Value::value(h) } else { none };
        let (normal, axis) = (one(h), one(h));
        // SAFETY: null, misaligned, or memory that lives until the call is over.
        let (touching, tag) = unsafe {
            (
                In::new(if h.below(3) == 0 { h.filled() } else { std::ptr::null() }),
                In::new(if h.below(3) == 0 { h.filled() } else { std::ptr::null() }),
            )
        };
        let (kind, outward) = (h.below(8) as i32 - 1, h.below(4) as i32 - 1);
        HwFaceFilter { kind, outward, normal, axis, radius: 0.0, touching, tag }
    };
    HwEdgeFilter: |h| {
        let none = HwVec3 { x: 0.0, y: 0.0, z: 0.0 };
        let one = |h: &mut Hostility| if h.below(3) == 0 { Value::value(h) } else { none };
        let (parallel, axis) = (one(h), one(h));
        // SAFETY: as above.
        let (touching, faces) = unsafe {
            (
                In::new(if h.below(3) == 0 { h.filled() } else { std::ptr::null() }),
                List::new(if h.below(3) == 0 { h.filled() } else { std::ptr::null() }),
            )
        };
        HwEdgeFilter {
            kind: h.below(9) as i32 - 1,
            bend: h.below(5) as i32 - 1,
            parallel,
            axis,
            radius: if h.below(3) == 0 { h.number() } else { 0.0 },
            touching,
            faces,
            face_count: h.below(4),
            both: h.below(2) as i32,
        }
    };
    HwImageOptions: |h| HwImageOptions {
        width: if h.wrong() { h.rng.next_u64() as u32 } else { h.below(60) as u32 },
        height: h.below(60) as u32,
        from: Value::value(h),
        up: Value::value(h),
    };
    Text: |h| Argument::make(h);
}
impl<T: Object> Value for Handle<T> {
    fn value(h: &mut Hostility) -> Self {
        Argument::make(h)
    }
}

impl Argument for f64 {
    fn make(h: &mut Hostility) -> f64 {
        h.number()
    }
}
impl Argument for i32 {
    fn make(h: &mut Hostility) -> i32 {
        if h.wrong() { h.rng.next_u64() as i32 } else { h.below(6) as i32 }
    }
}
impl Argument for u32 {
    fn make(h: &mut Hostility) -> u32 {
        if h.wrong() { h.rng.next_u64() as u32 | 1 << 31 } else { h.below(12) as u32 }
    }
}
impl Argument for u64 {
    fn make(h: &mut Hostility) -> u64 {
        h.rng.next_u64()
    }
}
impl Argument for usize {
    fn make(h: &mut Hostility) -> usize {
        // Mostly few, so that all entries have a chance to be right.
        let most = [2, 3, 5, ENTRIES][h.below(4)];
        h.below(most)
    }
}
impl<T: Value + Plain> Argument for In<T> {
    fn make(h: &mut Hostility) -> Self {
        // SAFETY: null, misaligned, or memory that lives until the call is over.
        unsafe { In::new(h.filled()) }
    }
}
impl<T: Value + Plain> Argument for List<T> {
    fn make(h: &mut Hostility) -> Self {
        // SAFETY: as above.
        unsafe { List::new(h.filled()) }
    }
}
impl<T: Copy> Argument for Out<T> {
    fn make(h: &mut Hostility) -> Self {
        // SAFETY: as above.
        unsafe { Out::new(h.place()) }
    }
}
impl<T: Copy> Argument for OutList<T> {
    fn make(h: &mut Hostility) -> Self {
        // SAFETY: as above.
        unsafe { OutList::new(h.place()) }
    }
}
impl Argument for Text {
    fn make(h: &mut Hostility) -> Self {
        let text: &[u8] = match h.below(6) {
            0 => return const { unsafe { Text::new(std::ptr::null()) } },
            1 => b"",
            2 => b"caf\xE9",
            3 => b"no/such/place/x.step",
            _ => b"hostile.step",
        };
        h.texts.push(CString::new(text).unwrap());
        // SAFETY: the string lives until the call is over.
        unsafe { Text::new(h.texts.last().unwrap().as_ptr()) }
    }
}
impl<T: Object> Argument for Handle<T> {
    fn make(h: &mut Hostility) -> Self {
        let number = if h.wrong() {
            match h.below(4) {
                0 => 0,
                1 if !h.dead.is_empty() => {
                    let i = h.below(h.dead.len());
                    h.dead[i]
                }
                2 => h.rng.next_u64() as usize,
                _ => {
                    // Often an object of another kind.
                    let k = h.below(h.live.len());
                    let list = h.live.values().nth(k).unwrap();
                    list.first().copied().unwrap_or(2)
                }
            }
        } else {
            let n = h.live.get(T::NAME).map_or(0, Vec::len);
            let i = h.below(n.max(1));
            if n == 0 { 0 } else { h.live[T::NAME][i] }
        };
        if h.show && T::NAME == HwBody::NAME {
            let body = Handle::<HwBody>::from_number(number).get("it");
            if let Ok(b) = &body {
                // Files with every bit of the bodies, to go on with elsewhere.
                let file = format!("shown{number}.hw");
                std::fs::write(&file, heartwood_io::native([(b.body(), "")])).unwrap();
                eprintln!("saved as {file}");
            }
            eprintln!("{:#?}", body.map(|b| (b.bbox(), b)));
        }
        Handle::from_number(number)
    }
}
impl<T: Object> Argument for OutHandle<T> {
    fn make(h: &mut Hostility) -> Self {
        // Reports and notes may be left out, and many functions need that so far.
        let optional = [HwReport::NAME, HwBytes::NAME].contains(&T::NAME);
        let to =
            if optional && h.below(2) == 0 { std::ptr::null_mut() } else { h.place::<usize>() };
        if to.is_null() || !to.is_aligned() {
            h.bad_slot = true;
        } else {
            h.slots.push((T::NAME, to));
        }
        // SAFETY: as above. A handle is as large as a number.
        unsafe { OutHandle::new(to.cast()) }
    }
}

/// Calls a function with arguments that its types ask for.
trait Call<Args> {
    fn call(&self, h: &mut Hostility) -> HwStatus;
}
macro_rules! call {
    ($($a:ident)+) => {
        impl<$($a: Argument),+> Call<($($a,)+)> for extern "C" fn($($a),+) -> HwStatus {
            fn call(&self, h: &mut Hostility) -> HwStatus {
                self($($a::make(h)),+)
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

type Entry = (&'static str, Box<dyn Fn(&mut Hostility) -> HwStatus>);
/// The functions, sorted by how many arguments they have.
macro_rules! functions {
    ($($args:tt: $($f:ident)+;)+) => {
        vec![$($(functions!(@one $args $f)),+),+]
    };
    (@one ($($a:tt)+) $f:ident) => {
        (stringify!($f), Box::new(|h: &mut Hostility| {
            Call::call(&($f as extern "C" fn($($a),+) -> HwStatus), h)
        }))
    };
}
fn functions() -> Vec<Entry> {
    functions! {
        (_):
            hw_empty hw_audit;
        (_ _):
            hw_copy hw_profile_area hw_path_start_frame hw_path_length hw_mass hw_bounds
            hw_check hw_counts hw_mesh_view hw_mesh_drawing hw_mesh_measure hw_import_load
            hw_section_area hw_section_frame hw_section_profile hw_report_same
            hw_report_tolerance hw_versions_open hw_versions_count;
        (_ _ _):
            hw_sphere hw_union hw_subtract hw_intersect hw_offset_body hw_mirror hw_place hw_transform
            hw_profile_place hw_extrude hw_pipe hw_vertex hw_face hw_face_area hw_edge
            hw_mesh hw_bytes_view hw_import_read hw_import_counts hw_import_warning
            hw_import_tolerance hw_edge_length hw_distance hw_clash hw_group hw_section
            hw_picture_bytes
            hw_versions_get;
        (_ _ _ _):
            hw_cylinder hw_torus hw_union_all hw_delete_faces hw_rotate hw_scale hw_profile
            hw_path hw_path_rounded hw_extrude_between hw_extrude_drafted hw_revolve
            hw_closest hw_first_hits hw_faces hw_edges hw_vertices hw_shells hw_face_point
            hw_face_normal hw_mesh_face hw_mesh_range hw_mesh_bytes hw_mesh_save
            hw_import_body hw_import_bytes hw_import_save hw_find_face hw_find_edge
            hw_closer_than hw_group_nearest hw_group_closest hw_section_curves hw_split
            hw_report_changed hw_report_then hw_native_bytes hw_native_save
            hw_versions_append hw_picture_lines hw_image;
        (_ _ _ _ _):
            hw_block hw_cone hw_prism hw_translate hw_locate hw_face_edges hw_edge_point
            hw_tag_faces hw_step_bytes hw_step_save hw_boolean hw_subtract_all
            hw_group_clashes hw_report_runs hw_tube hw_find_faces hw_find_edges
            hw_round_points hw_draw hw_picture_points hw_offset_faces hw_shell hw_move_faces;
        (_ _ _ _ _ _):
            hw_audit_boolean hw_edge_line hw_section_line hw_report_before hw_draft
            hw_fillet hw_chamfer;
        (_ _ _ _ _ _ _):
            hw_ray_hits hw_report_after hw_boolean_all hw_hole;
    }
}

fn last_error() -> String {
    // SAFETY: the text stays until the next failure on this thread.
    unsafe { CStr::from_ptr(hw_last_error()) }.to_str().unwrap().to_owned()
}

/// Some objects of every kind.
fn stock(h: &mut Hostility) {
    fn add<T: Object>(h: &mut Hostility, make: impl FnOnce(OutHandle<T>) -> HwStatus) {
        let mut slot = Handle::<T>::NULL;
        // SAFETY: the place outlives the call.
        let status = make(unsafe { OutHandle::new(&mut slot) });
        assert_eq!(status, HW_OK, "{}", last_error());
        h.live.entry(T::NAME).or_default().push(slot.number());
    }
    // SAFETY: null pointers.
    let (world, no_points) = unsafe { (In::new(std::ptr::null()), List::new(std::ptr::null())) };
    add::<HwBody>(h, |o| hw_block(world, 3.0, 2.0, 4.0, o));
    add::<HwBody>(h, |o| hw_cylinder(world, 1.0, 3.0, o));
    add::<HwBody>(h, |o| hw_cone(world, 2.0, 1.0, 3.0, o));
    add::<HwBody>(h, |o| hw_sphere(world, 2.0, o));
    add::<HwBody>(h, |o| hw_torus(world, 3.0, 1.0, o));
    let circle = HwDraw { kind: HW_DRAW_CIRCLE, turn: 0, v: [3.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0] };
    let slot = HwDraw { kind: HW_DRAW_SLOT, turn: 0, v: [0.0, 0.0, 2.0, 0.0, 1.0, 0.0, 0.0] };
    for s in [circle, slot] {
        // SAFETY: one step.
        add::<HwProfile>(h, |o| hw_profile(world, unsafe { List::new(&s) }, 1, o));
    }
    add::<HwPath>(h, |o| hw_path_rounded(no_points, 0, 0.0, o));
    let points = [[0.0, 0.0, 0.0], [0.0, 0.0, 9.0], [9.0, 0.0, 9.0]];
    let points = points.map(|[x, y, z]| HwVec3 { x, y, z });
    for radius in [0.0, 4.0] {
        // SAFETY: three points.
        let list = unsafe { List::new(points.as_ptr()) };
        add::<HwPath>(h, |o| hw_path_rounded(list, 3, radius, o));
    }
    let body = Handle::<HwBody>::from_number(h.live[HwBody::NAME][0]);
    add::<HwReport>(h, |o| hw_report_same(body, o));
    let _ = std::fs::remove_file("stock.hw");
    // SAFETY: a text, one body and a null pointer.
    let (path, one, no_names) =
        unsafe { (Text::new(c"stock.hw".as_ptr()), List::new(&body), List::new(std::ptr::null())) };
    add::<HwVersions>(h, |o| hw_versions_open(path, o));
    let file = Handle::from_number(h.live[HwVersions::NAME][0]);
    assert_eq!(hw_versions_append(file, one, 1, no_names), HW_OK);
    add::<HwGroup>(h, |o| hw_group(one, 1, o));
    // SAFETY: null pointers.
    let (stay, iso) = unsafe { (List::new(std::ptr::null()), In::new(std::ptr::null())) };
    add::<HwPicture>(h, |o| hw_draw(one, stay, 1, iso, o));
    // SAFETY: a null pointer.
    add::<HwMesh>(h, |o| hw_mesh(body, unsafe { In::new(std::ptr::null()) }, o));
    // SAFETY: one body and null pointers.
    let (list, options, notes) = unsafe {
        let none = OutHandle::<HwBytes>::new(std::ptr::null_mut());
        (List::new(&body), In::new(std::ptr::null()), none)
    };
    add::<HwBytes>(h, |o| hw_step_bytes(list, 1, options, o, notes));
    let (mut data, mut size) = (std::ptr::null(), 0);
    let bytes = Handle::<HwBytes>::from_number(h.live[HwBytes::NAME][0]);
    // SAFETY: places on the stack, and then the bytes of a live buffer.
    unsafe {
        assert_eq!(hw_bytes_view(bytes, Out::new(&mut data), Out::new(&mut size)), HW_OK);
        add::<HwImport>(h, |o| hw_import_read(List::new(data), size, o));
        let broken = "ISO-10303-21;HEADER;ENDSEC;DATA;#1=MANIFOLD_SOLID_BREP('x',#2);ENDSEC;\
                      END-ISO-10303-21;";
        let list = List::new(broken.as_ptr());
        add::<HwImport>(h, |o| hw_import_read(list, broken.len(), o));
    }
}

fn free_all(h: &mut Hostility) {
    for n in std::mem::take(&mut h.live).into_values().flatten() {
        assert_eq!(hw_free(Handle::from_number(n)), HW_OK);
        h.dead.push(n);
    }
}

fn face_count(body: usize) -> usize {
    let mut n = 0;
    // SAFETY: a null pointer without room, and a place on the stack.
    let (none, n_out) = unsafe { (OutList::new(std::ptr::null_mut()), Out::new(&mut n)) };
    assert_eq!(hw_faces(Handle::from_number(body), none, 0, n_out), HW_OK);
    n
}

/// Ends the program when a call does not come back.
fn watch(seed: u64) -> Sender<(usize, &'static str)> {
    let (sender, receiver) = channel();
    let patience = std::env::var("HEARTWOOD_PATIENCE").map_or(PATIENCE, |n| n.parse().unwrap());
    std::thread::spawn(move || {
        let mut last = (0, "the start");
        loop {
            match receiver.recv_timeout(Duration::from_secs(patience)) {
                Ok(call) => last = call,
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    eprintln!("call {} of seed {seed}, {}, takes too long", last.0, last.1);
                    std::process::abort();
                }
            }
        }
    });
    sender
}

/// Runs calls and returns the mistakes inside the library that they found.
fn run(seed: u64, calls: usize) -> BTreeMap<String, (u64, usize)> {
    let functions = functions();
    let mut h = Hostility {
        rng: Rng::new(seed),
        level: 0.0,
        live: BTreeMap::new(),
        dead: Vec::new(),
        memory: Vec::new(),
        texts: Vec::new(),
        slots: Vec::new(),
        bad_slot: false,
        show: false,
    };
    let show = std::env::var("HEARTWOOD_SHOW").map_or(usize::MAX, |n| n.parse().unwrap());
    let progress = watch(seed);
    let mut found = BTreeMap::new();
    let mut statuses: BTreeMap<&str, BTreeMap<HwStatus, usize>> = BTreeMap::new();
    let mut slowest = (0.0, "", 0);
    for i in 0..calls {
        if i % 500 == 0 {
            free_all(&mut h);
            stock(&mut h);
            h.level = [0.02, 0.1, 0.4][i / 500 % 3];
        }
        let (name, f) = &functions[h.below(functions.len())];
        progress.send((i, *name)).unwrap();
        h.show = i == show;
        let time = Instant::now();
        let status = f(&mut h);
        let time = time.elapsed().as_secs_f64();
        if time > slowest.0 {
            slowest = (time, *name, i);
        }
        *statuses.entry(name).or_default().entry(status).or_default() += 1;
        assert!((HW_OK..=HW_ERROR_BLEND).contains(&status), "{name} gave {status}");
        if status != HW_OK {
            assert!(!last_error().is_empty());
        }
        if status == HW_ERROR_INTERNAL {
            found.entry(format!("{name}: {}", last_error())).or_insert((seed, i));
        }
        for (kind, slot) in std::mem::take(&mut h.slots) {
            // SAFETY: a number in memory of this call.
            let n = unsafe { slot.read() };
            if status != HW_OK {
                assert!(n == 0 || h.bad_slot, "{name} failed but left {n:#x}");
            } else if n != 0 {
                // Large ones would take most of the time.
                let keep = match kind {
                    HwBody::NAME => face_count(n) < 60,
                    HwMesh::NAME => {
                        let m = Handle::<HwMesh>::from_number(n).get("it").unwrap();
                        m.mesh.triangles.len() < 100_000
                    }
                    _ => true,
                };
                if keep {
                    h.live.entry(kind).or_default().push(n)
                } else {
                    assert_eq!(hw_free(Handle::from_number(n)), HW_OK);
                }
            }
        }
        h.bad_slot = false;
        h.memory.clear();
        h.texts.clear();
    }
    free_all(&mut h);
    println!("slowest call: {} with {:.3} s, call {}", slowest.1, slowest.0, slowest.2);
    for (name, s) in &statuses {
        // Every function must have worked and failed at times.
        println!("{name}: {s:?}");
        let tries: usize = s.values().sum();
        assert!(calls < 20_000 || tries > 50 && s.len() > 1, "{name}: {s:?}");
        // Random bytes are never a STEP file. `stock` has read real ones.
        let works = s.contains_key(&HW_OK) || *name == "hw_import_read";
        assert!(calls < 20_000 || works, "{name}: {s:?}");
    }
    found
}

#[test]
fn random_arguments_never_crash() {
    let calls = std::env::var("HEARTWOOD_FUZZ").map_or(40_000, |n| n.parse().unwrap());
    let seed = std::env::var("HEARTWOOD_SEED").map_or(1, |n| n.parse().unwrap());
    // Files are part of the arguments, so every run starts without any.
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("hostile{seed}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_current_dir(&dir).unwrap();
    let found = run(seed, calls);
    assert_eq!(hw_live_objects(), 0);
    assert!(found.is_empty(), "mistakes inside the library, with seed and call: {found:#?}");
}

#[test]
fn every_function_is_called() {
    let header = include_str!("../include/heartwood.h");
    let known: Vec<&str> = functions().iter().map(|f| f.0).collect();
    for s in header.split("HW_API HwStatus ").skip(1) {
        let (name, arguments) = s.split_once('(').unwrap();
        let count = arguments.split_once(')').unwrap().0.split(',').count();
        let line = vec!["_"; count].join(" ");
        assert!(
            name == "hw_free" || known.contains(&name),
            "add {name} to `functions` in this file, in the line of ({line})"
        );
    }
}
