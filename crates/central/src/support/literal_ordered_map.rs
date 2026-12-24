impl<K: Literal + Eq, V: Literal, O: Order<K>> Literal for OrderedMap<K, V, O> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_pairs(f, self.iter())
    }
}
