/// How a map finds its keys, and the order that it lists them in.
pub trait Order<Q: ?Sized> {
    /// Whether the order is that of insertion; else it is that of the table.
    const LINKED: bool;
    fn hash(key: &Q) -> u32;
}

/// In the order in which the keys came.
#[derive(Clone)]
pub struct Insertion;
/// In the order of a table of chains that doubles when it is three quarters full.
#[derive(Clone)]
pub struct Buckets;

impl<Q: Hash + ?Sized> Order<Q> for Insertion {
    const LINKED: bool = true;

    #[inline]
    fn hash(key: &Q) -> u32 {
        let mut hasher = FastHasher::default();
        key.hash(&mut hasher);
        hasher.finish() as u32
    }
}

impl<Q: HashCode + ?Sized> Order<Q> for Buckets {
    const LINKED: bool = false;

    #[inline]
    fn hash(key: &Q) -> u32 {
        let code = key.hash_code() as u32;
        code ^ code >> 16
    }
}

pub type LinkedMap<K, V> = OrderedMap<K, V, Insertion>;
pub type ChainedMap<K, V> = OrderedMap<K, V, Buckets>;

const END: u32 = u32::MAX;

#[derive(Clone)]
struct Node<K, V> {
    hash: u32,
    next: u32,
    entry: Option<(K, V)>,
}

#[derive(Clone)]
pub struct OrderedMap<K, V, O> {
    /// The first node of each chain.
    table: Vec<u32>,
    nodes: Vec<Node<K, V>>,
    /// Nodes that hold nothing.
    free: Vec<u32>,
    order: PhantomData<O>,
}

impl<K, V, O> Default for OrderedMap<K, V, O> {
    fn default() -> OrderedMap<K, V, O> {
        OrderedMap { table: Vec::new(), nodes: Vec::new(), free: Vec::new(), order: PhantomData }
    }
}

#[allow(dead_code)]
impl<K: Eq, V, O: Order<K>> OrderedMap<K, V, O> {
    pub fn len(&self) -> usize {
        self.nodes.len() - self.free.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&mut self) {
        self.table.fill(END);
        self.nodes.clear();
        self.free.clear();
    }

    fn find<Q: Eq + ?Sized>(&self, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
        O: Order<Q>,
    {
        if self.table.is_empty() {
            return None;
        }
        let hash = <O as Order<Q>>::hash(key);
        let mut at = self.table[hash as usize & (self.table.len() - 1)];
        while at != END {
            let node = &self.nodes[at as usize];
            if node.hash == hash && node.entry.as_ref().is_some_and(|(k, _)| k.borrow() == key) {
                return Some(at as usize);
            }
            at = node.next;
        }
        None
    }

    pub fn contains_key<Q: Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        O: Order<Q>,
    {
        self.find(key).is_some()
    }

    pub fn get<Q: Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        O: Order<Q>,
    {
        self.nodes[self.find(key)?].entry.as_ref().map(|(_, v)| v)
    }

    pub fn get_mut<Q: Eq + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        O: Order<Q>,
    {
        let at = self.find(key)?;
        self.nodes[at].entry.as_mut().map(|(_, v)| v)
    }

    /// Puts a node at the end of its chain.
    fn link(&mut self, at: u32) {
        let slot = self.nodes[at as usize].hash as usize & (self.table.len() - 1);
        if self.table[slot] == END {
            self.table[slot] = at;
            return;
        }
        let mut last = self.table[slot] as usize;
        while self.nodes[last].next != END {
            last = self.nodes[last].next as usize;
        }
        self.nodes[last].next = at;
    }

    fn rebuild(&mut self, size: usize) {
        let order: Vec<u32> = if <O as Order<K>>::LINKED { (0..self.nodes.len() as u32).collect() } else { self.listed().map(|i| i as u32).collect() };
        self.table = vec![END; size];
        for at in order {
            self.nodes[at as usize].next = END;
            if self.nodes[at as usize].entry.is_some() {
                self.link(at);
            }
        }
    }

    /// The nodes in the order of the table.
    fn listed(&self) -> impl Iterator<Item = usize> {
        let there = |at: u32| (at != END).then_some(at as usize);
        self.table.iter().flat_map(move |first| std::iter::successors(there(*first), move |at| there(self.nodes[*at].next)))
    }

    fn add(&mut self, key: K, value: V) -> usize {
        if self.table.is_empty() {
            self.table = vec![END; 16];
        }
        let node = Node { hash: <O as Order<K>>::hash(&key), next: END, entry: Some((key, value)) };
        let at = match self.free.pop() {
            Some(at) if !<O as Order<K>>::LINKED => {
                self.nodes[at as usize] = node;
                at
            }
            gone => {
                self.free.extend(gone);
                self.nodes.push(node);
                self.nodes.len() as u32 - 1
            }
        };
        self.link(at);
        if self.len() > self.table.len() / 4 * 3 {
            self.rebuild(self.table.len() * 2);
        }
        at as usize
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(at) = self.find(&key) {
            let (_, old) = self.nodes[at].entry.as_mut().expect("found by its key");
            return Some(std::mem::replace(old, value));
        }
        self.add(key, value);
        None
    }

    pub fn remove<Q: Eq + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        O: Order<Q>,
    {
        let at = self.find(key)?;
        self.take(at).map(|(_, v)| v)
    }

    fn take(&mut self, at: usize) -> Option<(K, V)> {
        let Node { hash, next, .. } = self.nodes[at];
        let slot = hash as usize & (self.table.len() - 1);
        if self.table[slot] == at as u32 {
            self.table[slot] = next;
        } else {
            let mut before = self.table[slot] as usize;
            while self.nodes[before].next != at as u32 {
                before = self.nodes[before].next as usize;
            }
            self.nodes[before].next = next;
        }
        let entry = self.nodes[at].entry.take();
        self.free.push(at as u32);
        // Holes are closed once they are most of the nodes.
        if <O as Order<K>>::LINKED && self.free.len() > 16 && self.free.len() > self.nodes.len() / 2 {
            self.nodes.retain(|n| n.entry.is_some());
            self.free.clear();
            self.rebuild(self.table.len());
        }
        entry
    }

    pub fn entry(&mut self, key: K) -> Entry<'_, K, V, O> {
        let at = self.find(&key);
        Entry { map: self, key, at }
    }

