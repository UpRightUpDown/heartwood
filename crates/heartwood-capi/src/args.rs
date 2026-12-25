//! Arguments as they come from C, and what is checked about them.
//!
//! Every type here is a plain pointer in memory. A value of it is made by a C
//! caller, who promises what the header says, or by the unsafe `new`, whose
//! caller promises the same. So reading through it is sound once it is known to
//! be neither null nor misaligned.

use crate::fail::{Answer, Fail, bad};
use crate::object::{HwBody, HwBytes, HwReport, Object};
use crate::types::*;
use heartwood::TOL;
use heartwood::math::vec::vec3;
use heartwood::math::{Frame, Vec3};
use heartwood::report::Made;
use heartwood_io::Number;
use std::ffi::{CStr, c_char};
use std::ptr;
use std::sync::Arc;

pub use heartwood_io::REACH;

/// Types without padding rules or forbidden values that matter to a reader.
///
/// # Safety
///
/// Every pattern of bits that a C program can write must be a valid value.
pub unsafe trait Plain: Copy {}

macro_rules! plain {
    ($($t:ty),+ $(,)?) => {$(
        // SAFETY: made of integers, floats and raw pointers only.
        unsafe impl Plain for $t {}
    )+};
}
plain!(
    u8,
    u32,
    u64,
    usize,
    f64,
    Text,
    HwVec2,
    HwVec3,
    HwFrame,
    HwAxis,
    HwTransform,
    HwDraw,
    HwStep
);
plain!(
    HwMeshOptions,
    HwStepOptions,
    HwHole,
    HwFaceFilter,
    HwEdgeFilter,
    HwViewOptions,
    HwImageOptions
);
// SAFETY: a raw pointer.
unsafe impl<T: Object> Plain for Handle<T> {}
// SAFETY: a raw pointer.
unsafe impl<T: Copy> Plain for In<T> {}
// SAFETY: a raw pointer.
unsafe impl<T: Copy> Plain for List<T> {}

fn aligned<T>(p: *const T, what: &str) -> Answer {
    if p.is_null() {
        return bad(format_args!("{what} is null"));
    }
    if !p.is_aligned() {
        return bad(format_args!("{what} is not aligned"));
    }
    Ok(())
}

/// `const T *`: one value to read.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct In<T>(*const T);

impl<T: Plain> In<T> {
    /// # Safety
    ///
    /// `p` is null, or can be read for as long as the value is used.
    pub const unsafe fn new(p: *const T) -> In<T> {
        In(p)
    }
    pub fn get(self, what: &str) -> Answer<T> {
        aligned(self.0, what)?;
        // SAFETY: not null and aligned, and then readable by the promise of `new`.
        Ok(unsafe { self.0.read() })
    }
    /// `None` for a null pointer.
    pub fn maybe(self, what: &str) -> Answer<Option<T>> {
        if self.0.is_null() { Ok(None) } else { self.get(what).map(Some) }
    }
}

/// `const T *`: an array to read, whose length is another argument.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct List<T>(*const T);

impl<T: Plain> List<T> {
    /// # Safety
    ///
    /// `p` is null, or can be read for as long as the value is used.
    pub const unsafe fn new(p: *const T) -> List<T> {
        List(p)
    }
    pub fn is_null(self) -> bool {
        self.0.is_null()
    }
    /// # Safety
    ///
    /// The array has `count` entries unless the pointer is null, and nobody
    /// writes to them while the result is used.
    pub unsafe fn slice<'a>(self, count: usize, what: &str) -> Answer<&'a [T]> {
        if count == 0 {
            return Ok(&[]);
        }
        aligned(self.0, what)?;
        if count > isize::MAX as usize / size_of::<T>() {
            return bad(format_args!("{what} cannot have {count} entries"));
        }
        // SAFETY: not null, aligned and not too long, and the rest is the promise
        // of the caller.
        Ok(unsafe { std::slice::from_raw_parts(self.0, count) })
    }
}

