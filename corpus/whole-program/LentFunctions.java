import java.util.*;
import java.util.function.*;

/** Functions that others take: to call them, to hand them on, and to keep them. */
public class LentFunctions {
    record Point(int x, int y) {}

    static <T> int count(List<T> all, Predicate<T> test) {
        int n = 0;
        for (T t : all) {
            if (test.test(t)) {
                n++;
            }
        }
        return n;
    }

    static double sum(int from, int to, IntToDoubleFunction f) {
        double sum = 0;
        for (int i = from; i < to; i++) {
            sum += f.applyAsDouble(i);
        }
        return sum;
    }

    static int walk(int depth, IntBinaryOperator join) {
        return depth == 0 ? 1 : join.applyAsInt(walk(depth - 1, join), depth);
    }

    static void each(Map<String, List<Point>> all, BiConsumer<String, Point> f) {
        for (Map.Entry<String, List<Point>> e : all.entrySet()) {
            for (Point p : e.getValue()) {
                f.accept(e.getKey(), p);
            }
        }
    }

    private final List<UnaryOperator<Integer>> steps = new ArrayList<>();

    LentFunctions then(UnaryOperator<Integer> step) {
        steps.add(step);
        return this;
    }

    int run(int n) {
        for (UnaryOperator<Integer> s : steps) {
            n = s.apply(n);
        }
        return n;
    }

    public static void main(String[] args) {
        List<Point> points = List.of(new Point(1, 2), new Point(3, 3), new Point(-1, 4));
        int least = 0;
        System.out.println(count(points, p -> p.x() > least) + " " + count(points, p -> p.x() == p.y()));
        System.out.println(count(List.of("a", "bb", ""), String::isEmpty));
        System.out.println(sum(0, 10, i -> i * 0.5) + " " + sum(1, 4, Math::sqrt));
        System.out.println(walk(4, (a, b) -> a * b) + " " + walk(4, Math::max));
        int[] total = new int[1];
        Map<String, List<Point>> named = new TreeMap<>(Map.of("one", points, "two", points.subList(1, 2)));
        each(named, (name, p) -> {
            total[0] += p.x() * p.y();
            System.out.print(name + p.x() + " ");
        });
        System.out.println(total[0]);
        System.out.println(new LentFunctions().then(n -> n + 1).then(n -> n * 2).run(5));
    }
}
