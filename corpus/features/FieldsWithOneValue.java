import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/** Fields that hold the same in every object that the program makes, and others that only seem to. */
public class FieldsWithOneValue {
    static final class Row {
        private final String name;
        private final int[] cells;
        private final Set<Integer> seen;
        private final int width;
        private final boolean strict;
        private int limit = 3;

        Row(String name, int[] cells) {
            this(name, cells, null, 4, true);
        }

        private Row(String name, int[] cells, Set<Integer> seen, int width, boolean strict) {
            this.name = name;
            this.cells = cells;
            this.seen = seen;
            this.width = width;
            this.strict = strict;
        }

        Row tracked() {
            return new Row(name, cells, new HashSet<>(), width, strict);
        }

        int cell(int column) {
            if (seen != null) {
                seen.add(column);
            }
            if (strict && column >= width) {
                return -1;
            }
            return column < cells.length ? cells[column] : 0;
        }

        int sum() {
            int sum = 0;
            for (int i = 0; i < width; i++) {
                sum += cell(i);
            }
            return Math.min(sum, limit * 100);
        }
    }

    /** The first values that Java gives a field count, too. */
    static class Counter {
        int step;
        boolean open;
        String label;

        Counter(boolean named) {
            if (named) {
                label = "counter";
            }
            describe();
            step = 2;
        }

        void describe() {
            System.out.println(label + " " + step + " " + open);
        }
    }

    public static void main(String[] args) {
        List<Row> rows = new ArrayList<>();
        rows.add(new Row("a", new int[] {1, 2, 3}));
        rows.add(new Row("b", new int[] {10, 20, 30, 40, 50}));
        for (Row row : rows) {
            System.out.println(row.name + " " + row.sum() + " " + row.cell(4) + " " + row.cell(2));
        }
        Counter first = new Counter(true);
        first.describe();
        new Counter(false).describe();
    }
}
