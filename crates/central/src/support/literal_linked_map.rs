impl<K: Literal + Hash + Eq, V: Literal> Literal for LinkedMap<K, V> {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_pairs(f, self.iter())
    }
}
