import java.util.*;

/** Keys that are made to be looked for, and that ask what several places share when they are compared. */
public class KeysAboutOthers {
    static class Shape {
        final String name;
        Shape base;
        final List<Shape> parts = new ArrayList<>();

        Shape(String name, Shape base) {
            this.name = name;
            this.base = base;
        }

        Shape root() {
            return base == null ? this : base.root();
        }
    }

    static class Alike {
        final Shape shape;

        Alike(Shape shape) {
            this.shape = shape;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Alike other && shape.root() == other.shape.root() && shape.parts.size() == other.shape.parts.size();
        }

        @Override
        public int hashCode() {
            return 31 * shape.root().name.hashCode() + shape.parts.size();
        }
    }

    static class Store {
        private final Map<Alike, String> labels = new HashMap<>();
        private final Set<Alike> seen = new LinkedHashSet<>();
        private final List<Alike> order = new ArrayList<>();

        String label(Shape s) {
            return labels.computeIfAbsent(new Alike(s), k -> "L" + labels.size() + k.shape.name);
        }

        boolean see(Shape s) {
            Alike a = new Alike(s);
            if (!order.contains(a)) {
                order.add(a);
            }
            return seen.add(a);
        }

        String known(Shape s) {
            String label = labels.get(new Alike(s));
            return label == null ? "none" : label;
        }

        int place(Shape s) {
            return order.indexOf(new Alike(s));
        }

        boolean forget(Shape s) {
            return labels.remove(new Alike(s)) != null | seen.remove(new Alike(s));
        }
    }

    public static void main(String[] args) {
        Shape round = new Shape("round", null);
        Shape ring = new Shape("ring", round);
        Shape square = new Shape("square", null);
        Shape[] all = {round, ring, square, new Shape("disc", round)};
        Store store = new Store();
        for (Shape s : all) {
            System.out.println(s.name + " " + store.label(s) + " " + store.see(s) + " " + store.place(s));
        }
        ring.parts.add(square);
        square.base = ring;
        square.parts.add(round);
        for (Shape s : all) {
            System.out.println(s.name + " " + store.known(s) + " " + store.see(s) + " " + store.place(s));
        }
        System.out.println(new Alike(ring).equals(new Alike(square)) + " " + new Alike(round).equals(new Alike(ring)));
        System.out.println(store.forget(all[3]) + " " + store.forget(round) + " " + store.labels.size() + " " + store.seen.size());
        int sum = 0;
        for (Alike a : store.seen) {
            sum += a.shape.parts.size();
        }
        System.out.println(sum);
    }
}
