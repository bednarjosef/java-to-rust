package java.util;

import java.util.function.Consumer;
import java.util.function.Predicate;

/**
 * A priority queue that gives elements that compare as equal in the order of Rust's `BinaryHeap`.
 * Java leaves that order open. scripts/central-check.py runs a program with this class to tell
 * whether that order is all that its translation does another way.
 */
public class PriorityQueue<E> extends AbstractQueue<E> implements java.io.Serializable {
    private final transient ArrayList<E> items = new ArrayList<>();
    private final Comparator<? super E> order;

    public PriorityQueue() {
        this((Comparator<? super E>) null);
    }

    public PriorityQueue(int size) {
        this((Comparator<? super E>) null);
    }

    public PriorityQueue(Comparator<? super E> order) {
        this.order = order;
    }

    public PriorityQueue(int size, Comparator<? super E> order) {
        this.order = order;
    }

    @SuppressWarnings("unchecked")
    public PriorityQueue(Collection<? extends E> from) {
        order = from instanceof PriorityQueue<?> q ? (Comparator<? super E>) q.order
            : from instanceof SortedSet<?> s ? (Comparator<? super E>) s.comparator() : null;
        items.addAll(from);
        rebuild();
    }

    /** Whether `a` comes out after `b`, or neither before the other. */
    @SuppressWarnings("unchecked")
    private boolean notBefore(E a, E b) {
        return (order == null ? ((Comparable<? super E>) a).compareTo(b) : order.compare(a, b)) >= 0;
    }

    private void up(int start, int at) {
        E item = items.get(at);
        while (at > start) {
            int above = (at - 1) / 2;
            if (notBefore(item, items.get(above))) {
                break;
            }
            items.set(at, items.get(above));
            at = above;
        }
        items.set(at, item);
    }

    /** The one of the two below `at` that comes out first, the right one of equals. */
    private int below(int at) {
        int left = 2 * at + 1;
        return left + 1 < items.size() && notBefore(items.get(left), items.get(left + 1)) ? left + 1 : left;
    }

    private void down(int at) {
        E item = items.get(at);
        for (int next = below(at); next < items.size(); next = below(at)) {
            if (notBefore(items.get(next), item)) {
                break;
            }
            items.set(at, items.get(next));
            at = next;
        }
        items.set(at, item);
    }

    private void rebuild() {
        for (int i = items.size() / 2 - 1; i >= 0; i--) {
            down(i);
        }
    }

    @Override
    public boolean offer(E item) {
        items.add(Objects.requireNonNull(item));
        up(0, items.size() - 1);
        return true;
    }

    @Override
    public boolean addAll(Collection<? extends E> more) {
        int start = items.size();
        items.addAll(more);
        int added = items.size() - start;
        int log = 31 - Integer.numberOfLeadingZeros(Math.max(start, 1));
        long all = 2L * items.size();
        if (start < added || all < (long) added * (items.size() <= 2048 ? log : 11)) {
            rebuild();
        } else {
            for (int i = start; i < items.size(); i++) {
                up(0, i);
            }
        }
        return added > 0;
    }

    @Override
    public E peek() {
        return items.isEmpty() ? null : items.get(0);
    }

    @Override
    public E poll() {
        if (items.isEmpty()) {
            return null;
        }
        E last = items.remove(items.size() - 1);
        if (items.isEmpty()) {
            return last;
        }
        E first = items.set(0, last);
        // The last one goes all the way down, and up again as far as it has to.
        int at = 0;
        for (int next = below(at); next < items.size(); next = below(at)) {
            items.set(at, items.get(next));
            at = next;
        }
        items.set(at, last);
        up(0, at);
        return first;
    }

    @Override
    public boolean remove(Object item) {
        int at = items.indexOf(item);
        if (at < 0) {
            return false;
        }
        E last = items.remove(items.size() - 1);
        if (at < items.size()) {
            items.set(at, last);
        }
        rebuild();
        return true;
    }

    @Override
    public boolean removeIf(Predicate<? super E> test) {
        boolean some = items.removeIf(test);
        rebuild();
        return some;
    }

    @Override
    public void forEach(Consumer<? super E> what) {
        items.forEach(what);
    }

    @Override
    public Iterator<E> iterator() {
        return items.iterator();
    }

    @Override
    public int size() {
        return items.size();
    }

    @Override
    public void clear() {
        items.clear();
    }

    public Comparator<? super E> comparator() {
        return order;
    }
}
