impl<T: Show + HashCode + Eq> Show for ChainedSet<T> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["[", "]"])
    }
}
