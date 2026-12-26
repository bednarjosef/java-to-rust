package library.java.util.concurrent;

import java.util.Collection;

/** A queue between threads: who takes from it waits until there is something. */
public interface BlockingQueue<T> {
    void put(T item) throws InterruptedException;

    T take() throws InterruptedException;

    boolean offer(T item);

    boolean add(T item);

    T poll();

    T peek();

    int size();

    boolean isEmpty();

    boolean contains(T item);

    int remainingCapacity();

    void clear();

    int drainTo(Collection<? super T> to);
}
