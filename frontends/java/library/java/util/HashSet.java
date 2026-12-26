package library.java.util;

import java.util.Collection;
import java.util.Iterator;
import java.util.function.Predicate;

/** The superclass of a program's own hash sets. Being abstract, it stands only for a superclass. */
public abstract class HashSet<E> extends AbstractSet<E> implements Cloneable {
    private java.util.HashSet<E> entries = new java.util.HashSet<>();

    public HashSet() {}

    public HashSet(int capacity) {}

    public HashSet(int capacity, float load) {}

    public HashSet(Collection<? extends E> others) {
        addAll(others);
    }

    @Override
    @SuppressWarnings("unchecked")
    public Object clone() {
        try {
            HashSet<E> copy = (HashSet<E>) super.clone();
            copy.entries = new java.util.HashSet<>(entries);
            return copy;
        } catch (CloneNotSupportedException e) {
            throw new InternalError(e);
        }
    }

    @Override
    public Iterator<E> iterator() {
        return entries.iterator();
    }

    @Override
    public int size() {
        return entries.size();
    }

    @Override
    public boolean isEmpty() {
        return entries.isEmpty();
    }

    @Override
    public boolean contains(Object o) {
        return entries.contains(o);
    }

    @Override
    public boolean add(E e) {
        return entries.add(e);
    }

    @Override
    public boolean remove(Object o) {
        return entries.remove(o);
    }

    @Override
    public boolean removeIf(Predicate<? super E> test) {
        return entries.removeIf(test);
    }

    @Override
    public void clear() {
        entries.clear();
    }
}
