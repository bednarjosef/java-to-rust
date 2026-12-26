package library.java.lang.ref;

/** What refers to an object that may go, and here does not. */
public class WeakReference<T> extends Reference<T> {
    public WeakReference(T to) {
        super(to);
    }
}
