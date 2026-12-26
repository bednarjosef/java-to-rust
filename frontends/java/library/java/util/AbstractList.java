package library.java.util;

import java.util.Collection;
import java.util.Iterator;
import java.util.List;
import java.util.ListIterator;
import java.util.NoSuchElementException;

/** The superclass of a program's own lists, which say what is at each place. */
public abstract class AbstractList<E> extends AbstractCollection<E> implements List<E> {
    protected AbstractList() {}

    @Override
    public abstract E get(int index);

    @Override
    public boolean add(E e) {
        add(size(), e);
        return true;
    }

    @Override
    public E set(int index, E e) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void add(int index, E e) {
        throw new UnsupportedOperationException();
    }

    @Override
    public E remove(int index) {
        throw new UnsupportedOperationException();
    }

    @Override
    public boolean addAll(int index, Collection<? extends E> others) {
        for (E e : others) {
            add(index++, e);
        }
        return !others.isEmpty();
    }

    @Override
    public int indexOf(Object o) {
        for (int i = 0; i < size(); i++) {
            E e = get(i);
            if (o == null ? e == null : o.equals(e)) {
                return i;
            }
        }
        return -1;
    }

    @Override
    public int lastIndexOf(Object o) {
        for (int i = size() - 1; i >= 0; i--) {
            E e = get(i);
            if (o == null ? e == null : o.equals(e)) {
                return i;
            }
        }
        return -1;
    }

    @Override
    public void clear() {
        for (int i = size() - 1; i >= 0; i--) {
            remove(i);
        }
    }

    @Override
    public Iterator<E> iterator() {
        return new Places();
    }

    @Override
    public ListIterator<E> listIterator() {
        return all().listIterator();
    }

    @Override
    public ListIterator<E> listIterator(int index) {
        return all().listIterator(index);
    }

    @Override
    public List<E> subList(int from, int to) {
        // Only a list that cannot be changed is asked for it.
        return all().subList(from, to);
    }

    @Override
    @SuppressWarnings("unchecked")
    public boolean equals(Object other) {
        return other instanceof AbstractList && all().equals(((AbstractList<E>) other).all());
    }

    @Override
    public int hashCode() {
        return all().hashCode();
    }

    private class Places implements Iterator<E> {
        private int at;
        private int last = -1;

        @Override
        public boolean hasNext() {
            return at < size();
        }

        @Override
        public E next() {
            if (at >= size()) {
                throw new NoSuchElementException();
            }
            last = at;
            return get(at++);
        }

        @Override
        public void remove() {
            if (last < 0) {
                throw new IllegalStateException();
            }
            AbstractList.this.remove(last);
            at = last;
            last = -1;
        }
    }
}
