/// A set in the order in which its items came.
#[derive(Clone)]
pub struct LinkedSet<T>(LinkedMap<T, ()>);

impl<T> Default for LinkedSet<T> {
    fn default() -> LinkedSet<T> {
        LinkedSet(LinkedMap::default())
    }
}

#[allow(dead_code)]
impl<T: Hash + Eq> LinkedSet<T> {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn contains<Q: Hash + Eq + ?Sized>(&self, item: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.0.contains_key(item)
    }

    /// Whether the item was not there before.
    pub fn insert(&mut self, item: T) -> bool {
        self.0.insert(item, ()).is_none()
    }

    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, item: &Q) -> bool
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

impl<T: Hash + Eq> IntoIterator for LinkedSet<T> {
    type Item = T;
    type IntoIter = std::iter::Map<<LinkedMap<T, ()> as IntoIterator>::IntoIter, fn((T, ())) -> T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter().map(|(item, ())| item)
    }
}

impl<'a, T: Hash + Eq> IntoIterator for &'a LinkedSet<T> {
    type Item = &'a T;
    type IntoIter = std::iter::Map<<&'a LinkedMap<T, ()> as IntoIterator>::IntoIter, fn((&'a T, &())) -> &'a T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(item, ())| item)
    }
}

impl<T: Hash + Eq> Extend<T> for LinkedSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        for item in items {
            self.insert(item);
        }
    }
}

impl<T: Hash + Eq> FromIterator<T> for LinkedSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> LinkedSet<T> {
        let mut set = LinkedSet::default();
        set.extend(items);
        set
    }
}

impl<T: Hash + Eq> PartialEq for LinkedSet<T> {
    fn eq(&self, other: &LinkedSet<T>) -> bool {
        self.0 == other.0
    }
}
