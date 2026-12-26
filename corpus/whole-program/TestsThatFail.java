import java.io.Closeable;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;

/** Tests for classes whose objects never get there, and for some whose objects do. */
public class TestsThatFail {
    interface Shape {
        double area();
    }

    record Circle(double radius) implements Shape {
        public double area() {
            return 3 * radius * radius;
        }
    }

    record Square(double side) implements Shape {
        public double area() {
            return side * side;
        }
    }

    record Pair(Object left, Object right) {
    }

    static final class Log implements Closeable {
        final List<String> lines = new ArrayList<>();

        void add(String line) {
            lines.add(line);
        }

        @Override
        public void close() {
            lines.add("closed");
        }
    }

    static final class Holder<T> {
        private final T held;

        Holder(T held) {
            this.held = held;
        }

        T get() {
            return held;
        }
    }

    static String show(Object value) {
        if (value instanceof Log log) {
            return "a log of " + log.lines.size();
        }
        if (value instanceof Circle c && c.radius() > 1) {
            return "a large circle";
        }
        if (value instanceof Shape s) {
            return "a shape of " + s.area();
        }
        return "[" + value + "]";
    }

    static void finish(Object target) throws IOException {
        if (target instanceof Closeable) {
            ((Closeable) target).close();
        }
    }

    static String kind(Object value) {
        if (!(value instanceof Square)) {
            return "no square";
        }
        return "a square";
    }

    static Object pick(boolean first, Object a, Object b) {
        return first ? a : b;
    }

    static Object made(Function<Integer, Object> how) {
        return how.apply(3);
    }

    public static void main(String[] args) throws IOException {
        System.out.println(show("text"));
        System.out.println(show(12));
        System.out.println(show(new Circle(2)));
        System.out.println(show(new Circle(1)));
        Log log = new Log();
        log.add("one");
        finish(log);
        System.out.println(log.lines);
        System.out.println(kind("text"));
        System.out.println(kind(pick(args.length > 3, 1, new Square(2))));
        System.out.println(kind(made(Square::new)));
        System.out.println(kind(made(n -> new Circle(n))));
        List<Object> all = new ArrayList<>(List.of("a", new Holder<Object>(new Square(4))));
        for (Object o : all) {
            if (o instanceof Holder<?> h) {
                System.out.println(kind(h.get()) + ", " + (h.get() instanceof Shape));
            }
        }
        Object[] parts = {new Pair(new Square(1), "right")};
        for (Object part : parts) {
            if (part instanceof Pair(Square s, Object right)) {
                System.out.println(s.area() + " " + right + " " + (right instanceof Circle));
            }
        }
    }
}
