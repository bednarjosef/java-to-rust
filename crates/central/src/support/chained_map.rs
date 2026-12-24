/// A map in the order of its table: a chain of nodes for each of its places, by the hash codes of
/// the keys. The program can see that order, so every step that shapes it is there: when the
/// table doubles, at which end of its chain a new node goes, and what becomes of a long chain.
#[derive(Clone)]
pub struct ChainedMap<K, V> {
    /// The first node of each chain; there are none before the first entry.
    table: Vec<u32>,
    /// How large the table starts, if that was said.
    size: usize,
    nodes: Vec<Node<K, V>>,
    /// Nodes that hold nothing.
    free: Vec<u32>,
    trees: HashMap<usize, Tree>,
}

#[derive(Clone)]
struct Node<K, V> {
    hash: i32,
    next: u32,
    entry: Option<(K, V)>,
}

const END: u32 = u32::MAX;

impl<K, V> Default for ChainedMap<K, V> {
    fn default() -> ChainedMap<K, V> {
        ChainedMap { table: Vec::new(), size: 0, nodes: Vec::new(), free: Vec::new(), trees: HashMap::new() }
    }
}

#[allow(dead_code)]
impl<K: HashCode + Eq, V> ChainedMap<K, V> {
    /// A map whose table starts with `n` places or more.
    pub fn with_capacity(n: usize) -> ChainedMap<K, V> {
        ChainedMap { size: n.next_power_of_two(), ..ChainedMap::default() }
    }

    /// A map of these entries, with a table for all of them from the start.
    pub fn copy(entries: impl Iterator<Item = (K, V)>) -> ChainedMap<K, V> {
        let mut map = ChainedMap::default();
        map.put_all(entries);
        map
    }

