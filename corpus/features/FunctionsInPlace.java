import java.util.ArrayList;
import java.util.List;
import java.util.function.IntUnaryOperator;

// Functions that say no more than what they do go where they are called, and nothing that anyone
// can see changes places on the way.
public class FunctionsInPlace {
    static int calls = 0;

    static int next() {
        return ++calls;
    }

    static class Counter {
        private int count;
        private int unused;
        private final int step;
        private final List<Integer> log = new ArrayList<>();

        Counter(int step, int unused) {
            this.step = step;
            this.unused = unused;
        }

        int getCount() {
            return count;
        }

        void setCount(int count) {
            this.count = count;
        }

        boolean isEmpty() {
            return count == 0;
        }

        // Two of three arguments change what a third one reads.
        int both(int a, int b) {
            return b * 100 + a + count;
        }

        int advance() {
            count += step;
            log.add(count);
            return count;
        }

        // Nobody takes what this one gives.
        boolean note(int value) {
            log.add(value);
            return value > 0;
        }

        void swap(int[] a, int i, int j) {
            int t = a[i];
            a[i] = a[j];
            a[j] = t;
        }

        IntUnaryOperator adder(int by) {
            return x -> x + by;
        }
    }

    static int twice(int x) {
        return x + x;
    }

    static int select(boolean strict, int x) {
        if (strict) {
            return x;
        }
        return -x;
    }

    static int sum(int from, int to) {
        if (from > to) {
            return 0;
        }
        return from + sum(from + 1, to);
    }

    static class Shape {
        String name() {
            return "shape";
        }

        String title() {
            return "a " + name();
        }
    }

    static class Square extends Shape {
        String name() {
            return "square";
        }
    }

    public static void main(String[] args) {
        Counter c = new Counter(3, 9);
        System.out.println(c.isEmpty() + " " + c.getCount());
        System.out.println(c.both(next(), next()));
        System.out.println(twice(next()));
        System.out.println(c.advance() + c.advance() * 10);
        c.setCount(c.getCount() + next());
        System.out.println(c.getCount() + " " + c.log);
        c.note(-1);
        c.note(next());
        System.out.println(c.log);
        int[] a = {1, 2, 3};
        int i = 0;
        c.swap(a, i++, i++);
        System.out.println(a[0] + "" + a[1] + a[2] + " " + i);
        int by = 4;
        IntUnaryOperator f = c.adder(by);
        by = 100;
        System.out.println(f.applyAsInt(1) + by);
        System.out.println(select(true, 1) + select(true, 2));
        System.out.println(sum(1, 10));
        Shape[] shapes = {new Shape(), new Square()};
        for (Shape s : shapes) {
            System.out.println(s.title());
        }
    }
}
