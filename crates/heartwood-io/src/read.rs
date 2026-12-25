//! Reading a file of any format, and files that hold many versions.

use crate::{far_solids, load, save};
use heartwood::Body;
use heartwood::save::{MAGIC, SaveError, Saved, Writer, read as read_native};
use heartwood::topo::check;
use heartwood_step::{
    Assembly, ErrorKind, Part, Place, ReadOptions, Solid, StepError, read_assembly,
};
use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Why nothing could be read.
#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    Step(StepError),
    Parasolid(heartwood_xt::XtError),
    Native(SaveError),
    /// The file is of another kind, which this says.
    Foreign(&'static str),
    /// The file has fewer versions than the one that was asked for, counted from 0.
    NoVersion {
        asked: usize,
        have: usize,
    },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ReadError::Io(e) => e.fmt(f),
            ReadError::Step(e) => e.fmt(f),
            ReadError::Parasolid(e) => e.fmt(f),
            ReadError::Native(e) => e.fmt(f),
            ReadError::Foreign(kind) => {
                write!(
                    f,
                    "this is {kind}; only STEP files, Parasolid files (.x_t, .x_b) and files of \
                     Heartwood (.hw) can be read"
                )
            }
            ReadError::NoVersion { have: 0, .. } => write!(f, "the file holds no version"),
            ReadError::NoVersion { asked, have } => {
                write!(f, "there is no version {asked}, only {have}, counted from 0")
            }
        }
    }
}
impl std::error::Error for ReadError {}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> ReadError {
        ReadError::Io(e)
    }
}
impl From<SaveError> for ReadError {
    fn from(e: SaveError) -> ReadError {
        ReadError::Native(e)
    }
}

/// What a file holds: each solid once, however often it is placed.
#[derive(Debug)]
pub struct Contents {
    pub assembly: Assembly,
    pub placed: Vec<Place>,
    pub warnings: Vec<String>,
    /// Whether the file is all there and nothing about it was a guess. A solid that is
    /// less exact than usual is a warning, but it is well.
    pub well: bool,
}

/// Whether these are the first bytes of a file in Heartwood's own format.
pub fn is_native(data: &[u8]) -> bool {
    // The bytes after these are wrong when a program has treated the file as text.
    data.starts_with(&MAGIC[..5])
}

/// What a file is that nobody here can read, from its first bytes.
fn foreign(data: &[u8]) -> Option<&'static str> {
    let text = |n: usize| String::from_utf8_lossy(&data[..n.min(data.len())]).into_owned();
    let start = text(400);
    if start.contains("ISO-10303-21") {
        return None;
    }
    let words = start.trim_start();
    let triangles = data.get(80..84).map(|n| u32::from_le_bytes(n.try_into().unwrap()) as usize);
    // The first line of an IGES file ends in its section and number.
    let iges = data.get(72..80).is_some_and(|x| x[0] == b'S' && x[1..].ends_with(b"1"));
    let begins = |marks: &[&[u8]]| marks.iter().any(|m| data.starts_with(m));
    Some(if data.iter().all(|b| b.is_ascii_whitespace()) {
        "an empty file"
    } else if triangles.is_some_and(|n| data.len() == n.saturating_mul(50).saturating_add(84))
        || words.starts_with("solid") && start.contains("facet")
    {
        "an STL file, which holds triangles and no solids"
    } else if begins(&[b"ply"]) {
        "a PLY file, which holds triangles and no solids"
    } else if begins(&[b"glTF"]) {
        "a GLB file, which holds triangles and no solids"
    } else if text(4000).lines().filter(|l| l.starts_with("v ")).count() > 2 {
        "an OBJ file, which holds triangles and no solids"
    } else if iges {
        "an IGES file"
    } else if begins(&[b"PK\x03\x04"]) {
        "a ZIP archive, such as a 3MF, FCStd or stpZ file"
    } else if begins(&[b"\x1f\x8b"]) {
        "a file that is compressed with gzip"
    } else if begins(&[b"\xd0\xcf\x11\xe0"]) {
        "a document of a CAD program such as SolidWorks or Inventor"
    } else if begins(&[b"AC10"]) {
        "a DWG file"
    } else {
        return None;
    })
}

