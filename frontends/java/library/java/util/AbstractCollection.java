package library.java.util;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Iterator;
import java.util.List;
import java.util.function.Consumer;
import java.util.function.IntFunction;
import java.util.function.Predicate;
import java.util.stream.Stream;

/**
 * The superclass of a program's own collections. Being abstract, it stands only for a superclass.
 * Where the library wants a collection, it gets {@code all()}.
 */
public abstract class AbstractCollection<E> implements Collection<E>, Iterable<E> {
    protected AbstractCollection() {}

    @Override
    public abstract Iterator<E> iterator();

    @Override
    public abstract int size();

    /** What is in it now, in the library's own list. */
    public final List<E> all() {
        List<E> all = new ArrayList<>();
        for (E e : this) {
            all.add(e);
        }
        return all;
    }

    /** What is in it, if there is one. */
    public static <E> List<E> allIn(AbstractCollection<E> of) {
        return of == null ? null : of.all();
    }

    /** What is in each of them. */
    public static <E> List<List<E>> allOf(List<? extends AbstractCollection<E>> rows) {
        List<List<E>> all = new ArrayList<>();
        for (AbstractCollection<E> row : rows) {
            all.add(row == null ? null : row.all());
        }
        return all;
    }

    @Override
    public boolean isEmpty() {
        return size() == 0;
    }

    @Override
    public boolean contains(Object o) {
        for (E e : this) {
            if (o == null ? e == null : o.equals(e)) {
                return true;
            }
        }
        return false;
    }

    @Override
    public boolean containsAll(Collection<?> others) {
        for (Object o : others) {
            if (!contains(o)) {
                return false;
            }
        }
        return true;
    }

    @Override
    public boolean add(E e) {
        throw new UnsupportedOperationException();
    }

    @Override
    public boolean addAll(Collection<? extends E> others) {
        boolean changed = false;
        for (E e : others) {
            changed |= add(e);
        }
        return changed;
    }

    @Override
    public boolean remove(Object o) {
        Iterator<E> at = iterator();
        while (at.hasNext()) {
            E e = at.next();
            if (o == null ? e == null : o.equals(e)) {
                at.remove();
                return true;
            }
        }
        return false;
    }

    @Override
    public boolean removeAll(Collection<?> others) {
        return removeIf(others::contains);
    }

    @Override
    public boolean retainAll(Collection<?> others) {
        return removeIf(e -> !others.contains(e));
    }

    @Override
    public boolean removeIf(Predicate<? super E> test) {
        boolean changed = false;
        Iterator<E> at = iterator();
        while (at.hasNext()) {
            if (test.test(at.next())) {
                at.remove();
                changed = true;
            }
        }
        return changed;
    }

    @Override
    public void clear() {
        Iterator<E> at = iterator();
        while (at.hasNext()) {
            at.next();
            at.remove();
        }
    }

    @Override
    public void forEach(Consumer<? super E> use) {
        for (E e : this) {
            use.accept(e);
        }
    }

    @Override
    public Stream<E> stream() {
        return all().stream();
    }

    @Override
    public Object[] toArray() {
        return all().toArray();
    }

    @Override
    public <T> T[] toArray(T[] into) {
        return all().toArray(into);
    }

    @Override
    public <T> T[] toArray(IntFunction<T[]> make) {
        return all().toArray(make);
    }

    @Override
    public String toString() {
        return all().toString();
    }
}
