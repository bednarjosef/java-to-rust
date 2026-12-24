/// The map of the entries, no two of which have the same key.
pub fn unique<K, V, M: FromIterator<(K, V)>>(entries: impl Iterator<Item = (K, V)>, len: fn(&M) -> usize) -> M {
    let mut n = 0;
    let map: M = entries.inspect(|_| n += 1).collect();
    assert!(len(&map) == n, "java.lang.IllegalStateException: Duplicate key");
    map
}
