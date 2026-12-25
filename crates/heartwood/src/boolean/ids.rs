//! A map from handles and indices that needs no memory of its own while it is small.
//!
//! A boolean keeps a dozen such maps, and most booleans are small: two boxes have six
//! faces and twelve edges each. A hash map asks for memory with its first entry and
//! again at the fourth and the eighth, which took longer than everything that was
//! looked up in it.

use smallvec::SmallVec;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::ops::Index;

/// A fast hasher for small integer keys.
#[derive(Default, Clone, Copy)]
pub struct IdHasher(u64);
impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 32;
    }
}

/// Up to this many entries stand in a plain list. That is enough for the edges of a
/// box, and going through so few takes no longer than to work out a hash.
const FEW: usize = 12;

#[derive(Clone)]
pub enum IdMap<K, V> {
    Few(SmallVec<[(K, V); FEW]>),
    Many(HashMap<K, V, BuildHasherDefault<IdHasher>>),
}

impl<K, V> Default for IdMap<K, V> {
    fn default() -> Self {
        IdMap::Few(SmallVec::new())
    }
}

impl<K: Copy + Eq + Hash, V> IdMap<K, V> {
    /// An empty map that will get about `n` entries.
    pub fn with_capacity(n: usize) -> Self {
        if n <= FEW {
            return IdMap::default();
        }
        IdMap::Many(HashMap::with_capacity_and_hasher(n, Default::default()))
    }

    #[inline]
    pub fn get(&self, k: &K) -> Option<&V> {
        match self {
            IdMap::Few(list) => list.iter().find(|x| x.0 == *k).map(|x| &x.1),
            IdMap::Many(map) => map.get(k),
        }
    }

    #[inline]
    pub fn contains_key(&self, k: &K) -> bool {
        self.get(k).is_some()
    }

    pub fn is_empty(&self) -> bool {
        match self {
            IdMap::Few(list) => list.is_empty(),
            IdMap::Many(map) => map.is_empty(),
        }
    }

    /// Puts in an entry and returns the one that was there.
    pub fn insert(&mut self, k: K, v: V) -> Option<V> {
        let mut new = Some(v);
        let at = self.entry(k).or_insert_with(|| new.take().expect("made once"));
        new.map(|v| std::mem::replace(at, v))
    }

    pub fn remove(&mut self, k: &K) -> Option<V> {
        match self {
            IdMap::Few(list) => {
                let i = list.iter().position(|x| x.0 == *k)?;
                Some(list.swap_remove(i).1)
            }
            IdMap::Many(map) => map.remove(k),
        }
    }

    #[inline]
    pub fn entry(&mut self, k: K) -> Entry<'_, K, V> {
        Entry { map: self, k }
    }

    /// All entries, in no order that means anything.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        let (few, many) = match self {
            IdMap::Few(list) => (Some(list), None),
            IdMap::Many(map) => (None, Some(map)),
        };
        few.into_iter().flatten().map(|x| (&x.0, &x.1)).chain(many.into_iter().flatten())
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        let (few, many) = match self {
            IdMap::Few(list) => (Some(list), None),
            IdMap::Many(map) => (None, Some(map)),
        };
        let few = few.into_iter().flatten().map(|x| &mut x.1);
        few.chain(many.into_iter().flat_map(|m| m.values_mut()))
    }
}

/// The place of a key in a map.
pub struct Entry<'a, K, V> {
    map: &'a mut IdMap<K, V>,
    k: K,
}

impl<'a, K: Copy + Eq + Hash, V> Entry<'a, K, V> {
    pub fn or_insert_with(self, make: impl FnOnce() -> V) -> &'a mut V {
        let Entry { map, k } = self;
        if let IdMap::Few(list) = map {
            if list.len() == FEW && list.iter().all(|x| x.0 != k) {
                *map = IdMap::Many(list.drain(..).collect());
            }
        }
        match map {
            IdMap::Few(list) => {
                let i = list.iter().position(|x| x.0 == k).unwrap_or_else(|| {
                    list.push((k, make()));
                    list.len() - 1
                });
                &mut list[i].1
            }
            IdMap::Many(map) => map.entry(k).or_insert_with(make),
        }
    }

    pub fn or_insert(self, v: V) -> &'a mut V {
        self.or_insert_with(|| v)
    }

    pub fn or_default(self) -> &'a mut V
    where
        V: Default,
    {
        self.or_insert_with(V::default)
    }
}

impl<K: Copy + Eq + Hash, V> Index<&K> for IdMap<K, V> {
    type Output = V;
    #[inline]
    fn index(&self, k: &K) -> &V {
        self.get(k).expect("the map has the key")
    }
}

impl<K: Copy + Eq + Hash, V> Extend<(K, V)> for IdMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, all: I) {
        let mut all = all.into_iter();
        while let IdMap::Few(_) = self {
            let Some((k, v)) = all.next() else { return };
            self.insert(k, v);
        }
        if let IdMap::Many(map) = self {
            map.extend(all);
        }
    }
}

impl<K: Copy + Eq + Hash, V> FromIterator<(K, V)> for IdMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(all: I) -> Self {
        let mut map = IdMap::default();
        map.extend(all);
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Few entries stand in a list and many in a hash map. Nobody may notice.
    #[test]
    fn a_map_of_any_size_does_what_a_hash_map_does() {
        for size in [0, 1, FEW - 1, FEW, FEW + 1, 5 * FEW] {
            let mut map: IdMap<u32, usize> = Default::default();
            let mut known: HashMap<u32, usize> = HashMap::new();
            let key = |i: usize| (i as u32).wrapping_mul(2_654_435_769) >> 7;
            for i in 0..size {
                assert_eq!(map.insert(key(i), i), known.insert(key(i), i));
            }
            // A second value for a key that is there, also when the list is full.
            for i in (0..size).step_by(3) {
                assert_eq!(map.insert(key(i), 100 + i), known.insert(key(i), 100 + i));
                assert_eq!(*map.entry(key(i)).or_insert(7), 100 + i);
                *map.entry(key(i)).or_default() += 1;
                *known.get_mut(&key(i)).unwrap() += 1;
            }
            for i in (0..size).step_by(4) {
                assert_eq!(map.remove(&key(i)), known.remove(&key(i)));
                assert_eq!(map.remove(&key(i)), None);
            }
            map.values_mut().for_each(|v| *v *= 2);
            known.values_mut().for_each(|v| *v *= 2);
            assert_eq!(map.is_empty(), known.is_empty());
            for i in 0..size + 3 {
                assert_eq!(map.get(&key(i)), known.get(&key(i)));
                assert_eq!(map.contains_key(&key(i)), known.contains_key(&key(i)));
            }
            let (mut a, mut b): (Vec<_>, Vec<_>) = (map.iter().collect(), known.iter().collect());
            a.sort_unstable();
            b.sort_unstable();
            assert_eq!(a, b);
            let mut copy: IdMap<u32, usize> = known.iter().map(|(&k, &v)| (k, v)).collect();
            assert!(map.iter().all(|(k, &v)| copy[k] == v));
            copy = IdMap::with_capacity(size);
            copy.extend(known.iter().map(|(&k, &v)| (k, v)));
            assert!(map.iter().all(|(k, &v)| copy[k] == v));
        }
    }
}