/// Reads a STEP file, a Parasolid file (`.x_t` or `.x_b`), or the last version in a file
/// of Heartwood. The first bytes tell which it is.
///
/// With `check` the kernel's checker looks at every solid, and what it finds becomes a
/// warning. Solids of a Parasolid file are checked in any case, and those that do not
/// pass are left out.
pub fn read(data: &[u8], check: bool) -> Result<Contents, ReadError> {
    if is_native(data) {
        let saved = read_native(data)?;
        return version(&saved, saved.versions().wrapping_sub(1), data.len(), check);
    }
    if heartwood_xt::is_xt(data) {
        let x = heartwood_xt::read(data).map_err(ReadError::Parasolid)?;
        let warnings = x.warnings.iter().map(|w| w.to_string()).collect();
        let well = x.is_well();
        return Ok(Contents::new(x.assembly, warnings, well));
    }
    let (assembly, found) = read_assembly(data, &ReadOptions { check })
        .map_err(|e| foreign(data).map_or(ReadError::Step(e), ReadError::Foreign))?;
    let well = found.iter().all(|w| w.kind == ErrorKind::Accuracy);
    Ok(Contents::new(assembly, found.iter().map(|w| w.to_string()).collect(), well))
}

/// Reads version `v` of a file of Heartwood, counted from 0. The file has `len` bytes.
pub fn version(saved: &Saved, v: usize, len: usize, check: bool) -> Result<Contents, ReadError> {
    let have = saved.versions();
    if v >= have {
        return Err(ReadError::NoVersion { asked: v, have });
    }
    let bodies = saved.version(v).map(|i| Ok((saved.name(i).to_owned(), saved.body(i)?)));
    let mut out = contents(bodies.collect::<Result<_, SaveError>>()?, check);
    if saved.end() < len {
        let (n, are) = (len - saved.end(), if have == 1 { "one is" } else { "ones are" });
        out.warnings.push(format!(
            "the last {n} bytes of the file are damaged or not complete; the {have} earlier {are} whole"
        ));
        out.well = false;
    }
    Ok(out)
}

/// Bodies as a file has them, without any places.
fn contents(bodies: Vec<(String, Body)>, check: bool) -> Contents {
    let (mut warnings, mut well) = (Vec::new(), true);
    let mut solids = Vec::with_capacity(bodies.len());
    for (i, (name, body)) in bodies.into_iter().enumerate() {
        let (tolerance, fault) = if check { exactness(&body) } else { (0.0, None) };
        if let Some(fault) = fault {
            well &= tolerance > 0.0;
            warnings.push(format!("body {i}: {fault}"));
        }
        solids.push(Solid { body: Arc::new(body), name, tolerance });
    }
    let assembly = if solids.iter().any(|s| !s.name.is_empty()) {
        Assembly::of("Assembly", solids.iter().map(|s| (&s.name[..], &*s.body)))
    } else {
        // Without names they are solids of one part.
        let part = Part { solids: (0..solids.len()).collect(), ..Default::default() };
        Assembly { solids: Vec::new(), parts: vec![part], roots: vec![0] }
    };
    Contents::new(Assembly { solids, ..assembly }, warnings, well)
}

/// The tolerance that a body needs in the checker if it is more than usual, and what to
/// say about it. A body that came from a STEP file may be less exact. Its edges say how
/// far they are off, but those in a file of the first version do not.
fn exactness(b: &Body) -> (f64, Option<String>) {
    let less = |tolerance: f64| {
        let text =
            format!("this body is less exact, so check it with the tolerance {tolerance:.1e}");
        (tolerance, Some(text))
    };
    match check(b, 1e-6) {
        Ok(()) if b.gap() <= 1e-6 => (0.0, None),
        // The factor makes up for the rounding of the number.
        Ok(()) => less(1.05 * b.gap()),
        Err(e) => {
            let mut wider = [1e-5, 1e-4, 1e-3, 1e-2].into_iter();
            wider.find(|&t| check(b, t).is_ok()).map_or((0.0, Some(e.to_string())), less)
        }
    }
}

impl Contents {
    fn new(assembly: Assembly, mut warnings: Vec<String>, well: bool) -> Contents {
        let placed = assembly.placed();
        let far = far_solids(&assembly, &placed);
        let well = well && far.is_empty();
        warnings.extend(far);
        Contents { assembly, placed, warnings, well }
    }
}

/// The contents of a file of Heartwood with one version that has these bodies.
pub fn native<'a>(bodies: impl IntoIterator<Item = (&'a Body, &'a str)>) -> Vec<u8> {
    Writer::new().add_all(bodies)
}

/// A file of Heartwood that grows by one version after the other.
///
/// Bodies that were read from it, and what is made of them, share memory with it. Only
/// what is new about them goes into the next version.
#[derive(Debug)]
pub struct Versions {
    path: PathBuf,
    /// The versions that were there when the file was opened.
    saved: Option<Saved>,
    /// Those that came later.
    added: Vec<Vec<(String, Body)>>,
    /// `None` after a version could not be written.
    writer: Option<Writer>,
    /// Where the next version starts, and how long the file is.
    end: u64,
    len: u64,
}