/// `T *`: a place for one result.
#[repr(transparent)]
pub struct Out<T>(*mut T);

impl<T> Clone for Out<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Out<T> {}

impl<T: Copy> Out<T> {
    /// # Safety
    ///
    /// `p` is null, or can be written to for as long as the value is used.
    pub const unsafe fn new(p: *mut T) -> Out<T> {
        Out(p)
    }
    /// Fails early, before any work is done for a result without a place.
    pub fn ready(self, what: &str) -> Answer {
        aligned(self.0, what)
    }
    pub fn set(self, value: T, what: &str) -> Answer {
        aligned(self.0, what)?;
        // SAFETY: not null and aligned, and then writable by the promise of `new`.
        unsafe { self.0.write(value) };
        Ok(())
    }
    /// Does nothing for a null pointer.
    pub fn offer(self, value: T, what: &str) -> Answer {
        if self.0.is_null() { Ok(()) } else { self.set(value, what) }
    }
}

/// `T *`: an array for results, whose length is another argument.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct OutList<T>(*mut T);

impl<T: Copy> OutList<T> {
    /// # Safety
    ///
    /// `p` is null, or can be written to for as long as the value is used.
    pub const unsafe fn new(p: *mut T) -> OutList<T> {
        OutList(p)
    }
    pub fn is_null(self) -> bool {
        self.0.is_null()
    }

    /// Prepares for writing at most `capacity` entries.
    ///
    /// # Safety
    ///
    /// The array has `capacity` entries unless the pointer is null, and nobody
    /// else uses them during the call.
    pub unsafe fn room(self, capacity: usize, what: &str) -> Answer<Room<T>> {
        if capacity > 0 {
            aligned(self.0, what)?;
            if capacity > isize::MAX as usize / size_of::<T>() {
                return bad(format_args!("{what} cannot have {capacity} entries"));
            }
        }
        Ok(Room { to: self.0, capacity, used: 0 })
    }

    /// Writes a list the way the header describes: as much as fits, and the full
    /// number to `count`.
    ///
    /// # Safety
    ///
    /// As for [`OutList::room`].
    pub unsafe fn fill(
        self,
        capacity: usize,
        count: Out<usize>,
        items: impl IntoIterator<Item = T>,
    ) -> Answer {
        count.ready("the place for the count")?;
        // SAFETY: the same promise.
        let mut room = unsafe { self.room(capacity, "the array")? };
        items.into_iter().for_each(|x| room.push(x));
        room.finish(count, "the place for the count")
    }
}

/// An array that is being filled.
pub struct Room<T> {
    to: *mut T,
    capacity: usize,
    used: usize,
}

impl<T: Copy> Room<T> {
    #[inline]
    pub fn push(&mut self, value: T) {
        if self.used < self.capacity {
            // SAFETY: within the capacity that `room` was promised.
            unsafe { self.to.add(self.used).write(value) };
        }
        self.used += 1;
    }
    /// How many entries there are, whether they fitted or not.
    pub fn used(&self) -> usize {
        self.used
    }
    pub fn finish(self, count: Out<usize>, what: &str) -> Answer {
        count.set(self.used, what)?;
        if self.capacity > 0 && self.used > self.capacity {
            return Err(Fail::new(
                HW_ERROR_ROOM,
                format_args!("the array has room for {} of {} entries", self.capacity, self.used),
            ));
        }
        Ok(())
    }
}

/// `const char *`: a string that ends in a zero.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Text(*const c_char);

impl Text {
    /// # Safety
    ///
    /// `p` is null, or a string that ends in a zero and stays as it is for as long
    /// as the value is used.
    pub const unsafe fn new(p: *const c_char) -> Text {
        Text(p)
    }
    /// `None` for a null pointer.
    pub fn maybe(self, what: &str) -> Answer<Option<String>> {
        if self.0.is_null() {
            return Ok(None);
        }
        // SAFETY: not null, and then a string by the promise of `new`.
        match unsafe { CStr::from_ptr(self.0) }.to_str() {
            Ok(s) => Ok(Some(s.to_owned())),
            Err(_) => bad(format_args!("{what} is not UTF-8")),
        }
    }
    pub fn get(self, what: &str) -> Answer<String> {
        self.maybe(what)?.map_or_else(|| bad(format_args!("{what} is null")), Ok)
    }
}

