package library.java.util.concurrent.atomic;

/** A truth value that several objects share and change. */
public class AtomicBoolean {
    private boolean value;

    public AtomicBoolean() {
    }

    public AtomicBoolean(boolean value) {
        this.value = value;
    }

    public boolean get() {
        return value;
    }

    public void set(boolean to) {
        value = to;
    }

    public boolean getAndSet(boolean to) {
        boolean before = value;
        value = to;
        return before;
    }

    public boolean compareAndSet(boolean expected, boolean to) {
        if (value != expected) {
            return false;
        }
        value = to;
        return true;
    }

    @Override
    public String toString() {
        return String.valueOf(value);
    }
}
