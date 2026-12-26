import java.util.Arrays;

// A table that is checked to be square before its rows are copied to that length, and loops whose
// test at the end asks for what the round found.
public class CheckedTables {
    static int[][] copyOf(int[][] table) {
        int n = table.length;
        for (int row = 0; row < n; row++) {
            if (table[row].length != n) {
                throw new IllegalArgumentException("row " + row + " has " + table[row].length);
            }
        }
        int[][] all = new int[n][n];
        for (int i = 0; i < n; i++) {
            all[i] = Arrays.copyOf(table[i], n);
        }
        return all;
    }

    // These rows can be shorter or longer.
    static int[][] widened(int[][] table, int width) {
        int[][] all = new int[table.length][width];
        for (int i = 0; i < table.length; i++) {
            all[i] = Arrays.copyOf(table[i], width);
        }
        return all;
    }

    static int take(int[] stock, int most) {
        for (int i = 0; i < stock.length; i++) {
            if (stock[i] > 0) {
                int taken = Math.min(stock[i], most);
                stock[i] -= taken;
                return taken;
            }
        }
        return 0;
    }

    static int takeAll(int[] stock) {
        int total = 0;
        int rounds = 0;
        int taken;
        do {
            taken = take(stock, 3);
            total += taken;
            rounds++;
        } while (taken > 0);
        return total * 100 + rounds;
    }

    // The last one that it found is asked for after the loop, too.
    static String digits(int n) {
        StringBuilder out = new StringBuilder();
        int digit;
        do {
            digit = n % 10;
            out.append(digit);
            n /= 10;
        } while (n > 0);
        return out + " from " + digit;
    }

    static int steps(int n) {
        int steps = 0;
        int next;
        do {
            next = n % 2 == 0 ? n / 2 : 3 * n + 1;
            steps++;
            if (steps > 50) {
                continue;
            }
            n = next;
        } while (next != 1 && steps < 60);
        return steps;
    }

    public static void main(String[] args) {
        int[][] table = {{1, 2, 3}, {4, 5, 6}, {7, 8, 9}};
        int[][] copy = copyOf(table);
        copy[1][1] = 50;
        System.out.println(Arrays.deepToString(table) + " " + Arrays.deepToString(copy));
        System.out.println(Arrays.deepToString(widened(table, 2)) + " " + Arrays.toString(widened(table, 4)[2]));
        try {
            copyOf(new int[][] {{1, 2}, {3}});
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(takeAll(new int[] {4, 0, 7}) + " " + takeAll(new int[] {0}));
        System.out.println(digits(1305) + ", " + digits(0));
        System.out.println(steps(6) + " " + steps(27));
    }
}
