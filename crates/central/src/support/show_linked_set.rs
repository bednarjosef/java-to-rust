impl<T: Show + Hash + Eq> Show for LinkedSet<T> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["[", "]"])
    }
}
