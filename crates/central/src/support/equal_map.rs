/// A map whose keys are equal if a test says so: it finds them by their hash codes. What is done to
/// it takes the place of the key, which `find` gives.
#[derive(Clone, Debug)]
pub struct EqualMap<K, V> {
    entries: IndexMap<K, V>,
}

impl<K, V> Default for EqualMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> EqualMap<K, V> {
    pub fn new() -> Self {
        Self { entries: IndexMap::new() }
    }

    /// Where the key is that is the same, or the hash that a new one gets.
    pub fn find(&self, code: i32, same: impl Fn(&K) -> bool) -> Result<usize, u64> {
        let hash = (code as u64).wrapping_mul(0xf135_7aea_2e62_a9c5).rotate_left(26);
        self.entries.raw_entry_v1().index_from_hash(hash, same).ok_or(hash)
    }

    pub fn get(&self, place: Result<usize, u64>) -> Option<&V> {
        self.entries.get_index(place.ok()?).map(|(_, value)| value)
    }

    pub fn get_mut(&mut self, place: Result<usize, u64>) -> Option<&mut V> {
        self.entries.get_index_mut(place.ok()?).map(|(_, value)| value)
    }

    /// Gives the value that was there. The key that was there stays.
    pub fn insert(&mut self, place: Result<usize, u64>, key: K, value: V) -> Option<V> {
        match place {
            Ok(at) => Some(std::mem::replace(&mut self.entries[at], value)),
            Err(hash) => {
                self.add(hash, key, value);
                None
            }
        }
    }

    pub fn or_insert_with(
        &mut self,
        place: Result<usize, u64>,
        key: K,
        value: impl FnOnce() -> V,
    ) -> &mut V {
        match place {
            Ok(at) => &mut self.entries[at],
            Err(hash) => self.add(hash, key, value()),
        }
    }

    fn add(&mut self, hash: u64, key: K, value: V) -> &mut V {
        match self.entries.raw_entry_mut_v1().from_hash(hash, |_| false) {
            RawEntryMut::Occupied(entry) => entry.into_mut(),
            RawEntryMut::Vacant(entry) => entry.insert_hashed_nocheck(hash, key, value).1,
        }
    }

    pub fn remove(&mut self, place: Result<usize, u64>) -> Option<V> {
        self.entries.swap_remove_index(place.ok()?).map(|(_, value)| value)
    }

    /// The same, with the others in the order that they had.
    pub fn shift_remove(&mut self, place: Result<usize, u64>) -> Option<V> {
        self.entries.shift_remove_index(place.ok()?).map(|(_, value)| value)
    }

    /// Leaves only the entries that the test holds for.
    pub fn retain(&mut self, test: impl FnMut(&K, &mut V) -> bool) {
        self.entries.retain(test);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> indexmap::map::Iter<'_, K, V> {
        self.entries.iter()
    }

    pub fn keys(&self) -> indexmap::map::Keys<'_, K, V> {
        self.entries.keys()
    }

    pub fn into_keys(self) -> indexmap::map::IntoKeys<K, V> {
        self.entries.into_keys()
    }

    pub fn into_values(self) -> indexmap::map::IntoValues<K, V> {
        self.entries.into_values()
    }

    pub fn values(&self) -> indexmap::map::Values<'_, K, V> {
        self.entries.values()
    }

    pub fn values_mut(&mut self) -> indexmap::map::ValuesMut<'_, K, V> {
        self.entries.values_mut()
    }
}

impl<'a, K, V> IntoIterator for &'a EqualMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = indexmap::map::Iter<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<K, V> IntoIterator for EqualMap<K, V> {
    type Item = (K, V);
    type IntoIter = indexmap::map::IntoIter<K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl<K, V> Index<Result<usize, u64>> for EqualMap<K, V> {
    type Output = V;

    fn index(&self, place: Result<usize, u64>) -> &V {
        self.get(place).expect("the key is there")
    }
}
