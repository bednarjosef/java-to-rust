impl<T: Show> Show for Heap<T> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["[", "]"])
    }
}
