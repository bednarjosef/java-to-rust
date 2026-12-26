import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** A map whose entries move to other keys, and loops over copies of its keys and its values. */
public class MovedEntries {
    static final class Table {
        private final Map<String, List<Integer>> rows = new LinkedHashMap<>();
        private int dropped;

        void add(String name, int... values) {
            List<Integer> row = rows.computeIfAbsent(name, k -> new ArrayList<>());
            for (int v : values) {
                row.add(v);
            }
        }

        void clean() {
            for (String name : new ArrayList<>(rows.keySet())) {
                if (rows.get(name).isEmpty()) {
                    rows.remove(name);
                    dropped++;
                }
            }
        }

        void shorten(int most) {
            for (String name : new ArrayList<>(rows.keySet())) {
                if (name.length() > most) {
                    List<Integer> row = rows.remove(name);
                    rows.put(name.substring(0, most), row);
                }
            }
        }

        void count(String into) {
            for (List<Integer> row : new ArrayList<>(rows.values())) {
                rows.get(into).add(row.size());
            }
        }

        void rename(String from, String to) {
            if (rows.containsKey(from)) {
                rows.put(to, rows.remove(from));
            }
        }

        void repeat(String name) {
            List<Integer> row = rows.get(name);
            for (int v : new ArrayList<>(row.subList(0, row.size() / 2))) {
                row.add(v * 2);
            }
        }

        void print() {
            for (String name : rows.keySet()) {
                System.out.println(name + " " + rows.get(name));
            }
        }

        int sum() {
            int sum = 0;
            for (String name : rows.keySet()) {
                List<Integer> row = rows.get(name);
                sum += row.size() * name.length();
                for (int v : row) {
                    sum += v;
                }
            }
            return sum;
        }

        void grow() {
            for (String name : rows.keySet()) {
                rows.get(name).add(name.length());
            }
        }
    }

    public static void main(String[] args) {
        Table table = new Table();
        table.add("first", 1, 2, 3);
        table.add("none");
        table.add("two", 7, 8);
        table.clean();
        table.count("two");
        table.print();
        table.shorten(3);
        table.repeat("fir");
        table.repeat("two");
        table.rename("fir", "one");
        table.rename("zero", "nil");
        table.grow();
        table.print();
        System.out.println(table.sum() + " " + table.dropped);
    }
}
