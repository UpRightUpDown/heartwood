//! Parallel loops that only wake other threads when the work pays for it.
//!
//! Waking the threads of the pool costs some tens of microseconds, more than
//! many whole booleans. So every caller says about how long one item takes.

/// Work below this many nanoseconds stays on the calling thread.
#[cfg(feature = "parallel")]
const WORTH: usize = 200_000;
/// Smallest piece of work for one thread, in nanoseconds.
#[cfg(feature = "parallel")]
const GRAIN: usize = 20_000;

/// Items per chunk, or `None` when the work is too small to share.
#[cfg(feature = "parallel")]
fn chunk(n: usize, ns: usize) -> Option<usize> {
    if n < 2 || n * ns < WORTH {
        return None;
    }
    let threads = rayon::current_num_threads();
    (threads > 1).then(|| (n / (4 * threads)).max(GRAIN.div_ceil(ns.max(1))).max(1))
}

/// Maps a list. `ns` is the usual time for one item in nanoseconds.
pub fn map<T: Sync, R: Send>(items: &[T], ns: usize, f: impl Fn(&T) -> R + Sync + Send) -> Vec<R> {
    #[cfg(feature = "parallel")]
    if let Some(size) = chunk(items.len(), ns) {
        use rayon::prelude::*;
        return items.par_iter().with_min_len(size).map(f).collect();
    }
    let _ = ns;
    items.iter().map(f).collect()
}

/// Like [`map`], for a list that is used up.
pub fn map_into<T: Send, R: Send>(
    items: Vec<T>,
    ns: usize,
    f: impl Fn(T) -> R + Sync + Send,
) -> Vec<R> {
    #[cfg(feature = "parallel")]
    if let Some(size) = chunk(items.len(), ns) {
        use rayon::prelude::*;
        return items.into_par_iter().with_min_len(size).map(f).collect();
    }
    let _ = ns;
    items.into_iter().map(f).collect()
}

/// Collects what `f` pushes for each item, in the order of the items. `ns` is
/// the usual time for one item in nanoseconds.
pub fn gather<T: Sync, R: Send>(
    items: &[T],
    ns: usize,
    f: impl Fn(&T, &mut Vec<R>) + Sync + Send,
) -> Vec<R> {
    #[cfg(feature = "parallel")]
    if let Some(size) = chunk(items.len(), ns) {
        use rayon::prelude::*;
        let parts: Vec<Vec<R>> = items
            .par_chunks(size)
            .map(|c| {
                let mut out = Vec::new();
                c.iter().for_each(|x| f(x, &mut out));
                out
            })
            .collect();
        let mut out = Vec::with_capacity(parts.iter().map(Vec::len).sum());
        parts.into_iter().for_each(|p| out.extend(p));
        return out;
    }
    let _ = ns;
    let mut out = Vec::new();
    items.iter().for_each(|x| f(x, &mut out));
    out
}

/// Runs two jobs, side by side when `ns`, the time of the shorter one, is
/// worth it.
pub fn join<A: Send, B: Send>(
    ns: usize,
    a: impl FnOnce() -> A + Send,
    b: impl FnOnce() -> B + Send,
) -> (A, B) {
    #[cfg(feature = "parallel")]
    if ns >= WORTH && rayon::current_num_threads() > 1 {
        return rayon::join(a, b);
    }
    let _ = ns;
    (a(), b())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_order() {
        let items: Vec<u32> = (0..10_000).collect();
        for ns in [1, 1000] {
            assert!(map(&items, ns, |x| x * 2).iter().enumerate().all(|(i, x)| *x == 2 * i as u32));
            let odd = gather(&items, ns, |x, out| {
                if x % 2 == 1 {
                    out.push(*x);
                }
            });
            assert!(odd.iter().enumerate().all(|(i, x)| *x == 2 * i as u32 + 1));
            assert_eq!(odd.len(), 5000);
        }
    }
}
