impl<T: HashCode, S> HashCode for HashSet<T, S> {
    fn hash_code(&self) -> i32 {
        self.iter().fold(0, |h: i32, x| h.wrapping_add(x.hash_code()))
    }
}

impl<T: HashCode> HashCode for BTreeSet<T> {
    fn hash_code(&self) -> i32 {
        self.iter().fold(0, |h: i32, x| h.wrapping_add(x.hash_code()))
    }
}

impl<K: HashCode, V: HashCode, S> HashCode for HashMap<K, V, S> {
    fn hash_code(&self) -> i32 {
        self.iter().fold(0, |h: i32, (k, v)| h.wrapping_add(k.hash_code() ^ v.hash_code()))
    }
}

impl<K: HashCode, V: HashCode> HashCode for BTreeMap<K, V> {
    fn hash_code(&self) -> i32 {
        self.iter().fold(0, |h: i32, (k, v)| h.wrapping_add(k.hash_code() ^ v.hash_code()))
    }
}
