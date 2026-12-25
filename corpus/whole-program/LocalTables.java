import java.util.Arrays;

/** Array literals in locals: only looked into, changed, passed on, and uneven ones. */
public class LocalTables {
    static int sum(int[] numbers) {
        int sum = 0;
        for (int n : numbers) {
            sum += n;
        }
        return sum;
    }

    static int around(int[][] grid, int x, int y) {
        int[][] steps = {{0, 1}, {1, 0}, {0, -1}, {-1, 0}};
        int sum = 0;
        for (int[] step : steps) {
            int nx = x + step[0];
            int ny = y + step[1];
            if (nx >= 0 && ny >= 0 && nx < grid.length && ny < grid[nx].length) {
                sum += grid[nx][ny];
            }
        }
        return sum;
    }

    static String season(int month) {
        String[] names = {"winter", "spring", "summer", "autumn"};
        return names[month % 12 / 3] + "/" + names.length;
    }

    static long weigh(int value) {
        long[] weights = {1, 10, 100_000_000_000L};
        double[][] shares = {{0.5, 0.25}, {1, 2}};
        long total = 0;
        for (int i = 0; i < weights.length; i++) {
            total += weights[i] * value;
        }
        for (int i = 0; i < shares.length; i++) {
            for (int j = 0; j < shares[i].length; j++) {
                total += (long) (shares[i][j] * value);
            }
        }
        return total;
    }

    static int[] changed(int by) {
        int[] values = {1, 2, 3};
        values[1] += by;
        return values;
    }

    static int uneven() {
        int[][] rows = {{1}, {2, 3}, {}, {4, 5, 6}};
        int longest = 0;
        for (int[] row : rows) {
            longest = Math.max(longest, row.length);
        }
        return longest * 10 + sum(rows[3]);
    }

    static int passed(int a, int b) {
        int[] both = {a, b, a * b};
        int[][] pairs = {{a, b}, {b, a}};
        int sum = sum(both);
        for (int[] pair : pairs) {
            sum = sum * 3 + sum(pair) + pair[0];
        }
        return sum;
    }

    public static void main(String[] args) {
        int[][] grid = {{1, 2, 3}, {4, 5, 6}, {7, 8, 9}};
        System.out.println(around(grid, 1, 1) + " " + around(grid, 0, 0) + " " + around(grid, 2, 1));
        System.out.println(season(4) + " " + season(11));
        System.out.println(weigh(7));
        System.out.println(Arrays.toString(changed(5)) + " " + uneven() + " " + passed(3, 4));
        int[] squares = {0, 1, 4, 9};
        int index = args.length + 3;
        System.out.println(squares[index] + squares[index - 1]);
    }
}
