import java.util.Iterator;
import java.util.NoSuchElementException;
import java.util.function.Consumer;
import java.util.stream.Stream;
import java.util.stream.StreamSupport;

/** A collection of the program's own that gives itself as a stream. */
public class RingsAsStreams {
    static class Ring<E> implements Iterable<E> {
        private final Object[] items = new Object[4];
        private int start;
        private int size;

        void add(E item) {
            items[(start + size) % items.length] = item;
            if (size < items.length) {
                size++;
            } else {
                start = (start + 1) % items.length;
            }
        }

        Stream<E> stream() {
            return StreamSupport.stream(spliterator(), false);
        }

        @Override
        public Iterator<E> iterator() {
            return new Iterator<>() {
                private int next;

                @Override
                public boolean hasNext() {
                    return next < size;
                }

                @SuppressWarnings("unchecked")
                @Override
                public E next() {
                    if (!hasNext()) {
                        throw new NoSuchElementException();
                    }
                    return (E) items[(start + next++) % items.length];
                }
            };
        }
    }

    private static <E> void each(Iterable<E> all, Consumer<E> what) {
        for (E one : all) {
            what.accept(one);
        }
    }

    public static void main(String[] args) {
        Ring<String> names = new Ring<>();
        for (String name : "Ann Ben Cleo Dan Eve Finn".split(" ")) {
            names.add(name);
        }
        System.out.println(names.stream().map(String::toUpperCase).toList());
        System.out.println(names.stream().filter(n -> n.length() == 3).count());
        Ring<Integer> numbers = new Ring<>();
        numbers.add(5);
        numbers.add(8);
        System.out.println(numbers.stream().mapToInt(n -> n).sum());
        each(numbers, n -> System.out.println(n + 1));
    }
}
