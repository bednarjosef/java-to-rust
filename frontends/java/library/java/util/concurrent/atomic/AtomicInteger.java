package library.java.util.concurrent.atomic;

import java.util.function.IntBinaryOperator;
import java.util.function.IntUnaryOperator;

/** A number that several objects share and change. */
public class AtomicInteger {
    private int value;

    public AtomicInteger() {
    }

    public AtomicInteger(int value) {
        this.value = value;
    }

    public int get() {
        return value;
    }

    public void set(int to) {
        value = to;
    }

    public void lazySet(int to) {
        value = to;
    }

    public int getAndSet(int to) {
        int before = value;
        value = to;
        return before;
    }

    public boolean compareAndSet(int expected, int to) {
        if (value != expected) {
            return false;
        }
        value = to;
        return true;
    }

    public int getAndIncrement() {
        return value++;
    }

    public int getAndDecrement() {
        return value--;
    }

    public int getAndAdd(int n) {
        int before = value;
        value += n;
        return before;
    }

    public int incrementAndGet() {
        return ++value;
    }

    public int decrementAndGet() {
        return --value;
    }

    public int addAndGet(int n) {
        value += n;
        return value;
    }

    public int getAndUpdate(IntUnaryOperator change) {
        int before = value;
        value = change.applyAsInt(before);
        return before;
    }

    public int updateAndGet(IntUnaryOperator change) {
        value = change.applyAsInt(value);
        return value;
    }

    public int getAndAccumulate(int n, IntBinaryOperator join) {
        int before = value;
        value = join.applyAsInt(before, n);
        return before;
    }

    public int accumulateAndGet(int n, IntBinaryOperator join) {
        value = join.applyAsInt(value, n);
        return value;
    }

    public int intValue() {
        return value;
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