    /// Puts the entries in, once the table is large enough for as many more.
    pub fn put_all(&mut self, entries: impl Iterator<Item = (K, V)>) {
        let entries: Vec<(K, V)> = entries.collect();
        if self.table.is_empty() && !entries.is_empty() {
            self.size = self.size.max((entries.len() * 4).div_ceil(3).next_power_of_two());
        }
        while !self.table.is_empty() && entries.len() > self.table.len() * 3 / 4 {
            self.grow();
        }
        self.extend(entries);
    }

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
        self.trees.clear();
    }

    fn slot(&self, hash: i32) -> usize {
        hash as usize & (self.table.len() - 1)
    }

    /// The nodes of a chain from this one on.
    fn chain(&self, from: u32) -> impl Iterator<Item = u32> {
        let there = |at: u32| (at != END).then_some(at);
        std::iter::successors(there(from), move |at| there(self.nodes[*at as usize].next))
    }

    /// The nodes in the order of the table.
    fn listed(&self) -> impl Iterator<Item = usize> {
        self.table.iter().flat_map(|first| self.chain(*first)).map(|at| at as usize)
    }

    fn find<Q: HashCode + Eq + ?Sized>(&self, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
    {
        if self.table.is_empty() {
            return None;
        }
        let hash = spread(key);
        let same = |at: &u32| {
            let node = &self.nodes[*at as usize];
            node.hash == hash && node.entry.as_ref().is_some_and(|(k, _)| k.borrow() == key)
        };
        self.chain(self.table[self.slot(hash)]).find(same).map(|at| at as usize)
    }

    pub fn contains_key<Q: HashCode + Eq + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.find(key).is_some()
    }

    pub fn get<Q: HashCode + Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.nodes[self.find(key)?].entry.as_ref().map(|(_, v)| v)
    }

    pub fn get_mut<Q: HashCode + Eq + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let at = self.find(key)?;
        self.nodes[at].entry.as_mut().map(|(_, v)| v)
    }

    /// Doubles the table. What was one chain becomes two, each in the order that it had.
    fn grow(&mut self) {
        if self.table.is_empty() {
            self.table = vec![END; if self.size == 0 { 16 } else { self.size }];
            return;
        }
        let half = self.table.len();
        self.table.resize(half * 2, END);
        for slot in 0..half {
            let chain: Vec<u32> = self.chain(self.table[slot]).collect();
            let stays = |at: &u32| self.nodes[*at as usize].hash as usize & half == 0;
            let (low, high): (Vec<u32>, Vec<u32>) = chain.into_iter().partition(stays);
            let split = !low.is_empty() && !high.is_empty();
            let tree = self.trees.remove(&slot);
            for (slot, part) in [(slot, low), (slot + half, high)] {
                self.set_chain(slot, &part);
                if tree.is_some() && part.len() > 6 {
                    if split {
                        self.plant(slot);
                    } else {
                        self.trees.extend(tree.clone().map(|t| (slot, t)));
                    }
                }
            }
        }
    }

    fn set_chain(&mut self, slot: usize, chain: &[u32]) {
        self.table[slot] = chain.first().copied().unwrap_or(END);
        for (i, at) in chain.iter().enumerate() {
            self.nodes[*at as usize].next = chain.get(i + 1).copied().unwrap_or(END);
        }
    }

    /// The side on which one node belongs in a tree, seen from another.
    fn side(nodes: &[Node<K, V>]) -> impl Fn(u32, u32) -> usize {
        |a, b| {
            let ([x, y], [p, q]) = ([a, b].map(|n| &nodes[n as usize]), [a, b]);
            let keys = || x.entry.as_ref().zip(y.entry.as_ref()).map_or(Ordering::Equal, |(x, y)| x.0.order(&y.0));
            usize::from(x.hash.cmp(&y.hash).then_with(keys).then(p.cmp(&q)).is_gt())
        }
    }

    /// Makes a tree of a chain that has become long.
    fn plant(&mut self, slot: usize) {
        let mut tree = Tree { root: END, nodes: HashMap::new() };
        for at in self.chain(self.table[slot]) {
            tree.add(at, &Self::side(&self.nodes));
        }
        self.keep(slot, tree);
    }

    /// Stores the tree of a chain. Its root is the first of the chain.
    fn keep(&mut self, slot: usize, tree: Tree) {
        let root = tree.root;
        if self.table[slot] != root {
            self.unlink(slot, root);
            self.nodes[root as usize].next = self.table[slot];
            self.table[slot] = root;
        }
        self.trees.insert(slot, tree);
    }

    fn unlink(&mut self, slot: usize, at: u32) {
        let next = self.nodes[at as usize].next;
        let before = self.chain(self.table[slot]).find(|n| self.nodes[*n as usize].next == at);
        match before {
            Some(before) => self.nodes[before as usize].next = next,
            None => self.table[slot] = next,
        }
    }

    /// Adds an entry whose key is new: at the end of its chain, or in front of it.
    fn add(&mut self, key: K, value: V, front: bool) -> usize {
        if self.table.is_empty() {
            self.grow();
        }
        let node = Node { hash: spread(&key), next: END, entry: Some((key, value)) };
        let slot = self.slot(node.hash);
        let at = self.free.pop().unwrap_or(self.nodes.len() as u32);
        if at as usize == self.nodes.len() {
            self.nodes.push(node);
        } else {
            self.nodes[at as usize] = node;
        }
        let first = self.table[slot];
        if let Some(mut tree) = self.trees.remove(&slot) {
            let above = tree.add(at, &Self::side(&self.nodes)) as usize;
            self.nodes[at as usize].next = self.nodes[above].next;
            self.nodes[above].next = at;
            self.keep(slot, tree);
        } else {
            let (count, last) = self.chain(first).fold((0, None), |(n, _), at| (n + 1, Some(at)));
            match last {
                Some(last) if !front => self.nodes[last as usize].next = at,
                _ => {
                    self.nodes[at as usize].next = first;
                    self.table[slot] = at;
                }
            }
            if count + usize::from(front) > 7 {
                if self.table.len() < 64 { self.grow() } else { self.plant(slot) }
            }
        }
        if !front && self.len() > self.table.len() * 3 / 4 {
            self.grow();
        }
        at as usize
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(at) = self.find(&key) {
            let (_, old) = self.nodes[at].entry.as_mut().expect("found by its key");
            return Some(std::mem::replace(old, value));
        }
        self.add(key, value, false);
        None
    }

    pub fn remove<Q: HashCode + Eq + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let at = self.find(key)?;
        self.take(at, true).map(|(_, v)| v)
    }

    /// Takes a node out. An iterator that does so leaves the rest of the chain as it is.
    fn take(&mut self, at: usize, moves: bool) -> Option<(K, V)> {
        let slot = self.slot(self.nodes[at].hash);
        self.unlink(slot, at as u32);
        if let Some(mut tree) = self.trees.remove(&slot) {
            let left = tree.below(tree.root, 0);
            let small = tree.below(left, 0) == END || tree.below(tree.root, 1) == END;
            tree.remove(at as u32, &Self::side(&self.nodes));
            if tree.root != END && !(moves && small) {
                if moves {
                    self.keep(slot, tree);
                } else {
                    self.trees.insert(slot, tree);
                }
            }
        }
        self.free.push(at as u32);
        self.nodes[at].entry.take()
    }

    /// The place of the key's value, for a value that depends on the one there.
    pub fn entry(&mut self, key: K) -> Entry<'_, K, V> {
        // The table grows here for what the last entry added.
        if self.table.is_empty() || self.len() > self.table.len() * 3 / 4 {
            self.grow();
        }
        Entry { front: true, ..self.place(key) }
    }

    /// The place of the key's value, where `insert` puts it.
    pub fn place(&mut self, key: K) -> Entry<'_, K, V> {
        let at = self.find(&key);
        Entry { map: self, key, at, front: false }
    }

    pub fn iter(&self) -> Iter<'_, K, V> {
        Iter { map: self, slot: 0, at: END }
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&K, &mut V)> {
        let order: Vec<usize> = self.listed().collect();
        let mut entries: Vec<Option<(&K, &mut V)>> =
            self.nodes.iter_mut().map(|n| n.entry.as_mut().map(|(k, v)| (&*k, v))).collect();
        order.into_iter().filter_map(move |at| entries[at].take())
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
        for at in self.listed().collect::<Vec<usize>>() {
            if self.nodes[at].entry.as_mut().is_some_and(|(k, v)| !keep(k, v)) {
                self.take(at, false);
            }
        }
    }
}

