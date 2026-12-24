//! A growable table whose clones share memory.
//!
//! Cloning a [`Store`] copies one pointer. The first write after a clone copies
//! the list of chunk pointers and the one chunk it touches. Handles are never
//! reused, so an entry that is unchanged between two versions of a body keeps
//! its handle.
//!
//! A table has room for things that are worked out from its entries: one value
//! of type `W` for the whole table and one of type `C` for each chunk. Every
//! write resets the first, and the second in the chunk it touches. So nothing
//! that is found there can be out of date, and versions share what they have in
//! common.

use std::marker::PhantomData;
use std::sync::Arc;

const BITS: u32 = 5;
const LEN: usize = 1 << BITS;

/// Up to `LEN` entries. A chunk has room for 4, 8, 16 or `LEN` of them, as a small
/// body has a few entries and would keep room for many more.
#[derive(Debug)]
pub struct Chunk<T, C, S: ?Sized = [Option<T>]> {
    pub notes: C,
    kind: PhantomData<T>,
    slots: S,
}

impl<T, C: Default> Chunk<T, C> {
    /// A chunk with these entries and room for one at the place `most`.
    fn with_room(most: usize, slots: impl IntoIterator<Item = Option<T>>) -> Arc<Self> {
        fn of<T, C: Default, const N: usize>(
            slots: impl IntoIterator<Item = Option<T>>,
        ) -> Arc<Chunk<T, C, [Option<T>; N]>> {
            let mut slots = slots.into_iter();
            let slots = std::array::from_fn(|_| slots.next().flatten());
            Arc::new(Chunk { notes: C::default(), kind: PhantomData, slots })
        }
        match most {
            0..4 => of::<T, C, 4>(slots),
            4..8 => of::<T, C, 8>(slots),
            8..16 => of::<T, C, 16>(slots),
            _ => of::<T, C, LEN>(slots),
        }
    }
    pub fn from_slots(slots: [Option<T>; LEN]) -> Arc<Self> {
        let most = slots.iter().rposition(Option::is_some).unwrap_or(0);
        Self::with_room(most, slots)
    }
}

impl<T, C> Chunk<T, C> {
    /// Entries with their places in the chunk.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &T)> + '_ {
        self.slots.iter().enumerate().filter_map(|(i, t)| t.as_ref().map(|t| (i as u32, t)))
    }
}

/// A chunk, or nothing where all entries are gone.
pub type Place<T, C> = Option<Arc<Chunk<T, C>>>;

#[derive(Debug)]
pub struct Store<T, W = (), C = ()> {
    chunks: Arc<Vec<Place<T, C>>>,
    /// Slots handed out so far.
    next: u32,
    live: u32,
    pub notes: W,
}

impl<T, W: Clone, C> Clone for Store<T, W, C> {
    fn clone(&self) -> Self {
        Store {
            chunks: self.chunks.clone(),
            next: self.next,
            live: self.live,
            notes: self.notes.clone(),
        }
    }
}

impl<T, W: Default, C> Default for Store<T, W, C> {
    fn default() -> Self {
        Store { chunks: Arc::new(Vec::new()), next: 0, live: 0, notes: W::default() }
    }
}

