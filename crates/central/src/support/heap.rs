/// A queue that gives its least element first. Of several that are equal, it gives the one that a
/// binary heap has on top.
#[derive(Clone)]
pub struct Heap<T> {
    items: Vec<T>,
    less: fn(&T, &T) -> bool,
}

#[allow(dead_code)]
impl<T> Heap<T> {
    pub fn new(less: fn(&T, &T) -> bool) -> Heap<T> {
        Heap { items: Vec::new(), less }
    }

    /// A queue of these items, which are put in order all at once.
    pub fn of(items: Vec<T>, less: fn(&T, &T) -> bool) -> Heap<T> {
        let mut heap = Heap { items, less };
        heap.settle();
        heap
    }

    fn settle(&mut self) {
        for at in (0..self.items.len() / 2).rev() {
            self.down(at);
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn peek(&self) -> Option<&T> {
        self.items.first()
    }

    pub fn push(&mut self, item: T) {
        self.items.push(item);
        self.up(self.items.len() - 1);
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.items.is_empty() {
            return None;
        }
        let least = self.items.swap_remove(0);
        self.down(0);
        Some(least)
    }

    fn up(&mut self, mut at: usize) {
        while at > 0 {
            let above = (at - 1) / 2;
            if !(self.less)(&self.items[at], &self.items[above]) {
                break;
            }
            self.items.swap(at, above);
            at = above;
        }
    }

    fn down(&mut self, mut at: usize) {
        loop {
            let mut below = 2 * at + 1;
            if below >= self.items.len() {
                break;
            }
            if below + 1 < self.items.len() && (self.less)(&self.items[below + 1], &self.items[below]) {
                below += 1;
            }
            if !(self.less)(&self.items[below], &self.items[at]) {
                break;
            }
            self.items.swap(at, below);
            at = below;
        }
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    pub fn remove(&mut self, at: usize) -> T {
        let gone = self.items.swap_remove(at);
        if at < self.items.len() {
            self.down(at);
            self.up(at);
        }
        gone
    }

    pub fn retain(&mut self, keep: impl FnMut(&T) -> bool) {
        self.items.retain(keep);
        self.settle();
    }
}

impl<T> Extend<T> for Heap<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        for item in items {
            self.push(item);
        }
    }
}

impl<T> IntoIterator for Heap<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}
