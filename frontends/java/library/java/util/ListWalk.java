package library.java.util;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Iterator;
import java.util.List;
import java.util.ListIterator;
import java.util.NoSuchElementException;
import java.util.function.Consumer;
import java.util.stream.IntStream;
import java.util.stream.Stream;

/** Goes through a list, for programs that have iterators of their own beside it. */
public final class ListWalk<T> implements Iterator<T> {
    private final List<T> items;
    private int at;

    ListWalk(List<T> items) {
        this.items = items;
    }

    /** The iterator of a collection, to be kept or handed on as one of the program's. */
    public static <T> Iterator<T> of(Collection<T> items) {
        return new ListWalk<>(new ArrayList<>(items));
    }

    public static <T> Iterator<T> of(Iterable<T> items) {
        return items.iterator();
    }

    /** The iterator of a stream that ends. */
    public static <T> Iterator<T> of(Stream<T> items) {
        return new ListWalk<>(items.toList());
    }

    public static Iterator<Integer> of(IntStream items) {
        return new ListWalk<>(items.boxed().toList());
    }

    /** The iterator of a collection that only the variable which gets it asks: the front end's own. */
    public static <T> ListIterator<T> walk(Collection<T> items) {
        return new ArrayList<>(items).listIterator();
    }

    public static <T> Iterator<T> walk(Iterable<T> items) {
        return items.iterator();
    }

    /** What {@code items.forEachRemaining(use)} does. */
    public static <T> void rest(Iterator<T> items, Consumer<? super T> use) {
        while (items.hasNext()) {
            use.accept(items.next());
        }
    }

    /** The same with an iterator from {@code walk}: the front end's own. */
    public static native <T> void rest(ListIterator<T> items, Consumer<? super T> use);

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

    /** It goes through a copy, and does not know what of. */
    @Override
    public void remove() {
        removed();
    }

    /** Nothing the front end has anything for. */
    private static native void removed();
}
