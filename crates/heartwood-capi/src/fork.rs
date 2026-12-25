//! Calls in a process that was made with `fork`, such as by `multiprocessing` in Python.
//!
//! Only the thread that calls `fork` goes on in the new process. The threads that the kernel
//! shares its work with are gone there, but their pool does not know, and work that is given
//! to it waits forever. So every thread of the new process gets a pool that has only this
//! thread in it. The loops of the kernel then run one after the other. The results are the
//! same bits, as they are with any number of threads.

use std::ffi::c_int;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether a `fork` made this process after the first call in the old one.
static CHILD: AtomicBool = AtomicBool::new(false);

type Handler = Option<extern "C" fn()>;

// SAFETY: this is the declaration of POSIX. The standard library links the C library.
unsafe extern "C" {
    fn pthread_atfork(prepare: Handler, parent: Handler, child: Handler) -> c_int;
}

extern "C" fn in_child() {
    CHILD.store(true, Ordering::Relaxed);
}

/// Asks the system to tell about every `fork` from now on.
pub fn listen() {
    // SAFETY: the function stays as long as the library, and only sets a flag. The answer
    // says whether there was memory for it. Without it all goes on as before.
    let _ = unsafe { pthread_atfork(None, None, Some(in_child)) };
}

/// Gives this thread a pool of its own if it needs one.
#[inline]
pub fn settle() {
    if CHILD.load(Ordering::Relaxed) && rayon::current_thread_index().is_none() {
        // It fails only without memory, and then the call may wait as it would have.
        let _ = rayon::ThreadPoolBuilder::new().num_threads(1).use_current_thread().build();
    }
}
