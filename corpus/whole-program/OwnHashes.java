import java.util.*;

/** Maps and sets of the program's own that extend the library's hash tables. */
public class OwnHashes {
    static class Stock extends HashMap<String, Integer> {
        private static final long serialVersionUID = 1L;
        private int asked;

        @Override
        public Integer get(Object key) {
            asked++;
            return containsKey(key) ? super.get(key) : Integer.valueOf(0);
        }

        void add(String what, int n) {
            put(what, get(what) + n);
        }

        int total() {
            int sum = 0;
            for (int n : values()) {
                sum += n;
            }
            return sum;
        }
    }

    static class Names extends LinkedHashSet<String> {
        private static final long serialVersionUID = 1L;
        private String last = "none";

        Names(String... names) {
            addAll(Arrays.asList(names));
        }

        @Override
        public boolean add(String name) {
            boolean fresh = super.add(name.toLowerCase());
            if (fresh) {
                last = name;
            }
            return fresh;
        }

        @Override
        public Names clone() {
            return (Names) super.clone();
        }

        Names with(String name) {
            Names out = clone();
            out.add(name);
            return out;
        }
    }

    static class Marks extends HashSet<Integer> {
        private static final long serialVersionUID = 1L;

        boolean flip(int n) {
            return remove(n) ? false : add(n);
        }

        int highest() {
            int most = 0;
            for (int n : this) {
                most = Math.max(most, n);
            }
            return most;
        }
    }

    public static void main(String[] args) {
        Stock stock = new Stock();
        stock.add("nut", 3);
        stock.add("bolt", 4);
        stock.add("nut", 2);
        System.out.println(stock.get("nut") + " " + stock.get("saw") + " " + stock.total() + " " + stock.size() + " " + stock.asked);
        Names names = new Names("Ann", "Bob", "ANN");
        Names more = names.with("Cid");
        System.out.println(names + " " + more + " " + names.last + " " + more.last + " " + more.contains("bob"));
        more.removeIf(n -> n.startsWith("a"));
        System.out.println(more.size() + " " + more.containsAll(names) + " " + String.join("+", more));
        Marks marks = new Marks();
        System.out.println(marks.flip(3) + " " + marks.flip(7) + " " + marks.flip(3) + " " + marks.highest() + " " + marks.isEmpty());
        marks.clear();
        System.out.println(marks.isEmpty());
    }
}