/// `const HwBody *` and the like. Never followed, so any value is safe.
#[repr(transparent)]
pub struct Handle<T>(*const T);

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Handle<T> {}

impl<T: Object> Handle<T> {
    pub const NULL: Handle<T> = Handle(ptr::null());

    pub fn from_number(n: usize) -> Handle<T> {
        Handle(ptr::without_provenance(n))
    }
    pub fn number(self) -> usize {
        self.0.addr()
    }
    pub fn get(self, what: &str) -> Answer<Arc<T::Real>> {
        crate::object::find::<T>(self.number(), what)
    }
}

/// `HwBody **` and the like: a place for a new object.
#[repr(transparent)]
pub struct OutHandle<T>(Out<Handle<T>>);

impl<T> Clone for OutHandle<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for OutHandle<T> {}

impl<T: Object> OutHandle<T> {
    /// For a result that nobody asked for.
    pub const NULL: OutHandle<T> = OutHandle(Out(ptr::null_mut()));

    /// # Safety
    ///
    /// `p` is null, or can be written to for as long as the value is used.
    pub const unsafe fn new(p: *mut Handle<T>) -> OutHandle<T> {
        // SAFETY: the same promise.
        OutHandle(unsafe { Out::new(p) })
    }
    pub fn is_null(self) -> bool {
        self.0.0.is_null()
    }
    /// Null until there is an object.
    pub fn clear(self) -> Answer {
        self.0.set(Handle::NULL, "the place for the result")
    }
    /// Fails when two results would go to one place. The first would be lost there, and
    /// nobody could release it. A null place is no place.
    pub fn apart<U: Object>(self, other: OutHandle<U>) -> Answer {
        if !self.is_null() && self.0.0.addr() == other.0.0.addr() {
            return bad("two results have the same place, and the first one would be lost");
        }
        Ok(())
    }
    /// The same for a result that may be left out.
    pub fn clear_if_any(self) -> Answer {
        if self.is_null() { Ok(()) } else { self.clear() }
    }
    pub fn put(self, value: impl Into<T::Real>) -> Answer {
        self.put_shared(Arc::new(value.into()))
    }
    pub fn put_shared(self, value: Arc<T::Real>) -> Answer {
        self.0.ready("the place for the result")?;
        self.0.set(crate::object::add::<T>(value), "the place for the result")
    }
}

/// The pattern of most functions: `work` makes one object from the arguments.
pub fn make<T: Object, V: Into<T::Real>>(
    out: OutHandle<T>,
    work: impl FnOnce() -> Answer<V>,
) -> crate::types::HwStatus {
    crate::fail::call(|| {
        out.clear()?;
        out.put(work()?)
    })
}

/// The same for an operation that says what it did to faces, edges and vertices. A
/// caller who does not want to know passes no place for the report.
pub fn make_reported(
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
    work: impl FnOnce() -> Answer<Made>,
) -> crate::types::HwStatus {
    crate::fail::call(|| {
        let ready = out.clear();
        report.clear_if_any()?;
        ready?;
        out.apart(report)?;
        let made = work()?;
        if !report.is_null() {
            report.put(made.report)?;
        }
        out.put(made.body)
    })
}

/// For an operation whose kernel function returns a bare body so far. When it returns
/// a [`Made`], call [`make_reported`] instead.
pub fn make_unreported(
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
    work: impl FnOnce() -> Answer<heartwood::Body>,
) -> crate::types::HwStatus {
    make_reported(out, report, || {
        if !report.is_null() {
            return bad("this operation gives no report yet; pass NULL for it");
        }
        let body = work()?;
        Ok(Made { report: heartwood::report::Report::same(&body), body })
    })
}

