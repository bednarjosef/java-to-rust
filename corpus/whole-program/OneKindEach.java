import java.util.ArrayList;
import java.util.List;

public class OneKindEach {
    interface Source {
        int next();

        default int two() {
            return next() * 10 + next();
        }
    }

    static final class Counting implements Source {
        private int n;

        @Override
        public int next() {
            return n++;
        }
    }

    static final class Digits implements Source {
        private final String text;
        private int at;

        Digits(String text) {
            this.text = text;
        }

        @Override
        public int next() {
            return at < text.length() ? text.charAt(at++) - '0' : -1;
        }
    }

    static final class Doubled implements Source {
        private final Source from;

        Doubled(Source from) {
            this.from = from;
        }

        @Override
        public int next() {
            return from.next() * 2;
        }
    }

    static final class Summed {
        private final Source from;
        private final List<Integer> seen = new ArrayList<>();
        private int sum;

        Summed(Source from) {
            this.from = from;
        }

        void add(int times) {
            for (int i = 0; i < times; i++) {
                int n = from.next();
                seen.add(n);
                sum += n;
            }
        }
    }

    static int twice(Source s) {
        int first = s.two();
        int second = s.two();
        return first * second;
    }

    public static void main(String[] args) {
        Source counting = new Counting();
        System.out.println(twice(counting));
        Summed sum = new Summed(new Doubled(new Digits("12345")));
        sum.add(3);
        sum.add(1);
        System.out.println(sum.seen + " " + sum.sum + " " + twice(counting) + " " + twice(new Digits("9876")));
    }
}
