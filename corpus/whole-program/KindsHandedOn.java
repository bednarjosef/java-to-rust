import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Predicate;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/** Classes that are handed on to find objects, beside others that the program knows less of. */
public class KindsHandedOn {
    abstract static class Shape {
        final int size;

        Shape(int size) {
            this.size = size;
        }
    }

    static class Round extends Shape {
        Round(int size) {
            super(size);
        }

        int across() {
            return 2 * size;
        }
    }

    static class Flat extends Shape {
        final int corners;

        Flat(int size, int corners) {
            super(size);
            this.corners = corners;
        }
    }

    interface Finder {
        <F extends Shape> List<F> all(Class<F> kind, int least);
    }

    static class Drawer implements Finder {
        final List<Shape> shapes = new ArrayList<>();

        <T extends Shape> Stream<T> find(Class<T> kind) {
            return find(kind, s -> true);
        }

        <T extends Shape> Stream<T> find(Class<T> kind, Predicate<? super T> test) {
            return shapes.stream().filter(kind::isInstance).map(kind::cast).filter(test).collect(Collectors.toList()).stream();
        }

        <T extends Shape> T first(Class<T> kind) {
            for (Shape s : shapes) {
                if (kind.isInstance(s)) {
                    return kind.cast(s);
                }
            }
            return null;
        }

        @Override
        public <T extends Shape> List<T> all(Class<T> kind, int least) {
            return find(kind, s -> s.size >= least).toList();
        }
    }

    /** What the program keeps of classes, where only one above is said. */
    static class Counts {
        final Map<Class<? extends Shape>, Integer> counts = new LinkedHashMap<>();

        void count(Class<? extends Shape> kind) {
            counts.merge(kind, 1, Integer::sum);
        }

        String text() {
            StringBuilder out = new StringBuilder();
            for (Map.Entry<Class<? extends Shape>, Integer> e : counts.entrySet()) {
                out.append(named(e.getKey())).append('=').append(e.getValue()).append(' ');
            }
            return out.toString().trim();
        }

        static <N extends Shape> String named(Class<N> kind) {
            return kind.getSimpleName();
        }
    }

    public static void main(String[] args) {
        Drawer drawer = new Drawer();
        drawer.shapes.add(new Round(3));
        drawer.shapes.add(new Flat(4, 3));
        drawer.shapes.add(new Round(5));
        drawer.shapes.add(new Flat(1, 6));
        System.out.println(drawer.find(Round.class).mapToInt(Round::across).sum());
        System.out.println(drawer.find(Flat.class, f -> f.corners > 3).map(f -> f.corners + "/" + f.size).collect(Collectors.joining(",")));
        System.out.println(drawer.first(Flat.class).corners + " " + drawer.first(Round.class).across());
        Finder finder = drawer;
        System.out.println(finder.all(Round.class, 4).size() + " " + finder.all(Flat.class, 0).get(1).corners);
        Counts counts = new Counts();
        for (Shape s : drawer.shapes) {
            counts.count(s.getClass());
        }
        counts.count(Round.class);
        System.out.println(counts.text());
        Map<String, Integer> sizes = new HashMap<>();
        drawer.find(Shape.class).forEach(s -> sizes.merge("all", s.size, Integer::sum));
        System.out.println(sizes);
    }
}
