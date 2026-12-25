impl<K: Show + Hash + Eq, V: Show> Show for LinkedMap<K, V> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["{", "}"])
    }
}
