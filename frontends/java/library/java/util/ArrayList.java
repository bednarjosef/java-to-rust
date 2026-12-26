package library.java.util;

import java.util.Collection;
import java.util.Comparator;
import java.util.Iterator;
import java.util.List;
import java.util.ListIterator;
import java.util.function.Consumer;
import java.util.function.IntFunction;
import java.util.function.Predicate;
import java.util.function.UnaryOperator;
import java.util.stream.Stream;

/**
 * The superclass of a program's own lists. Being abstract, it stands only for a superclass. Where the
 * library wants a list, it gets {@code items}.
 */
public abstract class ArrayList<E> implements List<E>, Cloneable {
    private java.util.ArrayList<E> items;
    protected int modCount;

    public ArrayList() {
        this.items = new java.util.ArrayList<>();
    }

    public ArrayList(int capacity) {
        this.items = new java.util.ArrayList<>(capacity);
    }

    public ArrayList(Collection<? extends E> others) {
        this.items = new java.util.ArrayList<>(others);
    }

    @Override
    @SuppressWarnings("unchecked")
    public Object clone() {
        try {
            ArrayList<E> copy = (ArrayList<E>) super.clone();
            copy.items = new java.util.ArrayList<>(items);
            return copy;
        } catch (CloneNotSupportedException e) {
            throw new InternalError(e);
        }
    }

    @Override
    public int size() {
        return items.size();
    }

    @Override
    public boolean isEmpty() {
        return items.isEmpty();
    }

    @Override
    public boolean contains(Object o) {
        return items.contains(o);
    }

    @Override
    public boolean containsAll(Collection<?> others) {
        return items.containsAll(others);
    }

    @Override
    public int indexOf(Object o) {
        return items.indexOf(o);
    }

    @Override
    public int lastIndexOf(Object o) {
        return items.lastIndexOf(o);
    }

    @Override
    public E get(int index) {
        return items.get(index);
    }

    @Override
    public E getFirst() {
        return items.getFirst();
    }

    @Override
    public E getLast() {
        return items.getLast();
    }

    @Override
    public E set(int index, E e) {
        return items.set(index, e);
    }

    @Override
    public boolean add(E e) {
        modCount++;
        items.add(e);
        return true;
    }

    @Override
    public void add(int index, E e) {
        modCount++;
        items.add(index, e);
    }

    @Override
    public void addFirst(E e) {
        modCount++;
        items.add(0, e);
    }

    @Override
    public void addLast(E e) {
        modCount++;
        items.add(e);
    }

    @Override
    public boolean addAll(Collection<? extends E> others) {
        modCount++;
        return items.addAll(others);
    }

    @Override
    public boolean addAll(int index, Collection<? extends E> others) {
        modCount++;
        return items.addAll(index, others);
    }

    @Override
    public E remove(int index) {
        modCount++;
        return items.remove(index);
    }

    @Override
    public boolean remove(Object o) {
        modCount++;
        return items.remove(o);
    }

    @Override
    public E removeFirst() {
        modCount++;
        return items.removeFirst();
    }

    @Override
    public E removeLast() {
        modCount++;
        return items.removeLast();
    }

    protected void removeRange(int from, int to) {
        modCount++;
        items.subList(from, to).clear();
    }

    @Override
    public boolean removeAll(Collection<?> others) {
        modCount++;
        return items.removeAll(others);
    }

    @Override
    public boolean retainAll(Collection<?> others) {
        modCount++;
        return items.retainAll(others);
    }

    @Override
    public boolean removeIf(Predicate<? super E> test) {
        modCount++;
        return items.removeIf(test);
    }

    @Override
    public void clear() {
        modCount++;
        items.clear();
    }

    @Override
    public void replaceAll(UnaryOperator<E> change) {
        items.replaceAll(change);
    }

    @Override
    public void sort(Comparator<? super E> order) {
        modCount++;
        items.sort(order);
    }

    public void ensureCapacity(int capacity) {
        items.ensureCapacity(capacity);
    }

    public void trimToSize() {
        items.trimToSize();
    }

    @Override
    public void forEach(Consumer<? super E> use) {
        items.forEach(use);
    }

    @Override
    public Iterator<E> iterator() {
        return items.iterator();
    }

    @Override
    public ListIterator<E> listIterator() {
        return items.listIterator();
    }

    @Override
    public ListIterator<E> listIterator(int index) {
        return items.listIterator(index);
    }

    @Override
    public Stream<E> stream() {
        return items.stream();
    }

    @Override
    public List<E> subList(int from, int to) {
        return items.subList(from, to);
    }

    @Override
    public Object[] toArray() {
        return items.toArray();
    }

    @Override
    public <T> T[] toArray(T[] into) {
        return items.toArray(into);
    }

    @Override
    public <T> T[] toArray(IntFunction<T[]> make) {
        return items.toArray(make);
    }

    @Override
    public boolean equals(Object other) {
        return other instanceof ArrayList<?> list && items.equals(list.items);
    }

    @Override
    public int hashCode() {
        return items.hashCode();
    }

    @Override
    public String toString() {
        return items.toString();
    }
}
