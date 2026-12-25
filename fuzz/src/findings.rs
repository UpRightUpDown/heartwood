//! What to do with an input that shows a fault.
//!
//! Usually a fault ends the program, as libFuzzer wants it. A long run would then
//! meet the same known fault again and again. With `HEARTWOOD_FINDINGS=FOLDER` the
//! run goes on instead, and the smallest input for every cause is kept in a folder
//! of its own. With `HEARTWOOD_ONLY=TEXT` only a cause whose name holds the text ends
//! the program, which is what `cargo fuzz tmin` needs to make an input smaller.

use std::cell::{Cell, RefCell};
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Once, OnceLock};
use std::time::Instant;

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    static PLACE: RefCell<(String, String)> = const { RefCell::new((String::new(), String::new())) };
}

struct Setup {
    folder: Option<PathBuf>,
    only: Option<String>,
    show: bool,
}

fn setup() -> &'static Setup {
    static SETUP: OnceLock<Setup> = OnceLock::new();
    SETUP.get_or_init(|| Setup {
        folder: std::env::var_os("HEARTWOOD_FINDINGS").map(PathBuf::from),
        only: std::env::var("HEARTWOOD_ONLY").ok(),
        show: std::env::var_os("HEARTWOOD_SHOW").is_some(),
    })
}

/// Whether to print every step.
pub fn show() -> bool {
    setup().show
}

fn listen() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !WATCHED.get() {
                return before(info);
            }
            let text = info.payload();
            let text = text
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| text.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            let at = info.location().map_or(String::new(), |l| {
                let file = l.file().rsplit_once("crates/").map_or(l.file(), |x| x.1);
                format!("{file}:{}", l.line())
            });
            if show() {
                eprintln!("panic at {at}: {text}\n{}", std::backtrace::Backtrace::force_capture());
            }
            PLACE.set((at, text));
        }));
    });
}

/// Runs one step. A panic in it is a finding and gives `None`.
pub fn watch<T>(data: &[u8], step: &str, work: impl FnOnce() -> T) -> Option<T> {
    listen();
    if show() {
        eprintln!("{step} ...");
    }
    let before = WATCHED.replace(true);
    let clock = Instant::now();
    let got = catch_unwind(AssertUnwindSafe(work));
    WATCHED.set(before);
    let took = clock.elapsed().as_secs_f64();
    if show() {
        eprintln!("{step} took {:.2} ms", 1e3 * took);
    }
    if took > LONG {
        report(data, &format!("slow {step}"), &format!("{step} took {took:.1} s"));
    }
    if got.is_err() {
        let (at, text) = PLACE.take();
        report(data, &format!("panic {at}"), &format!("{step}: {text}"));
    }
    got.ok()
}

/// A step that takes this many seconds is a finding.
const LONG: f64 = if cfg!(debug_assertions) { 3.0 } else { 2.0 };

/// Something is wrong. `cause` is the same for all inputs with the same reason.
pub fn report(data: &[u8], cause: &str, text: &str) {
    let s = setup();
    if s.show {
        eprintln!("FOUND {cause}: {text}");
    }
    if let Some(only) = &s.only {
        if !cause.contains(&only[..]) {
            return;
        }
    } else if let Some(folder) = &s.folder {
        return keep(folder, data, cause, text);
    }
    WATCHED.set(false);
    eprintln!("{cause}: {text}");
    std::process::abort();
}

/// Something that is no fault but worth a look, such as an ordinary input that was
/// refused.
pub fn note(data: &[u8], cause: &str, text: &str) {
    if show() {
        eprintln!("note {cause}: {text}");
    }
    if let (None, Some(folder)) = (&setup().only, &setup().folder) {
        keep(&folder.join("notes"), data, cause, text);
    }
}

fn keep(folder: &std::path::Path, data: &[u8], cause: &str, text: &str) {
    let name: String = cause
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' })
        .collect();
    let folder = folder.join(name);
    let input = folder.join("input");
    let old = fs::metadata(&input).map_or(u64::MAX, |m| m.len());
    // Two reasons can look the same, so a few other inputs stay for a second look.
    if old < u64::MAX && fs::read_dir(&folder).is_ok_and(|d| d.count() < 14) {
        let _ = fs::write(folder.join(format!("other-{}", data.len())), data);
    }
    if (data.len() as u64) < old {
        // Several runs may share the folder, so the file gets its name when it is
        // complete.
        let _ = fs::create_dir_all(&folder);
        let new = folder.join(format!("new-{}", std::process::id()));
        let _ = fs::write(&new, data).and_then(|()| fs::rename(&new, &input));
        let _ =
            fs::write(folder.join("about.txt"), format!("{cause}\n{text}\n{} bytes\n", data.len()));
    }
}
