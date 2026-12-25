import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Arrays whose elements all get their value from one loop, in the ways in which loops do that. */
public class FilledInTurn {
    enum Bead {
        FULL, EMPTY
    }

    record Reading(String name, double value) {
        Reading {
            if (value < 0) {
                throw new IllegalArgumentException(name + " is below zero");
            }
        }
    }

    static class Clauses {
        private final List<Integer>[] forward;
        private final List<Integer>[] back;

        @SuppressWarnings("unchecked")
        Clauses(int variables) {
            int n = variables * 2 + 2;
            forward = new ArrayList[n];
            back = new ArrayList[n];
            for (int i = 0; i < n; i++) {
                forward[i] = new ArrayList<>();
                back[i] = new ArrayList<>();
            }
        }

        void add(int a, int b) {
            forward[a].add(b);
            back[b].add(a);
        }

        int degree(int at) {
            return forward[at].size() * 10 + back[at].size();
        }
    }

    /** Two arrays in one loop, with something between them and it. */
    static String[] keys(String key) {
        String[] keys = new String[4];
        String half = key.substring(0, 2);
        int i;
        for (i = 0; i < 4; i++) {
            String next = half.substring(1) + (char) ('a' + i);
            keys[i] = next + key.charAt(i);
            half = next;
        }
        return keys;
    }

    static double[][] activate(double[][] x) {
        double[][] out = new double[x.length][];
        for (int i = 0; i < x.length; i++) {
            out[i] = new double[x[i].length];
            int j = 0;
            while (j < x[i].length) {
                out[i][j] = x[i][j] * 2;
                j += 1;
            }
        }
        return out;
    }

    /** Sorted by what they stand for, which numbers alone cannot be. */
    static Integer[] order(int[] weights) {
        Integer[] order = new Integer[weights.length];
        for (int i = 0; i < order.length; i++) {
            order[i] = i;
        }
        Arrays.sort(order, (a, b) -> weights[a] != weights[b] ? weights[a] - weights[b] : b - a);
        return order;
    }

    static Reading[] readings(double[] values) {
        Reading[] readings = new Reading[values.length];
        double sum = 0;
        for (int i = 0; i < values.length; i++) {
            if (i % 2 == 0) {
                readings[i] = new Reading("even " + i, values[i]);
            } else {
                readings[i] = new Reading("odd " + i, values[i] + 1);
            }
            sum += values[i];
        }
        System.out.println("sum " + sum);
        return readings;
    }

    /** One that stops early leaves elements without a value. */
    static String[] firstWords(String text, int most) {
        String[] words = new String[most];
        String[] all = text.split(" ");
        for (int i = 0; i < most; i++) {
            if (i >= all.length) {
                break;
            }
            words[i] = all[i];
        }
        return words;
    }

    static Bead[][] grid(int rows, int columns) {
        Bead[][] grid = new Bead[rows][columns];
        for (int i = 0; i < rows; i++) {
            for (int j = 0; j < columns; j++) {
                grid[i][j] = Bead.EMPTY;
            }
        }
        grid[rows - 1][0] = Bead.FULL;
        return grid;
    }

    public static void main(String[] args) {
        Clauses clauses = new Clauses(2);
        clauses.add(1, 4);
        clauses.add(1, 5);
        clauses.add(3, 4);
        System.out.println(clauses.degree(1) + " " + clauses.degree(4) + " " + clauses.degree(0));
        System.out.println(String.join(",", keys("wxyz")));
        System.out.println(Arrays.deepToString(activate(new double[][] {{1.5, 2}, {}, {0.25}})));
        System.out.println(Arrays.toString(order(new int[] {5, 1, 5, 3})));
        for (Reading reading : readings(new double[] {1, 0.5, 2.5})) {
            System.out.println(reading.name() + " " + reading.value());
        }
        try {
            readings(new double[] {1, 2, -3});
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(Arrays.toString(firstWords("one two", 3)));
        System.out.println(Arrays.deepToString(grid(2, 3)));
    }
}
