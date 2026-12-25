//! Objects that C knows by number.

use crate::args::Handle;
use crate::fail::{Answer, Fail, bad, call};
use crate::types::*;
use heartwood::Placed;
use heartwood::report::Report;
use heartwood::sweep::Profile;
use std::any::Any;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// A kind of object: its name in C and what it stands for.
pub trait Object: 'static {
    type Real: Any + Send + Sync;
    const NAME: &'static str;
}

macro_rules! objects {
    ($($c:ident => $real:ty, $name:literal;)+) => {
        /// What an object is, as a sentence names it.
        fn name(object: &dyn Any) -> &'static str {
            $(if object.is::<$real>() {
                return $name;
            })+
            "an object"
        }
    $(
        /// Never made. C sees pointers to it.
        #[repr(C)]
        pub struct $c([u8; 0]);
        impl Object for $c {
            type Real = $real;
            const NAME: &'static str = $name;
        }
    )+};
}
objects! {
    HwBody => Placed, "a body";
    HwProfile => Profile, "a profile";
    HwPath => crate::sweep::PathObject, "a path";
    HwMesh => crate::mesh::MeshObject, "a mesh";
    HwImport => crate::file::ImportObject, "an import";
    HwBytes => crate::file::BytesObject, "a byte buffer";
    HwVersions => crate::file::VersionsObject, "a file with versions";
    HwGroup => crate::relate::GroupObject, "a group";
    HwSection => crate::relate::SectionObject, "a section";
    HwReport => Report, "a report";
    HwPicture => crate::view::PictureObject, "a picture";
}

/// The numbers are spread out already.
#[derive(Default)]
struct Spread(u64);
impl Hasher for Spread {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.write_usize(b as usize));
    }
    fn write_usize(&mut self, n: usize) {
        self.0 = (self.0 ^ n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

type Entry = Arc<dyn Any + Send + Sync>;
type Table = RwLock<Option<HashMap<usize, Entry, BuildHasherDefault<Spread>>>>;

/// Several tables, so that threads rarely wait for each other.
const TABLES: usize = 16;
static OBJECTS: [Table; TABLES] = [const { RwLock::new(None) }; TABLES];
static NEXT: AtomicUsize = AtomicUsize::new(1);

/// Objects have odd numbers. Addresses of structures are even, so passing one by
/// mistake never finds an object.
fn table(number: usize) -> &'static Table {
    &OBJECTS[(number >> 1) % TABLES]
}

pub fn add<T: Object>(value: Arc<T::Real>) -> Handle<T> {
    loop {
        let number = NEXT.fetch_add(1, Ordering::Relaxed) << 1 | 1;
        // A thread cannot leave a table half changed.
        let mut table = table(number).write().unwrap_or_else(PoisonError::into_inner);
        // Numbers start again after 2^31 objects on 32 bit systems.
        if let std::collections::hash_map::Entry::Vacant(e) =
            table.get_or_insert_default().entry(number)
        {
            e.insert(value);
            return Handle::from_number(number);
        }
    }
}

pub fn find<T: Object>(number: usize, what: &str) -> Answer<Arc<T::Real>> {
    if number == 0 {
        return bad(format_args!("{what} is null"));
    }
    let table = table(number).read().unwrap_or_else(PoisonError::into_inner);
    let entry = table.as_ref().and_then(|t| t.get(&number)).cloned();
    drop(table);
    let Some(entry) = entry else {
        let text = format_args!("{what} is not a live object; it may have been freed");
        return Err(Fail::new(HW_ERROR_HANDLE, text));
    };
    entry.downcast().map_err(|e| {
        let text = format_args!("{what} is {}, but {} is needed", name(&*e), T::NAME);
        Fail::new(HW_ERROR_HANDLE, text)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_free(object: Handle<HwBody>) -> HwStatus {
    call(|| {
        let number = object.number();
        if number == 0 {
            return Ok(());
        }
        let mut table = table(number).write().unwrap_or_else(PoisonError::into_inner);
        let entry = table.as_mut().and_then(|t| t.remove(&number));
        // Large bodies take a while to take apart, which must not keep others
        // waiting.
        drop(table);
        match entry {
            Some(_) => Ok(()),
            None => Err(Fail::new(HW_ERROR_HANDLE, "not a live object; it may have been freed")),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_live_objects() -> usize {
    let count = |t: &Table| {
        t.read().unwrap_or_else(PoisonError::into_inner).as_ref().map_or(0, HashMap::len)
    };
    OBJECTS.iter().map(count).sum()
}
