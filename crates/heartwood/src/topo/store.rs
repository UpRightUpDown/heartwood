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

use std::sync::Arc;

const BITS: u32 = 5;
const LEN: usize = 1 << BITS;

#[derive(Clone, Debug)]
pub struct Chunk<T, C> {
    slots: [Option<T>; LEN],
    pub notes: C,
}

impl<T, C: Default> Chunk<T, C> {
    pub fn from_slots(slots: [Option<T>; LEN]) -> Self {
        Chunk { slots, notes: C::default() }
    }
}

impl<T, C> Chunk<T, C> {
    /// Entries with their places in the chunk.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &T)> + '_ {
        self.slots.iter().enumerate().filter_map(|(i, t)| t.as_ref().map(|t| (i as u32, t)))
    }
}

/// A value beside each entry of a table, found by its handle. Where all entries of a
/// chunk are gone it takes four bytes, so the handles that a long history has used up
/// cost next to nothing.
pub struct Beside<T> {
    /// Where the values of each chunk are, or `GONE`.
    at: Vec<u32>,
    values: Vec<[T; LEN]>,
}

const GONE: u32 = u32::MAX;

impl<T> Beside<T> {
    fn slot(&self, i: u32) -> Option<(usize, usize)> {
        let c = *self.at.get((i >> BITS) as usize)?;
        (c != GONE).then_some((c as usize, i as usize & (LEN - 1)))
    }
    pub fn get(&self, i: u32) -> Option<&T> {
        self.slot(i).map(|(c, k)| &self.values[c][k])
    }
    pub fn get_mut(&mut self, i: u32) -> Option<&mut T> {
        self.slot(i).map(|(c, k)| &mut self.values[c][k])
    }
}

/// For the handles of entries that are there.
impl<T> std::ops::Index<u32> for Beside<T> {
    type Output = T;
    fn index(&self, i: u32) -> &T {
        self.get(i).expect("a handle that is in use")
    }
}
impl<T> std::ops::IndexMut<u32> for Beside<T> {
    fn index_mut(&mut self, i: u32) -> &mut T {
        self.get_mut(i).expect("a handle that is in use")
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
        self.chunks.get((i >> BITS) as usize)?.as_ref()?.slots[(i as usize) & (LEN - 1)].as_ref()
    }

    fn chunk_mut(&mut self, c: usize) -> &mut [Option<T>; LEN] {
        self.notes = W::default();
        let v = Arc::make_mut(&mut self.chunks);
        let empty = || Arc::new(Chunk { slots: [const { None }; LEN], notes: C::default() });
        let chunk = Arc::make_mut(v[c].get_or_insert_with(empty));
        chunk.notes = C::default();
        &mut chunk.slots
    }

    pub fn push(&mut self, t: T) -> u32 {
        let i = self.next;
        let c = (i >> BITS) as usize;
        if c == self.chunks.len() {
            Arc::make_mut(&mut self.chunks).push(None);
        }
        self.chunk_mut(c)[i as usize & (LEN - 1)] = Some(t);
        self.next += 1;
        self.live += 1;
        i
    }

    pub fn get_mut(&mut self, i: u32) -> Option<&mut T> {
        self.get(i)?;
        self.chunk_mut((i >> BITS) as usize)[i as usize & (LEN - 1)].as_mut()
    }

    pub fn remove(&mut self, i: u32) -> Option<T> {
        self.get(i)?;
        self.live -= 1;
        let c = (i >> BITS) as usize;
        let chunk = self.chunk_mut(c);
        let out = chunk[i as usize & (LEN - 1)].take();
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
            let slots = std::array::from_fn(|i| slots[i].as_ref().map(&mut f));
            Some(Arc::new(Chunk { slots, notes: C::default() }))
        };
        Store {
            chunks: Arc::new(self.chunks.iter().map(chunk).collect()),
            next: self.next,
            live: self.live,
            notes: W::default(),
        }
    }

    /// The same value beside each entry.
    pub fn beside<U: Copy>(&self, value: U) -> Beside<U> {
        let mut out = Beside { at: Vec::with_capacity(self.chunks.len()), values: Vec::new() };
        for c in self.chunks.iter() {
            out.at.push(if c.is_some() { out.values.len() as u32 } else { GONE });
            out.values.extend(c.is_some().then_some([value; LEN]));
        }
        out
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
    fn values_beside_a_table_are_found_by_handle_and_take_no_room_for_what_is_gone() {
        let mut a = Store::<u32>::default();
        (0..100_000u32).for_each(|i| _ = a.push(i));
        (5..99_990).for_each(|i| _ = a.remove(i));
        let mut b = a.beside(7u8);
        assert_eq!(b.values.len(), 2);
        b[3] = 1;
        b[99_995] = 2;
        assert_eq!((b[3], b[4], b[99_995], b[99_999]), (1, 7, 2, 7));
        assert_eq!((b.get(5_000), b.get(100_000), b.get(u32::MAX)), (None, None, None));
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
