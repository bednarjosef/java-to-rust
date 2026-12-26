package library.java.util;

import java.util.Iterator;
import java.util.List;

/** A list where the program also has things of its own that it goes over. */
public final class ListElements<T> implements Iterable<T> {
    private final List<T> items;

    private ListElements(List<T> items) {
        this.items = items;
    }

    public static <T> Iterable<T> of(List<T> items) {
        return items == null ? null : new ListElements<>(items);
    }

    @Override
    public Iterator<T> iterator() {
        return new ListWalk<>(items);
    }
}
