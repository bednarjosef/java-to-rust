/// A map in the order in which its keys came.
#[derive(Clone)]
pub struct LinkedMap<K, V> {
    /// The first entry of each chain of those whose hashes end alike.
    heads: Vec<u32>,
    /// In their order, with holes where some were removed.
    entries: Vec<Link<K, V>>,
    holes: usize,
}

#[derive(Clone)]
pub struct Link<K, V> {
    hash: u32,
    next: u32,
    entry: Option<(K, V)>,
}

const LAST: u32 = u32::MAX;

impl<K, V> Default for LinkedMap<K, V> {
    fn default() -> LinkedMap<K, V> {
        LinkedMap { heads: Vec::new(), entries: Vec::new(), holes: 0 }
    }
}

#[allow(dead_code)]
impl<K: Hash + Eq, V> LinkedMap<K, V> {
    pub fn len(&self) -> usize {
        self.entries.len() - self.holes
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&mut self) {
        self.heads.fill(LAST);
        self.entries.clear();
        self.holes = 0;
    }

    fn hash<Q: Hash + ?Sized>(key: &Q) -> u32 {
        let mut hasher = FastHasher::default();
        key.hash(&mut hasher);
        hasher.finish() as u32
    }

    fn head(&self, hash: u32) -> usize {
        hash as usize & (self.heads.len() - 1)
    }

    fn find<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
    {
        if self.heads.is_empty() {
            return None;
        }
        let hash = Self::hash(key);
        let mut at = self.heads[self.head(hash)];
        while at != LAST {
            let link = &self.entries[at as usize];
            if link.hash == hash && link.entry.as_ref().is_some_and(|(k, _)| k.borrow() == key) {
                return Some(at as usize);
            }
            at = link.next;
        }
        None
    }

    pub fn contains_key<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.find(key).is_some()
    }

    pub fn get<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.entries[self.find(key)?].entry.as_ref().map(|(_, v)| v)
    }

    pub fn get_mut<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let at = self.find(key)?;
        self.entries[at].entry.as_mut().map(|(_, v)| v)
    }

    /// Closes the holes, and chains the entries anew.
    fn rebuild(&mut self, size: usize) {
        self.entries.retain(|e| e.entry.is_some());
        self.holes = 0;
        self.heads.clear();
        self.heads.resize(size, LAST);
        for at in 0..self.entries.len() {
            let head = self.head(self.entries[at].hash);
            self.entries[at].next = std::mem::replace(&mut self.heads[head], at as u32);
        }
    }

    fn add(&mut self, key: K, value: V) -> usize {
        if self.len() >= self.heads.len() / 4 * 3 {
            self.rebuild((self.heads.len() * 2).max(16));
        }
        let hash = Self::hash(&key);
        let at = self.entries.len();
        let head = self.head(hash);
        let next = std::mem::replace(&mut self.heads[head], at as u32);
        self.entries.push(Link { hash, next, entry: Some((key, value)) });
        at
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(at) = self.find(&key) {
            let (_, old) = self.entries[at].entry.as_mut().expect("found by its key");
            return Some(std::mem::replace(old, value));
        }
        self.add(key, value);
        None
    }

    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let at = self.find(key)?;
        let (head, next) = (self.head(self.entries[at].hash), self.entries[at].next);
        let mut before = self.heads[head] as usize;
        if before == at {
            self.heads[head] = next;
        } else {
            while self.entries[before].next != at as u32 {
                before = self.entries[before].next as usize;
            }
            self.entries[before].next = next;
        }
        let entry = self.entries[at].entry.take();
        self.holes += 1;
        if self.holes > 16 && self.holes > self.entries.len() / 2 {
            self.rebuild(self.heads.len());
        }
        entry.map(|(_, v)| v)
    }

    pub fn entry(&mut self, key: K) -> LinkedEntry<'_, K, V> {
        let at = self.find(&key);
        LinkedEntry { map: self, key, at }
    }

    pub fn iter(&self) -> <&LinkedMap<K, V> as IntoIterator>::IntoIter {
        self.into_iter()
    }

    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (&K, &mut V)> {
        self.entries.iter_mut().filter_map(|e| e.entry.as_mut().map(|(k, v)| (&*k, v)))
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

    pub fn into_keys(self) -> impl Iterator<Item = K> {
        self.into_iter().map(|(k, _)| k)
    }

    pub fn into_values(self) -> impl Iterator<Item = V> {
        self.into_iter().map(|(_, v)| v)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        for e in &mut self.entries {
            if e.entry.as_mut().is_some_and(|(k, v)| !keep(k, v)) {
                e.entry = None;
            }
        }
        self.rebuild(self.heads.len());
    }
}

impl<K, V> IntoIterator for LinkedMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::iter::FilterMap<std::vec::IntoIter<Link<K, V>>, fn(Link<K, V>) -> Option<(K, V)>>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter().filter_map(|e| e.entry)
    }
}

impl<'a, K, V> IntoIterator for &'a LinkedMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = std::iter::FilterMap<
        std::slice::Iter<'a, Link<K, V>>,
        fn(&'a Link<K, V>) -> Option<(&'a K, &'a V)>,
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter().filter_map(|e| e.entry.as_ref().map(|(k, v)| (k, v)))
    }
}

impl<K: Hash + Eq, V> Extend<(K, V)> for LinkedMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, items: I) {
        for (k, v) in items {
            self.insert(k, v);
        }
    }
}

impl<K: Hash + Eq, V> FromIterator<(K, V)> for LinkedMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(items: I) -> LinkedMap<K, V> {
        let mut map = LinkedMap::default();
        map.extend(items);
        map
    }
}

impl<K: Hash + Eq, V: PartialEq> PartialEq for LinkedMap<K, V> {
    fn eq(&self, other: &LinkedMap<K, V>) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

pub struct LinkedEntry<'a, K, V> {
    map: &'a mut LinkedMap<K, V>,
    key: K,
    at: Option<usize>,
}

#[allow(dead_code)]
impl<'a, K: Hash + Eq, V> LinkedEntry<'a, K, V> {
    pub fn or_insert_with_key(self, value: impl FnOnce(&K) -> V) -> &'a mut V {
        let LinkedEntry { map, key, at } = self;
        let at = match at {
            Some(at) => at,
            None => {
                let value = value(&key);
                map.add(key, value)
            }
        };
        &mut map.entries[at].entry.as_mut().expect("just found or added").1
    }

    pub fn or_insert_with(self, value: impl FnOnce() -> V) -> &'a mut V {
        self.or_insert_with_key(|_| value())
    }

    pub fn or_insert(self, value: V) -> &'a mut V {
        self.or_insert_with_key(|_| value)
    }

    pub fn or_default(self) -> &'a mut V
    where
        V: Default,
    {
        self.or_insert_with_key(|_| V::default())
    }

    pub fn and_modify(self, change: impl FnOnce(&mut V)) -> LinkedEntry<'a, K, V> {
        if let Some(at) = self.at {
            change(&mut self.map.entries[at].entry.as_mut().expect("found by its key").1);
        }
        self
    }
}
