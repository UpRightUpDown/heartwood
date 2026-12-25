//! A list that can go back to how it was.
//!
//! Healing a gap means trying one way after the other. A copy of the whole web
//! for each would make the time follow the size of the body and not that of the
//! gap, so a list keeps the elements that change during a trial instead.

use std::ops::{Deref, Index, IndexMut};

/// A list whose changes can be taken back. Every change of an element goes
/// through [`IndexMut`], which there is no way around.
///
/// What an element holds in a `Cell` is not kept, so only results that are worth
/// remembering whatever comes of the trial may be there.
pub(super) struct Kept<T> {
    now: Vec<T>,
    /// Elements as they were before a change, the latest change last.
    old: Vec<(u32, T)>,
    /// For each open trial, the innermost last, the lengths of `old` and of `now`
    /// when it began.
    open: Vec<(usize, usize)>,
}

/// What a trial changed in a list.
pub(super) struct Changes<T> {
    /// Elements that were there before. Of those with one index the first counts.
    pub other: Vec<(u32, T)>,
    /// Elements that were added.
    pub more: Vec<T>,
}

impl<T: Clone> Kept<T> {
    pub fn with_capacity(n: usize) -> Kept<T> {
        Kept { now: Vec::with_capacity(n), old: Vec::new(), open: Vec::new() }
    }

    pub fn reserve(&mut self, n: usize) {
        self.now.reserve(n);
    }

    /// Adds an element and returns its place.
    pub fn push(&mut self, x: T) -> u32 {
        self.now.push(x);
        self.now.len() as u32 - 1
    }

    /// Begins a trial. Trials can lie within each other.
    pub fn begin(&mut self) {
        self.open.push((self.old.len(), self.now.len()));
    }

    /// Ends the innermost trial and leaves everything as it is.
    pub fn keep(&mut self) {
        self.open.pop();
        if self.open.is_empty() {
            self.old.clear();
        }
    }

    /// Ends the innermost trial and takes its changes back.
    pub fn undo(&mut self) -> Changes<T> {
        let (from, len) = self.open.pop().expect("an open trial");
        let more = self.now.split_off(len);
        // A trial within this one may have changed what this one added.
        let back = self.old.drain(from..).rev().filter(|x| (x.0 as usize) < len);
        let other = back.map(|(i, x)| (i, std::mem::replace(&mut self.now[i as usize], x)));
        Changes { other: other.collect(), more }
    }

    /// Makes the changes of a trial that was taken back. The list has to be as it
    /// was when that trial began.
    pub fn redo(&mut self, c: Changes<T>) {
        for (i, x) in c.other.into_iter().rev() {
            self[i as usize] = x;
        }
        self.now.extend(c.more);
    }
}

impl<T> Deref for Kept<T> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] {
        &self.now
    }
}

impl<T> Index<usize> for Kept<T> {
    type Output = T;
    #[inline]
    fn index(&self, i: usize) -> &T {
        &self.now[i]
    }
}

impl<T: Clone> IndexMut<usize> for Kept<T> {
    #[inline]
    fn index_mut(&mut self, i: usize) -> &mut T {
        // What the trial added goes away with it as a whole.
        if self.open.last().is_some_and(|x| i < x.1) {
            self.old.push((i as u32, self.now[i].clone()));
        }
        &mut self.now[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(n: u32) -> Kept<u32> {
        let mut k = Kept::with_capacity(8);
        (0..n).for_each(|i| assert_eq!(k.push(i), i));
        k
    }

    #[test]
    fn a_trial_is_taken_back_and_made_again() {
        let mut k = list(4);
        k.begin();
        k[1] = 10;
        k[1] = 11;
        k.push(4);
        k[4] = 40;
        k[0] = 5;
        let c = k.undo();
        assert_eq!(*k, [0, 1, 2, 3]);
        k.redo(c);
        assert_eq!(*k, [5, 11, 2, 3, 40]);
        assert!(k.old.is_empty() && k.open.is_empty());
    }

    #[test]
    fn trials_lie_within_each_other() {
        let mut k = list(3);
        k.begin();
        k[0] = 7;
        k.push(3);
        // This one is kept, and still goes away with the one around it.
        k.begin();
        k[3] = 30;
        k[2] = 20;
        k.keep();
        k.begin();
        k[1] = 1000;
        k.push(4);
        let c = k.undo();
        assert_eq!(*k, [7, 1, 20, 30]);
        k.redo(c);
        assert_eq!(*k, [7, 1000, 20, 30, 4]);
        k.undo();
        assert_eq!(*k, [0, 1, 2]);
    }
}
