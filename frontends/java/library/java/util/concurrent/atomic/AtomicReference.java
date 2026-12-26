package library.java.util.concurrent.atomic;

import java.util.function.BinaryOperator;
import java.util.function.UnaryOperator;

/** A variable that several objects share and change. */
public class AtomicReference<V> {
    private V value;

    public AtomicReference() {
    }

    public AtomicReference(V value) {
        this.value = value;
    }

    public V get() {
        return value;
    }

    public void set(V to) {
        value = to;
    }

    public V getAndSet(V to) {
        V before = value;
        value = to;
        return before;
    }

    public boolean compareAndSet(V expected, V to) {
        boolean same = value == expected;
        if (same) {
            value = to;
        }
        return same;
    }

    public V getAndUpdate(UnaryOperator<V> change) {
        V before = value;
        value = change.apply(before);
        return before;
    }

    public V updateAndGet(UnaryOperator<V> change) {
        value = change.apply(value);
        return value;
    }

    public V getAndAccumulate(V other, BinaryOperator<V> join) {
        V before = value;
        value = join.apply(before, other);
        return before;
    }

    public V accumulateAndGet(V other, BinaryOperator<V> join) {
        value = join.apply(value, other);
        return value;
    }

    @Override
    public String toString() {
        return String.valueOf(value);
    }
}
