import java.util.ArrayDeque;
import java.util.Arrays;
import java.util.Iterator;
import java.util.List;
import java.util.Set;

/** Methods that take an Iterable: a class of the program's own, or a list. */
public class ThingsToWalk {
    static final class Countdown implements Iterable<Integer> {
        private final int from;

        Countdown(int from) {
            this.from = from;
        }

        @Override
        public Iterator<Integer> iterator() {
            return new Iterator<>() {
                private int left = from;

                @Override
                public boolean hasNext() {
                    return left > 0;
                }

                @Override
                public Integer next() {
                    return left--;
                }
            };
        }
    }

    static String joined(Iterable<?> things) {
        StringBuilder out = new StringBuilder();
        for (Object thing : things) {
            if (out.length() > 0) {
                out.append('/');
            }
            out.append(thing);
        }
        return out.toString();
    }

    static int sum(Iterable<Integer> numbers) {
        int[] sum = {0};
        numbers.forEach(n -> sum[0] += n);
        return sum[0];
    }

    static Integer first(Iterable<Integer> numbers) {
        Iterator<Integer> each = numbers.iterator();
        return each.hasNext() ? each.next() : null;
    }

    public static void main(String[] args) {
        System.out.println(joined(new Countdown(4)));
        System.out.println(joined(List.of("a", "b", "c")));
        System.out.println(joined(Arrays.asList(1.5, 2.5)));
        System.out.println(sum(new Countdown(10)) + " " + sum(new ArrayDeque<>(List.of(7, 8))) + " " + sum(Set.of(5)));
        System.out.println(first(new Countdown(3)) + " " + first(List.of(9, 8)) + " " + first(List.of()));
    }
}