impl<T: Clone, W: Default, C: Clone + Default> Store<T, W, C> {
    pub fn len(&self) -> usize {
        self.live as usize
    }
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }
    /// One more than the largest handle ever handed out.
    pub fn capacity(&self) -> usize {
        self.next as usize
    }

    #[inline]
    pub fn get(&self, i: u32) -> Option<&T> {
        self.chunks.get((i >> BITS) as usize)?.as_ref()?.slots.get(i as usize & (LEN - 1))?.as_ref()
    }

    /// The entries of chunk `c`, with room for one at the place `at`.
    fn chunk_mut(&mut self, c: usize, at: usize) -> &mut [Option<T>] {
        self.notes = W::default();
        let place = &mut Arc::make_mut(&mut self.chunks)[c];
        let ready = match place {
            None => {
                *place = Some(Chunk::with_room(at, []));
                true
            }
            Some(chunk) => match Arc::get_mut(chunk) {
                Some(own) if at < own.slots.len() => true,
                // No other version has it, so the entries can move.
                Some(own) => {
                    *chunk = Chunk::with_room(at, own.slots.iter_mut().map(Option::take));
                    true
                }
                None => false,
            },
        };
        if !ready {
            let old = place.as_ref().unwrap();
            let last = old.slots.iter().rposition(Option::is_some).unwrap_or(0);
            *place = Some(Chunk::with_room(at.max(last), old.slots.iter().cloned()));
        }
        let chunk = Arc::get_mut(place.as_mut().unwrap()).expect("nobody else has it");
        chunk.notes = C::default();
        &mut chunk.slots
    }

    pub fn push(&mut self, t: T) -> u32 {
        let i = self.next;
        let c = (i >> BITS) as usize;
        if c == self.chunks.len() {
            Arc::make_mut(&mut self.chunks).push(None);
        }
        let at = i as usize & (LEN - 1);
        self.chunk_mut(c, at)[at] = Some(t);
        self.next += 1;
        self.live += 1;
        i
    }

    pub fn get_mut(&mut self, i: u32) -> Option<&mut T> {
        self.get(i)?;
        let at = i as usize & (LEN - 1);
        self.chunk_mut((i >> BITS) as usize, at)[at].as_mut()
    }

    pub fn remove(&mut self, i: u32) -> Option<T> {
        self.get(i)?;
        self.live -= 1;
        let c = (i >> BITS) as usize;
        let at = i as usize & (LEN - 1);
        let chunk = self.chunk_mut(c, at);
        let out = chunk[at].take();
        if chunk.iter().all(Option::is_none) {
            Arc::make_mut(&mut self.chunks)[c] = None;
        }
        out
    }

    /// Chunks that hold something, with the handle of their first slot.
    pub fn chunks(&self) -> impl Iterator<Item = (u32, &Chunk<T, C>)> + '_ {
        let all = self.chunks.iter().enumerate();
        all.filter_map(|(c, chunk)| Some(((c as u32) << BITS, &**chunk.as_ref()?)))
    }

    pub fn iter(&self) -> impl Iterator<Item = (u32, &T)> + '_ {
        self.chunks().flat_map(|(first, chunk)| chunk.iter().map(move |(i, t)| (first | i, t)))
    }

    /// A table with other entries under the same handles.
    pub fn map<U>(&self, mut f: impl FnMut(&T) -> U) -> Store<U, W, C> {
        let chunk = |c: &Place<T, C>| {
            let slots = &c.as_ref()?.slots;
            Some(Chunk::with_room(slots.len() - 1, slots.iter().map(|t| t.as_ref().map(&mut f))))
        };
        Store {
            chunks: Arc::new(self.chunks.iter().map(chunk).collect()),
            next: self.next,
            live: self.live,
            notes: W::default(),
        }
    }

    /// All chunks in their places.
    pub fn places(&self) -> &[Place<T, C>] {
        &self.chunks
    }
    /// The table that has these chunks. `next` is the first free handle.
    pub fn from_places(chunks: Vec<Place<T, C>>, next: u32) -> Self {
        let live = chunks.iter().flatten().map(|c| c.iter().count() as u32).sum();
        Store { chunks: Arc::new(chunks), next, live, notes: W::default() }
    }

    /// Chunks that two versions of a table have in common.
    pub fn shared_chunks(&self, other: &Self) -> usize {
        self.chunks
            .iter()
            .zip(other.chunks.iter())
            .filter(|(a, b)| matches!((a, b), (Some(a), Some(b)) if Arc::ptr_eq(a, b)))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    #[test]
    fn a_clone_keeps_its_values_and_shares_what_did_not_change() {
        let mut a = Store::<u32>::default();
        for i in 0..1000u32 {
            assert_eq!(a.push(i), i);
        }
        let b = a.clone();
        *a.get_mut(500).unwrap() = 7;
        a.remove(3);
        assert_eq!((b.get(500), b.get(3)), (Some(&500), Some(&3)));
        assert_eq!((a.get(500), a.get(3)), (Some(&7), None));
        assert_eq!(a.len(), 999);
        assert_eq!(a.iter().count(), 999);
        assert_eq!(a.shared_chunks(&b), 32 - 2);
        assert_eq!(a.push(1), 1000);
    }

    #[test]
    fn a_chunk_has_room_for_little_more_than_it_holds() {
        let rooms = |a: &Store<u32>| {
            a.places().iter().map(|c| c.as_ref().map_or(0, |c| c.slots.len())).collect::<Vec<_>>()
        };
        let mut a = Store::<u32>::default();
        let mut seen = Vec::new();
        for i in 0..40 {
            a.push(i);
            seen.push(rooms(&a));
        }
        assert_eq!((&seen[3][..], &seen[4][..], &seen[15][..]), (&[4][..], &[8][..], &[16][..]));
        assert_eq!((&seen[16][..], &seen[39][..]), (&[32][..], &[32, 8][..]));
        // A copy that is written to keeps every entry, and room for the new one.
        let mut b = a.clone();
        b.push(40);
        *b.get_mut(33).unwrap() = 7;
        assert_eq!(
            (rooms(&b), b.get(39), b.get(40), b.get(41)),
            (vec![32, 16], Some(&39), Some(&40), None)
        );
        assert_eq!((rooms(&a), a.get(33), a.get(40)), (vec![32, 8], Some(&33), None));
        (34..41).for_each(|i| _ = b.remove(i));
        let mut c = b.clone();
        c.remove(32);
        assert_eq!((rooms(&c), c.iter().count()), (vec![32, 4], 33));
    }

    #[test]
    fn a_write_clears_the_notes_of_the_table_and_of_its_chunk() {
        let mut a = Store::<u32, Option<u8>, OnceLock<u8>>::default();
        for i in 0..100 {
            a.push(i);
        }
        let note = |a: &mut Store<u32, Option<u8>, OnceLock<u8>>| {
            a.notes = Some(1);
            a.chunks().for_each(|c| _ = c.1.notes.set(1));
        };
        let kept = |a: &Store<u32, Option<u8>, OnceLock<u8>>| {
            (a.notes, a.chunks().map(|c| c.1.notes.get().is_some()).collect::<Vec<_>>())
        };
        note(&mut a);
        let mut b = a.clone();
        assert_eq!(kept(&b), (Some(1), vec![true; 4]));
        *b.get_mut(40).unwrap() = 7;
        assert_eq!(kept(&b), (None, vec![true, false, true, true]));
        note(&mut b);
        b.remove(70);
        assert_eq!(kept(&b), (None, vec![true, true, false, true]));
        note(&mut b);
        b.push(1);
        assert_eq!(kept(&b), (None, vec![true, true, true, false]));
        // The first version has not noticed.
        assert_eq!(kept(&a), (Some(1), vec![true; 4]));
    }
}