    fn at(&self, i: usize) -> Option<(&K, &V)> {
        self.nodes[i].entry.as_ref().map(|(k, v)| (k, v))
    }

    pub fn iter(&self) -> Box<dyn Iterator<Item = (&K, &V)> + '_> {
        if <O as Order<K>>::LINKED {
            Box::new(self.nodes.iter().filter_map(|n| n.entry.as_ref().map(|(k, v)| (k, v))))
        } else {
            Box::new(self.listed().filter_map(|i| self.at(i)))
        }
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&K, &mut V)> {
        let mut at: Vec<usize> = if <O as Order<K>>::LINKED { (0..self.nodes.len()).collect() } else { self.listed().collect() };
        at.reverse();
        let mut nodes: Vec<Option<(&K, &mut V)>> = self.nodes.iter_mut().map(|n| n.entry.as_mut().map(|(k, v)| (&*k, v))).collect();
        std::iter::from_fn(move || at.pop().map(|i| nodes[i].take())).flatten()
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.iter_mut().map(|(_, v)| v)
    }

    pub fn into_keys(self) -> impl Iterator<Item = K> {
        self.into_iter().map(|(k, _)| k)
    }

    pub fn into_values(self) -> impl Iterator<Item = V> {
        self.into_iter().map(|(_, v)| v)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        for at in 0..self.nodes.len() {
            if at < self.nodes.len()
                && let Some((k, v)) = &mut self.nodes[at].entry
                && !keep(k, v)
            {
                self.nodes[at].entry = None;
                self.free.push(at as u32);
            }
        }
        for slot in 0..self.table.len() {
            let mut chain = Vec::new();
            let mut at = self.table[slot];
            while at != END {
                chain.push(at);
                at = self.nodes[at as usize].next;
            }
            self.table[slot] = END;
            for at in chain {
                self.nodes[at as usize].next = END;
                if self.nodes[at as usize].entry.is_some() {
                    self.link(at);
                }
            }
        }
    }
}

impl<K: Eq, V, O: Order<K>> IntoIterator for OrderedMap<K, V, O> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;

    fn into_iter(mut self) -> Self::IntoIter {
        let at: Vec<usize> = if <O as Order<K>>::LINKED { (0..self.nodes.len()).collect() } else { self.listed().collect() };
        let entries: Vec<(K, V)> = at.into_iter().filter_map(|i| self.nodes[i].entry.take()).collect();
        entries.into_iter()
    }
}

impl<'a, K: Eq, V, O: Order<K>> IntoIterator for &'a OrderedMap<K, V, O> {
    type Item = (&'a K, &'a V);
    type IntoIter = Box<dyn Iterator<Item = (&'a K, &'a V)> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<K: Eq, V, O: Order<K>> Extend<(K, V)> for OrderedMap<K, V, O> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, items: I) {
        for (k, v) in items {
            self.insert(k, v);
        }
    }
}

impl<K: Eq, V, O: Order<K>> FromIterator<(K, V)> for OrderedMap<K, V, O> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(items: I) -> OrderedMap<K, V, O> {
        let mut map = OrderedMap::default();
        map.extend(items);
        map
    }
}

impl<K: Eq, V: PartialEq, O: Order<K>> PartialEq for OrderedMap<K, V, O> {
    fn eq(&self, other: &OrderedMap<K, V, O>) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

pub struct Entry<'a, K, V, O> {
    map: &'a mut OrderedMap<K, V, O>,
    key: K,
    at: Option<usize>,
}

#[allow(dead_code)]
impl<'a, K: Eq, V, O: Order<K>> Entry<'a, K, V, O> {
    pub fn or_insert_with_key(self, value: impl FnOnce(&K) -> V) -> &'a mut V {
        let Entry { map, key, at } = self;
        let at = match at {
            Some(at) => at,
            None => {
                let value = value(&key);
                map.add(key, value)
            }
        };
        &mut map.nodes[at].entry.as_mut().expect("just found or added").1
    }

    pub fn or_insert_with(self, value: impl FnOnce() -> V) -> &'a mut V {
        self.or_insert_with_key(|_| value())
    }

    pub fn or_insert(self, value: V) -> &'a mut V {
        self.or_insert_with_key(|_| value)
    }

    pub fn or_default(self) -> &'a mut V
    where
        V: Default,
    {
        self.or_insert_with_key(|_| V::default())
    }

    pub fn and_modify(self, change: impl FnOnce(&mut V)) -> Entry<'a, K, V, O> {
        if let Some(at) = self.at {
            change(&mut self.map.nodes[at].entry.as_mut().expect("found by its key").1);
        }
        self
    }
}
