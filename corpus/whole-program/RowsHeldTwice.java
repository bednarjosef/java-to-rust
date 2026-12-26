import java.util.Arrays;

/** Copies of arrays whose rows, or objects, stay the ones that they were. */
public class RowsHeldTwice {
    static class Counter {
        private int count;

        Counter(int count) {
            this.count = count;
        }
    }

    /** Grows its array by hand; nobody else has the old one. */
    static class Table {
        private int[][] rows = new int[2][];
        private int size;

        void add(int[] row) {
            if (size == rows.length) {
                int[][] more = new int[size * 2][];
                System.arraycopy(rows, 0, more, 0, size);
                rows = more;
            }
            rows[size++] = row;
        }

        int sum() {
            int sum = 0;
            for (int i = 0; i < size; i++) {
                sum += rows[i][0];
            }
            return sum;
        }
    }

    public static void main(String[] args) {
        int[][] grid = {{1, 2}, {3, 4}, {5, 6}};
        int[][] rows = new int[3][];
        System.arraycopy(grid, 0, rows, 0, 3);
        rows[1][0] = 33;
        System.out.println(grid[1][0] + " " + rows[2][1]);
        int[][] first = Arrays.copyOf(grid, 2);
        first[0][0] = 9;
        int[][] others = Arrays.copyOfRange(grid, 1, 3);
        others[1][1] = 8;
        System.out.println(Arrays.deepToString(grid));

        Counter[] counters = {new Counter(1), new Counter(2)};
        Counter[] same = Arrays.copyOf(counters, 2);
        same[1].count += 5;
        System.out.println(counters[1].count + " " + same[0].count);

        String[] names = {"ada", "grace"};
        String[] places = new String[4];
        System.arraycopy(names, 0, places, 1, 2);
        System.out.println(places[0] + " " + places[2]);

        Table table = new Table();
        for (int i = 0; i < 5; i++) {
            table.add(new int[] {i, i + 1});
        }
        table.rows[4][0] = 7;
        System.out.println(table.sum() + " " + table.size);
    }
}
