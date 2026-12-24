//! Files, on disk and in memory.

use crate::args::*;
use crate::body::bodies;
use crate::fail::{Answer, Fail, bad, c_string, call};
use crate::object::{HwBody, HwBytes, HwImport, HwMesh};
use crate::types::*;
use heartwood_io::{Format, REACH};
use heartwood_step::{Assembly, Placed, Schema, Unit, WriteOptions};
use std::ffi::{CString, c_char};
use std::io::{self, Write};
use std::path::Path;

/// Bytes with a zero after the last one.
pub struct BytesObject(Vec<u8>);

impl BytesObject {
    fn new(mut v: Vec<u8>) -> BytesObject {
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
fn about(path: &str, e: io::Error) -> Fail {
    Fail::new(HW_ERROR_FILE, format_args!("{path}: {e}"))
}

/// Writes a file, and returns notes about faces that other systems may reject.
type Contents = Box<dyn Fn(&mut dyn Write) -> io::Result<Vec<String>>>;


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
    file: impl FnOnce() -> Answer<Contents>,
) -> HwStatus {
    call(|| {
        let ready = out.clear();
        notes.clear_if_any()?;
        ready?;
        let mut data = Vec::new();
        put_notes(notes, &file()?(&mut data)?)?;
        out.put(BytesObject::new(data))
    })
}

/// The same on disk. An old file stays as it was when something goes wrong.
fn on_disk(
    path: Text,
    notes: OutHandle<HwBytes>,
    file: impl FnOnce() -> Answer<Contents>,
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

fn mesh_file(meshes: List<Handle<HwMesh>>, count: usize, format: i32) -> Answer<Contents> {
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
    Ok(Box::new(move |mut out| {
        let done = match &meshes[..] {
            [one] => heartwood_io::write_meshes(format, std::slice::from_ref(&one.mesh), &mut out),
            _ => {
                let all: Vec<_> = meshes.iter().map(|m| m.mesh.clone()).collect();
                heartwood_io::write_meshes(format, &all, &mut out)
            }
        };
        done.map(|()| Vec::new())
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
) -> Answer<Contents> {
    // SAFETY: the header of both callers asks for `count` bodies.
    let list = bodies(unsafe { list.slice(count, "the array of bodies")? }, "body")?;
    let (opt, names) = step_options(options)?;
    let Some(names) = names else {
        return Ok(Box::new(move |out| {
            heartwood_step::write(&list.iter().collect::<Vec<_>>(), &opt, out)
        }));
    };
    // SAFETY: the header asks for as many names as bodies.
    let names = unsafe { names.slice(count, "the array of names")? };
    let get = |(i, n): (usize, &Text)| n.get(&format!("name {i}"));
    let names: Vec<String> = names.iter().enumerate().map(get).collect::<Answer<_>>()?;
    let named = Assembly::of(&opt.name, names.iter().map(|n| &n[..]).zip(&list));
    Ok(Box::new(move |out| heartwood_step::write_assembly(&named, &opt, out)))
}

/// An import with the names and the parts that it was read with.
fn import_file(import: Handle<HwImport>, options: In<HwStepOptions>) -> Answer<Contents> {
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
    placed: Vec<Placed>,
    /// The names of all solids and then of all parts.
    names: Vec<CString>,
    warnings: Vec<CString>,
}

fn import(data: &[u8]) -> Answer<ImportObject> {
    let (assembly, warnings) = heartwood_step::read_assembly(data, &Default::default())?;
    let placed = assembly.placed();
    let mut warnings: Vec<_> = warnings.iter().map(|w| c_string(&w.to_string())).collect();
    warnings.extend(far_solids(&assembly, &placed).map(|text| c_string(&text)));
    let solids = assembly.solids.iter().map(|s| &s.name);
    let names = solids.chain(assembly.parts.iter().map(|p| &p.name)).map(|n| c_string(n));
    Ok(ImportObject { names: names.collect(), placed, warnings, assembly })
}

/// A sentence for each solid that is too far out in one of its places.
fn far_solids(a: &Assembly, placed: &[Placed]) -> impl Iterator<Item = String> {
    let boxes: Vec<_> = a.solids.iter().map(|s| s.body.bbox()).collect();
    let mut far = vec![(REACH, None); boxes.len()];
    for p in placed.iter().filter(|p| !boxes[p.solid].is_empty()) {
        // A turned box can be larger than the box of the turned solid, so only
        // the solid itself tells.
        let ends = boxes[p.solid].corners().map(|c| p.motion.point(c));
        let most = ends.iter().flat_map(|c| [c.x, c.y, c.z]).fold(0.0, |m: f64, x| m.max(x.abs()));
        if most > far[p.solid].0 {
            far[p.solid] = (most, Some(p));
        }
    }
    far.into_iter().filter_map(|(_, p)| heartwood_io::reach_warning(&a.body(p?)))
}

impl ImportObject {
    fn get(&self, index: usize) -> Answer<&Placed> {
        self.placed.get(index).ok_or_else(|| no_entry("body", index, self.placed.len()))
    }
    /// The name of the solid, or else of its part.
    fn name(&self, p: &Placed) -> &CString {
        let own = &self.names[p.solid];
        if own.is_empty() { &self.names[self.assembly.solids.len() + p.part] } else { own }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_step_read(data: List<u8>, size: usize, out: OutHandle<HwImport>) -> HwStatus {
    // SAFETY: the header asks for `size` bytes.
    make(out, || import(unsafe { data.slice(size, "the data")? }))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_step_load(path: Text, out: OutHandle<HwImport>) -> HwStatus {
    make(out, || {
        let path = path.get("the path")?;
        import(&heartwood_io::load(Path::new(&path)).map_err(|e| about(&path, e))?)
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
