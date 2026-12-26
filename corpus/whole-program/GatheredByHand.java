import java.util.ArrayList;
import java.util.Arrays;
import java.util.EnumSet;
import java.util.List;
import java.util.Locale;
import java.util.stream.Collector;
import java.util.stream.Stream;

/** Collectors that the program puts together itself, and other things that only some lists do. */
public class GatheredByHand {
    enum Color { RED, GREEN, BLUE, BLACK }

    /** A chain that never changes: what is put before it is a new one. */
    static final class Chain<T> {
        private final T head;
        private final Chain<T> rest;

        private Chain(T head, Chain<T> rest) {
            this.head = head;
            this.rest = rest;
        }

        static <T> Chain<T> empty() {
            return new Chain<>(null, null);
        }

        Chain<T> before(T one) {
            return new Chain<>(one, this);
        }

        int size() {
            return rest == null ? 0 : 1 + rest.size();
        }

        @SuppressWarnings("unchecked")
        T[] toArray(T[] into) {
            if (into.length < size()) {
                into = (T[]) java.lang.reflect.Array.newInstance(into.getClass().getComponentType(), size());
            }
            int i = 0;
            for (Chain<T> at = this; at.rest != null; at = at.rest) {
                into[i++] = at.head;
            }
            return into;
        }
    }

    static class Builder<T> {
        private final List<T> parts = new ArrayList<>();

        void add(T part) {
            parts.add(part);
        }

        Chain<T> done() {
            Chain<T> all = Chain.empty();
            for (int i = parts.size() - 1; i >= 0; i--) {
                all = all.before(parts.get(i));
            }
            return all;
        }
    }

    static <T> Collector<T, Builder<T>, Chain<T>> chain() {
        return Collector.of(Builder::new, Builder::add, (a, b) -> a, Builder::done);
    }

    static <T> List<T> only(Class<T> kind, List<?> from) {
        List<T> out = new ArrayList<>();
        for (Object o : from) {
            out.add(kind.cast(o));
        }
        return out;
    }

    static boolean isByte(int n) {
        return n == (byte) n;
    }

    public static void main(String[] args) {
        Chain<String> words = Stream.of("to", "be", "or", "not").filter(w -> w.length() < 3).collect(chain());
        System.out.println(words.size() + " " + Arrays.toString(words.toArray(new String[0])));
        Integer[] numbers = Stream.of(3, 1, 2).collect(GatheredByHand.<Integer>chain()).toArray(new Integer[3]);
        System.out.println(Arrays.toString(numbers));
        StringBuilder line = Stream.of(1, 2, 3).collect(Collector.of(StringBuilder::new, (b, n) -> b.append(n * n).append(';'),
                StringBuilder::append));
        System.out.println(line);
        EnumSet<Color> some = EnumSet.of(Color.RED, Color.BLUE);
        EnumSet<Color> more = some.clone();
        more.add(Color.BLACK);
        System.out.println(some + " " + more + " " + isByte(127) + isByte(128 + args.length));
        System.out.println(only(String.class, List.of("a", "b")));
        Locale here = Locale.US;
        System.out.println(here + " " + here.equals(Locale.ROOT) + " " + "Title".toUpperCase(Locale.ROOT));
    }
}
