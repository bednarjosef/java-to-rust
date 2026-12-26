/// The names in a path, from the one next to its root.
pub fn names_in<P: AsRef<Path> + ?Sized>(path: &P) -> impl DoubleEndedIterator<Item = &Path> {
    path.as_ref().iter().map(Path::new).filter(|name| !name.has_root())
}
