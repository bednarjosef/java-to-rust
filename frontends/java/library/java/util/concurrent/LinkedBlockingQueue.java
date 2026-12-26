package library.java.util.concurrent;

import java.util.ArrayDeque;
import java.util.Collection;
import java.util.Deque;

/** One with room for as many as there are. */
public class LinkedBlockingQueue<T> implements BlockingQueue<T> {
    private final Deque<T> items = new ArrayDeque<>();

    public LinkedBlockingQueue() {
    }

    @Override
    public synchronized void put(T item) {
        items.addLast(item);
        notifyAll();
    }

    @Override
    public synchronized T take() throws InterruptedException {
        while (items.isEmpty()) {
            wait();
        }
        return items.removeFirst();
    }

    @Override
    public synchronized boolean offer(T item) {
        items.addLast(item);
        notifyAll();
        return true;
    }

    @Override
    public synchronized boolean add(T item) {
        items.addLast(item);
        notifyAll();
        return true;
    }

    @Override
    public synchronized T poll() {
        return items.pollFirst();
    }

    @Override
    public synchronized T peek() {
        return items.peekFirst();
    }

    @Override
    public synchronized int size() {
        return items.size();
    }

    @Override
    public synchronized boolean isEmpty() {
        return items.isEmpty();
    }

    @Override
    public synchronized boolean contains(T item) {
        return items.contains(item);
    }

    @Override
    public synchronized int remainingCapacity() {
        return Integer.MAX_VALUE;
    }

    @Override
    public synchronized void clear() {
        items.clear();
    }

    @Override
    public synchronized int drainTo(Collection<? super T> to) {
        int size = items.size();
        for (T item : items) {
            to.add(item);
        }
        items.clear();
        return size;
    }
}
