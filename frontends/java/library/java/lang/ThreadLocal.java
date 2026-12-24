package library.java.lang;

import java.util.function.Supplier;

/** A variable of the one thread that there is. */
public class ThreadLocal<T> {
    private T value;
    private boolean set;

    public ThreadLocal() {
    }

    public static <S> ThreadLocal<S> withInitial(Supplier<? extends S> first) {
        return new ThreadLocal<S>() {
            @Override
            protected S initialValue() {
                return first.get();
            }
        };
    }

    protected T initialValue() {
        return null;
    }

    public T get() {
        if (!set) {
            set(initialValue());
        }
        return value;
    }

    public void set(T to) {
        value = to;
        set = true;
    }

    public void remove() {
        value = null;
        set = false;
    }
}
