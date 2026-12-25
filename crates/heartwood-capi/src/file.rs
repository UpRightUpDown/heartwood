//! Files, on disk and in memory.

use crate::args::*;
use crate::body::{bodies, copies};
use crate::fail::{Answer, Fail, bad, c_string, call};
use crate::mesh::MeshObject;
use crate::object::{HwBody, HwBytes, HwImport, HwMesh, HwVersions};
use crate::types::*;
use heartwood::Body;
use heartwood::mesh::Mesh;
use heartwood_io::{Contents, Format, ReadError, Versions};
use heartwood_step::{Assembly, Place, Schema, Unit, WriteOptions};
use std::collections::HashSet;
use std::ffi::{CString, c_char};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

/// Bytes with a zero after the last one.
pub struct BytesObject(Vec<u8>);

impl BytesObject {
    pub fn new(mut v: Vec<u8>) -> BytesObject {
        v.push(0);
        BytesObject(v)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_bytes_view(
    bytes: Handle<HwBytes>,
    data: Out<*const u8>,
    size: Out<usize>,
) -> HwStatus {
    call(|| {
        let bytes = bytes.get("the byte buffer")?;
        data.set(bytes.0.as_ptr(), "the place for the data")?;
        size.set(bytes.0.len() - 1, "the place for the size")
    })
}

/// Names the file in what went wrong with it.
fn about(path: &str, e: impl Into<Fail>) -> Fail {
    let e = e.into();
    Fail::new(e.status, format_args!("{path}: {}", e.text))
}

/// Writes a file, and returns notes about faces that other systems may reject.
type Filling = Box<dyn Fn(&mut dyn Write) -> io::Result<Vec<String>>>;

/// Bytes in memory. A file that is too large for it is an error. A plain vector would
/// end the program.
struct Memory(Vec<u8>);

impl Write for Memory {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.try_reserve(bytes.len()).map_err(|_| io::ErrorKind::OutOfMemory)?;
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn put_notes(to: OutHandle<HwBytes>, notes: &[String]) -> Answer {
    if to.is_null() || notes.is_empty() {
        return Ok(());
    }
    to.put(BytesObject::new(notes.join("\n").into_bytes()))
}

/// The contents of a file as an object.
fn in_memory(
    out: OutHandle<HwBytes>,
    notes: OutHandle<HwBytes>,
    file: impl FnOnce() -> Answer<Filling>,
) -> HwStatus {
    call(|| {
        let ready = out.clear();
        notes.clear_if_any()?;
        ready?;
        out.apart(notes)?;
        let mut data = Memory(Vec::new());
        put_notes(notes, &file()?(&mut data)?)?;
        out.put(BytesObject::new(data.0))
    })
}

/// The same on disk. An old file stays as it was when something goes wrong.
fn on_disk(
    path: Text,
    notes: OutHandle<HwBytes>,
    file: impl FnOnce() -> Answer<Filling>,
) -> HwStatus {
    call(|| {
        notes.clear_if_any()?;
        let (write, path) = (file()?, path.get("the path")?);
        let mut text = Vec::new();
        heartwood_io::save(Path::new(&path), |out| write(out).map(|t| text = t))
            .map_err(|e| about(&path, e))?;
        put_notes(notes, &text)
    })
}

// -------------------------------------------------------------------- meshes

fn mesh_file(meshes: List<Handle<HwMesh>>, count: usize, format: i32) -> Answer<Filling> {
    let format = match format {
        HW_FORMAT_STL => Format::Stl,
        HW_FORMAT_STL_TEXT => Format::StlText,
        HW_FORMAT_OBJ => Format::Obj,
        HW_FORMAT_PLY => Format::Ply,
        HW_FORMAT_GLB => Format::Glb,
        f => return bad(format_args!("there is no mesh format {f}")),
    };
    // SAFETY: the header of both callers asks for `count` meshes.
    let meshes = unsafe { meshes.slice(count, "the array of meshes")? };
    let get = |(i, m): (usize, &Handle<HwMesh>)| m.get(&format!("mesh {i}"));
    let meshes: Vec<_> = meshes.iter().enumerate().map(get).collect::<Answer<_>>()?;
    fn all(meshes: &[Arc<MeshObject>]) -> Vec<&Mesh> {
        meshes.iter().map(|m| &m.mesh).collect()
    }
    heartwood_io::check_file(&all(&meshes))?;
    Ok(Box::new(move |mut out| {
        heartwood_io::write_meshes(format, &all(&meshes), &mut out).map(|()| Vec::new())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh_bytes(
    meshes: List<Handle<HwMesh>>,
    count: usize,
    format: i32,
    out: OutHandle<HwBytes>,
) -> HwStatus {
    in_memory(out, OutHandle::NULL, || mesh_file(meshes, count, format))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh_save(
    meshes: List<Handle<HwMesh>>,
    count: usize,
    format: i32,
    path: Text,
) -> HwStatus {
    on_disk(path, OutHandle::NULL, || mesh_file(meshes, count, format))
}

// ---------------------------------------------------------------------- STEP

/// The options for the writer, and the names of the bodies.
fn step_options(options: In<HwStepOptions>) -> Answer<(WriteOptions, Option<List<Text>>)> {
    let mut opt = WriteOptions::default();
    if cfg!(target_family = "wasm") {
        opt.time = Some("1970-01-01T00:00:00".into());
    }
    let Some(o) = options.maybe("the STEP options")? else { return Ok((opt, None)) };
    if let Some(name) = o.name.maybe("the name")? {
        opt.name = name;
    }
    if let Some(time) = o.time.maybe("the time")? {
        opt.time = Some(time);
    }
    if tolerance(o.tolerance, "the tolerance")? > 0.0 {
        opt.tolerance = o.tolerance;
    }
    opt.schema = match o.schema {
        HW_AP214 => Schema::Ap214,
        HW_AP242 => Schema::Ap242,
        s => return bad(format_args!("there is no STEP schema {s}")),
    };
    opt.unit = match o.unit {
        HW_MILLIMETRES => Unit::Millimetre,
        HW_CENTIMETRES => Unit::Centimetre,
        HW_METRES => Unit::Metre,
        HW_INCHES => Unit::Inch,
        u => return bad(format_args!("there is no unit {u}")),
    };
    Ok((opt, (!o.names.is_null()).then_some(o.names)))
}

fn step_file(
    list: List<Handle<HwBody>>,
    count: usize,
    options: In<HwStepOptions>,
) -> Answer<Filling> {
    // SAFETY: the header of both callers asks for `count` bodies.
    let list = copies(unsafe { list.slice(count, "the array of bodies")? }, "body")?;
    let (opt, names) = step_options(options)?;
    let shared: HashSet<_> = list.iter().map(|b| Arc::as_ptr(b.original())).collect();
    let names = match names {
        // SAFETY: the header asks for as many names as bodies.
        Some(names) => unsafe { all_names(names, count)? },
        None if shared.len() == list.len() => {
            return Ok(Box::new(move |out| {
                let list: Vec<&Body> = list.iter().map(|b| b.body()).collect();
                heartwood_step::write(&list, &opt, out)
            }));
        }
        // One part cannot hold the same solid in several places, but an assembly can.
        None => vec![String::new(); count],
    };
    let named = Assembly::of_copies(&opt.name, names.iter().map(|n| &n[..]).zip(&list));
    Ok(Box::new(move |out| heartwood_step::write_assembly(&named, &opt, out)))
}

/// # Safety
///
/// The array has `count` entries unless the pointer is null.
unsafe fn all_names(names: List<Text>, count: usize) -> Answer<Vec<String>> {
    // SAFETY: the same promise.
    let names = unsafe { names.slice(count, "the array of names")? };
    let get = |(i, n): (usize, &Text)| n.get(&format!("name {i}"));
    names.iter().enumerate().map(get).collect()
}

/// An import with the names and the parts that it was read with.
fn import_file(import: Handle<HwImport>, options: In<HwStepOptions>) -> Answer<Filling> {
    let import = import.get("the import")?;
    let (opt, names) = step_options(options)?;
    if names.is_some() {
        return bad("an import has names of its own, so it takes none");
    }
    Ok(Box::new(move |out| heartwood_step::write_assembly(&import.assembly, &opt, out)))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_step_bytes(
    list: List<Handle<HwBody>>,
    count: usize,
    options: In<HwStepOptions>,
    out: OutHandle<HwBytes>,
    notes: OutHandle<HwBytes>,
) -> HwStatus {
    in_memory(out, notes, || step_file(list, count, options))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_step_save(
    list: List<Handle<HwBody>>,
    count: usize,
    options: In<HwStepOptions>,
    path: Text,
    notes: OutHandle<HwBytes>,
) -> HwStatus {
    on_disk(path, notes, || step_file(list, count, options))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_import_bytes(
    import: Handle<HwImport>,
    options: In<HwStepOptions>,
    out: OutHandle<HwBytes>,
    notes: OutHandle<HwBytes>,
) -> HwStatus {
    in_memory(out, notes, || import_file(import, options))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_import_save(
    import: Handle<HwImport>,
    options: In<HwStepOptions>,
    path: Text,
    notes: OutHandle<HwBytes>,
) -> HwStatus {
    on_disk(path, notes, || import_file(import, options))
}

/// What was read from a file, with its texts ready for C. Each solid is here
/// once, and its placed copies are made when they are asked for.
pub struct ImportObject {
    assembly: Assembly,
    placed: Vec<Place>,
    /// The names of all solids and then of all parts.
    names: Vec<CString>,
    warnings: Vec<CString>,
}

fn import(file: Contents) -> ImportObject {
    let Contents { assembly, placed, warnings, .. } = file;
    let solids = assembly.solids.iter().map(|s| &s.name);
    let names = solids.chain(assembly.parts.iter().map(|p| &p.name)).map(|n| c_string(n)).collect();
    let warnings = warnings.iter().map(|w| c_string(w)).collect();
    ImportObject { names, placed, warnings, assembly }
}

impl ImportObject {
    fn get(&self, index: usize) -> Answer<&Place> {
        self.placed.get(index).ok_or_else(|| no_entry("body", index, self.placed.len()))
    }
    /// The name of the solid, or else of its part.
    fn name(&self, p: &Place) -> &CString {
        let own = &self.names[p.solid];
        if own.is_empty() { &self.names[self.assembly.solids.len() + p.part] } else { own }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_import_read(
    data: List<u8>,
    size: usize,
    out: OutHandle<HwImport>,
) -> HwStatus {
    // SAFETY: the header asks for `size` bytes.
    make(out, || Ok(import(heartwood_io::read(unsafe { data.slice(size, "the data")? }, true)?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_import_load(path: Text, out: OutHandle<HwImport>) -> HwStatus {
    make(out, || {
        let path = path.get("the path")?;
        let data = heartwood_io::load(Path::new(&path)).map_err(|e| about(&path, e))?;
        Ok(import(heartwood_io::read(&data, true).map_err(|e| about(&path, e))?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_import_counts(
    import: Handle<HwImport>,
    bodies: Out<usize>,
    warnings: Out<usize>,
) -> HwStatus {
    call(|| {
        let import = import.get("the import")?;
        bodies.set(import.placed.len(), "the place for the number of bodies")?;
        warnings.set(import.warnings.len(), "the place for the number of warnings")
    })
}

fn no_entry(what: &str, index: usize, len: usize) -> Fail {
    Fail::new(HW_ERROR_NOT_FOUND, format_args!("there is no {what} {index}, only {len}"))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_import_body(
    import: Handle<HwImport>,
    index: usize,
    out: OutHandle<HwBody>,
    name: Out<*const c_char>,
) -> HwStatus {
    call(|| {
        out.clear_if_any()?;
        let import = import.get("the import")?;
        let place = import.get(index)?;
        name.offer(import.name(place).as_ptr(), "the place for the name")?;
        if out.is_null() { Ok(()) } else { out.put(import.assembly.body(place)) }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_import_tolerance(
    import: Handle<HwImport>,
    index: usize,
    out: Out<f64>,
) -> HwStatus {
    call(|| {
        let import = import.get("the import")?;
        out.set(import.assembly.tolerance(import.get(index)?), "the place for the tolerance")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_import_warning(
    import: Handle<HwImport>,
    index: usize,
    text: Out<*const c_char>,
) -> HwStatus {
    call(|| {
        let import = import.get("the import")?;
        let len = import.warnings.len();
        let warning = import.warnings.get(index).ok_or_else(|| no_entry("warning", index, len))?;
        text.set(warning.as_ptr(), "the place for the text")
    })
}

// ------------------------------------------------------- files of Heartwood

/// Bodies with their names. Without an array of names they have none.
///
/// # Safety
///
/// Both arrays have `count` entries unless their pointer is null.
unsafe fn named(
    list: List<Handle<HwBody>>,
    count: usize,
    names: List<Text>,
) -> Answer<Vec<(String, Body)>> {
    // SAFETY: the same promise.
    let (list, names) = unsafe {
        let list = bodies(list.slice(count, "the array of bodies")?, "body")?;
        let names = match names.is_null() {
            true => vec![String::new(); count],
            false => all_names(names, count)?,
        };
        (list, names)
    };
    Ok(names.into_iter().zip(list).collect())
}

fn native_file(list: List<Handle<HwBody>>, count: usize, names: List<Text>) -> Answer<Filling> {
    // SAFETY: the header of both callers asks for `count` bodies and names.
    let list = unsafe { named(list, count, names)? };
    let bytes = heartwood_io::native(list.iter().map(|(name, b)| (b, &name[..])));
    Ok(Box::new(move |out| out.write_all(&bytes).map(|()| Vec::new())))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_native_bytes(
    list: List<Handle<HwBody>>,
    count: usize,
    names: List<Text>,
    out: OutHandle<HwBytes>,
) -> HwStatus {
    in_memory(out, OutHandle::NULL, || native_file(list, count, names))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_native_save(
    list: List<Handle<HwBody>>,
    count: usize,
    names: List<Text>,
    path: Text,
) -> HwStatus {
    on_disk(path, OutHandle::NULL, || native_file(list, count, names))
}

/// The one kind of object that changes, so one thread at a time uses it.
pub struct VersionsObject {
    path: String,
    file: Mutex<Versions>,
}

impl VersionsObject {
    fn with<T>(&self, f: impl FnOnce(&mut Versions) -> Result<T, ReadError>) -> Answer<T> {
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut file).map_err(|e| about(&self.path, e))
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_versions_open(path: Text, out: OutHandle<HwVersions>) -> HwStatus {
    make(out, || {
        let path = path.get("the path")?;
        let file = Versions::open(Path::new(&path)).map_err(|e| about(&path, e))?;
        Ok(VersionsObject { path, file: Mutex::new(file) })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_versions_count(file: Handle<HwVersions>, out: Out<usize>) -> HwStatus {
    call(|| {
        let count = file.get("the file")?.with(|f| Ok(f.len()))?;
        out.set(count, "the place for the number")
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_versions_get(
    file: Handle<HwVersions>,
    index: usize,
    out: OutHandle<HwImport>,
) -> HwStatus {
    make(out, || Ok(import(file.get("the file")?.with(|f| f.get(index, true))?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_versions_append(
    file: Handle<HwVersions>,
    list: List<Handle<HwBody>>,
    count: usize,
    names: List<Text>,
) -> HwStatus {
    call(|| {
        let file = file.get("the file")?;
        // SAFETY: the header asks for `count` bodies and names.
        let list = unsafe { named(list, count, names)? };
        file.with(|f| f.append(list))
    })
}
