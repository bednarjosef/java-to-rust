import java.util.Arrays;
import java.util.Comparator;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/** Orders that methods make, for a part of an array, and sets that are in sets. */
public class OrdersAndGroups {
    record Point(int x, int y) {
        int turn(Point a, Point b) {
            return Integer.compare((a.x - x) * (b.y - y) - (a.y - y) * (b.x - x), 0);
        }

        Comparator<Point> around() {
            return (a, b) -> {
                int turn = turn(b, a);
                return turn != 0 ? turn : Integer.compare(a.x + a.y, b.x + b.y);
            };
        }
    }

    static Comparator<Integer> near(int middle) {
        return Comparator.comparingInt(n -> Math.abs(n - middle));
    }

    /** The groups that every one of `groups` has a number in common with, without those numbers. */
    static Set<Set<Integer>> rests(List<Set<Integer>> groups, Set<Integer> taken) {
        Set<Set<Integer>> rests = new HashSet<>();
        for (Set<Integer> group : groups) {
            Set<Integer> rest = new HashSet<>(group);
            rest.removeAll(taken);
            if (rest.size() < group.size()) {
                rests.add(rest);
            }
        }
        return rests;
    }

    static boolean same(Set<Set<Integer>> one, List<Set<Integer>> other) {
        return one.size() == other.size() && one.equals(new HashSet<>(other));
    }

    public static void main(String[] args) {
        Point[] points = {
            new Point(0, 0), new Point(4, 1), new Point(1, 4), new Point(3, 3), new Point(2, 2), new Point(5, 0)
        };
        Arrays.sort(points, 1, points.length, points[0].around());
        System.out.println(Arrays.toString(points));

        Integer[] numbers = {12, 5, 9, 30, 7, 1};
        Arrays.sort(numbers, near(8));
        System.out.println(Arrays.toString(numbers));

        List<Set<Integer>> groups = List.of(Set.of(1, 2, 3), Set.of(2, 3), Set.of(4, 5), Set.of(3, 1, 7));
        Set<Set<Integer>> rests = rests(groups, Set.of(1));
        System.out.println(rests.size() + " " + rests.contains(Set.of(2, 3)) + " " + rests.contains(Set.of(4, 5)));
        System.out.println(same(rests, List.of(Set.of(7, 3), Set.of(3, 2))));
        System.out.println(same(rests, List.of(Set.of(7, 3), Set.of(4, 5))));
    }
}