impl Versions {
    /// Opens a file. Where there is none, a new one starts, and it appears with its
    /// first version.
    pub fn open(path: &Path) -> Result<Versions, ReadError> {
        let mut out = Versions {
            path: path.into(),
            saved: None,
            added: Vec::new(),
            writer: Some(Writer::new()),
            end: 0,
            len: 0,
        };
        match load(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
            Ok(data) => {
                let saved = read_native(&data)?;
                (out.end, out.len) = (saved.end() as u64, data.len() as u64);
                out.writer = Some(saved.writer());
                out.saved = Some(saved);
            }
        }
        Ok(out)
    }

    fn before(&self) -> usize {
        self.saved.as_ref().map_or(0, Saved::versions)
    }
    /// How many versions there are.
    pub fn len(&self) -> usize {
        self.before() + self.added.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Version `v`, counted from 0, as [`read`] gives it.
    pub fn get(&self, v: usize, check: bool) -> Result<Contents, ReadError> {
        match (&self.saved, v.checked_sub(self.before())) {
            (Some(saved), None) => {
                // What was damaged when the file was opened, and has not been cut off since.
                let damaged = (self.len - self.end) as usize;
                version(saved, v, saved.end() + damaged, check)
            }
            (_, later) => match later.and_then(|i| self.added.get(i)) {
                Some(bodies) => Ok(contents(bodies.clone(), check)),
                None => Err(ReadError::NoVersion { asked: v, have: self.len() }),
            },
        }
    }

    /// Adds a version at the end of the file. What is damaged there is cut off. When
    /// it fails, the versions before it are as they were.
    pub fn append(&mut self, bodies: Vec<(String, Body)>) -> Result<(), ReadError> {
        let mut writer = match self.writer.take() {
            Some(writer) => writer,
            // The last one speaks of a version that is not in the file.
            None => Versions::open(&self.path)?.writer.unwrap_or_default(),
        };
        let bytes = writer.add_all(bodies.iter().map(|(name, b)| (b, &name[..])));
        self.write(&bytes)?;
        (self.writer, self.end) = (Some(writer), self.end + bytes.len() as u64);
        self.len = self.end;
        self.added.push(bodies);
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let changed =
            || io::Error::other("the file has changed since it was opened; open it again");
        if self.len == 0 {
            if self.path.exists() {
                return Err(changed());
            }
            return save(&self.path, |out| out.write_all(bytes));
        }
        let mut file = OpenOptions::new().write(true).open(&self.path)?;
        lock(&file)?;
        if file.metadata()?.len() != self.len {
            return Err(changed());
        }
        file.set_len(self.end)?;
        self.len = self.end;
        let done = file.seek(SeekFrom::Start(self.end)).and_then(|_| file.write_all(bytes));
        if done.is_err() {
            let _ = file.set_len(self.end);
        }
        done
    }
}

/// Keeps other programs from writing to a file, and waits up to a second for one that
/// does. A program that starts another one shares its open files with it for a moment,
/// so a lock can outlive the file that it was made with.
fn lock(file: &File) -> io::Result<()> {
    for _ in 0..100 {
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::Error(e)) => return Err(e),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
        }
    }
    Err(io::Error::other("another program is writing to this file"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Format, write_meshes};
    use heartwood::math::{Frame, vec::vec3};
    use heartwood::mesh::mesh;
    use heartwood::primitives::block;

    #[test]
    fn files_of_another_kind_are_named() {
        let cube = mesh(&block(&Frame::WORLD, vec3(1.0, 1.0, 1.0)), &Default::default());
        let said = |data: &[u8]| read(data, true).unwrap_err().to_string();
        for (format, name) in [
            (Format::Stl, "an STL file"),
            (Format::StlText, "an STL file"),
            (Format::Obj, "an OBJ file"),
            (Format::Ply, "a PLY file"),
            (Format::Glb, "a GLB file"),
        ] {
            let mut data = Vec::new();
            write_meshes(format, std::slice::from_ref(&cube), &mut data).unwrap();
            let text = said(&data);
            assert!(text.starts_with(&format!("this is {name}, which holds triangles")), "{text}");
            assert!(text.contains("only STEP files, Parasolid files"), "{text}");
        }
        let iges = format!("{:72}S      1\n", "");
        for (data, name) in [
            (&b""[..], "an empty file"),
            (b" \r\n", "an empty file"),
            (iges.as_bytes(), "an IGES file"),
            (b"PK\x03\x04rest", "a ZIP archive"),
            (b"\x1f\x8b\x08", "gzip"),
        ] {
            assert!(said(data).contains(name), "{}", said(data));
        }
        // What nobody knows, and a STEP file with a mistake, keep the words of the reader.
        for data in [&b"hello"[..], b"ISO-10303-21;\nDATA;#1=BLOCK("] {
            assert!(said(data).starts_with("line "), "{}", said(data));
        }
    }
}
