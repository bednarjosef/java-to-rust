impl<K: Show + Eq, V: Show, O: Order<K>> Show for OrderedMap<K, V, O> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["{", "}"])
    }
}