/// For an operation that has something to say about its result besides the result. The
/// kernel gives no report for these operations so far.
pub fn make_noted(
    out: OutHandle<HwBody>,
    report: OutHandle<HwReport>,
    notes: OutHandle<HwBytes>,
    work: impl FnOnce() -> Answer<(heartwood::Body, Option<String>)>,
) -> crate::types::HwStatus {
    crate::fail::call(|| {
        let ready = out.clear();
        let others = report.clear_if_any();
        notes.clear_if_any()?;
        others?;
        ready?;
        out.apart(report)?;
        out.apart(notes)?;
        report.apart(notes)?;
        if !report.is_null() {
            return bad("this operation gives no report yet; pass NULL for it");
        }
        let (body, note) = work()?;
        if let (Some(note), false) = (note, notes.is_null()) {
            notes.put(crate::file::BytesObject::new(note.into_bytes()))?;
        }
        out.put(body)
    })
}

// ------------------------------------------------------------------- numbers

/// A coordinate, height or shift.
pub fn number(x: f64, what: &str) -> Answer<f64> {
    if !x.is_finite() {
        return bad(format_args!("{what} is not a finite number"));
    }
    if x.abs() > REACH {
        let x = Number(x);
        return bad(format_args!("{what} is {x}, beyond the largest size of {REACH:e}"));
    }
    Ok(x)
}

/// A length that must be there.
pub fn size(x: f64, what: &str) -> Answer<f64> {
    if number(x, what)? <= TOL {
        let (x, least) = (Number(x), Number(TOL));
        return bad(format_args!("{what} is {x}, but must be larger than {least}"));
    }
    Ok(x)
}

/// An angle or factor.
pub fn finite(x: f64, what: &str) -> Answer<f64> {
    if x.is_finite() { Ok(x) } else { bad(format_args!("{what} is not a finite number")) }
}

/// A tolerance, which may be zero.
pub fn tolerance(x: f64, what: &str) -> Answer<f64> {
    if x >= 0.0 {
        return number(x, what);
    }
    bad(format_args!("{what} is {}, but must be zero or more", Number(x)))
}

pub fn point(p: HwVec3, what: &str) -> Answer<Vec3> {
    for x in [p.x, p.y, p.z] {
        number(x, what)?;
    }
    Ok(vec3(p.x, p.y, p.z))
}

/// A unit vector along `d`.
pub fn direction(d: HwVec3, what: &str) -> Answer<Vec3> {
    let most = d.x.abs().max(d.y.abs()).max(d.z.abs());
    // Not a number is lost by `max`, but not by the length.
    let unit = vec3(d.x / most, d.y / most, d.z / most).try_unit();
    match unit {
        Some(d) if most.is_finite() => Ok(d),
        _ => bad(format_args!(
            "{what} has no direction, because it is ({}, {}, {})",
            Number(d.x),
            Number(d.y),
            Number(d.z)
        )),
    }
}

/// The frame, or the world frame for a null pointer.
pub fn frame(f: In<HwFrame>) -> Answer<Frame> {
    f.maybe("the frame")?.map_or(Ok(Frame::WORLD), |f| as_frame(&f))
}

pub fn as_frame(f: &HwFrame) -> Answer<Frame> {
    let origin = point(f.origin, "the origin of the frame")?;
    let z = direction(f.z, "the z axis of the frame")?;
    let x = direction(f.x, "the x axis of the frame")?;
    if x.cross(z).norm() < 1e-9 {
        return bad("the x and z axes of the frame are parallel");
    }
    Ok(Frame::from_zx(origin, z, x))
}

/// Origin and unit direction.
pub fn axis(a: In<HwAxis>, what: &str) -> Answer<(Vec3, Vec3)> {
    let a = a.get(what)?;
    Ok((point(a.origin, what)?, direction(a.direction, what)?))
}
