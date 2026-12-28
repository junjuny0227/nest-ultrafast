//! JavaScript's `Map` and `Set` as the in-memory adapter uses them: by key, and in the
//! order the keys came.

use std::{
    collections::{BTreeMap, HashMap},
    hash::Hash,
};

pub(super) struct Ordered<K, V> {
    places: HashMap<K, u64>,
    entries: BTreeMap<u64, (K, V)>,
    next: u64,
}

impl<K, V> Default for Ordered<K, V> {
    fn default() -> Self {
        Ordered {
            places: HashMap::new(),
            entries: BTreeMap::new(),
            next: 0,
        }
    }
}

impl<K: Clone + Eq + Hash, V> Ordered<K, V> {
    pub(super) fn get(&self, key: &K) -> Option<&V> {
        let place = self.places.get(key)?;
        self.entries.get(place).map(|(_, value)| value)
    }

    /// What `key` has, made if it is new.
    pub(super) fn entry(&mut self, key: &K, make: impl FnOnce() -> V) -> &mut V {
        let place = *self.places.entry(key.clone()).or_insert_with(|| {
            self.next += 1;
            self.next
        });
        let entry = self.entries.entry(place);
        &mut entry.or_insert_with(|| (key.clone(), make())).1
    }

    /// `map.set(key, value)`: a key that is there keeps its place.
    pub(super) fn set(&mut self, key: &K, value: V) {
        let mut value = Some(value);
        let slot = self.entry(key, || value.take().expect("it is taken once"));
        if let Some(value) = value {
            *slot = value;
        }
    }

    pub(super) fn remove(&mut self, key: &K) -> Option<V> {
        let place = self.places.remove(key)?;
        self.entries.remove(&place).map(|(_, value)| value)
    }

    pub(super) fn contains(&self, key: &K) -> bool {
        self.places.contains_key(key)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &K> {
        self.entries.values().map(|(key, _)| key)
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.values().map(|(key, value)| (key, value))
    }

    pub(super) fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.values().map(|(_, value)| value)
    }
}
