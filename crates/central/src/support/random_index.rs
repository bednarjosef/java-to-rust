impl Random {
    /// The place of any one of `len` elements.
    pub fn index(&mut self, len: usize) -> usize {
        self.below(len as i32) as usize
    }
}
