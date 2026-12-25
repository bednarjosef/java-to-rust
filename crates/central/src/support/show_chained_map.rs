impl<K: Show + HashCode + Eq, V: Show> Show for ChainedMap<K, V> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["{", "}"])
    }
}
