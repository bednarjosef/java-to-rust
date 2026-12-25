/// A map that gives its entries in the order in which their keys came.
#[derive(Clone)]
pub struct LinkedMap<K, V> {
    /// Where the entry of each key is.
    places: HashMap<K, usize>,
    /// The entries, with holes where some were removed.
    entries: Vec<Option<(K, V)>>,
}

impl<K: Hash + Eq + Clone, V> LinkedMap<K, V> {
    pub fn new() -> LinkedMap<K, V> {
        LinkedMap { places: HashMap::new(), entries: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    pub fn clear(&mut self) {
        self.places.clear();
        self.entries.clear();
    }

    pub fn contains_key<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.places.contains_key(key)
    }

    pub fn get<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.entries[*self.places.get(key)?].as_ref().map(|(_, value)| value)
    }

    pub fn get_mut<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        self.entries[*self.places.get(key)?].as_mut().map(|(_, value)| value)
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(old) = self.get_mut(&key) {
            return Some(std::mem::replace(old, value));
        }
        self.places.insert(key.clone(), self.entries.len());
        self.entries.push(Some((key, value)));
        None
    }

    /// The value of the key, which gets this one if it has none.
    pub fn or_insert_with(&mut self, key: K, value: impl FnOnce(&K) -> V) -> &mut V {
        if !self.contains_key(&key) {
            let value = value(&key);
            self.insert(key.clone(), value);
        }
        self.get_mut(&key).expect("it was just there")
    }

    /// Puts the value there, or has `join` bring it together with the one that is there.
    pub fn merge(&mut self, key: K, value: V, join: impl FnOnce(&mut V, V)) -> &mut V {
        match self.get_mut(&key) {
            Some(old) => join(old, value),
            None => _ = self.insert(key.clone(), value),
        }
        self.get_mut(&key).expect("it was just there")
    }

    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let at = self.places.remove(key)?;
        let entry = self.entries[at].take();
        if self.entries.len() > 2 * self.places.len() + 16 {
            self.close();
        }
        entry.map(|(_, value)| value)
    }

    /// Closes the holes.
    fn close(&mut self) {
        self.entries.retain(Option::is_some);
        self.places = self.entries.iter().flatten().enumerate().map(|(i, (k, _))| (k.clone(), i)).collect();
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> {
        self.entries.iter().flatten().map(|(k, v)| (k, v))
    }

    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (&K, &mut V)> {
        self.entries.iter_mut().flatten().map(|(k, v)| (&*k, v))
    }

    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> {
        self.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }

    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut V> {
        self.iter_mut().map(|(_, v)| v)
    }

    pub fn into_keys(self) -> impl DoubleEndedIterator<Item = K> {
        self.entries.into_iter().flatten().map(|(k, _)| k)
    }

    pub fn into_values(self) -> impl DoubleEndedIterator<Item = V> {
        self.entries.into_iter().flatten().map(|(_, v)| v)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        self.entries.retain_mut(|e| e.as_mut().is_some_and(|(k, v)| keep(k, v)));
        self.close();
    }
}

impl<K, V> IntoIterator for LinkedMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::iter::Flatten<std::vec::IntoIter<Option<(K, V)>>>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter().flatten()
    }
}

impl<'a, K, V> IntoIterator for &'a LinkedMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter =
        std::iter::Map<std::iter::Flatten<std::slice::Iter<'a, Option<(K, V)>>>, fn(&'a (K, V)) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter().flatten().map(|(k, v)| (k, v))
    }
}

impl<K: Hash + Eq + Clone, V> Extend<(K, V)> for LinkedMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, items: I) {
        for (key, value) in items {
            self.insert(key, value);
        }
    }
}

impl<K: Hash + Eq + Clone, V> FromIterator<(K, V)> for LinkedMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(items: I) -> LinkedMap<K, V> {
        let mut map = LinkedMap::new();
        map.extend(items);
        map
    }
}

impl<K: Hash + Eq + Clone, V> Default for LinkedMap<K, V> {
    fn default() -> LinkedMap<K, V> {
        LinkedMap::new()
    }
}

impl<K: Hash + Eq + Clone, V: PartialEq> PartialEq for LinkedMap<K, V> {
    fn eq(&self, other: &LinkedMap<K, V>) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}
