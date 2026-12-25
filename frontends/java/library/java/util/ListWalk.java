package library.java.util;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Iterator;
import java.util.List;
import java.util.ListIterator;
import java.util.NoSuchElementException;

/** Goes through a list, for programs that have iterators of their own beside it. */
public final class ListWalk<T> implements Iterator<T> {
    private final List<T> items;
    private int at;

    private ListWalk(List<T> items) {
        this.items = items;
    }

    /** The iterator of a collection, to be kept or handed on as one of the program's. */
    public static <T> Iterator<T> of(Collection<T> items) {
        return new ListWalk<>(new ArrayList<>(items));
    }

    public static <T> Iterator<T> of(Iterable<T> items) {
        return items.iterator();
    }

    /** The iterator of a collection that only the variable which gets it asks: the front end's own. */
    public static <T> ListIterator<T> walk(Collection<T> items) {
        return new ArrayList<>(items).listIterator();
    }

    public static <T> Iterator<T> walk(Iterable<T> items) {
        return items.iterator();
    }

    @Override
    public boolean hasNext() {
        return at < items.size();
    }

    @Override
    public T next() {
        if (at >= items.size()) {
            throw new NoSuchElementException();
        }
        return items.get(at++);
    }
}