fn spread<Q: HashCode + ?Sized>(key: &Q) -> i32 {
    let code = key.hash_code();
    code ^ (code as u32 >> 16) as i32
}

impl<K: HashCode + Eq, V> IntoIterator for ChainedMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;

    fn into_iter(mut self) -> Self::IntoIter {
        let order: Vec<usize> = self.listed().collect();
        let entries: Vec<(K, V)> = order.into_iter().filter_map(|at| self.nodes[at].entry.take()).collect();
        entries.into_iter()
    }
}

impl<'a, K: HashCode + Eq, V> IntoIterator for &'a ChainedMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

pub struct Iter<'a, K, V> {
    map: &'a ChainedMap<K, V>,
    slot: usize,
    at: u32,
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<(&'a K, &'a V)> {
        while self.at == END {
            self.at = *self.map.table.get(self.slot)?;
            self.slot += 1;
        }
        let node = &self.map.nodes[self.at as usize];
        self.at = node.next;
        node.entry.as_ref().map(|(k, v)| (k, v))
    }
}

impl<K: HashCode + Eq, V> Extend<(K, V)> for ChainedMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, items: I) {
        for (k, v) in items {
            self.insert(k, v);
        }
    }
}

impl<K: HashCode + Eq, V> FromIterator<(K, V)> for ChainedMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(items: I) -> ChainedMap<K, V> {
        let mut map = ChainedMap::default();
        map.extend(items);
        map
    }
}

impl<K: HashCode + Eq, V: PartialEq> PartialEq for ChainedMap<K, V> {
    fn eq(&self, other: &ChainedMap<K, V>) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

pub struct Entry<'a, K, V> {
    map: &'a mut ChainedMap<K, V>,
    key: K,
    at: Option<usize>,
    front: bool,
}

#[allow(dead_code)]
impl<'a, K: HashCode + Eq, V> Entry<'a, K, V> {
    pub fn or_insert_with_key(self, value: impl FnOnce(&K) -> V) -> &'a mut V {
        let Entry { map, key, at, front } = self;
        let at = match at {
            Some(at) => at,
            None => {
                let value = value(&key);
                map.add(key, value, front)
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

    /// Puts the value there, whatever was there before.
    pub fn set(self, value: V) {
        match self.at {
            Some(at) => self.map.nodes[at].entry = Some((self.key, value)),
            None => drop(self.map.add(self.key, value, self.front)),
        }
    }

    pub fn and_modify(self, change: impl FnOnce(&mut V)) -> Entry<'a, K, V> {
        if let Some(at) = self.at {
            change(&mut self.map.nodes[at].entry.as_mut().expect("found by its key").1);
        }
        self
    }
}
