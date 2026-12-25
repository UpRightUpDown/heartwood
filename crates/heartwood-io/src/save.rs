//! Reading and saving a file in one go.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn folder() -> io::Error {
    io::Error::new(io::ErrorKind::IsADirectory, "this is a folder")
}

/// Reads a whole file. The systems say different things when it is a folder.
pub fn load(path: &Path) -> io::Result<Vec<u8>> {
    fs::read(path).map_err(|e| if path.is_dir() { folder() } else { e })
}

/// Writes a file so that a failure leaves an old one as it was. The contents go
/// to a new file in the same folder, which takes the name when it is complete.
pub fn save(path: &Path, write: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> io::Result<()> {
    // A link stays a link, and the file that it leads to is replaced.
    let real = fs::canonicalize(path);
    let path = real.as_deref().unwrap_or(path);
    let old = fs::metadata(path).ok();
    match &old {
        Some(m) if m.is_dir() => return Err(folder()),
        // A device or a pipe cannot be replaced.
        Some(m) if !m.is_file() => {
            let mut out = BufWriter::new(OpenOptions::new().write(true).open(path)?);
            write(&mut out)?;
            return out.flush();
        }
        // The folder may allow what the file itself does not.
        Some(m) if m.permissions().readonly() => {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "this file is read-only"));
        }
        _ => {}
    }
    let (file, new) = beside(path)?;
    let mut out = BufWriter::new(file);
    let done = write(&mut out).and_then(|()| out.flush());
    // Closed before it gets its name, as Windows wants it.
    drop(out);
    let done = done.and_then(|()| {
        if let Some(m) = old {
            fs::set_permissions(&new, m.permissions())?;
        }
        fs::rename(&new, path)
    });
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done
}

/// A new file in the same folder, with a name that nobody else has.
fn beside(path: &Path) -> io::Result<(File, PathBuf)> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    loop {
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let new = path.with_file_name(format!(".heartwood-{}-{n}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&new) {
            Ok(file) => return Ok((file, new)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_save_leaves_the_old_file_alone() {
        let dir = std::env::temp_dir().join(format!("heartwood-save-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("part.stl");
        let names = || fs::read_dir(&dir).unwrap().count();
        let put = |text: &str| save(&path, |out| out.write_all(text.as_bytes()));
        put("first").unwrap();
        put("second").unwrap();
        assert_eq!((fs::read_to_string(&path).unwrap().as_str(), names()), ("second", 1));
        let failed = save(&path, |out| {
            out.write_all(&vec![b'x'; 1 << 20])?;
            Err(io::Error::other("no more"))
        });
        assert_eq!(failed.unwrap_err().to_string(), "no more");
        assert_eq!((fs::read_to_string(&path).unwrap().as_str(), names()), ("second", 1));
        // A folder, a folder that does not exist, and a file that nobody may change.
        assert_eq!(save(&dir, |_| Ok(())).unwrap_err().to_string(), "this is a folder");
        assert_eq!(load(&dir).unwrap_err().to_string(), "this is a folder");
        assert_eq!(load(&path).unwrap(), b"second");
        save(&dir.join("no/part.stl"), |_| Ok(())).unwrap_err();
        let mut rights = fs::metadata(&path).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&path, rights.clone()).unwrap();
        assert_eq!(put("third").unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        #[allow(clippy::permissions_set_readonly_false, reason = "the file goes away")]
        rights.set_readonly(false);
        fs::set_permissions(&path, rights).unwrap();
        assert_eq!((fs::read_to_string(&path).unwrap().as_str(), names()), ("second", 1));
        fs::remove_dir_all(&dir).unwrap();
    }
}
