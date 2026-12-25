/// Puts `item` into a list whose first item is its least, as `heap_pop` keeps it.
pub fn heap_push<T: PartialOrd>(heap: &mut Vec<T>, item: T) {
    let end = heap.len();
    heap.push(item);
    rise(heap, 0, end);
}

/// Takes the least item out.
pub fn heap_pop<T: PartialOrd>(heap: &mut Vec<T>) -> Option<T> {
    if heap.is_empty() {
        return None;
    }
    let least = heap.swap_remove(0);
    if !heap.is_empty() {
        sink(heap, 0);
    }
    Some(least)
}

/// Orders the items so that each is no greater than the two below it.
pub fn heap_make<T: PartialOrd>(heap: &mut [T]) {
    for i in (0..heap.len() / 2).rev() {
        sink(heap, i);
    }
}

fn rise<T: PartialOrd>(heap: &mut [T], top: usize, mut i: usize) {
    while i > top && heap[i] < heap[(i - 1) / 2] {
        heap.swap(i, (i - 1) / 2);
        i = (i - 1) / 2;
    }
}

fn sink<T: PartialOrd>(heap: &mut [T], top: usize) {
    let mut i = top;
    while 2 * i + 1 < heap.len() {
        let left = 2 * i + 1;
        let least = if left + 1 < heap.len() && heap[left] >= heap[left + 1] { left + 1 } else { left };
        heap.swap(i, least);
        i = least;
    }
    rise(heap, top, i);
}
