package library.java.util.concurrent.atomic;

import java.util.function.LongBinaryOperator;
import java.util.function.LongUnaryOperator;

/** A number that several objects share and change. */
public class AtomicLong {
    private long value;

    public AtomicLong() {
    }

    public AtomicLong(long value) {
        this.value = value;
    }

    public long get() {
        return value;
    }

    public void set(long to) {
        value = to;
    }

    public void lazySet(long to) {
        value = to;
    }

    public long getAndSet(long to) {
        long before = value;
        value = to;
        return before;
    }

    public boolean compareAndSet(long expected, long to) {
        if (value != expected) {
            return false;
        }
        value = to;
        return true;
    }

    public long getAndIncrement() {
        return value++;
    }

    public long getAndDecrement() {
        return value--;
    }

    public long getAndAdd(long n) {
        long before = value;
        value += n;
        return before;
    }

    public long incrementAndGet() {
        return ++value;
    }

    public long decrementAndGet() {
        return --value;
    }

    public long addAndGet(long n) {
        value += n;
        return value;
    }

    public long getAndUpdate(LongUnaryOperator change) {
        long before = value;
        value = change.applyAsLong(before);
        return before;
    }

    public long updateAndGet(LongUnaryOperator change) {
        value = change.applyAsLong(value);
        return value;
    }

    public long getAndAccumulate(long n, LongBinaryOperator join) {
        long before = value;
        value = join.applyAsLong(before, n);
        return before;
    }

    public long accumulateAndGet(long n, LongBinaryOperator join) {
        value = join.applyAsLong(value, n);
        return value;
    }

    public int intValue() {
        return (int) value;
    }

    public long longValue() {
        return value;
    }

    public double doubleValue() {
        return value;
    }

    @Override
    public String toString() {
        return String.valueOf(value);
    }
}
