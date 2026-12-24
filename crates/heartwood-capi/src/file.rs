//! Files, on disk and in memory.

use crate::args::*;
use crate::body::bodies;
use crate::fail::{Answer, Fail, bad, c_string, call};
use crate::object::{HwBody, HwBytes, HwImport, HwMesh};
use crate::types::*;
use heartwood::Body;
use heartwood_io::Format;
use heartwood_step::{Schema, WriteOptions};
use std::ffi::{CString, c_char};
use std::sync::Arc;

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
fn about(path: &str, e: std::io::Error) -> Fail {
    Fail::new(HW_ERROR_FILE, format_args!("{path}: {e}"))
}

fn save(path: Text, data: &[u8]) -> Answer {
    let path = path.get("the path")?;
    std::fs::write(&path, data).map_err(|e| about(&path, e))
}

// -------------------------------------------------------------------- meshes

fn mesh_file(meshes: List<Handle<HwMesh>>, count: usize, format: i32) -> Answer<Vec<u8>> {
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
    let mut out = Vec::new();
    if let [one] = meshes {
        let one = one.get("the mesh")?;
        heartwood_io::write_meshes(format, std::slice::from_ref(&one.mesh), &mut out)?;
    } else {
        let get = |(i, m): (usize, &Handle<HwMesh>)| Ok(m.get(&format!("mesh {i}"))?.mesh.clone());
        let list: Vec<_> = meshes.iter().enumerate().map(get).collect::<Answer<_>>()?;
        heartwood_io::write_meshes(format, &list, &mut out)?;
    }
    Ok(out)
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh_bytes(
    meshes: List<Handle<HwMesh>>,
    count: usize,
    format: i32,
    out: OutHandle<HwBytes>,
) -> HwStatus {
    make(out, || Ok(BytesObject::new(mesh_file(meshes, count, format)?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_mesh_save(
    meshes: List<Handle<HwMesh>>,
    count: usize,
    format: i32,
    path: Text,
) -> HwStatus {
    call(|| save(path, &mesh_file(meshes, count, format)?))
}

// ---------------------------------------------------------------------- STEP

/// The file, and the notes about faces that other systems may reject.
fn step_file(
    list: List<Handle<HwBody>>,
    count: usize,
    options: In<HwStepOptions>,
) -> Answer<(Vec<u8>, Vec<String>)> {
    // SAFETY: the header of both callers asks for `count` bodies.
    let list = bodies(unsafe { list.slice(count, "the array of bodies")? }, "body")?;
    let mut opt = WriteOptions::default();
    if cfg!(target_family = "wasm") {
        opt.time = Some("1970-01-01T00:00:00".into());
    }
    if let Some(o) = options.maybe("the STEP options")? {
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
    }
    let mut out = Vec::new();
    let refs: Vec<&Body> = list.iter().collect();
    let notes = heartwood_step::write(&refs, &opt, &mut out)?;
    Ok((out, notes))
}

fn put_notes(to: OutHandle<HwBytes>, notes: &[String]) -> Answer {
    if to.is_null() || notes.is_empty() {
        return Ok(());
    }
    to.put(BytesObject::new(notes.join("\n").into_bytes()))
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_step_bytes(
    list: List<Handle<HwBody>>,
    count: usize,
    options: In<HwStepOptions>,
    out: OutHandle<HwBytes>,
    notes: OutHandle<HwBytes>,
) -> HwStatus {
    call(|| {
        let ready = out.clear();
        if !notes.is_null() {
            notes.clear()?;
        }
        ready?;
        let (file, text) = step_file(list, count, options)?;
        put_notes(notes, &text)?;
        out.put(BytesObject::new(file))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_step_save(
    list: List<Handle<HwBody>>,
    count: usize,
    options: In<HwStepOptions>,
    path: Text,
    notes: OutHandle<HwBytes>,
) -> HwStatus {
    call(|| {
        if !notes.is_null() {
            notes.clear()?;
        }
        let (file, text) = step_file(list, count, options)?;
        save(path, &file)?;
        put_notes(notes, &text)
    })
}

/// What was read from a file, with its texts ready for C.
pub struct ImportObject {
    bodies: Vec<(Arc<Body>, CString)>,
    warnings: Vec<CString>,
}

fn import(data: &[u8]) -> Answer<ImportObject> {
    let read = heartwood_step::read(data)?;
    let names = read.names.iter().map(|n| c_string(n));
    let mut warnings: Vec<_> = read.warnings.iter().map(|w| c_string(&w.to_string())).collect();
    let far = read.bodies.iter().filter_map(heartwood_io::reach_warning);
    warnings.extend(far.map(|text| c_string(&text)));
    Ok(ImportObject {
        bodies: read.bodies.into_iter().map(Arc::new).zip(names).collect(),
        warnings,
    })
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
        import(&std::fs::read(&path).map_err(|e| about(&path, e))?)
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
        bodies.set(import.bodies.len(), "the place for the number of bodies")?;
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
        out.clear()?;
        let import = import.get("the import")?;
        let len = import.bodies.len();
        let (body, text) = import.bodies.get(index).ok_or_else(|| no_entry("body", index, len))?;
        name.offer(text.as_ptr(), "the place for the name")?;
        out.put_shared(body.clone())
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
