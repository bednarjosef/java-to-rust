package library.java.util;

import java.util.Objects;
import java.util.Set;

/** The superclass of a program's own sets. */
public abstract class AbstractSet<E> extends AbstractCollection<E> implements Set<E> {
    protected AbstractSet() {}

    @Override
    @SuppressWarnings("unchecked")
    public boolean equals(Object other) {
        return other instanceof AbstractSet && size() == ((AbstractSet<E>) other).size() && containsAll(((AbstractSet<E>) other).all());
    }

    @Override
    public int hashCode() {
        int sum = 0;
        for (E e : this) {
            sum += Objects.hashCode(e);
        }
        return sum;
    }
}
