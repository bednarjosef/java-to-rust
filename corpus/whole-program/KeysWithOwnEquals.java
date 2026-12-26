import java.util.*;

public class KeysWithOwnEquals {
    enum Kind { A, B }
    static class Point {
        private final int x, y;
        private final Kind kind;
        Point(int x, int y, Kind kind) { this.x = x; this.y = y; this.kind = kind; }
        int getX() { return x; }
        @Override public boolean equals(Object o) {
            if (this == o) return true;
            if (!(o instanceof Point)) return false;
            Point point = (Point) o;
            return getX() == point.getX() && y == point.y && kind == point.kind;
        }
        @Override public int hashCode() { return 31 * x + y + kind.ordinal(); }
    }
    static class Weight {
        double w; String unit; int[] parts;
        Weight(double w, String unit) { this.w = w; this.unit = unit; parts = new int[] {(int) w}; }
        @Override public boolean equals(Object o) {
            if (this == o) return true;
            if (o == null || getClass() != o.getClass()) return false;
            Weight other = (Weight) o;
            return Double.compare(other.w, w) == 0 && Objects.equals(unit, other.unit) && Arrays.equals(parts, other.parts);
        }
        @Override public int hashCode() { return Objects.hash(w, unit); }
    }
    static class User {
        final int id; final String name; int visits;
        User(int id, String name) { this.id = id; this.name = name; }
        @Override public boolean equals(Object o) {
            return o instanceof User u && u.id == id && u.name.equals(name);
        }
        @Override public int hashCode() { return Integer.hashCode(id) * 31 + name.hashCode(); }
    }
    /** Two places, which are compared as the places are, by numbers that have fractions. */
    record Place(double x, double y) {}
    static final class Line {
        final Place from, to;
        Line(Place from, Place to) { this.from = from; this.to = to; }
        @Override public boolean equals(Object o) {
            if (!(o instanceof Line)) return false;
            Line other = (Line) o;
            return from.equals(other.from) && to.equals(other.to);
        }
        @Override public int hashCode() { return Objects.hash(from, to); }
    }
    public static void main(String[] args) {
        Line line = new Line(new Place(0, 0.5), new Place(1, 1));
        System.out.println(line.equals(new Line(new Place(0, 0.5), new Place(1, 1))) + " "
                + line.equals(new Line(new Place(0, 0.5), new Place(1, 2))));
        Map<Point, String> at = new HashMap<>();
        at.put(new Point(1, 2, Kind.A), "one");
        at.put(new Point(1, 2, Kind.B), "two");
        at.put(new Point(1, 2, Kind.A), "three");
        System.out.println(at.size() + " " + at.get(new Point(1, 2, Kind.A)) + " " + at.get(new Point(2, 2, Kind.A)));
        Set<Weight> weights = new HashSet<>(List.of(new Weight(1.5, "kg"), new Weight(1.5, "g")));
        weights.add(new Weight(1.5, "kg"));
        System.out.println(weights.size() + " " + weights.contains(new Weight(1.5, "g")) + " " + new Weight(2, "g").equals(new Weight(3, "g")));
        Map<User, Integer> seen = new HashMap<>();
        for (String n : "a b a c b a".split(" ")) {
            User u = new User(n.length(), n);
            u.visits++;
            seen.merge(u, u.visits, Integer::sum);
        }
        System.out.println(seen.get(new User(1, "a")) + " " + seen.get(new User(1, "b")) + " " + seen.get(new User(1, "d")));
    }
}
