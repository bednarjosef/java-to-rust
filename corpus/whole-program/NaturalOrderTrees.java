import java.util.Comparator;
import java.util.TreeMap;
import java.util.TreeSet;

/** Sorted sets and maps that are told to use the order which their keys have anyway. */
public class NaturalOrderTrees {
    record Point(int x, int y) implements Comparable<Point> {
        @Override
        public int compareTo(Point other) {
            return x != other.x ? Integer.compare(x, other.x) : Integer.compare(y, other.y);
        }
    }

    public static void main(String[] args) {
        TreeSet<Point> points = new TreeSet<>(Comparator.naturalOrder());
        points.add(new Point(3, 1));
        points.add(new Point(1, 2));
        points.add(new Point(1, 1));
        points.add(new Point(3, 1));
        System.out.println(points + " " + points.first() + " " + points.ceiling(new Point(1, 3)));
        TreeMap<String, Integer> ages = new TreeMap<>(Comparator.<String>naturalOrder());
        ages.put("cy", 3);
        ages.put("ann", 41);
        System.out.println(ages.firstKey() + " " + ages);
        TreeSet<Integer> numbers = new TreeSet<>((Comparator<Integer>) null);
        numbers.add(5);
        numbers.add(-5);
        System.out.println(numbers);
    }
}
