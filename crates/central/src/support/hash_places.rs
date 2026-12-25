/// Objects that have no hash code of their own: any one does.
impl<T> HashCode for Id<T> {
    fn hash_code(&self) -> i32 {
        self.0.get() as i32
    }
}
