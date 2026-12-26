package library.java.util;

import java.util.ArrayList;
import java.util.Iterator;
import java.util.Set;

/** A set where the program also has things of its own that it goes over. */
public final class SetElements<T> implements Iterable<T> {
    private final Set<T> items;

    private SetElements(Set<T> items) {
        this.items = items;
    }

    public static <T> Iterable<T> of(Set<T> items) {
        return items == null ? null : new SetElements<>(items);
    }

    @Override
    public Iterator<T> iterator() {
        return new ListWalk<>(new ArrayList<>(items));
    }
}
