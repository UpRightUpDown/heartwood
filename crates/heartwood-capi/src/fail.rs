//! From errors and panics to a status and a sentence.

use crate::types::*;
use heartwood::blend::BlendError;
use heartwood::boolean::BooleanError;
use heartwood::direct::DirectError;
use heartwood::relate::RelateError;
use heartwood::sweep::{ProfileError, SweepError};
use heartwood::view::DrawError;
use heartwood_io::{MeshError, ReadError};
use heartwood_step::StepError;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char};
use std::fmt::Display;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;

/// Why a function did nothing.
#[derive(Debug)]
pub struct Fail {
    pub status: HwStatus,
    pub text: String,
}

pub type Answer<T = ()> = Result<T, Fail>;

impl Fail {
    #[cold]
    pub fn new(status: HwStatus, text: impl Display) -> Fail {
        Fail { status, text: text.to_string() }
    }
}

/// A mistake in an argument.
#[cold]
pub fn bad<T>(text: impl Display) -> Answer<T> {
    Err(Fail::new(HW_ERROR_ARGUMENT, text))
}

macro_rules! from {
    ($($error:ty => $status:ident),+ $(,)?) => {$(
        impl From<$error> for Fail {
            fn from(e: $error) -> Fail {
                Fail::new($status, e)
            }
        }
    )+};
}
from! {
    BooleanError => HW_ERROR_BOOLEAN,
    ProfileError => HW_ERROR_PROFILE,
    SweepError => HW_ERROR_SWEEP,
    StepError => HW_ERROR_STEP,
    std::io::Error => HW_ERROR_FILE,
    RelateError => HW_ERROR_RELATE,
    DrawError => HW_ERROR_VIEW,
    DirectError => HW_ERROR_DIRECT,
    BlendError => HW_ERROR_BLEND,
}

impl From<ReadError> for Fail {
    fn from(e: ReadError) -> Fail {
        let status = match e {
            ReadError::Io(_) => HW_ERROR_FILE,
            ReadError::Step(_) | ReadError::Foreign(_) => HW_ERROR_STEP,
            ReadError::Parasolid(_) | ReadError::Native(_) => HW_ERROR_DAMAGED,
            ReadError::NoVersion { .. } => HW_ERROR_NOT_FOUND,
        };
        Fail::new(status, e)
    }
}

impl From<MeshError> for Fail {
    fn from(e: MeshError) -> Fail {
        let status = match e {
            MeshError::Options => HW_ERROR_ARGUMENT,
            MeshError::TooFine { .. } | MeshError::TooLarge(_) => HW_ERROR_TOO_LARGE,
        };
        Fail::new(status, e)
    }
}

thread_local! {
    static LAST: RefCell<CString> = RefCell::default();
    /// Whether this thread is inside a call, and where it panicked.
    static INSIDE: Cell<bool> = const { Cell::new(false) };
    static PLACE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// A string for C. A zero inside the text would cut it short, so it becomes a
/// space.
pub fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', " ")).unwrap_or_default()
}

fn remember(text: &str) {
    // Fails only while the thread ends.
    let _ = LAST.try_with(|last| *last.borrow_mut() = c_string(text));
}

#[unsafe(no_mangle)]
pub extern "C" fn hw_last_error() -> *const c_char {
    LAST.try_with(|last| last.borrow().as_ptr()).unwrap_or(c"".as_ptr())
}

/// Runs the work of one function. Nothing that goes wrong in it gets out as a
/// panic.
pub fn call(work: impl FnOnce() -> Answer) -> HwStatus {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        listen();
        #[cfg(all(unix, feature = "parallel"))]
        crate::fork::listen();
    });
    #[cfg(all(unix, feature = "parallel"))]
    crate::fork::settle();
    INSIDE.set(true);
    // Work sees bodies only through shared references, and what they cache is
    // written in one go, so a panic leaves nothing half done.
    let result = catch_unwind(AssertUnwindSafe(work));
    INSIDE.set(false);
    match result {
        Ok(Ok(())) => HW_OK,
        Ok(Err(e)) => {
            remember(&e.text);
            e.status
        }
        Err(panic) => {
            let place = PLACE.take();
            remember(&internal(&*panic, &place));
            // Dropping the message could panic in turn, in theory. What comes out of that
            // is the only thing that is not freed.
            if let Err(again) = catch_unwind(AssertUnwindSafe(|| drop(panic))) {
                std::mem::forget(again);
            }
            HW_ERROR_INTERNAL
        }
    }
}

fn internal(panic: &(dyn Any + Send), place: &str) -> String {
    let text = match (panic.downcast_ref::<&str>(), panic.downcast_ref::<String>()) {
        (Some(s), _) => s,
        (_, Some(s)) => &s[..],
        _ => "no message",
    };
    let at = if place.is_empty() { "" } else { " at " };
    format!("a mistake inside Heartwood: {text}{at}{place}")
}

/// Notes where a call panics instead of printing it. Panics elsewhere in the
/// program go where they went before.
fn listen() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !INSIDE.try_with(Cell::get).unwrap_or(false) {
            return before(info);
        }
        let place = info.location().map(|l| l.to_string()).unwrap_or_default();
        if cfg!(panic = "abort") {
            // This is the last chance to say something.
            remember(&internal(info.payload(), &place));
        } else {
            let _ = PLACE.try_with(|p| *p.borrow_mut() = place);
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    fn last() -> String {
        // SAFETY: the text stays until the next failure on this thread.
        unsafe { CStr::from_ptr(hw_last_error()) }.to_str().unwrap().to_owned()
    }

    #[test]
    fn a_panic_becomes_an_error_that_says_where() {
        assert_eq!(call(|| panic!("number {}", 7)), HW_ERROR_INTERNAL);
        let text = last();
        assert!(text.contains("number 7 at ") && text.contains("fail.rs"), "{text}");
        assert_eq!(call(|| Ok(())), HW_OK);
        assert_eq!(last(), text);
        assert_eq!(call(|| bad("a\0b")), HW_ERROR_ARGUMENT);
        assert_eq!(last(), "a b");
        // Another thread has its own.
        assert_eq!(std::thread::spawn(last).join().unwrap(), "");
    }

    #[test]
    fn the_message_of_a_panic_is_freed() {
        struct Message {
            _held: std::sync::Arc<()>,
            again: bool,
        }
        impl Drop for Message {
            fn drop(&mut self) {
                assert!(!self.again, "dropping the message panics in turn");
            }
        }
        for again in [false, true] {
            let held = std::sync::Arc::new(());
            let message = Message { _held: held.clone(), again };
            assert_eq!(call(|| std::panic::panic_any(message)), HW_ERROR_INTERNAL);
            assert_eq!(std::sync::Arc::strong_count(&held), 1);
        }
    }
}
