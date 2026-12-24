pub type LinkedSet<T> = OrderedSet<T, Insertion>;
pub type ChainedSet<T> = OrderedSet<T, Buckets>;

#[derive(Clone)]
pub struct OrderedSet<T, O>(OrderedMap<T, (), O>);

impl<T, O> Default for OrderedSet<T, O> {
    fn default() -> OrderedSet<T, O> {
        OrderedSet(OrderedMap::default())
    }
}

#[allow(dead_code)]
impl<T: Eq, O: Order<T>> OrderedSet<T, O> {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn contains<Q: Eq + ?Sized>(&self, item: &Q) -> bool
    where
        T: Borrow<Q>,
        O: Order<Q>,
    {
        self.0.contains_key(item)
    }

    /// Whether the item was not there before.
    pub fn insert(&mut self, item: T) -> bool {
        if self.0.contains_key(&item) {
            return false;
        }
        self.0.add(item, ());
        true
    }

    pub fn remove<Q: Eq + ?Sized>(&mut self, item: &Q) -> bool
    where
        T: Borrow<Q>,
        O: Order<Q>,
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

impl<T: Eq, O: Order<T>> IntoIterator for OrderedSet<T, O> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        let items: Vec<T> = self.0.into_keys().collect();
        items.into_iter()
    }
}

impl<'a, T: Eq, O: Order<T>> IntoIterator for &'a OrderedSet<T, O> {
    type Item = &'a T;
    type IntoIter = Box<dyn Iterator<Item = &'a T> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.0.keys())
    }
}

impl<T: Eq, O: Order<T>> Extend<T> for OrderedSet<T, O> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        for item in items {
            self.insert(item);
        }
    }
}

impl<T: Eq, O: Order<T>> FromIterator<T> for OrderedSet<T, O> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> OrderedSet<T, O> {
        let mut set = OrderedSet::default();
        set.extend(items);
        set
    }
}

impl<T: Eq, O: Order<T>> PartialEq for OrderedSet<T, O> {
    fn eq(&self, other: &OrderedSet<T, O>) -> bool {
        self.len() == other.len() && self.iter().all(|item| other.contains(item))
    }
}
