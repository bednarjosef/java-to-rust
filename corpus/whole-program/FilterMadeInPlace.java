import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;

/** A filter that is an object of its own, made where it is handed on. */
public class FilterMadeInPlace {
    private int asked;

    static class Above implements Predicate<Integer> {
        private final int least;

        Above(int least) {
            this.least = least;
        }

        @Override
        public boolean test(Integer n) {
            return n > least;
        }
    }

    class Counted implements Predicate<Integer> {
        private final int most;
        private int left;

        Counted(int most) {
            this.most = most;
            left = most;
        }

        @Override
        public boolean test(Integer n) {
            return left-- > 0;
        }
    }

    List<Integer> numbers(int n) {
        asked++;
        List<Integer> all = new ArrayList<>();
        for (int i = 0; i < n; i++) {
            all.add(i * asked);
        }
        return all;
    }

    static List<Integer> only(List<Integer> all, Predicate<Integer> by) {
        List<Integer> out = new ArrayList<>();
        for (Integer n : all) {
            if (by.test(n)) {
                out.add(n);
            }
        }
        return out;
    }

    List<Integer> above(int n, int least) {
        return only(numbers(n), new Above(least));
    }

    List<Integer> few(int n, int most) {
        return only(numbers(n), new Counted(most));
    }

    public static void main(String[] args) {
        FilterMadeInPlace it = new FilterMadeInPlace();
        System.out.println(it.above(6, 2));
        System.out.println(it.few(6, 2) + " " + it.few(3, 5));
        System.out.println(only(it.numbers(3), new Above(4).or(new Above(7).negate())) + " " + it.asked);
    }
}
