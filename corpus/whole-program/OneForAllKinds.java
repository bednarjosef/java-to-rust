import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.NoSuchElementException;

/** Objects that are there once for all kinds of a class: the end of every chain, and its iterator. */
public class OneForAllKinds {
    @SuppressWarnings("rawtypes")
    static final Iterator NONE_LEFT = new Iterator() {
        public boolean hasNext() {
            return false;
        }

        public Object next() {
            throw new NoSuchElementException();
        }
    };

    static class Chain<A> implements Iterable<A> {
        static final Chain<Object> EMPTY = new Chain<>(null, null);
        final A head;
        final Chain<A> tail;

        Chain(A head, Chain<A> tail) {
            this.head = head;
            this.tail = tail;
        }

        @SuppressWarnings("unchecked")
        static <A> Chain<A> nil() {
            return (Chain<A>) EMPTY;
        }

        static <A> Chain<A> of(A x) {
            return new Chain<>(x, nil());
        }

        Chain<A> prepend(A x) {
            return new Chain<>(x, this);
        }

        boolean isEmpty() {
            return tail == null;
        }

        int length() {
            int n = 0;
            for (Chain<A> at = this; !at.isEmpty(); at = at.tail) {
                n++;
            }
            return n;
        }

        @SuppressWarnings("unchecked")
        public Iterator<A> iterator() {
            if (tail == null) {
                return (Iterator<A>) NONE_LEFT;
            }
            return new Iterator<A>() {
                Chain<A> at = Chain.this;

                public boolean hasNext() {
                    return at.tail != null;
                }

                public A next() {
                    A found = at.head;
                    at = at.tail;
                    return found;
                }
            };
        }
    }

    static String shown(Chain<?> chain) {
        StringBuilder out = new StringBuilder("<");
        for (Object o : chain) {
            out.append(o).append(';');
        }
        return out.append('>').toString();
    }

    static int sum(Chain<Integer> chain) {
        int all = 0;
        for (int n : chain) {
            all += n;
        }
        return all;
    }

    static <A> List<A> listed(Chain<A> chain) {
        List<A> all = new ArrayList<>();
        chain.forEach(all::add);
        return all;
    }

    public static void main(String[] args) {
        Chain<String> words = Chain.of("a").prepend("b").prepend("c");
        Chain<Integer> numbers = Chain.of(5).prepend(6);
        System.out.println(shown(words) + " " + shown(numbers) + " " + sum(numbers) + " " + words.length());
        Chain<String> none = Chain.nil();
        Chain<Integer> nothing = Chain.nil();
        System.out.println(shown(none) + " " + sum(nothing) + " " + none.length());
        System.out.println(listed(words) + " " + listed(numbers.tail.tail) + " " + (words.tail.tail.tail == none));
        try {
            none.iterator().next();
        } catch (NoSuchElementException e) {
            System.out.println("none left");
        }
    }
}
