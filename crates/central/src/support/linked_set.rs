/// A set that gives its items in the order in which they came.
#[derive(Clone)]
pub struct LinkedSet<T>(LinkedMap<T, ()>);

impl<T: Hash + Eq + Clone> LinkedSet<T> {
    pub fn new() -> LinkedSet<T> {
        LinkedSet(LinkedMap::new())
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

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.0.keys()
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.0.retain(|item, ()| keep(item));
    }
}

impl<T> IntoIterator for LinkedSet<T> {
    type Item = T;
    type IntoIter = std::iter::Map<<LinkedMap<T, ()> as IntoIterator>::IntoIter, fn((T, ())) -> T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter().map(|(item, ())| item)
    }
}

impl<'a, T> IntoIterator for &'a LinkedSet<T> {
    type Item = &'a T;
    type IntoIter = std::iter::Map<<&'a LinkedMap<T, ()> as IntoIterator>::IntoIter, fn((&'a T, &())) -> &'a T>;

    fn into_iter(self) -> Self::IntoIter {
        (&self.0).into_iter().map(|(item, ())| item)
    }
}

impl<T: Hash + Eq + Clone> Extend<T> for LinkedSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        for item in items {
            self.insert(item);
        }
    }
}

impl<T: Hash + Eq + Clone> FromIterator<T> for LinkedSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> LinkedSet<T> {
        let mut set = LinkedSet::new();
        set.extend(items);
        set
    }
}

impl<T: Hash + Eq + Clone> Default for LinkedSet<T> {
    fn default() -> LinkedSet<T> {
        LinkedSet::new()
    }
}

impl<T: Hash + Eq + Clone> PartialEq for LinkedSet<T> {
    fn eq(&self, other: &LinkedSet<T>) -> bool {
        self.0 == other.0
    }
}
