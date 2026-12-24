impl<T> Pool<T> {
    /// How many objects there are.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Drops all but the first `len` objects: nothing refers to the others any more.
    pub fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }
}
