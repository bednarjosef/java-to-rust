import java.util.AbstractCollection;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Iterator;
import java.util.List;
import java.util.NoSuchElementException;

/** Lists of the program's own among those of the library. */
public class OwnChains {
    /** A chain that never changes. */
    static class Chain<T> extends AbstractCollection<T> implements List<T> {
        T head;
        Chain<T> rest;

        Chain(T head, Chain<T> rest) {
            this.head = head;
            this.rest = rest;
        }

        static <T> Chain<T> nil() {
            return new Chain<>(null, null);
        }

        @SafeVarargs
        static <T> Chain<T> of(T... all) {
            Chain<T> out = nil();
            for (int i = all.length - 1; i >= 0; i--) {
                out = new Chain<>(all[i], out);
            }
            return out;
        }

        static <T> Chain<T> from(Iterable<? extends T> all) {
            List<T> turned = new ArrayList<>();
            for (T t : all) {
                turned.add(0, t);
            }
            Chain<T> out = nil();
            for (T t : turned) {
                out = new Chain<>(t, out);
            }
            return out;
        }

        @Override
        public boolean isEmpty() {
            return rest == null;
        }

        @Override
        public int size() {
            int n = 0;
            for (Chain<T> at = this; at.rest != null; at = at.rest) {
                n++;
            }
            return n;
        }

        @Override
        public T get(int i) {
            Chain<T> at = this;
            while (i-- > 0) {
                at = at.rest;
            }
            return at.head;
        }

        @Override
        public Iterator<T> iterator() {
            return new Iterator<>() {
                Chain<T> at = Chain.this;

                public boolean hasNext() {
                    return at.rest != null;
                }

                public T next() {
                    if (at.rest == null) {
                        throw new NoSuchElementException();
                    }
                    T head = at.head;
                    at = at.rest;
                    return head;
                }
            };
        }

        @Override
        public boolean addAll(int i, Collection<? extends T> c) {
            if (c.isEmpty()) {
                return false;
            }
            throw new UnsupportedOperationException();
        }

        @Override
        public T set(int i, T t) { throw new UnsupportedOperationException(); }
        @Override
        public void add(int i, T t) { throw new UnsupportedOperationException(); }
        @Override
        public T remove(int i) { throw new UnsupportedOperationException(); }
        @Override
        public int indexOf(Object o) { throw new UnsupportedOperationException(); }
        @Override
        public int lastIndexOf(Object o) { throw new UnsupportedOperationException(); }
        @Override
        public java.util.ListIterator<T> listIterator() { throw new UnsupportedOperationException(); }
        @Override
        public java.util.ListIterator<T> listIterator(int i) { throw new UnsupportedOperationException(); }
        @Override
        public List<T> subList(int from, int to) { throw new UnsupportedOperationException(); }
    }

    record Shop(String name, List<String> wares) {
        int longest() {
            int most = 0;
            for (String w : wares) {
                most = Math.max(most, w.length());
            }
            return most;
        }
    }

    static int total(List<Integer> all) {
        int sum = 0;
        for (int i = 0; i < all.size(); i++) {
            sum += all.get(i);
        }
        return sum;
    }

    static String joined(Collection<? extends Object> all) {
        StringBuilder out = new StringBuilder();
        for (Object o : all) {
            out.append(o).append('.');
        }
        return out.toString();
    }

    public static void main(String[] args) {
        Chain<Integer> numbers = Chain.of(3, 1, 4, 1, 5);
        System.out.println(numbers.size() + " " + total(numbers) + " " + total(List.of(1, 2)) + " " + joined(numbers));
        Chain<String> words = Chain.from(List.of("pen", "paper"));
        System.out.println(words + " " + new Shop("one", words).longest() + " " + new Shop("two", List.of("a", "bc")).longest());
        List<String> all = new ArrayList<>(words);
        all.addAll(Chain.of("ink"));
        System.out.println(all + " " + String.join("-", words) + " " + words.contains("pen"));
        System.out.println(Chain.from(words).get(1) + " " + words.stream().map(String::length).toList());
        System.out.println(joined(Chain.<Integer>nil()) + Chain.<String>nil().isEmpty() + words.equals(Chain.from(all)));
    }
}
