//! A growable table whose clones share memory.
//!
//! Cloning a [`Store`] copies one pointer. The first write after a clone copies
//! the list of chunk pointers and the one chunk it touches. Handles are never
//! reused, so an entry that is unchanged between two versions of a body keeps
//! its handle.

use std::sync::Arc;

const BITS: u32 = 5;
const LEN: usize = 1 << BITS;

type Chunk<T> = [Option<T>; LEN];

#[derive(Debug)]
pub struct Store<T> {
    chunks: Arc<Vec<Option<Arc<Chunk<T>>>>>,
    /// Slots handed out so far.
    next: u32,
    live: u32,
}

impl<T> Clone for Store<T> {
    fn clone(&self) -> Self {
        Store { chunks: self.chunks.clone(), next: self.next, live: self.live }
    }
}

impl<T> Default for Store<T> {
    fn default() -> Self {
        Store { chunks: Arc::new(Vec::new()), next: 0, live: 0 }
    }
}

impl<T: Clone> Store<T> {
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
        self.chunks.get((i >> BITS) as usize)?.as_ref()?[(i as usize) & (LEN - 1)].as_ref()
    }

    fn chunk_mut(&mut self, c: usize) -> &mut Chunk<T> {
        let v = Arc::make_mut(&mut self.chunks);
        Arc::make_mut(v[c].get_or_insert_with(|| Arc::new([const { None }; LEN])))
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

    pub fn iter(&self) -> impl Iterator<Item = (u32, &T)> + '_ {
        self.chunks.iter().enumerate().flat_map(|(c, chunk)| {
            chunk.iter().flat_map(move |chunk| {
                chunk
                    .iter()
                    .enumerate()
                    .filter_map(move |(i, t)| t.as_ref().map(|t| ((c << BITS | i) as u32, t)))
            })
        })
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

    #[test]
    fn a_clone_keeps_its_values_and_shares_what_did_not_change() {
        let mut a = Store::default();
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
}
