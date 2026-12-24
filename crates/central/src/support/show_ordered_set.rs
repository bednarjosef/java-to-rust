impl<T: Show + Eq, O: Order<T>> Show for OrderedSet<T, O> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["[", "]"])
    }
}
