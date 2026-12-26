/// A set whose elements are equal if a test says so, as the keys of an `EqualMap` are.
#[derive(Clone, Debug)]
pub struct EqualSet<T> {
    items: EqualMap<T, ()>,
}

impl<T> Default for EqualSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> EqualSet<T> {
    pub fn new() -> Self {
        Self { items: EqualMap::new() }
    }

    /// Where the element is that is the same, or the hash that a new one gets.
    pub fn find(&self, code: i32, same: impl Fn(&T) -> bool) -> Result<usize, u64> {
        self.items.find(code, same)
    }

    /// Whether it was not there.
    pub fn insert(&mut self, place: Result<usize, u64>, item: T) -> bool {
        self.items.insert(place, item, ()).is_none()
    }

    /// Whether it was there.
    pub fn remove(&mut self, place: Result<usize, u64>) -> bool {
        self.items.remove(place).is_some()
    }

    /// The same, with the others in the order that they had.
    pub fn shift_remove(&mut self, place: Result<usize, u64>) -> bool {
        self.items.shift_remove(place).is_some()
    }

    /// Leaves only the elements that the test holds for.
    pub fn retain(&mut self, mut test: impl FnMut(&T) -> bool) {
        self.items.retain(|item, _| test(item));
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> indexmap::map::Keys<'_, T, ()> {
        self.items.keys()
    }
}

impl<'a, T> IntoIterator for &'a EqualSet<T> {
    type Item = &'a T;
    type IntoIter = indexmap::map::Keys<'a, T, ()>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<T> IntoIterator for EqualSet<T> {
    type Item = T;
    type IntoIter = indexmap::map::IntoKeys<T, ()>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_keys()
    }
}
