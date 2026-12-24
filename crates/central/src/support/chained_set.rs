/// A set in the order of its table, like `ChainedMap`.
#[derive(Clone)]
pub struct ChainedSet<T>(ChainedMap<T, ()>);

impl<T> Default for ChainedSet<T> {
    fn default() -> ChainedSet<T> {
        ChainedSet(ChainedMap::default())
    }
}

#[allow(dead_code)]
impl<T: HashCode + Eq> ChainedSet<T> {
    /// A set whose table starts with `n` places or more.
    pub fn with_capacity(n: usize) -> ChainedSet<T> {
        ChainedSet(ChainedMap::with_capacity(n))
    }

    /// A set of these items, with a table for all of them from the start.
    pub fn copy(items: impl Iterator<Item = T>) -> ChainedSet<T> {
        let items: Vec<T> = items.collect();
        let mut set = ChainedSet::with_capacity((items.len().max(12) * 4).div_ceil(3));
        set.extend(items);
        set
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn contains<Q: HashCode + Eq + ?Sized>(&self, item: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.0.contains_key(item)
    }

    /// Whether the item was not there before.
    pub fn insert(&mut self, item: T) -> bool {
        self.0.insert(item, ()).is_none()
    }

    pub fn remove<Q: HashCode + Eq + ?Sized>(&mut self, item: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.0.remove(item).is_some()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.0.keys()
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.0.retain(|item, ()| keep(item));
    }
}

impl<T: HashCode + Eq> IntoIterator for ChainedSet<T> {
    type Item = T;
    type IntoIter = std::iter::Map<<ChainedMap<T, ()> as IntoIterator>::IntoIter, fn((T, ())) -> T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter().map(|(item, ())| item)
    }
}

impl<'a, T: HashCode + Eq> IntoIterator for &'a ChainedSet<T> {
    type Item = &'a T;
    type IntoIter = std::iter::Map<<&'a ChainedMap<T, ()> as IntoIterator>::IntoIter, fn((&'a T, &())) -> &'a T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(item, ())| item)
    }
}

impl<T: HashCode + Eq> Extend<T> for ChainedSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        for item in items {
            self.insert(item);
        }
    }
}

impl<T: HashCode + Eq> FromIterator<T> for ChainedSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> ChainedSet<T> {
        let mut set = ChainedSet::default();
        set.extend(items);
        set
    }
}

impl<T: HashCode + Eq> PartialEq for ChainedSet<T> {
    fn eq(&self, other: &ChainedSet<T>) -> bool {
        self.0 == other.0
    }
}
