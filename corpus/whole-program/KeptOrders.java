import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.PriorityQueue;
import java.util.TreeMap;
import java.util.TreeSet;

/** Orders that a class keeps in constants, and those that sorted maps and sets are made with. */
public class KeptOrders {
    static final class City {
        static final Comparator<City> BY_SIZE =
                Comparator.comparingInt((City c) -> c.size).reversed().thenComparing(c -> c.name);
        private static final Comparator<City> BY_NAME = Comparator.comparing(c -> c.name);

        final String name;
        final int size;

        City(String name, int size) {
            this.name = name;
            this.size = size;
        }

        @Override
        public String toString() {
            return name + "(" + size + ")";
        }
    }

    record Point(int x, int y) {}

    record Version(int major, int minor) implements Comparable<Version> {
        private static final Comparator<Version> ORDER =
                Comparator.comparingInt(Version::major).thenComparingInt(Version::minor);

        @Override
        public int compareTo(Version other) {
            return ORDER.compare(this, other);
        }
    }

    static int bySum(Point a, Point b) {
        int order = Integer.compare(a.x + a.y, b.x + b.y);
        return order != 0 ? order : Integer.compare(a.x, b.x);
    }

    static List<City> sorted(List<City> cities, boolean size) {
        List<City> out = new ArrayList<>(cities);
        out.sort(size ? City.BY_SIZE : City.BY_NAME);
        return out;
    }

    static String larger(City a, City b) {
        int order = City.BY_SIZE.compare(a, b);
        if (order < 0) return a + " before " + b;
        return order > 0 ? b + " before " + a : "the same";
    }

    public static void main(String[] args) {
        List<City> cities = List.of(new City("Oslo", 7), new City("Rome", 28), new City("Bern", 7), new City("Paris", 21));
        System.out.println(sorted(cities, true) + " " + sorted(cities, false));
        System.out.println(larger(cities.get(0), cities.get(1)) + ", " + larger(cities.get(0), cities.get(2)));
        System.out.println(Collections.max(cities, City.BY_NAME) + " " + cities.stream().min(City.BY_SIZE).get());
        PriorityQueue<City> queue = new PriorityQueue<>(City.BY_SIZE);
        queue.addAll(cities);
        System.out.println(queue.poll() + " " + queue.poll());

        TreeSet<Point> points = new TreeSet<>(KeptOrders::bySum);
        points.add(new Point(3, 1));
        points.add(new Point(1, 1));
        points.add(new Point(2, 2));
        points.add(new Point(3, 1));
        System.out.println(points + " " + points.first() + " " + (bySum(points.first(), points.last()) < 0));

        TreeMap<Version, String> names = new TreeMap<>();
        names.put(new Version(1, 10), "ten");
        names.put(new Version(1, 9), "nine");
        names.put(new Version(0, 11), "eleven");
        System.out.println(names.values() + " " + names.lastKey());
    }
}
