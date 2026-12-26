import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.Set;
import java.util.TreeSet;

/** Lists, sets and things of the program's own are handed to methods that take anything one can go over. */
public class AnythingToGoOver {
    /** The numbers from one to another. */
    record Range(int from, int to) implements Iterable<Integer> {
        @Override
        public Iterator<Integer> iterator() {
            return new Iterator<>() {
                private int at = from;

                @Override
                public boolean hasNext() {
                    return at < to;
                }

                @Override
                public Integer next() {
                    return at++;
                }
            };
        }
    }

    static final class Report {
        private final String title;
        private final Iterable<Integer> numbers;

        Report(String title, Iterable<Integer> numbers) {
            this.title = title;
            this.numbers = numbers;
        }

        void print() {
            System.out.println(title + ": " + joined(numbers) + " with the sum " + sum(numbers));
        }
    }

    /** Something that has parts. */
    interface Whole {
        Iterable<Integer> parts();
    }

    record Pair(int first, int second) implements Whole {
        @Override
        public List<Integer> parts() {
            return List.of(first, second);
        }
    }

    record Steps(int count) implements Whole {
        @Override
        public Iterable<Integer> parts() {
            return count == 0 ? null : new Range(0, count);
        }
    }

    static <T> String joined(Iterable<T> things) {
        StringBuilder out = new StringBuilder("[");
        for (T thing : things) {
            if (out.length() > 1) {
                out.append(", ");
            }
            out.append(thing);
        }
        return out.append("]").toString();
    }

    static int sum(Iterable<Integer> numbers) {
        int sum = 0;
        Iterator<Integer> it = numbers.iterator();
        while (it.hasNext()) {
            sum += it.next();
        }
        return sum;
    }

    static Iterable<Integer> chosen(boolean all, List<Integer> some) {
        return all ? new Range(0, 5) : some;
    }

    public static void main(String[] args) {
        List<Integer> squares = new ArrayList<>();
        for (int i : new Range(1, 6)) {
            squares.add(i * i);
        }
        new Report("squares", squares).print();
        new Report("range", new Range(3, 9)).print();
        Set<Integer> lasts = new TreeSet<>();
        for (int n : squares) {
            lasts.add(n % 10);
        }
        new Report("last digits", lasts).print();
        System.out.println(joined(List.of("a", "b")) + joined(Set.of('c')));
        System.out.println(joined(chosen(true, squares)) + joined(chosen(false, squares)));
            for (Whole whole : List.of(new Pair(4, 6), new Steps(3), new Steps(0))) {
            Iterable<Integer> parts = whole.parts();
            System.out.println(whole + (parts == null ? " has none" : " has the sum " + sum(parts)));
        }
        System.out.println(new Pair(1, 2).parts().size());
    }
}
