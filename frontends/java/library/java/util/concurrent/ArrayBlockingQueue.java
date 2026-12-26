package library.java.util.concurrent;

import java.util.ArrayDeque;
import java.util.Collection;
import java.util.Deque;

/** One with room for so many: who puts more into it waits until there is room. */
public class ArrayBlockingQueue<T> implements BlockingQueue<T> {
    private final Deque<T> items = new ArrayDeque<>();
    private final int room;

    public ArrayBlockingQueue(int room) {
        this.room = room;
    }

    public ArrayBlockingQueue(int room, boolean fair) {
        this.room = room;
    }

    @Override
    public synchronized void put(T item) throws InterruptedException {
        while (items.size() >= room) {
            wait();
        }
        items.addLast(item);
        notifyAll();
    }

    @Override
    public synchronized T take() throws InterruptedException {
        while (items.isEmpty()) {
            wait();
        }
        T item = items.removeFirst();
        notifyAll();
        return item;
    }

    @Override
    public synchronized boolean offer(T item) {
        if (items.size() >= room) {
            return false;
        }
        items.addLast(item);
        notifyAll();
        return true;
    }

    @Override
    public synchronized boolean add(T item) {
        if (items.size() >= room) {
            throw new IllegalStateException("Queue full");
        }
        items.addLast(item);
        notifyAll();
        return true;
    }

    @Override
    public synchronized T poll() {
        T item = items.pollFirst();
        notifyAll();
        return item;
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
        return room - items.size();
    }

    @Override
    public synchronized void clear() {
        items.clear();
        notifyAll();
    }

    @Override
    public synchronized int drainTo(Collection<? super T> to) {
        int size = items.size();
        for (T item : items) {
            to.add(item);
        }
        items.clear();
        notifyAll();
        return size;
    }
}
