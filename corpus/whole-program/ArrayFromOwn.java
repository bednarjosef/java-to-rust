import java.util.*;
import java.util.function.*;

/** A list of the program's own, linked, that arrays are made of in each way there is. */
public class ArrayFromOwn {
    static class Chain<A> extends AbstractCollection<A> implements List<A> {
        final A head;
        final Chain<A> tail;
        Chain(A head, Chain<A> tail) { this.head = head; this.tail = tail; }

        @SafeVarargs
        static <A> Chain<A> of(A... all) {
            Chain<A> out = new Chain<>(null, null);
            for (int i = all.length - 1; i >= 0; i--) out = new Chain<>(all[i], out);
            return out;
        }

        <Z> Chain<Z> map(Function<A, Z> f) {
            if (tail == null) return new Chain<>(null, null);
            return new Chain<>(f.apply(head), tail.map(f));
        }

        @Override public int size() {
            int n = 0;
            for (Chain<A> at = this; at.tail != null; at = at.tail) n++;
            return n;
        }

        @SuppressWarnings("unchecked")
        @Override public <T> T[] toArray(T[] vec) {
            int i = 0;
            Object[] dest = vec;
            Chain<A> l = this;
            while (l.tail != null && i < vec.length) { dest[i] = l.head; l = l.tail; i++; }
            if (l.tail == null) { if (i < vec.length) vec[i] = null; return vec; }
            vec = (T[]) java.lang.reflect.Array.newInstance(vec.getClass().getComponentType(), size());
            return toArray(vec);
        }

        @Override public Object[] toArray() { return toArray(new Object[size()]); }

        @Override public Iterator<A> iterator() {
            return new Iterator<A>() {
                Chain<A> at = Chain.this;
                public boolean hasNext() { return at.tail != null; }
                public A next() { A a = at.head; at = at.tail; return a; }
            };
        }

        @Override public A get(int i) { Chain<A> l = this; while (i-- > 0) l = l.tail; return l.head; }
        @Override public A set(int i, A a) { throw new UnsupportedOperationException(); }
        @Override public void add(int i, A a) { throw new UnsupportedOperationException(); }
        @Override public A remove(int i) { throw new UnsupportedOperationException(); }
        @Override public int indexOf(Object o) { return 0; }
        @Override public int lastIndexOf(Object o) { return 0; }
        @Override public ListIterator<A> listIterator() { throw new UnsupportedOperationException(); }
        @Override public ListIterator<A> listIterator(int i) { throw new UnsupportedOperationException(); }
        @Override public List<A> subList(int a, int b) { throw new UnsupportedOperationException(); }
        @Override public boolean addAll(int i, Collection<? extends A> c) { throw new UnsupportedOperationException(); }
    }

    static String joined(String[] all) { return String.join("+", all); }

    public static void main(String[] args) {
        Chain<Integer> numbers = Chain.of(3, 1, 2);
        System.out.println(joined(numbers.map(n -> "n" + n).toArray(String[]::new)));
        Integer[] plain = numbers.toArray(s -> new Integer[s]);
        System.out.println(plain.length + " " + plain[0]);
        String[] into = numbers.map(n -> "x" + n).toArray(new String[numbers.size()]);
        System.out.println(joined(into));
    }
}
