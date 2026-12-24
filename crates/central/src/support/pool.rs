/// The objects of one type, side by side. They refer to one another by their places here.
#[derive(Default)]
pub struct Pool<T>(Vec<T>);

/// The place of an object in its pool, in 4 bytes.
pub struct Id<T>(NonZeroU32, PhantomData<fn() -> T>);

#[allow(dead_code)]
impl<T> Pool<T> {
    pub fn new() -> Pool<T> {
        Pool(Vec::new())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Drops all but the first `len` objects: nothing refers to the others any more.
    pub fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn add(&mut self, object: T) -> Id<T> {
        self.0.push(object);
        Id(NonZeroU32::new(self.0.len() as u32).expect("fewer than 2^32 objects"), PhantomData)
    }
}

impl<T> Index<Id<T>> for Pool<T> {
    type Output = T;

    #[inline]
    fn index(&self, id: Id<T>) -> &T {
        &self.0[id.0.get() as usize - 1]
    }
}

impl<T> IndexMut<Id<T>> for Pool<T> {
    #[inline]
    fn index_mut(&mut self, id: Id<T>) -> &mut T {
        &mut self.0[id.0.get() as usize - 1]
    }
}

impl<T> Id<T> {
    /// The place of no object, for a field that is never read.
    #[allow(dead_code)]
    pub const NONE: Id<T> = Id(NonZeroU32::MAX, PhantomData);
}

impl<T> Clone for Id<T> {
    #[inline]
    fn clone(&self) -> Id<T> {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    #[inline]
    fn eq(&self, other: &Id<T>) -> bool {
        self.0 == other.0
    }
}

impl<T> Eq for Id<T> {}

impl<T> std::hash::Hash for Id<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
