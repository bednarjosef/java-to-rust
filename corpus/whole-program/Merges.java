import java.util.*;

/** Values of a map that are joined with what comes next. */
public class Merges {
    record Point(int x, int y) {
        Point plus(Point o) {
            return new Point(x + o.x, y + o.y);
        }
    }

    static class Tally {
        private int count;
        private String last;

        Tally(int count, String last) {
            this.count = count;
            this.last = last;
        }

        Tally join(Tally other) {
            count += other.count;
            last = other.last;
            return this;
        }

        @Override
        public String toString() {
            return count + "/" + last;
        }
    }

    static int product(int a, int b) {
        if (a == b) {
            throw new IllegalStateException("both are " + a);
        }
        return a * b;
    }

    private final Map<String, Tally> tallies = new TreeMap<>();
    private final Map<String, Integer> most = new TreeMap<>();

    void see(String key, int i) {
        tallies.merge(key, new Tally(i, "t" + i), (a, b) -> a.join(b));
        tallies.merge("new " + key, new Tally(i, "n" + i), (a, b) -> new Tally(a.count * b.count, a.last + b.last));
        most.merge(key, i % 4, Math::max);
        Integer before = most.get("sum");
        if (before != null) {
            most.put("sum", before + i);
        } else {
            most.put("sum", i);
        }
    }

    public static void main(String[] args) {
        Map<String, List<Integer>> lists = new TreeMap<>();
        Map<String, String> texts = new TreeMap<>();
        Map<String, Point> points = new TreeMap<>();
        Map<String, Integer> products = new TreeMap<>();
        Merges m = new Merges();
        for (int i = 1; i < 8; i++) {
            String key = i % 2 == 0 ? "even" : "odd";
            lists.merge(key, new ArrayList<>(List.of(i)), (a, b) -> {
                a.addAll(b);
                return a;
            });
            texts.merge(key, "t" + i, (a, b) -> a + "," + b);
            texts.merge("all", key, String::concat);
            points.merge(key, new Point(i, 1), Point::plus);
            m.see(key, i);
            try {
                products.merge(key, i, Merges::product);
                products.merge(key, 12, (a, b) -> product(a, b));
            } catch (IllegalStateException e) {
                System.out.println(i + ": " + e.getMessage());
            }
        }
        System.out.println(lists + " " + texts);
        System.out.println(points + " " + products);
        System.out.println(m.tallies + " " + m.most);
        int now = m.most.merge("even", 7, Integer::max);
        System.out.println(now);
    }
}
