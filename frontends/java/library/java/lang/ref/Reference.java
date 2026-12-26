package library.java.lang.ref;

/** What refers to an object that may go, and here does not. */
public class Reference<T> {
    private T to;

    Reference(T to) {
        this.to = to;
    }

    public T get() {
        return to;
    }

    public void clear() {
        to = null;
    }
}
