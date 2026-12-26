package library.java.lang.ref;

/** What refers to an object that may go, and here does not. */
public class SoftReference<T> extends Reference<T> {
    public SoftReference(T to) {
        super(to);
    }
}
